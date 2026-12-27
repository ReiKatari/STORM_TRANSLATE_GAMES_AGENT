use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use image::{Rgba, RgbaImage};
use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::models::{
    clean_windows_path, sanitize_no_emdash, BatchEntry, BinaryPatchOp, BuildSkipDetail,
    GameTechnicalDossier, OriginalBugFinding, ReAnalysisReport, RegionProtectionFinding,
    StudioBuildResult, StudioMediaEntry, StudioTextEntry, StudioTextureEntry, SubtitleCue,
};
use crate::qa_runner::configure_silent_std_command;
use crate::re_workbench;
use crate::rom_engines;
use crate::storage::read_text_bom_safe;
use crate::target_resolver::{detect_engine, detect_platform, is_game_project_dir};

const TEXT_STRUCT_EXTS: &[&str] = &[
    "json", "po", "pot", "csv", "tsv", "xml", "ini", "cfg", "yaml", "yml", "rpy", "ks", "txt", "msg",
    "doc", "hlp", "eng", "rus", "ger", "fre",
];
const TEX_EXTS: &[&str] = &["png", "jpg", "jpeg", "bmp", "tga", "dds"];
const VIDEO_EXTS: &[&str] = &["mp4", "mkv", "avi", "webm", "bik", "usm", "ogv", "str", "mov", "wmv"];
const AUDIO_EXTS: &[&str] = &["wav", "ogg", "mp3", "flac", "adx", "xa", "wem", "m4a"];
const SUB_EXTS: &[&str] = &["srt", "ass", "ssa", "vtt"];

#[derive(Debug, Clone)]
pub struct TblMap {
    pub byte_to_str: HashMap<u8, String>,
    pub multi_map: HashMap<Vec<u8>, String>,
    pub str_to_bytes: Vec<(String, Vec<u8>)>,
}

impl TblMap {
    pub fn from_parts(
        byte_to_str: HashMap<u8, String>,
        multi_map: HashMap<Vec<u8>, String>,
        str_to_bytes: Vec<(String, Vec<u8>)>,
    ) -> Self {
        Self { byte_to_str, multi_map, str_to_bytes }
    }

    pub fn load(path: &Path) -> Option<Self> {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "json" {
            return rom_engines::load_json_charmap(path);
        }
        let txt = read_text_bom_safe(path).ok()?;
        let mut byte_to_str = HashMap::new();
        let mut multi_map = HashMap::new();
        let mut str_to_bytes = Vec::new();
        for line in txt.lines() {
            let l = line.trim_end_matches(['\r', '\n']);
            if l.is_empty() || l.starts_with('#') || l.starts_with("//") {
                continue;
            }
            let Some((hex_s, raw_val)) = l.split_once('=') else { continue };
            let hs = hex_s.trim();
            if raw_val.is_empty() {
                continue;
            }
            let val = raw_val.replace("\\n", "\n");
            if hs.len() == 2 {
                if let Ok(b) = u8::from_str_radix(hs, 16) {
                    byte_to_str.insert(b, val.clone());
                    str_to_bytes.push((val, vec![b]));
                }
            } else if hs.len() == 4 {
                if let Ok(w) = u16::from_str_radix(hs, 16) {
                    let bytes = w.to_be_bytes().to_vec();
                    multi_map.insert(bytes.clone(), val.clone());
                    str_to_bytes.push((val, bytes));
                }
            }
        }
        if byte_to_str.is_empty() && multi_map.is_empty() {
            return None;
        }
        str_to_bytes.sort_by(|a, b| b.0.chars().count().cmp(&a.0.chars().count()));
        Some(Self { byte_to_str, multi_map, str_to_bytes })
    }

    pub fn decode_one(&self, slice: &[u8]) -> Option<(String, usize)> {
        if slice.len() >= 2 {
            if let Some(v) = self.multi_map.get(&slice[0..2]) {
                return Some((v.clone(), 2));
            }
        }
        if let Some(&b0) = slice.first() {
            if let Some(v) = self.byte_to_str.get(&b0) {
                return Some((v.clone(), 1));
            }
        }
        None
    }

    pub fn encode(&self, s: &str) -> Vec<u8> {
        let mut out = Vec::new();
        let mut rem = s;
        while !rem.is_empty() {
            let mut matched = false;
            for (k, bs) in &self.str_to_bytes {
                if rem.starts_with(k.as_str()) {
                    out.extend_from_slice(bs);
                    rem = &rem[k.len()..];
                    matched = true;
                    break;
                }
            }
            if !matched {
                let Some(ch) = rem.chars().next() else { break };
                if ch.is_ascii() {
                    out.push(ch as u8);
                } else {
                    out.push(b'?');
                }
                rem = &rem[ch.len_utf8()..];
            }
        }
        out
    }
}

pub struct DeconstructResult {
    pub title: String,
    pub platform: String,
    pub engine: String,
    pub rom_info: Option<String>,
    pub active_encoding: String,
    pub re_report: Option<ReAnalysisReport>,
    pub is_file: bool,
    pub custom_tbl_path: Option<String>,
    pub texts: Vec<StudioTextEntry>,
    pub textures: Vec<StudioTextureEntry>,
    pub media: Vec<StudioMediaEntry>,
    pub region_protections: Vec<RegionProtectionFinding>,
    pub original_bugs: Vec<OriginalBugFinding>,
    pub notes: Vec<String>,
    pub dossier: GameTechnicalDossier,
}

/// Returns true when a single ROM/file name explicitly identifies an original unmodified 1G/JP/EN release
/// (as opposed to a Russian mod/localized build like "(1G+1M)", "[MOD - M. RUS]", etc.).
pub fn is_original_unmodified_rom_name(path: &Path) -> bool {
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let parent_name = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let is_mod_or_loc = fname.contains("1g+1m")
        || fname.contains("1m)")
        || fname.contains("(1m")
        || fname.contains("[1m")
        || fname.contains("[mod")
        || fname.contains("_mod")
        || fname.contains("rus")
        || fname.contains("russian")
        || fname.contains("localized")
        || fname.contains("translated")
        || fname.contains("patched")
        || fname.contains("storm team");
    if is_mod_or_loc {
        return false;
    }
    if matches!(parent_name.as_str(), "orig" | "originals" | "1g" | "vanilla") {
        return true;
    }
    let has_1g = fname.contains("(1g)") || fname.contains("[1g]") || fname.contains("_1g");
    let has_orig_tag = fname.contains("[jp]")
        || fname.contains("[jpn]")
        || fname.contains("[usa]")
        || fname.contains("[eur]")
        || fname.contains("[eng]")
        || fname.contains("[ww]")
        || fname.contains("(japan)")
        || fname.contains("(usa)")
        || fname.contains("(europe)")
        || fname.contains("(world)")
        || fname.contains("vanilla")
        || fname.contains("original");
    has_1g || has_orig_tag
}

fn merge_re_reports(dst: &mut Option<ReAnalysisReport>, src: ReAnalysisReport) {
    if let Some(ref mut d) = dst {
        if d.format_name.trim().is_empty() && !src.format_name.trim().is_empty() {
            d.format_name = src.format_name;
            d.header_summary = src.header_summary;
        }
        for vf in src.virtual_files {
            if !d.virtual_files.iter().any(|x| x.path == vf.path && x.container == vf.container) {
                d.virtual_files.push(vf);
            }
        }
        for cb in src.compression_blocks {
            if !d.compression_blocks.contains(&cb) {
                d.compression_blocks.push(cb);
            }
        }
        for pk in src.packers_detected {
            if !d.packers_detected.contains(&pk) {
                d.packers_detected.push(pk);
            }
        }
        for pt in src.pointer_tables {
            if !d.pointer_tables.iter().any(|x| x.table_offset == pt.table_offset) {
                d.pointer_tables.push(pt);
            }
        }
        for nt in src.notes {
            if !d.notes.contains(&nt) {
                d.notes.push(nt);
            }
        }
    } else {
        *dst = Some(src);
    }
}

pub fn deconstruct_game(
    source_path: &Path,
    cache_dir: &Path,
    custom_tbl: Option<&Path>,
    encoding_override: Option<&str>,
    python_exe: &str,
) -> DeconstructResult {
    let is_file = source_path.is_file();
    let enc_mode = encoding_override
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "auto".to_string());
    let title = source_path
        .file_stem()
        .or_else(|| source_path.file_name())
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "Game".to_string());
    let mut platform = detect_platform(source_path, if is_file { Some(source_path) } else { None });
    let mut engine = detect_engine(source_path, if is_file { Some(source_path) } else { None });
    let extracted_dir = cache_dir.join("extracted");
    let _ = fs::create_dir_all(&extracted_dir);

    let mut notes = Vec::new();
    let mut rom_info_parts: Vec<String> = Vec::new();
    let mut re_report: Option<ReAnalysisReport> = None;
    let mut texts: Vec<StudioTextEntry> = Vec::new();
    let mut textures: Vec<StudioTextureEntry> = Vec::new();
    let mut media: Vec<StudioMediaEntry> = Vec::new();
    let mut region_protections: Vec<RegionProtectionFinding> = Vec::new();
    let mut original_bugs: Vec<OriginalBugFinding> = Vec::new();

    // Detect enclosing verified project directory if user dragged a single file from inside it
    let is_original_1g_file = is_file && is_original_unmodified_rom_name(source_path);
    let sibling_project = if is_file {
        source_path.parent().filter(|p| is_game_project_dir(p)).map(|p| p.to_path_buf())
    } else {
        None
    };

    // Auto-detect .tbl or *_charmap.json inside project dir (never leak Russian 1M tbl onto an original 1G JP/EN ROM!)
    let mut tbl_path_used = custom_tbl.map(|p| p.to_path_buf());
    if tbl_path_used.is_none() {
        if !is_file {
            tbl_path_used = find_first_tbl(source_path);
        } else if let Some(ref sp) = sibling_project {
            if let Some(cand) = find_first_tbl(sp) {
                let clow = cand.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
                let is_orig_tbl = clow.contains("orig") || clow.contains("1g") || clow.contains("jp") || clow.contains("en_") || clow.contains("vanilla");
                if !is_original_1g_file || is_orig_tbl {
                    tbl_path_used = Some(cand);
                }
            }
        }
    }
    let tbl = tbl_path_used.as_deref().and_then(TblMap::load);
    if let Some(ref tp) = tbl_path_used {
        notes.push(format!("TBL: {}", tp.file_name().unwrap_or_default().to_string_lossy()));
    }

    if is_file {
        let ext = source_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if TEXT_STRUCT_EXTS.contains(&ext.as_str()) {
            extract_structured_file(source_path, source_path.parent().unwrap_or(source_path), &mut texts);
            rom_info_parts.push(format!("Structured text ({})", ext.to_ascii_uppercase()));
        } else if SUB_EXTS.contains(&ext.as_str()) {
            let cues = parse_subtitles(source_path);
            media.push(StudioMediaEntry {
                id: "med_001".to_string(),
                name: source_path.file_name().unwrap_or_default().to_string_lossy().to_string(),
                kind: "video".to_string(),
                file_path: clean_windows_path(source_path),
                media_url: None,
                duration_s: cues.last().map(|c| c.end_ms as f64 / 1000.0).unwrap_or(0.0),
                codec: ext.to_ascii_uppercase(),
                resolution: None,
                subtitle_path: Some(clean_windows_path(source_path)),
                cues,
                is_modified: false,
            });
        } else if VIDEO_EXTS.contains(&ext.as_str()) || AUDIO_EXTS.contains(&ext.as_str()) {
            media.push(build_media_entry(1, source_path));
        } else if ext == "chd" {
            let mut chd_hdr_summary = String::new();
            if let Ok(mut f) = fs::File::open(source_path) {
                use std::io::Read;
                let mut h = vec![0u8; 256];
                if let Ok(n) = f.read(&mut h) {
                    h.truncate(n);
                    if let Some(cs) = re_workbench::parse_chd_header(&h) {
                        chd_hdr_summary = cs;
                    }
                }
            }
            let chdman_info = probe_chd_info(source_path).unwrap_or_default();
            let combined = if !chdman_info.is_empty() {
                chdman_info
            } else if !chd_hdr_summary.is_empty() {
                chd_hdr_summary.clone()
            } else {
                "CHD Disc Image".to_string()
            };
            rom_info_parts.push(combined.clone());
            // Build full RE report with exact Q:\ platform CPU & architecture
            let chd_head = fs::File::open(source_path).ok().and_then(|mut f| {
                use std::io::Read;
                let mut b = vec![0u8; 4096];
                let n = f.read(&mut b).ok()?;
                b.truncate(n);
                Some(b)
            }).unwrap_or_default();
            re_report = Some(re_workbench::build_full_re_report(
                source_path,
                &chd_head,
                &platform,
                "CHD Disc Image",
                combined,
                Vec::new(),
                if chd_hdr_summary.is_empty() { Vec::new() } else { vec![chd_hdr_summary] },
                tbl.as_ref(),
                None,
                &texts,
                Vec::new(),
                Vec::new(),
                "CHD Header OK".to_string(),
                vec!["CHD образ диска: получены метаданные MComprHD / chdman.".to_string()],
            ));
            notes.push("CHD образ диска: получены метаданные MComprHD / chdman.".to_string());
        } else if ext == "cue" {
            if let Some(track01) = re_workbench::resolve_cue_track01(source_path) {
                let meta_len = fs::metadata(&track01).map(|m| m.len()).unwrap_or(0);
                if meta_len > 0 && meta_len <= 128 * 1024 * 1024 {
                    if let Ok(raw) = fs::read(&track01) {
                        let bo = rom_engines::analyze_and_extract_binary(&track01, &raw, &platform, &engine, tbl.as_ref(), &enc_mode, &extracted_dir, 800);
                        let sm = bo.info.summary_line();
                        if !sm.is_empty() { rom_info_parts.push(sm); }
                        texts.extend(bo.texts);
                        textures.extend(bo.textures);
                        media.extend(bo.media);
                        re_report = bo.re_report;
                    }
                } else if let Ok(mut f) = fs::File::open(&track01) {
                    use std::io::Read;
                    let mut head = vec![0u8; 4 * 1024 * 1024];
                    if let Ok(n) = f.read(&mut head) {
                        head.truncate(n);
                        if let Some(iso) = re_workbench::Iso9660Image::parse(&head) {
                            rom_info_parts.push(format!("{} | Sector {}B | {} files", iso.disc_kind, iso.sector_size, iso.files.len()));
                            re_report = Some(re_workbench::build_full_re_report(&track01, &head, &platform, &iso.disc_kind, iso.volume_id, Vec::new(), Vec::new(), tbl.as_ref(), None, &texts, iso.files, Vec::new(), "CUE/BIN".to_string(), Vec::new()));
                        }
                    }
                }
            } else {
                notes.push("CUE лист не ссылается на существующий BIN трек.".to_string());
            }
        } else if matches!(ext.as_str(), "rpa") {
            let (rt, rtx, rn) = extract_renpy_rpa_native( source_path, &extracted_dir);
            texts.extend(rt);
            textures.extend(rtx);
            if let Some(n) = rn {
                rom_info_parts.push(n);
            }
        } else if matches!(ext.as_str(), "rxdata" | "rvdata" | "rvdata2") {
            let (rt, rn) = extract_rgss_marshal_py(python_exe, source_path);
            texts.extend(rt);
            if let Some(n) = rn {
                rom_info_parts.push(n);
            }
        } else if matches!(ext.as_str(), "assets" | "bundle" | "unity3d") {
            let (ut, utx, un) = extract_unity_assets(python_exe, &[source_path.to_path_buf()], &extracted_dir, 0, 0);
            texts.extend(ut);
            textures.extend(utx);
            if let Some(n) = un {
                rom_info_parts.push(n);
            }
        } else if matches!(ext.as_str(), "zip" | "dosz" | "7z" | "rar" | "apk" | "ipa" | "jar" | "love" | "sb3" | "wgt" | "tpk" | "ipk" | "pbw" | "xap") {
            let (at, atx, am, an, arep, arps, abugs, detected_dos) =
                extract_and_analyze_archive(source_path, &platform, &engine, tbl.as_ref(), &enc_mode, &extracted_dir);
            if detected_dos && matches!(platform.as_str(), "Archive" | "Universal" | "Unknown") {
                platform = "MS-DOS".to_string();
                engine = "MS-DOS / eXoDOS".to_string();
            } else if detected_dos && engine == "Archive" {
                engine = "MS-DOS / eXoDOS".to_string();
            }
            texts.extend(at);
            textures.extend(atx);
            media.extend(am);
            region_protections.extend(arps);
            original_bugs.extend(abugs);
            if let Some(r) = arep {
                merge_re_reports(&mut re_report, r);
            }
            if let Some(n) = an {
                rom_info_parts.push(n);
            }
        } else {
            // Project-aware script resolution: ONLY load sibling WORK JSON when opening a localized mod build,
            // NEVER when the user explicitly opens an original 1G/JP/EN ROM!
            let mut loaded_from_project = false;
            if enc_mode == "auto" && custom_tbl.is_none() && !is_original_1g_file {
                if let Some(ref proj_dir) = sibling_project {
                    let project_scripts = find_project_script_jsons(proj_dir);
                    for sf in project_scripts.into_iter().take(12) {
                        if texts.len() >= 2500 {
                            break;
                        }
                        extract_structured_file(&sf, proj_dir, &mut texts);
                    }
                    if !texts.is_empty() {
                        loaded_from_project = true;
                        rom_info_parts.push(format!("Источник: WORK JSON ({} строк)", texts.len()));
                    }
                }
            }
            if is_original_1g_file {
                rom_info_parts.push("Источник: ROM (оригинал 1G, без WORK JSON)".to_string());
            } else if !loaded_from_project {
                rom_info_parts.push("Источник: ROM / бинарный файл".to_string());
            }

            // Binary ROM / EXE / Asset / Disc analysis
            let bytes = fs::read(source_path).ok().filter(|b| b.len() <= 128 * 1024 * 1024);
            if let Some(ref raw) = bytes {
                let b_out = rom_engines::analyze_and_extract_binary(
                    source_path,
                    raw,
                    &platform,
                    &engine,
                    tbl.as_ref(),
                    &enc_mode,
                    &extracted_dir,
                    if loaded_from_project { 0 } else { 800 },
                );
                let summary = b_out.info.summary_line();
                if !summary.is_empty() {
                    rom_info_parts.insert(0, summary);
                }
                if !loaded_from_project {
                    texts.extend(b_out.texts);
                }
                textures.extend(b_out.textures);
                media.extend(b_out.media);
                if b_out.re_report.is_some() {
                    re_report = b_out.re_report;
                }
                if textures.is_empty() {
                    extract_rom_tiles(source_path, &platform, raw, &extracted_dir, &mut textures);
                }
                region_protections.extend(scan_region_and_protection(&platform, source_path, raw));
                original_bugs.extend(scan_original_1g_bugs(&title, &platform, source_path, Some(raw), sibling_project.as_deref()));
            } else {
                // Large disc image (>128 MB): still scan header/PVD + bugs!
                if let Ok(mut f) = fs::File::open(source_path) {
                    use std::io::Read;
                    let mut head = vec![0u8; 512 * 1024];
                    if let Ok(n) = f.read(&mut head) {
                        head.truncate(n);
                        if let Some((ii, it)) = rom_engines::extract_iso9660_info(&head, &title, 200) {
                            rom_info_parts.push(ii.summary_line());
                            texts.extend(it);
                        }
                        region_protections.extend(scan_region_and_protection(&platform, source_path, &head));
                        original_bugs.extend(scan_original_1g_bugs(&title, &platform, source_path, Some(&head), sibling_project.as_deref()));
                    }
                }
                notes.push("Крупный образ (>128 МБ): выполнен анализ заголовка, защиты и багов 1G.".to_string());
            }
        }
    } else if source_path.is_dir() {
        let mut struct_files = Vec::new();
        let mut tex_files = Vec::new();
        let mut media_files = Vec::new();
        let mut unity_files = Vec::new();
        let mut rpa_files = Vec::new();
        let mut rgss_files = Vec::new();
        let mut rom_candidates = Vec::new();
        let mut special_bin_files = Vec::new();
        walk_project_assets(
            source_path,
            0,
            &mut struct_files,
            &mut tex_files,
            &mut media_files,
            &mut unity_files,
            &mut rpa_files,
            &mut rgss_files,
            &mut special_bin_files,
            &mut rom_candidates,
        );
        // Prioritize verified project localization script JSONs first
        struct_files.sort_by_key(|p| {
            let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if low.contains("texts_ru") || low.contains("_texts.json") || low.contains("lqa") {
                0
            } else if low.contains("mess") || low.contains("script") || low.contains("dialog") {
                1
            } else {
                2
            }
        });
        for sf in struct_files.into_iter().take(120) {
            if texts.len() >= 2500 {
                break;
            }
            extract_structured_file(&sf, source_path, &mut texts);
        }
        for (idx, tf) in tex_files.into_iter().take(120).enumerate() {
            let id = format!("tex_{:03}", idx + 1);
            let out_png = extracted_dir.join(format!("{id}.png"));
            let (w, h, ok_png) = prepare_texture_preview(&tf, &out_png);
            let orig_png_path = if ok_png {
                clean_windows_path(&out_png)
            } else {
                clean_windows_path(&tf)
            };
            textures.push(StudioTextureEntry {
                id,
                name: tf.file_name().unwrap_or_default().to_string_lossy().to_string(),
                source_file: clean_windows_path(&tf),
                format: tf.extension().and_then(|e| e.to_str()).unwrap_or("png").to_ascii_lowercase(),
                rom_offset: None,
                rom_byte_len: None,
                width: w,
                height: h,
                original_png_path: orig_png_path,
                edited_png_path: None,
                original_url: None,
                edited_url: None,
                is_modified: false,
            });
        }
        for (idx, mf) in media_files.into_iter().take(80).enumerate() {
            media.push(build_media_entry(idx + 1, &mf));
        }

        // Special engine containers inside directory (GameMaker data.win, Unreal .locres, Godot .pck, Bethesda .strings, NScripter)
        for sbf in special_bin_files.into_iter().take(12) {
            if let Ok(meta) = fs::metadata(&sbf) {
                if meta.len() <= 96 * 1024 * 1024 {
                    if let Ok(raw) = fs::read(&sbf) {
                        let bo = rom_engines::analyze_and_extract_binary(&sbf, &raw, &platform, &engine, tbl.as_ref(), &enc_mode, &extracted_dir, 1200);
                        let sm = bo.info.summary_line();
                        if !sm.is_empty() {
                            rom_info_parts.push(sm);
                        }
                        texts.extend(bo.texts);
                        textures.extend(bo.textures);
                        media.extend(bo.media);
                        if let Some(rep) = bo.re_report {
                            merge_re_reports(&mut re_report, rep);
                        }
                    }
                }
            }
        }

        // Python engine bridges: UnityPy, Ren'Py RPA, RPG Maker RGSS Marshal
        if !unity_files.is_empty() {
            let (u_texts, u_tex, u_note) = extract_unity_assets(python_exe, &unity_files, &extracted_dir, texts.len(), textures.len());
            texts.extend(u_texts);
            textures.extend(u_tex);
            if let Some(n) = u_note {
                rom_info_parts.push(n);
            }
        }
        for rf in rpa_files.into_iter().take(4) {
            let (rt, rtx, rn) = extract_renpy_rpa_native( &rf, &extracted_dir);
            texts.extend(rt);
            textures.extend(rtx);
            if let Some(n) = rn {
                rom_info_parts.push(n);
            }
        }
        for rg in rgss_files.into_iter().take(16) {
            let (rt, rn) = extract_rgss_marshal_py(python_exe, &rg);
            texts.extend(rt);
            if let Some(n) = rn {
                notes.push(n);
            }
        }

        // Scan primary ROM/EXE if present (prioritize real game ROM/EXE over stray extracted .bin chunks!)
        rom_candidates.sort_by_key(|p| {
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if platform == "NES" && matches!(ext.as_str(), "nes" | "unf" | "fds") { 0 }
            else if platform == "SNES" && matches!(ext.as_str(), "sfc" | "smc") { 0 }
            else if platform.contains("Genesis") && matches!(ext.as_str(), "md" | "gen" | "smd") { 0 }
            else if matches!(ext.as_str(), "gba" | "nds" | "z64" | "gb" | "gbc" | "pce") { 0 }
            else if matches!(ext.as_str(), "exe" | "ovr" | "ovl") && !low.contains("install") && !low.contains("setup") { 1 }
            else if low.contains("1g+1m") || low.contains("rus") { 2 }
            else { 3 }
        });
        if let Some(primary) = rom_candidates.into_iter().next() {
            if let Ok(meta) = fs::metadata(&primary) {
                if meta.len() <= 128 * 1024 * 1024 {
                    if let Ok(raw) = fs::read(&primary) {
                        let b_out = rom_engines::analyze_and_extract_binary(
                            &primary,
                            &raw,
                            &platform,
                            &engine,
                            tbl.as_ref(),
                            &enc_mode,
                            &extracted_dir,
                            if texts.is_empty() || enc_mode == "rom_only" { 600 } else { 0 },
                        );
                        let sm = b_out.info.summary_line();
                        if !sm.is_empty() {
                            rom_info_parts.insert(0, sm);
                        }
                        if enc_mode == "rom_only" {
                            texts = b_out.texts;
                        } else if texts.is_empty() {
                            texts.extend(b_out.texts);
                        }
                        if textures.is_empty() {
                            textures.extend(b_out.textures);
                            if textures.is_empty() {
                                extract_rom_tiles(&primary, &platform, &raw, &extracted_dir, &mut textures);
                            }
                        }
                        if let Some(mut rep) = b_out.re_report {
                            if let Some(prev) = re_report.take() {
                                for vf in prev.virtual_files {
                                    if !rep.virtual_files.iter().any(|x| x.path == vf.path && x.container == vf.container) {
                                        rep.virtual_files.push(vf);
                                    }
                                }
                                for cb in prev.compression_blocks {
                                    if !rep.compression_blocks.contains(&cb) {
                                        rep.compression_blocks.push(cb);
                                    }
                                }
                                for pk in prev.packers_detected {
                                    if !rep.packers_detected.contains(&pk) {
                                        rep.packers_detected.push(pk);
                                    }
                                }
                                for pt in prev.pointer_tables {
                                    if !rep.pointer_tables.iter().any(|x| x.table_offset == pt.table_offset) {
                                        rep.pointer_tables.push(pt);
                                    }
                                }
                            }
                            re_report = Some(rep);
                        }
                        region_protections.extend(scan_region_and_protection(&platform, &primary, &raw));
                        original_bugs.extend(scan_original_1g_bugs(&title, &platform, &primary, Some(&raw), Some(source_path)));
                    }
                }
            }
        } else {
            original_bugs.extend(scan_original_1g_bugs(&title, &platform, source_path, None, Some(source_path)));
        }
    }

    // Re-index and validate all text entries
    for (idx, entry) in texts.iter_mut().enumerate() {
        entry.index = idx + 1;
        validate_text_entry(entry, tbl.as_ref());
    }
    if let Some(ref mut rep) = re_report {
        let tbl_p_s = tbl_path_used.as_ref().map(|p| clean_windows_path(p));
        rep.tbl_audit = re_workbench::audit_tbl_and_dte(tbl.as_ref(), tbl_p_s.as_deref(), &texts);
    }

    rom_info_parts.extend(notes.iter().cloned());
    let rom_info = if rom_info_parts.is_empty() {
        None
    } else {
        Some(sanitize_no_emdash(&rom_info_parts.join(" | ")))
    };

    let mut dec = DeconstructResult {
        title,
        platform,
        engine,
        rom_info,
        active_encoding: enc_mode,
        re_report,
        is_file,
        custom_tbl_path: tbl_path_used.map(|p| clean_windows_path(&p)),
        texts,
        textures,
        media,
        region_protections,
        original_bugs,
        notes,
        dossier: GameTechnicalDossier::default(),
    };
    dec.dossier = build_dossier_from_deconstruction(source_path, &dec);
    dec
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn push_unique_str(vec: &mut Vec<String>, val: impl Into<String>) {
    let s = sanitize_no_emdash(&val.into()).trim().to_string();
    if !s.is_empty() && !vec.contains(&s) {
        vec.push(s);
    }
}

fn quick_sha256_short(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let limit = (meta.len() as usize).min(65536);
    let mut buf = vec![0u8; limit];
    let n = f.read(&mut buf).ok()?;
    let mut h = Sha256::new();
    h.update(&buf[..n]);
    h.update(meta.len().to_le_bytes());
    let hex = format!("{:x}", h.finalize());
    Some(hex[..12].to_ascii_uppercase())
}

fn compute_dir_size_limited(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            seen += 1;
            if seen > 4000 {
                return total;
            }
            let p = entry.path();
            if p.is_dir() {
                stack.push(p);
            } else if let Ok(m) = entry.metadata() {
                total = total.saturating_add(m.len());
            }
        }
    }
    total
}

pub fn build_dossier_from_deconstruction(source_path: &Path, dec: &DeconstructResult) -> GameTechnicalDossier {
    let prof = crate::platforms::profile_for_platform(&dec.platform);
    let file_size_bytes = if dec.is_file {
        fs::metadata(source_path).map(|m| m.len()).unwrap_or(0)
    } else {
        compute_dir_size_limited(source_path)
    };
    let mut compression = Vec::new();
    let mut packers = Vec::new();
    let mut format_or_mapper = String::new();
    let mut checksum_status = String::new();
    let mut banks_count = 0usize;
    let mut pointer_tables_count = 0usize;
    let mut virtual_files_count = 0usize;
    let mut free_space_bytes = 0u64;
    let mut free_space_regions = 0usize;
    let mut containers_found = Vec::new();

    if let Some(ref rep) = dec.re_report {
        format_or_mapper = rep.format_name.clone();
        checksum_status = rep.checksum_status.clone();
        banks_count = rep.banks.len();
        pointer_tables_count = rep.pointer_tables.len();
        virtual_files_count = rep.virtual_files.len();
        free_space_regions = rep.free_space_regions.len();
        free_space_bytes = rep.free_space_regions.iter().map(|r| r.length as u64).sum();
        for c in &rep.compression_blocks {
            push_unique_str(&mut compression, c);
        }
        for pk in &rep.packers_detected {
            push_unique_str(&mut packers, pk);
        }
        for vf in &rep.virtual_files {
            let low = vf.path.to_ascii_lowercase();
            for (ext, lbl) in [
                (".xld", "XLD"), (".pak", "PAK"), (".mix", "MIX"), (".gff", "GFF"),
                (".dax", "DAX"), (".bsa", "BSA"), (".wad", "WAD"), (".grp", "GRP"),
                (".res", "RES"), (".rtx", "RTX"), (".lbm", "IFF-LBM"), (".pcx", "PCX"),
                (".iso", "ISO-CD"), (".cue", "CUE/BIN"), (".dat", "DAT"),
            ] {
                if low.ends_with(ext) {
                    push_unique_str(&mut containers_found, lbl);
                }
            }
        }
    }

    let mut encodings = Vec::new();
    let mut texts_fixed_slot = 0usize;
    let mut texts_variable_or_compressed = 0usize;
    for t in &dec.texts {
        push_unique_str(&mut encodings, &t.encoding);
        if t.max_bytes.unwrap_or(0) > 0 && t.offset.is_some() {
            texts_fixed_slot += 1;
        } else {
            texts_variable_or_compressed += 1;
        }
    }
    let mut texture_formats = Vec::new();
    for tx in &dec.textures {
        push_unique_str(&mut texture_formats, &tx.format);
    }

    let mut processing_notes = Vec::new();
    let ext_low = source_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if matches!(ext_low.as_str(), "zip" | "dosz" | "7z" | "rar" | "iso" | "chd" | "rvz" | "wbfs" | "nsp" | "xci") {
        push_unique_str(&mut processing_notes, "Исходник упакован в архив/образ: прямая запись поверх недоступна, для сборки распакуйте целевой файл или используйте экспортированный manifest JSON.");
    }
    if texts_variable_or_compressed > 0 && texts_fixed_slot == 0 && !dec.texts.is_empty() {
        push_unique_str(&mut processing_notes, "Тексты хранятся в сжатом потоке или строковых файлах без фиксированного байтового лимита: для вшивания потребуется рекомпрессия блока или патчер движка.");
    }
    if encodings.iter().any(|e| e == "VRC7-JP" || e == "VRC7-RU") {
        push_unique_str(&mut processing_notes, "Konami VRC7 (Lagrange Point): слоты Bank 46/47 фиксированы, сюжетные блоки упакованы в 6-bit поток со словарем на 192 записи.");
    }
    if !compression.is_empty() {
        push_unique_str(&mut processing_notes, format!("Обнаружено сжатие: {}.", compression.join(", ")));
    }
    if !packers.is_empty() {
        push_unique_str(&mut processing_notes, format!("Обнаружены пакеры/защита: {}.", packers.join(", ")));
    }
    if free_space_bytes > 0 {
        push_unique_str(&mut processing_notes, format!("Свободное место для переноса длинных строк: {} ({} блоков).", format_bytes_human(free_space_bytes), free_space_regions));
    }
    if dec.region_protections.len() > 0 {
        push_unique_str(&mut processing_notes, format!("Найдены региональные ограничения/защита: {}.", dec.region_protections.len()));
    }
    if dec.original_bugs.len() > 0 {
        push_unique_str(&mut processing_notes, format!("Найдены известные баги 1G: {}.", dec.original_bugs.len()));
    }
    if let Some(ref ri) = dec.rom_info {
        if ri.contains("ISO 9660") {
            push_unique_str(&mut processing_notes, "Содержит CD-образ ISO 9660: проверьте озвучку, ролики и ресурсы внутри образа.");
        }
    }

    GameTechnicalDossier {
        title: dec.title.clone(),
        source_path: clean_windows_path(source_path),
        is_file: dec.is_file,
        file_size_bytes,
        file_size_human: format_bytes_human(file_size_bytes),
        sha256_short: quick_sha256_short(source_path),
        category: prof.category.to_string(),
        platform: dec.platform.clone(),
        cpu: prof.cpu.to_string(),
        endianness: prof.endianness.to_string(),
        disasm_arch: prof.disasm_arch.to_string(),
        engine: dec.engine.clone(),
        format_or_mapper: if format_or_mapper.is_empty() { dec.rom_info.clone().unwrap_or_default() } else { format_or_mapper },
        compression,
        packers,
        encodings,
        checksum_status,
        banks_count,
        pointer_tables_count,
        virtual_files_count,
        free_space_bytes,
        free_space_regions,
        texts_total: dec.texts.len(),
        texts_fixed_slot,
        texts_variable_or_compressed,
        textures_count: dec.textures.len(),
        texture_formats,
        media_count: dec.media.len(),
        region_locks_count: dec.region_protections.len(),
        original_bugs_count: dec.original_bugs.len(),
        recommended_cores: prof.cores.iter().map(|s| (*s).to_string()).collect(),
        containers_found,
        processing_notes,
    }
}

fn probe_fast_game_dossier_inner(path: &Path, probe_huge_header: bool) -> BatchEntry {
    let is_file = path.is_file();
    let title = crate::target_resolver::clean_title_from_path(path);
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let is_zip_ext = is_file && matches!(ext.as_str(), "zip" | "dosz");
    // Avoid triple-opening every ZIP in batch mode: derive platform/engine inside the single ZIP open below.
    let mut platform = if is_zip_ext && !probe_huge_header {
        crate::platforms::detect_platform_from_path(path, Some(path)).name
    } else {
        detect_platform(path, if is_file { Some(path) } else { None })
    };
    let mut engine = if is_zip_ext && !probe_huge_header {
        "Archive".to_string()
    } else {
        detect_engine(path, if is_file { Some(path) } else { None })
    };
    let file_size_bytes = if is_file {
        fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    } else {
        compute_dir_size_limited(path)
    };
    let mut compression = Vec::new();
    let mut packers = Vec::new();
    let mut encodings = Vec::new();
    let mut containers_found = Vec::new();
    let mut processing_notes = Vec::new();
    let mut format_or_mapper = String::new();
    let mut checksum_status = String::new();
    let mut virtual_files_count = 0usize;
    let mut has_huge_disc = false;

    if is_zip_ext {
        push_unique_str(&mut compression, ext.to_ascii_uppercase());
        if let Ok(f) = fs::File::open(path) {
            if let Ok(mut zip) = zip::ZipArchive::new(f) {
                virtual_files_count = zip.len();
                let mut has_exo = false;
                let mut has_exe_or_com = false;
                let mut has_dos_companion = false;
                let mut huge_idx: Option<usize> = None;

                let mut inspect_name = |raw_name: &str, idx_opt: Option<usize>| {
                    if raw_name.ends_with('/') || raw_name.ends_with('\\') {
                        return;
                    }
                    let nm = raw_name.to_ascii_lowercase();
                    let base = nm.rsplit(['/', '\\']).next().unwrap_or(&nm);
                    if nm.ends_with(".exo") {
                        has_exo = true;
                    }
                    if base.ends_with(".exe") || base.ends_with(".com") {
                        has_exe_or_com = true;
                    }
                    if base.ends_with(".bat") || base.ends_with(".dat") || base.ends_with(".drv") || base.ends_with(".cfg") {
                        has_dos_companion = true;
                    }
                    if nm.ends_with(".iso") || nm.ends_with(".cue") || nm.ends_with(".rvz") || nm.ends_with(".chd")
                        || ((nm.contains("/cd/") || nm.contains("\\cd\\")) && (nm.ends_with(".bin") || nm.ends_with(".img")))
                    {
                        has_huge_disc = true;
                        push_unique_str(&mut containers_found, "CD/DISC");
                        if huge_idx.is_none() && idx_opt.is_some() && !nm.ends_with(".cue") {
                            huge_idx = idx_opt;
                        }
                    }
                    for (e, lbl) in [
                        (".xld", "XLD"), (".pak", "PAK"), (".mix", "MIX"), (".gff", "GFF"),
                        (".dax", "DAX"), (".bsa", "BSA"), (".wad", "WAD"), (".grp", "GRP"),
                        (".res", "RES"), (".rtx", "RTX"), (".lbm", "IFF-LBM"), (".pcx", "PCX"),
                        (".z3", "Z3"), (".z4", "Z4"), (".z5", "Z5"), (".z6", "Z6"), (".z8", "Z8"),
                        (".cue", "CUE"), (".iso", "ISO"),
                    ] {
                        if nm.ends_with(e) {
                            push_unique_str(&mut containers_found, lbl);
                        }
                    }
                    if base == "dos4gw.exe" || base == "dos4gw_.exe" {
                        push_unique_str(&mut packers, "DOS/4GW");
                    } else if base == "cwsdpmi.exe" {
                        push_unique_str(&mut packers, "CWSDPMI");
                    }
                };

                if probe_huge_header {
                    // Single-game mode: scan central directory, then probe only the first large disc entry.
                    for i in 0..zip.len().min(400) {
                        if let Ok(entry) = zip.by_index(i) {
                            let is_big = entry.size() > 64 * 1024 * 1024;
                            let nm = entry.name().to_string();
                            inspect_name(&nm, if is_big { Some(i) } else { None });
                        }
                    }
                    if let Some(hi) = huge_idx {
                        if let Ok(entry) = zip.by_index(hi) {
                            let nm = entry.name().to_ascii_lowercase();
                            use std::io::Read;
                            let mut head = Vec::with_capacity(65536);
                            if entry.take(65536).read_to_end(&mut head).is_ok() && !head.is_empty() {
                                if let Some((gk, gl, _, _, _)) = re_workbench::parse_gc_wii_disc_or_rvz(&head, &nm) {
                                    format_or_mapper = format!("{gk} ({gl})");
                                } else if let Some(chd) = re_workbench::parse_chd_header(&head) {
                                    format_or_mapper = chd;
                                } else if let Some(iso) = re_workbench::Iso9660Image::parse(&head) {
                                    format_or_mapper = format!("{} | {} | {}B", iso.disc_kind, iso.volume_id, iso.sector_size);
                                }
                            }
                        }
                    }
                } else {
                    // Fast batch mode: purely in-memory Central Directory names (zero random disk seeks!).
                    for nm in zip.file_names().take(500) {
                        inspect_name(nm, None);
                    }
                }

                let is_dos_zip = has_exo
                    || !packers.is_empty()
                    || containers_found.iter().any(|c| matches!(c.as_str(), "XLD" | "GFF" | "DAX" | "MIX" | "BSA" | "Z3" | "Z4" | "Z5" | "Z6" | "Z8"))
                    || (has_exe_or_com && has_dos_companion);
                if is_dos_zip {
                    if matches!(platform.as_str(), "Archive" | "Universal" | "Unknown") {
                        platform = "MS-DOS".to_string();
                    }
                    engine = "MS-DOS / eXoDOS".to_string();
                }
                if has_exo {
                    push_unique_str(&mut processing_notes, "Пакет eXoDOS (.exo): отфильтруются драйверы звука и служебные BAT.");
                }
                if has_huge_disc && format_or_mapper.is_empty() {
                    push_unique_str(&mut processing_notes, "Внутри архива найден крупный CD/DISC образ (при открытии будет считан заголовок 64 КБ).");
                }
                if containers_found.iter().any(|c| c == "XLD") {
                    push_unique_str(&mut compression, "Blue Byte XLD");
                }
                if containers_found.iter().any(|c| c == "PAK") {
                    push_unique_str(&mut compression, "Westwood PAK / CPS");
                }
                if containers_found.iter().any(|c| c == "GFF") {
                    push_unique_str(&mut compression, "GFFI / GPL");
                }
                if containers_found.iter().any(|c| c == "DAX") {
                    push_unique_str(&mut compression, "DAX Signed-RLE");
                }
                if containers_found.iter().any(|c| c == "IFF-LBM") {
                    push_unique_str(&mut compression, "ByteRun1 PackBits");
                }
                if format_or_mapper.is_empty() {
                    format_or_mapper = format!("{} Archive ({} entries)", ext.to_ascii_uppercase(), virtual_files_count);
                }
                push_unique_str(&mut encodings, "ASCII / CP866 / CP1251");
                push_unique_str(&mut processing_notes, "Для прямой сборки сначала распакуйте нужный файл из архива.");
            } else {
                checksum_status = "INVALID ZIP".to_string();
                push_unique_str(&mut processing_notes, "Не удалось прочитать центральный каталог ZIP.");
            }
        }
    } else if is_file && file_size_bytes > 0 && file_size_bytes <= 16 * 1024 * 1024 {
        if let Ok(raw) = fs::read(path) {
            if let Some((ni, _, _)) = rom_engines::parse_nes_header(&raw) {
                format_or_mapper = ni.mapper_or_layout;
                if raw.len() == 524_304 && ((raw[6] >> 4) | (raw[7] & 0xF0)) == 85 {
                    push_unique_str(&mut compression, "VRC7 6-bit + 192-Dict");
                    push_unique_str(&mut encodings, "VRC7-JP/RU");
                }
            } else if raw.starts_with(b"MZ") {
                format_or_mapper = "DOS MZ Executable".to_string();
                push_unique_str(&mut encodings, "ASCII / CP866");
            } else if raw.starts_with(b"PS-X EXE") {
                format_or_mapper = "PlayStation PS-X EXE".to_string();
                push_unique_str(&mut encodings, "Shift-JIS / ASCII");
            } else if raw.starts_with(b"XLD0I\0") {
                format_or_mapper = "Blue Byte XLD".to_string();
                push_unique_str(&mut compression, "XLD0I");
            } else if raw.starts_with(b"GFFI") {
                format_or_mapper = "SSI GFFI".to_string();
                push_unique_str(&mut compression, "GPL Mode 2 ROR-2");
            } else if let Some((gk, gl, _, _, _)) = re_workbench::parse_gc_wii_disc_or_rvz(&raw, &title) {
                format_or_mapper = format!("{gk} ({gl})");
            }
        }
    } else if is_file && file_size_bytes > 16 * 1024 * 1024 {
        use std::io::Read;
        if let Ok(mut f) = fs::File::open(path) {
            let mut head = vec![0u8; 65536];
            if let Ok(n) = f.read(&mut head) {
                head.truncate(n);
                if let Some((gk, gl, _, _, _)) = re_workbench::parse_gc_wii_disc_or_rvz(&head, &title) {
                    format_or_mapper = format!("{gk} ({gl})");
                } else if let Some(chd) = re_workbench::parse_chd_header(&head) {
                    format_or_mapper = chd;
                } else if let Some(iso) = re_workbench::Iso9660Image::parse(&head) {
                    format_or_mapper = format!("{} | {} | {}B", iso.disc_kind, iso.volume_id, iso.sector_size);
                }
            }
        }
    } else if !is_file {
        if let Some(pb) = crate::target_resolver::find_primary_build(path) {
            let inner = probe_fast_game_dossier_inner(&pb, probe_huge_header);
            format_or_mapper = inner.format_or_mapper;
            compression = inner.compression;
            packers = inner.packers;
            encodings = inner.encodings;
            if let Some(d) = inner.dossier {
                containers_found = d.containers_found;
                virtual_files_count = d.virtual_files_count;
                checksum_status = d.checksum_status;
                processing_notes = d.processing_notes;
            }
        }
    }

    let prof = crate::platforms::profile_for_platform(&platform);
    if encodings.is_empty() {
        push_unique_str(&mut encodings, prof.default_encoding);
    }
    if format_or_mapper.is_empty() {
        format_or_mapper = if is_file { ext.to_ascii_uppercase() } else { "Project Directory".to_string() };
    }

    let dossier = GameTechnicalDossier {
        title: title.clone(),
        source_path: clean_windows_path(path),
        is_file,
        file_size_bytes,
        file_size_human: format_bytes_human(file_size_bytes),
        sha256_short: if probe_huge_header { quick_sha256_short(path) } else { None },
        category: prof.category.to_string(),
        platform: platform.clone(),
        cpu: prof.cpu.to_string(),
        endianness: prof.endianness.to_string(),
        disasm_arch: prof.disasm_arch.to_string(),
        engine: engine.clone(),
        format_or_mapper: format_or_mapper.clone(),
        compression: compression.clone(),
        packers: packers.clone(),
        encodings: encodings.clone(),
        checksum_status,
        banks_count: 0,
        pointer_tables_count: 0,
        virtual_files_count,
        free_space_bytes: 0,
        free_space_regions: 0,
        texts_total: 0,
        texts_fixed_slot: 0,
        texts_variable_or_compressed: 0,
        textures_count: 0,
        texture_formats: Vec::new(),
        media_count: 0,
        region_locks_count: 0,
        original_bugs_count: 0,
        recommended_cores: prof.cores.iter().map(|s| (*s).to_string()).collect(),
        containers_found: containers_found.clone(),
        processing_notes: processing_notes.clone(),
    };

    BatchEntry {
        name: title,
        path: clean_windows_path(path),
        platform,
        status: "ready".to_string(),
        level: None,
        score: None,
        issues_count: 0,
        category: prof.category.to_string(),
        engine,
        cpu: prof.cpu.to_string(),
        endianness: prof.endianness.to_string(),
        format_or_mapper,
        compression,
        packers,
        encodings,
        file_size_human: dossier.file_size_human.clone(),
        texts_count: None,
        textures_count: None,
        containers_summary: containers_found.join(", "),
        notes: processing_notes.join(" "),
        dossier: Some(dossier),
    }
}

pub fn probe_fast_game_dossier(path: &Path) -> BatchEntry {
    probe_fast_game_dossier_inner(path, true)
}

pub fn probe_batch_dossiers(targets: &[PathBuf], max_items: usize) -> Vec<BatchEntry> {
    let fast_batch = targets.len() > 20;
    targets
        .iter()
        .take(max_items)
        .map(|p| probe_fast_game_dossier_inner(p, !fast_batch))
        .collect()
}

pub fn format_dossier_markdown(d: &GameTechnicalDossier) -> String {
    let mut s = String::new();
    s.push_str(&format!("# Технический паспорт: {}\n\n", d.title));
    s.push_str(&format!("- Путь: `{}`\n", d.source_path));
    s.push_str(&format!("- Размер: {} ({} B)\n", d.file_size_human, d.file_size_bytes));
    if let Some(ref h) = d.sha256_short {
        s.push_str(&format!("- SHA256 (short): `{h}`\n"));
    }
    s.push_str(&format!("- Категория / Платформа: {} / {}\n", d.category, d.platform));
    s.push_str(&format!("- CPU / Порядок байт / Дизассемблер: {} / {} / {}\n", d.cpu, d.endianness, d.disasm_arch));
    s.push_str(&format!("- Движок: {}\n", d.engine));
    s.push_str(&format!("- Формат / Маппер: {}\n", d.format_or_mapper));
    s.push_str(&format!("- Сжатие: {}\n", if d.compression.is_empty() { "не обнаружено".to_string() } else { d.compression.join(", ") }));
    s.push_str(&format!("- Пакеры: {}\n", if d.packers.is_empty() { "не обнаружены".to_string() } else { d.packers.join(", ") }));
    s.push_str(&format!("- Кодировки: {}\n", if d.encodings.is_empty() { "-".to_string() } else { d.encodings.join(", ") }));
    if !d.checksum_status.is_empty() {
        s.push_str(&format!("- Контрольная сумма: {}\n", d.checksum_status));
    }
    s.push_str(&format!(
        "- Структура: банков {}, таблиц указателей {}, виртуальных файлов {}, свободного места {} ({} блоков)\n",
        d.banks_count, d.pointer_tables_count, d.virtual_files_count, format_bytes_human(d.free_space_bytes), d.free_space_regions
    ));
    s.push_str(&format!(
        "- Ресурсы: строк {} (фиксир. {}, сжатых/перемен. {}), текстур {}, медиа {}, защит {}, багов 1G {}\n",
        d.texts_total, d.texts_fixed_slot, d.texts_variable_or_compressed, d.textures_count, d.media_count, d.region_locks_count, d.original_bugs_count
    ));
    if !d.containers_found.is_empty() {
        s.push_str(&format!("- Контейнеры: {}\n", d.containers_found.join(", ")));
    }
    if !d.recommended_cores.is_empty() {
        s.push_str(&format!("- Рекомендуемые ядра RetroArch: {}\n", d.recommended_cores.join(", ")));
    }
    if !d.processing_notes.is_empty() {
        s.push_str("\n## Заметки для дальнейшей обработки\n");
        for n in &d.processing_notes {
            s.push_str(&format!("- {n}\n"));
        }
    }
    sanitize_no_emdash(&s)
}

pub fn format_batch_dossier_markdown(items: &[BatchEntry]) -> String {
    let mut s = String::new();
    s.push_str(&format!("# Сводка пачки игр ({})\n\n", items.len()));
    s.push_str("| Игра | Платформа | Движок | Формат / Маппер | Сжатие / Пакеры | Кодировки | Размер | Контейнеры |\n");
    s.push_str("| --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for it in items {
        let comp_pk = [it.compression.join(", "), it.packers.join(", ")]
            .into_iter()
            .filter(|x| !x.is_empty())
            .collect::<Vec<_>>()
            .join(" / ");
        s.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            it.name.replace('|', "/"),
            it.platform,
            it.engine,
            it.format_or_mapper.replace('|', "/"),
            if comp_pk.is_empty() { "-" } else { &comp_pk },
            if it.encodings.is_empty() { "-".to_string() } else { it.encodings.join(", ") },
            if it.file_size_human.is_empty() { "-" } else { &it.file_size_human },
            if it.containers_summary.is_empty() { "-" } else { &it.containers_summary },
        ));
    }
    sanitize_no_emdash(&s)
}

fn find_first_tbl(dir: &Path) -> Option<PathBuf> {
    let candidates = [
        dir.to_path_buf(),
        dir.join("WORK"),
        dir.join("tables"),
        dir.join("scripts"),
    ];
    for c in &candidates {
        let Ok(rd) = fs::read_dir(c) else { continue };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in &entries {
            if p.is_file() && p.extension().and_then(|x| x.to_str()).map(|x| x.eq_ignore_ascii_case("tbl")).unwrap_or(false) {
                return Some(p.clone());
            }
        }
        for p in &entries {
            let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if p.is_file() && low.contains("charmap") && low.ends_with(".json") {
                return Some(p.clone());
            }
        }
    }
    None
}

fn find_project_script_jsons(proj_dir: &Path) -> Vec<PathBuf> {
    let mut hits = Vec::new();
    let search_dirs = [proj_dir.join("WORK"), proj_dir.join("translated"), proj_dir.join("scripts")];
    for sd in &search_dirs {
        let Ok(rd) = fs::read_dir(sd) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
            if low.ends_with(".json")
                && (low.contains("texts")
                    || low.contains("_lqa")
                    || low.contains("mess")
                    || low.contains("script")
                    || low.contains("dialog"))
                && !low.contains("report")
                && !low.contains("catalog")
                && !low.contains("spec")
                && !low.contains("patch")
                && fs::metadata(&p).map(|m| m.len() <= 8 * 1024 * 1024).unwrap_or(false)
            {
                hits.push(p);
            }
        }
    }
    hits.sort_by_key(|p| {
        let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if low.contains("texts_ru") || low.contains("_texts.json") {
            0
        } else if low.contains("mess") || low.contains("final") {
            1
        } else {
            2
        }
    });
    hits
}

fn walk_project_assets(
    dir: &Path,
    depth: u8,
    struct_files: &mut Vec<PathBuf>,
    tex_files: &mut Vec<PathBuf>,
    media_files: &mut Vec<PathBuf>,
    unity_files: &mut Vec<PathBuf>,
    rpa_files: &mut Vec<PathBuf>,
    rgss_files: &mut Vec<PathBuf>,
    special_bin_files: &mut Vec<PathBuf>,
    rom_candidates: &mut Vec<PathBuf>,
) {
    if depth > 4 || !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        let low = name.to_ascii_lowercase();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if matches!(low.as_str(), "backups" | "reports" | "fix_packets" | "node_modules" | "target" | "__pycache__" | "captures" | "originals" | "baseline") {
                continue;
            }
            walk_project_assets(&p, depth + 1, struct_files, tex_files, media_files, unity_files, rpa_files, rgss_files, special_bin_files, rom_candidates);
        } else if p.is_file() {
            let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            if TEXT_STRUCT_EXTS.contains(&ext.as_str())
                && !matches!(low.as_str(), "package.json" | "tsconfig.json" | "settings.json" | "metrics.json" | "layout_spec.json" | "logo_registry.json" | "emulator.json" | "glossary.json" | "quality_report.json" | "regression_cases.json" | "preview_approvals.json" | "palette_exceptions.json" | "vanilla_bugfix_audit.json" | "input_and_branding.json" | "literary_audit.json" | "puzzle_audit.json" | "qa_check_history.json")
            {
                if fs::metadata(&p).map(|m| m.len() <= 8 * 1024 * 1024).unwrap_or(false) {
                    struct_files.push(p);
                }
            } else if TEX_EXTS.contains(&ext.as_str()) {
                tex_files.push(p);
            } else if VIDEO_EXTS.contains(&ext.as_str()) || AUDIO_EXTS.contains(&ext.as_str()) {
                media_files.push(p);
            } else if matches!(ext.as_str(), "assets" | "bundle" | "unity3d") {
                unity_files.push(p);
            } else if ext == "rpa" {
                rpa_files.push(p);
            } else if matches!(ext.as_str(), "rxdata" | "rvdata" | "rvdata2") {
                rgss_files.push(p);
            } else if matches!(ext.as_str(), "locres" | "pck" | "strings" | "dlstrings" | "ilstrings" | "asar" | "dax" | "gff" | "bsa" | "wad" | "grp" | "pak" | "msbt" | "sarc" | "szs" | "wilay" | "tim" | "pcx" | "z3" | "z4" | "z5" | "z6" | "z8") || matches!(low.as_str(), "data.win" | "nscript.dat" | "gamepc" | "text.rsc") {
                special_bin_files.push(p);
            } else if matches!(ext.as_str(), "nes" | "unf" | "fds" | "sfc" | "smc" | "gen" | "md" | "smd" | "32x" | "sms" | "gg" | "gb" | "gbc" | "gba" | "nds" | "dsi" | "z64" | "n64" | "v64" | "pce" | "sgx" | "exe" | "com" | "ovr" | "ovl" | "psx" | "cue") {
                rom_candidates.push(p);
            }
        }
    }
}

pub fn is_dos_driver_or_system_noise(entry_path: &str) -> bool {
    let norm = format!("/{}", entry_path.replace('\\', "/").to_ascii_lowercase());
    const NOISE_DIRS: &[&str] = &[
        "/ultrasnd/", "/drivers/", "/gus/", "/sb16/", "/mt32/", "/sc55/", "/midi/",
        "/adlib/", "/installer/", "/floppy/", "/saves/", "/save/",
    ];
    if NOISE_DIRS.iter().any(|d| norm.contains(d)) {
        return true;
    }
    let fname = norm.rsplit('/').next().unwrap_or(&norm);
    const NOISE_FILES: &[&str] = &[
        "ultrasnd.ini", "ultramid.ini", "dig.ini", "mdi.ini", "dosbox.conf", "setup.ini",
        "setsound.cfg", "sound.cfg", "allegro.cfg", "default.cfg", "aildrvr.lst",
        "dos4gw.exe", "dos4gw_.exe", "dos32a.exe", "cwsdpmi.exe", "pmodew.exe",
        "univbe.exe", "setsound.exe", "setup.exe", "install.exe", "frotz.exe",
        "swapfix.com", "askecho.com", "nnansi.com", "hdinst.bat", "run.bat",
        "albilow.bat", "network.bat", "gus.bat", "mpscopy.exe", "cdspeed.exe",
        "fixboot.exe", "digplay.exe", "file_id.diz", "copying", "license.txt",
        "order.txt", "vendor.txt",
    ];
    if NOISE_FILES.contains(&fname) {
        return true;
    }
    const NOISE_EXTS: &[&str] = &[
        ".pat", ".mid", ".mdi", ".dig", ".drv", ".386", ".gus", ".bnk", ".opl",
        ".ad", ".pif", ".vmc", ".exo", ".swp", ".sav", ".ccd", ".sub", ".ico", ".bat", ".dll",
    ];
    NOISE_EXTS.iter().any(|e| fname.ends_with(e))
}

fn is_decorative_divider(trimmed: &str) -> bool {
    trimmed.len() >= 3
        && trimmed
            .chars()
            .all(|c| matches!(c, '=' | '-' | '*' | '_' | '~' | '+' | '#' | '|' | ' '))
        && trimmed.chars().any(|c| c != ' ')
}

fn is_list_item_start(trimmed: &str) -> bool {
    if trimmed.starts_with("- ")
        || trimmed.starts_with("* ")
        || trimmed.starts_with("+ ")
        || trimmed.starts_with("• ")
    {
        return true;
    }
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && i < 4 && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i + 1 < bytes.len() && (bytes[i] == b'.' || bytes[i] == b')') && bytes[i + 1] == b' ' {
        return true;
    }
    if bytes.starts_with(b"(") {
        let mut j = 1usize;
        while j < bytes.len() && j < 5 && bytes[j].is_ascii_digit() {
            j += 1;
        }
        if j > 1 && j + 1 < bytes.len() && bytes[j] == b')' && bytes[j + 1] == b' ' {
            return true;
        }
    }
    false
}

fn is_all_caps_heading(trimmed: &str) -> bool {
    let mut up = 0usize;
    let mut lo = 0usize;
    for ch in trimmed.chars() {
        if ch.is_uppercase() {
            up += 1;
        } else if ch.is_lowercase() {
            lo += 1;
        }
    }
    up >= 2 && lo == 0
}

pub fn extract_wrapped_text_paragraphs(txt: &str) -> Vec<(usize, usize, String)> {
    let raw_lines: Vec<&str> = txt.lines().collect();
    let mut out: Vec<(usize, usize, String)> = Vec::new();
    let mut cur = String::new();
    let mut cur_start = 0usize;
    let mut cur_end = 0usize;
    let mut prev_indent = 0usize;
    let mut prev_trimmed = String::new();

    let flush = |out: &mut Vec<(usize, usize, String)>, cur: &mut String, cs: usize, ce: usize| {
        let s = cur.trim();
        if s.chars().count() >= 2 {
            out.push((cs, ce, s.to_string()));
        }
        cur.clear();
    };

    for (idx, &raw_line) in raw_lines.iter().enumerate() {
        let ln = idx + 1;
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || is_decorative_divider(trimmed) {
            flush(&mut out, &mut cur, cur_start, cur_end);
            prev_trimmed.clear();
            continue;
        }
        let indent = raw_line.chars().take_while(|&c| c == ' ' || c == '\t').count();
        let next_is_underline = raw_lines[idx + 1..]
            .iter()
            .find(|l| !l.trim().is_empty())
            .map(|l| is_decorative_divider(l.trim()))
            .unwrap_or(false);
        let is_tabular = trimmed.contains("   ");
        let cur_starts_upper_or_bullet = is_list_item_start(trimmed)
            || trimmed.chars().next().map(|c| c.is_uppercase()).unwrap_or(false);

        let should_split = !cur.is_empty()
            && (is_list_item_start(trimmed)
                || indent.abs_diff(prev_indent) >= 4
                || is_all_caps_heading(&prev_trimmed)
                || (prev_trimmed.ends_with(':') && cur_starts_upper_or_bullet)
                || next_is_underline
                || is_tabular
                || (cur.len() >= 900
                    && matches!(prev_trimmed.chars().last(), Some('.') | Some('!') | Some('?'))));

        if should_split {
            flush(&mut out, &mut cur, cur_start, cur_end);
        }
        if cur.is_empty() {
            cur_start = ln;
            cur.push_str(trimmed);
        } else {
            cur.push(' ');
            cur.push_str(trimmed);
        }
        cur_end = ln;
        prev_indent = indent;
        prev_trimmed = trimmed.to_string();

        if next_is_underline {
            flush(&mut out, &mut cur, cur_start, cur_end);
            prev_trimmed.clear();
        }
    }
    flush(&mut out, &mut cur, cur_start, cur_end);
    out
}

fn extract_structured_file(path: &Path, base_dir: &Path, out: &mut Vec<StudioTextEntry>) {
    let rel = path
        .strip_prefix(base_dir)
        .map(|r| r.to_string_lossy().to_string())
        .unwrap_or_else(|_| path.file_name().unwrap_or_default().to_string_lossy().to_string());
    extract_structured_file_with_rel(path, &rel, out);
}

fn extract_structured_file_with_rel(path: &Path, rel: &str, out: &mut Vec<StudioTextEntry>) {
    if is_dos_driver_or_system_noise(rel) {
        return;
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let txt = if matches!(ext.as_str(), "txt" | "cfg" | "ini" | "msg" | "doc" | "hlp" | "eng" | "rus" | "ger" | "fre") {
        let Ok(raw) = fs::read(path) else { return };
        // Guard against binary OLE Word .doc files or binary .hlp/.msg blobs
        if raw.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) || raw.is_empty() {
            return;
        }
        let sample = &raw[..raw.len().min(4096)];
        let ctrl_cnt = sample
            .iter()
            .filter(|&&b| b < 0x09 || (0x0E..0x20).contains(&b))
            .count();
        if ctrl_cnt * 20 > sample.len() {
            return;
        }
        if std::str::from_utf8(&raw).is_ok() || raw.starts_with(&[0xEF, 0xBB, 0xBF]) || raw.starts_with(&[0xFF, 0xFE]) {
            read_text_bom_safe(path).unwrap_or_default()
        } else {
            re_workbench::decode_dos_cyr_auto(&raw).1
        }
    } else {
        let Ok(t) = read_text_bom_safe(path) else { return };
        t
    };

    match ext.as_str() {
        "json" => {
            if let Ok(val) = serde_json::from_str::<Value>(&txt) {
                extract_json_strings(&val, &rel, "", out);
            }
        }
        "po" | "pot" => {
            let mut cur_id = String::new();
            let mut cur_str = String::new();
            let mut cur_line = 0usize;
            let mut mode = 0u8;
            for (idx, line) in txt.lines().enumerate() {
                let l = line.trim();
                if let Some(rest) = l.strip_prefix("msgid ") {
                    if !cur_id.is_empty() {
                        push_text(out, &rel, &format!("L{cur_line}"), "UTF-8", &cur_id, &cur_str, "PO");
                    }
                    cur_id = unquote_po(rest);
                    cur_str.clear();
                    cur_line = idx + 1;
                    mode = 1;
                } else if let Some(rest) = l.strip_prefix("msgstr ") {
                    cur_str = unquote_po(rest);
                    mode = 2;
                } else if l.starts_with('"') && l.ends_with('"') {
                    let cont = unquote_po(l);
                    if mode == 1 { cur_id.push_str(&cont); } else if mode == 2 { cur_str.push_str(&cont); }
                } else {
                    mode = 0;
                }
            }
            if !cur_id.is_empty() {
                push_text(out, &rel, &format!("L{cur_line}"), "UTF-8", &cur_id, &cur_str, "PO");
            }
        }
        "rpy" => {
            if let Ok(re_rpy) = Regex::new(r#"^\s*(?:([A-Za-z0-9_]+)\s+)?"((?:\\.|[^"\\])+)"\s*$"#) {
                for (idx, line) in txt.lines().enumerate() {
                    if out.len() >= 2500 { break; }
                    if let Some(cap) = re_rpy.captures(line) {
                        let speaker = cap.get(1).map(|m| m.as_str()).unwrap_or("DIALOG");
                        let text = cap[2].replace("\\\"", "\"").replace("\\n", "\n");
                        if text.chars().count() >= 2 {
                            push_text(out, &rel, &format!("L{}:{speaker}", idx + 1), "UTF-8", &text, "", "RenPy");
                        }
                    }
                }
            }
        }
        "ks" => {
            for (idx, line) in txt.lines().enumerate() {
                if out.len() >= 2500 { break; }
                let t = line.trim();
                if t.is_empty() || t.starts_with(';') || t.starts_with('@') || t.starts_with('*') || t.starts_with('[') {
                    continue;
                }
                push_text(out, &rel, &format!("L{}", idx + 1), "UTF-8", t, "", "Kirikiri");
            }
        }
        "csv" | "tsv" => {
            let delim = if ext == "tsv" { '\t' } else { ',' };
            for (idx, line) in txt.lines().enumerate() {
                if out.len() >= 1500 {
                    break;
                }
                let cols: Vec<&str> = line.split(delim).collect();
                if cols.len() >= 2 {
                    let orig = cols[0].trim().trim_matches('"');
                    let tr = cols[1].trim().trim_matches('"');
                    if orig.chars().count() >= 2 {
                        push_text(out, &rel, &format!("row:{}", idx + 1), "UTF-8", orig, tr, &ext.to_ascii_uppercase());
                    }
                }
            }
        }
        "xml" => {
            if let Ok(re) = Regex::new(r#"(?s)<string\s+[^>]*name="([^"]+)"[^>]*>(.*?)</string>"#) {
                for cap in re.captures_iter(&txt) {
                    push_text(out, &rel, &cap[1], "UTF-8", &cap[2], "", "XML");
                }
            }
        }
        "txt" | "msg" | "doc" | "hlp" | "eng" | "rus" | "ger" | "fre" => {
            let ctx = ext.to_ascii_uppercase();
            for (s_ln, e_ln, para) in extract_wrapped_text_paragraphs(&txt) {
                if out.len() >= 1800 {
                    break;
                }
                let loc = if s_ln == e_ln {
                    format!("L{s_ln}")
                } else {
                    format!("L{s_ln}-L{e_ln}")
                };
                push_text(out, rel, &loc, "UTF-8", &para, "", &ctx);
            }
        }
        _ => {
            for (idx, line) in txt.lines().enumerate() {
                if out.len() >= 1500 {
                    break;
                }
                let trimmed = line.trim();
                if trimmed.len() >= 2 && !trimmed.starts_with('#') && !trimmed.starts_with("//") {
                    if let Some((k, v)) = trimmed.split_once('=') {
                        if !v.trim().is_empty() {
                            push_text(out, rel, k.trim(), "UTF-8", v.trim(), "", "KEYVAL");
                        }
                    }
                }
                let _ = idx;
            }
        }
    }
}

fn unquote_po(s: &str) -> String {
    s.trim()
        .trim_start_matches('"')
        .trim_end_matches('"')
        .replace("\\n", "\n")
        .replace("\\\"", "\"")
}

fn extract_json_strings(val: &Value, rel: &str, pointer: &str, out: &mut Vec<StudioTextEntry>) {
    if out.len() >= 2500 {
        return;
    }
    match val {
        Value::Object(map) => {
            // 1. RPG Maker MV/MZ event command objects: {"code": 401|102|402, "parameters": [...]}
            if let (Some(code), Some(params)) = (map.get("code").and_then(|c| c.as_u64()), map.get("parameters").and_then(|p| p.as_array())) {
                if code == 401 {
                    if let Some(line) = params.first().and_then(|x| x.as_str()) {
                        if !line.trim().is_empty() {
                            push_text(out, rel, pointer, "UTF-8", line, "", "RPGM-401");
                            return;
                        }
                    }
                } else if code == 102 {
                    if let Some(choices) = params.first().and_then(|x| x.as_array()) {
                        for (ci, ch) in choices.iter().enumerate() {
                            if let Some(cs) = ch.as_str() {
                                if !cs.trim().is_empty() {
                                    push_text(out, rel, &format!("{pointer}.choice[{ci}]"), "UTF-8", cs, "", "RPGM-102");
                                }
                            }
                        }
                        return;
                    }
                }
            }
            // 2. STORM LQA / bilingual pair schema:
            //    {"id": "...", "screen_role": "...", "source": "...", "text": "..."}
            //    {"orig"/"en"/"jp"/"source"/"original": ..., "ru"/"text"/"text_ru"/"translation"/"translated"/"target": ...}
            let entry_id = map.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let ctx = map
                .get("screen_role")
                .or_else(|| map.get("context"))
                .or_else(|| map.get("role"))
                .and_then(|x| x.as_str())
                .unwrap_or("JSON-PAIR");
            let loc = if !entry_id.is_empty() { entry_id.to_string() } else { pointer.to_string() };
            let orig_opt = map
                .get("source")
                .or_else(|| map.get("original"))
                .or_else(|| map.get("orig"))
                .or_else(|| map.get("en"))
                .or_else(|| map.get("jp"))
                .and_then(|x| x.as_str());
            let tr_opt = map
                .get("text")
                .or_else(|| map.get("ru"))
                .or_else(|| map.get("text_ru"))
                .or_else(|| map.get("translation"))
                .or_else(|| map.get("translated"))
                .or_else(|| map.get("target"))
                .and_then(|x| x.as_str());
            if let (Some(orig), Some(tr)) = (orig_opt, tr_opt) {
                if !orig.trim().is_empty() || !tr.trim().is_empty() {
                    push_text(out, rel, &loc, "UTF-8", orig, tr, ctx);
                    return;
                }
            }
            if !entry_id.is_empty() {
                if let Some(tr) = tr_opt {
                    if !tr.trim().is_empty() {
                        let has_cyr = tr.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
                        push_text(out, rel, &loc, "UTF-8", if has_cyr { "" } else { tr }, if has_cyr { tr } else { "" }, ctx);
                        return;
                    }
                }
            }
            // 3. RPG Maker MV/MZ database record fields
            let rpgm_keys = ["name", "nickname", "description", "profile", "message1", "message2", "message3", "message4", "gameTitle"];
            let is_rpgm_db = rel.to_ascii_lowercase().contains("data/") && rpgm_keys.iter().any(|k| map.contains_key(*k));
            for (k, v) in map {
                if is_rpgm_db && matches!(k.as_str(), "note" | "battlerName" | "characterName" | "faceName" | "iconIndex" | "traits" | "effects" | "meta") {
                    continue;
                }
                if matches!(k.as_str(), "game" | "schema" | "version" | "sha256" | "hash" | "screen_role") {
                    continue;
                }
                let np = if pointer.is_empty() { k.clone() } else { format!("{pointer}.{k}") };
                extract_json_strings(v, rel, &np, out);
            }
        }
        Value::Array(arr) => {
            for (idx, v) in arr.iter().enumerate() {
                extract_json_strings(v, rel, &format!("{pointer}[{idx}]"), out);
            }
        }
        Value::String(s) => {
            let trimmed = s.trim();
            if trimmed.chars().count() >= 2
                && !trimmed.starts_with("http://")
                && !trimmed.starts_with("https://")
                && !trimmed.ends_with(".png")
                && !trimmed.ends_with(".json")
                && trimmed.chars().any(|c| c.is_alphabetic())
            {
                let has_cyr = trimmed.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
                let (orig, tr) = if has_cyr { ("", trimmed) } else { (trimmed, "") };
                push_text(out, rel, pointer, "UTF-8", orig, tr, "JSON");
            }
        }
        _ => {}
    }
}

fn push_text(
    out: &mut Vec<StudioTextEntry>,
    source_file: &str,
    location: &str,
    encoding: &str,
    original: &str,
    translation: &str,
    context: &str,
) {
    if out.len() >= 2500 {
        return;
    }
    let id = format!("txt_{:05}", out.len() + 1);
    let eff_orig = if original.is_empty() { translation } else { original };
    out.push(StudioTextEntry {
        id,
        index: out.len() + 1,
        source_file: source_file.to_string(),
        location: location.to_string(),
        encoding: encoding.to_string(),
        offset: None,
        max_bytes: None,
        original: eff_orig.to_string(),
        translation: translation.to_string(),
        context: context.to_string(),
        status: if translation.trim().is_empty() { "untranslated" } else { "translated" }.to_string(),
        warnings: Vec::new(),
        byte_len: translation.len(),
        pointer_offset: None,
        pointer_width: None,
        pointer_base: None,
        pointer_be: false,
        container_path: None,
        review_state: String::new(),
    });
}

#[allow(dead_code)]
pub fn extract_binary_strings(
    path: &Path,
    bytes: &[u8],
    tbl: Option<&TblMap>,
    limit: usize,
    out: &mut Vec<StudioTextEntry>,
) {
    rom_engines::extract_smart_binary_strings(path, bytes, tbl, "auto", limit, out);
}

pub fn validate_text_entry(entry: &mut StudioTextEntry, tbl: Option<&TblMap>) {
    entry.warnings.clear();
    let tr = entry.translation.trim();
    if tr.is_empty() {
        entry.byte_len = 0;
        entry.status = "untranslated".to_string();
        return;
    }

    // Compute encoded byte length for every supported encoding
    entry.byte_len = rom_engines::encode_for_name(&entry.encoding, tr, tbl).len();

    let mut has_err = false;
    if let Some(max_b) = entry.max_bytes.filter(|&m| m > 0) {
        if entry.byte_len > max_b {
            entry.warnings.push(format!("Превышен лимит байт: {} > {}", entry.byte_len, max_b));
            has_err = true;
        }
    }
    if tr.contains('\u{2014}') || tr.contains('\u{2013}') || tr.contains('\u{2012}') || tr.contains('\u{2015}') {
        entry.warnings.push("Запрещенное тире (#2093): замените на '-'".to_string());
    }
    // Check placeholder / control-code parity (%s, %d, %1$s, {0}, {NAME}, [WAIT], [COLOR=RED], <br>)
    static RE_PH: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_ph = RE_PH.get_or_init(|| {
        Regex::new(r"%\d*\$?[sdifuxXoc]|\{[A-Za-z0-9_]+\}|\[[A-Z0-9_:/=\-]*[A-Z0-9][A-Z0-9_:/=\-]*\]|</?[A-Za-z0-9_]+>").unwrap()
    });
    let mut orig_ph: Vec<&str> = re_ph.find_iter(&entry.original).map(|m| m.as_str()).collect();
    let mut tr_ph: Vec<&str> = re_ph.find_iter(tr).map(|m| m.as_str()).collect();
    orig_ph.sort();
    tr_ph.sort();
    if orig_ph != tr_ph {
        entry.warnings.push(format!("Несовпадение плейсхолдеров: {:?} vs {:?}", orig_ph, tr_ph));
        has_err = true;
    }
    let orig_no_ph = re_ph.replace_all(&entry.original, " ");
    let tr_no_ph = re_ph.replace_all(tr, " ");
    // Mixed Cyrillic + Latin homoglyphs (run on text with placeholders stripped!)
    static RE_MIX: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_mix = RE_MIX.get_or_init(|| {
        Regex::new(r"[А-Яа-яЁё]+[A-Za-z]+|[A-Za-z]+[А-Яа-яЁё]+").unwrap()
    });
    if let Some(m) = re_mix.find(tr_no_ph.as_ref()) {
        entry.warnings.push(format!("Смешанный скрипт (#2211): {}", m.as_str()));
        has_err = true;
    }
    // CJK leftover
    if tr.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
        entry.warnings.push("Остатки CJK/каны (#2227)".to_string());
        has_err = true;
    }
    // Forbidden abbreviations
    for bad in ["ЗАЩ.", "СОПР.", "АТК.", "ХАР.", "ИНВ.", "НАСТР."] {
        if tr.contains(bad) {
            entry.warnings.push(format!("Сокращение (#2138): {bad}"));
        }
    }
    let orig_clean_len = orig_no_ph.trim().chars().count();
    let orig_len = orig_clean_len.max(1);
    let tr_len = tr_no_ph.trim().chars().count();
    let orig_has_cjk = entry
        .original
        .chars()
        .any(|c| ('\u{3040}'..='\u{30FF}').contains(&c) || ('\u{4E00}'..='\u{9FFF}').contains(&c));
    let max_ratio = if orig_has_cjk { 3.2 } else { 2.2 };
    if orig_clean_len >= 6 && tr_len as f32 / orig_len as f32 > max_ratio {
        entry.warnings.push(format!("Слишком длинный перевод ({tr_len} vs {orig_len})"));
    }

    entry.status = if has_err {
        "error".to_string()
    } else if !entry.warnings.is_empty() {
        "warning".to_string()
    } else {
        "translated".to_string()
    };
}

/// Pure-Rust NES/GB 2bpp CHR tile sheet decoder (16x16 tiles = 128x128 PNG)
pub fn decode_2bpp_sheet(data: &[u8]) -> RgbaImage {
    let tiles = (data.len() / 16).min(256);
    let rows = ((tiles + 15) / 16).max(1) as u32;
    let mut img = RgbaImage::from_pixel(128, rows * 8, Rgba([18, 14, 34, 255]));
    let palette = [
        Rgba([18, 14, 34, 255]),
        Rgba([96, 86, 138, 255]),
        Rgba([167, 139, 250, 255]),
        Rgba([248, 250, 252, 255]),
    ];
    for t in 0..tiles {
        let tx = ((t % 16) * 8) as u32;
        let ty = ((t / 16) * 8) as u32;
        let base = t * 16;
        for row in 0..8 {
            let p0 = data[base + row];
            let p1 = data[base + 8 + row];
            for col in 0..8 {
                let shift = 7 - col;
                let idx = (((p0 >> shift) & 1) | (((p1 >> shift) & 1) << 1)) as usize;
                img.put_pixel(tx + col as u32, ty + row as u32, palette[idx]);
            }
        }
    }
    img
}

/// Pure-Rust NES/GB 2bpp tile sheet re-encoder (maps pixel luminance back to 0..3)
pub fn encode_2bpp_sheet(img: &RgbaImage, expected_tiles: usize) -> Vec<u8> {
    let mut out = vec![0u8; expected_tiles * 16];
    let (w, h) = img.dimensions();
    for t in 0..expected_tiles {
        let tx = ((t % 16) * 8) as u32;
        let ty = ((t / 16) * 8) as u32;
        if ty + 8 > h || tx + 8 > w {
            break;
        }
        let base = t * 16;
        for row in 0..8 {
            let mut p0 = 0u8;
            let mut p1 = 0u8;
            for col in 0..8 {
                let px = img.get_pixel(tx + col as u32, ty + row as u32);
                let lum = 0.299 * px[0] as f32 + 0.587 * px[1] as f32 + 0.114 * px[2] as f32;
                let idx = if lum < 52.0 { 0 } else if lum < 120.0 { 1 } else if lum < 195.0 { 2 } else { 3 };
                let bit = 7 - col;
                p0 |= (idx & 1) << bit;
                p1 |= ((idx >> 1) & 1) << bit;
            }
            out[base + row] = p0;
            out[base + 8 + row] = p1;
        }
    }
    out
}

/// Pure-Rust 4bpp planar tile decoder (SNES/Genesis/GBA visual sheets)
pub fn decode_4bpp_sheet(data: &[u8]) -> RgbaImage {
    let tiles = (data.len() / 32).min(256);
    let rows = ((tiles + 15) / 16).max(1) as u32;
    let mut img = RgbaImage::from_pixel(128, rows * 8, Rgba([18, 14, 34, 255]));
    for t in 0..tiles {
        let tx = ((t % 16) * 8) as u32;
        let ty = ((t / 16) * 8) as u32;
        let base = t * 32;
        for row in 0..8 {
            let p0 = data[base + row * 2];
            let p1 = data[base + row * 2 + 1];
            let p2 = data[base + 16 + row * 2];
            let p3 = data[base + 16 + row * 2 + 1];
            for col in 0..8 {
                let s = 7 - col;
                let idx = ((p0 >> s) & 1)
                    | (((p1 >> s) & 1) << 1)
                    | (((p2 >> s) & 1) << 2)
                    | (((p3 >> s) & 1) << 3);
                let v = idx * 17;
                img.put_pixel(tx + col as u32, ty + row as u32, Rgba([v, v.saturating_add(12), v.saturating_add(28), 255]));
            }
        }
    }
    img
}

fn extract_rom_tiles(
    rom_path: &Path,
    platform: &str,
    bytes: &[u8],
    out_dir: &Path,
    out: &mut Vec<StudioTextureEntry>,
) {
    let ext = rom_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let fname = rom_path.file_name().unwrap_or_default().to_string_lossy().to_string();

    if ext == "nes" && bytes.len() >= 16 && &bytes[0..4] == b"NES\x1A" {
        let prg_sz = (bytes[4] as usize) * 16 * 1024;
        let chr_sz = (bytes[5] as usize) * 8 * 1024;
        let chr_start = 16 + prg_sz;
        if chr_sz > 0 && chr_start + chr_sz <= bytes.len() {
            let mut off = chr_start;
            let mut bank = 0usize;
            while off + 4096 <= chr_start + chr_sz && bank < 16 {
                let slice = &bytes[off..off + 4096];
                let img = decode_2bpp_sheet(slice);
                let out_png = out_dir.join(format!("nes_chr_{bank:02}.png"));
                if img.save(&out_png).is_ok() {
                    out.push(StudioTextureEntry {
                        id: format!("chr_{bank:02}"),
                        name: format!("NES CHR Bank #{bank:02} (0x{off:06X})"),
                        source_file: fname.clone(),
                        format: "nes_chr".to_string(),
                        rom_offset: Some(off as u64),
                        rom_byte_len: Some(4096),
                        width: img.width(),
                        height: img.height(),
                        original_png_path: clean_windows_path(&out_png),
                        edited_png_path: None,
                        original_url: None,
                        edited_url: None,
                        is_modified: false,
                    });
                }
                off += 4096;
                bank += 1;
            }
            return;
        }
    }

    // Generic GB/SNES/MD/GBA/MS-DOS tile bank preview (exact platform codec!)
    let is_dos_font = matches!(ext.as_str(), "fnt" | "fon") || fname.eq_ignore_ascii_case("rusfont.com");
    if is_dos_font && bytes.len() >= 1024 {
        let gh = if bytes.len() >= 4096 { 16 } else { 8 };
        let img = re_workbench::decode_1bpp_font_sheet(bytes, gh);
        let out_png = out_dir.join("dos_font_1bpp.png");
        if img.save(&out_png).is_ok() {
            out.push(StudioTextureEntry {
                id: "dos_fnt_00".to_string(),
                name: format!("VGA Font {gh}px ({fname})"),
                source_file: fname,
                format: "dos_1bpp".to_string(),
                rom_offset: Some(0),
                rom_byte_len: Some((bytes.len() / gh) * gh),
                width: img.width(),
                height: img.height(),
                original_png_path: clean_windows_path(&out_png),
                edited_png_path: None,
                original_url: None,
                edited_url: None,
                is_modified: false,
            });
            return;
        }
    }
    let tile_codec = if matches!(ext.as_str(), "gb" | "gbc" | "ws" | "wsc") || platform.contains("Game Boy") || platform.contains("WonderSwan") {
        "gb_2bpp"
    } else if matches!(ext.as_str(), "gen" | "md" | "smd" | "32x" | "sms" | "gg" | "ngp" | "ngc") || platform.contains("Genesis") || platform.contains("Master System") || platform.contains("Game Gear") {
        "md_4bpp"
    } else if matches!(ext.as_str(), "gba" | "nds" | "vb" | "vboy") || platform == "GBA" || platform.contains("Virtual Boy") {
        "gba_4bpp"
    } else if ext == "nes" {
        "nes_chr"
    } else {
        "snes_4bpp"
    };
    let is_2bpp = tile_codec == "nes_chr" || tile_codec == "gb_2bpp";
    let page_sz = if is_2bpp { 4096 } else { 8192 };
    let mut found = 0usize;
    let mut off = 0x200usize.min(bytes.len());
    while off + page_sz <= bytes.len() && found < 8 {
        let slice = &bytes[off..off + page_sz];
        let nonzero = slice.iter().filter(|b| **b != 0 && **b != 0xFF).count();
        if nonzero > page_sz / 4 && nonzero < page_sz * 9 / 10 {
            let img = match tile_codec {
                "gb_2bpp" => re_workbench::decode_2bpp_gb_sheet(slice),
                "nes_chr" => decode_2bpp_sheet(slice),
                "md_4bpp" => re_workbench::decode_4bpp_md_sheet(slice),
                "gba_4bpp" => re_workbench::decode_4bpp_gba_sheet(slice),
                _ => decode_4bpp_sheet(slice),
            };
            let out_png = out_dir.join(format!("tile_page_{found:02}.png"));
            if img.save(&out_png).is_ok() {
                out.push(StudioTextureEntry {
                    id: format!("tile_{found:02}"),
                    name: format!("Tile Bank #{found:02} (0x{off:06X})"),
                    source_file: fname.clone(),
                    format: tile_codec.to_string(),
                    rom_offset: Some(off as u64),
                    rom_byte_len: Some(page_sz),
                    width: img.width(),
                    height: img.height(),
                    original_png_path: clean_windows_path(&out_png),
                    edited_png_path: None,
                    original_url: None,
                    edited_url: None,
                    is_modified: false,
                });
                found += 1;
                off += page_sz;
                continue;
            }
        }
        off += page_sz;
    }
}

fn prepare_texture_preview(src: &Path, out_png: &Path) -> (u32, u32, bool) {
    if let Ok(img) = image::open(src) {
        let (w, h) = (img.width(), img.height());
        if img.save(out_png).is_ok() {
            return (w, h, true);
        }
        return (w, h, false);
    }
    (0, 0, false)
}

fn extract_unity_assets(
    python_exe: &str,
    files: &[PathBuf],
    out_dir: &Path,
    text_offset: usize,
    tex_offset: usize,
) -> (Vec<StudioTextEntry>, Vec<StudioTextureEntry>, Option<String>) {
    let mut texts = Vec::new();
    let mut textures = Vec::new();
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|p| {
        let low = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_ascii_lowercase();
        if low.contains("loc") || low == "resources.assets" { 0 } else if low.contains("sharedassets0") { 1 } else { 2 }
    });
    let first = &sorted[0];
    let py = r#"
import sys, json, os
src, out_dir = sys.argv[1], sys.argv[2]
res = {"texts": [], "textures": []}
try:
    import UnityPy
    env = UnityPy.load(src)
    for obj in env.objects:
        if obj.type.name == "TextAsset" and len(res["texts"]) < 400:
            data = obj.read()
            txt = getattr(data, "text", None) or getattr(data, "m_Script", None)
            if isinstance(txt, str) and len(txt.strip()) >= 4:
                res["texts"].append({"name": str(getattr(data, "name", "TextAsset")), "text": txt[:1200]})
        elif obj.type.name in ("Texture2D", "Sprite") and len(res["textures"]) < 48:
            data = obj.read()
            img = data.image
            if img is not None:
                nm = str(getattr(data, "name", f"tex_{len(res['textures'])}"))
                safe = "".join(c if c.isalnum() or c in "_-" else "_" for c in nm)[:48]
                fp = os.path.join(out_dir, f"unity_{len(res['textures']):02d}_{safe}.png")
                img.save(fp)
                res["textures"].append({"name": nm, "path": fp, "w": img.width, "h": img.height})
except Exception as e:
    res["error"] = str(e)
print(json.dumps(res, ensure_ascii=False))
"#;
    let mut cmd = std::process::Command::new(python_exe);
    cmd.arg("-c").arg(py).arg(first).arg(out_dir);
    configure_silent_std_command(&mut cmd);
    let Ok(out) = cmd.output() else {
        return (texts, textures, None);
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or("");
    let Ok(v) = serde_json::from_str::<Value>(line) else {
        return (texts, textures, None);
    };
    if let Some(arr) = v.get("texts").and_then(|x| x.as_array()) {
        for (i, it) in arr.iter().enumerate() {
            let nm = it.get("name").and_then(|x| x.as_str()).unwrap_or("TextAsset");
            let tx = it.get("text").and_then(|x| x.as_str()).unwrap_or("");
            texts.push(StudioTextEntry {
                id: format!("uty_{:05}", text_offset + i + 1),
                index: text_offset + i + 1,
                source_file: first.file_name().unwrap_or_default().to_string_lossy().to_string(),
                location: nm.to_string(),
                encoding: "UTF-8".to_string(),
                offset: None,
                max_bytes: None,
                original: tx.to_string(),
                translation: String::new(),
                context: "UNITY".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            });
        }
    }
    if let Some(arr) = v.get("textures").and_then(|x| x.as_array()) {
        for (i, it) in arr.iter().enumerate() {
            let nm = it.get("name").and_then(|x| x.as_str()).unwrap_or("tex");
            let fp = it.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let w = it.get("w").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            let h = it.get("h").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            textures.push(StudioTextureEntry {
                id: format!("utx_{:03}", tex_offset + i + 1),
                name: nm.to_string(),
                source_file: first.file_name().unwrap_or_default().to_string_lossy().to_string(),
                format: "unity_tex".to_string(),
                rom_offset: None,
                rom_byte_len: None,
                width: w,
                height: h,
                original_png_path: fp.to_string(),
                edited_png_path: None,
                original_url: None,
                edited_url: None,
                is_modified: false,
            });
        }
    }
    let note = if !texts.is_empty() || !textures.is_empty() {
        Some(format!("UnityPy: извлечено {} текстов и {} текстур.", texts.len(), textures.len()))
    } else {
        None
    };
    (texts, textures, note)
}

fn build_media_entry(idx: usize, path: &Path) -> StudioMediaEntry {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let kind = if VIDEO_EXTS.contains(&ext.as_str()) { "video" } else { "audio" }.to_string();
    let (dur, codec, res) = probe_media_ffprobe(path);
    let mut sub_path = None;
    let mut cues = Vec::new();
    for s_ext in SUB_EXTS {
        let cand = path.with_extension(s_ext);
        if cand.is_file() {
            cues = parse_subtitles(&cand);
            sub_path = Some(clean_windows_path(&cand));
            break;
        }
    }
    StudioMediaEntry {
        id: format!("med_{idx:03}"),
        name: path.file_name().unwrap_or_default().to_string_lossy().to_string(),
        kind,
        file_path: clean_windows_path(path),
        media_url: None,
        duration_s: dur,
        codec,
        resolution: res,
        subtitle_path: sub_path,
        cues,
        is_modified: false,
    }
}

fn probe_media_ffprobe(path: &Path) -> (f64, String, Option<String>) {
    let mut cmd = std::process::Command::new("ffprobe");
    cmd.args(["-v", "error", "-print_format", "json", "-show_format", "-show_streams"])
        .arg(path);
    configure_silent_std_command(&mut cmd);
    let Ok(out) = cmd.output() else {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("BIN").to_ascii_uppercase();
        return (0.0, ext, None);
    };
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("BIN").to_ascii_uppercase();
        return (0.0, ext, None);
    };
    let dur = v.get("format").and_then(|f| f.get("duration")).and_then(|d| d.as_str()).and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.0);
    let mut codec = String::new();
    let mut res = None;
    if let Some(streams) = v.get("streams").and_then(|s| s.as_array()) {
        for st in streams {
            if codec.is_empty() {
                codec = st.get("codec_name").and_then(|c| c.as_str()).unwrap_or("").to_ascii_uppercase();
            }
            if res.is_none() {
                if let (Some(w), Some(h)) = (st.get("width").and_then(|x| x.as_u64()), st.get("height").and_then(|x| x.as_u64())) {
                    res = Some(format!("{w}x{h}"));
                }
            }
        }
    }
    (dur, codec, res)
}

pub fn parse_subtitles(path: &Path) -> Vec<SubtitleCue> {
    let Ok(txt) = read_text_bom_safe(path) else { return Vec::new() };
    let mut cues = Vec::new();
    let normalized = txt.replace("\r\n", "\n").replace('\r', "\n");
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if matches!(ext.as_str(), "ass" | "ssa") || normalized.contains("[Events]") {
        for line in normalized.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("Dialogue:") {
                let mut fields = rest.splitn(10, ',');
                let _layer = fields.next();
                let Some(st_s) = fields.next() else { continue };
                let Some(en_s) = fields.next() else { continue };
                for _ in 0..6 {
                    let _ = fields.next();
                }
                let Some(raw_text) = fields.next() else { continue };
                let Some(start_ms) = parse_timecode_ms(st_s.trim()) else { continue };
                let Some(end_ms) = parse_timecode_ms(en_s.trim()) else { continue };
                let text = raw_text.replace(r"\N", "\n").replace(r"\n", "\n").trim().to_string();
                let mut cue = SubtitleCue {
                    index: cues.len() + 1,
                    start_ms,
                    end_ms,
                    original: text.clone(),
                    translation: if text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) { text } else { String::new() },
                    cps: 0.0,
                    warnings: Vec::new(),
                };
                validate_subtitle_cue(&mut cue);
                cues.push(cue);
            }
        }
        if !cues.is_empty() {
            return cues;
        }
    }
    for block in normalized.split("\n\n") {
        let lines: Vec<&str> = block.lines().map(|l| l.trim()).filter(|l| !l.is_empty()).collect();
        let Some(tc_idx) = lines.iter().position(|l| l.contains("-->")) else { continue };
        let parts: Vec<&str> = lines[tc_idx].split("-->").collect();
        if parts.len() != 2 {
            continue;
        }
        let Some(start_ms) = parse_timecode_ms(parts[0].trim()) else { continue };
        let Some(end_ms) = parse_timecode_ms(parts[1].trim().split_whitespace().next().unwrap_or("")) else { continue };
        let text = lines[tc_idx + 1..].join("\n");
        let mut cue = SubtitleCue {
            index: cues.len() + 1,
            start_ms,
            end_ms,
            original: text.clone(),
            translation: if text.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) { text } else { String::new() },
            cps: 0.0,
            warnings: Vec::new(),
        };
        validate_subtitle_cue(&mut cue);
        cues.push(cue);
    }
    cues
}

pub fn validate_subtitle_cue(cue: &mut SubtitleCue) {
    cue.warnings.clear();
    let dur_s = (cue.end_ms.saturating_sub(cue.start_ms) as f32 / 1000.0).max(0.1);
    let shown = if cue.translation.trim().is_empty() { &cue.original } else { &cue.translation };
    let char_count = shown.replace('\n', "").chars().count() as f32;
    cue.cps = (char_count / dur_s * 10.0).round() / 10.0;
    if cue.cps > 17.0 {
        cue.warnings.push(format!("CPS {:.1} > 17 (#77, #2212)", cue.cps));
    }
    if shown.lines().count() > 2 {
        cue.warnings.push("Более 2 строк в субтитре".to_string());
    }
    if dur_s < 1.0 {
        cue.warnings.push("Короткая реплика (< 1.0с)".to_string());
    }
    if dur_s > 7.0 {
        cue.warnings.push("Длинная реплика (> 7.0с)".to_string());
    }
}

fn parse_timecode_ms(tc: &str) -> Option<u64> {
    let clean = tc.trim().replace(',', ".");
    let parts: Vec<&str> = clean.split(':').collect();
    let (h, m, sec_part) = match parts.len() {
        3 => (parts[0].parse::<u64>().ok()?, parts[1].parse::<u64>().ok()?, parts[2]),
        2 => (0u64, parts[0].parse::<u64>().ok()?, parts[1]),
        _ => return None,
    };
    let (sec_s, ms_s) = sec_part.split_once('.').unwrap_or((sec_part, "0"));
    let s = sec_s.parse::<u64>().ok()?;
    let ms_digits: String = ms_s.chars().take(3).filter(|c| c.is_ascii_digit()).collect();
    let ms_pad = format!("{ms_digits:0<3}").parse::<u64>().ok()?;
    Some((h * 3600 + m * 60 + s) * 1000 + ms_pad)
}

pub fn format_srt(cues: &[SubtitleCue]) -> String {
    let fmt_tc = |ms: u64| {
        let h = ms / 3_600_000;
        let m = (ms % 3_600_000) / 60_000;
        let s = (ms % 60_000) / 1000;
        let r = ms % 1000;
        format!("{h:02}:{m:02}:{s:02},{r:03}")
    };
    let mut out = String::new();
    for (idx, cue) in cues.iter().enumerate() {
        let body = if cue.translation.trim().is_empty() { &cue.original } else { &cue.translation };
        out.push_str(&format!("{}\n{} --> {}\n{}\n\n", idx + 1, fmt_tc(cue.start_ms), fmt_tc(cue.end_ms), sanitize_no_emdash(body)));
    }
    out
}

pub fn scan_region_and_protection(platform: &str, path: &Path, bytes: &[u8]) -> Vec<RegionProtectionFinding> {
    let mut out = Vec::new();
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();

    // 1. SNES $213F PAL/NTSC hardware region lock check (#3053)
    if matches!(ext.as_str(), "sfc" | "smc") || platform.contains("SNES") {
        let mut pat_hits = Vec::new();
        for w in 0..bytes.len().saturating_sub(6) {
            if bytes[w] == 0xAD && bytes[w + 1] == 0x3F && bytes[w + 2] == 0x21 && bytes[w + 3] == 0x29 && bytes[w + 4] == 0x10 {
                pat_hits.push(BinaryPatchOp {
                    offset: (w + 4) as u64,
                    original_hex: "10".to_string(),
                    replacement_hex: "00".to_string(),
                    note: format!("SNES $213F AND #$10 -> AND #$00 (0x{:06X})", w + 4),
                });
                if pat_hits.len() >= 4 {
                    break;
                }
            }
        }
        if !pat_hits.is_empty() {
            out.push(RegionProtectionFinding {
                id: "snes_213f_lock".to_string(),
                kind: "region_lock".to_string(),
                platform: "SNES".to_string(),
                title: "Аппаратная проверка региона SNES ($213F PAL/NTSC)".to_string(),
                description: format!("Обнаружено {} обращений к регистру PPU2 $213F с маской bit 4 (AND #$10).", pat_hits.len()),
                where_loc: format!("{fname} @ {}", pat_hits[0].note),
                can_auto_patch: true,
                enabled: false,
                patch_ops: pat_hits,
                guidance: "Безопасное снятие: заменяет маску #$10 на #$00, пропуская проверку PAL/NTSC на любом железе (#3053).".to_string(),
            });
        }
    }

    // 2. Sega Genesis / MD 0x1F0 region code & $A10001
    if (matches!(ext.as_str(), "gen" | "md" | "smd" | "bin") || platform.contains("Genesis")) && bytes.len() >= 0x200 {
        let region_slice = &bytes[0x1F0..0x200];
        let region_str = String::from_utf8_lossy(region_slice).trim().to_string();
        if !region_str.is_empty() && !region_str.eq_ignore_ascii_case("JUE") && region_slice.iter().all(|b| (0x20..=0x7E).contains(b)) {
            let orig_hex = region_slice.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("");
            let repl = b"JUE             ";
            let repl_hex = repl.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("");
            out.push(RegionProtectionFinding {
                id: "md_region_header".to_string(),
                kind: "region_lock".to_string(),
                platform: "Sega Genesis".to_string(),
                title: format!("Региональный код Sega MD: «{region_str}»"),
                description: "В заголовке 0x1F0 прописан ограниченный регион. Может блокировать запуск на чужой консоли.".to_string(),
                where_loc: format!("{fname}:0x0001F0"),
                can_auto_patch: true,
                enabled: false,
                patch_ops: vec![BinaryPatchOp {
                    offset: 0x1F0,
                    original_hex: orig_hex,
                    replacement_hex: repl_hex,
                    note: "Изменить заголовок региона на универсальный JUE".to_string(),
                }],
                guidance: "Патч прописывает JUE в 0x1F0..0x1FF и автоматически пересчитывает контрольную сумму 0x18E.".to_string(),
            });
        }
    }

    // 3. NES iNES header PAL/NTSC flag
    if ext == "nes" && bytes.len() >= 16 && &bytes[0..4] == b"NES\x1A" {
        let tv = bytes[9] & 0x01;
        if tv == 1 {
            out.push(RegionProtectionFinding {
                id: "nes_pal_flag".to_string(),
                kind: "header_flag".to_string(),
                platform: "NES".to_string(),
                title: "Флаг PAL-региона в заголовке iNES".to_string(),
                description: "Байт 9 заголовка iNES выставлен в режим PAL (1). Возможна несовместимость таймингов с NTSC.".to_string(),
                where_loc: format!("{fname}:0x000009"),
                can_auto_patch: true,
                enabled: false,
                patch_ops: vec![BinaryPatchOp {
                    offset: 9,
                    original_hex: format!("{:02X}", bytes[9]),
                    replacement_hex: format!("{:02X}", bytes[9] & 0xFE),
                    note: "Переключить флаг iNES TV-системы на NTSC (0)".to_string(),
                }],
                guidance: "Снимает принудительный PAL-флаг в iNES заголовке.".to_string(),
            });
        }
    }

    // 3b. Sega Saturn / Dreamcast / Sega CD IP.BIN area code & Atari 7800 PAL/NTSC & GC/Wii region
    if let Some((sk, _sl, _st, Some(area))) = re_workbench::parse_sega_disc_ip_bin(bytes) {
        if !area.contains("JUE") && area.len() <= 10 {
            out.push(RegionProtectionFinding {
                id: "sega_disc_area".to_string(),
                kind: "region_lock".to_string(),
                platform: sk,
                title: format!("Региональный код диска Sega: «{area}»"),
                description: "В заголовке IP.BIN указан ограниченный регион диска.".to_string(),
                where_loc: format!("{fname}:IP.BIN+0x40"),
                can_auto_patch: false,
                enabled: false,
                patch_ops: Vec::new(),
                guidance: "Используйте регионально-независимый BIOS/эмулятор или обновите Area Code в IP.BIN с пересчетом ECC.".to_string(),
            });
        }
    }
    if ext == "a78" && bytes.len() >= 64 && bytes.get(1..10) == Some(b"ATARI7800") && (bytes[57] & 1) == 1 {
        out.push(RegionProtectionFinding {
            id: "a78_pal_flag".to_string(),
            kind: "header_flag".to_string(),
            platform: "Atari 7800".to_string(),
            title: "Флаг PAL в заголовке Atari 7800".to_string(),
            description: "Байт 57 заголовка A78 указывает PAL-версию (50 Гц).".to_string(),
            where_loc: format!("{fname}:0x000039"),
            can_auto_patch: true,
            enabled: false,
            patch_ops: vec![BinaryPatchOp {
                offset: 57,
                original_hex: format!("{:02X}", bytes[57]),
                replacement_hex: format!("{:02X}", bytes[57] & 0xFE),
                note: "Переключить A78 на NTSC".to_string(),
            }],
            guidance: "Безопасно меняет только бит TV-системы в заголовке .A78.".to_string(),
        });
    }

    // 4. ASCII signature scan for region-lock warnings / anti-piracy / PC DRM
    let sigs: &[(&[u8], &str, &str, &str)] = &[
        (b"THIS GAME PAK IS NOT DESIGNED", "region_lock", "Экран региональной блокировки SNES", "Найден текст блокировки PAL/NTSC. Рекомендуется снять $213F проверку и перевести экран предупреждения (#3053)."),
        (b"DEVELOPED FOR USE ONLY WITH", "region_lock", "Предупреждение регионального замка", "Найдено предупреждение об ограничении региона консоли."),
        (b"GAME IS ONLY FOR", "region_lock", "Региональная блокировка Sega/Console", "Обнаружено сообщение о региональном ограничении."),
        (b"LIBCRYPT", "copy_protection", "Защита PS1 LibCrypt", "Обнаружена сигнатура защиты LibCrypt. Используйте SBI/патч снятия проверки."),
        (b"ANTI-MOD", "copy_protection", "Защита Anti-Modchip", "Обнаружена строка анти-модчип защиты."),
        (b"SECUROM", "drm", "DRM-защита SecuROM", "Обнаружена сигнатура SecuROM в бинарном файле."),
        (b"SAFEDISC", "drm", "DRM-защита SafeDisc", "Обнаружена сигнатура SafeDisc в бинарном файле."),
        (b"DENUVO", "drm", "DRM-защита Denuvo", "Обнаружена сигнатура Denuvo. Требуется официальная сборка без DRM."),
    ];
    let upper = bytes.iter().map(|b| b.to_ascii_uppercase()).collect::<Vec<u8>>();
    for (needle, kind, title, desc) in sigs {
        if let Some(pos) = upper.windows(needle.len()).position(|w| w == *needle) {
            out.push(RegionProtectionFinding {
                id: format!("sig_{pos:x}"),
                kind: (*kind).to_string(),
                platform: platform.to_string(),
                title: (*title).to_string(),
                description: (*desc).to_string(),
                where_loc: format!("{fname}:0x{pos:06X}"),
                can_auto_patch: false,
                enabled: false,
                patch_ops: Vec::new(),
                guidance: "Автоматическое снятие требует ручного анализа дизассемблером (или включения соседнего аппаратного патча, если доступен).".to_string(),
            });
        }
    }

    out
}

pub fn scan_original_1g_bugs(
    game_title: &str,
    platform: &str,
    path: &Path,
    bytes: Option<&[u8]>,
    game_dir: Option<&Path>,
) -> Vec<OriginalBugFinding> {
    let mut out = Vec::new();
    let low_title = game_title.to_ascii_lowercase();

    // 1. Official STORM known_1g_bugs_registry.json (resolved portably)
    if let Some(reg_path) = resolve_1g_bugs_registry(None) {
        if let Ok(txt) = read_text_bom_safe(&reg_path) {
        if let Ok(v) = serde_json::from_str::<Value>(&txt) {
            if let Some(games) = v.get("games").and_then(|g| g.as_array()) {
                for g in games {
                    let pats: Vec<String> = g
                        .get("title_patterns")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|s| s.as_str().map(|z| z.to_ascii_lowercase())).collect())
                        .unwrap_or_default();
                    let matched = pats.iter().any(|pat| low_title.contains(pat));
                    if matched {
                        if let Some(bugs) = g.get("bugs").and_then(|x| x.as_array()) {
                            for b in bugs {
                                let bid = b.get("id").and_then(|x| x.as_str()).unwrap_or("1G-BUG");
                                let btitle = b.get("title").and_then(|x| x.as_str()).unwrap_or("");
                                let bsev = b.get("severity").and_then(|x| x.as_str()).unwrap_or("major");
                                out.push(OriginalBugFinding {
                                    id: bid.to_string(),
                                    game_match: game_title.to_string(),
                                    severity: bsev.to_string(),
                                    title: sanitize_no_emdash(btitle),
                                    description: format!("Подтвержденный баг оригинального релиза 1G ({platform}) из реестра STORM."),
                                    root_cause: "Оригинальная ошибка разработчиков 1G.".to_string(),
                                    fix_proposal: "Примените проверенный фикс логики с сохранением совместимости RetroAchievements (#2179) и добавьте кейс в qa/regression_cases.json.".to_string(),
                                    can_auto_patch: false,
                                    enabled: false,
                                    patch_ops: Vec::new(),
                                });
                            }
                        }
                    }
                }
            }
        }
    }

    }

    // 2. Built-in extended 1G developer bug database (including Lagrange Point!)
    let builtin: &[(&str, &str, &str, &str, &str, &str)] = &[
        ("lagrange point", "LP-SAVE-SUM", "critical", "Нестабильность маппера Konami VRC7 и переполнение длины строк меню", "Жёсткие лимиты буферов текста и банка CHR/PRG VRC7 при переводе.", "Проверять адреса VRC7 ($8000-$E000) и использовать расширенное окно/сжатие без перезаписи кода."),
        ("chrono trigger", "CT-DUALTECH", "major", "Неверное отображение названий двойных техник и обрезка в окне битвы", "Фиксированный 11-символьный буфер имен умений в оригинале.", "Расширить буфер или применить VWF-рендерер меню боя."),
        ("earthbound", "EB-TEXT-OVERFLOW", "minor", "Переполнение строк в магазине при длинных названиях предметов", "Ограниченный размер текстового окна оригинала.", "Адаптировать ширину окна или формулировки без сокращений."),
        ("xenogears", "XG-DISC2-HANG", "major", "Зависание в сцене битвы с боссом на повышенной скорости эмулятора", "Рассинхрон скрипта оригинала.", "Сохранить оригинальные тайминги событий и проверить переход боя."),
        ("lunar", "LN-BATTLE-TEXT", "major", "Обрезка имен врагов и падежные артефакты боевого лога", "Конкатенация имени в фиксированный слот оригинала.", "Использовать родовые шаблоны и расширенные буферы строк."),
    ];
    for (pat, id, sev, title, cause, prop) in builtin {
        if low_title.contains(pat) && !out.iter().any(|x| x.id == *id) {
            out.push(OriginalBugFinding {
                id: (*id).to_string(),
                game_match: game_title.to_string(),
                severity: (*sev).to_string(),
                title: (*title).to_string(),
                description: format!("Известная особенность/дефект 1G версии ({platform})."),
                root_cause: (*cause).to_string(),
                fix_proposal: (*prop).to_string(),
                can_auto_patch: false,
                enabled: false,
                patch_ops: Vec::new(),
            });
        }
    }

    // 3. Binary header / dirty ROM bugs with 1-click auto-patches!
    if let Some(raw) = bytes {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "nes" && raw.len() >= 16 && &raw[0..4] == b"NES\x1A" {
            let tail = &raw[12..16];
            if tail.iter().any(|b| *b != 0) && &raw[7..16] != b"NES 2.0\0\0" {
                let is_nes2 = (raw[7] & 0x0C) == 0x08;
                if !is_nes2 {
                    let orig_hex = raw[12..16].iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join("");
                    out.push(OriginalBugFinding {
                        id: "INES-DIRTY-HEADER".to_string(),
                        game_match: path.file_name().unwrap_or_default().to_string_lossy().to_string(),
                        severity: "minor".to_string(),
                        title: "Грязный хвост заголовка iNES (байты 12..15 не нули)".to_string(),
                        description: format!("Обнаружены мусорные байты в заголовке iNES: {orig_hex}. Может ломать выбор маппера на эмуляторах и флеш-картриджах."),
                        root_cause: "Устаревшие дампы содержали подпись 'DiskDude!' или случайные байты.".to_string(),
                        fix_proposal: "Обнулить байты 12..15 заголовка iNES (безопасно для 1G iNES v1).".to_string(),
                        can_auto_patch: true,
                        enabled: false,
                        patch_ops: vec![BinaryPatchOp {
                            offset: 12,
                            original_hex: orig_hex,
                            replacement_hex: "00000000".to_string(),
                            note: "Очистить байты 12..15 заголовка iNES".to_string(),
                        }],
                    });
                }
            }
        }
    }

    // 4. Project qa/vanilla_bugfix_audit.json if present
    if let Some(gdir) = game_dir {
        let audit_p = gdir.join("qa").join("vanilla_bugfix_audit.json");
        if let Ok(txt) = read_text_bom_safe(&audit_p) {
            if let Ok(v) = serde_json::from_str::<Value>(&txt) {
                if let Some(arr) = v.get("bugs").and_then(|x| x.as_array()) {
                    for b in arr {
                        let bid = b.get("id").and_then(|x| x.as_str()).unwrap_or("VA-BUG");
                        if !out.iter().any(|x| x.id == bid) {
                            out.push(OriginalBugFinding {
                                id: bid.to_string(),
                                game_match: game_title.to_string(),
                                severity: b.get("severity").and_then(|x| x.as_str()).unwrap_or("major").to_string(),
                                title: sanitize_no_emdash(b.get("title").and_then(|x| x.as_str()).unwrap_or(bid)),
                                description: sanitize_no_emdash(b.get("description").and_then(|x| x.as_str()).unwrap_or("Баг из qa/vanilla_bugfix_audit.json")),
                                root_cause: "Задокументирован в проекте.".to_string(),
                                fix_proposal: "Проверьте статус патча в qa/vanilla_bugfix_audit.json.".to_string(),
                                can_auto_patch: false,
                                enabled: false,
                                patch_ops: Vec::new(),
                            });
                        }
                    }
                }
            }
        }
    }

    out
}

pub fn recalc_rom_checksums(ext: &str, bytes: &mut [u8]) -> bool {
    match ext {
        "gb" | "gbc" if bytes.len() >= 0x150 => {
            let mut hsum: u8 = 0;
            for &b in &bytes[0x134..=0x14C] {
                hsum = hsum.wrapping_sub(b).wrapping_sub(1);
            }
            bytes[0x14D] = hsum;
            let mut gsum: u16 = 0;
            for (idx, &b) in bytes.iter().enumerate() {
                if idx != 0x14E && idx != 0x14F {
                    gsum = gsum.wrapping_add(b as u16);
                }
            }
            let gb = gsum.to_be_bytes();
            bytes[0x14E] = gb[0];
            bytes[0x14F] = gb[1];
            true
        }
        "gba" if bytes.len() >= 0xC0 => {
            let mut sum: u8 = 0;
            for &b in &bytes[0xA0..=0xBC] {
                sum = sum.wrapping_add(b);
            }
            bytes[0xBD] = 0u8.wrapping_sub(sum.wrapping_add(0x19));
            true
        }
        "gen" | "md" | "smd" if bytes.len() > 0x200 => {
            let is_interleaved = ext.eq_ignore_ascii_case("smd")
                && bytes.len() > 512 + 0x200
                && bytes.len() % 16384 == 512
                && bytes[8] == 0xAA
                && bytes[9] == 0xBB;
            if is_interleaved {
                let hdr = bytes[..512].to_vec();
                if let Some(mut flat) = rom_engines::deinterleave_smd(bytes) {
                    if flat.len() > 0x200 {
                        let mut sum: u16 = 0;
                        let mut i = 0x200usize;
                        while i + 1 < flat.len() {
                            sum = sum.wrapping_add(u16::from_be_bytes([flat[i], flat[i + 1]]));
                            i += 2;
                        }
                        let be = sum.to_be_bytes();
                        flat[0x18E] = be[0];
                        flat[0x18F] = be[1];
                        let reinterleaved = rom_engines::interleave_smd(&flat, &hdr);
                        if reinterleaved.len() == bytes.len() {
                            bytes.copy_from_slice(&reinterleaved);
                            return true;
                        }
                    }
                }
                false
            } else {
                let mut sum: u16 = 0;
                let mut i = 0x200usize;
                while i + 1 < bytes.len() {
                    sum = sum.wrapping_add(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
                    i += 2;
                }
                let be = sum.to_be_bytes();
                bytes[0x18E] = be[0];
                bytes[0x18F] = be[1];
                true
            }
        }
        "nds" if bytes.len() >= 0x160 => {
            let mut crc: u16 = 0xFFFF;
            for &b in &bytes[0..0x15E] {
                crc ^= b as u16;
                for _ in 0..8 {
                    if crc & 1 != 0 {
                        crc = (crc >> 1) ^ 0xA001;
                    } else {
                        crc >>= 1;
                    }
                }
            }
            let le = crc.to_le_bytes();
            bytes[0x15E] = le[0];
            bytes[0x15F] = le[1];
            true
        }
        "sfc" | "smc" => {
            let base = if bytes.len() % 1024 == 512 { 512 } else { 0 };
            if bytes.len() > base + 0x10000 {
                let (sinfo, _) = rom_engines::parse_snes_header(bytes);
                let off = if sinfo.mapper_or_layout.contains("ExHiROM") && bytes.len() > base + 0x410000 {
                    base + 0x40FFDC
                } else if sinfo.mapper_or_layout.contains("HiROM") {
                    base + 0xFFDC
                } else {
                    base + 0x7FDC
                };
                if off + 4 <= bytes.len() {
                    // SNES checksum rule: exclude the 4 checksum/complement bytes and add 0x1FE (0xFF + 0xFF)
                    let mut sum: u16 = 0x01FE;
                    for (idx, &b) in bytes[base..].iter().enumerate() {
                        let abs = base + idx;
                        if abs >= off && abs < off + 4 {
                            continue;
                        }
                        sum = sum.wrapping_add(b as u16);
                    }
                    let comp = sum ^ 0xFFFF;
                    bytes[off..off + 2].copy_from_slice(&comp.to_le_bytes());
                    bytes[off + 2..off + 4].copy_from_slice(&sum.to_le_bytes());
                    return true;
                }
            }
            false
        }
        "sms" | "gg" => {
            for &off in &[0x7FF0usize, 0x3FF0, 0x1FF0] {
                if off + 16 <= bytes.len() && &bytes[off..off + 8] == b"TMR SEGA" {
                    let mut sum: u16 = 0;
                    for &b in &bytes[..off] {
                        sum = sum.wrapping_add(b as u16);
                    }
                    bytes[off + 10..off + 12].copy_from_slice(&sum.to_le_bytes());
                    return true;
                }
            }
            false
        }
        "ws" | "wsc" if bytes.len() >= 0x100 => {
            let sum: u16 = bytes[..bytes.len() - 2].iter().map(|&b| b as u16).fold(0, u16::wrapping_add);
            let len = bytes.len();
            bytes[len - 2..len].copy_from_slice(&sum.to_le_bytes());
            true
        }
        _ => false,
    }
}

fn hex_to_bytes(hex: &str) -> Option<Vec<u8>> {
    let clean: String = hex.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if clean.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(clean.len() / 2);
    let mut i = 0;
    while i < clean.len() {
        out.push(u8::from_str_radix(&clean[i..i + 2], 16).ok()?);
        i += 2;
    }
    Some(out)
}

/// Streaming SHA-256 over 64 KB chunks so multi-GB eXoDOS archives never load into RAM.
pub fn compute_file_sha256_streaming(path: &Path) -> String {
    use std::io::Read;
    let Ok(mut f) = fs::File::open(path) else {
        return String::new();
    };
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 65536];
    loop {
        match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => break,
        }
    }
    format!("{:x}", hasher.finalize())
}

fn wrap_text_to_width(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return text.lines().map(|l| l.to_string()).collect();
    }
    let mut out = Vec::new();
    for para in text.split('\n') {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut line = String::new();
        for word in trimmed.split_whitespace() {
            let wlen = word.chars().count();
            if line.is_empty() {
                line.push_str(word);
            } else if line.chars().count() + 1 + wlen <= width {
                line.push(' ');
                line.push_str(word);
            } else {
                out.push(line);
                line = word.to_string();
            }
        }
        if !line.is_empty() {
            out.push(line);
        }
    }
    out
}

fn parse_line_range(loc: &str) -> Option<(usize, usize)> {
    let rest = loc.strip_prefix('L')?;
    if let Some((a, b)) = rest.split_once("-L") {
        let s = a.parse::<usize>().ok()?;
        let e = b.parse::<usize>().ok()?;
        if s >= 1 && e >= s {
            return Some((s, e));
        }
    } else {
        let core = rest.split(':').next().unwrap_or(rest);
        let n = core.parse::<usize>().ok()?;
        if n >= 1 {
            return Some((n, n));
        }
    }
    None
}

fn decode_structured_bytes(raw: &[u8]) -> (String, &'static str, &'static str) {
    let eol = if raw.windows(2).any(|w| w == b"\r\n") { "\r\n" } else { "\n" };
    if raw.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return (String::from_utf8_lossy(&raw[3..]).into_owned(), "UTF-8-BOM", eol);
    }
    if raw.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = raw[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        return (String::from_utf16_lossy(&units), "UTF-16LE", eol);
    }
    if let Ok(s) = std::str::from_utf8(raw) {
        return (s.to_string(), "UTF-8", eol);
    }
    let (enc_name, s) = re_workbench::decode_dos_cyr_auto(raw);
    let label = if enc_name.to_ascii_uppercase().contains("1251") { "CP1251" } else { "CP866" };
    (s, label, eol)
}

fn encode_structured_bytes(text: &str, orig_enc: &str, platform: &str, eol: &str) -> Vec<u8> {
    let normalized = text.replace("\r\n", "\n").replace('\n', eol);
    let has_cyr = normalized.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let is_dos = platform.to_ascii_uppercase().contains("DOS");
    match orig_enc {
        "UTF-8-BOM" => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(normalized.as_bytes());
            v
        }
        "UTF-16LE" => {
            let mut v = vec![0xFF, 0xFE];
            for u in normalized.encode_utf16() {
                v.extend_from_slice(&u.to_le_bytes());
            }
            v
        }
        "CP866" => re_workbench::encode_cp866_ext(&normalized),
        "CP1251" => re_workbench::encode_with_encoding_rs(&normalized, "CP1251"),
        _ => {
            if is_dos && has_cyr {
                re_workbench::encode_cp866_ext(&normalized)
            } else {
                normalized.into_bytes()
            }
        }
    }
}

fn patch_structured_text_bytes(
    ext: &str,
    platform: &str,
    orig_bytes: &[u8],
    file_texts: &[&StudioTextEntry],
    text_overrides: &BTreeMap<String, String>,
) -> (Vec<u8>, usize) {
    let (orig_str, orig_enc, eol) = decode_structured_bytes(orig_bytes);
    let mut patched = 0usize;
    let out_str = match ext {
        "txt" | "doc" | "msg" | "hlp" | "eng" | "rus" | "ger" | "fre" => {
            let mut lines: Vec<String> = orig_str.replace("\r\n", "\n").split('\n').map(|s| s.to_string()).collect();
            let mut range_edits: Vec<(usize, usize, String)> = Vec::new();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                if let Some((s, en)) = parse_line_range(&e.location) {
                    range_edits.push((s, en, tr.clone()));
                }
            }
            range_edits.sort_by(|a, b| b.0.cmp(&a.0));
            for (s, en, tr) in range_edits {
                let si = s.saturating_sub(1);
                let ei = en.min(lines.len());
                if si < lines.len() && si < ei {
                    let orig_span = &lines[si..ei];
                    let wrap_w = if orig_span.len() > 1 {
                        orig_span.iter().map(|l| l.chars().count()).max().unwrap_or(72).clamp(40, 80)
                    } else {
                        0
                    };
                    let new_lines = if wrap_w > 0 && !tr.contains('\n') {
                        wrap_text_to_width(&tr, wrap_w)
                    } else {
                        tr.replace("\r\n", "\n").split('\n').map(|l| l.to_string()).collect()
                    };
                    lines.splice(si..ei, new_lines);
                    patched += 1;
                }
            }
            lines.join("\n")
        }
        "json" => {
            let mut cur = orig_str.clone();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() || e.original.is_empty() { continue; }
                let esc_orig = serde_json::to_string(&e.original).unwrap_or_default();
                let esc_tr = serde_json::to_string(tr).unwrap_or_default();
                if cur.contains(&esc_orig) {
                    cur = cur.replacen(&esc_orig, &esc_tr, 1);
                    patched += 1;
                }
            }
            cur
        }
        "xml" => {
            let mut cur = orig_str.clone();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                let pat = format!(r#"(?s)(<string\s+[^>]*name="{}"[^>]*>)(.*?)(</string>)"#, regex::escape(&e.location));
                if let Ok(re) = Regex::new(&pat) {
                    let esc = crate::cat_engine::xml_escape(tr);
                    let next = re.replace(&cur, format!("${{1}}{esc}${{3}}")).into_owned();
                    if next != cur {
                        cur = next;
                        patched += 1;
                    }
                }
            }
            cur
        }
        "ini" | "cfg" | "yaml" | "yml" => {
            let mut lines: Vec<String> = orig_str.replace("\r\n", "\n").split('\n').map(|s| s.to_string()).collect();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                for line in &mut lines {
                    let trimmed = line.trim();
                    if let Some((k, _)) = trimmed.split_once('=') {
                        if k.trim() == e.location {
                            *line = format!("{}={}", k.trim(), tr.replace(['\r', '\n'], " "));
                            patched += 1;
                            break;
                        }
                    }
                }
            }
            lines.join("\n")
        }
        "po" | "pot" => {
            let mut cur = orig_str.clone();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                let mid = format!("msgid \"{}\"", e.original.replace('"', "\\\"").replace('\n', "\\n"));
                if let Some(pos) = cur.find(&mid) {
                    let after = &cur[pos + mid.len()..];
                    if let Some(ms) = after.find("msgstr \"") {
                        let start = pos + mid.len() + ms + 8;
                        if let Some(end_rel) = cur[start..].find('"') {
                            let tr_esc = tr.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
                            cur.replace_range(start..start + end_rel, &tr_esc);
                            patched += 1;
                        }
                    }
                }
            }
            cur
        }
        "csv" | "tsv" => {
            let delim = if ext == "tsv" { '\t' } else { ',' };
            let mut lines: Vec<String> = orig_str.replace("\r\n", "\n").split('\n').map(|s| s.to_string()).collect();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                if let Some(rn) = e.location.strip_prefix("row:").and_then(|x| x.parse::<usize>().ok()) {
                    if rn >= 1 && rn <= lines.len() {
                        let mut cols: Vec<String> = lines[rn - 1].split(delim).map(|s| s.to_string()).collect();
                        if cols.len() >= 2 {
                            let quoted = if delim == ',' { format!("\"{}\"", tr.replace('"', "\"\"")) } else { tr.clone() };
                            cols[1] = quoted;
                            lines[rn - 1] = cols.join(&delim.to_string());
                            patched += 1;
                        }
                    }
                }
            }
            lines.join("\n")
        }
        "rpy" | "ks" => {
            let mut lines: Vec<String> = orig_str.replace("\r\n", "\n").split('\n').map(|s| s.to_string()).collect();
            for e in file_texts {
                let Some(tr) = text_overrides.get(&e.id) else { continue };
                if tr.trim().is_empty() { continue; }
                if let Some((s, _)) = parse_line_range(&e.location) {
                    if s >= 1 && s <= lines.len() {
                        if ext == "rpy" {
                            let esc_old = e.original.replace('"', "\\\"").replace('\n', "\\n");
                            let esc_new = tr.replace('"', "\\\"").replace('\n', "\\n");
                            if lines[s - 1].contains(&esc_old) {
                                lines[s - 1] = lines[s - 1].replacen(&esc_old, &esc_new, 1);
                                patched += 1;
                            }
                        } else {
                            lines[s - 1] = tr.clone();
                            patched += 1;
                        }
                    }
                }
            }
            lines.join("\n")
        }
        _ => orig_str,
    };
    if patched == 0 {
        return (orig_bytes.to_vec(), 0);
    }
    (encode_structured_bytes(&out_str, orig_enc, platform, eol), patched)
}

fn patch_standalone_image_bytes(ext: &str, orig_bytes: &[u8], edited_png_path: &Path) -> Option<Vec<u8>> {
    let img = image::open(edited_png_path).ok()?;
    let rgba = img.to_rgba8();
    match ext {
        "lbm" | "bbm" => re_workbench::encode_rgba_to_iff_pbm(orig_bytes, &rgba),
        "pcx" => re_workbench::encode_rgba_to_pcx(orig_bytes, &rgba),
        "png" | "bmp" | "jpg" | "jpeg" => {
            let fmt = match ext {
                "bmp" => image::ImageFormat::Bmp,
                "jpg" | "jpeg" => image::ImageFormat::Jpeg,
                _ => image::ImageFormat::Png,
            };
            let mut cursor = std::io::Cursor::new(Vec::new());
            img.write_to(&mut cursor, fmt).ok()?;
            Some(cursor.into_inner())
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn patch_single_file_bytes(
    rel_name: &str,
    platform: &str,
    orig_bytes: &[u8],
    file_texts: &[&StudioTextEntry],
    text_overrides: &BTreeMap<String, String>,
    file_textures: &[&StudioTextureEntry],
    texture_overrides: &BTreeMap<String, String>,
    region_patches: &[RegionProtectionFinding],
    bugfixes: &[OriginalBugFinding],
    tbl: Option<&TblMap>,
    re_report: Option<&ReAnalysisReport>,
    warnings: &mut Vec<String>,
    skipped_details: &mut Vec<BuildSkipDetail>,
) -> (Vec<u8>, usize, usize, usize, usize, bool) {
    let ext_low = Path::new(rel_name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    let base_low = rel_name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(rel_name)
        .to_ascii_lowercase();

    // 1. Standalone image files (including DOS Deluxe Paint .LBM/.BBM and .PCX!)
    if matches!(ext_low.as_str(), "png" | "bmp" | "jpg" | "jpeg" | "lbm" | "bbm" | "pcx")
        && file_texts.is_empty()
    {
        for tx in file_textures {
            if let Some(ep) = texture_overrides.get(&tx.id) {
                if let Some(new_b) = patch_standalone_image_bytes(&ext_low, orig_bytes, Path::new(ep)) {
                    return (new_b, 0, 1, 0, 0, false);
                }
                if skipped_details.len() < 80 {
                    skipped_details.push(BuildSkipDetail {
                        index: 0,
                        location: rel_name.to_string(),
                        reason: format!("Не удалось перекодировать изображение .{ext_low}"),
                        recommendation: "Проверьте размеры PNG и повторите попытку.".to_string(),
                        byte_len: 0,
                        max_bytes: orig_bytes.len(),
                    });
                }
            }
        }
        return (orig_bytes.to_vec(), 0, 0, 0, 0, false);
    }

    // 2. Structured text files (.TXT, .DOC, .MSG, .JSON, .PO, .CSV, .XML, .INI, .RPY, .KS, ...)
    if TEXT_STRUCT_EXTS.contains(&ext_low.as_str()) {
        let (nb, pt) = patch_structured_text_bytes(&ext_low, platform, orig_bytes, file_texts, text_overrides);
        return (nb, pt, 0, 0, 0, false);
    }

    // 3. Dedicated lossless DOS containers (AGOS GAMEPC, Blue Byte XLD, Westwood PAK)
    let mut raw = orig_bytes.to_vec();
    let mut patched_texts = 0usize;
    let mut patched_textures = 0usize;
    let mut applied_region = 0usize;
    let mut applied_bugs = 0usize;

    let owned_texts: Vec<StudioTextEntry> = file_texts.iter().map(|t| (*t).clone()).collect();
    if base_low == "gamepc" && !owned_texts.is_empty() {
        if let Some(repacked) = re_workbench::repack_agos_gamepc(&raw, text_overrides, &owned_texts) {
            raw = repacked;
            patched_texts = owned_texts.iter().filter(|t| text_overrides.contains_key(&t.id)).count();
        }
    } else if raw.len() >= 8 && &raw[0..6] == b"XLD0I\0" && !owned_texts.is_empty() {
        if let Some((repacked, app, sk)) = re_workbench::repack_bluebyte_xld(&raw, &owned_texts, text_overrides, tbl) {
            raw = repacked;
            patched_texts += app;
            skipped_details.extend(sk);
        }
    } else if ext_low == "pak" && !owned_texts.is_empty() {
        if let Some((repacked, app, sk)) = re_workbench::repack_westwood_pak(&raw, &owned_texts, text_overrides, tbl) {
            raw = repacked;
            patched_texts += app;
            skipped_details.extend(sk);
        }
    } else {
        // 4. Generic binary / ROM / DOS .EXE/.COM/.DAT/.OVR/.MIX patching + pointer relocation
        let protected_ranges = rom_engines::protected_header_ranges(&ext_low, raw.len());
        let mut free_cursor: Vec<(u64, usize, u64)> = re_report
            .map(|r| {
                r.free_space_regions
                    .iter()
                    .map(|f| (f.offset, f.length, f.cpu_addr))
                    .collect()
            })
            .unwrap_or_default();
        for entry in file_texts {
            let Some(new_val) = text_overrides.get(&entry.id) else { continue };
            if new_val.trim().is_empty() {
                continue;
            }
            let Some(off) = entry.offset else {
                let msg = format!("Пропущена строка #{} ({}): нет точного смещения в бинарнике", entry.index, entry.location);
                warnings.push(msg);
                if skipped_details.len() < 80 {
                    skipped_details.push(BuildSkipDetail {
                        index: entry.index,
                        location: entry.location.clone(),
                        reason: "Нет бинарного смещения (строка загружена из внешнего JSON/индекса).".to_string(),
                        recommendation: "Внесите изменение в проект или привяжите таблицу указателей/.TBL.".to_string(),
                        byte_len: entry.byte_len,
                        max_bytes: entry.max_bytes.unwrap_or(0),
                    });
                }
                continue;
            };
            let start = off as usize;
            let max_b = entry.max_bytes.unwrap_or(0);
            if max_b == 0 {
                let (reason, rec) = if matches!(entry.encoding.as_str(), "VRC7-JP" | "VRC7-RU") {
                    (
                        "Сжатый VRC7 6-bit поток со словарем 192 записей".to_string(),
                        "Для записи требуется пересборка/рекомпрессия 6-bit блока и таблицы указателей (через Python-компилятор проекта).".to_string(),
                    )
                } else {
                    (
                        "Переменный или сжатый слот без фиксированного лимита байт".to_string(),
                        "Убедитесь, что строка не упакована, либо экспортируйте текст и пересоберите контейнер профильным компилятором.".to_string(),
                    )
                };
                warnings.push(format!("Пропущена строка #{} ({}): {reason}", entry.index, entry.location));
                if skipped_details.len() < 80 {
                    skipped_details.push(BuildSkipDetail {
                        index: entry.index,
                        location: entry.location.clone(),
                        reason,
                        recommendation: rec,
                        byte_len: entry.byte_len,
                        max_bytes: 0,
                    });
                }
                continue;
            }
            let end_slot = start.saturating_add(max_b);
            if protected_ranges.iter().any(|&(ps, pe)| start < pe && end_slot > ps) {
                warnings.push(format!(
                    "Пропущена строка #{} ({}): попадает в защищенный заголовок/вектор ROM (0x{:X})",
                    entry.index, entry.location, start
                ));
                continue;
            }
            let encoded = rom_engines::encode_for_name(&entry.encoding, new_val, tbl);
            if encoded.len() <= max_b && start + max_b <= raw.len() {
                raw[start..start + encoded.len()].copy_from_slice(&encoded);
                let pad_byte = if entry.encoding == "ASCII" {
                    b' '
                } else if matches!(entry.encoding.as_str(), "VRC7-JP" | "VRC7-RU") {
                    if entry.location.starts_with("B47_BMSG") { 0xFC } else { 0xFF }
                } else {
                    0x00
                };
                for b in &mut raw[start + encoded.len()..start + max_b] {
                    *b = pad_byte;
                }
                patched_texts += 1;
            } else if let (Some(poff), Some(pwidth), Some(pbase)) =
                (entry.pointer_offset, entry.pointer_width, entry.pointer_base)
            {
                let need = encoded.len() + 1;
                let mut relocated = false;
                for cave in &mut free_cursor {
                    if cave.1 >= need && (cave.0 as usize) + need <= raw.len() {
                        let dst_off = cave.0 as usize;
                        raw[dst_off..dst_off + encoded.len()].copy_from_slice(&encoded);
                        raw[dst_off + encoded.len()] = 0x00;
                        let new_cpu = if cave.2 > 0 { cave.2 } else { pbase.saturating_add(cave.0) };
                        let po = poff as usize;
                        match (pwidth, entry.pointer_be) {
                            (2, false) if po + 2 <= raw.len() => raw[po..po + 2].copy_from_slice(&(new_cpu as u16).to_le_bytes()),
                            (2, true) if po + 2 <= raw.len() => raw[po..po + 2].copy_from_slice(&(new_cpu as u16).to_be_bytes()),
                            (4, false) if po + 4 <= raw.len() => raw[po..po + 4].copy_from_slice(&(new_cpu as u32).to_le_bytes()),
                            (4, true) if po + 4 <= raw.len() => raw[po..po + 4].copy_from_slice(&(new_cpu as u32).to_be_bytes()),
                            _ => continue,
                        }
                        cave.0 += need as u64;
                        cave.1 -= need;
                        if cave.2 > 0 {
                            cave.2 += need as u64;
                        }
                        patched_texts += 1;
                        relocated = true;
                        warnings.push(format!("Строка #{} ({}) перенесена в свободное место @0x{dst_off:06X} с пересчетом указателя.", entry.index, entry.location));
                        break;
                    }
                }
                if !relocated {
                    let reason = format!("Превышен лимит слота: {} > {} байт (свободных блоков недостаточно)", encoded.len(), max_b);
                    warnings.push(format!("Пропущена строка #{} ({}): {reason}", entry.index, entry.location));
                    if skipped_details.len() < 80 {
                        skipped_details.push(BuildSkipDetail {
                            index: entry.index,
                            location: entry.location.clone(),
                            reason,
                            recommendation: format!("Сократите формулировку до {max_b} байт (без грубых сокращений) либо расширьте банк/свободное место в ROM."),
                            byte_len: encoded.len(),
                            max_bytes: max_b,
                        });
                    }
                }
            } else {
                let reason = format!("Превышен лимит фиксированного слота: {} > {} байт (указатель не найден)", encoded.len(), max_b);
                warnings.push(format!("Пропущена строка #{} ({}): {reason}", entry.index, entry.location));
                if skipped_details.len() < 80 {
                    skipped_details.push(BuildSkipDetail {
                        index: entry.index,
                        location: entry.location.clone(),
                        reason,
                        recommendation: format!("Укоротите перевод до {max_b} байт либо найдите таблицу указателей во вкладке 'Анализ / RE' для переноса строки."),
                        byte_len: encoded.len(),
                        max_bytes: max_b,
                    });
                }
            }
        }
    }

    // Embedded ROM / DOS / PS1 texture re-encoding
    for tex in file_textures {
        let Some(edited_path) = texture_overrides.get(&tex.id) else { continue };
        if let (Some(off), Some(len)) = (tex.rom_offset, tex.rom_byte_len) {
            if let Ok(img) = image::open(edited_path) {
                let rgba = img.to_rgba8();
                let enc_opt: Option<Vec<u8>> = match tex.format.as_str() {
                    "nes_chr" => Some(encode_2bpp_sheet(&rgba, len / 16)),
                    "gb_2bpp" => Some(re_workbench::encode_2bpp_gb_sheet(&rgba, len / 16)),
                    "snes_4bpp" => Some(re_workbench::encode_4bpp_snes_sheet(&rgba, len / 32)),
                    "md_4bpp" => Some(re_workbench::encode_4bpp_md_sheet(&rgba, len / 32)),
                    "gba_4bpp" => Some(re_workbench::encode_4bpp_gba_sheet(&rgba, len / 32)),
                    "dos_1bpp" => {
                        let gh = if rgba.height() >= 256 { 16 } else { 8 };
                        Some(re_workbench::encode_1bpp_font_sheet(&rgba, gh, len / gh))
                    }
                    "ps1_tim" => Some(re_workbench::encode_rgba_to_tim_16bpp(&rgba)),
                    _ => None,
                };
                if let Some(enc) = enc_opt {
                    let start = off as usize;
                    if enc.len() <= len && start + enc.len() <= raw.len() {
                        raw[start..start + enc.len()].copy_from_slice(&enc);
                        patched_textures += 1;
                        continue;
                    }
                }
            }
            warnings.push(format!("Текстура {} ({}) сохранена отдельно как PNG-оверлей.", tex.name, tex.format));
            if skipped_details.len() < 80 {
                skipped_details.push(BuildSkipDetail {
                    index: 0,
                    location: tex.name.clone(),
                    reason: format!("Не удалось перекодировать текстуру формата '{}' на месте", tex.format),
                    recommendation: "Проверьте размеры/палитру PNG либо вшейте текстуру специализированным конвертером формата.".to_string(),
                    byte_len: 0,
                    max_bytes: len,
                });
            }
        }
    }

    // Region lock & protection patches
    for rp in region_patches.iter().filter(|r| r.enabled && r.can_auto_patch) {
        let mut ok_any = false;
        for op in &rp.patch_ops {
            if let Some(repl) = hex_to_bytes(&op.replacement_hex) {
                let s = op.offset as usize;
                if s + repl.len() <= raw.len() {
                    raw[s..s + repl.len()].copy_from_slice(&repl);
                    ok_any = true;
                }
            }
        }
        if ok_any {
            applied_region += 1;
        }
    }

    // 1G bugfix patches
    for bf in bugfixes.iter().filter(|b| b.enabled && b.can_auto_patch) {
        let mut ok_any = false;
        for op in &bf.patch_ops {
            if let Some(repl) = hex_to_bytes(&op.replacement_hex) {
                let s = op.offset as usize;
                if s + repl.len() <= raw.len() {
                    raw[s..s + repl.len()].copy_from_slice(&repl);
                    ok_any = true;
                }
            }
        }
        if ok_any {
            applied_bugs += 1;
        }
    }

    let checksum_recalc = recalc_rom_checksums(&ext_low, &mut raw);
    (raw, patched_texts, patched_textures, applied_region, applied_bugs, checksum_recalc)
}

#[allow(clippy::too_many_arguments)]
fn build_patched_zip_archive(
    source_path: &Path,
    final_output: &Path,
    platform: &str,
    texts: &[StudioTextEntry],
    text_overrides: &BTreeMap<String, String>,
    textures: &[StudioTextureEntry],
    texture_overrides: &BTreeMap<String, String>,
    media: &[StudioMediaEntry],
    subtitle_overrides: &BTreeMap<String, Vec<SubtitleCue>>,
    region_patches: &[RegionProtectionFinding],
    bugfixes: &[OriginalBugFinding],
    tbl: Option<&TblMap>,
    re_report: Option<&ReAnalysisReport>,
    warnings: &mut Vec<String>,
    skipped_details: &mut Vec<BuildSkipDetail>,
) -> Result<(usize, usize, usize, usize, usize, bool), String> {
    use std::io::{BufWriter, Write};
    let file_sz = fs::metadata(source_path).map(|m| m.len()).unwrap_or(0);
    let is_large = file_sz > 2_000_000_000;

    let mut texts_by_file: BTreeMap<String, Vec<&StudioTextEntry>> = BTreeMap::new();
    for t in texts {
        if text_overrides.get(&t.id).map(|v| !v.trim().is_empty()).unwrap_or(false) {
            let key = t.source_file.replace('\\', "/");
            texts_by_file.entry(key).or_default().push(t);
        }
    }
    let mut tex_by_file: BTreeMap<String, Vec<&StudioTextureEntry>> = BTreeMap::new();
    for tx in textures {
        if texture_overrides.contains_key(&tx.id) {
            let key = tx.name.replace('\\', "/");
            tex_by_file.entry(key).or_default().push(tx);
        }
    }

    let mut target_files: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
    for k in texts_by_file.keys() { target_files.insert(k.clone()); }
    for k in tex_by_file.keys() { target_files.insert(k.clone()); }

    let mut zip_in = zip::ZipArchive::new(fs::File::open(source_path).map_err(|e| format!("Открытие архива: {e}"))?)
        .map_err(|e| format!("Чтение ZIP/DOSZ: {e}"))?;

    let mut patched_entries: HashMap<String, Vec<u8>> = HashMap::new();
    let mut total_texts = 0usize;
    let mut total_textures = 0usize;
    let mut total_subs = 0usize;
    let mut total_reg = 0usize;
    let mut total_bugs = 0usize;
    let mut any_csum = false;

    for i in 0..zip_in.len() {
        let Ok(mut en) = zip_in.by_index(i) else { continue };
        if en.is_dir() { continue; }
        let norm_name = en.name().replace('\\', "/");
        if !target_files.contains(&norm_name) { continue; }
        if en.size() > 64 * 1024 * 1024 {
            warnings.push(format!("Пропущен крупный файл внутри архива (> 64 МБ): {norm_name}"));
            continue;
        }
        const MAX_ZIP_ENTRY: u64 = 64 * 1024 * 1024;
        let mut orig_b = Vec::with_capacity((en.size().min(MAX_ZIP_ENTRY)) as usize);
        let mut limited = std::io::Read::take(&mut en, MAX_ZIP_ENTRY + 1);
        if std::io::Read::read_to_end(&mut limited, &mut orig_b).is_err()
            || (orig_b.len() as u64) > MAX_ZIP_ENTRY
        {
            warnings.push(format!("Пропущен небезопасный/слишком крупный файл архива (> 64 МБ): {norm_name}"));
            continue;
        }
        drop(en);
        let ft = texts_by_file.get(&norm_name).map(|v| v.as_slice()).unwrap_or(&[]);
        let fx = tex_by_file.get(&norm_name).map(|v| v.as_slice()).unwrap_or(&[]);
        let (nb, pt, px, ar, ab, cs) = patch_single_file_bytes(
            &norm_name, platform, &orig_b, ft, text_overrides, fx, texture_overrides,
            region_patches, bugfixes, tbl, re_report, warnings, skipped_details,
        );
        if pt + px + ar + ab > 0 {
            patched_entries.insert(norm_name, nb);
            total_texts += pt; total_textures += px; total_reg += ar; total_bugs += ab; any_csum |= cs;
        }
    }

    for miss in &target_files {
        if !patched_entries.contains_key(miss) {
            if let Some(ft) = texts_by_file.get(miss) {
                for t in ft.iter().take(5) {
                    if skipped_details.len() < 80 && !skipped_details.iter().any(|s| s.index == t.index) {
                        skipped_details.push(BuildSkipDetail {
                            index: t.index,
                            location: format!("{} @ {}", miss, t.location),
                            reason: "Не удалось вшить изменение в этот файл внутри архива".to_string(),
                            recommendation: "Проверьте кодировку, лимит байт или экспортируйте перевод и пересоберите файл вручную.".to_string(),
                            byte_len: t.byte_len,
                            max_bytes: t.max_bytes.unwrap_or(0),
                        });
                    }
                }
            }
        }
    }

    let mut srt_entries: Vec<(String, Vec<u8>)> = Vec::new();
    for m in media {
        if let Some(cues) = subtitle_overrides.get(&m.id) {
            let sname = Path::new(&m.name).with_extension("srt").to_string_lossy().replace('\\', "/");
            srt_entries.push((format!("subtitles/{sname}"), format_srt(cues).into_bytes()));
            total_subs += cues.len();
        }
    }

    if total_texts + total_textures + total_subs + total_reg + total_bugs == 0 {
        return Ok((0, 0, 0, 0, 0, false));
    }

    let out_f = fs::File::create(final_output).map_err(|e| format!("Создание итогового архива: {e}"))?;
    let mut zw = zip::ZipWriter::new(BufWriter::new(out_f));
    let total_in = zip_in.len();
    for i in 0..total_in {
        let orig_entry = zip_in.by_index(i).map_err(|e| format!("Чтение записи ZIP #{i}: {e}"))?;
        let raw_name = orig_entry.name().to_string();
        let norm_name = raw_name.replace('\\', "/");
        if let Some(new_bytes) = patched_entries.remove(&norm_name) {
            drop(orig_entry);
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(is_large);
            zw.start_file(&raw_name, opts).map_err(|e| format!("Запись {raw_name}: {e}"))?;
            zw.write_all(&new_bytes).map_err(|e| format!("Запись байт {raw_name}: {e}"))?;
        } else {
            zw.raw_copy_file(orig_entry).map_err(|e| format!("Копирование {raw_name}: {e}"))?;
        }
    }
    for (sp, sbytes) in srt_entries {
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated)
            .large_file(is_large);
        zw.start_file(&sp, opts).map_err(|e| format!("Запись субтитров {sp}: {e}"))?;
        zw.write_all(&sbytes).map_err(|e| format!("Запись байт {sp}: {e}"))?;
    }
    zw.finish().map_err(|e| format!("Финализация архива: {e}"))?;
    Ok((total_texts, total_textures, total_subs, total_reg, total_bugs, any_csum))
}

#[allow(clippy::too_many_arguments)]
fn build_patched_7z_archive(
    source_path: &Path,
    final_output: &Path,
    stage_dir: &Path,
    platform: &str,
    texts: &[StudioTextEntry],
    text_overrides: &BTreeMap<String, String>,
    textures: &[StudioTextureEntry],
    texture_overrides: &BTreeMap<String, String>,
    region_patches: &[RegionProtectionFinding],
    bugfixes: &[OriginalBugFinding],
    tbl: Option<&TblMap>,
    re_report: Option<&ReAnalysisReport>,
    warnings: &mut Vec<String>,
    skipped_details: &mut Vec<BuildSkipDetail>,
) -> Result<(usize, usize, usize, usize, bool), String> {
    let Some(sz_exe) = resolve_external_tool("7z.exe") else {
        return Err("7z.exe не найден для пересборки .7z архива (проверьте папку tools/, PATH или C:\\Program Files\\7-Zip).".to_string());
    };
    let mut texts_by_file: BTreeMap<String, Vec<&StudioTextEntry>> = BTreeMap::new();
    for t in texts {
        if text_overrides.get(&t.id).map(|v| !v.trim().is_empty()).unwrap_or(false) {
            texts_by_file.entry(t.source_file.replace('\\', "/")).or_default().push(t);
        }
    }
    let mut tex_by_file: BTreeMap<String, Vec<&StudioTextureEntry>> = BTreeMap::new();
    for tx in textures {
        if texture_overrides.contains_key(&tx.id) {
            tex_by_file.entry(tx.name.replace('\\', "/")).or_default().push(tx);
        }
    }
    let mut target_files: Vec<String> = texts_by_file.keys().chain(tex_by_file.keys()).cloned().collect();
    target_files.sort();
    target_files.dedup();
    if target_files.is_empty() {
        return Ok((0, 0, 0, 0, false));
    }
    let _ = fs::remove_dir_all(stage_dir);
    fs::create_dir_all(stage_dir).map_err(|e| format!("Создание временной папки 7z: {e}"))?;
    let mut safe_targets = Vec::new();
    for tf in &target_files {
        if let Ok(rel) = validate_relative_archive_member(tf) {
            safe_targets.push((tf.clone(), rel));
        }
    }
    if safe_targets.is_empty() {
        return Err("Не найдены безопасные относительные пути внутри архива 7z.".to_string());
    }
    let mut xcmd = std::process::Command::new(&sz_exe);
    xcmd.args(["x", "-y", &format!("-o{}", stage_dir.display())]).arg(source_path);
    for (tf, _) in &safe_targets { xcmd.arg(tf); }
    configure_silent_std_command(&mut xcmd);
    let _ = xcmd.output().map_err(|e| format!("7z extract: {e}"))?;

    let mut updated = Vec::new();
    let (mut tot_t, mut tot_x, mut tot_r, mut tot_b, mut csum) = (0, 0, 0, 0, false);
    for (tf_str, rel_path) in &safe_targets {
        let tf = tf_str.as_str();
        let fp = stage_dir.join(rel_path);
        if !fp.is_file() { continue; }
        let Ok(orig_b) = fs::read(&fp) else { continue };
        let ft = texts_by_file.get(tf).map(|v| v.as_slice()).unwrap_or(&[]);
        let fx = tex_by_file.get(tf).map(|v| v.as_slice()).unwrap_or(&[]);
        let (nb, pt, px, ar, ab, cs) = patch_single_file_bytes(
            tf, platform, &orig_b, ft, text_overrides, fx, texture_overrides,
            region_patches, bugfixes, tbl, re_report, warnings, skipped_details,
        );
        if pt + px + ar + ab > 0 && fs::write(&fp, &nb).is_ok() {
            updated.push(tf);
            tot_t += pt; tot_x += px; tot_r += ar; tot_b += ab; csum |= cs;
        }
    }
    if updated.is_empty() {
        let _ = fs::remove_dir_all(stage_dir);
        return Ok((0, 0, 0, 0, false));
    }
    fs::copy(source_path, final_output).map_err(|e| format!("Копирование .7z: {e}"))?;
    let mut ucmd = std::process::Command::new(sz_exe);
    ucmd.current_dir(stage_dir).args(["u", "-y"]).arg(final_output);
    for tf in &updated { ucmd.arg(tf); }
    configure_silent_std_command(&mut ucmd);
    let status = ucmd.status().map_err(|e| format!("7z update: {e}"))?;
    let _ = fs::remove_dir_all(stage_dir);
    if !status.success() {
        return Err("Команда 7z u завершилась с ошибкой.".to_string());
    }
    Ok((tot_t, tot_x, tot_r, tot_b, csum))
}

/// Non-destructively patches a COPY of the original game file/archive/folder and never touches the original.
pub fn build_patched_copy(
    source_path: &Path,
    branch: &str,
    out_root: &Path,
    texts: &[StudioTextEntry],
    text_overrides: &BTreeMap<String, String>,
    textures: &[StudioTextureEntry],
    texture_overrides: &BTreeMap<String, String>,
    media: &[StudioMediaEntry],
    subtitle_overrides: &BTreeMap<String, Vec<SubtitleCue>>,
    region_patches: &[RegionProtectionFinding],
    bugfixes: &[OriginalBugFinding],
    tbl: Option<&TblMap>,
    re_report: Option<&ReAnalysisReport>,
) -> Result<StudioBuildResult, String> {
    let safe_branch: String = branch.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let out_dir = out_root.join("builds").join(&safe_branch);
    fs::create_dir_all(&out_dir).map_err(|e| format!("mkdir build dir: {e}"))?;

    let mut warnings = Vec::new();
    let mut skipped_details: Vec<BuildSkipDetail> = Vec::new();
    let mut patched_texts = 0usize;
    let mut patched_textures = 0usize;
    let mut patched_subtitles = 0usize;
    let mut applied_region = 0usize;
    let mut applied_bugs = 0usize;
    let mut checksum_recalculated = false;
    let built_at = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();

    let requested_texts = text_overrides.values().filter(|v| !v.trim().is_empty()).count();
    let requested_textures = texture_overrides.len();
    let requested_subs = subtitle_overrides.len();
    let requested_regions = region_patches.iter().filter(|r| r.enabled).count();
    let requested_bugs = bugfixes.iter().filter(|b| b.enabled).count();
    let requested_edits = requested_texts + requested_textures + requested_subs + requested_regions + requested_bugs;

    let fail_result = |reason: String, rec: String, out_p: String, warnings: Vec<String>, skipped_details: Vec<BuildSkipDetail>| {
        let skipped_count = skipped_details.len();
        Ok(StudioBuildResult {
            success: false,
            output_path: out_p,
            sha256: String::new(),
            branch: branch.to_string(),
            requested_edits,
            patched_texts: 0,
            patched_textures: 0,
            patched_subtitles: 0,
            applied_region_patches: 0,
            applied_bugfixes: 0,
            skipped_count,
            checksum_recalculated: false,
            failure_reason: Some(sanitize_no_emdash(&reason)),
            recommendation: Some(sanitize_no_emdash(&rec)),
            skipped_details,
            warnings,
            built_at: built_at.clone(),
        })
    };

    if !source_path.exists() {
        return fail_result(
            format!("Исходный файл или папка не найдены: {}", source_path.display()),
            "Проверьте, что диск подключен, файл не перемещен и путь доступен, затем повторно откройте игру.".to_string(),
            String::new(),
            warnings,
            skipped_details,
        );
    }

    if requested_edits == 0 {
        return fail_result(
            "Нет внесенных правок для записи в копию файла.".to_string(),
            "Отредактируйте хотя бы одну строку, текстуру или субтитр либо включите патч региона/бага 1G перед сборкой.".to_string(),
            String::new(),
            warnings,
            skipped_details,
        );
    }

    let final_output: PathBuf;

    if source_path.is_file() {
        let stem = source_path.file_stem().unwrap_or_default().to_string_lossy();
        let ext_raw = source_path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let ext_low = ext_raw.to_ascii_lowercase();
        let eff_platform = crate::target_resolver::detect_platform(source_path, Some(source_path));

        // 1. NATIVE ARCHIVE REPACKING (.zip / .dosz via zero-recompression raw_copy_file, .7z via silent 7z.exe)!
        if matches!(ext_low.as_str(), "zip" | "dosz") {
            let out_name = format!("{stem}_STORM_{safe_branch}.{ext_raw}");
            final_output = out_dir.join(out_name);
            match build_patched_zip_archive(
                source_path, &final_output, &eff_platform, texts, text_overrides,
                textures, texture_overrides, media, subtitle_overrides,
                region_patches, bugfixes, tbl, re_report, &mut warnings, &mut skipped_details,
            ) {
                Ok((pt, px, ps, ar, ab, cs)) => {
                    patched_texts = pt; patched_textures = px; patched_subtitles = ps;
                    applied_region = ar; applied_bugs = ab; checksum_recalculated = cs;
                    if pt + px + ps + ar + ab == 0 {
                        let first_r = skipped_details.first().map(|d| d.reason.clone()).unwrap_or_else(|| "Ни одна из правок не подошла для прямой записи в архив.".to_string());
                        let first_rec = skipped_details.first().map(|d| d.recommendation.clone()).unwrap_or_else(|| "Проверьте список пропущенных записей ниже, размер слотов и кодировку файлов внутри архива.".to_string());
                        return fail_result(
                            format!("Итоговый архив не создан: применено 0 из {requested_edits} правок. {first_r}"),
                            first_rec, String::new(), warnings, skipped_details,
                        );
                    }
                    warnings.push(format!("Итоговый архив .{ext_low} собран без пересжатия нетронутых файлов (готово к запуску в DOSBox Pure / RetroArch)."));
                }
                Err(e) => {
                    return fail_result(
                        format!("Ошибка сборки архива .{ext_low}: {e}"),
                        "Проверьте свободное место на диске и убедитесь, что архив не заблокирован другим процессом.".to_string(),
                        clean_windows_path(&final_output), warnings, skipped_details,
                    );
                }
            }
        } else if ext_low == "7z" {
            let out_name = format!("{stem}_STORM_{safe_branch}.{ext_raw}");
            final_output = out_dir.join(out_name);
            let stage_dir = out_dir.join(format!("_7z_stage_{safe_branch}"));
            match build_patched_7z_archive(
                source_path, &final_output, &stage_dir, &eff_platform, texts, text_overrides,
                textures, texture_overrides, region_patches, bugfixes, tbl, re_report,
                &mut warnings, &mut skipped_details,
            ) {
                Ok((pt, px, ar, ab, cs)) => {
                    patched_texts = pt; patched_textures = px; applied_region = ar;
                    applied_bugs = ab; checksum_recalculated = cs;
                    if pt + px + ar + ab == 0 {
                        return fail_result(
                            format!("Итоговый архив .7z не создан: применено 0 из {requested_edits} правок."),
                            "Проверьте, что изменяемые файлы доступны в архиве и не превышают фиксированные слоты.".to_string(),
                            String::new(), warnings, skipped_details,
                        );
                    }
                }
                Err(e) => {
                    return fail_result(
                        format!("Не удалось пересобрать .7z: {e}"),
                        "Убедитесь, что 7z.exe доступен в F:\\STORM ALL PROJECTS\\tools\\7z.exe, либо конвертируйте игру в .ZIP/.DOSZ.".to_string(),
                        String::new(), warnings, skipped_details,
                    );
                }
            }
        } else if matches!(
            ext_low.as_str(),
            "rar" | "iso" | "chd" | "rvz" | "wbfs" | "nsp" | "xci" | "cia" | "3ds" | "cso" | "gdi" | "cdi"
        ) {
            let manifest_path = out_dir.join(format!("{stem}_STORM_{safe_branch}_manifest.json"));
            let text_items: Vec<serde_json::Value> = texts
                .iter()
                .filter_map(|t| {
                    let tr = text_overrides.get(&t.id)?;
                    if tr.trim().is_empty() { return None; }
                    Some(serde_json::json!({
                        "index": t.index, "source_file": t.source_file, "location": t.location,
                        "encoding": t.encoding, "original": t.original, "translation": tr,
                    }))
                })
                .collect();
            let manifest = serde_json::json!({
                "source": clean_windows_path(source_path), "branch": branch,
                "container_format": ext_low.to_ascii_uppercase(),
                "texts": text_items, "textures_count": requested_textures, "subtitles_count": requested_subs,
            });
            let _ = fs::write(&manifest_path, serde_json::to_string_pretty(&manifest).unwrap_or_default());
            for t in texts {
                if text_overrides.get(&t.id).map(|v| !v.trim().is_empty()).unwrap_or(false) && skipped_details.len() < 40 {
                    skipped_details.push(BuildSkipDetail {
                        index: t.index,
                        location: format!("{} @ {}", t.source_file, t.location),
                        reason: format!("Файл упакован внутри образа/архива .{}", ext_low),
                        recommendation: "Для прямой пересборки используйте .ZIP/.DOSZ/.7Z или пересоберите оптический образ через chdman/mkisofs.".to_string(),
                        byte_len: t.byte_len, max_bytes: t.max_bytes.unwrap_or(0),
                    });
                }
            }
            for m in media {
                if let Some(cues) = subtitle_overrides.get(&m.id) {
                    let srt_p = out_dir.join("subtitles").join(Path::new(&m.name).with_extension("srt"));
                    if let Some(p) = srt_p.parent() { let _ = fs::create_dir_all(p); }
                    let _ = fs::write(&srt_p, format_srt(cues).as_bytes());
                }
            }
            let sz_h = fs::metadata(source_path).map(|m| format_bytes_human(m.len())).unwrap_or_default();
            warnings.push(format!("Правки сохранены в манифест: {}", clean_windows_path(&manifest_path)));
            return fail_result(
                format!("Нельзя безопасно перезаписать бинарные смещения напрямую внутри образа/RAR .{} ({sz_h}).", ext_low.to_ascii_uppercase()),
                format!("Все правки сохранены в манифест {}. Распакуйте целевые файлы или пересоберите образ профильной утилитой (chdman/mkisofs/7z).", clean_windows_path(&manifest_path)),
                clean_windows_path(&manifest_path), warnings, skipped_details,
            );
        } else {
            let file_sz = fs::metadata(source_path).map(|m| m.len()).unwrap_or(0);
            if file_sz > 256 * 1024 * 1024 {
                return fail_result(
                    format!("Файл слишком велик для прямой правки в памяти ({}).", format_bytes_human(file_sz)),
                    "Выделите отдельный файл ресурсов/текста внутри игры либо используйте специализированный инструмент пересборки.".to_string(),
                    String::new(), warnings, skipped_details,
                );
            }
            let out_name = if ext_raw.is_empty() {
                format!("{stem}_STORM_{safe_branch}")
            } else {
                format!("{stem}_STORM_{safe_branch}.{ext_raw}")
            };
            final_output = out_dir.join(out_name);
            let raw = match fs::read(source_path) {
                Ok(b) => b,
                Err(e) => {
                    return fail_result(
                        format!("Не удалось прочитать исходный файл: {e}"),
                        "Проверьте, не заблокирован ли файл эмулятором/антивирусом и есть ли права на чтение.".to_string(),
                        String::new(), warnings, skipped_details,
                    );
                }
            };
            let ft: Vec<&StudioTextEntry> = texts.iter().collect();
            let fx: Vec<&StudioTextureEntry> = textures.iter().collect();
            let rel_name = source_path.file_name().unwrap_or_default().to_string_lossy().to_string();
            let (patched_raw, pt, px, ar, ab, cs) = patch_single_file_bytes(
                &rel_name, &eff_platform, &raw, &ft, text_overrides, &fx, texture_overrides,
                region_patches, bugfixes, tbl, re_report, &mut warnings, &mut skipped_details,
            );
            patched_texts = pt; patched_textures = px; applied_region = ar;
            applied_bugs = ab; checksum_recalculated = cs;
            let total_applied = patched_texts + patched_textures + patched_subtitles + applied_region + applied_bugs;
            if total_applied == 0 {
                let first_r = skipped_details.first().map(|d| d.reason.clone()).unwrap_or_else(|| "Ни одна из внесенных правок не подошла для прямой записи.".to_string());
                let first_rec = skipped_details.first().map(|d| d.recommendation.clone()).unwrap_or_else(|| "Проверьте список пропущенных записей ниже, размер слотов, кодировку .TBL и структуру файла.".to_string());
                return fail_result(
                    format!("Новый файл не создан: применено 0 из {requested_edits} правок. {first_r}"),
                    first_rec, String::new(), warnings, skipped_details,
                );
            }
            if let Err(e) = fs::write(&final_output, &patched_raw) {
                return fail_result(
                    format!("Ошибка записи нового файла: {e}"),
                    "Убедитесь, что файл не открыт в эмуляторе, достаточно свободного места и есть права на запись в папку сборки.".to_string(),
                    clean_windows_path(&final_output), warnings, skipped_details,
                );
            }
        }
    } else {
        let folder_name = source_path.file_name().unwrap_or_default().to_string_lossy();
        let eff_platform = crate::target_resolver::detect_platform(source_path, None);
        final_output = out_dir.join(format!("{folder_name}_STORM_{safe_branch}"));
        fs::create_dir_all(&final_output).map_err(|e| e.to_string())?;

        let mut by_file: HashMap<String, Vec<&StudioTextEntry>> = HashMap::new();
        for entry in texts {
            if text_overrides.get(&entry.id).map(|v| !v.trim().is_empty()).unwrap_or(false) {
                by_file.entry(entry.source_file.clone()).or_default().push(entry);
            }
        }
        for (rel, ft) in by_file {
            let rel_path = Path::new(&rel);
            let rel_safe = !rel_path.is_absolute()
                && !rel_path.components().any(|c| {
                    matches!(
                        c,
                        std::path::Component::ParentDir
                            | std::path::Component::RootDir
                            | std::path::Component::Prefix(_)
                    )
                });
            if !rel_safe {
                warnings.push(format!("Заблокирован небезопасный относительный путь при сборке: {rel}"));
                continue;
            }
            let src_file = source_path.join(rel_path);
            let dst_file = final_output.join(rel_path);
            if let Some(p) = dst_file.parent() { let _ = fs::create_dir_all(p); }
            if src_file.is_file() {
                if let Ok(orig_b) = fs::read(&src_file) {
                    if orig_b.len() <= 64 * 1024 * 1024 {
                        let (nb, pt, px, ar, ab, cs) = patch_single_file_bytes(
                            &rel, &eff_platform, &orig_b, &ft, text_overrides, &[], texture_overrides,
                            region_patches, bugfixes, tbl, re_report, &mut warnings, &mut skipped_details,
                        );
                        if pt + px + ar + ab > 0 && fs::write(&dst_file, &nb).is_ok() {
                            patched_texts += pt; patched_textures += px; applied_region += ar;
                            applied_bugs += ab; checksum_recalculated |= cs;
                            continue;
                        }
                    }
                }
            }
            let manifest = ft
                .iter()
                .filter_map(|e| text_overrides.get(&e.id).map(|t| serde_json::json!({"location": e.location, "original": e.original, "translation": t})))
                .collect::<Vec<_>>();
            warnings.push(format!(
                "Файл {rel} не удалось пропатчить бинарно - сохранен манифест .storm_patch.json ({} записей).",
                manifest.len()
            ));
            let _ = fs::write(
                dst_file.with_extension("storm_patch.json"),
                serde_json::to_string_pretty(&manifest).unwrap_or_default(),
            );
        }

        for tex in textures {
            if let Some(ed) = texture_overrides.get(&tex.id) {
                let src_ed = Path::new(ed);
                if src_ed.is_file() {
                    let safe_fallback = sanitize_archive_filename(&tex.name);
                    let rel = Path::new(&tex.source_file)
                        .strip_prefix(source_path)
                        .ok()
                        .and_then(|p| validate_relative_archive_member(&p.to_string_lossy()).ok())
                        .unwrap_or_else(|| PathBuf::from(&safe_fallback));
                    let dst = final_output.join(&rel);
                    if let Some(p) = dst.parent() { let _ = fs::create_dir_all(p); }
                    let ext_l = dst.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    let orig_src = source_path.join(rel);
                    let wrote = if matches!(ext_l.as_str(), "lbm" | "bbm" | "pcx") && orig_src.is_file() {
                        fs::read(&orig_src).ok()
                            .and_then(|ob| patch_standalone_image_bytes(&ext_l, &ob, src_ed))
                            .map(|nb| fs::write(&dst, &nb).is_ok())
                            .unwrap_or(false)
                    } else {
                        fs::copy(src_ed, &dst).is_ok()
                    };
                    if wrote { patched_textures += 1; }
                }
            }
        }

        for m in media {
            if let Some(cues) = subtitle_overrides.get(&m.id) {
                let srt_name = Path::new(&m.name).with_extension("srt");
                let dst = final_output.join("subtitles").join(srt_name);
                if let Some(p) = dst.parent() { let _ = fs::create_dir_all(p); }
                if fs::write(&dst, format_srt(cues).as_bytes()).is_ok() {
                    patched_subtitles += cues.len();
                }
            }
        }
    }

    let sha256 = if final_output.is_file() {
        compute_file_sha256_streaming(&final_output)
    } else {
        String::new()
    };
    let skipped_count = skipped_details.len();
    let (failure_reason, recommendation) = if skipped_count > 0 {
        let rec = skipped_details
            .first()
            .map(|d| d.recommendation.clone())
            .unwrap_or_else(|| "Проверьте пропущенные записи ниже и сократите строки или пересоберите сжатые блоки.".to_string());
        (
            Some(format!("Сборка выполнена частично: пропущено {skipped_count} правок из {requested_edits}.")),
            Some(rec),
        )
    } else {
        (None, None)
    };

    Ok(StudioBuildResult {
        success: true,
        output_path: clean_windows_path(&final_output),
        sha256,
        branch: branch.to_string(),
        requested_edits,
        patched_texts,
        patched_textures,
        patched_subtitles,
        applied_region_patches: applied_region,
        applied_bugfixes: applied_bugs,
        skipped_count,
        checksum_recalculated,
        failure_reason,
        recommendation,
        skipped_details,
        warnings,
        built_at,
    })
}

fn probe_chd_info(path: &Path) -> Option<String> {
    let chdman = resolve_external_tool("chdman.exe")?;
    let mut cmd = std::process::Command::new(chdman);
    cmd.args(["info", "-i"]).arg(path);
    configure_silent_std_command(&mut cmd);
    let out = cmd.output().ok()?;
    let txt = String::from_utf8_lossy(&out.stdout);
    let mut parts = vec!["CHD Disc".to_string()];
    for line in txt.lines() {
        let t = line.trim();
        if t.starts_with("Logical size:") || t.starts_with("Compression:") || t.starts_with("SHA1:") {
            parts.push(t.to_string());
        }
    }
    Some(parts.join(" | "))
}

pub(crate) fn resolve_external_tool(exe_name: &str) -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p1 = dir.join("tools").join(exe_name);
            if p1.is_file() { return Some(p1); }
            let p2 = dir.join(exe_name);
            if p2.is_file() { return Some(p2); }
        }
    }
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let cand = dir.join(exe_name);
            if cand.is_file() { return Some(cand); }
        }
    }
    if exe_name.eq_ignore_ascii_case("7z.exe") {
        for cand in [
            r"C:\Program Files\7-Zip\7z.exe",
            r"C:\Program Files (x86)\7-Zip\7z.exe",
        ] {
            let p = PathBuf::from(cand);
            if p.is_file() { return Some(p); }
        }
    }
    let legacy = Path::new(r"F:\STORM ALL PROJECTS\tools").join(exe_name);
    if legacy.is_file() {
        return Some(legacy);
    }
    None
}

pub(crate) fn resolve_1g_bugs_registry(tools_dir: Option<&str>) -> Option<PathBuf> {
    if let Some(td) = tools_dir {
        let p = Path::new(td).join("..").join("known_1g_bugs_registry.json");
        if p.is_file() { return Some(p); }
        let p2 = Path::new(td).join("known_1g_bugs_registry.json");
        if p2.is_file() { return Some(p2); }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let p = dir.join("tools").join("known_1g_bugs_registry.json");
            if p.is_file() { return Some(p); }
        }
    }
    let legacy = PathBuf::from(r"F:\STORM ALL PROJECTS\tools\known_1g_bugs_registry.json");
    if legacy.is_file() { return Some(legacy); }
    None
}

fn is_reserved_dos_name(stem: &str) -> bool {
    let up = stem.to_ascii_uppercase();
    matches!(
        up.as_str(),
        "CON" | "PRN" | "AUX" | "NUL"
            | "COM1" | "COM2" | "COM3" | "COM4" | "COM5" | "COM6" | "COM7" | "COM8" | "COM9"
            | "LPT1" | "LPT2" | "LPT3" | "LPT4" | "LPT5" | "LPT6" | "LPT7" | "LPT8" | "LPT9"
    )
}

pub(crate) fn sanitize_archive_filename(raw: &str) -> String {
    let had_sep = raw.contains('/') || raw.contains('\\');
    let mut cleaned = String::with_capacity(raw.len());
    let mut modified = had_sep;
    for ch in raw.chars() {
        if ch.is_control() {
            modified = true;
            continue;
        }
        if matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            cleaned.push('_');
            modified = true;
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim().trim_end_matches('.').trim();
    if trimmed != cleaned {
        modified = true;
    }
    let mut base = if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        modified = true;
        "_entry".to_string()
    } else {
        trimmed.to_string()
    };

    let (stem_raw, ext_raw) = match base.rfind('.') {
        Some(idx) if idx > 0 && base.len() - idx <= 17 => (&base[..idx], &base[idx..]),
        _ => (base.as_str(), ""),
    };
    let mut stem = stem_raw.trim_end_matches('.').trim().to_string();
    let first_seg = stem.split('.').next().unwrap_or("");
    if is_reserved_dos_name(first_seg) {
        stem = format!("_{stem}");
        modified = true;
    }
    if stem.is_empty() {
        stem = "_entry".to_string();
        modified = true;
    }
    if stem.chars().count() > 120 {
        stem = stem.chars().take(120).collect();
        modified = true;
    }
    if modified {
        let mut h = crc32fast::Hasher::new();
        h.update(raw.as_bytes());
        let hash = h.finalize();
        base = format!("{stem}_{hash:08x}{ext_raw}");
    } else {
        base = format!("{stem}{ext_raw}");
    }
    base
}

pub(crate) fn validate_relative_archive_member(rel: &str) -> Result<PathBuf, String> {
    use std::path::Component;
    let norm = rel.replace('\\', "/");
    if norm.is_empty() || norm.starts_with('/') || norm.contains('\0') {
        return Err(format!("Unsafe archive member path: {rel}"));
    }
    let p = Path::new(&norm);
    let mut out = PathBuf::new();
    for comp in p.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                let first = s.split('.').next().unwrap_or("");
                if is_reserved_dos_name(first) {
                    return Err(format!("Reserved DOS name in archive member: {rel}"));
                }
                out.push(seg);
            }
            Component::CurDir => {}
            _ => return Err(format!("Traversal rejected in archive member: {rel}")),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(format!("Empty archive member path: {rel}"));
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum PickleVal {
    Mark,
    None,
    #[allow(dead_code)]
    Bool(bool),
    Int(i128),
    Bytes(Vec<u8>),
    Str(String),
    List(Vec<PickleVal>),
    Tuple(Vec<PickleVal>),
    Dict(Vec<(PickleVal, PickleVal)>),
}

fn pickle_val_to_u64(v: &PickleVal) -> Option<u64> {
    match v {
        PickleVal::Int(n) if *n >= 0 => u64::try_from(*n).ok(),
        _ => None,
    }
}

fn pickle_val_to_string(v: &PickleVal) -> Option<String> {
    match v {
        PickleVal::Str(s) => Some(s.clone()),
        PickleVal::Bytes(b) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

fn parse_pickle_line<'a>(data: &'a [u8], pos: &mut usize) -> Result<&'a [u8], String> {
    let start = *pos;
    while *pos < data.len() && data[*pos] != b'\n' {
        *pos += 1;
    }
    if *pos >= data.len() {
        return Err("Unexpected EOF reading pickle line".to_string());
    }
    let slice = &data[start..*pos];
    *pos += 1;
    Ok(slice)
}

fn parse_pickle_i128_le(bytes: &[u8]) -> i128 {
    if bytes.is_empty() {
        return 0;
    }
    let neg = (bytes[bytes.len() - 1] & 0x80) != 0;
    let mut acc: i128 = 0;
    for (i, &b) in bytes.iter().take(16).enumerate() {
        acc |= (b as i128) << (i * 8);
    }
    if neg && bytes.len() < 16 {
        let sign_bits = !0i128 << (bytes.len() * 8);
        acc |= sign_bits;
    }
    acc
}

fn safe_decode_pickle_data(data: &[u8]) -> Result<PickleVal, String> {
    if data.len() > 64 * 1024 * 1024 {
        return Err("Pickle index exceeds 64 MiB safety limit".to_string());
    }
    let mut pos = 0usize;
    let mut stack: Vec<PickleVal> = Vec::new();
    let mut memo: HashMap<u64, PickleVal> = HashMap::new();
    let mut ops = 0usize;

    let read_exact = |p: &mut usize, n: usize| -> Result<&[u8], String> {
        let end = p.checked_add(n).ok_or_else(|| "Pickle length overflow".to_string())?;
        if end > data.len() {
            return Err("Unexpected EOF in pickle stream".to_string());
        }
        let s = &data[*p..end];
        *p = end;
        Ok(s)
    };
    let pop_mark = |stk: &mut Vec<PickleVal>| -> Result<Vec<PickleVal>, String> {
        let idx = stk
            .iter()
            .rposition(|v| matches!(v, PickleVal::Mark))
            .ok_or_else(|| "Pickle MARK missing".to_string())?;
        let items = stk.split_off(idx + 1);
        stk.pop();
        Ok(items)
    };

    while pos < data.len() {
        ops += 1;
        if ops > 500_000 {
            return Err("Pickle opcode count exceeded safety limit".to_string());
        }
        let op = data[pos];
        pos += 1;
        match op {
            b'.' => {
                // STOP
                return stack.pop().ok_or_else(|| "Empty pickle stack at STOP".to_string());
            }
            0x80 => { let _ = read_exact(&mut pos, 1)?; } // PROTO
            0x95 => { let _ = read_exact(&mut pos, 8)?; } // FRAME
            b'(' => stack.push(PickleVal::Mark), // MARK
            b'N' => stack.push(PickleVal::None), // NONE
            0x88 => stack.push(PickleVal::Bool(true)), // NEWTRUE
            0x89 => stack.push(PickleVal::Bool(false)), // NEWFALSE
            b'}' => stack.push(PickleVal::Dict(Vec::new())), // EMPTY_DICT
            b']' => stack.push(PickleVal::List(Vec::new())), // EMPTY_LIST
            b')' => stack.push(PickleVal::Tuple(Vec::new())), // EMPTY_TUPLE
            0x85 => { // TUPLE1
                let a = stack.pop().ok_or("TUPLE1 underflow")?;
                stack.push(PickleVal::Tuple(vec![a]));
            }
            0x86 => { // TUPLE2
                let b = stack.pop().ok_or("TUPLE2 underflow")?;
                let a = stack.pop().ok_or("TUPLE2 underflow")?;
                stack.push(PickleVal::Tuple(vec![a, b]));
            }
            0x87 => { // TUPLE3
                let c = stack.pop().ok_or("TUPLE3 underflow")?;
                let b = stack.pop().ok_or("TUPLE3 underflow")?;
                let a = stack.pop().ok_or("TUPLE3 underflow")?;
                stack.push(PickleVal::Tuple(vec![a, b, c]));
            }
            b't' => { // TUPLE
                let items = pop_mark(&mut stack)?;
                stack.push(PickleVal::Tuple(items));
            }
            b'l' => { // LIST
                let items = pop_mark(&mut stack)?;
                stack.push(PickleVal::List(items));
            }
            b'd' => { // DICT
                let items = pop_mark(&mut stack)?;
                let mut pairs = Vec::with_capacity(items.len() / 2);
                let mut it = items.into_iter();
                while let (Some(k), Some(v)) = (it.next(), it.next()) {
                    pairs.push((k, v));
                }
                stack.push(PickleVal::Dict(pairs));
            }
            b'a' => { // APPEND
                let val = stack.pop().ok_or("APPEND underflow")?;
                if let Some(PickleVal::List(lst)) = stack.last_mut() {
                    lst.push(val);
                } else {
                    return Err("APPEND target is not list".to_string());
                }
            }
            b'e' => { // APPENDS
                let items = pop_mark(&mut stack)?;
                if let Some(PickleVal::List(lst)) = stack.last_mut() {
                    lst.extend(items);
                } else {
                    return Err("APPENDS target is not list".to_string());
                }
            }
            b's' => { // SETITEM
                let val = stack.pop().ok_or("SETITEM underflow")?;
                let key = stack.pop().ok_or("SETITEM underflow")?;
                if let Some(PickleVal::Dict(d)) = stack.last_mut() {
                    d.push((key, val));
                } else {
                    return Err("SETITEM target is not dict".to_string());
                }
            }
            b'u' => { // SETITEMS
                let items = pop_mark(&mut stack)?;
                if let Some(PickleVal::Dict(d)) = stack.last_mut() {
                    let mut it = items.into_iter();
                    while let (Some(k), Some(v)) = (it.next(), it.next()) {
                        d.push((k, v));
                    }
                } else {
                    return Err("SETITEMS target is not dict".to_string());
                }
            }
            b'K' => { // BININT1
                let b = read_exact(&mut pos, 1)?[0];
                stack.push(PickleVal::Int(b as i128));
            }
            b'M' => { // BININT2
                let b = read_exact(&mut pos, 2)?;
                stack.push(PickleVal::Int(u16::from_le_bytes([b[0], b[1]]) as i128));
            }
            b'J' => { // BININT
                let b = read_exact(&mut pos, 4)?;
                stack.push(PickleVal::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i128));
            }
            b'I' => { // INT (ASCII)
                let line = String::from_utf8_lossy(parse_pickle_line(data, &mut pos)?);
                let s = line.trim();
                if s == "01" {
                    stack.push(PickleVal::Bool(true));
                } else if s == "00" {
                    stack.push(PickleVal::Bool(false));
                } else {
                    let n = s.parse::<i128>().map_err(|e| format!("Bad INT: {e}"))?;
                    stack.push(PickleVal::Int(n));
                }
            }
            b'L' => { // LONG (ASCII)
                let line = String::from_utf8_lossy(parse_pickle_line(data, &mut pos)?);
                let s = line.trim().trim_end_matches('L');
                let n = s.parse::<i128>().map_err(|e| format!("Bad LONG: {e}"))?;
                stack.push(PickleVal::Int(n));
            }
            0x8A => { // LONG1
                let n = read_exact(&mut pos, 1)?[0] as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Int(parse_pickle_i128_le(b)));
            }
            0x8B => { // LONG4
                let lb = read_exact(&mut pos, 4)?;
                let n = i32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]).max(0) as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Int(parse_pickle_i128_le(b)));
            }
            b'G' => { // BINFLOAT
                let _ = read_exact(&mut pos, 8)?;
                stack.push(PickleVal::Int(0));
            }
            0x8C => { // SHORT_BINUNICODE
                let n = read_exact(&mut pos, 1)?[0] as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Str(String::from_utf8_lossy(b).into_owned()));
            }
            b'X' => { // BINUNICODE
                let lb = read_exact(&mut pos, 4)?;
                let n = u32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]) as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Str(String::from_utf8_lossy(b).into_owned()));
            }
            0x8D => { // BINUNICODE8
                let lb = read_exact(&mut pos, 8)?;
                let n = u64::from_le_bytes([lb[0], lb[1], lb[2], lb[3], lb[4], lb[5], lb[6], lb[7]]) as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Str(String::from_utf8_lossy(b).into_owned()));
            }
            b'V' => { // UNICODE
                let line = parse_pickle_line(data, &mut pos)?;
                stack.push(PickleVal::Str(String::from_utf8_lossy(line).into_owned()));
            }
            b'C' => { // SHORT_BINBYTES
                let n = read_exact(&mut pos, 1)?[0] as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Bytes(b.to_vec()));
            }
            b'B' => { // BINBYTES
                let lb = read_exact(&mut pos, 4)?;
                let n = u32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]) as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Bytes(b.to_vec()));
            }
            0x8E => { // BINBYTES8
                let lb = read_exact(&mut pos, 8)?;
                let n = u64::from_le_bytes([lb[0], lb[1], lb[2], lb[3], lb[4], lb[5], lb[6], lb[7]]) as usize;
                let b = read_exact(&mut pos, n)?;
                stack.push(PickleVal::Bytes(b.to_vec()));
            }
            b'U' => { // SHORT_BINSTRING
                let n = read_exact(&mut pos, 1)?[0] as usize;
                let b = read_exact(&mut pos, n)?;
                let s: String = b.iter().map(|&c| c as char).collect();
                stack.push(PickleVal::Str(s));
            }
            b'T' => { // BINSTRING
                let lb = read_exact(&mut pos, 4)?;
                let n = i32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]).max(0) as usize;
                let b = read_exact(&mut pos, n)?;
                let s: String = b.iter().map(|&c| c as char).collect();
                stack.push(PickleVal::Str(s));
            }
            b'S' => { // STRING
                let line = String::from_utf8_lossy(parse_pickle_line(data, &mut pos)?);
                let s = line.trim().trim_matches('\'').trim_matches('"').to_string();
                stack.push(PickleVal::Str(s));
            }
            0x94 => { // MEMOIZE
                if let Some(top) = stack.last().cloned() {
                    memo.insert(memo.len() as u64, top);
                }
            }
            b'q' => { // BINPUT
                let id = read_exact(&mut pos, 1)?[0] as u64;
                if let Some(top) = stack.last().cloned() { memo.insert(id, top); }
            }
            b'r' => { // LONG_BINPUT
                let lb = read_exact(&mut pos, 4)?;
                let id = u32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]) as u64;
                if let Some(top) = stack.last().cloned() { memo.insert(id, top); }
            }
            b'h' => { // BINGET
                let id = read_exact(&mut pos, 1)?[0] as u64;
                let v = memo.get(&id).cloned().ok_or("BINGET missing memo")?;
                stack.push(v);
            }
            b'j' => { // LONG_BINGET
                let lb = read_exact(&mut pos, 4)?;
                let id = u32::from_le_bytes([lb[0], lb[1], lb[2], lb[3]]) as u64;
                let v = memo.get(&id).cloned().ok_or("LONG_BINGET missing memo")?;
                stack.push(v);
            }
            b'p' => { // PUT
                let line = String::from_utf8_lossy(parse_pickle_line(data, &mut pos)?);
                let id = line.trim().parse::<u64>().unwrap_or(0);
                if let Some(top) = stack.last().cloned() { memo.insert(id, top); }
            }
            b'g' => { // GET
                let line = String::from_utf8_lossy(parse_pickle_line(data, &mut pos)?);
                let id = line.trim().parse::<u64>().unwrap_or(0);
                let v = memo.get(&id).cloned().ok_or("GET missing memo")?;
                stack.push(v);
            }
            b'0' => { let _ = stack.pop(); } // POP
            b'1' => { let _ = pop_mark(&mut stack)?; } // POP_MARK
            b'2' => { if let Some(top) = stack.last().cloned() { stack.push(top); } } // DUP
            // Explicitly block all executable / unsafe opcodes
            b'c' | 0x93 | b'R' | 0x81 | 0x92 | b'b' | b'i' | b'o' | b'P' | b'Q' | 0x82 | 0x83 | 0x84 => {
                return Err(format!("Unsafe pickle opcode rejected: 0x{op:02X}"));
            }
            _ => {
                return Err(format!("Unsupported pickle opcode: 0x{op:02X}"));
            }
        }
    }
    Err("Pickle stream missing STOP opcode".to_string())
}

fn extract_renpy_rpa_native(
    rpa_path: &Path,
    out_dir: &Path,
) -> (Vec<StudioTextEntry>, Vec<StudioTextureEntry>, Option<String>) {
    use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
    let Ok(file) = fs::File::open(rpa_path) else {
        return (Vec::new(), Vec::new(), None);
    };
    let mut reader = BufReader::new(file);
    let mut hdr = String::new();
    if reader.read_line(&mut hdr).is_err() {
        return (Vec::new(), Vec::new(), None);
    }
    let hdr_t = hdr.trim();
    let parts: Vec<&str> = hdr_t.split_whitespace().collect();
    let (idx_off, key): (u64, u64) = if hdr_t.starts_with("RPA-3.0") && parts.len() >= 3 {
        let Ok(o) = u64::from_str_radix(parts[1], 16) else { return (Vec::new(), Vec::new(), None) };
        let Ok(k) = u64::from_str_radix(parts[2], 16) else { return (Vec::new(), Vec::new(), None) };
        (o, k)
    } else if hdr_t.starts_with("RPA-2.0") && parts.len() >= 2 {
        let Ok(o) = u64::from_str_radix(parts[1], 16) else { return (Vec::new(), Vec::new(), None) };
        (o, 0)
    } else {
        return (Vec::new(), Vec::new(), None);
    };

    if reader.seek(SeekFrom::Start(idx_off)).is_err() {
        return (Vec::new(), Vec::new(), Some("RPA error: invalid index offset".to_string()));
    }
    let mut zbytes = Vec::new();
    if reader.by_ref().take(32 * 1024 * 1024).read_to_end(&mut zbytes).is_err() {
        return (Vec::new(), Vec::new(), Some("RPA error: failed reading index".to_string()));
    }
    let mut dec = flate2::read::ZlibDecoder::new(zbytes.as_slice());
    let mut raw_pickle = Vec::new();
    if dec.by_ref().take(64 * 1024 * 1024).read_to_end(&mut raw_pickle).is_err() {
        return (Vec::new(), Vec::new(), Some("RPA error: zlib decompress failed".to_string()));
    }
    let parsed = match safe_decode_pickle_data(&raw_pickle) {
        Ok(v) => v,
        Err(e) => return (Vec::new(), Vec::new(), Some(format!("RPA error: {e}"))),
    };
    let PickleVal::Dict(entries_map) = parsed else {
        return (Vec::new(), Vec::new(), Some("RPA error: index root is not dict".to_string()));
    };

    static RE_SAY: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    let re_say = RE_SAY.get_or_init(|| {
        Regex::new(r#"^\s*(?:([A-Za-z0-9_]+)\s+)?"((?:\\.|[^"\\])+)"\s*$"#).expect("rpa regex")
    });

    let mut texts = Vec::new();
    let mut textures = Vec::new();
    let info = format!("Ren'Py RPA ({} files)", entries_map.len());
    let _ = fs::create_dir_all(out_dir);

    for (k_val, v_val) in entries_map.iter().take(250) {
        let Some(name) = pickle_val_to_string(k_val) else { continue };
        let list_items = match v_val {
            PickleVal::List(l) => l.as_slice(),
            PickleVal::Tuple(t) => t.as_slice(),
            _ => continue,
        };
        let Some(first_entry) = list_items.first() else { continue };
        let tup = match first_entry {
            PickleVal::Tuple(t) => t.as_slice(),
            PickleVal::List(l) => l.as_slice(),
            _ => continue,
        };
        if tup.len() < 2 {
            continue;
        }
        let Some(off_enc) = pickle_val_to_u64(&tup[0]) else { continue };
        let Some(len_enc) = pickle_val_to_u64(&tup[1]) else { continue };
        let prefix: &[u8] = if tup.len() >= 3 {
            match &tup[2] {
                PickleVal::Bytes(b) => b.as_slice(),
                PickleVal::Str(s) => s.as_bytes(),
                _ => &[],
            }
        } else {
            &[]
        };
        let foff = off_enc ^ key;
        let flen = len_enc ^ key;
        let low = name.to_ascii_lowercase();

        if low.ends_with(".rpy") && texts.len() < 600 && flen < 2 * 1024 * 1024 {
            if reader.seek(SeekFrom::Start(foff)).is_ok() {
                let mut raw = prefix.to_vec();
                let _ = reader.by_ref().take(flen).read_to_end(&mut raw);
                let txt_data = String::from_utf8_lossy(&raw);
                for (li, line) in txt_data.lines().enumerate() {
                    if let Some(cap) = re_say.captures(line) {
                        let tx = cap.get(2).map(|m| m.as_str()).unwrap_or("");
                        if tx.len() >= 2 {
                            let spk = cap.get(1).map(|m| m.as_str()).unwrap_or("DIALOG");
                            texts.push(StudioTextEntry {
                                id: format!("rpa_{:05}", texts.len() + 1),
                                index: texts.len() + 1,
                                source_file: name.clone(),
                                location: format!("L{}:{spk}", li + 1),
                                encoding: "UTF-8".to_string(),
                                offset: None,
                                max_bytes: None,
                                original: tx.to_string(),
                                translation: String::new(),
                                context: "RenPy-RPA".to_string(),
                                status: "untranslated".to_string(),
                                warnings: Vec::new(),
                                byte_len: 0,
                                pointer_offset: None,
                                pointer_width: None,
                                pointer_base: None,
                                pointer_be: false,
                                container_path: None,
                                review_state: String::new(),
                            });
                            if texts.len() >= 600 {
                                break;
                            }
                        }
                    }
                }
            }
        } else if low.ends_with(".png") && textures.len() < 24 && flen < 4 * 1024 * 1024 {
            if reader.seek(SeekFrom::Start(foff)).is_ok() {
                let mut raw = prefix.to_vec();
                let _ = reader.by_ref().take(flen).read_to_end(&mut raw);
                let base_name = Path::new(&name)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("tex.png");
                let safe_stem: String = base_name
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                    .take(40)
                    .collect();
                let fp = out_dir.join(format!("rpa_{:02}_{safe_stem}.png", textures.len()));
                if fs::write(&fp, &raw).is_ok() {
                    let (w, h) = image::image_dimensions(&fp).unwrap_or((0, 0));
                    textures.push(StudioTextureEntry {
                        id: format!("rpatx_{:03}", textures.len() + 1),
                        name: base_name.to_string(),
                        source_file: base_name.to_string(),
                        format: "png".to_string(),
                        rom_offset: None,
                        rom_byte_len: None,
                        width: w,
                        height: h,
                        original_png_path: fp.to_string_lossy().to_string(),
                        edited_png_path: None,
                        original_url: None,
                        edited_url: None,
                        is_modified: false,
                    });
                }
            }
        }
    }

    (texts, textures, Some(info))
}

fn extract_rgss_marshal_py(python_exe: &str, rgss_path: &Path) -> (Vec<StudioTextEntry>, Option<String>) {
    // Lightweight pure-Python Ruby Marshal 4.8 UTF-8/ASCII string extractor for RPG Maker XP/VX/VXAce
    let py = r#"
import sys, json, re
src = sys.argv[1]
res = {"texts": [], "info": "RPG Maker RGSS"}
try:
    with open(src, "rb") as f:
        data = f.read(4 * 1024 * 1024)
    if data[:2] == b"\x04\x08":
        seen = set()
        # Extract Marshal string tokens (0x22 '"' + len + UTF-8 bytes)
        i = 2
        n = len(data)
        while i + 3 < n and len(res["texts"]) < 400:
            if data[i] == 0x22:
                lb = data[i+1]
                if 6 <= lb <= 127:
                    slen = lb - 5
                    if i + 2 + slen <= n:
                        raw = data[i+2:i+2+slen]
                        try:
                            s = raw.decode("utf-8").strip()
                            if len(s) >= 2 and any(c.isalpha() for c in s) and s not in seen:
                                if not re.match(r"^[A-Za-z0-9_./:-]+$", s) or len(s) >= 4:
                                    seen.add(s)
                                    res["texts"].append({"off": f"0x{i:06X}", "text": s})
                        except Exception:
                            pass
                        i += 2 + slen
                        continue
            i += 1
        res["info"] = f"RPG Maker RGSS ({len(res['texts'])} strings)"
except Exception as e:
    res["info"] = f"RGSS error: {e}"
print(json.dumps(res, ensure_ascii=False))
"#;
    let mut cmd = std::process::Command::new(python_exe);
    cmd.arg("-c").arg(py).arg(rgss_path);
    configure_silent_std_command(&mut cmd);
    let Ok(out) = cmd.output() else { return (Vec::new(), None) };
    let stdout = String::from_utf8_lossy(&out.stdout);
    let line = stdout.lines().rev().find(|l| l.trim_start().starts_with('{')).unwrap_or("");
    let Ok(v) = serde_json::from_str::<Value>(line) else { return (Vec::new(), None) };
    let fname = rgss_path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let mut texts = Vec::new();
    if let Some(arr) = v.get("texts").and_then(|x| x.as_array()) {
        for (i, it) in arr.iter().enumerate() {
            let off = it.get("off").and_then(|x| x.as_str()).unwrap_or("");
            let tx = it.get("text").and_then(|x| x.as_str()).unwrap_or("");
            texts.push(StudioTextEntry {
                id: format!("rgss_{:05}", i + 1),
                index: i + 1,
                source_file: fname.clone(),
                location: off.to_string(),
                encoding: "UTF-8".to_string(),
                offset: None,
                max_bytes: None,
                original: tx.to_string(),
                translation: String::new(),
                context: "RGSS".to_string(),
                status: "untranslated".to_string(),
                warnings: Vec::new(),
                byte_len: 0,
                pointer_offset: None,
                pointer_width: None,
                pointer_base: None,
                pointer_be: false,
                container_path: None,
                review_state: String::new(),
            });
        }
    }
    let info = v.get("info").and_then(|x| x.as_str()).map(|s| s.to_string());
    (texts, info)
}

fn classify_archive_entry(name: &str, sz: usize) -> Option<u8> {
    if is_dos_driver_or_system_noise(name) || sz == 0 || sz > 64 * 1024 * 1024 {
        return None;
    }
    let low = name.to_ascii_lowercase();
    let base = low.rsplit(['/', '\\']).next().unwrap_or(&low);

    // Tier 0: primary game data containers & structured text tables
    const T0_EXTS: &[&str] = &[
        ".xld", ".gff", ".dax", ".bsa", ".pak", ".mix", ".wad", ".grp", ".res", ".rtx",
        ".z3", ".z4", ".z5", ".z6", ".z8", ".locres", ".msbt", ".bmg",
        ".json", ".po", ".pot", ".csv", ".tsv", ".xml", ".rpy", ".ks", ".msg", ".eng", ".rus",
    ];
    if T0_EXTS.iter().any(|e| low.ends_with(e))
        || matches!(base, "text.rsc" | "gamepc" | "resources.arsc")
        || (low.ends_with(".dat")
            && (base.contains("english")
                || base.contains("russian")
                || base.contains("text")
                || base.contains("lang")
                || base.starts_with("zork")))
    {
        return Some(0);
    }

    // Tier 1: console ROMs, primary game executables, and small/medium .dat files
    const T1_EXTS: &[&str] = &[
        ".nes", ".sfc", ".smc", ".gb", ".gbc", ".gba", ".nds", ".md", ".gen", ".pce",
        ".ws", ".wsc", ".ngp", ".ngc", ".n64", ".z64", ".v64", ".3ds", ".d64", ".prg",
        ".tap", ".tzx", ".adf", ".a26", ".lnx", ".j64", ".exe", ".com", ".ovr", ".ovl",
    ];
    if T1_EXTS.iter().any(|e| low.ends_with(e)) || (low.ends_with(".dat") && sz <= 8 * 1024 * 1024) {
        return Some(1);
    }

    // Tier 2: textures and media
    const T2_EXTS: &[&str] = &[
        ".lbm", ".bbm", ".pcx", ".png", ".bmp", ".tga", ".jpg", ".jpeg", ".dds",
        ".wav", ".ogg", ".mp3", ".avi", ".bik", ".mp4", ".mkv", ".webm",
    ];
    if T2_EXTS.iter().any(|e| low.ends_with(e)) {
        return Some(2);
    }

    // Tier 3: manuals & plain text docs
    const T3_EXTS: &[&str] = &[".txt", ".doc", ".hlp"];
    if T3_EXTS.iter().any(|e| low.ends_with(e)) {
        return Some(3);
    }

    None
}

pub fn audit_archive_payload(
    archive_path: &Path,
    platform: &str,
    title: &str,
    cache_dir: &Path,
) -> Vec<crate::models::AuditIssue> {
    let mut out = Vec::new();
    let ext = archive_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if !matches!(ext.as_str(), "zip" | "dosz") {
        return out;
    }
    let Ok(f) = fs::File::open(archive_path) else { return out };
    let Ok(mut zip) = zip::ZipArchive::new(f) else { return out };

    let qa_dir = cache_dir.join("qa_archive");
    let _ = fs::create_dir_all(&qa_dir);

    let mut bin_cands: Vec<(usize, u8, usize, String)> = Vec::new();
    let mut txt_cands: Vec<(usize, u8, usize, String)> = Vec::new();
    for i in 0..zip.len().min(5000) {
        let Ok(entry) = zip.by_index(i) else { continue };
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().to_string();
        let sz = entry.size() as usize;
        let Some(tier) = classify_archive_entry(&name, sz) else { continue };
        let low = name.to_ascii_lowercase();
        if tier == 3 || matches!(
            low.rsplit('.').next().unwrap_or(""),
            "json" | "po" | "pot" | "csv" | "tsv" | "xml" | "rpy" | "ks" | "msg" | "eng" | "rus"
        ) {
            txt_cands.push((i, tier, sz, name));
        } else if tier <= 1 {
            bin_cands.push((i, tier, sz, name));
        }
    }
    bin_cands.sort_by(|a, b| a.1.cmp(&b.1).then(b.2.cmp(&a.2)));
    txt_cands.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)));

    for (idx, _tier, _sz, name) in bin_cands.into_iter().take(8) {
        let Ok(mut entry) = zip.by_index(idx) else { continue };
        let safe = sanitize_archive_filename(&name);
        let dest = qa_dir.join(&safe);
        if let Ok(mut out_f) = fs::File::create(&dest) {
            if std::io::copy(&mut entry, &mut out_f).is_ok() {
                drop(out_f);
                out.extend(crate::beyond_rules::audit_binary_file(&dest));
                if let Ok(raw) = fs::read(&dest) {
                    for rp in scan_region_and_protection(platform, &dest, &raw) {
                        out.push(crate::models::AuditIssue {
                            id: format!("reg_{}", rp.id),
                            pin_number: 0,
                            code: "REGION-LOCK-OR-DRM".to_string(),
                            origin: crate::models::IssueOrigin::BeyondRules,
                            severity: if rp.can_auto_patch { crate::models::IssueSeverity::Warning } else { crate::models::IssueSeverity::Suspected },
                            confidence: 95,
                            gate: "G-BINARY".to_string(),
                            rule: Some("#3053".to_string()),
                            category: "Защита / региональное ограничение".to_string(),
                            where_loc: format!("{} ({})", rp.where_loc, name),
                            message: format!("{} - {}", rp.title, rp.description),
                            recommendation: rp.guidance,
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                    for bf in scan_original_1g_bugs(title, platform, &dest, Some(&raw), None) {
                        out.push(crate::models::AuditIssue {
                            id: format!("bug1g_{}", bf.id),
                            pin_number: 0,
                            code: format!("1G-BUG-{}", bf.id),
                            origin: crate::models::IssueOrigin::BeyondRules,
                            severity: crate::models::IssueSeverity::Warning,
                            confidence: 92,
                            gate: "G-BUGFIX-1G".to_string(),
                            rule: Some("#2179".to_string()),
                            category: "Баг оригинальных разработчиков (1G)".to_string(),
                            where_loc: format!("{} ({})", bf.game_match, name),
                            message: format!("{} - {}", bf.title, bf.description),
                            recommendation: bf.fix_proposal,
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                }
            }
        }
    }

    for (idx, _tier, _sz, name) in txt_cands.into_iter().take(16) {
        let Ok(mut entry) = zip.by_index(idx) else { continue };
        let safe = sanitize_archive_filename(&name);
        let dest = qa_dir.join(&safe);
        if let Ok(mut out_f) = fs::File::create(&dest) {
            if std::io::copy(&mut entry, &mut out_f).is_ok() {
                drop(out_f);
                out.extend(crate::beyond_rules::scan_text_file_beyond_rules(&dest, &name, true));
            }
        }
    }
    out
}

fn extract_and_analyze_archive(
    archive_path: &Path,
    platform: &str,
    engine: &str,
    tbl: Option<&TblMap>,
    enc_mode: &str,
    out_dir: &Path,
) -> (
    Vec<StudioTextEntry>,
    Vec<StudioTextureEntry>,
    Vec<StudioMediaEntry>,
    Option<String>,
    Option<ReAnalysisReport>,
    Vec<RegionProtectionFinding>,
    Vec<OriginalBugFinding>,
    bool,
) {
    let ext = archive_path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    let unpack_dir = out_dir.join("unpacked");
    let _ = fs::create_dir_all(&unpack_dir);
    let mut texts = Vec::new();
    let mut textures = Vec::new();
    let mut media = Vec::new();
    let mut vfiles = Vec::new();
    let mut re_report: Option<ReAnalysisReport> = None;
    let mut rps = Vec::new();
    let mut bugs = Vec::new();
    let mut extracted = 0usize;
    let mut rom_analyzed = 0usize;
    let mut detected_dos = false;

    let archive_name = archive_path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let is_zip_family = matches!(ext.as_str(), "zip" | "dosz" | "apk" | "ipa" | "jar" | "love" | "sb3" | "wgt" | "tpk" | "ipk" | "pbw" | "xap");

    let analyze_unpacked_file = |dest: &Path,
                                 orig_name: &str,
                                 eff_plat: &str,
                                 texts: &mut Vec<StudioTextEntry>,
                                 textures: &mut Vec<StudioTextureEntry>,
                                 media: &mut Vec<StudioMediaEntry>,
                                 re_report: &mut Option<ReAnalysisReport>,
                                 rps: &mut Vec<RegionProtectionFinding>,
                                 bugs: &mut Vec<OriginalBugFinding>,
                                 rom_analyzed: &mut usize,
                                 containers_done: &mut usize,
                                 exes_done: &mut usize| {
        let low = orig_name.to_ascii_lowercase();
        let d_ext = dest.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
        if TEXT_STRUCT_EXTS.contains(&d_ext.as_str()) {
            extract_structured_file_with_rel(dest, orig_name, texts);
            return;
        }
        if low.ends_with("resources.arsc") {
            if let Ok(raw) = fs::read(dest) {
                if let Some((_lbl, at)) = re_workbench::parse_android_arsc_strings(&raw, orig_name, 800) {
                    texts.extend(at);
                }
            }
            return;
        }
        if TEX_EXTS.contains(&d_ext.as_str()) && textures.len() < 24 {
            let (w, h) = image::image_dimensions(dest).unwrap_or((0, 0));
            textures.push(StudioTextureEntry {
                id: format!("arc_tx_{:03}", textures.len() + 1),
                name: orig_name.to_string(),
                source_file: clean_windows_path(dest),
                format: d_ext,
                rom_offset: None,
                rom_byte_len: None,
                width: w,
                height: h,
                original_png_path: clean_windows_path(dest),
                edited_png_path: None,
                original_url: None,
                edited_url: None,
                is_modified: false,
            });
            return;
        }
        if VIDEO_EXTS.contains(&d_ext.as_str()) || AUDIO_EXTS.contains(&d_ext.as_str()) {
            if media.len() < 24 {
                media.push(build_media_entry(media.len() + 1, dest));
            }
            return;
        }
        let is_exe_like = matches!(d_ext.as_str(), "exe" | "com" | "ovr" | "ovl");
        let is_img_like = matches!(d_ext.as_str(), "lbm" | "bbm" | "pcx" | "tim");
        if is_img_like && textures.len() >= 24 {
            return;
        }
        if is_exe_like && *exes_done >= 4 {
            return;
        }
        if !is_exe_like && !is_img_like && *containers_done >= 16 {
            return;
        }
        // Automatically analyze unpacked ROM / disc / container / DOS EXE / IFF LBM inside archive!
        if !matches!(d_ext.as_str(), "zip" | "dosz" | "7z" | "rar") {
            if let Ok(meta) = fs::metadata(dest) {
                if meta.len() > 0 && meta.len() <= 64 * 1024 * 1024 {
                    if let Ok(raw) = fs::read(dest) {
                        *rom_analyzed += 1;
                        if is_exe_like {
                            *exes_done += 1;
                        } else if !is_img_like {
                            *containers_done += 1;
                        }
                        let inner_plat = if eff_plat == "Unknown" || eff_plat == "Archive" || eff_plat == "Universal" {
                            crate::platforms::detect_platform_from_path(Path::new(orig_name), Some(dest)).name
                        } else {
                            eff_plat.to_string()
                        };
                        let bo = rom_engines::analyze_and_extract_binary(dest, &raw, &inner_plat, engine, tbl, enc_mode, out_dir, 600);
                        for mut t in bo.texts {
                            t.source_file = orig_name.to_string();
                            if texts.len() < 2500 {
                                texts.push(t);
                            }
                        }
                        for mut tx in bo.textures {
                            if textures.len() < 24 {
                                tx.id = format!("arc_tx_{:03}", textures.len() + 1);
                                tx.name = orig_name.to_string();
                                textures.push(tx);
                            }
                        }
                        media.extend(bo.media);
                        if let Some(r) = bo.re_report {
                            merge_re_reports(re_report, r);
                        }
                        if textures.is_empty() && !is_exe_like && !is_img_like {
                            extract_rom_tiles(dest, &inner_plat, &raw, out_dir, textures);
                        }
                        rps.extend(scan_region_and_protection(&inner_plat, dest, &raw));
                        bugs.extend(scan_original_1g_bugs(orig_name, &inner_plat, dest, Some(&raw), None));
                    }
                }
            }
        }
    };

    if is_zip_family {
        if let Ok(f) = fs::File::open(archive_path) {
            if let Ok(mut zip) = zip::ZipArchive::new(f) {
                let total_entries = zip.len();
                let mut huge_probed = false;
                let mut huge_note: Option<String> = None;
                let mut candidates: Vec<(usize, u8, usize, String)> = Vec::new();
                let mut low_prio_vfiles: Vec<crate::models::VirtualFileEntry> = Vec::new();

                // Pass 1: inspect ZIP central directory (up to 5000 entries, zero bulk decompression!)
                for i in 0..total_entries.min(5000) {
                    let Ok(entry) = zip.by_index(i) else { continue };
                    let name = entry.name().to_string();
                    let sz = entry.size() as usize;
                    if entry.is_dir() {
                        continue;
                    }
                    let low = name.to_ascii_lowercase();
                    let base = low.rsplit(['/', '\\']).next().unwrap_or(&low);
                    if low.ends_with(".exo")
                        || matches!(base, "dos4gw.exe" | "dos4gw_.exe" | "cwsdpmi.exe")
                        || low.ends_with(".xld")
                        || low.ends_with(".gff")
                        || low.ends_with(".dax")
                        || low.ends_with(".mix")
                        || low.ends_with(".bsa")
                    {
                        detected_dos = true;
                    }
                    let vf = crate::models::VirtualFileEntry {
                        path: name.clone(),
                        offset: 0,
                        size: sz,
                        lba: None,
                        kind: "ARCHIVE".to_string(),
                        container: archive_name.clone(),
                    };
                    if low.ends_with(".pat") || low.ends_with(".mid") {
                        if low_prio_vfiles.len() < 400 {
                            low_prio_vfiles.push(vf);
                        }
                    } else if vfiles.len() < 800 {
                        vfiles.push(vf);
                    }
                    if sz > 64 * 1024 * 1024 {
                        let is_disc = matches!(
                            low.rsplit('.').next().unwrap_or(""),
                            "iso" | "bin" | "img" | "rvz" | "chd" | "cdi" | "gdi"
                        );
                        if !huge_probed && is_disc {
                            huge_probed = true;
                            use std::io::Read;
                            let mut head = Vec::with_capacity(65536);
                            if entry.take(65536).read_to_end(&mut head).is_ok() && !head.is_empty() {
                                let probe_s = if let Some((gk, gl, gt, gr, _gv)) = re_workbench::parse_gc_wii_disc_or_rvz(&head, &name) {
                                    Some(format!("{gk} | {gl}{}{}", gt.map(|t| format!(" | {t}")).unwrap_or_default(), gr.map(|r| format!(" | {r}")).unwrap_or_default()))
                                } else if let Some((sk, sl, st, sr)) = re_workbench::parse_sega_disc_ip_bin(&head) {
                                    Some(format!("{sk} | {sl}{}{}", st.map(|t| format!(" | {t}")).unwrap_or_default(), sr.map(|r| format!(" | {r}")).unwrap_or_default()))
                                } else if let Some((ps, _pv)) = re_workbench::parse_switch_pfs0(&head) {
                                    Some(format!("Nintendo Switch | {ps}"))
                                } else if let Some((sd, sl, _sv)) = re_workbench::parse_switch_extended(&head) {
                                    Some(format!("{sd} | {sl}"))
                                } else if let Some(op) = re_workbench::parse_3do_operafs(&head) {
                                    Some(format!("Panasonic 3DO | {op}"))
                                } else if let Some(chd) = re_workbench::parse_chd_header(&head) {
                                    Some(chd)
                                } else {
                                    re_workbench::Iso9660Image::parse(&head).map(|iso| {
                                        format!("{} | {} | Sector {}B", iso.disc_kind, iso.volume_id, iso.sector_size)
                                    })
                                };
                                if let Some(ps) = probe_s {
                                    huge_note = Some(ps.clone());
                                    let p_rep = re_workbench::build_full_re_report(
                                        Path::new(&name),
                                        &head,
                                        platform,
                                        &ps,
                                        ps.clone(),
                                        Vec::new(),
                                        Vec::new(),
                                        tbl,
                                        None,
                                        &texts,
                                        Vec::new(),
                                        Vec::new(),
                                        "Header Probed".to_string(),
                                        vec![ps.clone()],
                                    );
                                    merge_re_reports(&mut re_report, p_rep);
                                }
                            }
                        }
                        continue;
                    }
                    if let Some(tier) = classify_archive_entry(&name, sz) {
                        candidates.push((i, tier, sz, name));
                    }
                }
                while vfiles.len() < 800 && !low_prio_vfiles.is_empty() {
                    vfiles.push(low_prio_vfiles.remove(0));
                }

                // Sort: Tier 0 -> Tier 1 (largest first so MAIN.EXE beats stub EXE) -> Tier 2 -> Tier 3
                candidates.sort_by(|a, b| {
                    a.1.cmp(&b.1).then_with(|| {
                        if a.1 == 1 {
                            b.2.cmp(&a.2)
                        } else {
                            a.3.cmp(&b.3)
                        }
                    })
                });

                let eff_plat = if detected_dos && matches!(platform, "Archive" | "Universal" | "Unknown") {
                    "MS-DOS"
                } else {
                    platform
                };
                let mut containers_done = 0usize;
                let mut exes_done = 0usize;

                // Pass 2: unpack prioritized game files up to budget
                for (idx, tier, _sz, name) in candidates {
                    if extracted >= 64 || texts.len() >= 2500 {
                        break;
                    }
                    if tier == 2 && textures.len() >= 24 {
                        continue;
                    }
                    const MAX_ARCHIVE_ENTRY: u64 = 64 * 1024 * 1024;
                    let Ok(entry) = zip.by_index(idx) else { continue };
                    let safe = sanitize_archive_filename(&name);
                    let dest = unpack_dir.join(&safe);
                    if let Ok(mut out_f) = fs::File::create(&dest) {
                        let mut limited = std::io::Read::take(entry, MAX_ARCHIVE_ENTRY + 1);
                        let copied = std::io::copy(&mut limited, &mut out_f);
                        if matches!(copied, Ok(n) if n <= MAX_ARCHIVE_ENTRY) {
                            drop(out_f);
                            extracted += 1;
                            analyze_unpacked_file(
                                &dest,
                                &name,
                                eff_plat,
                                &mut texts,
                                &mut textures,
                                &mut media,
                                &mut re_report,
                                &mut rps,
                                &mut bugs,
                                &mut rom_analyzed,
                                &mut containers_done,
                                &mut exes_done,
                            );
                        }
                    }
                }
                if !vfiles.is_empty() {
                    let rep = re_workbench::build_full_re_report(
                        archive_path,
                        &[],
                        eff_plat,
                        &format!("{} Archive", ext.to_ascii_uppercase()),
                        format!("{} entries ({extracted} unpacked, {rom_analyzed} ROMs analyzed)", total_entries),
                        Vec::new(),
                        vec![ext.to_ascii_uppercase()],
                        tbl,
                        None,
                        &texts,
                        vfiles,
                        Vec::new(),
                        "ZIP CRC OK".to_string(),
                        Vec::new(),
                    );
                    merge_re_reports(&mut re_report, rep);
                }
                let base_info = format!("Архив {}: {total_entries} файлов, распаковано {extracted}, ROM проанализировано: {rom_analyzed}", ext.to_ascii_uppercase());
                let full_info = match huge_note {
                    Some(hn) => format!("{base_info} | {hn}"),
                    None => base_info,
                };
                return (
                    texts,
                    textures,
                    media,
                    Some(full_info),
                    re_report,
                    rps,
                    bugs,
                    detected_dos,
                );
            }
        }
    } else {
        // Silent 7z.exe for 7z/rar archives
        if let Some(sz) = resolve_external_tool("7z.exe") {
            let mut cmd = std::process::Command::new(sz);
            cmd.args(["l", "-slt"]).arg(archive_path);
            configure_silent_std_command(&mut cmd);
            if let Ok(out) = cmd.output() {
                let mut listing = Vec::new();
                for l in String::from_utf8_lossy(&out.stdout).lines() {
                    if let Some(p) = l.strip_prefix("Path = ") {
                        if p != archive_path.to_string_lossy().as_ref() {
                            listing.push(p.to_string());
                        }
                    }
                }
                for p in listing.iter().take(200) {
                    vfiles.push(crate::models::VirtualFileEntry {
                        path: p.clone(),
                        offset: 0,
                        size: 0,
                        lba: None,
                        kind: ext.to_ascii_uppercase(),
                        container: archive_name.clone(),
                    });
                }
                let rep = re_workbench::build_full_re_report(
                    archive_path,
                    &[],
                    platform,
                    &format!("{} Archive", ext.to_ascii_uppercase()),
                    format!("{} entries listed via 7z", listing.len()),
                    Vec::new(),
                    vec![ext.to_ascii_uppercase()],
                    tbl,
                    None,
                    &texts,
                    vfiles,
                    Vec::new(),
                    "7z OK".to_string(),
                    Vec::new(),
                );
                merge_re_reports(&mut re_report, rep);
                return (texts, textures, media, Some(format!("Архив {} ({} записей)", ext.to_ascii_uppercase(), listing.len())), re_report, rps, bugs, detected_dos);
            }
        }
    }
    (texts, textures, media, Some(format!("Archive {}", ext.to_ascii_uppercase())), re_report, rps, bugs, detected_dos)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nes_2bpp_roundtrip_and_region_bug_patches() {
        let mut chr = vec![0u8; 16];
        chr[0] = 0b10101010;
        chr[8] = 0b01010101;
        let img = decode_2bpp_sheet(&chr);
        assert_eq!(img.dimensions(), (128, 8));
        let re = encode_2bpp_sheet(&img, 1);
        assert_eq!(re, chr);

        // Genesis region lock detect
        let mut md = vec![0u8; 0x300];
        md[0x1F0..0x200].copy_from_slice(b"J               ");
        let regs = scan_region_and_protection("Sega Genesis", Path::new("test.md"), &md);
        assert!(regs.iter().any(|r| r.id == "md_region_header" && r.can_auto_patch));

        // SNES $213F lock detect
        let mut snes = vec![0u8; 0x100];
        snes[0x20..0x25].copy_from_slice(&[0xAD, 0x3F, 0x21, 0x29, 0x10]);
        let sregs = scan_region_and_protection("SNES", Path::new("test.sfc"), &snes);
        assert!(sregs.iter().any(|r| r.id == "snes_213f_lock" && r.can_auto_patch));

        // NES dirty header 1G bug + non-destructive build
        let tmp = std::env::temp_dir().join(format!("storm_dec_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let nes_path = tmp.join("Lagrange Point.nes");
        let mut nes = vec![0u8; 16 + 16384 + 8192];
        nes[0..4].copy_from_slice(b"NES\x1A");
        nes[4] = 1;
        nes[5] = 1;
        nes[12..16].copy_from_slice(b"DUDE");
        nes[0x100..0x10B].copy_from_slice(b"PRESS START");
        fs::write(&nes_path, &nes).unwrap();

        let dec = deconstruct_game(&nes_path, &tmp.join("cache"), None, None, "python");
        assert!(dec.original_bugs.iter().any(|b| b.id == "LP-SAVE-SUM"));
        assert!(dec.original_bugs.iter().any(|b| b.id == "INES-DIRTY-HEADER" && b.can_auto_patch));
        assert!(!dec.textures.is_empty());
        assert!(!dec.texts.is_empty());

        let mut bugs = dec.original_bugs;
        if let Some(b) = bugs.iter_mut().find(|x| x.id == "INES-DIRTY-HEADER") {
            b.enabled = true;
        }
        let res = build_patched_copy(
            &nes_path,
            "main",
            &tmp.join("out"),
            &dec.texts,
            &BTreeMap::new(),
            &dec.textures,
            &BTreeMap::new(),
            &dec.media,
            &BTreeMap::new(),
            &dec.region_protections,
            &bugs,
            None,
            dec.re_report.as_ref(),
        )
        .unwrap();
        assert_eq!(res.applied_bugfixes, 1);
        let orig_after = fs::read(&nes_path).unwrap();
        let patched = fs::read(&res.output_path).unwrap();
        assert_eq!(&orig_after[12..16], b"DUDE"); // original untouched!
        assert_eq!(&patched[12..16], b"\0\0\0\0"); // copy patched!
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn text_validator_checks_budget_placeholders_and_dashes() {
        let mut e = StudioTextEntry {
            id: "t1".to_string(),
            index: 1,
            source_file: "a.json".to_string(),
            location: "k1".to_string(),
            encoding: "ASCII".to_string(),
            offset: None,
            max_bytes: Some(10),
            original: "HP %d".to_string(),
            translation: "ОЗ \u{2014} много".to_string(),
            context: "UI".to_string(),
            status: "untranslated".to_string(),
            warnings: Vec::new(),
            byte_len: 0,
            pointer_offset: None,
            pointer_width: None,
            pointer_base: None,
            pointer_be: false,
            container_path: None,
            review_state: String::new(),
        };
        validate_text_entry(&mut e, None);
        assert_eq!(e.status, "error");
        assert!(e.warnings.len() >= 3);

        // max_bytes: Some(0) and None must NEVER trigger byte-limit errors
        let mut e0 = e.clone();
        e0.max_bytes = Some(0);
        e0.original = "あいうえお".to_string();
        e0.translation = "Очень длинный перевод строки".to_string();
        validate_text_entry(&mut e0, None);
        assert!(!e0.warnings.iter().any(|w| w.contains("Превышен лимит байт")));

        let mut enone = e0.clone();
        enone.max_bytes = None;
        validate_text_entry(&mut enone, None);
        assert!(!enone.warnings.iter().any(|w| w.contains("Превышен лимит байт")));

        // VRC7-JP encodes 1 byte per tile instead of 2 UTF-8 bytes per Cyrillic char
        let mut ev = e.clone();
        ev.encoding = "VRC7-JP".to_string();
        ev.max_bytes = Some(12);
        ev.original = "バトルナイフ".to_string();
        ev.translation = "Боевой нож".to_string();
        validate_text_entry(&mut ev, None);
        assert_eq!(ev.byte_len, 10);
        assert_eq!(ev.status, "translated");

        // Removing or translating [WAIT] must trigger placeholder parity error
        let mut ew = e.clone();
        ew.encoding = "VRC7-JP".to_string();
        ew.max_bytes = None;
        ew.original = "テスト[WAIT]つぎ".to_string();
        ew.translation = "Тест [ЖДАТЬ] далее".to_string();
        validate_text_entry(&mut ew, None);
        assert_eq!(ew.status, "error");
        assert!(ew.warnings.iter().any(|w| w.contains("Несовпадение плейсхолдеров")));

        // Mixed-script check ignores placeholders adjacent to Cyrillic suffixes
        let mut em = e.clone();
        em.encoding = "UTF-8".to_string();
        em.max_bytes = None;
        em.original = "Dmg %dm for {NAME}".to_string();
        em.translation = "Урон %dм для {NAME}у".to_string();
        validate_text_entry(&mut em, None);
        assert!(!em.warnings.iter().any(|w| w.contains("Смешанный скрипт")));

        // Normal 2.5x JP -> RU translation must NOT warn about length ratio
        let mut ejp = e.clone();
        ejp.encoding = "VRC7-JP".to_string();
        ejp.max_bytes = None;
        ejp.original = "ヴェスタ1にひなんした".to_string(); // 11 chars
        ejp.translation = "Мы эвакуировались на Весту-1".to_string(); // 28 chars (~2.54x)
        validate_text_entry(&mut ejp, None);
        assert_eq!(ejp.status, "translated");
        assert!(!ejp.warnings.iter().any(|w| w.contains("Слишком длинный перевод")));
    }

    #[test]
    fn sanitize_archive_filename_blocks_traversal_and_dos_names() {
        assert!(!sanitize_archive_filename("..").contains(".."));
        assert!(!sanitize_archive_filename(".").eq("."));
        assert!(sanitize_archive_filename("CON.txt").starts_with('_'));
        assert!(sanitize_archive_filename("nul").starts_with('_'));
        assert_ne!(sanitize_archive_filename("a/b.txt"), sanitize_archive_filename("a_b.txt"));
        let long_name = format!("{}.txt", "x".repeat(240));
        let cleaned = sanitize_archive_filename(&long_name);
        assert!(cleaned.len() < 150 && cleaned.ends_with(".txt"));
        assert!(validate_relative_archive_member("../evil.txt").is_err());
        assert!(validate_relative_archive_member("CON.txt").is_err());
        assert!(validate_relative_archive_member("data/dialog.txt").is_ok());
    }

    #[test]
    fn safe_rpa_parser_extracts_valid_and_rejects_malicious_pickle() {
        use std::io::Write;
        // Malicious GLOBAL + REDUCE payload must be rejected
        let evil = b"\x80\x02cos\nsystem\n(S'echo pwn'\ntR.";
        assert!(safe_decode_pickle_data(evil).is_err());

        // Synthetic RPA-3.0 containing script.rpy
        let script = b"e \"Hello traveler!\"\n";
        let key: u64 = 0x1234_5678;
        let header = "RPA-3.0 0000000000000000 12345678\n";
        let foff = header.len() as u64;
        let flen = script.len() as u64;
        let idx_off = foff + flen;
        let header_final = format!("RPA-3.0 {idx_off:016x} {key:08x}\n");
        assert_eq!(header_final.len(), header.len());

        // Pickle protocol 2: {"script.rpy": [(foff ^ key, flen ^ key, b"")]}
        let mut pkl = vec![0x80, 0x02, b'}', 0x8C, 10];
        pkl.extend_from_slice(b"script.rpy");
        pkl.push(b']');
        pkl.push(b'J'); pkl.extend_from_slice(&((foff ^ key) as i32).to_le_bytes());
        pkl.push(b'J'); pkl.extend_from_slice(&((flen ^ key) as i32).to_le_bytes());
        pkl.push(0x87); // wait: TUPLE3 needs 3 items -> push empty bytes first
        pkl.pop();
        pkl.extend_from_slice(&[b'C', 0, 0x87, b'a', b's', b'.']);

        let mut enc = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&pkl).expect("zlib write");
        let z = enc.finish().expect("zlib finish");

        let dir = std::env::temp_dir().join(format!("stga_rpa_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let rpa = dir.join("test.rpa");
        let mut raw = Vec::new();
        raw.extend_from_slice(header_final.as_bytes());
        raw.extend_from_slice(script);
        raw.extend_from_slice(&z);
        fs::write(&rpa, raw).expect("write rpa");

        let (texts, _textures, info) = extract_renpy_rpa_native(&rpa, &dir);
        assert!(info.unwrap_or_default().contains("1 files"));
        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].original, "Hello traveler!");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn original_1g_rom_does_not_leak_sibling_work_json() {
        let tmp = std::env::temp_dir().join(format!("storm_1g_guard_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("WORK")).unwrap();
        fs::write(tmp.join("GLOSSARY.json"), b"{}").unwrap();
        fs::write(
            tmp.join("WORK").join("lagrange_point_texts.json"),
            r#"[{"id":"ITEM_0","original":"JP_ITEM","translation":"Боевой нож"}]"#,
        )
        .unwrap();

        let make_nes = |p: &Path| {
            let mut nes = vec![0u8; 16 + 16384];
            nes[0..4].copy_from_slice(b"NES\x1A");
            nes[4] = 1;
            nes[0x100..0x10B].copy_from_slice(b"PRESS START");
            fs::write(p, &nes).unwrap();
        };

        let jp_1g = tmp.join("Lagrange Point (1991) [JP] (1G).nes");
        let ru_mod = tmp.join("Lagrange Point (1991) [JP] [MOD - M. RUS] (1G+1M).nes");
        make_nes(&jp_1g);
        make_nes(&ru_mod);

        assert!(is_original_unmodified_rom_name(&jp_1g));
        assert!(!is_original_unmodified_rom_name(&ru_mod));

        let dec_1g = deconstruct_game(&jp_1g, &tmp.join("c1"), None, None, "python");
        assert!(
            dec_1g.texts.iter().all(|t| t.translation.is_empty()),
            "Original 1G ROM must NOT leak sibling WORK JSON translations!"
        );
        assert!(dec_1g.rom_info.as_deref().unwrap_or("").contains("ROM (оригинал 1G"));

        let dec_mod = deconstruct_game(&ru_mod, &tmp.join("c2"), None, None, "python");
        assert!(
            dec_mod.texts.iter().any(|t| t.translation == "Боевой нож"),
            "Localized MOD ROM should still load sibling WORK JSON translations!"
        );
        assert!(dec_mod.rom_info.as_deref().unwrap_or("").contains("WORK JSON"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wrapped_text_paragraphs_and_dos_noise_filter() {
        let sample = "\
SPELLS \"BOASTING\", \"SHOCK\" & \"PANIC\"\n\
====================================\n\
To successfully use these spells you\n\
should know two things: first of all\n\
the effect depends not only on the\n\
spell's strength, but can also be\n\
improved by casting it more than once.\n\
Second, hitting a monster (any\n\
monster) helps to increase the\n\
intimidating effect of these spells.\n\
\n\
- Bullet item one\n\
- Bullet item two\n";
        let paras = extract_wrapped_text_paragraphs(sample);
        assert_eq!(paras.len(), 4);
        assert_eq!(paras[0].0, 1);
        assert_eq!(paras[0].1, 1);
        assert_eq!(paras[1].0, 3);
        assert_eq!(paras[1].1, 10);
        assert!(paras[1].2.starts_with("To successfully use these spells you should know two things:"));
        assert!(paras[1].2.ends_with("intimidating effect of these spells."));
        assert_eq!(paras[2].2, "- Bullet item one");
        assert_eq!(paras[3].2, "- Bullet item two");

        assert!(is_dos_driver_or_system_noise("albion/ULTRASND/ultrasnd.ini"));
        assert!(is_dos_driver_or_system_noise("albion/DRIVERS/DIG.INI"));
        assert!(is_dos_driver_or_system_noise("albion/DOS4GW.EXE"));
        assert!(!is_dos_driver_or_system_noise("albion/MAIN.EXE"));
        assert!(!is_dos_driver_or_system_noise("albion/XLDLIBS/INITIAL/PRTCHAR0.XLD"));
        assert!(!is_dos_driver_or_system_noise("albion/README.TXT"));
    }

    #[test]
    fn archive_deconstruct_prioritizes_dos_game_data_over_drivers() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("storm_dos_zip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let zpath = tmp.join("AlbionTest.zip");

        let mut xld = Vec::new();
        xld.extend_from_slice(b"XLD0I\0");
        xld.extend_from_slice(&1u16.to_le_bytes());
        xld.extend_from_slice(&(0x3ACu32).to_le_bytes());
        let mut ch = vec![0u8; 0x3AC];
        ch[0x112..0x118].copy_from_slice(b"Rainer");
        xld.extend_from_slice(&ch);

        let readme = b"To successfully use these spells you\r\nshould know two things: first of all\r\nthe effect depends on strength.\r\n";
        let f = fs::File::create(&zpath).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("albion/ULTRASND/ultrasnd.ini", opts).unwrap();
        zw.write_all(b"[patch]\n0=warmpad\n1=polysyn\n").unwrap();
        zw.start_file("albion/DOS4GW.EXE", opts).unwrap();
        zw.write_all(b"MZstub").unwrap();
        zw.start_file("albion/ALBILOW.BAT", opts).unwrap();
        zw.write_all(b"albion.exe").unwrap();
        zw.start_file("albion/Albion.exo", opts).unwrap();
        zw.start_file("albion/XLDLIBS/PRTCHAR0.XLD", opts).unwrap();
        zw.write_all(&xld).unwrap();
        zw.start_file("albion/README.TXT", opts).unwrap();
        zw.write_all(readme).unwrap();
        zw.finish().unwrap();

        let dec = deconstruct_game(&zpath, &tmp.join("cache"), None, None, "python");
        assert_eq!(dec.platform, "MS-DOS");
        assert!(!dec.texts.iter().any(|t| t.original.contains("warmpad") || t.source_file.contains("ultrasnd")));
        assert!(dec.texts.iter().any(|t| t.original == "Rainer" && t.source_file == "albion/XLDLIBS/PRTCHAR0.XLD"));
        assert!(dec.texts.iter().any(|t| t.location == "L1-L3" && t.source_file == "albion/README.TXT"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn dossier_and_batch_probe_extract_full_metadata() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("storm_dossier_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        let zpath = tmp.join("AlbionBatch.zip");
        let f = fs::File::create(&zpath).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("albion/Albion.exo", opts).unwrap();
        zw.start_file("albion/DOS4GW.EXE", opts).unwrap();
        zw.write_all(b"MZ").unwrap();
        zw.start_file("albion/XLDLIBS/TEST.XLD", opts).unwrap();
        zw.write_all(b"XLD0I\0\x00\x00").unwrap();
        zw.finish().unwrap();

        let rom = tmp.join("Demo.nes");
        let mut nes = vec![0u8; 16 + 16384];
        nes[0..4].copy_from_slice(b"NES\x1A");
        nes[4] = 1;
        nes[16 + 0x200..16 + 0x20B].copy_from_slice(b"PRESS START");
        fs::write(&rom, &nes).unwrap();

        let batch = probe_batch_dossiers(&[zpath.clone(), rom.clone()], 10);
        assert_eq!(batch.len(), 2);
        assert_eq!(batch[0].platform, "MS-DOS");
        assert_eq!(batch[0].engine, "MS-DOS / eXoDOS");
        assert!(batch[0].packers.iter().any(|p| p == "DOS/4GW"));
        assert!(batch[0].containers_summary.contains("XLD"));

        let md_batch = format_batch_dossier_markdown(&batch);
        assert!(md_batch.contains("AlbionBatch"));
        assert!(!md_batch.contains('\u{2014}'));
        assert!(!md_batch.contains('\u{2013}'));

        let md_single = format_dossier_markdown(batch[0].dossier.as_ref().unwrap());
        assert!(md_single.contains("MS-DOS"));
        assert!(!md_single.contains('\u{2014}'));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn build_patched_copy_reports_detailed_reason_and_recommendation_on_failure() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("storm_build_diag_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        // 1. Zero edits -> explicit failure with reason + recommendation
        let rom = tmp.join("Demo.nes");
        fs::write(&rom, vec![0u8; 64]).unwrap();
        let r0 = build_patched_copy(&rom, "main", &tmp.join("out"), &[], &BTreeMap::new(), &[], &BTreeMap::new(), &[], &BTreeMap::new(), &[], &[], None, None).unwrap();
        assert!(!r0.success);
        assert!(r0.failure_reason.as_deref().unwrap_or("").contains("Нет внесенных правок"));
        assert!(r0.recommendation.is_some());

        // 2. Native ZIP archive repacking -> patches readme.txt inside a NEW .zip copy and leaves original untouched!
        let zpath = tmp.join("Game.zip");
        let f = fs::File::create(&zpath).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("readme.txt", opts).unwrap();
        zw.write_all(b"Hello world").unwrap();
        zw.start_file("cd/unchanged.bin", opts).unwrap();
        zw.write_all(b"UNTOUCHED_DISC_TRACK_BYTES").unwrap();
        zw.finish().unwrap();
        let t_arc = vec![StudioTextEntry {
            id: "a1".to_string(), index: 1, source_file: "readme.txt".to_string(), location: "L1".to_string(),
            encoding: "UTF-8".to_string(), offset: None, max_bytes: None, original: "Hello world".to_string(),
            translation: "Привет мир".to_string(), context: "TXT".to_string(), status: "translated".to_string(),
            warnings: Vec::new(), byte_len: 19, pointer_offset: None, pointer_width: None, pointer_base: None,
            pointer_be: false, container_path: None, review_state: String::new(),
        }];
        let mut ov_arc = BTreeMap::new();
        ov_arc.insert("a1".to_string(), "Привет мир".to_string());
        let ra = build_patched_copy(&zpath, "main", &tmp.join("out_arc"), &t_arc, &ov_arc, &[], &BTreeMap::new(), &[], &BTreeMap::new(), &[], &[], None, None).unwrap();
        assert!(ra.success, "ZIP archive rebuild must succeed: {:?}", ra.failure_reason);
        assert_eq!(ra.patched_texts, 1);
        assert!(ra.output_path.ends_with(".zip"));
        assert!(Path::new(&ra.output_path).is_file());
        let diff = re_workbench::compute_hex_or_archive_diff(&zpath, Path::new(&ra.output_path), 20).unwrap();
        assert!(diff.is_archive);
        assert!(diff.archive_changes.iter().any(|c| c.path == "readme.txt" && c.status == "modified"));
        assert!(!diff.archive_changes.iter().any(|c| c.path == "cd/unchanged.bin"));

        // 2b. Optical disc .ISO protection -> exports manifest JSON, does not overwrite ISO
        let iso_p = tmp.join("Disc.iso");
        fs::write(&iso_p, vec![0u8; 2048]).unwrap();
        let ri = build_patched_copy(&iso_p, "main", &tmp.join("out_iso"), &t_arc, &ov_arc, &[], &BTreeMap::new(), &[], &BTreeMap::new(), &[], &[], None, None).unwrap();
        assert!(!ri.success);
        assert!(Path::new(&ri.output_path).is_file());
        assert!(ri.failure_reason.as_deref().unwrap_or("").contains("ISO"));
        assert_eq!(ri.skipped_count, 1);

        // 3. Compressed VRC7 slot + fixed-slot overflow -> 0 applied, no untouched duplicate ROM created
        let t_bin = vec![
            StudioTextEntry {
                id: "v1".to_string(), index: 1, source_file: "Demo.nes".to_string(), location: "STORY_1".to_string(),
                encoding: "VRC7-JP".to_string(), offset: Some(16), max_bytes: None, original: "テスト".to_string(),
                translation: "Тест".to_string(), context: "DIALOG".to_string(), status: "translated".to_string(),
                warnings: Vec::new(), byte_len: 4, pointer_offset: None, pointer_width: None, pointer_base: None,
                pointer_be: false, container_path: None, review_state: String::new(),
            },
            StudioTextEntry {
                id: "f1".to_string(), index: 2, source_file: "Demo.nes".to_string(), location: "0x20".to_string(),
                encoding: "ASCII".to_string(), offset: Some(32), max_bytes: Some(4), original: "TEST".to_string(),
                translation: "TOO_LONG_STRING".to_string(), context: "UI".to_string(), status: "error".to_string(),
                warnings: Vec::new(), byte_len: 15, pointer_offset: None, pointer_width: None, pointer_base: None,
                pointer_be: false, container_path: None, review_state: String::new(),
            },
        ];
        let mut ov_bin = BTreeMap::new();
        ov_bin.insert("v1".to_string(), "Тест".to_string());
        ov_bin.insert("f1".to_string(), "TOO_LONG_STRING".to_string());
        let rb = build_patched_copy(&rom, "main", &tmp.join("out_bin"), &t_bin, &ov_bin, &[], &BTreeMap::new(), &[], &BTreeMap::new(), &[], &[], None, None).unwrap();
        assert!(!rb.success);
        assert_eq!(rb.skipped_count, 2);
        assert!(rb.output_path.is_empty());
        assert!(rb.skipped_details.iter().any(|d| d.reason.contains("VRC7 6-bit")));
        assert!(rb.skipped_details.iter().any(|d| d.reason.contains("15 > 4")));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn msdos_zip_end_to_end_repack_preserves_disc_and_patches_xld_and_txt() {
        use std::io::Write;
        let tmp = std::env::temp_dir().join(format!("storm_dos_repack_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let zpath = tmp.join("AlbionMini.zip");

        let mut xld = Vec::new();
        xld.extend_from_slice(b"XLD0I\0");
        xld.extend_from_slice(&1u16.to_le_bytes());
        xld.extend_from_slice(&(0x3ACu32).to_le_bytes());
        let mut ch = vec![0u8; 0x3AC];
        ch[0x112..0x118].copy_from_slice(b"Rainer");
        xld.extend_from_slice(&ch);

        let readme = b"To successfully use these spells you\r\nshould know two things.\r\n";
        let big_disc = vec![0xA5u8; 4096];
        let f = fs::File::create(&zpath).unwrap();
        let mut zw = zip::ZipWriter::new(f);
        let opts = zip::write::SimpleFileOptions::default();
        zw.start_file("albion/Albion.exo", opts).unwrap();
        zw.start_file("albion/XLDLIBS/PRTCHAR0.XLD", opts).unwrap();
        zw.write_all(&xld).unwrap();
        zw.start_file("albion/README.TXT", opts).unwrap();
        zw.write_all(readme).unwrap();
        zw.start_file("albion/cd/track01.bin", opts).unwrap();
        zw.write_all(&big_disc).unwrap();
        zw.finish().unwrap();

        let dec = deconstruct_game(&zpath, &tmp.join("cache"), None, None, "python");
        assert_eq!(dec.platform, "MS-DOS");
        let rainer = dec.texts.iter().find(|t| t.original == "Rainer").unwrap();
        let para = dec.texts.iter().find(|t| t.source_file == "albion/README.TXT").unwrap();
        let mut ov = BTreeMap::new();
        ov.insert(rainer.id.clone(), "Райнер".to_string());
        ov.insert(para.id.clone(), "Чтобы использовать эти заклинания, нужно знать две вещи.".to_string());

        let built = build_patched_copy(
            &zpath, "ru_dos", &tmp.join("out"), &dec.texts, &ov,
            &dec.textures, &BTreeMap::new(), &dec.media, &BTreeMap::new(),
            &dec.region_protections, &dec.original_bugs, None, dec.re_report.as_ref(),
        ).unwrap();
        assert!(built.success, "DOS ZIP build failed: {:?}", built.failure_reason);
        assert_eq!(built.patched_texts, 2);
        assert!(built.output_path.ends_with(".zip"));

        let dec2 = deconstruct_game(Path::new(&built.output_path), &tmp.join("cache2"), None, None, "python");
        assert!(dec2.texts.iter().any(|t| t.original == "Райнер"), "XLD Russian name missing after repack!");
        assert!(dec2.texts.iter().any(|t| t.original.contains("Чтобы использовать")), "README Russian text missing after repack!");
        let diff = re_workbench::compute_hex_or_archive_diff(&zpath, Path::new(&built.output_path), 20).unwrap();
        assert!(diff.archive_changes.iter().any(|c| c.path == "albion/XLDLIBS/PRTCHAR0.XLD" && c.status == "modified"));
        assert!(diff.archive_changes.iter().any(|c| c.path == "albion/README.TXT" && c.status == "modified"));
        assert!(!diff.archive_changes.iter().any(|c| c.path == "albion/cd/track01.bin"));

        let _ = fs::remove_dir_all(&tmp);
    }
}


#[cfg(test)]
mod council_subtitle_and_header_tests {
    use super::*;

    #[test]
    fn parse_subtitles_supports_ass_and_vtt_short_timecodes() {
        let tmp = std::env::temp_dir().join(format!("stga_sub_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&tmp);
        let ass = tmp.join("cutscene.ass");
        let _ = std::fs::write(
            &ass,
            "[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\nDialogue: 0,0:00:01.50,0:00:04.00,Default,,0,0,0,,Hello\\NWorld\n",
        );
        let cues = parse_subtitles(&ass);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start_ms, 1500);
        assert_eq!(cues[0].end_ms, 4000);

        let vtt = tmp.join("intro.vtt");
        let _ = std::fs::write(&vtt, "WEBVTT\n\n01:02.500 --> 01:05.250\nWelcome hero\n");
        let vcues = parse_subtitles(&vtt);
        assert_eq!(vcues.len(), 1);
        assert_eq!(vcues[0].start_ms, 62500);
        assert_eq!(vcues[0].end_ms, 65250);

        assert!(!rom_engines::protected_header_ranges("nes", 32784).is_empty());
        assert!(!rom_engines::protected_header_ranges("gba", 4096).is_empty());
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

#[cfg(test)]
mod storm_team_v28_decon_tests {
    use super::*;

    #[test]
    fn snes_checksum_excludes_old_header_bytes() {
        let mut rom = vec![0u8; 0x20000];
        // Put stale garbage at LoROM checksum slot 0x7FDC..0x7FE0
        rom[0x7FDC..0x7FE0].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
        assert!(recalc_rom_checksums("sfc", &mut rom));
        let comp = u16::from_le_bytes([rom[0x7FDC], rom[0x7FDD]]);
        let sum = u16::from_le_bytes([rom[0x7FDE], rom[0x7FDF]]);
        assert_eq!(comp ^ sum, 0xFFFF);
        assert_eq!(sum, 0x01FE);
    }
}
