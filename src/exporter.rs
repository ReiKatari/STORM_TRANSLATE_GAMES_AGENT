use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Local;
use image::imageops::FilterType;
use serde::Serialize;

use crate::models::{
    path_to_file_url, sanitize_no_emdash, strip_unc_prefix, AuditIssue, AuditSession,
    IssueOrigin, ScreenshotRecord,
};
use crate::visual_annotator::render_contact_sheet;

#[derive(Debug, Clone, Serialize)]
pub struct FixPacketResult {
    pub packet_dir: String,
    pub prompt_md_path: String,
    pub packet_json_path: String,
    pub latest_prompt_path: String,
    pub contact_sheet_path: Option<String>,
    pub screenshot_paths: Vec<String>,
    pub markdown: String,
}

pub fn selected_issues<'a>(session: &'a AuditSession) -> Vec<&'a AuditIssue> {
    session.issues.iter().filter(|i| i.selected).collect()
}

pub fn selected_screenshots<'a>(session: &'a AuditSession) -> Vec<&'a ScreenshotRecord> {
    session.screenshots.iter().filter(|s| s.selected).collect()
}

pub fn build_fix_prompt_markdown(
    session: &AuditSession,
    issues: &[&AuditIssue],
    shots: &[&ScreenshotRecord],
    packet_dir: Option<&Path>,
    copied_shot_map: &[(String, PathBuf)],
    contact_sheet_override: Option<&Path>,
) -> String {
    let mut md = String::with_capacity(4096);
    md.push_str(&format!("# Задание на исправление локализации: {}\n\n", session.game_title));
    md.push_str(&format!("- **Проект**: `{}`\n", strip_unc_prefix(&session.game_dir)));
    md.push_str(&format!("- **Платформа**: `{}`\n", session.platform));
    if let Some(ref b) = session.build_path {
        md.push_str(&format!("- **Сборка**: `{}`\n", strip_unc_prefix(b)));
    }
    if let Some(ref sha) = session.build_sha256 {
        md.push_str(&format!("- **SHA-256**: `{}`\n", sha));
    }
    md.push_str(&format!(
        "- **Уровень качества**: `{}` (цель: `{}`) | **Оценка 50D**: `{:.0}/100`\n",
        session.achieved_level, session.target_level, session.overall_score
    ));
    md.push_str(&format!(
        "- **Стандарт правил**: актуальный `#{}` | в проекте: `{}`\n",
        session.rules_version_current,
        session
            .rules_version_audited
            .map(|v| format!("#{v}"))
            .unwrap_or_else(|| "не аудирован".to_string())
    ));
    if let Some(pd) = packet_dir {
        md.push_str(&format!("- **Пакет исправлений**: `{}`\n", strip_unc_prefix(&pd.to_string_lossy())));
    }
    if let Some(cs) = contact_sheet_override {
        let cs_clean = strip_unc_prefix(&cs.to_string_lossy());
        md.push_str(&format!(
            "- **Сводный коллаж ошибок**: [contact_sheet.png]({}) (`{}`)\n",
            path_to_file_url(&cs_clean),
            cs_clean
        ));
    }

    // Failed gates summary
    let failed_gates: Vec<_> = session
        .gates
        .iter()
        .filter(|g| {
            let s = g.status.to_ascii_uppercase();
            s == "FAIL" || s == "CONFIG_MISSING" || s == "INTERNAL_ERROR"
        })
        .collect();
    if !failed_gates.is_empty() {
        md.push_str("\n## Не пройденные гейты\n\n");
        md.push_str("| Гейт | Статус | Название | Инструмент |\n");
        md.push_str("|---|---|---|---|\n");
        for g in failed_gates {
            md.push_str(&format!(
                "| `{}` | `{}` | {} | `{}` |\n",
                g.id, g.status, g.name_ru, g.tool
            ));
        }
    }

    // Screenshots section
    if !shots.is_empty() {
        md.push_str("\n## Скриншоты с обнаруженными проблемами\n\n");
        md.push_str("Обязательно просмотрите все прикрепленные скриншоты перед правками:\n\n");
        for (idx, shot) in shots.iter().enumerate() {
            let ann_path = copied_shot_map
                .iter()
                .find(|(id, _)| id == &shot.id)
                .map(|(_, p)| strip_unc_prefix(&p.to_string_lossy()))
                .unwrap_or_else(|| {
                    strip_unc_prefix(
                        shot.annotated_path
                            .as_deref()
                            .unwrap_or(&shot.original_path),
                    )
                });
            let orig_clean = strip_unc_prefix(&shot.original_path);
            let linked_pins: Vec<String> = issues
                .iter()
                .filter(|i| i.screenshot_id.as_deref() == Some(shot.id.as_str()))
                .map(|i| format!("#{}", i.pin_number.max(1)))
                .collect();
            let pins_txt = if linked_pins.is_empty() {
                "общий осмотр".to_string()
            } else {
                linked_pins.join(", ")
            };
            md.push_str(&format!(
                "{}. **{}** (`{}x{}`, метки: {}) - [размеченный]({}) | [оригинал]({})\n   - Путь: `{}`\n",
                idx + 1,
                shot.filename,
                shot.width,
                shot.height,
                pins_txt,
                path_to_file_url(&ann_path),
                path_to_file_url(&orig_clean),
                ann_path
            ));
            if let Some(ref note) = shot.user_note {
                if !note.trim().is_empty() {
                    md.push_str(&format!("   - Комментарий: {}\n", note.trim()));
                }
            }
        }
    }

    // Group issues
    let rule_issues: Vec<_> = issues
        .iter()
        .filter(|i| i.origin == IssueOrigin::Rule)
        .collect();
    let beyond_issues: Vec<_> = issues
        .iter()
        .filter(|i| i.origin == IssueOrigin::BeyondRules)
        .collect();
    let manual_issues: Vec<_> = issues
        .iter()
        .filter(|i| i.origin == IssueOrigin::Manual)
        .collect();

    if !rule_issues.is_empty() {
        md.push_str(&format!(
            "\n## Проблемы по правилам STORM ({})\n\n",
            rule_issues.len()
        ));
        for i in rule_issues {
            append_issue_md(&mut md, i);
        }
    }
    if !beyond_issues.is_empty() {
        md.push_str(&format!(
            "\n## Находки за пределами правил (CV / эвристика, {})\n\n",
            beyond_issues.len()
        ));
        for i in beyond_issues {
            append_issue_md(&mut md, i);
        }
    }
    if !manual_issues.is_empty() {
        md.push_str(&format!(
            "\n## Ручные пометки пользователя ({})\n\n",
            manual_issues.len()
        ));
        for i in manual_issues {
            append_issue_md(&mut md, i);
        }
    }

    md.push_str("\n## План исправления и верификации\n\n");
    md.push_str("1. Изучите все указанные выше размеченные скриншоты и оригиналы.\n");
    md.push_str(&format!(
        "2. Исправьте первопричины каждого пункта с соблюдением всех правил STORM (`#1-#{}`, палитры 1G, выравнивание <= 1px, без сокращений, только дефис `-`).\n",
        crate::models::CURRENT_RULES_VERSION
    ));
    md.push_str("3. Для каждого исправленного дефекта добавьте регрессионный тест или запись в `qa/regression_cases.json`.\n");
    let tools_dir_clean = crate::models::detect_default_tools_dir();
    let gate_py = format!(r"{}\storm_dual_quality_gate.py", tools_dir_clean.trim_end_matches('\\'));
    md.push_str(&format!(
        "4. Перепрогоните проверку в тихом фоне:\n```powershell\n$env:PYTHONUTF8=1; python \"{}\" --game \"{}\" --level {} --all-files --scorecard --silent-bg\n```\n",
        gate_py,
        strip_unc_prefix(&session.game_dir),
        session.target_level
    ));

    sanitize_no_emdash(&md)
}

fn append_issue_md(md: &mut String, i: &AuditIssue) {
    let rule_tag = i
        .rule
        .as_deref()
        .map(|r| format!(" [{r}]"))
        .unwrap_or_default();
    let bbox_tag = i
        .bbox
        .map(|b| format!(" | bbox: `[{}, {}, {}x{}]`", b.x, b.y, b.w, b.h))
        .unwrap_or_default();
    md.push_str(&format!(
        "- **[#{}] [{}] [{}]{}** `{}` ({}%)\n  - Где: `{}`{}\n  - Проблема: {}\n  - Как исправить: {}\n",
        i.pin_number.max(1),
        i.severity.label_ru(),
        i.gate,
        rule_tag,
        i.code,
        i.confidence,
        i.where_loc,
        bbox_tag,
        i.message,
        i.recommendation
    ));
}

pub fn build_html_bundle(
    session: &AuditSession,
    markdown: &str,
    shots: &[&ScreenshotRecord],
) -> String {
    let mut body = String::with_capacity(4096);
    body.push_str(&format!(
        "<div style=\"font-family:'Segoe UI',Inter,sans-serif;color:#111827;line-height:1.45\">"
    ));
    body.push_str(&format!(
        "<h2>STORM QA: {} ({} | {:.0}/100)</h2>",
        html_escape(&session.game_title),
        html_escape(&session.achieved_level),
        session.overall_score
    ));
    body.push_str(&format!(
        "<pre style=\"white-space:pre-wrap;font-family:Consolas,monospace;font-size:12px;background:#f3f4f6;padding:12px;border-radius:8px\">{}</pre>",
        html_escape(markdown)
    ));
    if !shots.is_empty() {
        body.push_str("<h3>Скриншоты с ошибками</h3>");
        for shot in shots.iter().take(12) {
            let src_path = shot
                .annotated_path
                .as_deref()
                .unwrap_or(&shot.original_path);
            if let Some(data_uri) = make_resized_png_data_uri(Path::new(src_path), 960) {
                body.push_str(&format!(
                    "<div style=\"margin:12px 0\"><div><b>{}</b> (ошибок: {}, предупреждений: {})</div><img src=\"{}\" style=\"max-width:100%;border:1px solid #8b5cf6;border-radius:6px\"/></div>",
                    html_escape(&shot.filename),
                    shot.error_count,
                    shot.warning_count + shot.suspected_count,
                    data_uri
                ));
            }
        }
    }
    body.push_str("</div>");
    body
}

fn make_resized_png_data_uri(path: &Path, max_width: u32) -> Option<String> {
    let img = image::open(path).ok()?;
    let scaled = if img.width() > max_width {
        let ratio = max_width as f32 / img.width() as f32;
        let nh = ((img.height() as f32 * ratio).round() as u32).max(1);
        img.resize_exact(max_width, nh, FilterType::Triangle)
    } else {
        img
    };
    let mut buf = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut buf);
    scaled.write_to(&mut cursor, image::ImageFormat::Png).ok()?;
    Some(format!("data:image/png;base64,{}", B64.encode(&buf)))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn format_cf_html(html_fragment: &str) -> Vec<u8> {
    let header_template = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let prefix = "<!DOCTYPE html><html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let start_html = header_template.len();
    let start_frag = start_html + prefix.len();
    let end_frag = start_frag + html_fragment.len();
    let end_html = end_frag + suffix.len();
    let header = format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_frag:010}\r\nEndFragment:{end_frag:010}\r\n"
    );
    debug_assert_eq!(header.len(), header_template.len());
    let mut out = Vec::with_capacity(end_html + 1);
    out.extend_from_slice(header.as_bytes());
    out.extend_from_slice(prefix.as_bytes());
    out.extend_from_slice(html_fragment.as_bytes());
    out.extend_from_slice(suffix.as_bytes());
    out.push(0);
    out
}

pub fn build_hdrop_bytes(paths: &[PathBuf]) -> Vec<u8> {
    // DROPFILES struct (20 bytes): pFiles(u32=20), pt.x(i32=0), pt.y(i32=0), fNC(u32=0), fWide(u32=1)
    let mut bytes = Vec::with_capacity(20 + paths.len() * 128);
    bytes.extend_from_slice(&20u32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0i32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&1u32.to_le_bytes());
    for p in paths {
        let clean = strip_unc_prefix(&p.to_string_lossy());
        if clean.is_empty() {
            continue;
        }
        for u in clean.encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        bytes.extend_from_slice(&0u16.to_le_bytes());
    }
    bytes.extend_from_slice(&0u16.to_le_bytes()); // double-null terminator
    bytes
}

pub fn build_dib_bytes(png_path: &Path) -> Result<Vec<u8>, String> {
    let img = image::open(png_path).map_err(|e| e.to_string())?.to_rgba8();
    let (w, h) = img.dimensions();
    let stride = (w * 4) as usize;
    let img_bytes = stride * h as usize;
    let mut out = Vec::with_capacity(40 + img_bytes);
    // BITMAPINFOHEADER (40 bytes)
    out.extend_from_slice(&40u32.to_le_bytes()); // biSize
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes()); // positive = bottom-up
    out.extend_from_slice(&1u16.to_le_bytes()); // biPlanes
    out.extend_from_slice(&32u16.to_le_bytes()); // biBitCount
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(img_bytes as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..h).rev() {
        for x in 0..w {
            let p = img.get_pixel(x, y);
            out.push(p[2]); // B
            out.push(p[1]); // G
            out.push(p[0]); // R
            out.push(p[3]); // A
        }
    }
    Ok(out)
}

#[cfg(target_os = "windows")]
unsafe fn set_clip_format(format: u32, data: &[u8]) -> Result<(), String> {
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::SetClipboardData;
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
    };
    if data.is_empty() {
        return Ok(());
    }
    let hmem = GlobalAlloc(GMEM_MOVEABLE, data.len());
    if hmem.is_null() {
        return Err("GlobalAlloc failed".to_string());
    }
    let locked = GlobalLock(hmem) as *mut u8;
    if locked.is_null() {
        GlobalFree(hmem);
        return Err("GlobalLock failed".to_string());
    }
    std::ptr::copy_nonoverlapping(data.as_ptr(), locked, data.len());
    GlobalUnlock(hmem);
    let res = SetClipboardData(format, hmem);
    if res.is_null() {
        GlobalFree(hmem);
        return Err(format!("SetClipboardData({format}) failed"));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn with_clipboard<F: FnOnce() -> Result<(), String>>(f: F) -> Result<(), String> {
    use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
    unsafe {
        let owner = GetActiveWindow();
        let mut opened = false;
        for attempt in 0..5 {
            if OpenClipboard(owner) != 0 || OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20 * (attempt + 1)));
        }
        if !opened {
            return Err("Не удалось открыть буфер обмена Windows (занят другим процессом)".to_string());
        }
        if EmptyClipboard() == 0 {
            CloseClipboard();
            return Err("Не удалось очистить буфер обмена Windows".to_string());
        }
        let res = f();
        CloseClipboard();
        res
    }
}

#[cfg(target_os = "windows")]
fn utf16_null_bytes(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity((s.len() + 1) * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_le_bytes());
    }
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

#[cfg(target_os = "windows")]
fn register_clip_format(name: &str) -> u32 {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::DataExchange::RegisterClipboardFormatW;
    let wide: Vec<u16> = OsStr::new(name).encode_wide().chain(std::iter::once(0)).collect();
    unsafe { RegisterClipboardFormatW(wide.as_ptr()) }
}

pub fn copy_text_only(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        const CF_UNICODETEXT: u32 = 13;
        let data = utf16_null_bytes(&sanitize_no_emdash(text));
        with_clipboard(|| unsafe { set_clip_format(CF_UNICODETEXT, &data) })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Ok(())
    }
}

pub fn copy_files_hdrop(paths: &[PathBuf]) -> Result<(), String> {
    let existing: Vec<PathBuf> = paths.iter().filter(|p| p.is_file()).cloned().collect();
    if existing.is_empty() {
        return Err("Нет файлов скриншотов для копирования".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        const CF_HDROP: u32 = 15;
        let data = build_hdrop_bytes(&existing);
        with_clipboard(|| unsafe { set_clip_format(CF_HDROP, &data) })
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(())
    }
}

pub fn copy_image_dib_and_png(png_path: &Path) -> Result<(), String> {
    if !png_path.is_file() {
        return Err(format!("Файл не найден: {}", png_path.display()));
    }
    let dib = build_dib_bytes(png_path)?;
    let raw_png = fs::read(png_path).map_err(|e| e.to_string())?;
    #[cfg(target_os = "windows")]
    {
        const CF_DIB: u32 = 8;
        const CF_HDROP: u32 = 15;
        let fmt_png = register_clip_format("PNG");
        let hdrop = build_hdrop_bytes(&[png_path.to_path_buf()]);
        with_clipboard(|| unsafe {
            set_clip_format(CF_DIB, &dib)?;
            if fmt_png != 0 {
                let _ = set_clip_format(fmt_png, &raw_png);
            }
            let _ = set_clip_format(CF_HDROP, &hdrop);
            Ok(())
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (dib, raw_png);
        Ok(())
    }
}

pub fn copy_rich_bundle(
    markdown: &str,
    html_fragment: &str,
    screenshot_paths: &[PathBuf],
) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        const CF_UNICODETEXT: u32 = 13;
        const CF_HDROP: u32 = 15;
        let fmt_html = register_clip_format("HTML Format");
        let txt_bytes = utf16_null_bytes(&sanitize_no_emdash(markdown));
        let html_bytes = format_cf_html(html_fragment);
        let existing: Vec<PathBuf> = screenshot_paths
            .iter()
            .filter(|p| p.is_file())
            .cloned()
            .collect();
        let hdrop_bytes = if !existing.is_empty() {
            Some(build_hdrop_bytes(&existing))
        } else {
            None
        };
        with_clipboard(|| unsafe {
            set_clip_format(CF_UNICODETEXT, &txt_bytes)?;
            if fmt_html != 0 {
                set_clip_format(fmt_html, &html_bytes)?;
            }
            if let Some(hd) = hdrop_bytes {
                set_clip_format(CF_HDROP, &hd)?;
            }
            Ok(())
        })
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (markdown, html_fragment, screenshot_paths);
        Ok(())
    }
}

pub fn save_fix_packet_to_project(
    session: &AuditSession,
    issues: &[&AuditIssue],
    shots: &[&ScreenshotRecord],
) -> Result<FixPacketResult, String> {
    let ts = Local::now().format("%Y%m%d_%H%M%S").to_string();
    let base_dir = PathBuf::from(&session.game_dir);
    let qa_dir = base_dir.join("qa");
    let packet_dir = qa_dir.join("fix_packets").join(&ts);
    let shots_dir = packet_dir.join("screenshots");
    fs::create_dir_all(&shots_dir).map_err(|e| format!("Не удалось создать папку пакета: {e}"))?;

    let mut copied_map: Vec<(String, PathBuf)> = Vec::new();
    let mut sheet_inputs: Vec<(PathBuf, String, usize)> = Vec::new();
    let mut all_paths: Vec<PathBuf> = Vec::new();

    for (idx, shot) in shots.iter().enumerate() {
        let src_ann = PathBuf::from(shot.annotated_path.as_deref().unwrap_or(&shot.original_path));
        let clean_name: String = shot
            .filename
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '.' || c == '_' || c == '-' { c } else { '_' })
            .collect();
        let dest_ann = shots_dir.join(format!("{:02}_annotated_{clean_name}", idx + 1));
        if src_ann.is_file() {
            fs::copy(&src_ann, &dest_ann).map_err(|e| e.to_string())?;
            sheet_inputs.push((dest_ann.clone(), shot.filename.clone(), shot.error_count));
            all_paths.push(dest_ann.clone());
            copied_map.push((shot.id.clone(), dest_ann));
        }
        let src_orig = PathBuf::from(&shot.original_path);
        if src_orig.is_file() {
            let dest_orig = shots_dir.join(format!("{:02}_orig_{clean_name}", idx + 1));
            let _ = fs::copy(&src_orig, &dest_orig);
        }
    }

    let contact_sheet_path = if !sheet_inputs.is_empty() {
        let cs_out = packet_dir.join("contact_sheet.png");
        render_contact_sheet(
            &session.game_title,
            &session.achieved_level,
            session.overall_score,
            &sheet_inputs,
            &cs_out,
        )
        .ok()
    } else {
        None
    };

    let markdown = build_fix_prompt_markdown(
        session,
        issues,
        shots,
        Some(&packet_dir),
        &copied_map,
        contact_sheet_path.as_deref(),
    );
    let prompt_md_path = packet_dir.join("FIX_PROMPT.md");
    fs::write(&prompt_md_path, markdown.as_bytes()).map_err(|e| e.to_string())?;

    let latest_prompt_path = qa_dir.join("LATEST_FIX_PROMPT.md");
    fs::write(&latest_prompt_path, markdown.as_bytes()).map_err(|e| e.to_string())?;

    let packet_json = serde_json::json!({
        "schema": "storm.fix_packet/1",
        "generated_at": Local::now().to_rfc3339(),
        "game_title": session.game_title,
        "game_dir": strip_unc_prefix(&session.game_dir),
        "platform": session.platform,
        "build_path": session.build_path,
        "build_sha256": session.build_sha256,
        "target_level": session.target_level,
        "achieved_level": session.achieved_level,
        "overall_score": session.overall_score,
        "rules_version_current": session.rules_version_current,
        "rules_version_audited": session.rules_version_audited,
        "issues": issues,
        "screenshots": shots,
        "contact_sheet": contact_sheet_path.as_ref().map(|p| strip_unc_prefix(&p.to_string_lossy())),
        "prompt_md": strip_unc_prefix(&prompt_md_path.to_string_lossy()),
    });
    let packet_json_path = packet_dir.join("FIX_PACKET.json");
    let json_bytes = serde_json::to_string_pretty(&packet_json).map_err(|e| e.to_string())?;
    fs::write(&packet_json_path, sanitize_no_emdash(&json_bytes).as_bytes())
        .map_err(|e| e.to_string())?;

    // Copy rich bundle immediately for convenience
    let mut clip_files = all_paths.clone();
    if let Some(ref cs) = contact_sheet_path {
        clip_files.insert(0, cs.clone());
    }
    let html = build_html_bundle(session, &markdown, shots);
    let _ = copy_rich_bundle(&markdown, &html, &clip_files);

    Ok(FixPacketResult {
        packet_dir: strip_unc_prefix(&packet_dir.to_string_lossy()),
        prompt_md_path: strip_unc_prefix(&prompt_md_path.to_string_lossy()),
        packet_json_path: strip_unc_prefix(&packet_json_path.to_string_lossy()),
        latest_prompt_path: strip_unc_prefix(&latest_prompt_path.to_string_lossy()),
        contact_sheet_path: contact_sheet_path.map(|p| strip_unc_prefix(&p.to_string_lossy())),
        screenshot_paths: all_paths
            .into_iter()
            .map(|p| strip_unc_prefix(&p.to_string_lossy()))
            .collect(),
        markdown,
    })
}

pub fn dispatch_to_antigravity(
    agy_exe: &str,
    game_dir: &str,
    packet: &FixPacketResult,
) -> Result<String, String> {
    let exe_ok = Path::new(agy_exe).is_file() || agy_exe.eq_ignore_ascii_case("agy");
    if !exe_ok {
        let _ = open::that(&packet.packet_dir);
        return Err("agy.exe не найден. Пакет сохранен и скопирован в буфер обмена, папка открыта.".to_string());
    }
    let short_prompt = format!(
        "Прочитай файл {} и просмотри все размеченные скриншоты в {}\\screenshots. Исправь все найденные ошибки локализации по правилам STORM (#1-#{}) и перепрогони storm_dual_quality_gate.py.",
        packet.prompt_md_path,
        packet.packet_dir,
        crate::models::CURRENT_RULES_VERSION
    );
    let clean_dir = strip_unc_prefix(game_dir);
    if !Path::new(&clean_dir).is_dir() {
        return Err(format!("Каталог проекта не найден: {clean_dir}"));
    }
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new(agy_exe);
        cmd.current_dir(&clean_dir)
            .args(["--add-dir", &clean_dir, "-i", &short_prompt]);
        crate::qa_runner::configure_silent_std_command(&mut cmd);
        let _ = cmd.spawn().map_err(|e| format!("Не удалось запустить agy: {e}"))?;
        Ok(format!("Запущена фоновая сессия Antigravity в {clean_dir}"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(short_prompt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{BBoxPx, IssueSeverity, CURRENT_RULES_VERSION};
    use image::{Rgba, RgbaImage};

    #[test]
    fn cf_html_offsets_are_exact() {
        let frag = "<b>Привет</b>";
        let bytes = format_cf_html(frag);
        let text = String::from_utf8(bytes[..bytes.len() - 1].to_vec()).unwrap();
        let sh: usize = text.lines().find(|l| l.starts_with("StartHTML:")).unwrap()[10..].parse().unwrap();
        let eh: usize = text.lines().find(|l| l.starts_with("EndHTML:")).unwrap()[8..].parse().unwrap();
        let sf: usize = text.lines().find(|l| l.starts_with("StartFragment:")).unwrap()[14..].parse().unwrap();
        let ef: usize = text.lines().find(|l| l.starts_with("EndFragment:")).unwrap()[12..].parse().unwrap();
        assert_eq!(&text.as_bytes()[sf..ef], frag.as_bytes());
        assert_eq!(eh, text.len());
        assert!(sh < sf);
    }

    #[test]
    fn hdrop_and_dib_formats_are_valid() {
        let hdrop = build_hdrop_bytes(&[PathBuf::from(r"\\?\F:\Test\a.png")]);
        assert_eq!(u32::from_le_bytes([hdrop[0], hdrop[1], hdrop[2], hdrop[3]]), 20);
        assert_eq!(u32::from_le_bytes([hdrop[16], hdrop[17], hdrop[18], hdrop[19]]), 1);
        assert!(hdrop.ends_with(&[0, 0, 0, 0]));

        let tmp = std::env::temp_dir().join(format!("storm_dib_test_{}.png", std::process::id()));
        RgbaImage::from_pixel(4, 3, Rgba([10, 20, 30, 255])).save(&tmp).unwrap();
        let dib = build_dib_bytes(&tmp).unwrap();
        assert_eq!(dib.len(), 40 + 4 * 3 * 4);
        assert_eq!(u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]), 40);
        // Bottom-left pixel BGRA
        assert_eq!(&dib[40..44], &[30, 20, 10, 255]);
        let _ = fs::remove_file(&tmp);
    }

    #[test]
    fn fix_packet_saves_prompt_json_and_screenshots() {
        let tmp = std::env::temp_dir().join(format!("storm_pkt_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();
        let shot_path = tmp.join("screen.png");
        RgbaImage::from_pixel(64, 48, Rgba([20, 20, 40, 255])).save(&shot_path).unwrap();

        let session = AuditSession {
            session_id: "s1".to_string(),
            dropped_input: vec![tmp.to_string_lossy().to_string()],
            game_dir: tmp.to_string_lossy().to_string(),
            game_title: "Demo Game".to_string(),
            platform: "SNES".to_string(),
            is_standalone_file: false,
            is_screenshot_only: false,
            build_path: None,
            build_sha256: None,
            target_level: "Q10".to_string(),
            achieved_level: "Q2".to_string(),
            rules_version_current: CURRENT_RULES_VERSION,
            rules_version_audited: Some(3052),
            overall_score: 74.0,
            gates: Vec::new(),
            dimensions: Vec::new(),
            issues: vec![AuditIssue {
                id: "i1".to_string(),
                pin_number: 1,
                code: "TEST_ERR".to_string(),
                origin: IssueOrigin::Rule,
                severity: IssueSeverity::Error,
                confidence: 99,
                gate: "G-LAYOUT".to_string(),
                rule: Some("#2245".to_string()),
                category: "Layout".to_string(),
                where_loc: "screen.png".to_string(),
                message: "Обрезка строки\u{2014}тест".to_string(),
                recommendation: "Поправить".to_string(),
                screenshot_id: Some("shot_001".to_string()),
                evidence_path: Some(shot_path.to_string_lossy().to_string()),
                bbox: Some(BBoxPx { x: 4, y: 4, w: 30, h: 12 }),
                selected: true,
            }],
            screenshots: vec![ScreenshotRecord {
                id: "shot_001".to_string(),
                filename: "screen.png".to_string(),
                source_kind: "capture".to_string(),
                original_path: shot_path.to_string_lossy().to_string(),
                annotated_path: Some(shot_path.to_string_lossy().to_string()),
                orig_ref_path: None,
                diff_path: None,
                original_url: None,
                annotated_url: None,
                orig_ref_url: None,
                diff_url: None,
                width: 64,
                height: 48,
                issue_ids: vec!["i1".to_string()],
                error_count: 1,
                warning_count: 0,
                suspected_count: 0,
                selected: true,
                user_note: Some("Проверить рамку".to_string()),
            }],
            contact_sheet_path: None,
            contact_sheet_url: None,
            started_at: "".to_string(),
            finished_at: None,
            duration_ms: 0,
            is_running: false,
            progress_pct: 100,
            progress_stage: "Done".to_string(),
            logs: Vec::new(),
            last_fix_packet_dir: None,
            last_fix_prompt_path: None,
            batch_queue: Vec::new(),
            dossier: None,
            summary_error_count: 1,
            summary_warning_count: 0,
            summary_beyond_count: 0,
            summary_manual_count: 0,
            summary_gates_pass: 0,
            summary_gates_fail: 0,
            summary_gates_na: 0,
            coverage: Default::default(),
        };

        let iss = selected_issues(&session);
        let sh = selected_screenshots(&session);
        let pkt = save_fix_packet_to_project(&session, &iss, &sh).unwrap();
        assert!(Path::new(&pkt.prompt_md_path).is_file());
        assert!(Path::new(&pkt.packet_json_path).is_file());
        assert!(Path::new(&pkt.latest_prompt_path).is_file());
        assert!(!pkt.markdown.contains('\u{2014}'));
        assert!(!pkt.markdown.contains('\u{2013}'));
        assert!(pkt.markdown.contains("Проверить рамку"));
        let _ = fs::remove_dir_all(&tmp);
    }
}
