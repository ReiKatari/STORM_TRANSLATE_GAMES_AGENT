use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use chrono::Local;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::models::{
    sanitize_no_emdash, CatQaSummary, GlossaryTerm, StudioTextEntry, TmEntry, TmSuggestion,
};
use crate::storage::{app_data_dir, read_text_bom_safe, write_atomic_bytes};

const MAX_TM_ENTRIES: usize = 25_000;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TranslationMemory {
    pub entries: Vec<TmEntry>,
    #[serde(skip)]
    exact_index: HashMap<String, usize>,
}

pub fn tm_path() -> PathBuf {
    app_data_dir().join("translation_memory.json")
}

fn normalize_tm_key(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn levenshtein_chars(a: &[char], b: &[char]) -> usize {
    let m = a.len();
    let n = b.len();
    if m == 0 {
        return n;
    }
    if n == 0 {
        return m;
    }
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 0..m {
        curr[0] = i + 1;
        let ca = a[i];
        for j in 0..n {
            let cost = if ca == b[j] { 0 } else { 1 };
            let ins = curr[j] + 1;
            let del = prev[j + 1] + 1;
            let sub = prev[j] + cost;
            curr[j + 1] = ins.min(del).min(sub);
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    prev[n]
}

fn similarity_pct(a_norm: &str, b_norm: &str) -> u8 {
    if a_norm == b_norm {
        return 100;
    }
    let a_chars: Vec<char> = a_norm.chars().take(500).collect();
    let b_chars: Vec<char> = b_norm.chars().take(500).collect();
    let max_len = a_chars.len().max(b_chars.len());
    if max_len == 0 {
        return 0;
    }
    let dist = levenshtein_chars(&a_chars, &b_chars);
    let sim = 100usize.saturating_sub((dist * 100 + max_len / 2) / max_len);
    sim.min(99) as u8
}

impl TranslationMemory {
    fn rebuild_index(&mut self) {
        self.exact_index.clear();
        for (i, e) in self.entries.iter().enumerate() {
            let k = normalize_tm_key(&e.source);
            self.exact_index.entry(k).or_insert(i);
        }
    }

    pub fn load() -> Self {
        let p = tm_path();
        if let Ok(txt) = read_text_bom_safe(&p) {
            if let Ok(mut tm) = serde_json::from_str::<TranslationMemory>(&txt) {
                tm.rebuild_index();
                return tm;
            }
        }
        Self::default()
    }

    pub fn save(&self) -> Result<(), String> {
        let json = serde_json::to_string(&self).map_err(|e| e.to_string())?;
        write_atomic_bytes(&tm_path(), json.as_bytes())
    }

    pub fn record(
        &mut self,
        source: &str,
        target: &str,
        src_lang: &str,
        tgt_lang: &str,
        project_title: &str,
        context: &str,
    ) {
        let src = source.trim();
        let tgt = sanitize_no_emdash(target.trim());
        if src.is_empty() || tgt.is_empty() || src == tgt {
            return;
        }
        let key_s = normalize_tm_key(src);
        let tgt_l = if tgt_lang.trim().is_empty() { "ru" } else { tgt_lang.trim() };
        let now = Local::now().format("%Y-%m-%d %H:%M").to_string();
        if let Some(pos) = self.entries.iter().position(|e| {
            normalize_tm_key(&e.source) == key_s && e.target_lang.eq_ignore_ascii_case(tgt_l)
        }) {
            let mut e = self.entries.remove(pos);
            e.target = tgt;
            e.updated_at = now;
            e.usage_count = e.usage_count.saturating_add(1);
            if !project_title.is_empty() {
                e.project_title = project_title.to_string();
            }
            if !context.is_empty() {
                e.context = context.to_string();
            }
            self.entries.insert(0, e);
        } else {
            self.entries.insert(
                0,
                TmEntry {
                    source: src.to_string(),
                    target: tgt,
                    source_lang: if src_lang.trim().is_empty() { "auto".to_string() } else { src_lang.trim().to_string() },
                    target_lang: tgt_l.to_string(),
                    project_title: project_title.to_string(),
                    context: context.to_string(),
                    updated_at: now,
                    usage_count: 1,
                },
            );
            if self.entries.len() > MAX_TM_ENTRIES {
                self.entries.truncate(MAX_TM_ENTRIES);
            }
        }
        self.rebuild_index();
    }

    pub fn record_batch(
        &mut self,
        pairs: &[(String, String, String)],
        src_lang: &str,
        tgt_lang: &str,
        project_title: &str,
    ) {
        for (src, tgt, ctx) in pairs {
            self.record(src, tgt, src_lang, tgt_lang, project_title, ctx);
        }
    }

    pub fn exact_match_for_lang(&self, source: &str, target_lang: &str) -> Option<String> {
        let key = normalize_tm_key(source);
        if key.is_empty() {
            return None;
        }
        let tl = target_lang.trim().to_ascii_lowercase();
        self.entries
            .iter()
            .find(|e| normalize_tm_key(&e.source) == key && (tl.is_empty() || e.target_lang.eq_ignore_ascii_case(&tl)))
            .map(|e| e.target.clone())
    }

    pub fn exact_match(&self, source: &str) -> Option<String> {
        let key = normalize_tm_key(source);
        if key.is_empty() {
            return None;
        }
        if let Some(&idx) = self.exact_index.get(&key) {
            if let Some(e) = self.entries.get(idx) {
                if normalize_tm_key(&e.source) == key {
                    return Some(e.target.clone());
                }
            }
        }
        self.entries
            .iter()
            .find(|e| normalize_tm_key(&e.source) == key)
            .map(|e| e.target.clone())
    }

    pub fn suggest(&self, query: &str, min_pct: u8, limit: usize) -> Vec<TmSuggestion> {
        let qnorm = normalize_tm_key(query);
        if qnorm.is_empty() {
            return Vec::new();
        }
        let qlen = qnorm.chars().count();
        let qwords: HashSet<&str> = qnorm.split(' ').filter(|w| w.len() >= 2).collect();
        let mut hits: Vec<TmSuggestion> = Vec::new();
        for e in &self.entries {
            let enorm = normalize_tm_key(&e.source);
            let elen = enorm.chars().count();
            if elen == 0 {
                continue;
            }
            if enorm != qnorm {
                let ratio = (elen as f64) / (qlen as f64);
                if !(0.4..=2.5).contains(&ratio) {
                    continue;
                }
                if qwords.len() >= 3 {
                    let overlap = enorm.split(' ').filter(|w| qwords.contains(w)).count();
                    if overlap == 0 {
                        continue;
                    }
                }
            }
            let score = similarity_pct(&qnorm, &enorm);
            if score >= min_pct {
                hits.push(TmSuggestion {
                    source: e.source.clone(),
                    target: e.target.clone(),
                    score_pct: score,
                    project_title: e.project_title.clone(),
                    context: e.context.clone(),
                });
            }
        }
        hits.sort_by(|a, b| b.score_pct.cmp(&a.score_pct).then_with(|| a.source.len().cmp(&b.source.len())));
        hits.truncate(limit);
        hits
    }

    pub fn concordance(&self, query: &str, limit: usize) -> Vec<TmEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.entries.iter().take(limit).cloned().collect();
        }
        self.entries
            .iter()
            .filter(|e| e.source.to_lowercase().contains(&q) || e.target.to_lowercase().contains(&q))
            .take(limit)
            .cloned()
            .collect()
    }

    pub fn export_tmx(&self) -> String {
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str("<tmx version=\"1.4\">\n");
        out.push_str(&format!(
            "  <header creationtool=\"STORM TRANSLATE GAMES AGENT\" creationtoolversion=\"{}\" datatype=\"plaintext\" segtype=\"sentence\" adminlang=\"en\" srclang=\"*all*\"/>\n",
            env!("CARGO_PKG_VERSION")
        ));
        out.push_str("  <body>\n");
        for e in &self.entries {
            let sl = if e.source_lang.is_empty() || e.source_lang == "auto" { "en" } else { &e.source_lang };
            let tl = if e.target_lang.is_empty() { "ru" } else { &e.target_lang };
            out.push_str("    <tu>\n");
            if !e.context.is_empty() {
                out.push_str(&format!("      <prop type=\"context\">{}</prop>\n", xml_escape(&e.context)));
            }
            if !e.project_title.is_empty() {
                out.push_str(&format!("      <prop type=\"project\">{}</prop>\n", xml_escape(&e.project_title)));
            }
            out.push_str(&format!("      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n", xml_escape(sl), xml_escape(&e.source)));
            out.push_str(&format!("      <tuv xml:lang=\"{}\"><seg>{}</seg></tuv>\n", xml_escape(tl), xml_escape(&e.target)));
            out.push_str("    </tu>\n");
        }
        out.push_str("  </body>\n</tmx>\n");
        out
    }

    pub fn import_tmx(&mut self, xml: &str, project_title: &str) -> usize {
        static RE_TU: OnceLock<Regex> = OnceLock::new();
        static RE_TUV: OnceLock<Regex> = OnceLock::new();
        let re_tu = RE_TU.get_or_init(|| Regex::new(r"(?s)<tu\b[^>]*>(.*?)</tu>").unwrap());
        let re_tuv = RE_TUV.get_or_init(|| Regex::new(r#"(?s)<tuv\b[^>]*xml:lang="([^"]*)"[^>]*>.*?<seg>(.*?)</seg>.*?</tuv>"#).unwrap());
        let mut count = 0usize;
        for cap in re_tu.captures_iter(xml) {
            let body = &cap[1];
            let mut tuvs: Vec<(String, String)> = Vec::new();
            for tc in re_tuv.captures_iter(body) {
                tuvs.push((tc[1].to_string(), xml_unescape(&tc[2])));
            }
            if tuvs.len() >= 2 {
                let (sl, src) = &tuvs[0];
                let (tl, tgt) = &tuvs[1];
                if !src.trim().is_empty() && !tgt.trim().is_empty() {
                    self.record(src, tgt, sl, tl, project_title, "TMX");
                    count += 1;
                }
            }
        }
        count
    }
}

pub fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'&' {
            if let Some(semi) = s[i..].find(';') {
                let ent = &s[i + 1..i + semi];
                let decoded = match ent {
                    "amp" => Some("&".to_string()),
                    "lt" => Some("<".to_string()),
                    "gt" => Some(">".to_string()),
                    "quot" => Some("\"".to_string()),
                    "apos" => Some("'".to_string()),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ if ent.starts_with('#') => {
                        ent[1..]
                            .parse::<u32>()
                            .ok()
                            .and_then(char::from_u32)
                            .map(|c| c.to_string())
                    }
                    _ => None,
                };
                if let Some(rep) = decoded {
                    out.push_str(&rep);
                    i += semi + 1;
                    continue;
                }
            }
        }
        let ch = s[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

// =========================================================================
// Project Glossary / Termbase (.json / .tbx / .csv)
// =========================================================================

pub fn load_glossary(project_dir: &Path, source_path: &Path) -> Vec<GlossaryTerm> {
    let gp = project_dir.join("glossary.json");
    if let Ok(txt) = read_text_bom_safe(&gp) {
        if let Ok(terms) = serde_json::from_str::<Vec<GlossaryTerm>>(&txt) {
            return terms;
        }
    }
    let pairs = crate::translator::load_project_glossary(source_path);
    let seeded: Vec<GlossaryTerm> = pairs
        .into_iter()
        .enumerate()
        .map(|(i, (src, tgt))| GlossaryTerm {
            id: format!("g_{:04}", i + 1),
            source: src,
            target: tgt,
            note: String::new(),
            case_sensitive: false,
            do_not_translate: false,
        })
        .collect();
    if !seeded.is_empty() {
        save_glossary(project_dir, &seeded);
    }
    seeded
}

pub fn save_glossary(project_dir: &Path, terms: &[GlossaryTerm]) {
    let _ = fs::create_dir_all(project_dir);
    if let Ok(json) = serde_json::to_string_pretty(terms) {
        let _ = write_atomic_bytes(&project_dir.join("glossary.json"), json.as_bytes());
    }
}

pub fn export_glossary_tbx(terms: &[GlossaryTerm]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<martif type=\"TBX\" xml:lang=\"en\">\n  <martifHeader><fileDesc><sourceDesc><p>STORM TRANSLATE GAMES AGENT Termbase</p></sourceDesc></fileDesc></martifHeader>\n  <text><body>\n");
    for t in terms {
        out.push_str(&format!("    <termEntry id=\"{}\">\n", xml_escape(&t.id)));
        if !t.note.is_empty() {
            out.push_str(&format!("      <note>{}</note>\n", xml_escape(&t.note)));
        }
        out.push_str(&format!("      <langSet xml:lang=\"en\"><tig><term>{}</term></tig></langSet>\n", xml_escape(&t.source)));
        out.push_str(&format!("      <langSet xml:lang=\"ru\"><tig><term>{}</term></tig></langSet>\n", xml_escape(&t.target)));
        out.push_str("    </termEntry>\n");
    }
    out.push_str("  </body></text>\n</martif>\n");
    out
}

pub fn import_glossary_tbx(xml: &str) -> Vec<GlossaryTerm> {
    static RE_ENTRY: OnceLock<Regex> = OnceLock::new();
    static RE_TERM: OnceLock<Regex> = OnceLock::new();
    static RE_NOTE: OnceLock<Regex> = OnceLock::new();
    let re_e = RE_ENTRY.get_or_init(|| Regex::new(r"(?s)<termEntry\b[^>]*>(.*?)</termEntry>").unwrap());
    let re_t = RE_TERM.get_or_init(|| Regex::new(r"(?s)<term>(.*?)</term>").unwrap());
    let re_n = RE_NOTE.get_or_init(|| Regex::new(r"(?s)<note>(.*?)</note>").unwrap());
    let mut out = Vec::new();
    for (i, cap) in re_e.captures_iter(xml).enumerate() {
        let body = &cap[1];
        let ts: Vec<String> = re_t.captures_iter(body).map(|c| xml_unescape(&c[1]).trim().to_string()).collect();
        if ts.len() >= 2 && !ts[0].is_empty() {
            let note = re_n.captures(body).map(|c| xml_unescape(&c[1]).trim().to_string()).unwrap_or_default();
            out.push(GlossaryTerm {
                id: format!("tbx_{}_{}", Local::now().timestamp_millis() % 100000, i + 1),
                source: ts[0].clone(),
                target: ts[1].clone(),
                note,
                case_sensitive: false,
                do_not_translate: ts[0].eq_ignore_ascii_case(&ts[1]),
            });
        }
    }
    out
}

fn csv_escape_field(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

pub fn parse_csv_rfc4180(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else {
            match c {
                '"' => in_quotes = true,
                ',' => {
                    row.push(field.clone());
                    field.clear();
                }
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    row.push(field.clone());
                    field.clear();
                    if row.iter().any(|x| !x.is_empty()) {
                        rows.push(row.clone());
                    }
                    row.clear();
                }
                '\n' => {
                    row.push(field.clone());
                    field.clear();
                    if row.iter().any(|x| !x.is_empty()) {
                        rows.push(row.clone());
                    }
                    row.clear();
                }
                _ => field.push(c),
            }
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        if row.iter().any(|x| !x.is_empty()) {
            rows.push(row);
        }
    }
    rows
}

pub fn export_glossary_csv(terms: &[GlossaryTerm]) -> String {
    let mut out = String::from("source,target,note,case_sensitive,do_not_translate\n");
    for t in terms {
        out.push_str(&format!(
            "{},{},{},{},{}\n",
            csv_escape_field(&t.source),
            csv_escape_field(&t.target),
            csv_escape_field(&t.note),
            t.case_sensitive,
            t.do_not_translate
        ));
    }
    out
}

pub fn import_glossary_csv(csv: &str) -> Vec<GlossaryTerm> {
    let rows = parse_csv_rfc4180(csv);
    let mut out = Vec::new();
    for (i, r) in rows.into_iter().enumerate() {
        if r.len() < 2 {
            continue;
        }
        if i == 0 && (r[0].eq_ignore_ascii_case("source") || r[0].eq_ignore_ascii_case("en")) {
            continue;
        }
        let src = r[0].trim();
        let tgt = r[1].trim();
        if src.is_empty() {
            continue;
        }
        out.push(GlossaryTerm {
            id: format!("csv_{}_{}", Local::now().timestamp_millis() % 100000, i + 1),
            source: src.to_string(),
            target: tgt.to_string(),
            note: r.get(2).cloned().unwrap_or_default(),
            case_sensitive: r.get(3).map(|s| s.eq_ignore_ascii_case("true")).unwrap_or(false),
            do_not_translate: r.get(4).map(|s| s.eq_ignore_ascii_case("true")).unwrap_or(false),
        });
    }
    out
}

pub fn import_glossary_json(txt: &str) -> Vec<GlossaryTerm> {
    if let Ok(terms) = serde_json::from_str::<Vec<GlossaryTerm>>(txt) {
        return terms;
    }
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<Value>(txt) {
        if let Some(obj) = v.as_object() {
            for (i, (k, val)) in obj.iter().enumerate() {
                if let Some(s) = val.as_str() {
                    if !k.trim().is_empty() {
                        out.push(GlossaryTerm {
                            id: format!("imp_{:04}", i + 1),
                            source: k.trim().to_string(),
                            target: s.trim().to_string(),
                            note: String::new(),
                            case_sensitive: false,
                            do_not_translate: false,
                        });
                    }
                }
            }
        }
    }
    out
}

// =========================================================================
// Multi-Format CAT Script Export / Import (PO / XLIFF 1.2 / TMX / CSV / Atlas)
// =========================================================================

fn po_escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "")
}

fn po_unescape(s: &str) -> String {
    s.trim()
        .trim_start_matches('"')
        .trim_end_matches('"')
        .replace("\\n", "\n")
        .replace("\\\"", "\"")
        .replace("\\\\", "\\")
}

pub fn export_texts_po(texts: &[StudioTextEntry], title: &str) -> String {
    let mut out = format!(
        "msgid \"\"\nmsgstr \"\"\n\"Project-Id-Version: {}\\n\"\n\"Content-Type: text/plain; charset=UTF-8\\n\"\n\n",
        po_escape(title)
    );
    for t in texts {
        out.push_str(&format!("#: {} | {} | {}\n", t.id, t.source_file, t.location));
        if !t.context.is_empty() {
            out.push_str(&format!("#. {}\n", t.context));
        }
        out.push_str(&format!("msgid \"{}\"\n", po_escape(&t.original)));
        out.push_str(&format!("msgstr \"{}\"\n\n", po_escape(&t.translation)));
    }
    out
}

pub fn import_texts_po(txt: &str, texts: &[StudioTextEntry]) -> Vec<(String, String)> {
    let by_orig: HashMap<&str, &str> = texts.iter().map(|t| (t.original.as_str(), t.id.as_str())).collect();
    let valid_ids: HashSet<&str> = texts.iter().map(|t| t.id.as_str()).collect();
    let mut cur_id: Option<String> = None;
    let mut cur_msgid = String::new();
    let mut cur_msgstr = String::new();
    let mut mode = 0u8;
    let mut out = Vec::new();
    let flush = |cid: &Option<String>, mid: &str, mstr: &str, out: &mut Vec<(String, String)>| {
        if mstr.trim().is_empty() || (mid.is_empty() && cid.is_none()) {
            return;
        }
        if let Some(id) = cid {
            if valid_ids.contains(id.as_str()) {
                out.push((id.clone(), mstr.to_string()));
                return;
            }
        }
        if let Some(id) = by_orig.get(mid) {
            out.push(((*id).to_string(), mstr.to_string()));
        }
    };
    for line in txt.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("#: ") {
            flush(&cur_id, &cur_msgid, &cur_msgstr, &mut out);
            cur_id = rest.split(['|', ' ']).next().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
            cur_msgid.clear();
            cur_msgstr.clear();
            mode = 0;
        } else if let Some(rest) = l.strip_prefix("msgid ") {
            if mode == 2 {
                flush(&cur_id, &cur_msgid, &cur_msgstr, &mut out);
                cur_id = None;
            }
            cur_msgid = po_unescape(rest);
            cur_msgstr.clear();
            mode = 1;
        } else if let Some(rest) = l.strip_prefix("msgstr ") {
            cur_msgstr = po_unescape(rest);
            mode = 2;
        } else if l.starts_with('"') && l.ends_with('"') {
            let cont = po_unescape(l);
            if mode == 1 { cur_msgid.push_str(&cont); } else if mode == 2 { cur_msgstr.push_str(&cont); }
        }
    }
    flush(&cur_id, &cur_msgid, &cur_msgstr, &mut out);
    out
}

pub fn export_texts_xliff(texts: &[StudioTextEntry], title: &str, src_lang: &str, tgt_lang: &str) -> String {
    let sl = if src_lang.is_empty() || src_lang == "auto" { "en" } else { src_lang };
    let tl = if tgt_lang.is_empty() { "ru" } else { tgt_lang };
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n  <file original=\"{}\" source-language=\"{}\" target-language=\"{}\" datatype=\"plaintext\">\n    <body>\n",
        xml_escape(title),
        xml_escape(sl),
        xml_escape(tl)
    );
    for t in texts {
        let state = if t.review_state == "approved" { "signed-off" } else if !t.translation.trim().is_empty() { "translated" } else { "new" };
        out.push_str(&format!("      <trans-unit id=\"{}\">\n", xml_escape(&t.id)));
        out.push_str(&format!("        <source>{}</source>\n", xml_escape(&t.original)));
        out.push_str(&format!("        <target state=\"{state}\">{}</target>\n", xml_escape(&t.translation)));
        if !t.location.is_empty() {
            out.push_str(&format!("        <note>{} @ {}</note>\n", xml_escape(&t.source_file), xml_escape(&t.location)));
        }
        out.push_str("      </trans-unit>\n");
    }
    out.push_str("    </body>\n  </file>\n</xliff>\n");
    out
}

pub fn import_texts_xliff(xml: &str, texts: &[StudioTextEntry]) -> Vec<(String, String)> {
    static RE_UNIT: OnceLock<Regex> = OnceLock::new();
    static RE_SRC: OnceLock<Regex> = OnceLock::new();
    static RE_TGT: OnceLock<Regex> = OnceLock::new();
    let re_u = RE_UNIT.get_or_init(|| Regex::new(r#"(?s)<trans-unit\b[^>]*id="([^"]+)"[^>]*>(.*?)</trans-unit>"#).unwrap());
    let re_s = RE_SRC.get_or_init(|| Regex::new(r"(?s)<source[^>]*>(.*?)</source>").unwrap());
    let re_t = RE_TGT.get_or_init(|| Regex::new(r"(?s)<target[^>]*>(.*?)</target>").unwrap());
    let valid_ids: HashSet<&str> = texts.iter().map(|t| t.id.as_str()).collect();
    let by_orig: HashMap<&str, &str> = texts.iter().map(|t| (t.original.as_str(), t.id.as_str())).collect();
    let mut out = Vec::new();
    for cap in re_u.captures_iter(xml) {
        let uid = xml_unescape(&cap[1]);
        let body = &cap[2];
        let tgt = re_t.captures(body).map(|c| xml_unescape(&c[1])).unwrap_or_default();
        if tgt.trim().is_empty() {
            continue;
        }
        if valid_ids.contains(uid.as_str()) {
            out.push((uid, tgt));
        } else if let Some(sc) = re_s.captures(body) {
            let src = xml_unescape(&sc[1]);
            if let Some(id) = by_orig.get(src.as_str()) {
                out.push(((*id).to_string(), tgt));
            }
        }
    }
    out
}

pub fn export_texts_atlas_txt(texts: &[StudioTextEntry], title: &str) -> String {
    let mut out = format!("// STORM Atlas Script: {title}\n// Format: //ID|file|location|offset\n\n");
    for t in texts {
        let off_s = t.offset.map(|o| format!("0x{o:X}")).unwrap_or_else(|| "-".to_string());
        out.push_str(&format!("//{}|{}|{}|{}\n", t.id, t.source_file, t.location, off_s));
        out.push_str(&format!("//ORIG: {}\n", t.original.replace('\n', "\\n")));
        let body = if t.translation.trim().is_empty() { &t.original } else { &t.translation };
        out.push_str(body);
        out.push_str("\n<END>\n\n");
    }
    out
}

pub fn import_texts_atlas_txt(txt: &str, texts: &[StudioTextEntry]) -> Vec<(String, String)> {
    let valid_ids: HashSet<&str> = texts.iter().map(|t| t.id.as_str()).collect();
    let mut cur_id: Option<String> = None;
    let mut buf: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for line in txt.lines() {
        if let Some(rest) = line.strip_prefix("//") {
            if rest.starts_with("ORIG:") || rest.starts_with("STORM ") || rest.starts_with("Format:") {
                continue;
            }
            if let Some(id) = rest.split('|').next().map(|s| s.trim()) {
                if valid_ids.contains(id) {
                    cur_id = Some(id.to_string());
                    buf.clear();
                }
            }
        } else if line.trim() == "<END>" {
            if let Some(id) = cur_id.take() {
                let joined = buf.join("\n").trim().to_string();
                if !joined.is_empty() {
                    out.push((id, joined));
                }
                buf.clear();
            }
        } else if cur_id.is_some() {
            buf.push(line.to_string());
        }
    }
    out
}

pub fn export_texts_csv(texts: &[StudioTextEntry]) -> String {
    let mut out = String::from("id,source_file,location,encoding,max_bytes,original,translation,review_state\n");
    for t in texts {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{}\n",
            csv_escape_field(&t.id),
            csv_escape_field(&t.source_file),
            csv_escape_field(&t.location),
            csv_escape_field(&t.encoding),
            t.max_bytes.unwrap_or(0),
            csv_escape_field(&t.original),
            csv_escape_field(&t.translation),
            csv_escape_field(&t.review_state),
        ));
    }
    out
}

pub fn import_texts_csv(csv: &str, texts: &[StudioTextEntry]) -> Vec<(String, String)> {
    let valid_ids: HashSet<&str> = texts.iter().map(|t| t.id.as_str()).collect();
    let rows = parse_csv_rfc4180(csv);
    let mut out = Vec::new();
    for (i, r) in rows.into_iter().enumerate() {
        if i == 0 && r.first().map(|s| s.eq_ignore_ascii_case("id")).unwrap_or(false) {
            continue;
        }
        let Some(id) = r.first().map(|s| s.trim()) else { continue };
        if !valid_ids.contains(id) {
            continue;
        }
        let tr = if r.len() >= 7 { &r[6] } else if r.len() >= 4 { &r[3] } else { continue };
        if !tr.trim().is_empty() {
            out.push((id.to_string(), tr.clone()));
        }
    }
    out
}

pub fn export_texts_tmx(texts: &[StudioTextEntry], src_lang: &str, tgt_lang: &str, title: &str) -> String {
    let mut tm = TranslationMemory::default();
    for t in texts {
        if !t.translation.trim().is_empty() {
            tm.record(&t.original, &t.translation, src_lang, tgt_lang, title, &t.context);
        }
    }
    tm.export_tmx()
}

// =========================================================================
// Pro CAT QA Rules & Pseudo-Localization
// =========================================================================

fn extract_numbers_outside_tokens(s: &str) -> Vec<String> {
    static RE_TOK: OnceLock<Regex> = OnceLock::new();
    static RE_NUM: OnceLock<Regex> = OnceLock::new();
    let re_tok = RE_TOK.get_or_init(|| Regex::new(r"(%\d*\$?[sdfuxXoc%])|\{[A-Za-z0-9_]+\}|\[[A-Za-z0-9_:/\- ]+\]|<[A-Za-z0-9_/]+>").unwrap());
    let re_num = RE_NUM.get_or_init(|| Regex::new(r"\d+(?:[.,]\d+)?").unwrap());
    let stripped = re_tok.replace_all(s, " ");
    let mut nums: Vec<String> = re_num.find_iter(&stripped).map(|m| m.as_str().replace(',', ".")).collect();
    nums.sort();
    nums
}

fn check_brackets_balanced(s: &str) -> bool {
    let pairs = [('(', ')'), ('[', ']'), ('«', '»')];
    for (o, c) in pairs {
        let mut depth = 0i32;
        for ch in s.chars() {
            if ch == o { depth += 1; } else if ch == c { depth -= 1; if depth < 0 { return false; } }
        }
        if depth != 0 { return false; }
    }
    true
}

fn term_matches_text(hay: &str, term: &str, case_sensitive: bool) -> bool {
    if term.trim().is_empty() {
        return false;
    }
    if case_sensitive {
        hay.contains(term)
    } else {
        hay.to_lowercase().contains(&term.to_lowercase())
    }
}

pub fn validate_cat_rules(entry: &mut StudioTextEntry, glossary: &[GlossaryTerm]) {
    let tr = entry.translation.trim();
    if tr.is_empty() {
        return;
    }
    let orig = entry.original.trim();
    let orig_nums = extract_numbers_outside_tokens(orig);
    let tr_nums = extract_numbers_outside_tokens(tr);
    if !orig_nums.is_empty() && orig_nums != tr_nums {
        entry.warnings.push(format!("Числа не совпадают: {:?} -> {:?}", orig_nums, tr_nums));
        if entry.status == "translated" {
            entry.status = "warning".to_string();
        }
    }
    if check_brackets_balanced(orig) && !check_brackets_balanced(tr) {
        entry.warnings.push("Нарушен баланс скобок или кавычек () [] «»".to_string());
        if entry.status == "translated" {
            entry.status = "warning".to_string();
        }
    }
    if !orig.contains("  ") && tr.contains("  ") {
        entry.warnings.push("Двойной пробел в переводе".to_string());
        if entry.status == "translated" {
            entry.status = "warning".to_string();
        }
    }
    for term in glossary {
        if !term_matches_text(orig, &term.source, term.case_sensitive) {
            continue;
        }
        let expected = if term.do_not_translate { term.source.as_str() } else { term.target.as_str() };
        if expected.trim().is_empty() {
            continue;
        }
        let ok = if term.do_not_translate {
            term_matches_text(tr, expected, term.case_sensitive)
        } else if term_matches_text(tr, expected, false) {
            true
        } else {
            // Simple Russian stem tolerance: allow inflected tail on words >= 5 chars
            let chars: Vec<char> = expected.chars().collect();
            if chars.len() >= 5 && chars.iter().any(|c| ('\u{0400}'..='\u{04FF}').contains(c)) {
                let stem: String = chars[..chars.len() - 2].iter().collect();
                term_matches_text(tr, &stem, false)
            } else {
                false
            }
        };
        if !ok {
            entry.warnings.push(format!("Глоссарий: '{}' -> '{}'", term.source, expected));
            if entry.status == "translated" {
                entry.status = "warning".to_string();
            }
        }
    }
}

pub fn compute_cat_qa_summary(texts: &[StudioTextEntry], _glossary: &[GlossaryTerm]) -> CatQaSummary {
    let mut map: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    let mut s = CatQaSummary::default();
    for t in texts {
        if t.review_state == "approved" { s.approved_count += 1; }
        if t.review_state == "review" { s.review_count += 1; }
        let orig = t.original.trim();
        let tr = t.translation.trim();
        if !orig.is_empty() && !tr.is_empty() {
            map.entry(orig.to_lowercase()).or_default().insert(tr.to_lowercase());
        }
        for w in &t.warnings {
            if w.starts_with("Глоссарий:") { s.glossary_violations += 1; }
            else if w.starts_with("Числа не совпадают:") { s.number_mismatches += 1; }
            else if w.starts_with("Нарушен баланс скобок") { s.bracket_mismatches += 1; }
            else if w.starts_with("Двойной пробел") { s.space_issues += 1; }
        }
    }
    s.inconsistent_groups = map.values().filter(|set| set.len() > 1).count();
    s
}

pub fn count_inconsistent_ids(texts: &[StudioTextEntry]) -> HashSet<String> {
    let mut map: HashMap<String, HashSet<String>> = HashMap::new();
    for t in texts {
        let orig = t.original.trim();
        let tr = t.translation.trim();
        if !orig.is_empty() && !tr.is_empty() {
            map.entry(orig.to_lowercase()).or_default().insert(tr.to_lowercase());
        }
    }
    let bad: HashSet<&String> = map.iter().filter(|(_, v)| v.len() > 1).map(|(k, _)| k).collect();
    texts
        .iter()
        .filter(|t| !t.translation.trim().is_empty() && bad.contains(&t.original.trim().to_lowercase()))
        .map(|t| t.id.clone())
        .collect()
}

pub fn pseudo_localize_string(orig: &str, max_bytes: Option<usize>) -> String {
    static RE_TOK: OnceLock<Regex> = OnceLock::new();
    let re = RE_TOK.get_or_init(|| Regex::new(r"(%\d*\$?[sdfuxXoc%])|(\{[A-Za-z0-9_]+\})|(\[[A-Za-z0-9_:/\- ]+\])|(<[A-Za-z0-9_/]+>)|(\r?\n)").unwrap());
    let map_ch = |c: char| -> char {
        match c {
            'a' => 'à', 'b' => 'ƀ', 'c' => 'ç', 'd' => 'ð', 'e' => 'é', 'f' => 'ƒ',
            'g' => 'ĝ', 'h' => 'ĥ', 'i' => 'î', 'j' => 'ĵ', 'k' => 'ķ', 'l' => 'ļ',
            'm' => 'ɱ', 'n' => 'ñ', 'o' => 'ö', 'p' => 'þ', 'q' => 'ǫ', 'r' => 'ř',
            's' => 'š', 't' => 'ţ', 'u' => 'ü', 'v' => 'ṽ', 'w' => 'ŵ', 'x' => 'ẋ',
            'y' => 'ý', 'z' => 'ž',
            'A' => 'À', 'B' => 'Ɓ', 'C' => 'Ç', 'D' => 'Ð', 'E' => 'É', 'F' => 'Ƒ',
            'G' => 'Ĝ', 'H' => 'Ĥ', 'I' => 'Î', 'J' => 'Ĵ', 'K' => 'Ķ', 'L' => 'Ļ',
            'M' => 'Ṁ', 'N' => 'Ñ', 'O' => 'Ö', 'P' => 'Þ', 'Q' => 'Ǫ', 'R' => 'Ř',
            'S' => 'Š', 'T' => 'Ţ', 'U' => 'Ü', 'V' => 'Ṽ', 'W' => 'Ŵ', 'X' => 'Ẋ',
            'Y' => 'Ý', 'Z' => 'Ž',
            _ => c,
        }
    };
    let mut body = String::new();
    let mut last = 0usize;
    for m in re.find_iter(orig) {
        for ch in orig[last..m.start()].chars() {
            body.push(map_ch(ch));
        }
        body.push_str(m.as_str());
        last = m.end();
    }
    for ch in orig[last..].chars() {
        body.push(map_ch(ch));
    }
    let extra = (orig.chars().count() / 4).clamp(1, 12);
    let pad = "~".repeat(extra);
    let full = format!("[!{body}{pad}!]");
    if let Some(mb) = max_bytes.filter(|&m| m > 0) {
        if full.len() > mb {
            let trimmed = format!("[!{body}!]");
            if trimmed.len() <= mb {
                return trimmed;
            }
            return body;
        }
    }
    full
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_entry(id: &str, orig: &str, tr: &str) -> StudioTextEntry {
        StudioTextEntry {
            id: id.to_string(),
            index: 1,
            source_file: "game.txt".to_string(),
            location: "L1".to_string(),
            encoding: "UTF-8".to_string(),
            offset: None,
            max_bytes: None,
            original: orig.to_string(),
            translation: tr.to_string(),
            context: "UI".to_string(),
            status: "translated".to_string(),
            warnings: Vec::new(),
            byte_len: tr.len(),
            pointer_offset: None,
            pointer_width: None,
            pointer_base: None,
            pointer_be: false,
            container_path: None,
            review_state: String::new(),
        }
    }

    #[test]
    fn tm_fuzzy_match_and_tmx_roundtrip() {
        let mut tm = TranslationMemory::default();
        tm.record("Equip the battle knife", "Экипировать боевой нож", "en", "ru", "LP", "MENU");
        assert_eq!(tm.exact_match("  equip   the battle knife "), Some("Экипировать боевой нож".to_string()));
        let hits = tm.suggest("Equip the battle knif", 70, 5);
        assert!(!hits.is_empty());
        assert!(hits[0].score_pct >= 90);
        let conc = tm.concordance("боевой", 5);
        assert_eq!(conc.len(), 1);
        let tmx = tm.export_tmx();
        assert!(tmx.contains("<tmx version=\"1.4\">"));
        let mut tm2 = TranslationMemory::default();
        assert_eq!(tm2.import_tmx(&tmx, "Import"), 1);
        assert_eq!(tm2.exact_match("Equip the battle knife"), Some("Экипировать боевой нож".to_string()));
    }

    #[test]
    fn glossary_tbx_csv_and_qa_rules_work() {
        let terms = vec![GlossaryTerm {
            id: "t1".to_string(),
            source: "Starship".to_string(),
            target: "Звездолет".to_string(),
            note: "Ship".to_string(),
            case_sensitive: false,
            do_not_translate: false,
        }];
        let tbx = export_glossary_tbx(&terms);
        let parsed = import_glossary_tbx(&tbx);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].target, "Звездолет");

        let csv = export_glossary_csv(&terms);
        let parsed_csv = import_glossary_csv(&csv);
        assert_eq!(parsed_csv.len(), 1);
        assert_eq!(parsed_csv[0].source, "Starship");

        let mut e = mk_entry("1", "Buy 5 Starship tickets (VIP)", "Купите 3 билета на корабль (VIP");
        validate_cat_rules(&mut e, &terms);
        assert!(e.warnings.iter().any(|w| w.contains("Числа")));
        assert!(e.warnings.iter().any(|w| w.contains("скобок")));
        assert!(e.warnings.iter().any(|w| w.contains("Глоссарий")));

        // Inflected Russian stem should pass glossary QA
        let mut e_ok = mk_entry("2", "On the Starship", "На борту звездолета");
        validate_cat_rules(&mut e_ok, &terms);
        assert!(!e_ok.warnings.iter().any(|w| w.contains("Глоссарий")));
    }

    #[test]
    fn po_xliff_csv_atlas_roundtrips_and_pseudo_loc() {
        let texts = vec![
            mk_entry("txt_001", "Hello %s!", "Привет, %s!"),
            mk_entry("txt_002", "Line 1\nLine 2", "Строка 1\nСтрока 2"),
        ];
        let po = export_texts_po(&texts, "Test");
        assert_eq!(import_texts_po(&po, &texts).len(), 2);

        let xlf = export_texts_xliff(&texts, "Test", "en", "ru");
        assert_eq!(import_texts_xliff(&xlf, &texts).len(), 2);

        let csv = export_texts_csv(&texts);
        assert_eq!(import_texts_csv(&csv, &texts).len(), 2);

        let atlas = export_texts_atlas_txt(&texts, "Test");
        assert_eq!(import_texts_atlas_txt(&atlas, &texts).len(), 2);

        let p = pseudo_localize_string("HP: %d [WAIT] Start", None);
        assert!(p.contains("%d") && p.contains("[WAIT]") && p.starts_with("[!"));
        assert!(!p.contains('\u{2014}'));
    }
}


#[cfg(test)]
mod council_cat_tests {
    use super::*;

    #[test]
    fn xml_unescape_is_single_pass_and_tm_index_works() {
        // Must NOT double-unescape &amp;lt; into <
        assert_eq!(xml_unescape("&amp;lt;tag&amp;gt;"), "&lt;tag&gt;");
        assert_eq!(xml_unescape("A &amp; B &lt; C"), "A & B < C");

        let mut tm = TranslationMemory::default();
        tm.record("New Game", "Новая игра", "en", "ru", "Demo", "MENU");
        assert_eq!(tm.exact_match("  new   game "), Some("Новая игра".to_string()));
        tm.record("New Game", "Neues Spiel", "en", "de", "Demo", "MENU");
        assert_eq!(tm.exact_match_for_lang("New Game", "ru"), Some("Новая игра".to_string()));
        assert_eq!(tm.exact_match_for_lang("New Game", "de"), Some("Neues Spiel".to_string()));
    }
}
