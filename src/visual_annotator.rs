use std::fs;
use std::path::{Path, PathBuf};

use image::{imageops::FilterType, Rgba, RgbaImage};

use crate::models::{AuditIssue, IssueOrigin, IssueSeverity};

fn glyph_5x7(ch: char) -> [u8; 7] {
    let up = ch.to_uppercase().next().unwrap_or(ch);
    match up {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
        '#' => [0b01010, 0b11111, 0b01010, 0b01010, 0b11111, 0b01010, 0b00000],
        '!' => [0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00000, 0b00100],
        '?' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100],
        '-' => [0b00000, 0b00000, 0b00000, 0b11111, 0b00000, 0b00000, 0b00000],
        '+' => [0b00000, 0b00100, 0b00100, 0b11111, 0b00100, 0b00100, 0b00000],
        ':' => [0b00000, 0b00100, 0b00000, 0b00000, 0b00000, 0b00100, 0b00000],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '/' => [0b00001, 0b00010, 0b00010, 0b00100, 0b01000, 0b01000, 0b10000],
        '%' => [0b11001, 0b11010, 0b00010, 0b00100, 0b01000, 0b01011, 0b10011],
        'A' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'F' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
        'G' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'H' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'I' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'K' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'L' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'M' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'N' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'Q' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
        'R' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'S' => [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
        'T' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'V' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
        'W' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'X' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        'Z' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
        '_' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b11111],
        'А' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'Б' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b11110],
        'В' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'Г' => [0b11111, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000],
        'Д' => [0b00110, 0b01010, 0b01010, 0b01010, 0b01010, 0b11111, 0b10001],
        'Е' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'Ё' => [0b01010, 0b11111, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'Ж' => [0b10101, 0b10101, 0b01110, 0b00100, 0b01110, 0b10101, 0b10101],
        'З' => [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
        'И' => [0b10001, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b10001],
        'Й' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b10001],
        'К' => [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
        'Л' => [0b00111, 0b01001, 0b01001, 0b01001, 0b01001, 0b01001, 0b10001],
        'М' => [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
        'Н' => [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'О' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'П' => [0b11111, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001],
        'Р' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'С' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'Т' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'У' => [0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b10001, 0b01110],
        'Ф' => [0b00100, 0b01110, 0b10101, 0b10101, 0b01110, 0b00100, 0b00100],
        'Х' => [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
        'Ц' => [0b10010, 0b10010, 0b10010, 0b10010, 0b10010, 0b11111, 0b00001],
        'Ч' => [0b10001, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b00001],
        'Ш' => [0b10101, 0b10101, 0b10101, 0b10101, 0b10101, 0b10101, 0b11111],
        'Щ' => [0b10101, 0b10101, 0b10101, 0b10101, 0b10101, 0b11111, 0b00001],
        'Ъ' => [0b11000, 0b01000, 0b01000, 0b01110, 0b01001, 0b01001, 0b01110],
        'Ы' => [0b10001, 0b10001, 0b10001, 0b11101, 0b10011, 0b10011, 0b11101],
        'Ь' => [0b10000, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b11110],
        'Э' => [0b01110, 0b10001, 0b00001, 0b00111, 0b00001, 0b10001, 0b01110],
        'Ю' => [0b10010, 0b10101, 0b10101, 0b11101, 0b10101, 0b10101, 0b10010],
        'Я' => [0b01111, 0b10001, 0b10001, 0b01111, 0b00101, 0b01001, 0b10001],
        _ => [0; 7],
    }
}

fn blend_px(img: &mut RgbaImage, x: i32, y: i32, col: Rgba<u8>) {
    if x < 0 || y < 0 {
        return;
    }
    let (ux, uy) = (x as u32, y as u32);
    if ux >= img.width() || uy >= img.height() {
        return;
    }
    let dst = img.get_pixel(ux, uy);
    let a = col[3] as f32 / 255.0;
    let inv = 1.0 - a;
    let r = (col[0] as f32 * a + dst[0] as f32 * inv).clamp(0.0, 255.0) as u8;
    let g = (col[1] as f32 * a + dst[1] as f32 * inv).clamp(0.0, 255.0) as u8;
    let b = (col[2] as f32 * a + dst[2] as f32 * inv).clamp(0.0, 255.0) as u8;
    img.put_pixel(ux, uy, Rgba([r, g, b, 255]));
}

fn fill_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, col: Rgba<u8>) {
    for dy in 0..h {
        for dx in 0..w {
            blend_px(img, x + dx, y + dy, col);
        }
    }
}

fn stroke_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, thickness: i32, col: Rgba<u8>) {
    if w <= 0 || h <= 0 {
        return;
    }
    for t in 0..thickness {
        let xx = x + t;
        let yy = y + t;
        let ww = (w - t * 2).max(1);
        let hh = (h - t * 2).max(1);
        for dx in 0..ww {
            blend_px(img, xx + dx, yy, col);
            blend_px(img, xx + dx, yy + hh - 1, col);
        }
        for dy in 0..hh {
            blend_px(img, xx, yy + dy, col);
            blend_px(img, xx + ww - 1, yy + dy, col);
        }
    }
}

fn draw_text(img: &mut RgbaImage, x: i32, y: i32, text: &str, scale: i32, col: Rgba<u8>) {
    let mut cx = x;
    for ch in text.chars() {
        let bmp = glyph_5x7(ch);
        for (ry, row) in bmp.iter().enumerate() {
            for rx in 0..5 {
                if (row >> (4 - rx)) & 1 == 1 {
                    fill_rect(
                        img,
                        cx + rx * scale,
                        y + ry as i32 * scale,
                        scale,
                        scale,
                        col,
                    );
                }
            }
        }
        cx += 6 * scale;
    }
}

fn draw_badge(img: &mut RgbaImage, x: i32, y: i32, label: &str, bg: Rgba<u8>, scale: i32) {
    let pad_x = 4 * scale;
    let pad_y = 2 * scale;
    let tw = (label.chars().count() as i32) * 6 * scale;
    let th = 7 * scale;
    let bw = tw + pad_x * 2;
    let bh = th + pad_y * 2;
    let bx = x.clamp(0, (img.width() as i32 - bw).max(0));
    let by = y.clamp(0, (img.height() as i32 - bh).max(0));

    // Dark drop shadow + solid badge + crisp white rim
    fill_rect(img, bx + 1, by + 1, bw, bh, Rgba([10, 8, 18, 210]));
    fill_rect(img, bx, by, bw, bh, bg);
    stroke_rect(img, bx, by, bw, bh, 1, Rgba([255, 255, 255, 220]));
    draw_text(img, bx + pad_x, by + pad_y, label, scale, Rgba([255, 255, 255, 255]));
}

pub fn issue_color(issue: &AuditIssue) -> Rgba<u8> {
    if issue.origin == IssueOrigin::Manual {
        return Rgba([168, 85, 247, 245]); // purple
    }
    if issue.origin == IssueOrigin::BeyondRules
        && matches!(issue.severity, IssueSeverity::Suspected | IssueSeverity::Warning)
    {
        return Rgba([56, 189, 248, 245]); // cyan
    }
    match issue.severity {
        IssueSeverity::Critical | IssueSeverity::Error => Rgba([239, 68, 68, 245]),
        IssueSeverity::Warning => Rgba([245, 158, 11, 245]),
        IssueSeverity::Suspected => Rgba([56, 189, 248, 245]),
    }
}

pub fn render_annotated_screenshot(
    orig_path: &Path,
    out_path: &Path,
    issues: &[&AuditIssue],
) -> Result<(u32, u32), String> {
    let dyn_img = image::open(orig_path)
        .map_err(|e| format!("Failed to open image {}: {e}", orig_path.display()))?;
    let mut canvas = dyn_img.to_rgba8();
    let (w, h) = canvas.dimensions();
    let scale = if w >= 900 { 2 } else { 1 };
    let border_t = if w >= 900 { 3 } else { 2 };

    let mut unboxed_labels = Vec::new();
    for issue in issues {
        let col = issue_color(issue);
        let label = format!("#{}", issue.pin_number.max(1));
        if let Some(b) = issue.bbox {
            let bx = b.x.min(w.saturating_sub(1)) as i32;
            let by = b.y.min(h.saturating_sub(1)) as i32;
            let bw = b.w.max(6).min(w.saturating_sub(b.x)) as i32;
            let bh = b.h.max(6).min(h.saturating_sub(b.y)) as i32;

            // Translucent tint + dark outer halo + neon border
            let tint = Rgba([col[0], col[1], col[2], 36]);
            fill_rect(&mut canvas, bx, by, bw, bh, tint);
            stroke_rect(&mut canvas, bx - 1, by - 1, bw + 2, bh + 2, 1, Rgba([10, 8, 18, 210]));
            stroke_rect(&mut canvas, bx, by, bw, bh, border_t, col);

            let badge_y = if by >= 14 * scale { by - 12 * scale } else { by + 2 };
            draw_badge(&mut canvas, bx, badge_y, &label, col, scale);
        } else {
            unboxed_labels.push((label, col));
        }
    }

    if !unboxed_labels.is_empty() {
        let mut ox = 6i32;
        let oy = 6i32;
        for (lbl, col) in unboxed_labels.into_iter().take(12) {
            draw_badge(&mut canvas, ox, oy, &lbl, col, scale);
            ox += (lbl.chars().count() as i32 * 6 + 10) * scale;
            if ox + 40 > w as i32 {
                break;
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    canvas.save(out_path).map_err(|e| e.to_string())?;
    Ok((w, h))
}

pub fn render_diff_heatmap(
    orig_path: &Path,
    ru_path: &Path,
    out_path: &Path,
) -> Result<Option<PathBuf>, String> {
    let orig = image::open(orig_path).map_err(|e| e.to_string())?.to_rgba8();
    let ru = image::open(ru_path).map_err(|e| e.to_string())?.to_rgba8();
    if orig.dimensions() != ru.dimensions() {
        return Ok(None);
    }
    let (w, h) = orig.dimensions();
    let mut out = RgbaImage::new(w, h);
    let mut changed = 0usize;
    for y in 0..h {
        for x in 0..w {
            let a = orig.get_pixel(x, y);
            let b = ru.get_pixel(x, y);
            let d = ((a[0] as i32 - b[0] as i32).abs()
                + (a[1] as i32 - b[1] as i32).abs()
                + (a[2] as i32 - b[2] as i32).abs()) as f32;
            if d > 18.0 {
                changed += 1;
                let intensity = (d / 240.0).clamp(0.35, 1.0);
                let r = (236.0 * intensity) as u8;
                let g = (72.0 * intensity + 140.0 * (1.0 - intensity)) as u8;
                let bl = (248.0 * intensity) as u8;
                out.put_pixel(x, y, Rgba([r, g, bl, 255]));
            } else {
                let gray = (0.299 * b[0] as f32 + 0.587 * b[1] as f32 + 0.114 * b[2] as f32) * 0.42;
                let gv = gray as u8;
                out.put_pixel(x, y, Rgba([gv, gv, gv.saturating_add(8), 255]));
            }
        }
    }
    if changed == 0 {
        draw_badge(&mut out, 8, 8, "0 DIFF", Rgba([239, 68, 68, 240]), 1);
    }
    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    out.save(out_path).map_err(|e| e.to_string())?;
    Ok(Some(out_path.to_path_buf()))
}

pub fn render_contact_sheet(
    game_title: &str,
    achieved_level: &str,
    score: f64,
    items: &[(PathBuf, String, usize)],
    out_path: &Path,
) -> Result<PathBuf, String> {
    let subset: Vec<_> = items.iter().take(16).collect();
    if subset.is_empty() {
        return Err("Нет скриншотов для коллажа".to_string());
    }
    let cols: u32 = match subset.len() {
        1 => 1,
        2 | 4 => 2,
        _ => 3,
    };
    let rows = ((subset.len() as u32) + cols - 1) / cols;
    let tile_w = 420u32;
    let tile_h = 264u32;
    let tile_head = 28u32;
    let pad = 18u32;
    let header_h = 64u32;

    let canvas_w = pad + cols * (tile_w + pad);
    let canvas_h = header_h + pad + rows * (tile_h + tile_head + pad);
    let mut canvas = RgbaImage::from_pixel(canvas_w, canvas_h, Rgba([20, 16, 38, 255]));

    // Header bar + accent strip
    fill_rect(&mut canvas, 0, 0, canvas_w as i32, header_h as i32, Rgba([28, 21, 56, 255]));
    fill_rect(&mut canvas, 0, (header_h - 3) as i32, canvas_w as i32, 3, Rgba([139, 92, 246, 255]));

    let safe_title: String = game_title
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(36)
        .collect();
    let head_txt = format!(
        "STORM QA  {}  {}  {:.0}/100",
        safe_title.trim(),
        achieved_level,
        score
    );
    draw_text(&mut canvas, pad as i32, 22, &head_txt, 2, Rgba([248, 250, 252, 255]));

    for (idx, (img_path, label, err_count)) in subset.iter().enumerate() {
        let col = (idx as u32) % cols;
        let row = (idx as u32) / cols;
        let tx = pad + col * (tile_w + pad);
        let ty = header_h + pad + row * (tile_h + tile_head + pad);

        // Tile frame
        fill_rect(
            &mut canvas,
            tx as i32,
            ty as i32,
            tile_w as i32,
            (tile_h + tile_head) as i32,
            Rgba([30, 23, 58, 255]),
        );
        stroke_rect(
            &mut canvas,
            tx as i32,
            ty as i32,
            tile_w as i32,
            (tile_h + tile_head) as i32,
            2,
            if *err_count > 0 {
                Rgba([239, 68, 68, 220])
            } else {
                Rgba([139, 92, 246, 175])
            },
        );

        let ascii_lbl: String = label
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-' || *c == '.' || *c == ' ')
            .take(28)
            .collect();
        draw_text(
            &mut canvas,
            (tx + 10) as i32,
            (ty + 9) as i32,
            &format!("#{} {}", idx + 1, ascii_lbl),
            1,
            Rgba([226, 232, 240, 255]),
        );
        if *err_count > 0 {
            let b_lbl = format!("{err_count} ERR");
            draw_badge(
                &mut canvas,
                (tx + tile_w - 64) as i32,
                (ty + 4) as i32,
                &b_lbl,
                Rgba([239, 68, 68, 240]),
                1,
            );
        }

        if let Ok(loaded) = image::open(img_path) {
            let lw = loaded.width().max(1);
            let lh = loaded.height().max(1);
            let max_w = tile_w - 8;
            let max_h = tile_h - 8;
            let scale_f = (max_w as f32 / lw as f32).min(max_h as f32 / lh as f32);
            let nw = ((lw as f32 * scale_f).round() as u32).max(1);
            let nh = ((lh as f32 * scale_f).round() as u32).max(1);
            let filter = if lw <= 512 && lh <= 480 {
                FilterType::Nearest
            } else {
                FilterType::Triangle
            };
            let resized = loaded.resize_exact(nw, nh, filter).to_rgba8();
            let ox = tx + (tile_w - nw) / 2;
            let oy = ty + tile_head + (tile_h - nh) / 2;
            for py in 0..nh {
                for px in 0..nw {
                    canvas.put_pixel(ox + px, oy + py, *resized.get_pixel(px, py));
                }
            }
        }
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    canvas.save(out_path).map_err(|e| e.to_string())?;
    Ok(out_path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::BBoxPx;

    #[test]
    fn cyrillic_shcha_glyph_has_right_stem_and_tail() {
        let g = glyph_5x7('Щ');
        assert_eq!(g[0], 0b10101);
        assert_eq!(g[5], 0b11111);
        assert_eq!(g[6], 0b00001);
    }

    #[test]
    fn renders_annotated_png_and_contact_sheet() {
        let tmp = std::env::temp_dir().join(format!("storm_ann_test_{}", std::process::id()));
        let _ = fs::create_dir_all(&tmp);
        let src = tmp.join("orig.png");
        let ann = tmp.join("ann.png");
        let sheet = tmp.join("sheet.png");

        let img = RgbaImage::from_pixel(320, 240, Rgba([24, 30, 52, 255]));
        img.save(&src).unwrap();

        let iss = AuditIssue {
            id: "i1".to_string(),
            pin_number: 1,
            code: "TEST".to_string(),
            origin: IssueOrigin::Rule,
            severity: IssueSeverity::Error,
            confidence: 100,
            gate: "G-LAYOUT".to_string(),
            rule: Some("#2245".to_string()),
            category: "Test".to_string(),
            where_loc: "orig.png".to_string(),
            message: "Clipped text".to_string(),
            recommendation: "Fix".to_string(),
            screenshot_id: Some("s1".to_string()),
            evidence_path: None,
            bbox: Some(BBoxPx { x: 20, y: 40, w: 120, h: 36 }),
            selected: true,
        };
        let (w, h) = render_annotated_screenshot(&src, &ann, &[&iss]).unwrap();
        assert_eq!((w, h), (320, 240));
        assert!(ann.is_file());
        assert!(fs::metadata(&ann).unwrap().len() > 200);

        let cs = render_contact_sheet("Test Game", "Q4", 82.0, &[(ann.clone(), "orig.png".to_string(), 1)], &sheet).unwrap();
        assert!(cs.is_file());
        let loaded = image::open(&cs).unwrap();
        assert!(loaded.width() >= 420 && loaded.height() >= 300);

        let _ = fs::remove_dir_all(&tmp);
    }
}
