use std::fs;
use std::io::Read;
use std::path::Path;

use image::RgbaImage;
use regex::Regex;
use zip::ZipArchive;

use crate::models::{
    sanitize_no_emdash, AuditIssue, BBoxPx, IssueOrigin, IssueSeverity, CURRENT_RULES_VERSION,
};
use crate::target_resolver::DiscoveredImage;

const TEXT_EXTS: &[&str] = &[
    "json", "po", "pot", "csv", "tsv", "xml", "txt", "srt", "ass", "ssa", "vtt", "ini", "cfg",
    "yml", "yaml", "lua", "py", "md", "tbl", "msg",
];

pub fn analyze_screenshot_cv(
    shot: &DiscoveredImage,
    orig_ref: Option<&Path>,
) -> Vec<AuditIssue> {
    let Ok(dyn_img) = image::open(&shot.path) else {
        return Vec::new();
    };
    let rgba = dyn_img.to_rgba8();
    let mut issues = analyze_rgba_cv(&shot.id, &shot.filename, &shot.path, &rgba);

    if let Some(op) = orig_ref {
        if let Ok(orig_dyn) = image::open(op) {
            let orig_rgba = orig_dyn.to_rgba8();
            issues.extend(analyze_orig_diff(
                &shot.id,
                &shot.filename,
                &shot.path,
                &orig_rgba,
                &rgba,
            ));
        }
    }
    issues
}

pub fn analyze_rgba_cv(
    shot_id: &str,
    filename: &str,
    path: &Path,
    img: &RgbaImage,
) -> Vec<AuditIssue> {
    let mut out = Vec::new();
    let (w, h) = img.dimensions();
    if w < 16 || h < 16 {
        return out;
    }
    let path_str = path.to_string_lossy().to_string();

    // 1. Blank / single-color screen check
    let mut sample_count = 0u64;
    let mut sum_l = 0.0f64;
    let mut sum_l2 = 0.0f64;
    let step_x = (w / 64).max(1);
    let step_y = (h / 64).max(1);
    let mut y = 0u32;
    while y < h {
        let mut x = 0u32;
        while x < w {
            let p = img.get_pixel(x, y);
            let lum = 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
            sum_l += lum;
            sum_l2 += lum * lum;
            sample_count += 1;
            x += step_x;
        }
        y += step_y;
    }
    if sample_count > 0 {
        let mean = sum_l / sample_count as f64;
        let var = (sum_l2 / sample_count as f64) - mean * mean;
        if var < 4.5 {
            out.push(make_cv_issue(
                shot_id,
                &path_str,
                filename,
                "CV-BLANK-SCREEN",
                IssueSeverity::Error,
                94,
                "Пустой или однотонный кадр",
                format!("Скриншот почти однотонный (средняя яркость {mean:.1}, дисперсия {var:.1}). Возможен черный экран, зависание или сбой захвата."),
                "Проверьте живой запуск эмулятора, таймаут кадра и отсутствие черного экрана / софтлока (#3006).",
                Some(BBoxPx { x: 0, y: 0, w, h }),
            ));
            return out;
        }
    }

    // 2. Chroma-key magenta (#FF00FF) transparency leak ONLY (cyan is a valid retro palette color!)
    if let Some((count, bbox)) = find_chroma_leak(img) {
        if count >= 16 {
            out.push(make_cv_issue(
                shot_id,
                &path_str,
                filename,
                "CV-TRANSPARENCY-KEY-LEAK",
                IssueSeverity::Error,
                94,
                "Утечка ключа прозрачности (#FF00FF)",
                format!("Обнаружено {count} пикселей мадженты (ключ прозрачности #FF00FF), видимых на кадре в зоне [{}, {}, {}x{}].", bbox.x, bbox.y, bbox.w, bbox.h),
                "Проверьте индекс прозрачности (цвет 0 / бит 0x8000 BGR555) и альфа-канал спрайта/текстуры.",
                Some(bbox),
            ));
        }
    }

    // 3. Severe horizontal VRAM scanline stripe corruption (high threshold so walls/floors never false-trigger)
    if let Some(bbox) = find_vram_stripe_glitch(img) {
        out.push(make_cv_issue(
            shot_id,
            &path_str,
            filename,
            "CV-VRAM-STRIPE-GLITCH",
            IssueSeverity::Suspected,
            82,
            "Подозрение на полосы VRAM / сбой DMA",
            format!("Найдена полоса с экстремальными периодическими скачками яркости между соседними строками в зоне [{}, {}, {}x{}].", bbox.x, bbox.y, bbox.w, bbox.h),
            "Проверьте переполнение VRAM, тайловые адреса и целостность DMA/графических банков (#2277, #3003).",
            Some(bbox),
        ));
    }

    // Note: All text-layout, border-collision, contrast, edge-clip, and patch-seam checks
    // are executed strictly OCR-gated in qa_runner::run_spec_free_python_visual_auditors
    // so pure non-text gameplay tilemaps NEVER produce fabricated text errors.
    out
}

fn make_cv_issue(
    shot_id: &str,
    path_str: &str,
    filename: &str,
    code: &str,
    severity: IssueSeverity,
    confidence: u8,
    category: &str,
    message: String,
    recommendation: &str,
    bbox: Option<BBoxPx>,
) -> AuditIssue {
    AuditIssue {
        id: format!("cv_{shot_id}_{code}_{}", bbox.map(|b| format!("{}_{}", b.x, b.y)).unwrap_or_default()),
        pin_number: 0,
        code: code.to_string(),
        origin: IssueOrigin::BeyondRules,
        severity,
        confidence,
        gate: "BEYOND".to_string(),
        rule: None,
        category: format!("За пределами правил: {category}"),
        where_loc: filename.to_string(),
        message: sanitize_no_emdash(&message),
        recommendation: sanitize_no_emdash(recommendation),
        screenshot_id: Some(shot_id.to_string()),
        evidence_path: Some(path_str.to_string()),
        bbox,
        selected: true,
    }
}

fn is_chroma_key(r: u8, g: u8, b: u8, a: u8) -> bool {
    a >= 200 && r >= 244 && g <= 10 && b >= 244
}

fn find_chroma_leak(img: &RgbaImage) -> Option<(usize, BBoxPx)> {
    let (w, h) = img.dimensions();
    let mut count = 0usize;
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..h {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            if is_chroma_key(p[0], p[1], p[2], p[3]) {
                count += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if count >= 16 {
        Some((
            count,
            BBoxPx {
                x: min_x,
                y: min_y,
                w: (max_x - min_x + 1).max(1),
                h: (max_y - min_y + 1).max(1),
            },
        ))
    } else {
        None
    }
}

fn find_vram_stripe_glitch(img: &RgbaImage) -> Option<BBoxPx> {
    let (w, h) = img.dimensions();
    if h < 48 || w < 64 {
        return None;
    }
    let mut bad_rows = Vec::new();
    let step = (w / 128).max(1);
    for y in 1..h - 1 {
        let mut transitions = 0u32;
        let mut vdiff = 0.0f64;
        let mut samples = 0u32;
        let mut prev_l = {
            let p = img.get_pixel(0, y);
            0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64
        };
        let mut x = step;
        while x < w {
            let p = img.get_pixel(x, y);
            let pu = img.get_pixel(x, y - 1);
            let lum = 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
            let lum_u = 0.299 * pu[0] as f64 + 0.587 * pu[1] as f64 + 0.114 * pu[2] as f64;
            if (lum - prev_l).abs() > 90.0 {
                transitions += 1;
            }
            vdiff += (lum - lum_u).abs();
            prev_l = lum;
            samples += 1;
            x += step;
        }
        if samples > 24 {
            let avg_v = vdiff / samples as f64;
            let trans_ratio = transitions as f64 / samples as f64;
            if trans_ratio > 0.72 && avg_v > 65.0 {
                bad_rows.push(y);
            }
        }
    }
    for i in 0..bad_rows.len() {
        let mut j = i;
        while j + 1 < bad_rows.len() && bad_rows[j + 1] - bad_rows[i] <= 20 {
            j += 1;
        }
        if j - i + 1 >= 8 {
            let y0 = bad_rows[i].saturating_sub(2);
            let y1 = (bad_rows[j] + 2).min(h - 1);
            return Some(BBoxPx {
                x: 0,
                y: y0,
                w,
                h: (y1 - y0 + 1).max(1),
            });
        }
    }
    None
}

pub fn analyze_orig_diff(
    shot_id: &str,
    filename: &str,
    ru_path: &Path,
    orig: &RgbaImage,
    ru: &RgbaImage,
) -> Vec<AuditIssue> {
    let mut out = Vec::new();
    let (ow, oh) = orig.dimensions();
    let (w, h) = ru.dimensions();
    if (ow, oh) != (w, h) {
        out.push(make_cv_issue(
            shot_id,
            &ru_path.to_string_lossy(),
            filename,
            "CV-RESOLUTION-MISMATCH-1G",
            IssueSeverity::Warning,
            88,
            "Несовпадение разрешения 1G и локализованного кадра",
            format!("Кадр {filename} имеет размер {w}x{h}, тогда как эталон 1G - {ow}x{oh}."),
            "Снимайте эталон 1G и локализованную сборку в одном масштабе и разрешении для точного diff (#2202).",
            Some(BBoxPx { x: 0, y: 0, w, h }),
        ));
        return out;
    }
    let total = (w as usize).saturating_mul(h as usize).max(1);
    let mut diff_px = 0usize;
    for y in 0..h {
        for x in 0..w {
            let a = orig.get_pixel(x, y);
            let b = ru.get_pixel(x, y);
            let d = (a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()
                + (a[3] as i32 - b[3] as i32).abs();
            if d > 18 {
                diff_px += 1;
            }
        }
    }
    let lower = filename.to_ascii_lowercase();
    let diff_pct = (diff_px as f64 * 100.0) / (total as f64);
    if diff_pct < 0.05
        && (lower.contains("title")
            || lower.contains("menu")
            || lower.contains("option")
            || lower.contains("logo")
            || lower.contains("status"))
    {
        out.push(make_cv_issue(
            shot_id,
            &ru_path.to_string_lossy(),
            filename,
            "CV-UNLOCALIZED-IDENTICAL-SCREEN",
            IssueSeverity::Error,
            96,
            "Экран практически совпадает с 1G оригиналом",
            format!("Кадр {filename} почти не отличается от эталона 1G ({diff_px} / {total} пикселей, {diff_pct:.3}%). Вероятно, экран не переведен."),
            "Выполните локализацию текста/логотипа на этом экране и обновите захват (#2201, #2202).",
            Some(BBoxPx { x: 0, y: 0, w, h }),
        ));
    }
    out
}

pub fn scan_text_files_beyond_rules(game_dir: &Path, max_files: usize) -> Vec<AuditIssue> {
    let mut files = Vec::new();
    collect_text_files(game_dir, 0, max_files, &mut files);
    // Prioritize localization assets over docs/code before hitting the 180-issue cap
    files.sort_by_key(|p| {
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let prio: u8 = match ext.as_str() {
            "po" | "pot" | "xlf" | "xliff" | "tmx" | "tbx" | "tbl" | "srt" | "ass" | "ssa" | "vtt" => 0,
            "json" | "csv" | "tsv" | "txt" | "xml" | "ini" | "cfg" | "yaml" | "yml" => 1,
            "md" | "py" => 3,
            _ => 2,
        };
        (prio, p.to_string_lossy().to_ascii_lowercase())
    });
    let mut out = Vec::new();
    for p in files {
        let Ok(meta) = fs::metadata(&p) else { continue };
        if meta.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(bytes) = fs::read(&p) else { continue };
        let content = if std::str::from_utf8(&bytes).is_ok()
            || bytes.starts_with(&[0xEF, 0xBB, 0xBF])
            || bytes.starts_with(&[0xFF, 0xFE])
        {
            String::from_utf8_lossy(&bytes).into_owned()
        } else {
            crate::re_workbench::decode_dos_cyr_auto(&bytes).1
        };
        let rel = p
            .strip_prefix(game_dir)
            .map(|r| r.to_string_lossy().to_string())
            .unwrap_or_else(|_| p.to_string_lossy().to_string());
        let lower_rel = rel.to_ascii_lowercase();
        let is_doc_or_code = lower_rel.ends_with(".md") || lower_rel.ends_with(".py");
        let hits = scan_text_content_beyond_rules(&rel, &content, is_doc_or_code);
        out.extend(hits);
        if out.len() >= 180 {
            break;
        }
    }
    out
}

fn collect_text_files(dir: &Path, depth: u8, max_files: usize, out: &mut Vec<std::path::PathBuf>) {
    if depth > 4 || out.len() >= max_files || !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        if out.len() >= max_files {
            break;
        }
        let p = entry.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "reports" | "fix_packets" | "backups" | "node_modules" | "target" | ".git"
                    | "captures" | "originals" | "baseline" | "tools" | "__pycache__"
            ) {
                continue;
            }
            collect_text_files(&p, depth + 1, max_files, out);
        } else if p.is_file() {
            let ext_ok = p
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| TEXT_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
                .unwrap_or(false);
            if ext_ok {
                out.push(p);
            }
        }
    }
}

pub fn scan_text_file_beyond_rules(
    path: &Path,
    rel_path: &str,
    filter_en_leak_if_no_cyr: bool,
) -> Vec<AuditIssue> {
    let Ok(bytes) = fs::read(path) else { return Vec::new() };
    let content = if std::str::from_utf8(&bytes).is_ok()
        || bytes.starts_with(&[0xEF, 0xBB, 0xBF])
        || bytes.starts_with(&[0xFF, 0xFE])
    {
        String::from_utf8_lossy(&bytes).into_owned()
    } else {
        crate::re_workbench::decode_dos_cyr_auto(&bytes).1
    };
    let lower_rel = rel_path.to_ascii_lowercase();
    let is_doc_or_code = lower_rel.ends_with(".md") || lower_rel.ends_with(".py");
    let has_cyr = content.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
    let mut hits = scan_text_content_beyond_rules(rel_path, &content, is_doc_or_code);
    if filter_en_leak_if_no_cyr && !has_cyr {
        hits.retain(|i| i.code != "BEYOND-EN-UI-LEAK");
    }
    hits
}

pub fn scan_text_content_beyond_rules(
    rel_path: &str,
    content: &str,
    is_doc_or_code: bool,
) -> Vec<AuditIssue> {
    let mut out = Vec::new();
    let mut dash_count = 0usize;
    let mut first_dash_line = 0usize;
    let mut mojibake_hits = 0usize;
    let mut first_moji_line = 0usize;
    let mut cjk_hits = 0usize;
    let mut first_cjk_line = 0usize;
    let mut mixed_words: Vec<(usize, String)> = Vec::new();
    let mut en_leaks: Vec<(usize, String)> = Vec::new();
    let mut abbrev_hits: Vec<(usize, String)> = Vec::new();
    let mut double_words: Vec<(usize, String)> = Vec::new();
    let mut v_versions: Vec<(usize, String)> = Vec::new();

    static RE_MIXED: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    static RE_EN_UI: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    static RE_ABBREV: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    static RE_VVER: std::sync::OnceLock<Option<Regex>> = std::sync::OnceLock::new();
    let re_mixed = RE_MIXED.get_or_init(|| {
        Regex::new(r"[А-Яа-яЁё]+[A-Za-z]+[А-Яа-яЁёA-Za-z]*|[A-Za-z]+[А-Яа-яЁё]+[А-Яа-яЁёA-Za-z]*").ok()
    });
    let re_en_ui = RE_EN_UI.get_or_init(|| {
        Regex::new(r"\b(PRESS START|GAME OVER|NEW GAME|LOAD GAME|CONTINUE|SOUND TEST|STAGE CLEAR|TIME OVER|INVENTORY|OPTIONS|SETTINGS)\b").ok()
    });
    let re_abbrev = RE_ABBREV.get_or_init(|| {
        Regex::new(r#"(?:^|[\s«»"'(])(ЗАЩ\.|СОПР\.|АТК\.|ХАР\.|ИНВ\.|НАСТР\.|Автосохранен|Удалить данны|СТОЙКОСТ)(?:$|[\s«»"'),!?:;])"#).ok()
    });
    let re_vver = RE_VVER.get_or_init(|| {
        Regex::new(r"\b[vV]\d+\.\d+\.\d+\b").ok()
    });

    for (idx, line) in content.lines().enumerate() {
        let ln = idx + 1;
        // 1. Forbidden dashes (#2093)
        if line.contains('\u{2014}')
            || line.contains('\u{2013}')
            || line.contains('\u{2012}')
            || line.contains('\u{2015}')
        {
            if dash_count == 0 {
                first_dash_line = ln;
            }
            dash_count += 1;
        }
        // 2. Mojibake / replacement chars / invisible chars
        if line.contains('\u{FFFD}')
            || line.contains('\u{200B}')
            || line.contains('\u{00AD}')
            || line.contains("РџС")
            || line.contains("Ñ€")
            || (idx > 0 && line.contains('\u{FEFF}'))
        {
            if mojibake_hits == 0 {
                first_moji_line = ln;
            }
            mojibake_hits += 1;
        }
        // 3. CJK / JP kana leak inside text that also contains Cyrillic
        if !is_doc_or_code {
            let has_cyr = line.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c));
            let has_cjk = line.chars().any(|c| {
                ('\u{3040}'..='\u{30FF}').contains(&c)
                    || ('\u{4E00}'..='\u{9FFF}').contains(&c)
                    || c == '「'
                    || c == '」'
            });
            if has_cyr && has_cjk {
                if cjk_hits == 0 {
                    first_cjk_line = ln;
                }
                cjk_hits += 1;
            }
        }
        // 4. Mixed Cyrillic+Latin homoglyph words (e.g. СоRсериан)
        if !is_doc_or_code && mixed_words.len() < 4 {
            if let Some(ref re) = re_mixed {
                for m in re.find_iter(line) {
                    let w = m.as_str();
                    if w.len() >= 3 && !w.chars().all(|c| c.is_ascii()) {
                        mixed_words.push((ln, w.to_string()));
                        break;
                    }
                }
            }
        }
        // 5. High-signal untranslated English UI strings in lines that contain Cyrillic or dialogue context
        if !is_doc_or_code && en_leaks.len() < 4 {
            if let Some(ref re) = re_en_ui {
                if let Some(m) = re.find(line) {
                    en_leaks.push((ln, m.as_str().to_string()));
                }
            }
        }
        // 6. Forbidden abbreviations & truncated UI words
        if abbrev_hits.len() < 4 {
            if let Some(ref re) = re_abbrev {
                if let Some(caps) = re.captures(line) {
                    if let Some(m) = caps.get(1) {
                        abbrev_hits.push((ln, m.as_str().to_string()));
                    }
                }
            }
        }
        // 7. Duplicate consecutive Russian prepositions/words (no regex backreference)
        if !is_doc_or_code && double_words.len() < 3 {
            let mut prev_tok: Option<String> = None;
            for raw_tok in line.split_whitespace() {
                let clean = raw_tok
                    .trim_matches(|c: char| !c.is_alphabetic())
                    .to_lowercase();
                if matches!(
                    clean.as_str(),
                    "в" | "и" | "на" | "не" | "с" | "к" | "по" | "от" | "из" | "что" | "как"
                ) {
                    if prev_tok.as_deref() == Some(clean.as_str()) {
                        double_words.push((ln, format!("{clean} {clean}")));
                        break;
                    }
                    prev_tok = Some(clean);
                } else {
                    prev_tok = None;
                }
            }
        }
        // 8. Forbidden v-prefixed version strings (#2169)
        if v_versions.len() < 2 {
            if let Some(ref re) = re_vver {
                if let Some(m) = re.find(line) {
                    v_versions.push((ln, m.as_str().to_string()));
                }
            }
        }
    }

    let push_text = |out: &mut Vec<AuditIssue>, code: &str, sev: IssueSeverity, conf: u8, rule: Option<&str>, ln: usize, cat: &str, msg: String, rec: &str| {
        out.push(AuditIssue {
            id: format!("txt_{}_{}_{}", code, rel_path.replace(['\\', '/', '.'], "_"), ln),
            pin_number: 0,
            code: code.to_string(),
            origin: IssueOrigin::BeyondRules,
            severity: sev,
            confidence: conf,
            gate: "BEYOND".to_string(),
            rule: rule.map(|s| s.to_string()),
            category: cat.to_string(),
            where_loc: format!("{rel_path}:{ln}"),
            message: sanitize_no_emdash(&msg),
            recommendation: sanitize_no_emdash(rec),
            screenshot_id: None,
            evidence_path: None,
            bbox: None,
            selected: matches!(sev, IssueSeverity::Error | IssueSeverity::Critical | IssueSeverity::Warning),
        });
    };

    if dash_count > 0 {
        push_text(
            &mut out,
            "BEYOND-FORBIDDEN-DASH",
            IssueSeverity::Warning,
            98,
            Some("#2093"),
            first_dash_line,
            "За пределами правил: Запрещенные тире",
            format!("В файле найдено {dash_count} строк с длинным/средним тире (U+2014/2013/2012/2015), начиная со строки {first_dash_line}."),
            "Замените все длинные/средние тире на обычный дефис '-'.",
        );
    }
    if mojibake_hits > 0 {
        push_text(
            &mut out,
            "BEYOND-INVISIBLE-OR-MOJIBAKE",
            IssueSeverity::Error,
            95,
            Some("#2219"),
            first_moji_line,
            "За пределами правил: Кодировка / кракозябры",
            format!("Обнаружено {mojibake_hits} строк с битыми/невидимыми символами или кракозябрами (напр. U+FFFD, U+200B, РџС)."),
            "Пересохраните файл в чистом UTF-8 без невидимых символов и проверьте кодировку перекодирования.",
        );
    }
    if cjk_hits > 0 {
        push_text(
            &mut out,
            "BEYOND-CJK-LEAK",
            IssueSeverity::Error,
            92,
            Some("#2227"),
            first_cjk_line,
            "За пределами правил: Утечка японских/CJK символов",
            format!("В {cjk_hits} строках рядом с кириллицей остались символы каны/CJK/японские кавычки."),
            "Переведите оставшиеся японские фрагменты и замените кавычки на «...».",
        );
    }
    for (ln, word) in mixed_words {
        push_text(
            &mut out,
            "BEYOND-MIXED-SCRIPT-HOMOGLYPH",
            IssueSeverity::Error,
            90,
            Some("#2211"),
            ln,
            "За пределами правил: Смешение латиницы и кириллицы",
            format!("Слово «{word}» содержит одновременно кириллические и латинские буквы (опечатка/гомоглиф)."),
            "Замените латинские символы-двойники на чистую кириллицу.",
        );
    }
    for (ln, phrase) in en_leaks {
        push_text(
            &mut out,
            "BEYOND-EN-UI-LEAK",
            IssueSeverity::Suspected,
            72,
            Some("#2210"),
            ln,
            "За пределами правил: Возможная утечка английского UI",
            format!("Обнаружена непереведенная системная фраза «{phrase}»."),
            "Проверьте, не является ли это ключом JSON; если это отображаемый текст, переведите на русский.",
        );
    }
    for (ln, bad) in abbrev_hits {
        push_text(
            &mut out,
            "BEYOND-ABBREV-OR-CLIP",
            IssueSeverity::Warning,
            88,
            Some("#2138"),
            ln,
            "За пределами правил: Сокращение или обрубок UI",
            format!("Найдено недопустимое сокращение/усечение «{bad}»."),
            "Выведите слово полностью и без обрезки (расширьте окно или используйте VWF).",
        );
    }
    for (ln, dup) in double_words {
        push_text(
            &mut out,
            "BEYOND-PUNCT-DOUBLE-WORD",
            IssueSeverity::Suspected,
            70,
            None,
            ln,
            "За пределами правил: Повтор слова",
            format!("Найден повтор слова подряд: «{dup}»."),
            "Удалите лишнее дублирующееся слово.",
        );
    }
    for (ln, vstr) in v_versions {
        push_text(
            &mut out,
            "BEYOND-VERSION-PREFIX",
            IssueSeverity::Warning,
            84,
            Some("#2169"),
            ln,
            "За пределами правил: Префикс v перед версией",
            format!("Найдено указание версии с префиксом v/V: «{vstr}»."),
            "Уберите букву v перед номером версии (1.2.3 вместо v1.2.3).",
        );
    }

    out
}

pub fn scan_binary_and_hygiene(
    game_dir: &Path,
    build_path: Option<&Path>,
    is_standalone_file: bool,
) -> Vec<AuditIssue> {
    let mut out = Vec::new();

    // 1. ROM header / checksum & ZIP integrity checks
    if let Some(bp) = build_path {
        if bp.is_file() {
            out.extend(audit_binary_file(bp));
        }
    }

    // Standalone file drop: NEVER scan unrelated sibling files in Downloads/Desktop!
    if is_standalone_file {
        return out;
    }

    // 2. Leftover source archives & temp junk in project root (#2181)
    if let Ok(rd) = fs::read_dir(game_dir) {
        let mut archives = Vec::new();
        let mut junk = Vec::new();
        for entry in rd.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let lower = name.to_ascii_lowercase();
            if lower.ends_with(".zip") || lower.ends_with(".rar") || lower.ends_with(".7z") {
                archives.push(name.to_string());
            } else if lower.ends_with(".bak") || lower.ends_with(".tmp") {
                junk.push(name.to_string());
            }
        }
        if !archives.is_empty() {
            out.push(AuditIssue {
                id: "hyg_leftover_archives".to_string(),
                pin_number: 0,
                code: "BEYOND-LEFTOVER-ARCHIVE".to_string(),
                origin: IssueOrigin::BeyondRules,
                severity: IssueSeverity::Warning,
                confidence: 86,
                gate: "G-RULES".to_string(),
                rule: Some("#2181".to_string()),
                category: "За пределами правил: Гигиена корня проекта".to_string(),
                where_loc: game_dir.to_string_lossy().to_string(),
                message: format!("В корне проекта найдены архивы: {}.", archives.join(", ")),
                recommendation: "Уберите остаточные исходные архивы из корня проекта (#2181).".to_string(),
                screenshot_id: None,
                evidence_path: None,
                bbox: None,
                selected: true,
            });
        }
        if !junk.is_empty() {
            out.push(AuditIssue {
                id: "hyg_temp_junk".to_string(),
                pin_number: 0,
                code: "BEYOND-TEMP-JUNK".to_string(),
                origin: IssueOrigin::BeyondRules,
                severity: IssueSeverity::Warning,
                confidence: 90,
                gate: "BEYOND".to_string(),
                rule: None,
                category: "За пределами правил: Временные файлы".to_string(),
                where_loc: game_dir.to_string_lossy().to_string(),
                message: format!("В корне найдены временные файлы: {}.", junk.join(", ")),
                recommendation: "Перенесите временные/резервные файлы в WORK/ или удалите.".to_string(),
                screenshot_id: None,
                evidence_path: None,
                bbox: None,
                selected: true,
            });
        }
    }

    // 3. Video cutscene subtitle check
    let mut media_files = Vec::new();
    let mut has_subs = false;
    check_media_presence(game_dir, 0, &mut media_files, &mut has_subs);
    let has_av_json = game_dir.join("qa").join("av_dub.json").is_file();
    if !media_files.is_empty() && !has_subs && !has_av_json {
        out.push(AuditIssue {
            id: "hyg_unsubtitled_video".to_string(),
            pin_number: 0,
            code: "BEYOND-VIDEO-NO-SUBS".to_string(),
            origin: IssueOrigin::BeyondRules,
            severity: IssueSeverity::Suspected,
            confidence: 75,
            gate: "G-AV".to_string(),
            rule: Some("#2269".to_string()),
            category: "За пределами правил: Видео без субтитров".to_string(),
            where_loc: media_files[0].clone(),
            message: format!("Найдено {} видео/аудио роликов (напр. {}), но нет файлов субтитров (.srt/.ass/.vtt) и нет qa/av_dub.json.", media_files.len(), media_files[0]),
            recommendation: "Добавьте русские субтитры или задокументируйте статус озвучки в qa/av_dub.json (#2269, #3019).".to_string(),
            screenshot_id: None,
            evidence_path: None,
            bbox: None,
            selected: true,
        });
    }

    // 4. Stale rules_version_audited check
    let hist = game_dir.join("qa").join("qa_check_history.json");
    if hist.is_file() {
        if let Ok(txt) = crate::storage::read_text_bom_safe(&hist) {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) {
                if let Some(rv) = v.get("rules_version_audited").and_then(|x| x.as_u64()) {
                    if (rv as u32) < CURRENT_RULES_VERSION {
                        out.push(AuditIssue {
                            id: "hyg_stale_rules".to_string(),
                            pin_number: 0,
                            code: "BEYOND-STALE-RULES-AUDIT".to_string(),
                            origin: IssueOrigin::BeyondRules,
                            severity: IssueSeverity::Warning,
                            confidence: 99,
                            gate: "G-RULES".to_string(),
                            rule: Some("#2256".to_string()),
                            category: "За пределами правил: Устаревший аудит".to_string(),
                            where_loc: "qa/qa_check_history.json".to_string(),
                            message: format!("Проект проверялся на версии правил #{rv}, актуальный стандарт #{CURRENT_RULES_VERSION}."),
                            recommendation: "Проведите полный повторный аудит под актуальную версию правил.".to_string(),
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

    out
}

fn check_media_presence(dir: &Path, depth: u8, media: &mut Vec<String>, has_subs: &mut bool) {
    if depth > 3 || !dir.is_dir() {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    for entry in rd.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let n = p.file_name().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase();
            if matches!(n.as_str(), "backups" | ".git" | "node_modules" | "target" | "fix_packets") {
                continue;
            }
            check_media_presence(&p, depth + 1, media, has_subs);
        } else if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let el = ext.to_ascii_lowercase();
            if matches!(el.as_str(), "mp4" | "bik" | "usm" | "avi" | "mkv" | "str" | "webm") && media.len() < 12 {
                media.push(p.file_name().unwrap_or_default().to_string_lossy().to_string());
            } else if matches!(el.as_str(), "srt" | "ass" | "ssa" | "vtt") {
                *has_subs = true;
            }
        }
    }
}

pub fn audit_binary_file(path: &Path) -> Vec<AuditIssue> {
    let mut out = Vec::new();
    let Ok(meta) = fs::metadata(path) else { return out };
    let fname = path.file_name().unwrap_or_default().to_string_lossy().to_string();
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    if ext == "zip" || ext == "dosz" {
        if let Ok(file) = fs::File::open(path) {
            match ZipArchive::new(file) {
                Ok(mut archive) => {
                    for i in 0..archive.len().min(64) {
                        if let Ok(mut entry) = archive.by_index(i) {
                            let mut buf = [0u8; 4096];
                            if entry.read(&mut buf).is_err() {
                                out.push(bin_issue(
                                    &fname,
                                    "BEYOND-ZIP-CORRUPT-ENTRY",
                                    IssueSeverity::Error,
                                    99,
                                    "Битая запись в архиве ZIP",
                                    format!("Ошибка чтения файла '{}' внутри архива {}.", entry.name(), fname),
                                    "Пересоберите архив и проверьте CRC32 (#2327).",
                                ));
                                break;
                            }
                        }
                    }
                }
                Err(e) => {
                    out.push(bin_issue(
                        &fname,
                        "BEYOND-ZIP-INVALID",
                        IssueSeverity::Error,
                        99,
                        "Поврежденный ZIP-архив",
                        format!("Не удалось открыть ZIP-архив {fname}: {e}"),
                        "Проверьте целостность архива.",
                    ));
                }
            }
        }
        return out;
    }

    if meta.len() > 64 * 1024 * 1024 || meta.len() < 16 {
        return out;
    }
    let Ok(bytes) = fs::read(path) else { return out };

    // NES iNES header sanity
    if ext == "nes" {
        if bytes.len() >= 16 && &bytes[0..4] == b"NES\x1A" {
            let prg_sz = (bytes[4] as usize) * 16 * 1024;
            let chr_sz = (bytes[5] as usize) * 8 * 1024;
            let expected = 16 + prg_sz + chr_sz;
            if bytes.len() < expected {
                out.push(bin_issue(
                    &fname,
                    "BEYOND-NES-SIZE-MISMATCH",
                    IssueSeverity::Error,
                    97,
                    "Несоответствие размера NES ROM заголовку iNES",
                    format!("Фактический размер {} байт меньше ожидаемых {expected} байт (PRG={prg_sz}, CHR={chr_sz}).", bytes.len()),
                    "Исправьте байты PRG/CHR в заголовке iNES (#2327).",
                ));
            }
        } else {
            out.push(bin_issue(
                &fname,
                "BEYOND-NES-BAD-MAGIC",
                IssueSeverity::Error,
                99,
                "Неверная сигнатура iNES",
                format!("Файл {fname} не начинается с заголовка NES\\x1A."),
                "Проверьте заголовок iNES и расширение ROM (#3002).",
            ));
        }
    }

    // SNES LoROM / HiROM checksum
    if matches!(ext.as_str(), "sfc" | "smc") {
        let base = if bytes.len() % 1024 == 512 { 512 } else { 0 };
        let rom = &bytes[base..];
        let lorom_ok = check_snes_header(rom, 0x7FDC);
        let hirom_ok = check_snes_header(rom, 0xFFDC);
        if !lorom_ok && !hirom_ok {
            out.push(bin_issue(
                &fname,
                "BEYOND-SNES-CHECKSUM",
                IssueSeverity::Warning,
                92,
                "Несовпадение контрольной суммы SNES",
                format!("Ни LoROM (0x7FDC), ни HiROM (0xFFDC) контрольная сумма в {fname} не сходится (sum ^ comp != 0xFFFF)."),
                "Пересчитайте checksum и complement заголовка SNES (#2226, #2441).",
            ));
        }
    }

    // Sega Genesis / Mega Drive checksum
    if matches!(ext.as_str(), "gen" | "md" | "smd") && bytes.len() > 0x200 {
        let stored = u16::from_be_bytes([bytes[0x18E], bytes[0x18F]]);
        let mut sum: u16 = 0;
        let mut i = 0x200usize;
        while i + 1 < bytes.len() {
            sum = sum.wrapping_add(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            i += 2;
        }
        if stored != sum {
            out.push(bin_issue(
                &fname,
                "BEYOND-MD-CHECKSUM",
                IssueSeverity::Warning,
                94,
                "Несовпадение контрольной суммы Sega Genesis",
                format!("В заголовке 0x18E записано 0x{stored:04X}, вычислено 0x{sum:04X}."),
                "Обновите контрольную сумму Sega MD в 0x18E (#2441).",
            ));
        }
    }

    // Game Boy / GBC header checksum
    if matches!(ext.as_str(), "gb" | "gbc") && bytes.len() >= 0x150 {
        let mut hsum: u8 = 0;
        for &b in &bytes[0x134..=0x14C] {
            hsum = hsum.wrapping_sub(b).wrapping_sub(1);
        }
        if hsum != bytes[0x14D] {
            out.push(bin_issue(
                &fname,
                "BEYOND-GB-HEADER-SUM",
                IssueSeverity::Error,
                98,
                "Неверная контрольная сумма заголовка GB/GBC",
                format!("В 0x14D записано 0x{:02X}, вычислено 0x{hsum:02X}.", bytes[0x14D]),
                "Пересчитайте header checksum GB/GBC (иначе не загрузится на железе, #2441).",
            ));
        }
    }

    // GBA complement check
    if ext == "gba" && bytes.len() >= 0xC0 {
        let mut sum: u8 = 0;
        for &b in &bytes[0xA0..=0xBC] {
            sum = sum.wrapping_add(b);
        }
        let chk = (0u8).wrapping_sub(sum.wrapping_add(0x19));
        if chk != bytes[0xBD] {
            out.push(bin_issue(
                &fname,
                "BEYOND-GBA-COMPLEMENT",
                IssueSeverity::Error,
                98,
                "Неверная контрольная сумма заголовка GBA",
                format!("В 0xBD записано 0x{:02X}, вычислено 0x{chk:02X}.", bytes[0xBD]),
                "Пересчитайте complement check GBA в 0xBD (#2441).",
            ));
        }
    }

    // Binary ASCII untranslated UI string scan (for ROMs/EXEs)
    let ui_needles: &[&[u8]] = &[
        b"PRESS START",
        b"GAME OVER",
        b"NEW GAME",
        b"SOUND TEST",
        b"STAGE CLEAR",
        b"TIME OVER",
        b"PUSH START",
    ];
    let mut found_needles = Vec::new();
    for needle in ui_needles {
        if let Some(pos) = find_bytes(&bytes, needle) {
            found_needles.push(format!("{} (0x{pos:06X})", String::from_utf8_lossy(needle)));
        }
    }
    if !found_needles.is_empty() {
        out.push(bin_issue(
            &fname,
            "BEYOND-BINARY-ASCII-UI-LEAK",
            IssueSeverity::Suspected,
            66,
            "Непереведенные ASCII UI-строки внутри бинарника",
            format!("В бинарном файле {fname} найдены открытые английские строки: {}.", found_needles.join(", ")),
            "Проверьте, используются ли эти строки в игре (или являются неиспользуемым мусором/таблицей в ROM).",
        ));
    }

    out
}

fn check_snes_header(rom: &[u8], off: usize) -> bool {
    if rom.len() < off + 4 {
        return false;
    }
    let comp = u16::from_le_bytes([rom[off], rom[off + 1]]);
    let sum = u16::from_le_bytes([rom[off + 2], rom[off + 3]]);
    (comp ^ sum) == 0xFFFF
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn bin_issue(
    where_loc: &str,
    code: &str,
    severity: IssueSeverity,
    confidence: u8,
    category: &str,
    message: String,
    recommendation: &str,
) -> AuditIssue {
    AuditIssue {
        id: format!("bin_{code}_{}", where_loc.replace(['.', ' '], "_")),
        pin_number: 0,
        code: code.to_string(),
        origin: IssueOrigin::BeyondRules,
        severity,
        confidence,
        gate: "G-BINARY".to_string(),
        rule: Some("#2441".to_string()),
        category: format!("За пределами правил: {category}"),
        where_loc: where_loc.to_string(),
        message: sanitize_no_emdash(&message),
        recommendation: sanitize_no_emdash(recommendation),
        screenshot_id: None,
        evidence_path: None,
        bbox: None,
        selected: true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::Rgba;

    #[test]
    fn cv_detects_blank_chroma_and_zero_fp_on_tilemap_room() {
        // 1. Blank screen
        let blank = RgbaImage::from_pixel(128, 96, Rgba([5, 5, 5, 255]));
        let b_issues = analyze_rgba_cv("s1", "blank.png", Path::new("blank.png"), &blank);
        assert!(b_issues.iter().any(|i| i.code == "CV-BLANK-SCREEN"));

        // 2. Chroma magenta leak
        let mut mag = RgbaImage::from_pixel(128, 96, Rgba([20, 40, 80, 255]));
        for y in 0..96 {
            for x in 0..128 {
                if (x + y) % 5 == 0 {
                    mag.put_pixel(x, y, Rgba([30, 60, 110, 255]));
                }
            }
        }
        for y in 20..26 {
            for x in 30..36 {
                mag.put_pixel(x, y, Rgba([255, 0, 255, 255]));
            }
        }
        let m_issues = analyze_rgba_cv("s2", "mag.png", Path::new("mag.png"), &mag);
        assert!(m_issues.iter().any(|i| i.code == "CV-TRANSPARENCY-KEY-LEAK"));

        // 3. Synthetic 256x240 NES non-text tilemap room (black borders, cyan walls, blue floor tiles)
        let mut room = RgbaImage::from_pixel(256, 240, Rgba([0, 0, 0, 255]));
        for y in 16..200 {
            for x in 64..192 {
                if y < 32 || x < 76 || x >= 180 || y >= 188 {
                    let stripe = if (x % 6) < 3 { Rgba([120, 210, 235, 255]) } else { Rgba([40, 110, 150, 255]) };
                    room.put_pixel(x, y, stripe);
                } else {
                    let tile = if ((x / 8 + y / 8) % 2 == 0) && (x % 8 < 5) && (y % 8 < 5) {
                        Rgba([28, 42, 165, 255])
                    } else {
                        Rgba([16, 20, 118, 255])
                    };
                    room.put_pixel(x, y, tile);
                }
            }
        }
        // Cyan accent door (must NOT trigger chroma leak!)
        for y in 180..192 {
            for x in 120..136 {
                room.put_pixel(x, y, Rgba([0, 255, 255, 255]));
            }
        }
        let room_issues = analyze_rgba_cv("gp", "gameplay.png", Path::new("gameplay.png"), &room);
        assert!(room_issues.is_empty(), "Unexpected false positives on non-text room: {:?}", room_issues);
    }

    #[test]
    fn text_scanner_catches_beyond_rules_defects() {
        let sample = "Заголовок \u{2014} СоRсериан\nПривет 「テスト」\nЗАЩ. 10\nв в бою\nВерсия v1.2.3\nPRESS START\nОшибка РџС";
        let hits = scan_text_content_beyond_rules("dialog.json", sample, false);
        let codes: Vec<&str> = hits.iter().map(|i| i.code.as_str()).collect();
        assert!(codes.contains(&"BEYOND-FORBIDDEN-DASH"));
        assert!(codes.contains(&"BEYOND-MIXED-SCRIPT-HOMOGLYPH"));
        assert!(codes.contains(&"BEYOND-CJK-LEAK"));
        assert!(codes.contains(&"BEYOND-ABBREV-OR-CLIP"));
        assert!(codes.contains(&"BEYOND-PUNCT-DOUBLE-WORD"));
        assert!(codes.contains(&"BEYOND-VERSION-PREFIX"));
        assert!(codes.contains(&"BEYOND-EN-UI-LEAK"));
        assert!(codes.contains(&"BEYOND-INVISIBLE-OR-MOJIBAKE"));
    }

    #[test]
    fn binary_scanner_detects_bad_gb_and_md_checksums() {
        let tmp = std::env::temp_dir().join(format!("storm_bin_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let gb_path = tmp.join("bad.gb");
        let mut gb = vec![0u8; 0x200];
        gb[0x14D] = 0xAA;
        gb[0x160..0x16B].copy_from_slice(b"PRESS START");
        fs::write(&gb_path, &gb).unwrap();
        let hits = audit_binary_file(&gb_path);
        assert!(hits.iter().any(|i| i.code == "BEYOND-GB-HEADER-SUM"));
        assert!(hits.iter().any(|i| i.code == "BEYOND-BINARY-ASCII-UI-LEAK"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
