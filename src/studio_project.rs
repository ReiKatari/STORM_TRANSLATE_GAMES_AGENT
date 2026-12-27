use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cat_engine;
use crate::deconstructor::{validate_text_entry, validate_subtitle_cue, TblMap};
use crate::models::{
    BranchSummary, GameTechnicalDossier, GlossaryTerm, OriginalBugFinding, ProjectCommit, ReAnalysisReport,
    RegionProtectionFinding, StudioBuildResult, StudioMediaEntry, StudioProjectView, StudioStats,
    StudioTextEntry, StudioTextureEntry, SubtitleCue,
};
use crate::storage::{app_data_dir, read_text_bom_safe, write_atomic_bytes};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BranchData {
    pub name: String,
    pub parent: Option<String>,
    pub created_at: String,
    pub text_overrides: BTreeMap<String, String>,
    pub texture_overrides: BTreeMap<String, String>,
    pub subtitle_overrides: BTreeMap<String, Vec<SubtitleCue>>,
    pub enabled_region_patches: HashSet<String>,
    pub enabled_bugfixes: HashSet<String>,
    #[serde(default)]
    pub approved_ids: HashSet<String>,
    #[serde(default)]
    pub review_ids: HashSet<String>,
    pub commits: Vec<CommitSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitSnapshot {
    pub meta: ProjectCommit,
    pub text_overrides: BTreeMap<String, String>,
    pub texture_overrides: BTreeMap<String, String>,
    pub subtitle_overrides: BTreeMap<String, Vec<SubtitleCue>>,
    pub enabled_region_patches: HashSet<String>,
    pub enabled_bugfixes: HashSet<String>,
    #[serde(default)]
    pub approved_ids: HashSet<String>,
    #[serde(default)]
    pub review_ids: HashSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PersistedProject {
    pub project_id: String,
    pub source_path: String,
    pub active_branch: String,
    pub custom_tbl_path: Option<String>,
    #[serde(default = "default_auto_enc")]
    pub active_encoding: String,
    pub branches: BTreeMap<String, BranchData>,
    pub last_build: Option<StudioBuildResult>,
}

fn default_auto_enc() -> String {
    "auto".to_string()
}

#[derive(Debug, Clone)]
pub enum UndoAction {
    EditText { id: String, prev: Option<String>, next: Option<String> },
    BatchText { changes: Vec<(String, Option<String>, Option<String>)> },
    EditTexture { id: String, prev: Option<String>, next: Option<String> },
    EditSubtitle { media_id: String, prev: Option<Vec<SubtitleCue>>, next: Option<Vec<SubtitleCue>> },
    ToggleRegion { id: String, prev: bool, next: bool },
    ToggleBugfix { id: String, prev: bool, next: bool },
}

pub struct StudioRuntime {
    pub project_dir: PathBuf,
    pub persisted: PersistedProject,
    pub title: String,
    pub platform: String,
    pub engine: String,
    pub rom_info: Option<String>,
    pub active_encoding: String,
    pub re_report: Option<ReAnalysisReport>,
    pub is_file: bool,
    pub texts: Vec<StudioTextEntry>,
    pub textures: Vec<StudioTextureEntry>,
    pub media: Vec<StudioMediaEntry>,
    pub region_protections: Vec<RegionProtectionFinding>,
    pub original_bugs: Vec<OriginalBugFinding>,
    pub undo_stack: Vec<UndoAction>,
    pub redo_stack: Vec<UndoAction>,
    pub is_loading: bool,
    pub status_text: String,
    pub base_translations: HashMap<String, String>,
    pub base_cues: HashMap<String, Vec<SubtitleCue>>,
    pub dossier: Option<GameTechnicalDossier>,
    pub glossary: Vec<GlossaryTerm>,
    pub tm_total_entries: usize,
}

pub fn project_id_for_path(source_path: &Path) -> String {
    let mut hasher = Sha256::new();
    hasher.update(source_path.to_string_lossy().to_ascii_lowercase().as_bytes());
    let hex = format!("{:x}", hasher.finalize());
    format!("proj_{}", &hex[..12])
}

pub fn project_storage_dir(project_id: &str) -> PathBuf {
    let dir = app_data_dir().join("projects").join(project_id);
    let _ = fs::create_dir_all(&dir);
    dir
}

impl StudioRuntime {
    pub fn load_or_create(
        source_path: &Path,
        title: String,
        platform: String,
        engine: String,
        rom_info: Option<String>,
        active_encoding: String,
        re_report: Option<ReAnalysisReport>,
        is_file: bool,
        custom_tbl_path: Option<String>,
        texts: Vec<StudioTextEntry>,
        textures: Vec<StudioTextureEntry>,
        media: Vec<StudioMediaEntry>,
        region_protections: Vec<RegionProtectionFinding>,
        original_bugs: Vec<OriginalBugFinding>,
    ) -> Self {
        let project_id = project_id_for_path(source_path);
        let project_dir = project_storage_dir(&project_id);
        let pjson = project_dir.join("project.json");
        let pbak = project_dir.join("project.bak.json");
        let mut recovery_note: Option<String> = None;
        let persisted = if pjson.is_file() {
            match read_text_bom_safe(&pjson)
                .ok()
                .and_then(|txt| serde_json::from_str::<PersistedProject>(&txt).ok())
            {
                Some(ok_proj) => ok_proj,
                None => {
                    let ts = Local::now().format("%Y%m%d_%H%M%S");
                    let corrupt = project_dir.join(format!("project.corrupt.{ts}.json"));
                    let _ = fs::rename(&pjson, &corrupt);
                    if let Some(bak_proj) = read_text_bom_safe(&pbak)
                        .ok()
                        .and_then(|txt| serde_json::from_str::<PersistedProject>(&txt).ok())
                    {
                        recovery_note = Some(format!(
                            "Восстановлено из project.bak.json (поврежденный файл сохранен в {})",
                            corrupt.file_name().and_then(|n| n.to_str()).unwrap_or("project.corrupt.json")
                        ));
                        bak_proj
                    } else {
                        recovery_note = Some(format!(
                            "Ошибка чтения project.json - копия сохранена в {}, создан чистый проект",
                            corrupt.file_name().and_then(|n| n.to_str()).unwrap_or("project.corrupt.json")
                        ));
                        Self::new_persisted(&project_id, source_path, custom_tbl_path.clone(), active_encoding.clone())
                    }
                }
            }
        } else if let Some(bak_proj) = read_text_bom_safe(&pbak)
            .ok()
            .and_then(|txt| serde_json::from_str::<PersistedProject>(&txt).ok())
        {
            recovery_note = Some("Восстановлено из project.bak.json".to_string());
            bak_proj
        } else {
            Self::new_persisted(&project_id, source_path, custom_tbl_path.clone(), active_encoding.clone())
        };

        let mut texts = texts;
        for t in &mut texts {
            t.max_bytes = t.max_bytes.filter(|&m| m > 0);
        }
        let base_translations: HashMap<String, String> = texts
            .iter()
            .map(|t| (t.id.clone(), t.translation.clone()))
            .collect();
        let base_cues: HashMap<String, Vec<SubtitleCue>> = media
            .iter()
            .map(|m| (m.id.clone(), m.cues.clone()))
            .collect();
        let glossary = cat_engine::load_glossary(&project_dir, source_path);
        let tm_total_entries = cat_engine::TranslationMemory::load().entries.len();
        let mut rt = Self {
            project_dir,
            persisted,
            title,
            platform,
            engine,
            rom_info,
            active_encoding: if active_encoding.is_empty() { "auto".to_string() } else { active_encoding },
            re_report,
            is_file,
            texts,
            textures,
            media,
            region_protections,
            original_bugs,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            is_loading: false,
            status_text: recovery_note.unwrap_or_else(|| "Готово".to_string()),
            base_translations,
            base_cues,
            dossier: None,
            glossary,
            tm_total_entries,
        };
        if custom_tbl_path.is_some() {
            rt.persisted.custom_tbl_path = custom_tbl_path;
        }
        rt.persisted.active_encoding = rt.active_encoding.clone();
        rt.apply_active_branch_state();
        rt.save();
        rt
    }

    fn new_persisted(project_id: &str, source_path: &Path, tbl: Option<String>, active_encoding: String) -> PersistedProject {
        let mut branches = BTreeMap::new();
        branches.insert(
            "main".to_string(),
            BranchData {
                name: "main".to_string(),
                parent: None,
                created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
                ..Default::default()
            },
        );
        PersistedProject {
            project_id: project_id.to_string(),
            source_path: crate::models::clean_windows_path(source_path),
            active_branch: "main".to_string(),
            custom_tbl_path: tbl,
            active_encoding: if active_encoding.is_empty() { "auto".to_string() } else { active_encoding },
            branches,
            last_build: None,
        }
    }

    pub fn active_branch_data(&self) -> &BranchData {
        static EMPTY_BRANCH: std::sync::OnceLock<BranchData> = std::sync::OnceLock::new();
        self.persisted
            .branches
            .get(&self.persisted.active_branch)
            .or_else(|| self.persisted.branches.values().next())
            .unwrap_or_else(|| EMPTY_BRANCH.get_or_init(BranchData::default))
    }

    pub fn active_branch_mut(&mut self) -> &mut BranchData {
        let active = self.persisted.active_branch.clone();
        self.persisted.branches.entry(active.clone()).or_insert_with(|| BranchData {
            name: active,
            parent: Some("main".to_string()),
            created_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            ..Default::default()
        })
    }

    pub fn tbl_map(&self) -> Option<TblMap> {
        self.persisted.custom_tbl_path.as_deref().and_then(|p| TblMap::load(Path::new(p)))
    }

    pub fn apply_active_branch_state(&mut self) {
        let tbl = self.tbl_map();
        let br = self.active_branch_data().clone();
        for t in &mut self.texts {
            if let Some(ov) = br.text_overrides.get(&t.id) {
                t.translation = ov.clone();
            } else {
                t.translation = self.base_translations.get(&t.id).cloned().unwrap_or_default();
            }
            t.review_state = if br.approved_ids.contains(&t.id) {
                "approved".to_string()
            } else if br.review_ids.contains(&t.id) {
                "review".to_string()
            } else {
                String::new()
            };
            validate_text_entry(t, tbl.as_ref());
            cat_engine::validate_cat_rules(t, &self.glossary);
        }
        for tx in &mut self.textures {
            if let Some(ov) = br.texture_overrides.get(&tx.id) {
                tx.edited_png_path = Some(ov.clone());
                tx.is_modified = true;
            } else {
                tx.edited_png_path = None;
                tx.is_modified = false;
            }
        }
        for m in &mut self.media {
            if let Some(cues) = br.subtitle_overrides.get(&m.id) {
                m.cues = cues.clone();
                m.is_modified = true;
            } else {
                m.cues = self.base_cues.get(&m.id).cloned().unwrap_or_default();
                m.is_modified = false;
            }
            for c in &mut m.cues {
                validate_subtitle_cue(c);
            }
        }
        for rp in &mut self.region_protections {
            rp.enabled = br.enabled_region_patches.contains(&rp.id);
        }
        for bf in &mut self.original_bugs {
            bf.enabled = br.enabled_bugfixes.contains(&bf.id);
        }
    }

    pub fn save(&self) {
        let p = self.project_dir.join("project.json");
        let bak = self.project_dir.join("project.bak.json");
        if p.is_file() {
            let _ = fs::copy(&p, &bak);
        }
        if let Ok(json) = serde_json::to_string_pretty(&self.persisted) {
            if let Err(e) = write_atomic_bytes(&p, json.as_bytes()) {
                eprintln!("[StudioRuntime::save] write failed: {e}");
            }
        }
    }

    fn push_undo(&mut self, action: UndoAction) {
        self.undo_stack.push(action);
        if self.undo_stack.len() > 250 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn edit_text(&mut self, id: &str, new_val: String) {
        let prev = self.active_branch_data().text_overrides.get(id).cloned();
        let next = if new_val.is_empty() { None } else { Some(new_val.clone()) };
        if prev == next {
            return;
        }
        let br = self.active_branch_mut();
        match &next {
            Some(v) => { br.text_overrides.insert(id.to_string(), v.clone()); }
            None => { br.text_overrides.remove(id); }
        }
        let tbl = self.tbl_map();
        if let Some(entry) = self.texts.iter_mut().find(|e| e.id == id) {
            entry.translation = new_val;
            validate_text_entry(entry, tbl.as_ref());
            cat_engine::validate_cat_rules(entry, &self.glossary);
        }
        self.push_undo(UndoAction::EditText { id: id.to_string(), prev, next });
        self.save();
    }

    pub fn edit_text_batch(&mut self, ids: &[String], new_val: String) -> usize {
        if ids.is_empty() {
            return 0;
        }
        let next = if new_val.is_empty() { None } else { Some(new_val.clone()) };
        let mut seen = HashSet::new();
        let mut changes = Vec::new();
        let tbl = self.tbl_map();
        for id in ids {
            if !seen.insert(id.clone()) {
                continue;
            }
            let prev = self.active_branch_data().text_overrides.get(id).cloned();
            if prev == next {
                continue;
            }
            let br = self.active_branch_mut();
            match &next {
                Some(v) => { br.text_overrides.insert(id.clone(), v.clone()); }
                None => { br.text_overrides.remove(id); }
            }
            if let Some(entry) = self.texts.iter_mut().find(|e| &e.id == id) {
                entry.translation = new_val.clone();
                validate_text_entry(entry, tbl.as_ref());
                cat_engine::validate_cat_rules(entry, &self.glossary);
            }
            changes.push((id.clone(), prev, next.clone()));
        }
        let count = changes.len();
        if count > 0 {
            self.push_undo(UndoAction::BatchText { changes });
            self.save();
        }
        count
    }

    pub fn apply_translations_batch(&mut self, updates: &[(String, String)]) -> usize {
        if updates.is_empty() {
            return 0;
        }
        let mut changes = Vec::new();
        let tbl = self.tbl_map();
        for (id, new_val) in updates {
            let clean = crate::models::sanitize_no_emdash(new_val);
            let prev = self.active_branch_data().text_overrides.get(id).cloned();
            let next = if clean.is_empty() { None } else { Some(clean.clone()) };
            if prev == next {
                continue;
            }
            let br = self.active_branch_mut();
            match &next {
                Some(v) => { br.text_overrides.insert(id.clone(), v.clone()); }
                None => { br.text_overrides.remove(id); }
            }
            if let Some(entry) = self.texts.iter_mut().find(|e| &e.id == id) {
                entry.translation = clean;
                validate_text_entry(entry, tbl.as_ref());
                cat_engine::validate_cat_rules(entry, &self.glossary);
            }
            changes.push((id.clone(), prev, next));
        }
        let count = changes.len();
        if count > 0 {
            self.push_undo(UndoAction::BatchText { changes });
            self.save();
        }
        count
    }

    pub fn batch_replace(&mut self, find: &str, replace_with: &str) -> usize {
        self.batch_replace_advanced(find, replace_with, false, true, false, "both").unwrap_or(0)
    }

    fn build_search_regex(find: &str, use_regex: bool, case_sensitive: bool, whole_word: bool) -> Result<regex::Regex, String> {
        let core = if use_regex {
            find.to_string()
        } else {
            regex::escape(find)
        };
        let pat = if whole_word {
            format!(r"\b(?:{core})\b")
        } else {
            core
        };
        let full = if case_sensitive { pat } else { format!("(?i){pat}") };
        regex::Regex::new(&full).map_err(|e| format!("Некорректное регулярное выражение: {e}"))
    }

    pub fn preview_replace_count(
        &self,
        find: &str,
        use_regex: bool,
        case_sensitive: bool,
        whole_word: bool,
        scope: &str,
    ) -> Result<usize, String> {
        if find.is_empty() {
            return Ok(0);
        }
        let re = Self::build_search_regex(find, use_regex, case_sensitive, whole_word)?;
        let count = self
            .texts
            .iter()
            .filter(|e| {
                let src = match scope {
                    "original" => &e.original,
                    "translation" => &e.translation,
                    _ => if e.translation.is_empty() { &e.original } else { &e.translation },
                };
                !src.is_empty() && re.is_match(src)
            })
            .count();
        Ok(count)
    }

    pub fn batch_replace_advanced(
        &mut self,
        find: &str,
        replace_with: &str,
        use_regex: bool,
        case_sensitive: bool,
        whole_word: bool,
        scope: &str,
    ) -> Result<usize, String> {
        if find.is_empty() {
            return Ok(0);
        }
        let re = Self::build_search_regex(find, use_regex, case_sensitive, whole_word)?;
        let mut changes = Vec::new();
        let ids: Vec<(String, String)> = self
            .texts
            .iter()
            .filter_map(|e| {
                let src = match scope {
                    "original" => &e.original,
                    "translation" => &e.translation,
                    _ => if e.translation.is_empty() { &e.original } else { &e.translation },
                };
                if src.is_empty() || !re.is_match(src) {
                    return None;
                }
                let replaced = if use_regex {
                    re.replace_all(src, replace_with).into_owned()
                } else {
                    re.replace_all(src, regex::NoExpand(replace_with)).into_owned()
                };
                let clean = crate::models::sanitize_no_emdash(&replaced);
                if clean != e.translation {
                    Some((e.id.clone(), clean))
                } else {
                    None
                }
            })
            .collect();
        let tbl = self.tbl_map();
        for (id, next_s) in ids {
            let prev = self.active_branch_data().text_overrides.get(&id).cloned();
            self.active_branch_mut().text_overrides.insert(id.clone(), next_s.clone());
            if let Some(entry) = self.texts.iter_mut().find(|e| e.id == id) {
                entry.translation = next_s.clone();
                validate_text_entry(entry, tbl.as_ref());
                cat_engine::validate_cat_rules(entry, &self.glossary);
            }
            changes.push((id, prev, Some(next_s)));
        }
        let n = changes.len();
        if n > 0 {
            self.push_undo(UndoAction::BatchText { changes });
            self.save();
        }
        Ok(n)
    }

    pub fn set_review_state(&mut self, id: &str, state: &str) {
        let br = self.active_branch_mut();
        match state {
            "approved" => {
                br.approved_ids.insert(id.to_string());
                br.review_ids.remove(id);
            }
            "review" => {
                br.review_ids.insert(id.to_string());
                br.approved_ids.remove(id);
            }
            _ => {
                br.approved_ids.remove(id);
                br.review_ids.remove(id);
            }
        }
        if let Some(e) = self.texts.iter_mut().find(|x| x.id == id) {
            e.review_state = if matches!(state, "approved" | "review") {
                state.to_string()
            } else {
                String::new()
            };
        }
        self.save();
    }

    pub fn upsert_glossary_term(&mut self, term: GlossaryTerm) {
        if term.source.trim().is_empty() {
            return;
        }
        if let Some(existing) = self.glossary.iter_mut().find(|t| t.id == term.id || t.source.eq_ignore_ascii_case(&term.source)) {
            existing.source = term.source.trim().to_string();
            existing.target = crate::models::sanitize_no_emdash(term.target.trim());
            existing.note = crate::models::sanitize_no_emdash(term.note.trim());
            existing.case_sensitive = term.case_sensitive;
            existing.do_not_translate = term.do_not_translate;
        } else {
            let mut nt = term;
            nt.source = nt.source.trim().to_string();
            nt.target = crate::models::sanitize_no_emdash(nt.target.trim());
            nt.note = crate::models::sanitize_no_emdash(nt.note.trim());
            if nt.id.is_empty() {
                nt.id = format!("g_{}", Local::now().timestamp_millis());
            }
            self.glossary.push(nt);
        }
        self.save_glossary();
        self.apply_active_branch_state();
    }

    pub fn delete_glossary_term(&mut self, id: &str) {
        self.glossary.retain(|t| t.id != id);
        self.save_glossary();
        self.apply_active_branch_state();
    }

    pub fn save_glossary(&self) {
        cat_engine::save_glossary(&self.project_dir, &self.glossary);
    }

    pub fn apply_pseudo_localization(&mut self, target_ids: &[String]) -> usize {
        let updates: Vec<(String, String)> = self
            .texts
            .iter()
            .filter(|t| target_ids.is_empty() || target_ids.iter().any(|id| id == &t.id))
            .map(|t| (t.id.clone(), cat_engine::pseudo_localize_string(&t.original, t.max_bytes)))
            .collect();
        self.apply_translations_batch(&updates)
    }

    pub fn sanitize_all_texts(&mut self) -> usize {
        let mut changes = Vec::new();
        let tbl = self.tbl_map();
        let updates: Vec<(String, String)> = self
            .texts
            .iter()
            .filter_map(|e| {
                if e.translation.is_empty() {
                    return None;
                }
                let cleaned = crate::models::sanitize_no_emdash(&e.translation)
                    .replace('\u{200B}', "")
                    .replace('\u{00AD}', "");
                if cleaned != e.translation {
                    Some((e.id.clone(), cleaned))
                } else {
                    None
                }
            })
            .collect();
        for (id, next_s) in updates {
            let prev = self.active_branch_data().text_overrides.get(&id).cloned();
            self.active_branch_mut().text_overrides.insert(id.clone(), next_s.clone());
            if let Some(e) = self.texts.iter_mut().find(|x| x.id == id) {
                e.translation = next_s.clone();
                validate_text_entry(e, tbl.as_ref());
                cat_engine::validate_cat_rules(e, &self.glossary);
            }
            changes.push((id, prev, Some(next_s)));
        }
        let n = changes.len();
        if n > 0 {
            self.push_undo(UndoAction::BatchText { changes });
            self.save();
        }
        n
    }

    pub fn set_texture_override(&mut self, id: &str, edited_path: Option<String>) {
        let prev = self.active_branch_data().texture_overrides.get(id).cloned();
        let br = self.active_branch_mut();
        match &edited_path {
            Some(p) => { br.texture_overrides.insert(id.to_string(), p.clone()); }
            None => { br.texture_overrides.remove(id); }
        }
        if let Some(tx) = self.textures.iter_mut().find(|t| t.id == id) {
            tx.is_modified = edited_path.is_some();
            tx.edited_png_path = edited_path.clone();
        }
        self.push_undo(UndoAction::EditTexture { id: id.to_string(), prev, next: edited_path });
        self.save();
    }

    pub fn set_subtitles(&mut self, media_id: &str, mut cues: Vec<SubtitleCue>) {
        for (idx, c) in cues.iter_mut().enumerate() {
            c.index = idx + 1;
            validate_subtitle_cue(c);
        }
        let prev = self.active_branch_data().subtitle_overrides.get(media_id).cloned();
        self.active_branch_mut().subtitle_overrides.insert(media_id.to_string(), cues.clone());
        if let Some(m) = self.media.iter_mut().find(|x| x.id == media_id) {
            m.cues = cues.clone();
            m.is_modified = true;
        }
        self.push_undo(UndoAction::EditSubtitle { media_id: media_id.to_string(), prev, next: Some(cues) });
        self.save();
    }

    pub fn toggle_region_patch(&mut self, id: &str, enabled: bool) {
        let prev = self.active_branch_data().enabled_region_patches.contains(id);
        let br = self.active_branch_mut();
        if enabled { br.enabled_region_patches.insert(id.to_string()); } else { br.enabled_region_patches.remove(id); }
        if let Some(rp) = self.region_protections.iter_mut().find(|x| x.id == id) {
            rp.enabled = enabled;
        }
        self.push_undo(UndoAction::ToggleRegion { id: id.to_string(), prev, next: enabled });
        self.save();
    }

    pub fn toggle_bugfix(&mut self, id: &str, enabled: bool) {
        let prev = self.active_branch_data().enabled_bugfixes.contains(id);
        let br = self.active_branch_mut();
        if enabled { br.enabled_bugfixes.insert(id.to_string()); } else { br.enabled_bugfixes.remove(id); }
        if let Some(bf) = self.original_bugs.iter_mut().find(|x| x.id == id) {
            bf.enabled = enabled;
        }
        self.push_undo(UndoAction::ToggleBugfix { id: id.to_string(), prev, next: enabled });
        self.save();
    }

    pub fn undo(&mut self) -> bool {
        let Some(action) = self.undo_stack.pop() else { return false };
        self.apply_delta(&action, true);
        self.redo_stack.push(action);
        self.save();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(action) = self.redo_stack.pop() else { return false };
        self.apply_delta(&action, false);
        self.undo_stack.push(action);
        self.save();
        true
    }

    fn apply_delta(&mut self, action: &UndoAction, is_undo: bool) {
        let tbl = self.tbl_map();
        match action {
            UndoAction::EditText { id, prev, next } => {
                let target = if is_undo { prev } else { next };
                match target {
                    Some(v) => { self.active_branch_mut().text_overrides.insert(id.clone(), v.clone()); }
                    None => { self.active_branch_mut().text_overrides.remove(id); }
                }
                if let Some(e) = self.texts.iter_mut().find(|x| &x.id == id) {
                    e.translation = target
                        .clone()
                        .unwrap_or_else(|| self.base_translations.get(id).cloned().unwrap_or_default());
                    validate_text_entry(e, tbl.as_ref());
                    cat_engine::validate_cat_rules(e, &self.glossary);
                }
            }
            UndoAction::BatchText { changes } => {
                for (id, prev, next) in changes {
                    let target = if is_undo { prev } else { next };
                    match target {
                        Some(v) => { self.active_branch_mut().text_overrides.insert(id.clone(), v.clone()); }
                        None => { self.active_branch_mut().text_overrides.remove(id); }
                    }
                    if let Some(e) = self.texts.iter_mut().find(|x| &x.id == id) {
                        e.translation = target
                            .clone()
                            .unwrap_or_else(|| self.base_translations.get(id).cloned().unwrap_or_default());
                        validate_text_entry(e, tbl.as_ref());
                        cat_engine::validate_cat_rules(e, &self.glossary);
                    }
                }
            }
            UndoAction::EditTexture { id, prev, next } => {
                let target = if is_undo { prev } else { next };
                match target {
                    Some(p) => { self.active_branch_mut().texture_overrides.insert(id.clone(), p.clone()); }
                    None => { self.active_branch_mut().texture_overrides.remove(id); }
                }
                if let Some(tx) = self.textures.iter_mut().find(|x| &x.id == id) {
                    tx.edited_png_path = target.clone();
                    tx.is_modified = target.is_some();
                }
            }
            UndoAction::EditSubtitle { media_id, prev, next } => {
                let target = if is_undo { prev } else { next };
                match target {
                    Some(cs) => { self.active_branch_mut().subtitle_overrides.insert(media_id.clone(), cs.clone()); }
                    None => { self.active_branch_mut().subtitle_overrides.remove(media_id); }
                }
                if let Some(m) = self.media.iter_mut().find(|x| &x.id == media_id) {
                    m.cues = target
                        .clone()
                        .unwrap_or_else(|| self.base_cues.get(media_id).cloned().unwrap_or_default());
                    m.is_modified = target.is_some();
                }
            }
            UndoAction::ToggleRegion { id, prev, next } => {
                let target = if is_undo { *prev } else { *next };
                if target { self.active_branch_mut().enabled_region_patches.insert(id.clone()); } else { self.active_branch_mut().enabled_region_patches.remove(id); }
                if let Some(rp) = self.region_protections.iter_mut().find(|x| &x.id == id) {
                    rp.enabled = target;
                }
            }
            UndoAction::ToggleBugfix { id, prev, next } => {
                let target = if is_undo { *prev } else { *next };
                if target { self.active_branch_mut().enabled_bugfixes.insert(id.clone()); } else { self.active_branch_mut().enabled_bugfixes.remove(id); }
                if let Some(bf) = self.original_bugs.iter_mut().find(|x| &x.id == id) {
                    bf.enabled = target;
                }
            }
        }
    }

    pub fn create_branch(&mut self, name: &str) -> Result<(), String> {
        let clean = name.trim().to_string();
        if clean.is_empty() {
            return Err("Введите имя ветки".to_string());
        }
        if self.persisted.branches.contains_key(&clean) {
            return Err(format!("Ветка '{clean}' уже существует"));
        }
        let mut cloned = self.active_branch_data().clone();
        cloned.name = clean.clone();
        cloned.parent = Some(self.persisted.active_branch.clone());
        cloned.created_at = Local::now().format("%Y-%m-%d %H:%M").to_string();
        self.persisted.branches.insert(clean.clone(), cloned);
        self.persisted.active_branch = clean;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.apply_active_branch_state();
        self.save();
        Ok(())
    }

    pub fn switch_branch(&mut self, name: &str) -> Result<(), String> {
        if !self.persisted.branches.contains_key(name) {
            return Err(format!("Ветка '{name}' не найдена"));
        }
        self.persisted.active_branch = name.to_string();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.apply_active_branch_state();
        self.save();
        Ok(())
    }

    pub fn delete_branch(&mut self, name: &str) -> Result<(), String> {
        if name == "main" {
            return Err("Нельзя удалить ветку main".to_string());
        }
        if !self.persisted.branches.contains_key(name) {
            return Err(format!("Ветка '{name}' не найдена"));
        }
        self.persisted.branches.remove(name);
        if self.persisted.active_branch == name {
            self.persisted.active_branch = "main".to_string();
            self.apply_active_branch_state();
        }
        self.save();
        Ok(())
    }

    pub fn merge_branch(&mut self, from_branch: &str) -> Result<usize, String> {
        if from_branch == self.persisted.active_branch {
            return Err("Нельзя слить ветку саму в себя".to_string());
        }
        let src = self
            .persisted
            .branches
            .get(from_branch)
            .cloned()
            .ok_or_else(|| format!("Ветка '{from_branch}' не найдена"))?;
        let dst = self.active_branch_mut();
        let mut count = 0usize;
        for (k, v) in src.text_overrides {
            dst.text_overrides.insert(k, v);
            count += 1;
        }
        for (k, v) in src.texture_overrides {
            dst.texture_overrides.insert(k, v);
            count += 1;
        }
        for (k, v) in src.subtitle_overrides {
            dst.subtitle_overrides.insert(k, v);
            count += 1;
        }
        for r in src.enabled_region_patches {
            dst.enabled_region_patches.insert(r);
        }
        for b in src.enabled_bugfixes {
            dst.enabled_bugfixes.insert(b);
        }
        for a in src.approved_ids {
            dst.approved_ids.insert(a);
        }
        for rv in src.review_ids {
            dst.review_ids.insert(rv);
        }
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.apply_active_branch_state();
        self.save();
        Ok(count)
    }

    pub fn commit(&mut self, message: &str) -> ProjectCommit {
        let br = self.active_branch_data().clone();
        let meta = ProjectCommit {
            id: format!("c_{}", Local::now().format("%Y%m%d_%H%M%S_%3f")),
            timestamp: Local::now().format("%Y-%m-%d %H:%M").to_string(),
            message: if message.trim().is_empty() { "Контрольная точка".to_string() } else { message.trim().to_string() },
            branch: br.name.clone(),
            changed_texts: br.text_overrides.len(),
            changed_textures: br.texture_overrides.len(),
            changed_subtitles: br.subtitle_overrides.len(),
        };
        let snap = CommitSnapshot {
            meta: meta.clone(),
            text_overrides: br.text_overrides,
            texture_overrides: br.texture_overrides,
            subtitle_overrides: br.subtitle_overrides,
            enabled_region_patches: br.enabled_region_patches,
            enabled_bugfixes: br.enabled_bugfixes,
            approved_ids: br.approved_ids,
            review_ids: br.review_ids,
        };
        self.active_branch_mut().commits.insert(0, snap);
        self.save();
        meta
    }

    pub fn restore_commit(&mut self, commit_id: &str) -> Result<(), String> {
        let snap = self
            .active_branch_data()
            .commits
            .iter()
            .find(|c| c.meta.id == commit_id)
            .cloned()
            .ok_or_else(|| "Точка сохранения не найдена".to_string())?;
        let br = self.active_branch_mut();
        br.text_overrides = snap.text_overrides;
        br.texture_overrides = snap.texture_overrides;
        br.subtitle_overrides = snap.subtitle_overrides;
        br.enabled_region_patches = snap.enabled_region_patches;
        br.enabled_bugfixes = snap.enabled_bugfixes;
        br.approved_ids = snap.approved_ids;
        br.review_ids = snap.review_ids;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.apply_active_branch_state();
        self.save();
        Ok(())
    }

    pub fn to_view(&self) -> StudioProjectView {
        let branches: Vec<BranchSummary> = self
            .persisted
            .branches
            .values()
            .map(|b| BranchSummary {
                name: b.name.clone(),
                parent: b.parent.clone(),
                created_at: b.created_at.clone(),
                commits_count: b.commits.len(),
                modified_texts: b.text_overrides.len(),
                modified_textures: b.texture_overrides.len(),
                modified_subtitles: b.subtitle_overrides.len(),
                is_active: b.name == self.persisted.active_branch,
            })
            .collect();
        let commits: Vec<ProjectCommit> = self
            .active_branch_data()
            .commits
            .iter()
            .map(|c| c.meta.clone())
            .collect();
        let cat_qa = cat_engine::compute_cat_qa_summary(&self.texts, &self.glossary);
        let inc_ids = cat_engine::count_inconsistent_ids(&self.texts);
        let stats = StudioStats {
            total_texts: self.texts.len(),
            translated_texts: self.texts.iter().filter(|t| !t.translation.trim().is_empty()).count(),
            warning_texts: self.texts.iter().filter(|t| !t.warnings.is_empty()).count(),
            total_textures: self.textures.len(),
            total_media: self.media.len(),
            region_count: self.region_protections.len(),
            bugs_count: self.original_bugs.len(),
            approved_texts: cat_qa.approved_count,
            review_texts: cat_qa.review_count,
            inconsistent_texts: inc_ids.len(),
        };
        StudioProjectView {
            project_id: self.persisted.project_id.clone(),
            title: self.title.clone(),
            source_path: self.persisted.source_path.clone(),
            is_file: self.is_file,
            platform: self.platform.clone(),
            engine: self.engine.clone(),
            rom_info: self.rom_info.clone(),
            active_encoding: self.active_encoding.clone(),
            re_report: self.re_report.clone(),
            active_branch: self.persisted.active_branch.clone(),
            branches,
            commits,
            can_undo: !self.undo_stack.is_empty(),
            can_redo: !self.redo_stack.is_empty(),
            undo_count: self.undo_stack.len(),
            redo_count: self.redo_stack.len(),
            custom_tbl_path: self.persisted.custom_tbl_path.clone(),
            texts: self.texts.clone(),
            textures: self.textures.clone(),
            media: self.media.clone(),
            region_protections: self.region_protections.clone(),
            original_bugs: self.original_bugs.clone(),
            last_build: self.persisted.last_build.clone(),
            is_loading: self.is_loading,
            status_text: self.status_text.clone(),
            stats,
            dossier: self.dossier.clone(),
            glossary: self.glossary.clone(),
            tm_total_entries: self.tm_total_entries,
            cat_qa: Some(cat_qa),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_branching_work() {
        let tmp = std::env::temp_dir().join(format!("storm_proj_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let src = tmp.join("demo.nes");
        fs::write(&src, b"NES\x1a").unwrap();

        let texts = vec![StudioTextEntry {
            id: "t1".to_string(),
            index: 1,
            source_file: "demo.nes".to_string(),
            location: "0x10".to_string(),
            encoding: "ASCII".to_string(),
            offset: Some(0x10),
            max_bytes: Some(16),
            original: "Hello".to_string(),
            translation: String::new(),
            context: "ROM".to_string(),
            status: "untranslated".to_string(),
            warnings: Vec::new(),
            byte_len: 0,
            pointer_offset: None,
            pointer_width: None,
            pointer_base: None,
            pointer_be: false,
            container_path: None,
            review_state: String::new(),
        }];
        let mut rt = StudioRuntime::load_or_create(&src, "Demo".to_string(), "NES".to_string(), "ROM / Console".to_string(), None, "auto".to_string(), None, true, None, texts, Vec::new(), Vec::new(), Vec::new(), Vec::new());
        rt.edit_text("t1", "Привет".to_string());
        assert_eq!(rt.texts[0].translation, "Привет");
        assert!(rt.undo());
        assert_eq!(rt.texts[0].translation, "");
        assert!(rt.redo());
        assert_eq!(rt.texts[0].translation, "Привет");

        rt.create_branch("alt").unwrap();
        assert_eq!(rt.persisted.active_branch, "alt");
        rt.edit_text("t1", "Здравствуй".to_string());
        let c = rt.commit("Test commit");
        rt.edit_text("t1", "Другое".to_string());
        rt.restore_commit(&c.id).unwrap();
        assert_eq!(rt.texts[0].translation, "Здравствуй");

        rt.switch_branch("main").unwrap();
        assert_eq!(rt.texts[0].translation, "Привет");
        let merged = rt.merge_branch("alt").unwrap();
        assert!(merged >= 1);
        assert_eq!(rt.texts[0].translation, "Здравствуй");

        // Ensure branch edits never leak back to main when main has no override
        rt.create_branch("exp").unwrap();
        rt.edit_text("t1", String::new());
        rt.switch_branch("main").unwrap();
        rt.create_branch("exp2").unwrap();
        rt.persisted.branches.get_mut("main").unwrap().text_overrides.remove("t1");
        rt.edit_text("t1", "Эксперимент".to_string());
        rt.switch_branch("main").unwrap();
        assert_eq!(rt.texts[0].translation, "");

        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&rt.project_dir);
    }

    #[test]
    fn edit_text_batch_updates_and_undoes_atomically() {
        let tmp = std::env::temp_dir().join(format!("storm_proj_batch_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let src = tmp.join("demo_batch.nes");
        fs::write(&src, b"NES\x1a").unwrap();

        let make_entry = |id: &str, idx: usize| StudioTextEntry {
            id: id.to_string(),
            index: idx,
            source_file: "demo_batch.nes".to_string(),
            location: format!("ITEM_{idx}"),
            encoding: "UTF-8".to_string(),
            offset: None,
            max_bytes: None,
            original: "Wing".to_string(),
            translation: "Крыло".to_string(),
            context: "MENU".to_string(),
            status: "translated".to_string(),
            warnings: Vec::new(),
            byte_len: 10,
            pointer_offset: None,
            pointer_width: None,
            pointer_base: None,
            pointer_be: false,
            container_path: None,
            review_state: String::new(),
        };
        let texts = vec![
            make_entry("s1", 1),
            make_entry("s2", 2),
            make_entry("s3", 3),
        ];
        let mut rt = StudioRuntime::load_or_create(
            &src, "Demo Batch".to_string(), "NES".to_string(), "ROM / Console".to_string(),
            None, "auto".to_string(), None, true, None, texts, Vec::new(), Vec::new(), Vec::new(), Vec::new(),
        );
        let ids = vec!["s1".to_string(), "s2".to_string(), "s1".to_string()];
        let changed = rt.edit_text_batch(&ids, "Крыло химеры".to_string());
        assert_eq!(changed, 2);
        assert_eq!(rt.texts[0].translation, "Крыло химеры");
        assert_eq!(rt.texts[1].translation, "Крыло химеры");
        assert_eq!(rt.texts[2].translation, "Крыло");
        assert_eq!(rt.undo_stack.len(), 1);

        assert!(rt.undo());
        assert_eq!(rt.texts[0].translation, "Крыло");
        assert_eq!(rt.texts[1].translation, "Крыло");
        assert_eq!(rt.texts[2].translation, "Крыло");

        assert!(rt.redo());
        assert_eq!(rt.texts[0].translation, "Крыло химеры");
        assert_eq!(rt.texts[1].translation, "Крыло химеры");

        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::remove_dir_all(&rt.project_dir);
    }
}
