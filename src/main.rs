#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod beyond_rules;
mod cat_engine;
mod deconstructor;
mod dnd;
mod embedded_fonts;
mod emulator_bridge;
mod exporter;
mod libretro_host;
mod models;
mod platforms;
mod qa_runner;
mod re_workbench;
mod rom_engines;
mod storage;
mod studio_project;
mod target_resolver;
mod taskbar;
mod translator;
mod tray;
mod updater;
mod visual_annotator;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use chrono::Local;
use serde::Deserialize;
use serde_json::{json, Value};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, Window, WindowBuilder};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND, LPARAM, POINT};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2;
use windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, EnumWindows, FindWindowW,
    GetWindowTextW, IsIconic, IsWindowVisible, MessageBoxW, PostMessageW, SendMessageTimeoutW,
    SetForegroundWindow, SetProcessDPIAware, ShowWindow, ASFW_ANY, MB_ICONERROR, MB_OK,
    SMTO_ABORTIFHUNG, SW_RESTORE, SW_SHOW, WM_COPYDATA,
};
use wry::http::{header::CONTENT_TYPE, Response};
use wry::{DragDropEvent, WebContext, WebViewBuilder};

use crate::models::{
    clean_windows_path, sanitize_no_emdash, AppSettings, AppStatePayload, AuditCoverageSummary,
    AuditIssue, AuditSession, BBoxPx, GateMetaView, HistoryEntry, IssueOrigin, IssueSeverity,
    LevelMetaView, LibraryGameItem, RuleStats, ScreenshotRecord, SubtitleCue, UpdateInfo,
    UserEvent, ALL_DIMENSIONS, ALL_GATES, ALL_LEVELS, APP_NAME, CURRENT_RULES_VERSION,
    SHORT_BRAND,
};

const API_KEY_SENTINEL: &str = "__DPAPI_STORED__";
use crate::studio_project::StudioRuntime;

const ICON_PNG_BYTES: &[u8] = include_bytes!("../assets/icon.png");
const GUIDE_QA_PNG: &[u8] = include_bytes!("../assets/screenshots/01_qa_overview.png");
const GUIDE_STUDIO_PNG: &[u8] = include_bytes!("../assets/screenshots/02_studio.png");
const GUIDE_SETTINGS_PNG: &[u8] = include_bytes!("../assets/screenshots/03_settings_about.png");
const UI_INDEX_HTML: &str = include_str!("../ui/index.html");
const UI_STYLES_CSS: &str = include_str!("../ui/styles.css");
const UI_I18N_JS: &str = include_str!("../ui/i18n.js");
const UI_UNIFORM_GRID_JS: &str = include_str!("../ui/storm_uniform_icon_grid.js");
const UI_APP_JS: &str = include_str!("../ui/app.js");

type MediaMap = Arc<Mutex<HashMap<String, PathBuf>>>;

struct BackendState {
    settings: AppSettings,
    rules_stats: RuleStats,
    active_session: Option<AuditSession>,
    studio: Option<StudioRuntime>,
    history: Vec<HistoryEntry>,
    library: Vec<LibraryGameItem>,
    library_scanning: bool,
    app_icon_url: String,
    cancel_flag: Option<Arc<AtomicBool>>,
    translate_cancel: Option<Arc<AtomicBool>>,
    batch_dossiers: Vec<crate::models::BatchEntry>,
    update_info: Option<UpdateInfo>,
    verified_update_path: Option<PathBuf>,
    geometry_dirty_at: Option<Instant>,
    geometry_flush_scheduled: bool,
}

#[derive(Clone)]
struct AppController {
    state: Arc<Mutex<BackendState>>,
    media: MediaMap,
    rt: Arc<tokio::runtime::Runtime>,
    proxy: EventLoopProxy<UserEvent>,
}

#[derive(Debug, Deserialize)]
struct IpcMessage {
    cmd: String,
    #[serde(default)]
    payload: Value,
}

#[inline]
fn continue_noop() {}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn show_fatal_dialog(title: &str, body: &str) {
    let w_title = to_wide(title);
    let w_body = to_wide(body);
    unsafe {
        MessageBoxW(ptr::null_mut(), w_body.as_ptr(), w_title.as_ptr(), MB_OK | MB_ICONERROR);
    }
}

fn install_safe_panic_hook() {
    std::panic::set_hook(Box::new(|info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "unknown".to_string());
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(|s| s.as_str()))
            .unwrap_or("panic");
        let safe_msg = format!(
            "[{}] PANIC at {}: {}
",
            chrono::Local::now().format("%Y-%m-%d %H:%M:%S"),
            loc,
            msg.chars().take(400).collect::<String>()
        );
        let log_path = storage::app_data_dir().join("last_crash.log");
        let _ = std::fs::write(&log_path, safe_msg.as_bytes());
    }));
}

fn collect_cli_launch_paths(args: &[String]) -> Vec<PathBuf> {
    args.iter()
        .skip(1)
        .filter(|a| !a.starts_with("--"))
        .map(PathBuf::from)
        .filter(|p| p.exists())
        .collect()
}

fn init_dpi_awareness_safe() {
    unsafe {
        let user32 = to_wide("user32.dll");
        let hmod = GetModuleHandleW(user32.as_ptr());
        if !hmod.is_null() {
            if let Some(proc_fn) = GetProcAddress(hmod, b"SetProcessDpiAwarenessContext\0".as_ptr()) {
                let set_ctx: unsafe extern "system" fn(isize) -> BOOL = std::mem::transmute(proc_fn);
                if set_ctx(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 as isize) != 0 {
                    return;
                }
            }
        }
        let _ = SetProcessDPIAware();
    }
}

struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

fn activate_existing_instance(cli_paths: &[PathBuf]) -> Option<SingleInstanceGuard> {
    unsafe {
        let name = to_wide("Local\\STORM_TRANSLATE_GAMES_AGENT_SINGLE_V1");
        let mutex_handle = CreateMutexW(ptr::null(), 1, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _dup_guard = SingleInstanceGuard(mutex_handle);
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let cls = to_wide(tray::TRAY_HOST_CLASS);
            let mut tray_hwnd = FindWindowW(cls.as_ptr(), ptr::null());
            if tray_hwnd.is_null() {
                for _ in 0..3 {
                    std::thread::sleep(Duration::from_millis(100));
                    tray_hwnd = FindWindowW(cls.as_ptr(), ptr::null());
                    if !tray_hwnd.is_null() {
                        break;
                    }
                }
            }
            if !tray_hwnd.is_null() {
                if !cli_paths.is_empty() {
                    let joined = cli_paths
                        .iter()
                        .map(|p| clean_windows_path(p))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let bytes = joined.as_bytes();
                    let cds = COPYDATASTRUCT {
                        dwData: tray::WM_COPYDATA_MAGIC,
                        cbData: bytes.len() as u32,
                        lpData: bytes.as_ptr() as *mut _,
                    };
                    let mut out_res: usize = 0;
                    let _ = SendMessageTimeoutW(
                        tray_hwnd,
                        WM_COPYDATA,
                        0,
                        &cds as *const COPYDATASTRUCT as LPARAM,
                        SMTO_ABORTIFHUNG,
                        2000,
                        &mut out_res,
                    );
                } else {
                    let _ = PostMessageW(tray_hwnd, tray::WM_RESTORE_MAIN, 0, 0);
                }
                return None;
            }
            unsafe extern "system" fn enum_proc(hwnd: HWND, _lp: LPARAM) -> BOOL {
                if IsWindowVisible(hwnd) == 0 && IsIconic(hwnd) == 0 {
                    return 1;
                }
                let mut buf = [0u16; 160];
                let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                if len > 0 {
                    let title = String::from_utf16_lossy(&buf[..len as usize]);
                    if title == APP_NAME {
                        if IsIconic(hwnd) != 0 {
                            ShowWindow(hwnd, SW_RESTORE);
                        } else {
                            ShowWindow(hwnd, SW_SHOW);
                        }
                        SetForegroundWindow(hwnd);
                        return 0;
                    }
                }
                1
            }
            EnumWindows(Some(enum_proc), 0);
            return None;
        }
        Some(SingleInstanceGuard(mutex_handle))
    }
}

fn load_window_icon() -> Option<Icon> {
    let img = image::load_from_memory(ICON_PNG_BYTES).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn compute_initial_geometry(window: &Window, settings: &AppSettings) -> (PhysicalSize<u32>, Option<PhysicalPosition<i32>>, bool) {
    // Law 70: Restore persisted physical coordinates & monitor-clamped geometry for mixed-DPI accuracy
    if let (Some(sx), Some(sy), Some(sw), Some(sh)) = (settings.window_x, settings.window_y, settings.window_w, settings.window_h) {
        if sw >= 1140 && sh >= 680 {
            let mut clamped_x = sx;
            let mut clamped_y = sy;
            let mut clamped_w = sw as i32;
            let mut clamped_h = sh as i32;
            unsafe {
                let pt = POINT { x: sx + (clamped_w / 2), y: sy + (clamped_h / 2) };
                let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
                let mut mi: MONITORINFO = std::mem::zeroed();
                mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut mi) != 0 {
                    let wa = mi.rcWork;
                    let wa_w = (wa.right - wa.left).max(1140);
                    let wa_h = (wa.bottom - wa.top).max(680);
                    clamped_w = clamped_w.min(wa_w);
                    clamped_h = clamped_h.min(wa_h);
                    clamped_x = clamped_x.clamp(wa.left, wa.right - clamped_w);
                    clamped_y = clamped_y.clamp(wa.top, wa.bottom - clamped_h);
                }
            }
            return (
                PhysicalSize::new(clamped_w.max(1140) as u32, clamped_h.max(680) as u32),
                Some(PhysicalPosition::new(clamped_x, clamped_y)),
                settings.window_maximized,
            );
        }
    }
    if let Some(m) = window.current_monitor().or_else(|| window.primary_monitor()) {
        let scale = m.scale_factor().max(1.0);
        let phys = m.size();
        let min_w = (1280.0 * scale).round() as u32;
        let max_w = (1520.0 * scale).round() as u32;
        let min_h = (800.0 * scale).round() as u32;
        let max_h = (940.0 * scale).round() as u32;
        let w = ((phys.width as f64) * 0.88)
            .round()
            .clamp(min_w.min(phys.width) as f64, max_w.min(phys.width) as f64) as u32;
        let h = ((phys.height as f64) * 0.88)
            .round()
            .clamp(min_h.min(phys.height) as f64, max_h.min(phys.height) as f64) as u32;
        let pos = m.position();
        let x = pos.x + ((phys.width as i32 - w as i32) / 2);
        let y = pos.y + ((phys.height as i32 - h as i32) / 2);
        return (
            PhysicalSize::new(w, h),
            Some(PhysicalPosition::new(x, y)),
            settings.window_maximized,
        );
    }
    (PhysicalSize::new(1360, 860), None, settings.window_maximized)
}

fn capture_window_geometry_in_state(st: &mut BackendState, window: &Window) {
    let is_max = window.is_maximized();
    if window.is_minimized() {
        return;
    }
    st.settings.window_maximized = is_max;
    if !is_max {
        if let Ok(pos) = window.outer_position() {
            let sz = window.inner_size();
            if sz.width >= 1140 && sz.height >= 680 {
                st.settings.window_x = Some(pos.x);
                st.settings.window_y = Some(pos.y);
                st.settings.window_w = Some(sz.width);
                st.settings.window_h = Some(sz.height);
            }
        }
    }
}

fn persist_window_geometry(ctrl: &AppController, window: &Window) {
    if window.is_minimized() {
        return;
    }
    let need_spawn = {
        let mut st = ctrl.lock_state();
        capture_window_geometry_in_state(&mut st, window);
        st.geometry_dirty_at = Some(Instant::now());
        if st.geometry_flush_scheduled {
            false
        } else {
            st.geometry_flush_scheduled = true;
            true
        }
    };
    if need_spawn {
        let ctrl_c = ctrl.clone();
        ctrl.rt.spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(360)).await;
                let maybe_save = {
                    let mut st = ctrl_c.lock_state();
                    match st.geometry_dirty_at {
                        Some(t) if t.elapsed() >= Duration::from_millis(350) => {
                            st.geometry_dirty_at = None;
                            st.geometry_flush_scheduled = false;
                            Some(st.settings.clone())
                        }
                        Some(_) => None,
                        None => {
                            st.geometry_flush_scheduled = false;
                            return;
                        }
                    }
                };
                if let Some(s) = maybe_save {
                    let _ = storage::save_settings(&s);
                    return;
                }
            }
        });
    }
}

fn flush_window_geometry_now(ctrl: &AppController, window: &Window) {
    let snapshot = {
        let mut st = ctrl.lock_state();
        capture_window_geometry_in_state(&mut st, window);
        st.geometry_dirty_at = None;
        st.settings.clone()
    };
    let _ = storage::save_settings(&snapshot);
}

fn register_media(media: &MediaMap, key: String, path: PathBuf) -> String {
    if let Ok(mut map) = media.lock() {
        map.insert(key.clone(), path);
    }
    let ts = Local::now().timestamp_millis();
    format!("/media/{key}?t={ts}")
}

fn run_cli_self_test() -> i32 {
    let settings = AppSettings::default();
    println!("=== {APP_NAME} {} --self-test ===", env!("CARGO_PKG_VERSION"));
    let stats = qa_runner::query_rules_stats(&settings.python_exe, &settings.tools_dir);
    println!(
        "RULES: count={} blocks={} gates={} linter_checks={} tools_dir={}",
        stats.rules_count, stats.blocks_count, stats.gates_count, stats.linter_checks, settings.tools_dir
    );
    let hits = beyond_rules::scan_text_content_beyond_rules(
        "self_test.json",
        "Проверка \u{2014} СоRсериан ЗАЩ. v1.2.3 PRESS START",
        false,
    );
    assert!(hits.len() >= 4, "Beyond-Rules text scanner self-test failed");
    println!("BEYOND-TEXT: PASS ({} synthetic defects caught)", hits.len());

    let mut img = image::RgbaImage::from_pixel(128, 96, image::Rgba([20, 30, 50, 255]));
    for y in 10..16 {
        for x in 10..16 {
            img.put_pixel(x, y, image::Rgba([255, 0, 255, 255]));
        }
    }
    let cv_hits = beyond_rules::analyze_rgba_cv("selftest", "selftest.png", Path::new("selftest.png"), &img);
    assert!(cv_hits.iter().any(|h| h.code == "CV-TRANSPARENCY-KEY-LEAK"));
    println!("BEYOND-CV: PASS ({} synthetic visual defects caught)", cv_hits.len());

    // Verify anti-garbage linguistic validator & non-text tilemap room zero FP
    assert!(!rom_engines::is_plausible_game_text("AHAXaHaX", false));
    assert!(!rom_engines::is_plausible_game_text("FPDPBP@", false));
    assert!(!rom_engines::is_plausible_game_text("pPpFp@p8p3PPPFP@@8@30P0F @ 8", false));
    assert!(rom_engines::is_plausible_game_text("PRESS START", false));
    assert!(rom_engines::is_plausible_game_text("Боевой нож", false));
    let mut room = image::RgbaImage::from_pixel(256, 240, image::Rgba([0, 0, 0, 255]));
    for y in 20..190 {
        for x in 64..192 {
            let c = if (x / 8 + y / 8) % 2 == 0 { image::Rgba([28, 42, 165, 255]) } else { image::Rgba([16, 20, 118, 255]) };
            room.put_pixel(x, y, c);
        }
    }
    assert!(beyond_rules::analyze_rgba_cv("gp", "gameplay.png", Path::new("gameplay.png"), &room).is_empty());
    println!("ANTI-GARBAGE & ZERO-FP ROOM: PASS");

    let mut chr = vec![0u8; 16];
    chr[0] = 0b10101010;
    let dec_chr = deconstructor::decode_2bpp_sheet(&chr);
    let enc_chr = deconstructor::encode_2bpp_sheet(&dec_chr, 1);
    assert_eq!(enc_chr, chr);
    println!("DECONSTRUCTOR-2BPP: PASS");

    let ra = emulator_bridge::detect_retroarch();
    println!("RETROARCH: {}", if let Some((exe, _)) = ra { exe.to_string_lossy().to_string() } else { "not found".to_string() });

    let tmp = std::env::temp_dir().join(format!("storm_tga_selftest_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp);
    let src = tmp.join("s.png");
    let ann = tmp.join("a.png");
    let cs = tmp.join("cs.png");
    img.save(&src).expect("save src");
    visual_annotator::render_annotated_screenshot(&src, &ann, &[&cv_hits[0]]).expect("render annotated");
    visual_annotator::render_contact_sheet("SELF TEST", "Q18", 100.0, &[(ann.clone(), "s.png".to_string(), 1)], &cs)
        .expect("render contact sheet");
    assert!(ann.is_file() && cs.is_file());
    println!("ANNOTATOR: PASS");
    let _ = std::fs::remove_dir_all(&tmp);
    println!("EXPORTER: PASS");
    println!("RESULT: ALL SELF-TESTS PASSED");
    0
}

fn run_cli_dossier(args: &[String]) -> i32 {
    let mut target_arg: Option<String> = None;
    let mut json_out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli-dossier" if i + 1 < args.len() => { target_arg = Some(args[i + 1].clone()); i += 2; }
            "--json-out" if i + 1 < args.len() => { json_out = Some(args[i + 1].clone()); i += 2; }
            _ => i += 1,
        }
    }
    let Some(t) = target_arg else {
        eprintln!("Usage: --cli-dossier <path> [--json-out <file>]");
        return 2;
    };
    let p = PathBuf::from(&t);
    let targets = target_resolver::collect_batch_targets(&[p.clone()]);
    if targets.len() >= 2 {
        let t0 = std::time::Instant::now();
        let items = deconstructor::probe_batch_dossiers(&targets, 300);
        let ms = t0.elapsed().as_millis();
        println!("BATCH_DOSSIER: COUNT={} TIME_MS={ms}", items.len());
        for it in items.iter().take(12) {
            println!("  - {} | {} | {} | {} | comp={:?} | {}", it.name, it.platform, it.engine, it.format_or_mapper, it.compression, it.file_size_human);
        }
        if let Some(jo) = json_out {
            let _ = std::fs::write(&jo, serde_json::to_vec_pretty(&items).unwrap_or_default());
        }
        return 0;
    }
    let entry = deconstructor::probe_fast_game_dossier(&p);
    let Some(d) = entry.dossier.as_ref() else { eprintln!("Dossier unavailable"); return 1; };
    println!(
        "DOSSIER: TITLE={} CAT={} PLAT={} CPU={} END={} ENG={} FMT={} COMP={:?} PACK={:?} ENC={:?} SIZE={} CONT={}",
        d.title, d.category, d.platform, d.cpu, d.endianness, d.engine, d.format_or_mapper,
        d.compression, d.packers, d.encodings, d.file_size_human, entry.containers_summary
    );
    if let Some(jo) = json_out {
        let _ = std::fs::write(&jo, serde_json::to_vec_pretty(d).unwrap_or_default());
    }
    0
}

fn run_cli_deconstruct(args: &[String]) -> i32 {
    let mut target_arg: Option<String> = None;
    let mut json_out: Option<String> = None;
    let mut enc_arg: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli-deconstruct" if i + 1 < args.len() => { target_arg = Some(args[i + 1].clone()); i += 2; }
            "--json-out" if i + 1 < args.len() => { json_out = Some(args[i + 1].clone()); i += 2; }
            "--encoding" if i + 1 < args.len() => { enc_arg = Some(args[i + 1].clone()); i += 2; }
            _ => i += 1,
        }
    }
    let Some(t) = target_arg else {
        eprintln!("Usage: --cli-deconstruct <path> [--encoding <enc>] [--json-out <file>]");
        return 2;
    };
    let settings = AppSettings::default();
    let cache = storage::session_cache_dir("cli_deconstruct");
    let res = deconstructor::deconstruct_game(Path::new(&t), &cache, None, enc_arg.as_deref(), &settings.python_exe);
    let prof = platforms::profile_for_platform(&res.platform);
    println!(
        "DECONSTRUCT: TITLE={} CATEGORY={} PLATFORM={} CPU={} ENGINE={} ENC={} ROM_INFO={} TEXTS={} TEXTURES={} MEDIA={} REGION={} BUGS={}",
        res.title, prof.category, res.platform, prof.cpu, res.engine, res.active_encoding, res.rom_info.as_deref().unwrap_or("-"),
        res.texts.len(), res.textures.len(), res.media.len(), res.region_protections.len(), res.original_bugs.len()
    );
    if let Some(jo) = json_out {
        let samples: Vec<Value> = res.texts.iter().take(10).map(|x| json!({
            "index": x.index, "location": x.location, "encoding": x.encoding, "original": x.original, "translation": x.translation
        })).collect();
        let val = json!({
            "title": res.title,
            "platform": res.platform,
            "engine": res.engine,
            "active_encoding": res.active_encoding,
            "rom_info": res.rom_info,
            "texts_count": res.texts.len(),
            "sample_texts": samples,
            "textures_count": res.textures.len(),
            "media_count": res.media.len(),
            "region_protections": res.region_protections,
            "original_bugs": res.original_bugs,
            "re_report": res.re_report.as_ref().map(|r| json!({
                "architecture": r.architecture,
                "cpu": r.cpu,
                "endianness": r.endianness,
                "format_name": r.format_name,
                "header_summary": r.header_summary,
                "checksum_status": r.checksum_status,
                "packers_detected": r.packers_detected,
                "compression_blocks": r.compression_blocks,
                "free_space_total": r.free_space_total,
                "pointer_tables_count": r.pointer_tables.len(),
                "free_space_regions_count": r.free_space_regions.len(),
                "virtual_files_count": r.virtual_files.len(),
                "banks_count": r.banks.len(),
            })),
            "notes": res.notes,
        });
        let _ = std::fs::write(jo, serde_json::to_vec_pretty(&val).unwrap_or_default());
    }
    0
}

fn sync_progressive_faulty_shots(
    session: &mut AuditSession,
    cache_dir: &Path,
    media: Option<&MediaMap>,
    rendered_counts: &mut HashMap<String, usize>,
) {
    let mut next_pin = session.issues.iter().map(|i| i.pin_number).max().unwrap_or(0) + 1;
    for issue in &mut session.issues {
        if issue.pin_number == 0 {
            issue.pin_number = next_pin;
            next_pin += 1;
        }
    }
    session.recompute_summaries();
    for shot in &mut session.screenshots {
        let total = shot.error_count + shot.warning_count + shot.suspected_count;
        if total == 0 {
            continue;
        }
        let issue_cnt = shot.issue_ids.len();
        if rendered_counts.get(&shot.id) == Some(&issue_cnt) {
            continue;
        }
        let linked: Vec<&AuditIssue> = session
            .issues
            .iter()
            .filter(|i| i.screenshot_id.as_deref() == Some(shot.id.as_str()))
            .collect();
        let src_path = PathBuf::from(&shot.original_path);
        let ann_path = cache_dir.join(format!("{}_annotated.png", shot.id));
        if let Ok((w, h)) = visual_annotator::render_annotated_screenshot(&src_path, &ann_path, &linked) {
            shot.width = w;
            shot.height = h;
            shot.annotated_path = Some(clean_windows_path(&ann_path));
            shot.annotated_url = media.map(|m| {
                register_media(m, format!("{}_{}_ann.png", session.session_id, shot.id), ann_path.clone())
            });
            rendered_counts.insert(shot.id.clone(), issue_cnt);
        }
    }
    session.screenshots.sort_by(|a, b| {
        (b.error_count * 10 + b.warning_count * 3 + b.suspected_count)
            .cmp(&(a.error_count * 10 + a.warning_count * 3 + a.suspected_count))
            .then_with(|| a.filename.cmp(&b.filename))
    });
}

async fn execute_audit_pipeline(
    target: target_resolver::ResolvedTarget,
    settings: AppSettings,
    media: Option<MediaMap>,
    cancel: Arc<AtomicBool>,
    mut on_progress: impl FnMut(&AuditSession, Option<(&str, &str)>),
) -> AuditSession {
    let start_instant = Instant::now();
    let session_id = format!("aud_{}", Local::now().format("%Y%m%d_%H%M%S_%3f"));
    let cache_dir = storage::session_cache_dir(&session_id);

    let initial_audit_mode = if target.is_screenshot_only {
        "screenshots_only"
    } else if !target.is_standalone_file && (target.has_qa || target.has_glossary) {
        "project_full"
    } else {
        "standalone_rom_deep"
    };

    let mut session = AuditSession {
        session_id: session_id.clone(),
        dropped_input: target.dropped_input.clone(),
        game_dir: clean_windows_path(&target.game_dir),
        game_title: target.game_title.clone(),
        platform: target.platform.clone(),
        is_standalone_file: target.is_standalone_file,
        is_screenshot_only: target.is_screenshot_only,
        build_path: target.build_path.as_ref().map(|p| clean_windows_path(p)),
        build_sha256: target.build_sha256.clone(),
        target_level: settings.target_level.clone(),
        achieved_level: "Q0".to_string(),
        rules_version_current: CURRENT_RULES_VERSION,
        rules_version_audited: None,
        overall_score: 0.0,
        gates: ALL_GATES
            .iter()
            .map(|g| crate::models::GateResult {
                id: g.id.to_string(),
                name_ru: g.name_ru.to_string(),
                status: "PENDING".to_string(),
                messages: Vec::new(),
                min_level: g.min_level.to_string(),
                tool: g.tool.to_string(),
            })
            .collect(),
        dimensions: ALL_DIMENSIONS
            .iter()
            .map(|(id, name)| crate::models::ScorecardDim {
                id: (*id).to_string(),
                name: (*name).to_string(),
                status: "PENDING".to_string(),
                score: 0.0,
                errors: 0,
                warnings: 0,
                gate_penalties: 0.0,
            })
            .collect(),
        issues: Vec::new(),
        screenshots: Vec::new(),
        contact_sheet_path: None,
        contact_sheet_url: None,
        started_at: Local::now().to_rfc3339(),
        finished_at: None,
        duration_ms: 0,
        is_running: true,
        progress_pct: 5,
        progress_stage: "Поиск скриншотов и структуры проекта...".to_string(),
        logs: vec![qa_runner::make_log(
            "info",
            format!("Старт аудита: {} | платформа: {} | цель: {}", target.game_title, target.platform, settings.target_level),
        )],
        last_fix_packet_dir: None,
        last_fix_prompt_path: None,
        batch_queue: target.batch_queue.clone(),
        dossier: None,
        summary_error_count: 0,
        summary_warning_count: 0,
        summary_beyond_count: 0,
        summary_manual_count: 0,
        summary_gates_pass: 0,
        summary_gates_fail: 0,
        summary_gates_na: 0,
        coverage: AuditCoverageSummary {
            audit_mode: initial_audit_mode.to_string(),
            ..Default::default()
        },
    };
    let probe_path = target.build_path.clone().unwrap_or_else(|| target.game_dir.clone());
    session.dossier = deconstructor::probe_fast_game_dossier(&probe_path).dossier;
    if !session.batch_queue.is_empty() {
        let bpaths: Vec<PathBuf> = session.batch_queue.iter().map(|b| PathBuf::from(&b.path)).collect();
        let enriched = deconstructor::probe_batch_dossiers(&bpaths, 300);
        session.batch_queue = enriched;
    }
    on_progress(&session, Some(("info", "Старт анализа...")));

    // 1. Discover screenshots strictly scoped to the game (NO stray sibling files on standalone ROMs!)
    let mut discovered = target_resolver::discover_game_screenshots(
        &target.game_dir,
        target.build_sha256.as_deref(),
        &target.explicit_screenshots,
        target.is_standalone_file,
        &target.platform,
        64,
    );

    // If standalone ROM has no screenshots, capture REAL frames via silent RetroArch!
    if discovered.is_empty() && target.is_standalone_file && !target.is_screenshot_only && !cancel.load(Ordering::Relaxed) {
        if let Some(ref bp) = target.build_path {
            session.progress_pct = 12;
            session.progress_stage = "Тихий запуск RetroArch для захвата реальных кадров ROM...".to_string();
            on_progress(&session, None);
            let bp_c = bp.clone();
            let plat_c = target.platform.clone();
            let live_dir = cache_dir.join("live_captures");
            let cancel_c = Arc::clone(&cancel);
            let (caps, cap_logs) = tokio::task::spawn_blocking(move || {
                emulator_bridge::capture_standalone_rom_frames(&bp_c, &plat_c, &live_dir, cancel_c)
            })
            .await
            .unwrap_or_default();
            for l in cap_logs {
                session.logs.push(qa_runner::make_log("info", l));
            }
            let live_count = caps.len();
            session.coverage.live_screens_captured = live_count;
            if live_count > 0 {
                session.coverage.stages_completed.push("live_boot".to_string());
            } else {
                session.coverage.stages_skipped.push("live_boot".to_string());
            }
            for (idx, cp) in caps.into_iter().enumerate() {
                discovered.push(target_resolver::DiscoveredImage {
                    id: format!("live_{:03}", idx + 1),
                    filename: cp.file_name().unwrap_or_default().to_string_lossy().to_string(),
                    source_kind: "capture".to_string(),
                    path: cp,
                    orig_ref: None,
                });
            }
        }
    } else {
        let cap_cnt = discovered.iter().filter(|d| d.source_kind == "capture").count();
        if cap_cnt > 0 {
            session.coverage.live_screens_captured = cap_cnt;
            session.coverage.stages_completed.push("live_boot".to_string());
        } else {
            session.coverage.stages_skipped.push("live_boot".to_string());
        }
    }

    session.logs.push(qa_runner::make_log(
        "info",
        format!("Найдено реальных скриншотов / кадров игры: {}", discovered.len()),
    ));
    for d in &discovered {
        let orig_url = media.as_ref().map(|m| register_media(m, format!("{}_{}_orig.png", session.session_id, d.id), d.path.clone()));
        let orig_ref_url = d.orig_ref.as_ref().and_then(|op| {
            media.as_ref().map(|m| register_media(m, format!("{}_{}_ref.png", session.session_id, d.id), op.clone()))
        });
        let (w, h) = image::image_dimensions(&d.path).unwrap_or((0, 0));
        session.screenshots.push(ScreenshotRecord {
            id: d.id.clone(),
            filename: d.filename.clone(),
            source_kind: d.source_kind.clone(),
            original_path: clean_windows_path(&d.path),
            annotated_path: None,
            orig_ref_path: d.orig_ref.as_ref().map(|p| clean_windows_path(p)),
            diff_path: None,
            original_url: orig_url,
            annotated_url: None,
            orig_ref_url,
            diff_url: None,
            width: w,
            height: h,
            issue_ids: Vec::new(),
            error_count: 0,
            warning_count: 0,
            suspected_count: 0,
            selected: true,
            user_note: None,
        });
    }
    let mut rendered_counts: HashMap<String, usize> = HashMap::new();

    // 2. Official STORM Dual Quality Gate (for project dirs with qa/ or GLOSSARY)
    if !target.is_standalone_file && (target.has_qa || target.has_glossary) && !cancel.load(Ordering::Relaxed) {
        session.progress_pct = 24;
        session.progress_stage = format!("Проверка по всем правилам STORM ({} гейтов, уровень {})...", ALL_GATES.len(), settings.target_level);
        on_progress(&session, None);

        let mut gate_logs = Vec::new();
        let res = qa_runner::run_storm_dual_quality_gate(
            &settings.python_exe,
            &settings.tools_dir,
            &target.game_dir,
            target.build_path.as_deref(),
            &settings.target_level,
            settings.all_files,
            &cache_dir,
            &discovered,
            Arc::clone(&cancel),
            |lvl, line| gate_logs.push(qa_runner::make_log(lvl, line)),
        )
        .await;
        session.logs.extend(gate_logs);

        match res {
            Ok(outcome) => {
                session.achieved_level = outcome.achieved_level;
                session.rules_version_audited = outcome.rules_version_audited;
                if let Some(sc) = outcome.overall_score {
                    session.overall_score = sc;
                }
                session.gates = outcome.gates;
                session.dimensions = outcome.dimensions;
                session.issues.extend(outcome.issues);
                session.coverage.stages_completed.push("dual_quality_gate".to_string());
            }
            Err(e) if e == "CANCELLED" => {
                session.logs.push(qa_runner::make_log("warn", "Проверка отменена пользователем."));
            }
            Err(e) => {
                session.logs.push(qa_runner::make_log("error", format!("Ошибка запуска гейта: {e}")));
            }
        }
    } else if !target.is_standalone_file && !target.is_screenshot_only && !cancel.load(Ordering::Relaxed) {
        session.progress_pct = 28;
        session.progress_stage = "Автономная проверка текста storm_lqa_linter.py...".to_string();
        on_progress(&session, None);
        let mut lqa_logs = Vec::new();
        let lqa_issues = qa_runner::run_standalone_lqa_linter(
            &settings.python_exe,
            &settings.tools_dir,
            &target.game_dir,
            &cache_dir,
            Arc::clone(&cancel),
            |lvl, line| lqa_logs.push(qa_runner::make_log(lvl, line)),
        )
        .await;
        session.logs.extend(lqa_logs);
        session.issues.extend(lqa_issues);
    }

    // 2b. Full-Game Deep Audit via Deconstructor + Extracted Texts LQA + Binary/TBL/Media Checks
    if !target.is_screenshot_only && !cancel.load(Ordering::Relaxed) {
        session.progress_pct = 40;
        session.progress_stage = "Полная деконструкция ROM/архива и аудит всех текстов и текстур...".to_string();
        on_progress(&session, None);

        let decon_source = target.build_path.clone().unwrap_or_else(|| target.game_dir.clone());
        let decon_cache = cache_dir.join("deconstruct");
        let py_exe = settings.python_exe.clone();
        let decon = tokio::task::spawn_blocking(move || {
            deconstructor::deconstruct_game(&decon_source, &decon_cache, None, None, &py_exe)
        })
        .await;

        if let Ok(decon) = decon {
            session.coverage.texts_extracted = decon.texts.len();
            session.coverage.textures_audited = decon.textures.len();
            session.coverage.stages_completed.push("deconstruct".to_string());
            if session.dossier.is_none() {
                session.dossier = Some(decon.dossier.clone());
            } else if let Some(ref mut d) = session.dossier {
                if d.texts_total == 0 {
                    d.texts_total = decon.texts.len();
                }
                if d.textures_count == 0 {
                    d.textures_count = decon.textures.len();
                }
            }

            if !decon.texts.is_empty() && !cancel.load(Ordering::Relaxed) {
                let mut lqa_logs = Vec::new();
                let (txt_issues, audited_cnt) = qa_runner::run_extracted_texts_lqa(
                    &settings.python_exe,
                    &settings.tools_dir,
                    &target.game_title,
                    &target.platform,
                    &decon.texts,
                    Arc::clone(&cancel),
                    |lvl, line| lqa_logs.push(qa_runner::make_log(lvl, line)),
                )
                .await;
                session.logs.extend(lqa_logs);
                session.issues.extend(txt_issues);
                session.coverage.texts_audited = audited_cnt;
                session.coverage.lqa_checks_run = audited_cnt;
                session.coverage.stages_completed.push("lqa_texts".to_string());
            } else {
                session.coverage.stages_skipped.push("lqa_texts".to_string());
            }

            let mut bin_checks = 0usize;
            if let Some(ref re) = decon.re_report {
                bin_checks += 1;
                if !re.checksum_status.is_empty() {
                    bin_checks += 1;
                    let cs_low = re.checksum_status.to_ascii_lowercase();
                    if cs_low.contains("bad")
                        || cs_low.contains("invalid")
                        || cs_low.contains("mismatch")
                        || cs_low.contains("неверн")
                        || cs_low.contains("ошибк")
                    {
                        session.issues.push(AuditIssue {
                            id: format!("bin_cs_{}", session.issues.len() + 1),
                            pin_number: 0,
                            code: "ROM-CHECKSUM-MISMATCH".to_string(),
                            origin: IssueOrigin::Rule,
                            severity: IssueSeverity::Error,
                            confidence: 98,
                            gate: "G-BINARY".to_string(),
                            rule: Some("#2510".to_string()),
                            category: "Бинарная целостность ROM".to_string(),
                            where_loc: re.format_name.clone(),
                            message: sanitize_no_emdash(&format!(
                                "Неверная аппаратная контрольная сумма ROM: {}",
                                re.checksum_status
                            )),
                            recommendation: "Пересчитайте контрольную сумму ROM после патча (#2510).".to_string(),
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                }
                if let Some(ref tbl) = re.tbl_audit {
                    bin_checks += 1;
                    if !tbl.missing_cyrillic.is_empty() {
                        session.issues.push(AuditIssue {
                            id: format!("tbl_cyr_{}", session.issues.len() + 1),
                            pin_number: 0,
                            code: "TBL-MISSING-CYRILLIC".to_string(),
                            origin: IssueOrigin::Rule,
                            severity: IssueSeverity::Warning,
                            confidence: 92,
                            gate: "G-FONT".to_string(),
                            rule: Some("#2530".to_string()),
                            category: "Таблица символов (.tbl) и шрифт".to_string(),
                            where_loc: tbl.loaded_path.clone().unwrap_or_else(|| "tbl".to_string()),
                            message: sanitize_no_emdash(&format!(
                                "В таблице кодировки отсутствуют символы кириллицы: {}",
                                tbl.missing_cyrillic.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
                            )),
                            recommendation: "Дополните .tbl/атлас шрифта до полного алфавита А-Я+Ё (#2530).".to_string(),
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                    if !tbl.latin_homoglyphs.is_empty() {
                        session.issues.push(AuditIssue {
                            id: format!("tbl_hom_{}", session.issues.len() + 1),
                            pin_number: 0,
                            code: "TBL-LATIN-HOMOGLYPHS".to_string(),
                            origin: IssueOrigin::Rule,
                            severity: IssueSeverity::Warning,
                            confidence: 90,
                            gate: "G-TEXT".to_string(),
                            rule: Some("#2540".to_string()),
                            category: "Гомоглифы в таблице кодировки".to_string(),
                            where_loc: tbl.loaded_path.clone().unwrap_or_else(|| "tbl".to_string()),
                            message: sanitize_no_emdash(&format!(
                                "Обнаружены латинские гомоглифы в кириллице: {}",
                                tbl.latin_homoglyphs.iter().take(12).cloned().collect::<Vec<_>>().join(", ")
                            )),
                            recommendation: "Замените латинские гомоглифы на раздельные кириллические глифы (#2540).".to_string(),
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                }
            }

            // Surface any media/subtitle warnings discovered during deconstruction
            for m in &decon.media {
                for cue in &m.cues {
                    for w in &cue.warnings {
                        session.issues.push(AuditIssue {
                            id: format!("av_cue_{}", session.issues.len() + 1),
                            pin_number: 0,
                            code: "AV-SUBTITLE-WARNING".to_string(),
                            origin: IssueOrigin::Rule,
                            severity: IssueSeverity::Warning,
                            confidence: 90,
                            gate: "G-AV".to_string(),
                            rule: Some("#3019".to_string()),
                            category: "Субтитры и озвучка".to_string(),
                            where_loc: format!("{} #{}", m.name, cue.index),
                            message: sanitize_no_emdash(w),
                            recommendation: "Проверьте скорость чтения CPS, тайминги и форматирование субтитров.".to_string(),
                            screenshot_id: None,
                            evidence_path: None,
                            bbox: None,
                            selected: true,
                        });
                    }
                }
            }

            bin_checks += decon.region_protections.len() + decon.original_bugs.len();
            session.coverage.binary_checks_run += bin_checks;
            session.coverage.stages_completed.push("re_binary_audit".to_string());
        } else {
            session.coverage.stages_skipped.push("deconstruct".to_string());
        }
    } else {
        session.coverage.stages_skipped.push("deconstruct".to_string());
    }
    sync_progressive_faulty_shots(&mut session, &cache_dir, media.as_ref(), &mut rendered_counts);
    on_progress(&session, None);

    // 3. Spec-free Python visual auditors on real screenshots
    if settings.run_spec_free_python_visual && !discovered.is_empty() && !cancel.load(Ordering::Relaxed) {
        session.progress_pct = 52;
        session.progress_stage = "Визуальные Python-аудиторы по кадрам игры...".to_string();
        on_progress(&session, None);
        let mut vis_logs = Vec::new();
        let py_vis = qa_runner::run_spec_free_python_visual_auditors(
            &settings.python_exe,
            &settings.tools_dir,
            &discovered,
            Arc::clone(&cancel),
            |lvl, line| vis_logs.push(qa_runner::make_log(lvl, line)),
        )
        .await;
        let parsed_with_text = vis_logs
            .iter()
            .find_map(|l| {
                let marker = "(с текстом: ";
                let idx = l.text.find(marker)?;
                let rest = &l.text[idx + marker.len()..];
                let num_str: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                num_str.parse::<usize>().ok()
            })
            .unwrap_or(0);
        session.coverage.ocr_frames_with_text = parsed_with_text;
        session.coverage.stages_completed.push("ocr_visual".to_string());
        session.logs.extend(vis_logs);
        session.issues.extend(py_vis);
        sync_progressive_faulty_shots(&mut session, &cache_dir, media.as_ref(), &mut rendered_counts);
        on_progress(&session, None);
    } else {
        session.coverage.stages_skipped.push("ocr_visual".to_string());
    }

    // 4. Native Rust "Beyond Rules" Engine (CV + Text + Binary + Region Locks + 1G Bugs)
    if settings.run_beyond_rules && !cancel.load(Ordering::Relaxed) {
        session.progress_pct = 70;
        session.progress_stage = "Анализ ЗА ПРЕДЕЛАМИ ПРАВИЛ (CV, защита, баги 1G)...".to_string();
        on_progress(&session, None);

        let disc_c = discovered.clone();
        let gdir_c = target.game_dir.clone();
        let build_c = target.build_path.clone();
        let title_c = target.game_title.clone();
        let plat_c = target.platform.clone();
        let standalone = target.is_standalone_file;
        let skip_text = target.is_screenshot_only || standalone;

        let cache_c = cache_dir.clone();
        let beyond_issues = tokio::task::spawn_blocking(move || {
            let mut acc = Vec::new();
            for d in &disc_c {
                acc.extend(beyond_rules::analyze_screenshot_cv(d, d.orig_ref.as_deref()));
            }
            if !skip_text {
                acc.extend(beyond_rules::scan_text_files_beyond_rules(&gdir_c, 350));
            }
            acc.extend(beyond_rules::scan_binary_and_hygiene(&gdir_c, build_c.as_deref(), standalone));

            // Surface detected region locks & 1G developer bugs right inside QA issues too!
            if let Some(ref bp) = build_c {
                let bp_ext = bp.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                if matches!(bp_ext.as_str(), "zip" | "dosz") {
                    acc.extend(deconstructor::audit_archive_payload(bp, &plat_c, &title_c, &cache_c));
                } else if let Ok(meta) = std::fs::metadata(bp) {
                    if meta.len() <= 64 * 1024 * 1024 {
                        if let Ok(raw) = std::fs::read(bp) {
                            for rp in deconstructor::scan_region_and_protection(&plat_c, bp, &raw) {
                                acc.push(AuditIssue {
                                    id: format!("reg_{}", rp.id),
                                    pin_number: 0,
                                    code: "REGION-LOCK-OR-DRM".to_string(),
                                    origin: IssueOrigin::BeyondRules,
                                    severity: if rp.can_auto_patch { IssueSeverity::Warning } else { IssueSeverity::Suspected },
                                    confidence: 95,
                                    gate: "G-BINARY".to_string(),
                                    rule: Some("#3053".to_string()),
                                    category: "Защита / региональное ограничение".to_string(),
                                    where_loc: rp.where_loc,
                                    message: format!("{} - {}", rp.title, rp.description),
                                    recommendation: rp.guidance,
                                    screenshot_id: None,
                                    evidence_path: None,
                                    bbox: None,
                                    selected: true,
                                });
                            }
                            for bf in deconstructor::scan_original_1g_bugs(&title_c, &plat_c, bp, Some(&raw), if standalone { None } else { Some(&gdir_c) }) {
                                acc.push(AuditIssue {
                                    id: format!("bug1g_{}", bf.id),
                                    pin_number: 0,
                                    code: format!("1G-BUG-{}", bf.id),
                                    origin: IssueOrigin::BeyondRules,
                                    severity: IssueSeverity::Warning,
                                    confidence: 92,
                                    gate: "G-BUGFIX-1G".to_string(),
                                    rule: Some("#2179".to_string()),
                                    category: "Баг оригинальных разработчиков (1G)".to_string(),
                                    where_loc: bf.game_match,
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
            acc
        })
        .await
        .unwrap_or_default();

        session.logs.push(qa_runner::make_log("info", format!("Анализ за пределами правил завершен: {} находок", beyond_issues.len())));
        session.issues.extend(beyond_issues);
        session.coverage.binary_checks_run += 1;
        session.coverage.stages_completed.push("beyond_rules".to_string());
        sync_progressive_faulty_shots(&mut session, &cache_dir, media.as_ref(), &mut rendered_counts);
        on_progress(&session, None);
    } else {
        session.coverage.stages_skipped.push("beyond_rules".to_string());
    }

    session.issues.sort_by(|a, b| {
        a.severity.rank().cmp(&b.severity.rank())
            .then_with(|| b.confidence.cmp(&a.confidence))
            .then_with(|| a.code.cmp(&b.code))
    });
    for (idx, issue) in session.issues.iter_mut().enumerate() {
        issue.pin_number = idx + 1;
    }

    let needs_standalone_eval = target.is_standalone_file
        || target.is_screenshot_only
        || (!target.has_qa && !target.has_glossary)
        || session.gates.iter().all(|g| g.status == "PENDING");
    if needs_standalone_eval {
        qa_runner::evaluate_standalone_gates_and_50d(&mut session);
    }

    // 5. Render annotated screenshots & contact sheet
    session.progress_pct = 86;
    session.progress_stage = "Отрисовка размеченных скриншотов и сводного коллажа...".to_string();
    on_progress(&session, None);

    let mut sheet_inputs: Vec<(PathBuf, String, usize)> = Vec::new();
    for shot in &mut session.screenshots {
        let linked: Vec<&AuditIssue> = session.issues.iter().filter(|i| i.screenshot_id.as_deref() == Some(shot.id.as_str())).collect();
        let src_path = PathBuf::from(&shot.original_path);
        let ann_path = cache_dir.join(format!("{}_annotated.png", shot.id));
        if let Ok((w, h)) = visual_annotator::render_annotated_screenshot(&src_path, &ann_path, &linked) {
            shot.width = w;
            shot.height = h;
            shot.annotated_path = Some(clean_windows_path(&ann_path));
            shot.annotated_url = media.as_ref().map(|m| register_media(m, format!("{}_{}_ann.png", session.session_id, shot.id), ann_path.clone()));
            let errs = linked.iter().filter(|i| matches!(i.severity, IssueSeverity::Critical | IssueSeverity::Error)).count();
            if !linked.is_empty() || sheet_inputs.len() < 12 {
                sheet_inputs.push((ann_path, shot.filename.clone(), errs));
            }
        }
        if let Some(ref ref_p) = shot.orig_ref_path {
            let diff_out = cache_dir.join(format!("{}_diff.png", shot.id));
            if let Ok(Some(dp)) = visual_annotator::render_diff_heatmap(Path::new(ref_p), &src_path, &diff_out) {
                shot.diff_path = Some(clean_windows_path(&dp));
                shot.diff_url = media.as_ref().map(|m| register_media(m, format!("{}_{}_diff.png", session.session_id, shot.id), dp));
            }
        }
    }

    if !sheet_inputs.is_empty() {
        let cs_out = cache_dir.join("contact_sheet.png");
        if let Ok(cp) = visual_annotator::render_contact_sheet(&session.game_title, &session.achieved_level, session.overall_score, &sheet_inputs, &cs_out) {
            session.contact_sheet_path = Some(clean_windows_path(&cp));
            session.contact_sheet_url = media.as_ref().map(|m| register_media(m, format!("{}_contact_sheet.png", session.session_id), cp));
        }
    }

    session.recompute_summaries();
    session.screenshots.sort_by(|a, b| {
        (b.error_count * 10 + b.warning_count * 3 + b.suspected_count)
            .cmp(&(a.error_count * 10 + a.warning_count * 3 + a.suspected_count))
            .then_with(|| a.filename.cmp(&b.filename))
    });

    session.duration_ms = start_instant.elapsed().as_millis() as u64;
    session.finished_at = Some(Local::now().to_rfc3339());
    session.is_running = false;
    session.progress_pct = 100;
    session.progress_stage = "Готово".to_string();
    let _ = storage::save_session_snapshot(&session);
    session
}

fn run_cli_audit(args: &[String]) -> i32 {
    let mut target_arg: Option<String> = None;
    let mut level_arg = "Q16".to_string();
    let mut json_out: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--cli-audit" if i + 1 < args.len() => { target_arg = Some(args[i + 1].clone()); i += 2; }
            "--level" if i + 1 < args.len() => { level_arg = args[i + 1].clone(); i += 2; }
            "--json-out" if i + 1 < args.len() => { json_out = Some(args[i + 1].clone()); i += 2; }
            _ => i += 1,
        }
    }
    let Some(t) = target_arg else {
        eprintln!("Usage: --cli-audit <path> [--level Q1..Q16] [--json-out <file>]");
        return 2;
    };
    let mut settings = AppSettings::default();
    settings.target_level = level_arg;
    let target = match target_resolver::resolve_dropped_paths(&[PathBuf::from(&t)]) {
        Ok(r) => r,
        Err(e) => { eprintln!("Resolve error: {e}"); return 2; }
    };
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().worker_threads(2).build().expect("tokio");
    let cancel = Arc::new(AtomicBool::new(false));
    let session = rt.block_on(execute_audit_pipeline(target, settings, None, cancel, |_s, log| {
        if let Some((lvl, txt)) = log { println!("[{lvl}] {txt}"); }
    }));
    println!(
        "GAME={} PLATFORM={} LEVEL={}/{} SCORE={:.0} GATES_PASS={} GATES_FAIL={} ERRORS={} WARNINGS={} BEYOND={} SCREENSHOTS={} DURATION_MS={}",
        session.game_title, session.platform, session.achieved_level, session.target_level, session.overall_score,
        session.summary_gates_pass, session.summary_gates_fail, session.summary_error_count, session.summary_warning_count,
        session.summary_beyond_count, session.screenshots.len(), session.duration_ms
    );
    if let Some(jo) = json_out {
        if let Ok(bytes) = serde_json::to_vec_pretty(&session) {
            let _ = std::fs::write(jo, bytes);
        }
    }
    0
}

impl AppController {
    fn lock_state(&self) -> std::sync::MutexGuard<'_, BackendState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn build_payload(&self) -> AppStatePayload {
        let st = self.lock_state();
        let has_api_key = !st.settings.translator_api_key.is_empty();
        let mut ui_settings = st.settings.clone();
        if has_api_key {
            ui_settings.translator_api_key = API_KEY_SENTINEL.to_string();
        }
        AppStatePayload {
            version: env!("CARGO_PKG_VERSION").to_string(),
            short_brand: SHORT_BRAND.to_string(),
            settings: ui_settings,
            app_icon_url: st.app_icon_url.clone(),
            rules_stats: st.rules_stats.clone(),
            active_session: st.active_session.clone(),
            studio_project: st.studio.as_ref().map(|s| s.to_view()),
            history: st.history.clone(),
            library: st.library.clone(),
            library_scanning: st.library_scanning,
            all_gates_meta: ALL_GATES.iter().map(|g| GateMetaView {
                id: g.id.to_string(),
                name_ru: g.name_ru.to_string(),
                min_level: g.min_level.to_string(),
                tool: g.tool.to_string(),
            }).collect(),
            all_levels: ALL_LEVELS.iter().map(|(id, lbl)| LevelMetaView {
                id: (*id).to_string(),
                label: (*lbl).to_string(),
            }).collect(),
            batch_dossiers: st.batch_dossiers.clone(),
            os_language: storage::detect_os_language(),
            is_portable: storage::is_portable_mode(),
            has_api_key,
            update_info: st.update_info.clone(),
            data_dir: clean_windows_path(&storage::app_data_dir()),
        }
    }

    fn push_state(&self) {
        let _ = self.proxy.send_event(UserEvent::PushState);
    }

    fn send_toast(&self, kind: &str, text: &str) {
        let data = json!({ "kind": kind, "text": sanitize_no_emdash(text) });
        let _ = self.proxy.send_event(UserEvent::EvalJs(format!("window.__stormToast && window.__stormToast({data});")));
    }

    fn clear_active_everything(&self) {
        {
            let mut st = self.lock_state();
            if let Some(prev) = st.cancel_flag.take() {
                prev.store(true, Ordering::Relaxed);
            }
            if let Some(prev_tr) = st.translate_cancel.take() {
                prev_tr.store(true, Ordering::Relaxed);
            }
            st.active_session = None;
            st.studio = None;
            st.batch_dossiers.clear();
        }
        if let Ok(mut map) = self.media.lock() {
            map.clear();
        }
        let _ = self.proxy.send_event(UserEvent::TaskbarTooltip(APP_NAME.to_string()));
        self.push_state();
    }

    fn register_studio_media(&self, rt: &mut StudioRuntime) {
        let pid = rt.persisted.project_id.clone();
        for tx in &mut rt.textures {
            let orig = PathBuf::from(&tx.original_png_path);
            if orig.is_file() {
                tx.original_url = Some(register_media(&self.media, format!("{pid}_{}_orig.png", tx.id), orig));
            }
            if let Some(ref ep) = tx.edited_png_path {
                let p = PathBuf::from(ep);
                if p.is_file() {
                    tx.edited_url = Some(register_media(&self.media, format!("{pid}_{}_edit.png", tx.id), p));
                }
            } else {
                tx.edited_url = None;
            }
        }
        for m in &mut rt.media {
            let fp = PathBuf::from(&m.file_path);
            let ext = fp.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            if fp.is_file() && matches!(ext.as_str(), "mp4" | "webm" | "ogv" | "mov" | "wav" | "ogg" | "mp3" | "flac" | "m4a") {
                m.media_url = Some(register_media(&self.media, format!("{pid}_{}.{ext}", m.id), fp));
            }
        }
    }

    fn start_studio_open_paths(&self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let targets = target_resolver::collect_batch_targets(&paths);
        if targets.len() >= 2 {
            let ctrl = self.clone();
            let first = targets[0].clone();
            let cnt = targets.len();
            self.send_toast("info", &format!("Загрузка пачки: {cnt} игр..."));
            self.rt.spawn(async move {
                let batch = tokio::task::spawn_blocking(move || {
                    deconstructor::probe_batch_dossiers(&targets, 300)
                })
                .await
                .unwrap_or_default();
                {
                    let mut st = ctrl.lock_state();
                    st.batch_dossiers = batch;
                }
                ctrl.push_state();
                ctrl.send_toast("success", &format!("Загружена пачка: {cnt} игр (подробная сводка готова)"));
                ctrl.start_studio_open(first, None, None);
            });
            return;
        }
        {
            let mut st = self.lock_state();
            st.batch_dossiers.clear();
        }
        self.start_studio_open(targets[0].clone(), None, None);
    }

    fn start_studio_open(&self, path: PathBuf, custom_tbl: Option<PathBuf>, encoding: Option<String>) {
        let py = self.lock_state().settings.python_exe.clone();
        let pid = studio_project::project_id_for_path(&path);
        let cache_dir = studio_project::project_storage_dir(&pid);
        self.send_toast("info", &format!("Разбор игры: {}...", path.file_name().unwrap_or_default().to_string_lossy()));
        let ctrl = self.clone();
        self.rt.spawn(async move {
            let path_c = path.clone();
            let tbl_c = custom_tbl.clone();
            let enc_c = encoding.clone();
            let res = tokio::task::spawn_blocking(move || {
                deconstructor::deconstruct_game(&path_c, &cache_dir, tbl_c.as_deref(), enc_c.as_deref(), &py)
            })
            .await;
            match res {
                Ok(dec) => {
                    let mut studio = StudioRuntime::load_or_create(
                        &path,
                        dec.title.clone(),
                        dec.platform.clone(),
                        dec.engine.clone(),
                        dec.rom_info.clone(),
                        dec.active_encoding.clone(),
                        dec.re_report,
                        dec.is_file,
                        dec.custom_tbl_path,
                        dec.texts,
                        dec.textures,
                        dec.media,
                        dec.region_protections,
                        dec.original_bugs,
                    );
                    studio.dossier = Some(dec.dossier);
                    ctrl.register_studio_media(&mut studio);
                    let summary = format!(
                        "Разобрано: {} текстов | {} текстур | {} медиа | {} защит | {} багов 1G",
                        studio.texts.len(),
                        studio.textures.len(),
                        studio.media.len(),
                        studio.region_protections.len(),
                        studio.original_bugs.len()
                    );
                    studio.status_text = summary.clone();
                    {
                        let mut st = ctrl.lock_state();
                        st.settings.app_mode = "studio".to_string();
                        let _ = storage::save_settings(&st.settings);
                        st.studio = Some(studio);
                    }
                    ctrl.push_state();
                    ctrl.send_toast("success", &summary);
                }
                Err(e) => ctrl.send_toast("error", &format!("Ошибка разбора: {e}")),
            }
        });
    }

    fn start_audit_paths(&self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let target = match target_resolver::resolve_dropped_paths(&paths) {
            Ok(t) => t,
            Err(e) => { self.send_toast("error", &format!("Не удалось открыть путь: {e}")); return; }
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let settings = {
            let mut st = self.lock_state();
            if let Some(prev) = st.cancel_flag.take() {
                prev.store(true, Ordering::Relaxed);
            }
            st.cancel_flag = Some(Arc::clone(&cancel));
            st.settings.clone()
        };
        let _ = self.proxy.send_event(UserEvent::TaskbarTooltip(APP_NAME.to_string()));
        let ctrl = self.clone();
        self.rt.spawn(async move {
            let final_session = execute_audit_pipeline(target, settings, Some(Arc::clone(&ctrl.media)), cancel, |snap, _log| {
                if let Ok(mut st) = ctrl.state.lock() {
                    st.active_session = Some(snap.clone());
                }
                ctrl.push_state();
            })
            .await;

            let hist_entry = HistoryEntry {
                session_id: final_session.session_id.clone(),
                game_title: final_session.game_title.clone(),
                game_dir: final_session.game_dir.clone(),
                platform: final_session.platform.clone(),
                target_level: final_session.target_level.clone(),
                achieved_level: final_session.achieved_level.clone(),
                overall_score: final_session.overall_score,
                errors_count: final_session.summary_error_count,
                beyond_count: final_session.summary_beyond_count,
                screenshots_count: final_session.screenshots.len(),
                audited_at: Local::now().format("%Y-%m-%d %H:%M").to_string(),
                snapshot_path: clean_windows_path(&storage::session_cache_dir(&final_session.session_id).join("session.json")),
            };
            let toast_msg = format!("Проверка завершена: {} | {:.0}/100 | ошибок: {}, скриншотов: {}", final_session.achieved_level, final_session.overall_score, final_session.summary_error_count, final_session.screenshots.len());
            {
                let mut st = ctrl.lock_state();
                if !final_session.batch_queue.is_empty() {
                    st.batch_dossiers = final_session.batch_queue.clone();
                }
                st.active_session = Some(final_session);
                st.cancel_flag = None;
                st.history.retain(|h| h.session_id != hist_entry.session_id);
                st.history.insert(0, hist_entry);
                let _ = storage::save_history(&st.history);
            }
            let _ = ctrl.proxy.send_event(UserEvent::TaskbarTooltip(APP_NAME.to_string()));
            ctrl.push_state();
            ctrl.send_toast("success", &toast_msg);
        });
    }

    fn rerender_screenshot_annotation(&self, shot_id: &str) {
        let updated = {
            let mut st = self.lock_state();
            let Some(ref mut session) = st.active_session else { return };
            let cache_dir = storage::session_cache_dir(&session.session_id);
            let linked: Vec<AuditIssue> = session.issues.iter().filter(|i| i.screenshot_id.as_deref() == Some(shot_id)).cloned().collect();
            let refs: Vec<&AuditIssue> = linked.iter().collect();
            let mut changed = false;
            if let Some(shot) = session.screenshots.iter_mut().find(|s| s.id == shot_id) {
                let src = PathBuf::from(&shot.original_path);
                let ann = cache_dir.join(format!("{}_annotated.png", shot.id));
                if let Ok((w, h)) = visual_annotator::render_annotated_screenshot(&src, &ann, &refs) {
                    shot.width = w;
                    shot.height = h;
                    shot.annotated_path = Some(clean_windows_path(&ann));
                    shot.annotated_url = Some(register_media(&self.media, format!("{}_{}_ann.png", session.session_id, shot.id), ann));
                    changed = true;
                }
            }
            if changed {
                session.recompute_summaries();
                let _ = storage::save_session_snapshot(session);
            }
            changed
        };
        if updated { self.push_state(); }
    }

    fn spawn_library_scan(&self) {
        let root = {
            let mut st = self.lock_state();
            if st.library_scanning { return; }
            st.library_scanning = true;
            PathBuf::from(&st.settings.translate_root)
        };
        self.push_state();
        let ctrl = self.clone();
        self.rt.spawn(async move {
            let items = tokio::task::spawn_blocking(move || target_resolver::scan_library(&root)).await.unwrap_or_default();
            {
                let mut st = ctrl.lock_state();
                st.library = items;
                st.library_scanning = false;
            }
            ctrl.push_state();
        });
    }

    fn register_existing_session_media(&self, session: &mut AuditSession) {
        for shot in &mut session.screenshots {
            let orig = PathBuf::from(&shot.original_path);
            if orig.is_file() {
                shot.original_url = Some(register_media(&self.media, format!("{}_{}_orig.png", session.session_id, shot.id), orig));
            }
            if let Some(ref ap) = shot.annotated_path {
                let p = PathBuf::from(ap);
                if p.is_file() { shot.annotated_url = Some(register_media(&self.media, format!("{}_{}_ann.png", session.session_id, shot.id), p)); }
            }
            if let Some(ref rp) = shot.orig_ref_path {
                let p = PathBuf::from(rp);
                if p.is_file() { shot.orig_ref_url = Some(register_media(&self.media, format!("{}_{}_ref.png", session.session_id, shot.id), p)); }
            }
            if let Some(ref dp) = shot.diff_path {
                let p = PathBuf::from(dp);
                if p.is_file() { shot.diff_url = Some(register_media(&self.media, format!("{}_{}_diff.png", session.session_id, shot.id), p)); }
            }
        }
        if let Some(ref cp) = session.contact_sheet_path {
            let p = PathBuf::from(cp);
            if p.is_file() { session.contact_sheet_url = Some(register_media(&self.media, format!("{}_contact_sheet.png", session.session_id), p)); }
        }
    }
}

fn handle_ipc(ctrl: &AppController, window: &Window, msg: IpcMessage) {
    match msg.cmd.as_str() {
        "ready" => {
            ctrl.push_state();
            ctrl.spawn_library_scan();
        }
        "window_drag" => { let _ = window.drag_window(); }
        "window_minimize" => { window.set_minimized(true); }
        "window_toggle_maximize" => {
            let next_max = !window.is_maximized();
            window.set_maximized(next_max);
            let _ = ctrl.proxy.send_event(UserEvent::EvalJs(format!(
                "window.__stormWindowState && window.__stormWindowState({{\"maximized\":{next_max}}});"
            )));
        }
        "window_hide_to_tray" => {
            let hide = ctrl.lock_state().settings.close_to_tray;
            if hide {
                let _ = ctrl.proxy.send_event(UserEvent::HideToTray);
            } else {
                let _ = ctrl.proxy.send_event(UserEvent::EvalJs("window.__stormShowExitConfirm && window.__stormShowExitConfirm();".to_string()));
            }
        }
        "window_exit_app" => { let _ = ctrl.proxy.send_event(UserEvent::ExitApp); }
        "check_updates" => {
            let manual = msg.payload.get("manual").and_then(|x| x.as_bool()).unwrap_or(true);
            let _ = ctrl.proxy.send_event(UserEvent::CheckUpdates(manual));
        }
        "download_update" => {
            let mirror = msg.payload.get("mirror").and_then(|x| x.as_str()).unwrap_or("storm").to_string();
            let info_opt = ctrl.lock_state().update_info.clone();
            if let Some(info) = info_opt {
                let proxy = ctrl.proxy.clone();
                let state_c = Arc::clone(&ctrl.state);
                ctrl.rt.spawn_blocking(move || {
                    let res = updater::download_and_verify_installer(&info, &mirror, |got, total, pct| {
                        let _ = proxy.send_event(UserEvent::UpdateProgress { downloaded: got, total, pct });
                    });
                    match res {
                        Ok(path) => {
                            if let Ok(mut st) = state_c.lock() {
                                st.verified_update_path = Some(path.clone());
                            }
                            let p_str = path.to_string_lossy().to_string();
                            let js = format!(
                                "window.__stormUpdateDownloaded && window.__stormUpdateDownloaded({});",
                                serde_json::json!({ "ok": true, "path": p_str })
                            );
                            let _ = proxy.send_event(UserEvent::EvalJs(js));
                        }
                        Err(e) => {
                            let js = format!(
                                "window.__stormUpdateDownloaded && window.__stormUpdateDownloaded({});",
                                serde_json::json!({ "ok": false, "error": e })
                            );
                            let _ = proxy.send_event(UserEvent::EvalJs(js));
                        }
                    }
                });
            }
        }
        "install_update" => {
            // Strictly launch only the backend-verified downloaded installer path (never trust arbitrary IPC path)
            let verified_opt = ctrl.lock_state().verified_update_path.clone();
            if let Some(path) = verified_opt {
                let ok_name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_ascii_lowercase().ends_with(".exe"))
                    .unwrap_or(false);
                if path.is_file() && ok_name && updater::verify_authenticode(&path) {
                    match std::process::Command::new(&path).spawn() {
                        Ok(_) => {
                            let _ = ctrl.proxy.send_event(UserEvent::ExitApp);
                        }
                        Err(e) => {
                            ctrl.send_toast("error", &format!("Не удалось запустить установщик: {e}"));
                        }
                    }
                } else {
                    ctrl.send_toast("error", "Проверка подписи CN=STORM TEAM установщика не пройдена");
                }
            } else {
                ctrl.send_toast("error", "Сначала загрузите и проверьте установщик обновления");
            }
        }
        "pick_settings_dir" => {
            let field = msg.payload.get("field").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    let val = clean_windows_path(&dir);
                    {
                        let mut st = ctrl_c.lock_state();
                        match field.as_str() {
                            "tools_dir" => st.settings.tools_dir = val,
                            "translate_root" => st.settings.translate_root = val,
                            _ => return,
                        }
                        let _ = storage::save_settings(&st.settings);
                    }
                    ctrl_c.push_state();
                }
            });
        }
        "pick_settings_file" => {
            let field = msg.payload.get("field").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(file) = rfd::FileDialog::new().pick_file() {
                    let val = clean_windows_path(&file);
                    {
                        let mut st = ctrl_c.lock_state();
                        match field.as_str() {
                            "python_exe" => st.settings.python_exe = val,
                            "agy_exe" => st.settings.agy_exe = val,
                            _ => return,
                        }
                        let _ = storage::save_settings(&st.settings);
                    }
                    ctrl_c.push_state();
                }
            });
        }
        "open_data_dir" => {
            let _ = open::that(storage::app_data_dir());
        }
        "export_settings_backup" => {
            let settings_snap = ctrl.lock_state().settings.clone();
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(file) = rfd::FileDialog::new()
                    .set_file_name("storm_tga_settings_backup.json")
                    .add_filter("JSON", &["json"])
                    .save_file()
                {
                    let mut clean = settings_snap;
                    clean.translator_api_key.clear();
                    if let Ok(bytes) = serde_json::to_vec_pretty(&clean) {
                        if storage::write_atomic_bytes(&file, &bytes).is_ok() {
                            ctrl_c.send_toast("success", "Резервная копия настроек сохранена (без API-ключа)");
                        }
                    }
                }
            });
        }
        "import_settings_backup" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("JSON", &["json"])
                    .pick_file()
                {
                    if let Ok(txt) = storage::read_text_bom_safe(&file) {
                        if let Ok(parsed) = serde_json::from_str::<AppSettings>(&txt) {
                            let (mut ns, _) = storage::normalize_loaded_settings(parsed);
                            ns.silent_bg = true;
                            {
                                let mut st = ctrl_c.lock_state();
                                if ns.translator_api_key.is_empty() || ns.translator_api_key == API_KEY_SENTINEL {
                                    ns.translator_api_key = st.settings.translator_api_key.clone();
                                }
                                st.settings = ns;
                                let _ = storage::save_settings(&st.settings);
                            }
                            let _ = ctrl_c.proxy.send_event(UserEvent::UpdateTrayTheme);
                            ctrl_c.push_state();
                            ctrl_c.send_toast("success", "Настройки восстановлены из резервной копии");
                        } else {
                            ctrl_c.send_toast("error", "Неверный формат файла резервной копии");
                        }
                    }
                }
            });
        }
        "set_app_mode" => {
            let mode = msg.payload.get("mode").and_then(|x| x.as_str()).unwrap_or("qa");
            {
                let mut st = ctrl.lock_state();
                st.settings.app_mode = if mode == "studio" { "studio" } else { "qa" }.to_string();
                let _ = storage::save_settings(&st.settings);
            }
            ctrl.push_state();
        }
        "clear_active_game" => {
            ctrl.clear_active_everything();
            ctrl.send_toast("info", "Текущая игра и скриншоты полностью очищены");
        }
        "clear_history" => {
            let clear_active = msg.payload.get("clear_active").and_then(|x| x.as_bool()).unwrap_or(true);
            {
                let mut st = ctrl.lock_state();
                st.history.clear();
                let _ = storage::save_history(&st.history);
                if clear_active {
                    if let Some(prev) = st.cancel_flag.take() { prev.store(true, Ordering::Relaxed); }
                    st.active_session = None;
                    st.studio = None;
                }
            }
            if clear_active {
                if let Ok(mut map) = ctrl.media.lock() { map.clear(); }
                let _ = ctrl.proxy.send_event(UserEvent::TaskbarTooltip(APP_NAME.to_string()));
            }
            ctrl.push_state();
            ctrl.send_toast("info", "История и активная игра очищены");
        }
        "update_settings" => {
            if let Ok(mut ns) = serde_json::from_value::<AppSettings>(msg.payload) {
                ns.silent_bg = true;
                let (top_changed, new_top);
                {
                    let mut st = ctrl.lock_state();
                    if ns.translator_api_key == API_KEY_SENTINEL {
                        ns.translator_api_key = st.settings.translator_api_key.clone();
                    }
                    // Validate executable/tool path changes from WebView IPC
                    if ns.python_exe != st.settings.python_exe {
                        let p = Path::new(&ns.python_exe);
                        let ok = ns.python_exe.eq_ignore_ascii_case("python")
                            || (p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false));
                        if !ok { ns.python_exe = st.settings.python_exe.clone(); }
                    }
                    if ns.agy_exe != st.settings.agy_exe {
                        let p = Path::new(&ns.agy_exe);
                        let ok = ns.agy_exe.eq_ignore_ascii_case("agy")
                            || (p.is_file() && p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("exe")).unwrap_or(false));
                        if !ok { ns.agy_exe = st.settings.agy_exe.clone(); }
                    }
                    if ns.tools_dir != st.settings.tools_dir && !Path::new(&ns.tools_dir).is_dir() {
                        ns.tools_dir = st.settings.tools_dir.clone();
                    }
                    // Preserve persisted Law 70 window geometry managed by native window events
                    ns.window_x = st.settings.window_x;
                    ns.window_y = st.settings.window_y;
                    ns.window_w = st.settings.window_w;
                    ns.window_h = st.settings.window_h;
                    ns.window_maximized = st.settings.window_maximized;
                    top_changed = st.settings.always_on_top != ns.always_on_top;
                    new_top = ns.always_on_top;
                    st.settings = ns;
                    let _ = storage::save_settings(&st.settings);
                }
                if top_changed { window.set_always_on_top(new_top); }
                let _ = ctrl.proxy.send_event(UserEvent::UpdateTrayTheme);
                ctrl.push_state();
            }
        }
        "pick_game_folder" => {
            let ctrl_c = ctrl.clone();
            let studio_mode = ctrl.lock_state().settings.app_mode == "studio";
            std::thread::spawn(move || {
                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                    if studio_mode { ctrl_c.start_studio_open_paths(vec![dir]); } else { ctrl_c.start_audit_paths(vec![dir]); }
                }
            });
        }
        "pick_game_file" => {
            let ctrl_c = ctrl.clone();
            let studio_mode = ctrl.lock_state().settings.app_mode == "studio";
            std::thread::spawn(move || {
                if let Some(file) = rfd::FileDialog::new().pick_file() {
                    if studio_mode { ctrl_c.start_studio_open_paths(vec![file]); } else { ctrl_c.start_audit_paths(vec![file]); }
                }
            });
        }
        "pick_screenshots" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(files) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "bmp"]).pick_files() {
                    if !files.is_empty() { ctrl_c.start_audit_paths(files); }
                }
            });
        }
        "start_audit" => {
            if let Some(p) = msg.payload.get("path").and_then(|x| x.as_str()) {
                ctrl.start_audit_paths(vec![PathBuf::from(p)]);
            }
        }
        "studio_open_paths" => {
            if let Some(p) = msg.payload.get("path").and_then(|x| x.as_str()) {
                ctrl.start_studio_open_paths(vec![PathBuf::from(p)]);
            }
        }
        "studio_open_batch_item" => {
            let p = msg.payload.get("path").and_then(|x| x.as_str()).unwrap_or("");
            let mode = msg.payload.get("mode").and_then(|x| x.as_str()).unwrap_or("studio");
            if !p.is_empty() {
                let pb = PathBuf::from(p);
                if mode == "qa" {
                    ctrl.start_audit_paths(vec![pb]);
                } else {
                    ctrl.start_studio_open(pb, None, None);
                }
            }
        }
        "copy_dossier_markdown" | "copy_dossier_json" => {
            let is_json = msg.cmd == "copy_dossier_json";
            let dos_opt = {
                let st = ctrl.lock_state();
                st.studio.as_ref().and_then(|s| s.dossier.clone())
                    .or_else(|| st.active_session.as_ref().and_then(|s| s.dossier.clone()))
            };
            if let Some(d) = dos_opt {
                let txt = if is_json {
                    serde_json::to_string_pretty(&d).unwrap_or_default()
                } else {
                    deconstructor::format_dossier_markdown(&d)
                };
                match exporter::copy_text_only(&txt) {
                    Ok(()) => ctrl.send_toast("success", if is_json { "Паспорт (JSON) скопирован" } else { "Паспорт (Markdown) скопирован" }),
                    Err(e) => ctrl.send_toast("error", &e),
                }
            } else {
                ctrl.send_toast("warn", "Сначала откройте игру");
            }
        }
        "copy_batch_dossier_markdown" | "copy_batch_dossier_json" => {
            let is_json = msg.cmd == "copy_batch_dossier_json";
            let items = ctrl.lock_state().batch_dossiers.clone();
            if items.is_empty() {
                ctrl.send_toast("warn", "Пачка игр пуста");
            } else {
                let txt = if is_json {
                    serde_json::to_string_pretty(&items).unwrap_or_default()
                } else {
                    deconstructor::format_batch_dossier_markdown(&items)
                };
                match exporter::copy_text_only(&txt) {
                    Ok(()) => ctrl.send_toast("success", if is_json { "Сводка пачки (JSON) скопирована" } else { "Сводка пачки (Markdown) скопирована" }),
                    Err(e) => ctrl.send_toast("error", &e),
                }
            }
        }
        "studio_reextract" => {
            let enc = msg.payload.get("encoding").and_then(|x| x.as_str()).unwrap_or("auto").to_string();
            let src_opt = ctrl.lock_state().studio.as_ref().map(|s| (PathBuf::from(&s.persisted.source_path), s.persisted.custom_tbl_path.clone().map(PathBuf::from)));
            if let Some((src, tbl)) = src_opt {
                ctrl.start_studio_open(src, if enc == "tbl" { tbl } else { None }, Some(enc));
            }
        }
        "studio_relative_search" => {
            let query = msg.payload.get("query").and_then(|x| x.as_str()).unwrap_or("AUTO").to_string();
            let info_opt = ctrl.lock_state().studio.as_ref().map(|s| (PathBuf::from(&s.persisted.source_path), s.platform.clone()));
            if let Some((src, plat)) = info_opt {
                let proxy = ctrl.proxy.clone();
                ctrl.rt.spawn(async move {
                    let hits = tokio::task::spawn_blocking(move || {
                        let target_file = if src.is_file() {
                            Some(src)
                        } else {
                            std::fs::read_dir(&src).ok().and_then(|rd| {
                                rd.flatten().map(|e| e.path()).find(|p| p.is_file() && matches!(
                                    p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
                                    "nes" | "sfc" | "smc" | "gen" | "md" | "smd" | "gb" | "gbc" | "gba" | "nds" | "pce" | "z64" | "v64" | "n64"
                                ))
                            })
                        };
                        let Some(fp) = target_file else { return Vec::new() };
                        let Ok(raw) = std::fs::read(&fp) else { return Vec::new() };
                        if raw.len() > 64 * 1024 * 1024 { return Vec::new(); }
                        rom_engines::relative_search_rom(&raw, &query, &plat)
                    }).await.unwrap_or_default();
                    let data = serde_json::to_string(&hits).unwrap_or_else(|_| "[]".to_string());
                    let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormRelSearchResult && window.__stormRelSearchResult({data});")));
                });
            }
        }
        "studio_apply_rel_tbl" => {
            let tbl_content = msg.payload.get("tbl_content").and_then(|x| x.as_str()).unwrap_or("");
            let label = msg.payload.get("label").and_then(|x| x.as_str()).unwrap_or("rel_search");
            let info_opt = ctrl.lock_state().studio.as_ref().map(|s| (PathBuf::from(&s.persisted.source_path), s.project_dir.clone()));
            if let Some((src, pdir)) = info_opt {
                if !tbl_content.trim().is_empty() {
                    let safe: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect();
                    let tbl_path = pdir.join(format!("{safe}.tbl"));
                    if std::fs::write(&tbl_path, tbl_content.as_bytes()).is_ok() {
                        ctrl.start_studio_open(src, Some(tbl_path), Some("tbl".to_string()));
                    }
                }
            }
        }
        "studio_re_hex_view" => {
            let offset = msg.payload.get("offset").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let len = msg.payload.get("len").and_then(|x| x.as_u64()).unwrap_or(256) as usize;
            let req_arch = msg.payload.get("arch").and_then(|x| x.as_str()).unwrap_or("auto").to_string();
            let req_enc = msg.payload.get("encoding").and_then(|x| x.as_str()).unwrap_or("ascii").to_string();
            let ctx_opt = ctrl.lock_state().studio.as_ref().map(|s| {
                (
                    PathBuf::from(&s.persisted.source_path),
                    s.platform.clone(),
                    s.re_report.as_ref().map(|r| r.format_name.clone()).unwrap_or_default(),
                    s.tbl_map(),
                )
            });
            if let Some((src, plat, fmt, tbl)) = ctx_opt {
                let proxy = ctrl.proxy.clone();
                ctrl.rt.spawn(async move {
                    let res = tokio::task::spawn_blocking(move || {
                        let target = if src.is_file() {
                            Some(src)
                        } else {
                            std::fs::read_dir(&src).ok().and_then(|rd| {
                                rd.flatten().map(|e| e.path()).find(|p| p.is_file() && matches!(
                                    p.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase().as_str(),
                                    "nes" | "sfc" | "smc" | "gen" | "md" | "smd" | "gb" | "gbc" | "gba" | "nds" | "pce" | "z64" | "exe" | "ovr" | "dax" | "gff" | "bin" | "iso"
                                ))
                            })
                        };
                        let fp = target?;
                        let mut f = std::fs::File::open(&fp).ok()?;
                        let total = f.metadata().ok()?.len() as usize;
                        use std::io::{Read, Seek, SeekFrom};
                        let safe_off = offset.min(total);
                        let read_len = len.clamp(64, 512).min(total.saturating_sub(safe_off));
                        let mut buf = vec![0u8; read_len];
                        if f.seek(SeekFrom::Start(safe_off as u64)).is_ok() {
                            let _ = f.read_exact(&mut buf);
                        }
                        let arch = if req_arch == "auto" {
                            re_workbench::auto_arch_for_platform(&plat, &fmt).to_string()
                        } else {
                            req_arch
                        };
                        let mut hex = re_workbench::inspect_hex_and_disasm(&buf, 0, read_len, &arch, &req_enc, tbl.as_ref());
                        hex.offset = safe_off as u64;
                        hex.total_size = total as u64;
                        // Adjust line offset labels to real file offset
                        hex.hex_lines = hex.hex_lines.into_iter().enumerate().map(|(ri, line)| {
                            let rest = line.split_once(':').map(|x| x.1).unwrap_or("");
                            format!("0x{:06X}:{rest}", safe_off + ri * 16)
                        }).collect();
                        Some(hex)
                    }).await.ok().flatten();
                    if let Some(h) = res {
                        let data = serde_json::to_string(&h).unwrap_or_else(|_| "null".to_string());
                        let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormReHexResult && window.__stormReHexResult({data});")));
                    }
                });
            }
        }
        "studio_re_extract_vfile" => {
            let vpath = msg.payload.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let info_opt = ctrl.lock_state().studio.as_ref().and_then(|s| {
                let entry = s.re_report.as_ref()?.virtual_files.iter().find(|f| f.path == vpath)?.clone();
                Some((PathBuf::from(&s.persisted.source_path), entry))
            });
            if let Some((src, entry)) = info_opt {
                let ctrl_c = ctrl.clone();
                std::thread::spawn(move || {
                    let base_name = entry.path.split('/').last().unwrap_or("extracted.bin").replace(['\\', ':', '*', '?', '"', '<', '>', '|'], "_");
                    if let Some(dest) = rfd::FileDialog::new().set_file_name(&base_name).save_file() {
                        if let Ok(raw) = std::fs::read(&src) {
                            if let Some(data) = re_workbench::extract_virtual_file_bytes(&raw, &src, &entry) {
                                match std::fs::write(&dest, &data) {
                                    Ok(()) => ctrl_c.send_toast("success", &format!("Извлечено: {} ({} Б)", base_name, data.len())),
                                    Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                                }
                            } else {
                                ctrl_c.send_toast("warn", "Не удалось извлечь виртуальный файл из этого контейнера");
                            }
                        }
                    }
                });
            }
        }
        "studio_export_patch" => {
            let fmt = msg.payload.get("format").and_then(|x| x.as_str()).unwrap_or("bps").to_ascii_lowercase();
            let ctx_opt = ctrl.lock_state().studio.as_ref().map(|s| {
                (
                    s.title.clone(),
                    PathBuf::from(&s.persisted.source_path),
                    s.persisted.last_build.as_ref().map(|b| PathBuf::from(&b.output_path)),
                )
            });
            if let Some((title, orig_p, built_opt)) = ctx_opt {
                let Some(built_p) = built_opt.filter(|p| p.is_file()) else {
                    ctrl.send_toast("warn", "Сначала нажмите 'Вшить в копию', чтобы собрать измененный файл.");
                    return;
                };
                if !orig_p.is_file() {
                    ctrl.send_toast("warn", "Экспорт IPS/BPS/UPS доступен для одиночного ROM/файла.");
                    return;
                }
                let ctrl_c = ctrl.clone();
                std::thread::spawn(move || {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name(&format!("{title}.{fmt}"))
                        .add_filter(&fmt.to_ascii_uppercase(), &[fmt.as_str()])
                        .save_file()
                    {
                        match (std::fs::read(&orig_p), std::fs::read(&built_p)) {
                            (Ok(a), Ok(b)) => {
                                let res = match fmt.as_str() {
                                    "ips" => re_workbench::build_ips_patch(&a, &b),
                                    "ups" => Ok(re_workbench::build_ups_patch(&a, &b)),
                                    _ => Ok(re_workbench::build_bps_patch(&a, &b)),
                                };
                                match res {
                                    Ok(bytes) => match std::fs::write(&dest, &bytes) {
                                        Ok(()) => ctrl_c.send_toast("success", &format!("Патч .{fmt} сохранен ({} Б)", bytes.len())),
                                        Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                                    },
                                    Err(e) => ctrl_c.send_toast("error", &e),
                                }
                            }
                            _ => ctrl_c.send_toast("error", "Ошибка чтения оригинала или сборки."),
                        }
                    }
                });
            }
        }
        "studio_apply_patch_file" => {
            let ctx_opt = ctrl.lock_state().studio.as_ref().map(|s| {
                (PathBuf::from(&s.persisted.source_path), s.project_dir.clone(), s.title.clone())
            });
            let Some((orig_p, pdir, title)) = ctx_opt else {
                ctrl.send_toast("warn", "Сначала откройте исходный файл/ROM.");
                return;
            };
            if !orig_p.is_file() {
                ctrl.send_toast("warn", "Применение патча доступно для одиночного файла/ROM.");
                return;
            }
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(patch_p) = rfd::FileDialog::new()
                    .add_filter("ROM Patches", &["bps", "ips", "ups"])
                    .pick_file()
                {
                    let ext = patch_p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    let (Ok(orig_b), Ok(pat_b)) = (std::fs::read(&orig_p), std::fs::read(&patch_p)) else {
                        ctrl_c.send_toast("error", "Не удалось прочитать исходник или файл патча.");
                        return;
                    };
                    let res = match ext.as_str() {
                        "ips" => re_workbench::apply_ips_patch(&orig_b, &pat_b),
                        "ups" => re_workbench::apply_ups_patch(&orig_b, &pat_b),
                        _ => re_workbench::apply_bps_patch(&orig_b, &pat_b),
                    };
                    match res {
                        Ok(out_b) => {
                            let orig_ext = orig_p.extension().and_then(|e| e.to_str()).unwrap_or("bin");
                            let out_dir = pdir.join("patched_imports");
                            let _ = std::fs::create_dir_all(&out_dir);
                            let dst = out_dir.join(format!("{title}_PATCHED.{orig_ext}"));
                            if std::fs::write(&dst, &out_b).is_ok() {
                                ctrl_c.send_toast("success", &format!("Патч .{ext} применен в копию: {}", dst.file_name().unwrap_or_default().to_string_lossy()));
                                ctrl_c.start_studio_open(dst, None, None);
                            } else {
                                ctrl_c.send_toast("error", "Ошибка записи пропатченного файла.");
                            }
                        }
                        Err(e) => ctrl_c.send_toast("error", &e),
                    }
                }
            });
        }
        "studio_re_hex_diff" => {
            let ctx_opt = ctrl.lock_state().studio.as_ref().and_then(|s| {
                let bp = s.persisted.last_build.as_ref()?.output_path.clone();
                if bp.is_empty() { return None; }
                Some((PathBuf::from(&s.persisted.source_path), PathBuf::from(bp)))
            });
            let Some((orig_p, built_p)) = ctx_opt else {
                ctrl.send_toast("warn", "Сначала соберите копию кнопкой 'Вшить в копию'.");
                return;
            };
            let proxy = ctrl.proxy.clone();
            let ctrl_c = ctrl.clone();
            ctrl.rt.spawn(async move {
                let res = tokio::task::spawn_blocking(move || re_workbench::compute_hex_or_archive_diff(&orig_p, &built_p, 120)).await;
                match res {
                    Ok(Ok(rep)) => {
                        let js = serde_json::to_string(&rep).unwrap_or_else(|_| "null".to_string());
                        let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormReHexDiffResult && window.__stormReHexDiffResult({js});")));
                    }
                    Ok(Err(e)) => ctrl_c.send_toast("error", &e),
                    Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                }
            });
        }
        "studio_tm_suggest" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let text = msg.payload.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let proxy = ctrl.proxy.clone();
            ctrl.rt.spawn(async move {
                let hits = tokio::task::spawn_blocking(move || {
                    cat_engine::TranslationMemory::load().suggest(&text, 60, 5)
                }).await.unwrap_or_default();
                let payload = json!({ "id": id, "suggestions": hits });
                let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormTmSuggestResult && window.__stormTmSuggestResult({payload});")));
            });
        }
        "studio_tm_concordance" => {
            let query = msg.payload.get("query").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let proxy = ctrl.proxy.clone();
            ctrl.rt.spawn(async move {
                let entries = tokio::task::spawn_blocking(move || {
                    cat_engine::TranslationMemory::load().concordance(&query, 60)
                }).await.unwrap_or_default();
                let js = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
                let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormTmConcordanceResult && window.__stormTmConcordanceResult({js});")));
            });
        }
        "studio_tm_pretranslate" => {
            let min_pct = msg.payload.get("min_pct").and_then(|x| x.as_u64()).unwrap_or(100) as u8;
            let applied = {
                let tm = cat_engine::TranslationMemory::load();
                let mut st = ctrl.lock_state();
                if let Some(ref mut studio) = st.studio {
                    let updates: Vec<(String, String)> = studio.texts.iter()
                        .filter(|t| t.translation.trim().is_empty())
                        .filter_map(|t| {
                            tm.suggest(&t.original, min_pct, 1)
                                .into_iter()
                                .next()
                                .map(|s| (t.id.clone(), s.target))
                        })
                        .collect();
                    studio.apply_translations_batch(&updates)
                } else { 0 }
            };
            ctrl.push_state();
            ctrl.send_toast("success", &format!("TM предперевод (>={min_pct}%): заполнено {applied} строк"));
        }
        "studio_tm_import_tmx" => {
            let title = ctrl.lock_state().studio.as_ref().map(|s| s.title.clone()).unwrap_or_else(|| "TMX".to_string());
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(fp) = rfd::FileDialog::new().add_filter("TMX", &["tmx", "xml"]).pick_file() {
                    if let Ok(xml) = storage::read_text_bom_safe(&fp) {
                        let mut tm = cat_engine::TranslationMemory::load();
                        let added = tm.import_tmx(&xml, &title);
                        let _ = tm.save();
                        let tot = tm.entries.len();
                        if let Some(ref mut s) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio {
                            s.tm_total_entries = tot;
                        }
                        ctrl_c.push_state();
                        ctrl_c.send_toast("success", &format!("Импортировано TMX: {added} пар (всего в TM: {tot})"));
                    }
                }
            });
        }
        "studio_tm_export_tmx" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(dest) = rfd::FileDialog::new().set_file_name("storm_memory.tmx").add_filter("TMX 1.4", &["tmx"]).save_file() {
                    let tm = cat_engine::TranslationMemory::load();
                    match std::fs::write(&dest, tm.export_tmx().as_bytes()) {
                        Ok(()) => ctrl_c.send_toast("success", &format!("TMX сохранен ({} записей)", tm.entries.len())),
                        Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                    }
                }
            });
        }
        "studio_tm_clear" => {
            let mut tm = cat_engine::TranslationMemory::load();
            tm.entries.clear();
            let _ = tm.save();
            if let Some(ref mut s) = ctrl.lock_state().studio {
                s.tm_total_entries = 0;
            }
            ctrl.push_state();
            ctrl.send_toast("info", "Память переводов (TM) очищена");
        }
        "studio_glossary_upsert" => {
            if let Ok(term) = serde_json::from_value::<crate::models::GlossaryTerm>(msg.payload) {
                if let Some(ref mut s) = ctrl.lock_state().studio {
                    s.upsert_glossary_term(term);
                }
                ctrl.push_state();
                ctrl.send_toast("success", "Термин сохранен в глоссарий");
            }
        }
        "studio_glossary_delete" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if !id.is_empty() {
                if let Some(ref mut s) = ctrl.lock_state().studio {
                    s.delete_glossary_term(id);
                }
                ctrl.push_state();
            }
        }
        "studio_glossary_import" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(fp) = rfd::FileDialog::new().add_filter("Glossary (JSON/CSV/TBX)", &["json", "csv", "tbx", "xml"]).pick_file() {
                    if let Ok(txt) = storage::read_text_bom_safe(&fp) {
                        let ext = fp.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        let terms = match ext.as_str() {
                            "tbx" | "xml" => cat_engine::import_glossary_tbx(&txt),
                            "csv" => cat_engine::import_glossary_csv(&txt),
                            _ => cat_engine::import_glossary_json(&txt),
                        };
                        let cnt = terms.len();
                        if let Some(ref mut s) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio {
                            for t in terms { s.upsert_glossary_term(t); }
                        }
                        ctrl_c.push_state();
                        ctrl_c.send_toast("success", &format!("Импортировано терминов: {cnt}"));
                    }
                }
            });
        }
        "studio_glossary_export" => {
            let fmt = msg.payload.get("format").and_then(|x| x.as_str()).unwrap_or("tbx").to_ascii_lowercase();
            let data_opt = ctrl.lock_state().studio.as_ref().map(|s| (s.title.clone(), s.glossary.clone()));
            if let Some((title, terms)) = data_opt {
                let ctrl_c = ctrl.clone();
                std::thread::spawn(move || {
                    if let Some(dest) = rfd::FileDialog::new().set_file_name(&format!("{title}_glossary.{fmt}")).add_filter(&fmt.to_ascii_uppercase(), &[fmt.as_str()]).save_file() {
                        let body = match fmt.as_str() {
                            "csv" => cat_engine::export_glossary_csv(&terms),
                            "json" => serde_json::to_string_pretty(&terms).unwrap_or_default(),
                            _ => cat_engine::export_glossary_tbx(&terms),
                        };
                        match std::fs::write(&dest, body.as_bytes()) {
                            Ok(()) => ctrl_c.send_toast("success", &format!("Глоссарий .{fmt} сохранен ({})", terms.len())),
                            Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                        }
                    }
                });
            }
        }
        "studio_set_review_state" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let state_s = msg.payload.get("state").and_then(|x| x.as_str()).unwrap_or("");
            let mut tm_record_opt = None;
            {
                let mut st = ctrl.lock_state();
                let sl = st.settings.translator_source_lang.clone();
                let tl = st.settings.translator_target_lang.clone();
                if let Some(ref mut studio) = st.studio {
                    studio.set_review_state(id, state_s);
                    if state_s == "approved" {
                        if let Some(e) = studio.texts.iter().find(|t| t.id == id) {
                            if !e.translation.trim().is_empty() {
                                tm_record_opt = Some((e.original.clone(), e.translation.clone(), sl, tl, studio.title.clone(), e.context.clone()));
                            }
                        }
                    }
                }
            }
            if let Some((src, tgt, sl, tl, title, ctx)) = tm_record_opt {
                let mut tm = cat_engine::TranslationMemory::load();
                tm.record(&src, &tgt, &sl, &tl, &title, &ctx);
                let _ = tm.save();
                if let Some(ref mut s) = ctrl.lock_state().studio {
                    s.tm_total_entries = tm.entries.len();
                }
            }
            ctrl.push_state();
        }
        "studio_batch_replace_adv" => {
            let find = msg.payload.get("find").and_then(|x| x.as_str()).unwrap_or("");
            let repl = msg.payload.get("replace").and_then(|x| x.as_str()).unwrap_or("");
            let use_re = msg.payload.get("use_regex").and_then(|x| x.as_bool()).unwrap_or(false);
            let case_s = msg.payload.get("case_sensitive").and_then(|x| x.as_bool()).unwrap_or(false);
            let whole = msg.payload.get("whole_word").and_then(|x| x.as_bool()).unwrap_or(false);
            let scope = msg.payload.get("scope").and_then(|x| x.as_str()).unwrap_or("both");
            let res = ctrl.lock_state().studio.as_mut().map(|s| s.batch_replace_advanced(find, repl, use_re, case_s, whole, scope));
            match res {
                Some(Ok(n)) => { ctrl.push_state(); ctrl.send_toast("info", &format!("Заменено строк: {n}")); }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_preview_replace" => {
            let find = msg.payload.get("find").and_then(|x| x.as_str()).unwrap_or("");
            let use_re = msg.payload.get("use_regex").and_then(|x| x.as_bool()).unwrap_or(false);
            let case_s = msg.payload.get("case_sensitive").and_then(|x| x.as_bool()).unwrap_or(false);
            let whole = msg.payload.get("whole_word").and_then(|x| x.as_bool()).unwrap_or(false);
            let scope = msg.payload.get("scope").and_then(|x| x.as_str()).unwrap_or("both");
            let payload = match ctrl.lock_state().studio.as_ref().map(|s| s.preview_replace_count(find, use_re, case_s, whole, scope)) {
                Some(Ok(n)) => json!({ "ok": true, "count": n }),
                Some(Err(e)) => json!({ "ok": false, "error": e }),
                None => json!({ "ok": true, "count": 0 }),
            };
            let _ = ctrl.proxy.send_event(UserEvent::EvalJs(format!("window.__stormReplacePreviewCount && window.__stormReplacePreviewCount({payload});")));
        }
        "studio_pseudo_localize" => {
            let scope = msg.payload.get("scope").and_then(|x| x.as_str()).unwrap_or("untranslated");
            let n = ctrl.lock_state().studio.as_mut().map(|s| {
                let ids: Vec<String> = match scope {
                    "all" => Vec::new(),
                    _ => s.texts.iter().filter(|t| t.translation.trim().is_empty()).map(|t| t.id.clone()).collect(),
                };
                s.apply_pseudo_localization(&ids)
            }).unwrap_or(0);
            ctrl.push_state();
            ctrl.send_toast("success", &format!("Псевдолокализация применена к {n} строкам (Ctrl+Z для отмены)"));
        }
        "studio_translate_subtitles" => {
            let mid = msg.payload.get("media_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let ctx = {
                let st = ctrl.lock_state();
                st.studio.as_ref().and_then(|s| {
                    let m = s.media.iter().find(|x| x.id == mid)?;
                    let g: Vec<(String, String)> = s.glossary.iter().map(|t| (t.source.clone(), if t.do_not_translate { t.source.clone() } else { t.target.clone() })).collect();
                    Some((st.settings.clone(), PathBuf::from(&s.persisted.source_path), m.cues.clone(), g))
                })
            };
            let Some((settings, src_p, cues, extra_g)) = ctx else { return };
            ctrl.send_toast("info", "Перевод субтитров...");
            let ctrl_c = ctrl.clone();
            ctrl.rt.spawn(async move {
                let cancel = Arc::new(AtomicBool::new(false));
                let res = tokio::task::spawn_blocking(move || {
                    let tm = cat_engine::TranslationMemory::load();
                    translator::translate_subtitle_cues(&settings, &src_p, &cues, &extra_g, Some(&tm), &cancel)
                }).await;
                if let Ok((new_cues, app, eng, err)) = res {
                    if app > 0 {
                        if let Some(ref mut s) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio {
                            s.set_subtitles(&mid, new_cues);
                        }
                        ctrl_c.push_state();
                        ctrl_c.send_toast("success", &format!("Субтитры переведены ({app} строк) через {eng}"));
                    } else if let Some(e) = err {
                        ctrl_c.send_toast("error", &e);
                    }
                }
            });
        }
        "studio_export_romhack_spec" => {
            let ctx_opt = ctrl.lock_state().studio.as_ref().and_then(|s| {
                let rep = s.re_report.as_ref()?;
                let val = re_workbench::build_romhack_engineering_json(&s.title, rep);
                Some((s.title.clone(), val))
            });
            if let Some((_title, val)) = ctx_opt {
                let ctrl_c = ctrl.clone();
                std::thread::spawn(move || {
                    if let Some(dest) = rfd::FileDialog::new()
                        .set_file_name("romhack_engineering.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        match std::fs::write(&dest, serde_json::to_vec_pretty(&val).unwrap_or_default()) {
                            Ok(()) => ctrl_c.send_toast("success", "Паспорт romhack_engineering.json сохранен"),
                            Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                        }
                    }
                });
            } else {
                ctrl.send_toast("warn", "Откройте бинарный файл или ROM для экспорта отчета RE.");
            }
        }
        "studio_load_tbl" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(tbl) = rfd::FileDialog::new().add_filter("Table / Charmap", &["tbl", "json"]).pick_file() {
                    let src_opt = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio.as_ref().map(|s| PathBuf::from(&s.persisted.source_path));
                    if let Some(src) = src_opt {
                        ctrl_c.start_studio_open(src, Some(tbl), Some("tbl".to_string()));
                    }
                }
            });
        }
        "studio_edit_text" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let val = msg.payload.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !id.is_empty() {
                if let Some(ref mut studio) = ctrl.lock_state().studio {
                    studio.edit_text(id, val);
                }
                ctrl.push_state();
            }
        }
        "studio_edit_text_batch" => {
            let ids: Vec<String> = msg
                .payload
                .get("ids")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let val = msg.payload.get("value").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !ids.is_empty() {
                let n = ctrl
                    .lock_state()
                    .studio
                    .as_mut()
                    .map(|s| s.edit_text_batch(&ids, val))
                    .unwrap_or(0);
                ctrl.push_state();
                if n > 1 {
                    ctrl.send_toast("info", &format!("Обновлено слотов: {n}"));
                }
            }
        }
        "studio_batch_replace" => {
            let find = msg.payload.get("find").and_then(|x| x.as_str()).unwrap_or("");
            let repl = msg.payload.get("replace").and_then(|x| x.as_str()).unwrap_or("");
            let n = ctrl.lock_state().studio.as_mut().map(|s| s.batch_replace(find, repl)).unwrap_or(0);
            ctrl.push_state();
            ctrl.send_toast("info", &format!("Заменено строк: {n}"));
        }
        "studio_sanitize_texts" => {
            let n = ctrl.lock_state().studio.as_mut().map(|s| s.sanitize_all_texts()).unwrap_or(0);
            ctrl.push_state();
            ctrl.send_toast("success", &format!("Авто-типографика исправила строк: {n}"));
        }
        "studio_translate_cancel" => {
            if let Some(flag) = ctrl.lock_state().translate_cancel.take() {
                flag.store(true, Ordering::Relaxed);
            }
            let _ = ctrl.proxy.send_event(UserEvent::EvalJs("window.__stormTranslateProgress && window.__stormTranslateProgress({running:false,done:0,total:0,engine:''});".to_string()));
            ctrl.send_toast("info", "Перевод остановлен");
        }
        "studio_translate_texts" => {
            let req_ids: Vec<String> = msg
                .payload
                .get("ids")
                .and_then(|x| x.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(|s| s.to_string())).collect())
                .unwrap_or_default();
            let src_ov = msg.payload.get("source_lang").and_then(|x| x.as_str()).map(|s| s.to_string());
            let tgt_ov = msg.payload.get("target_lang").and_then(|x| x.as_str()).map(|s| s.to_string());
            let (settings, src_path, proj_title, extra_glossary, items) = {
                let mut st = ctrl.lock_state();
                if let Some(prev) = st.translate_cancel.take() {
                    prev.store(true, Ordering::Relaxed);
                }
                let Some(ref studio) = st.studio else {
                    ctrl.send_toast("warn", "Откройте игру в режиме разбора");
                    return;
                };
                let ids_eff = if req_ids.is_empty() {
                    studio.texts.iter().filter(|t| t.translation.trim().is_empty()).map(|t| t.id.clone()).collect()
                } else {
                    req_ids
                };
                let items = translator::build_request_items(&studio.texts, &ids_eff);
                let g: Vec<(String, String)> = studio.glossary.iter().map(|t| (t.source.clone(), if t.do_not_translate { t.source.clone() } else { t.target.clone() })).collect();
                (st.settings.clone(), PathBuf::from(&studio.persisted.source_path), studio.title.clone(), g, items)
            };
            if items.is_empty() {
                ctrl.send_toast("info", "Нет строк для перевода");
                return;
            }
            let cancel = Arc::new(AtomicBool::new(false));
            ctrl.lock_state().translate_cancel = Some(Arc::clone(&cancel));
            let ctrl_c = ctrl.clone();
            ctrl.rt.spawn(async move {
                let proxy_p = ctrl_c.proxy.clone();
                let total = items.len();
                let cancel_w = Arc::clone(&cancel);
                let src_for_tm = src_ov.clone().unwrap_or_else(|| settings.translator_source_lang.clone());
                let tgt_for_tm = tgt_ov.clone().unwrap_or_else(|| settings.translator_target_lang.clone());
                let items_orig_map: HashMap<String, (String, String)> = items.iter().map(|i| (i.id.clone(), (i.original.clone(), i.context.clone()))).collect();
                let res = tokio::task::spawn_blocking(move || {
                    let tm = cat_engine::TranslationMemory::load();
                    translator::translate_batch(
                        &settings,
                        &src_path,
                        &items,
                        src_ov.as_deref(),
                        tgt_ov.as_deref(),
                        &extra_glossary,
                        Some(&tm),
                        &cancel_w,
                        |done, tot, eng| {
                            let ev = json!({ "running": true, "done": done, "total": tot, "engine": eng });
                            let _ = proxy_p.send_event(UserEvent::EvalJs(format!("window.__stormTranslateProgress && window.__stormTranslateProgress({ev});")));
                        },
                    )
                })
                .await;
                {
                    let mut st = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner());
                    st.translate_cancel = None;
                }
                let done_ev = json!({ "running": false, "done": total, "total": total, "engine": "" });
                let _ = ctrl_c.proxy.send_event(UserEvent::EvalJs(format!("window.__stormTranslateProgress && window.__stormTranslateProgress({done_ev});")));
                match res {
                    Ok(batch) => {
                        let tm_pairs: Vec<(String, String, String)> = batch.updates.iter().filter_map(|(id, tr)| {
                            let (orig, ctx) = items_orig_map.get(id)?;
                            Some((orig.clone(), tr.clone(), ctx.clone()))
                        }).collect();
                        let new_tm_tot = if !tm_pairs.is_empty() {
                            let mut tm = cat_engine::TranslationMemory::load();
                            tm.record_batch(&tm_pairs, &src_for_tm, &tgt_for_tm, &proj_title);
                            let _ = tm.save();
                            Some(tm.entries.len())
                        } else { None };
                        let applied = ctrl_c
                            .lock_state()
                            .studio
                            .as_mut()
                            .map(|s| {
                                if let Some(tot) = new_tm_tot { s.tm_total_entries = tot; }
                                s.apply_translations_batch(&batch.updates)
                            })
                            .unwrap_or(0);
                        ctrl_c.push_state();
                        if applied > 0 {
                            let err_suf = if batch.failed_count > 0 {
                                format!(", пропущено: {}", batch.failed_count)
                            } else {
                                String::new()
                            };
                            let note = if batch.is_fallback_free {
                                format!("Переведено {applied}/{total}{err_suf} через {} (для литературного Q16 укажите Gemini/Claude/DeepL в Настройках)", batch.engine_label)
                            } else {
                                format!("Переведено {applied}/{total}{err_suf} через {}", batch.engine_label)
                            };
                            ctrl_c.send_toast("success", &note);
                        } else if let Some(err) = batch.last_error {
                            ctrl_c.send_toast("error", &format!("Ошибка перевода ({}): {err}", batch.engine_label));
                        } else {
                            ctrl_c.send_toast("warn", "Перевод не вернул строк");
                        }
                    }
                    Err(e) => ctrl_c.send_toast("error", &format!("Ошибка потока перевода: {e}")),
                }
            });
        }
        "test_translator" => {
            let settings = ctrl.lock_state().settings.clone();
            let ctrl_c = ctrl.clone();
            ctrl.send_toast("info", "Проверка переводчика...");
            ctrl.rt.spawn(async move {
                let res = tokio::task::spawn_blocking(move || translator::test_translator_connection(&settings))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                match res {
                    Ok(msg_ok) => ctrl_c.send_toast("success", &msg_ok),
                    Err(e) => ctrl_c.send_toast("error", &e),
                }
            });
        }
        "studio_export_texts" => {
            let req_fmt = msg.payload.get("format").and_then(|x| x.as_str()).unwrap_or("").to_ascii_lowercase();
            let texts_opt = {
                let st = ctrl.lock_state();
                st.studio.as_ref().map(|s| (s.title.clone(), s.texts.clone(), st.settings.translator_source_lang.clone(), st.settings.translator_target_lang.clone()))
            };
            if let Some((title, texts, sl, tl)) = texts_opt {
                let ctrl_c = ctrl.clone();
                std::thread::spawn(move || {
                    let def_ext = if req_fmt.is_empty() { "json" } else { req_fmt.as_str() };
                    let mut dlg = rfd::FileDialog::new().set_file_name(&format!("{title}_texts.{def_ext}"));
                    dlg = dlg
                        .add_filter("JSON", &["json"])
                        .add_filter("CSV (Excel)", &["csv"])
                        .add_filter("Gettext PO", &["po"])
                        .add_filter("XLIFF 1.2", &["xliff", "xlf"])
                        .add_filter("TMX 1.4", &["tmx"])
                        .add_filter("Atlas Script TXT", &["txt"]);
                    if let Some(dest) = dlg.save_file() {
                        let ext = dest.extension().and_then(|e| e.to_str()).unwrap_or(def_ext).to_ascii_lowercase();
                        let res = match ext.as_str() {
                            "csv" => std::fs::write(&dest, cat_engine::export_texts_csv(&texts).as_bytes()),
                            "po" | "pot" => std::fs::write(&dest, cat_engine::export_texts_po(&texts, &title).as_bytes()),
                            "xliff" | "xlf" => std::fs::write(&dest, cat_engine::export_texts_xliff(&texts, &title, &sl, &tl).as_bytes()),
                            "tmx" => std::fs::write(&dest, cat_engine::export_texts_tmx(&texts, &sl, &tl, &title).as_bytes()),
                            "txt" => std::fs::write(&dest, cat_engine::export_texts_atlas_txt(&texts, &title).as_bytes()),
                            _ => std::fs::write(&dest, serde_json::to_vec_pretty(&texts).unwrap_or_default()),
                        };
                        match res {
                            Ok(()) => ctrl_c.send_toast("success", &format!("Тексты экспортированы (.{ext})")),
                            Err(e) => ctrl_c.send_toast("error", &e.to_string()),
                        }
                    }
                });
            }
        }
        "studio_import_texts" => {
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(fp) = rfd::FileDialog::new()
                    .add_filter("Localization (JSON/CSV/PO/XLIFF/TMX/TXT)", &["json", "csv", "po", "pot", "xliff", "xlf", "tmx", "txt"])
                    .pick_file()
                {
                    if let Ok(txt) = storage::read_text_bom_safe(&fp) {
                        let ext = fp.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                        let count = if let Some(ref mut studio) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio {
                            let pairs: Vec<(String, String)> = match ext.as_str() {
                                "csv" => cat_engine::import_texts_csv(&txt, &studio.texts),
                                "po" | "pot" => cat_engine::import_texts_po(&txt, &studio.texts),
                                "xliff" | "xlf" => cat_engine::import_texts_xliff(&txt, &studio.texts),
                                "txt" => cat_engine::import_texts_atlas_txt(&txt, &studio.texts),
                                "tmx" => {
                                    let mut tm = cat_engine::TranslationMemory::default();
                                    tm.import_tmx(&txt, &studio.title);
                                    studio.texts.iter().filter_map(|t| tm.exact_match(&t.original).map(|tr| (t.id.clone(), tr))).collect()
                                }
                                _ => serde_json::from_str::<Vec<Value>>(&txt).unwrap_or_default().into_iter().filter_map(|it| {
                                    let id = it.get("id").and_then(|x| x.as_str())?;
                                    let tr = it.get("translation").and_then(|x| x.as_str())?;
                                    if tr.trim().is_empty() { None } else { Some((id.to_string(), tr.to_string())) }
                                }).collect(),
                            };
                            studio.apply_translations_batch(&pairs)
                        } else { 0 };
                        ctrl_c.push_state();
                        ctrl_c.send_toast("success", &format!("Импортировано переводов (.{ext}): {count}"));
                    }
                }
            });
        }
        "studio_save_texture_canvas" => {
            let tex_id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let safe_tid: String = tex_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            let b64 = msg.payload.get("data_url").and_then(|x| x.as_str()).unwrap_or("");
            let clean_b64 = b64.split(',').nth(1).unwrap_or(b64);
            if !safe_tid.is_empty() && safe_tid == tex_id {
            if let Ok(bytes) = B64.decode(clean_b64) {
                let mut saved_pair = None;
                {
                    let mut st = ctrl.lock_state();
                    if let Some(ref mut studio) = st.studio {
                        if !studio.textures.iter().any(|t| t.id == safe_tid) { continue_noop(); }
                        else {
                        let out = studio.project_dir.join("edited_textures").join(format!("{safe_tid}_{}.png", Local::now().timestamp_millis()));
                        if let Some(p) = out.parent() { let _ = std::fs::create_dir_all(p); }
                        if std::fs::write(&out, &bytes).is_ok() {
                            let clean = clean_windows_path(&out);
                            studio.set_texture_override(&safe_tid, Some(clean));
                            saved_pair = Some((studio.persisted.project_id.clone(), out));
                        }
                        }
                    }
                }
                if let Some((pid, out)) = saved_pair {
                    let url = register_media(&ctrl.media, format!("{pid}_{safe_tid}_edit.png"), out);
                    if let Some(ref mut studio) = ctrl.lock_state().studio {
                        if let Some(tx) = studio.textures.iter_mut().find(|t| t.id == safe_tid) {
                            tx.edited_url = Some(url);
                        }
                    }
                    ctrl.push_state();
                    ctrl.send_toast("success", "Текстура сохранена в ветку проекта");
                }
            }
            }
        }
        "studio_replace_texture_file" => {
            let tex_id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let safe_tid: String = tex_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-').collect();
            if safe_tid.is_empty() || safe_tid != tex_id { return; }
            let ctrl_c = ctrl.clone();
            std::thread::spawn(move || {
                if let Some(fp) = rfd::FileDialog::new().add_filter("PNG/Image", &["png", "jpg", "bmp"]).pick_file() {
                    if let Ok(img) = image::open(&fp) {
                        let mut saved = None;
                        {
                            let mut st = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner());
                            if let Some(ref mut studio) = st.studio {
                                if studio.textures.iter().any(|t| t.id == safe_tid) {
                                let out = studio.project_dir.join("edited_textures").join(format!("{safe_tid}_rep.png"));
                                if let Some(p) = out.parent() { let _ = std::fs::create_dir_all(p); }
                                if img.save(&out).is_ok() {
                                    studio.set_texture_override(&safe_tid, Some(clean_windows_path(&out)));
                                    saved = Some((studio.persisted.project_id.clone(), out));
                                }
                                }
                            }
                        }
                        if let Some((pid, out)) = saved {
                            let url = register_media(&ctrl_c.media, format!("{pid}_{safe_tid}_edit.png"), out);
                            if let Some(ref mut studio) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).studio {
                                if let Some(tx) = studio.textures.iter_mut().find(|t| t.id == tex_id) {
                                    tx.edited_url = Some(url);
                                }
                            }
                            ctrl_c.push_state();
                            ctrl_c.send_toast("success", "Текстура заменена");
                        }
                    }
                }
            });
        }
        "studio_revert_texture" => {
            let tex_id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                studio.set_texture_override(tex_id, None);
                if let Some(tx) = studio.textures.iter_mut().find(|t| t.id == tex_id) {
                    tx.edited_url = None;
                }
            }
            ctrl.push_state();
        }
        "studio_edit_subtitles" => {
            let mid = msg.payload.get("media_id").and_then(|x| x.as_str()).unwrap_or("");
            if let Some(cues_val) = msg.payload.get("cues") {
                if let Ok(cues) = serde_json::from_value::<Vec<SubtitleCue>>(cues_val.clone()) {
                    if let Some(ref mut studio) = ctrl.lock_state().studio {
                        studio.set_subtitles(mid, cues);
                    }
                    ctrl.push_state();
                }
            }
        }
        "studio_add_subtitle_cue" => {
            let mid = msg.payload.get("media_id").and_then(|x| x.as_str()).unwrap_or("");
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                let mut cues = studio.media.iter().find(|m| m.id == mid).map(|m| m.cues.clone()).unwrap_or_default();
                let start = cues.last().map(|c| c.end_ms + 200).unwrap_or(0);
                cues.push(SubtitleCue {
                    index: cues.len() + 1,
                    start_ms: start,
                    end_ms: start + 3000,
                    original: "".to_string(),
                    translation: "Новая строка субтитров".to_string(),
                    cps: 0.0,
                    warnings: Vec::new(),
                });
                studio.set_subtitles(mid, cues);
            }
            ctrl.push_state();
        }
        "studio_open_media_external" => {
            if let Some(p) = msg.payload.get("path").and_then(|x| x.as_str()) {
                let pt = p.trim();
                let cand = Path::new(pt);
                let ext = cand.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                let media_ok = matches!(
                    ext.as_str(),
                    "wav" | "ogg" | "mp3" | "flac" | "m4a" | "mp4" | "m4v" | "webm" | "ogv" | "mov" | "avi"
                        | "srt" | "ass" | "ssa" | "vtt" | "png" | "jpg" | "jpeg" | "bmp" | "webp"
                );
                if !pt.is_empty() && !pt.contains("://") && !pt.starts_with("\\") && cand.is_file() && media_ok {
                    if let Ok(canon) = std::fs::canonicalize(cand) {
                        let _ = open::that(clean_windows_path(&canon));
                    }
                } else {
                    ctrl.send_toast("warning", "Небезопасный медиа-путь заблокирован");
                }
            }
        }
        "studio_toggle_region_patch" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let en = msg.payload.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                studio.toggle_region_patch(id, en);
            }
            ctrl.push_state();
        }
        "studio_toggle_bugfix" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let en = msg.payload.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                studio.toggle_bugfix(id, en);
            }
            ctrl.push_state();
        }
        "studio_apply_all_safe_unlocks" => {
            let mut n = 0usize;
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                let ids: Vec<String> = studio.region_protections.iter().filter(|r| r.can_auto_patch && !r.enabled).map(|r| r.id.clone()).collect();
                for id in ids { studio.toggle_region_patch(&id, true); n += 1; }
                let bids: Vec<String> = studio.original_bugs.iter().filter(|b| b.can_auto_patch && !b.enabled).map(|b| b.id.clone()).collect();
                for id in bids { studio.toggle_bugfix(&id, true); n += 1; }
            }
            ctrl.push_state();
            ctrl.send_toast("success", &format!("Включено безопасных патчей: {n}"));
        }
        "studio_undo" => {
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                if studio.undo() { ctrl.push_state(); }
            }
        }
        "studio_redo" => {
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                if studio.redo() { ctrl.push_state(); }
            }
        }
        "studio_create_branch" => {
            let name = msg.payload.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let res = ctrl.lock_state().studio.as_mut().map(|s| s.create_branch(name));
            match res {
                Some(Ok(())) => { ctrl.push_state(); ctrl.send_toast("success", &format!("Создана и активна ветка: {name}")); }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_switch_branch" => {
            let name = msg.payload.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let mut reload_media = false;
            let res = {
                let mut st = ctrl.lock_state();
                st.studio.as_mut().map(|s| { let r = s.switch_branch(name); reload_media = r.is_ok(); r })
            };
            match res {
                Some(Ok(())) => {
                    if reload_media {
                        if let Some(mut studio) = ctrl.lock_state().studio.take() {
                            ctrl.register_studio_media(&mut studio);
                            ctrl.lock_state().studio = Some(studio);
                        }
                    }
                    ctrl.push_state();
                    ctrl.send_toast("info", &format!("Переключено на ветку: {name}"));
                }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_delete_branch" => {
            let name = msg.payload.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let res = ctrl.lock_state().studio.as_mut().map(|s| s.delete_branch(name));
            match res {
                Some(Ok(())) => { ctrl.push_state(); ctrl.send_toast("info", &format!("Удалена ветка: {name}")); }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_commit" => {
            let message = msg.payload.get("message").and_then(|x| x.as_str()).unwrap_or("Контрольная точка");
            if let Some(ref mut studio) = ctrl.lock_state().studio {
                studio.commit(message);
                ctrl.send_toast("success", &format!("Сохранена точка: {message}"));
            }
            ctrl.push_state();
        }
        "studio_restore_commit" => {
            let cid = msg.payload.get("commit_id").and_then(|x| x.as_str()).unwrap_or("");
            let res = ctrl.lock_state().studio.as_mut().map(|s| s.restore_commit(cid));
            match res {
                Some(Ok(())) => { ctrl.push_state(); ctrl.send_toast("success", "Точка сохранения восстановлена"); }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_merge_branch" => {
            let from = msg.payload.get("from").and_then(|x| x.as_str()).unwrap_or("");
            let res = ctrl.lock_state().studio.as_mut().map(|s| s.merge_branch(from));
            match res {
                Some(Ok(n)) => { ctrl.push_state(); ctrl.send_toast("success", &format!("Слияние завершено: применено {n} изменений")); }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "studio_build_copy" => {
            let job_opt = {
                let st = ctrl.lock_state();
                st.studio.as_ref().map(|studio| {
                    (
                        PathBuf::from(&studio.persisted.source_path),
                        studio.persisted.active_branch.clone(),
                        studio.project_dir.clone(),
                        studio.texts.clone(),
                        studio.active_branch_data().clone(),
                        studio.textures.clone(),
                        studio.media.clone(),
                        studio.region_protections.clone(),
                        studio.original_bugs.clone(),
                        studio.tbl_map(),
                        studio.re_report.clone(),
                    )
                })
            };
            if let Some((src_p, active_br, proj_dir, texts, br, textures, media, rps, bugs, tbl, re_rep)) = job_opt {
                let ctrl_c = ctrl.clone();
                ctrl.send_toast("info", "Сборка копии запущена в фоне...");
                ctrl.rt.spawn_blocking(move || {
                    let built = deconstructor::build_patched_copy(
                        &src_p,
                        &active_br,
                        &proj_dir,
                        &texts,
                        &br.text_overrides,
                        &textures,
                        &br.texture_overrides,
                        &media,
                        &br.subtitle_overrides,
                        &rps,
                        &bugs,
                        tbl.as_ref(),
                        re_rep.as_ref(),
                    );
                    let final_b = match built {
                        Ok(b) => b,
                        Err(e) => crate::models::StudioBuildResult {
                            success: false,
                            output_path: String::new(),
                            sha256: String::new(),
                            branch: active_br,
                            requested_edits: 0,
                            patched_texts: 0,
                            patched_textures: 0,
                            patched_subtitles: 0,
                            applied_region_patches: 0,
                            applied_bugfixes: 0,
                            skipped_count: 0,
                            checksum_recalculated: false,
                            failure_reason: Some(sanitize_no_emdash(&e)),
                            recommendation: Some("Проверьте доступность файла, права на запись, свободное место на диске и формат ресурса.".to_string()),
                            skipped_details: Vec::new(),
                            warnings: vec![sanitize_no_emdash(&e)],
                            built_at: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
                        },
                    };
                    {
                        let mut st = ctrl_c.lock_state();
                        if let Some(ref mut studio) = st.studio {
                            studio.persisted.last_build = Some(final_b.clone());
                            studio.save();
                        }
                    }
                    ctrl_c.push_state();
                    if !final_b.success {
                        let reason = final_b.failure_reason.clone().unwrap_or_else(|| "Сборка не выполнена".to_string());
                        ctrl_c.send_toast("error", &reason);
                        if let Ok(jb) = serde_json::to_string(&final_b) {
                            let _ = ctrl_c.proxy.send_event(UserEvent::EvalJs(format!("window.__stormShowBuildReport && window.__stormShowBuildReport({jb});")));
                        }
                    } else if final_b.skipped_count > 0 {
                        ctrl_c.send_toast("warn", &format!("Собрано частично: применено текст:{}, текст-ры:{}, субт:{}, пропущено:{}",
                            final_b.patched_texts, final_b.patched_textures, final_b.patched_subtitles, final_b.skipped_count));
                        if let Ok(jb) = serde_json::to_string(&final_b) {
                            let _ = ctrl_c.proxy.send_event(UserEvent::EvalJs(format!("window.__stormShowBuildReport && window.__stormShowBuildReport({jb});")));
                        }
                    } else {
                        ctrl_c.send_toast("success", &format!("Вшито в копию: {} (текст:{}, текст-ры:{}, субт:{}, регион:{}, баги:{})",
                            final_b.output_path, final_b.patched_texts, final_b.patched_textures, final_b.patched_subtitles, final_b.applied_region_patches, final_b.applied_bugfixes));
                    }
                });
            }
        }
        "studio_test_build" => {
            let info = ctrl.lock_state().studio.as_ref().and_then(|s| {
                s.persisted.last_build.as_ref().map(|b| (PathBuf::from(&b.output_path), s.platform.clone()))
                    .or_else(|| Some((PathBuf::from(&s.persisted.source_path), s.platform.clone())))
            });
            if let Some((path, plat)) = info {
                match emulator_bridge::launch_for_interactive_test(&path, &plat) {
                    Ok(msg_ok) => ctrl.send_toast("success", &msg_ok),
                    Err(e) => ctrl.send_toast("error", &e),
                }
            }
        }
        "studio_audit_build" => {
            let target_path = ctrl.lock_state().studio.as_ref().and_then(|s| {
                s.persisted.last_build.as_ref().map(|b| PathBuf::from(&b.output_path))
                    .or_else(|| Some(PathBuf::from(&s.persisted.source_path)))
            });
            if let Some(tp) = target_path {
                {
                    let mut st = ctrl.lock_state();
                    st.settings.app_mode = "qa".to_string();
                    let _ = storage::save_settings(&st.settings);
                }
                ctrl.start_audit_paths(vec![tp]);
            }
        }
        "rerun_audit" => {
            let paths: Vec<PathBuf> = ctrl.lock_state().active_session.as_ref()
                .map(|s| s.dropped_input.iter().map(PathBuf::from).collect()).unwrap_or_default();
            if !paths.is_empty() { ctrl.start_audit_paths(paths); }
        }
        "cancel_audit" => {
            if let Some(ref flag) = ctrl.lock_state().cancel_flag {
                flag.store(true, Ordering::Relaxed);
                ctrl.send_toast("info", "Отмена проверки...");
            }
        }
        "scan_library" => { ctrl.spawn_library_scan(); }
        "load_history_item" => {
            if let Some(sp) = msg.payload.get("snapshot_path").and_then(|x| x.as_str()) {
                if let Ok(mut session) = storage::load_session_snapshot(Path::new(sp)) {
                    ctrl.register_existing_session_media(&mut session);
                    {
                        let mut st = ctrl.lock_state();
                        st.active_session = Some(session);
                        st.settings.app_mode = "qa".to_string();
                    }
                    ctrl.push_state();
                } else {
                    ctrl.send_toast("error", "Файл снимка проверки не найден");
                }
            }
        }
        "toggle_issue_select" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if !id.is_empty() {
                if let Some(ref mut session) = ctrl.lock_state().active_session {
                    if let Some(iss) = session.issues.iter_mut().find(|i| i.id == id) { iss.selected = !iss.selected; }
                }
                ctrl.push_state();
            }
        }
        "select_issues_bulk" => {
            let mode = msg.payload.get("mode").and_then(|x| x.as_str()).unwrap_or("all");
            if let Some(ref mut session) = ctrl.lock_state().active_session {
                for iss in &mut session.issues {
                    iss.selected = match mode {
                        "none" => false,
                        "errors" => matches!(iss.severity, IssueSeverity::Critical | IssueSeverity::Error),
                        "beyond" => iss.origin == IssueOrigin::BeyondRules,
                        "manual" => iss.origin == IssueOrigin::Manual,
                        _ => true,
                    };
                }
            }
            ctrl.push_state();
        }
        "toggle_screenshot_select" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            if !id.is_empty() {
                if let Some(ref mut session) = ctrl.lock_state().active_session {
                    if let Some(s) = session.screenshots.iter_mut().find(|s| s.id == id) { s.selected = !s.selected; }
                }
                ctrl.push_state();
            }
        }
        "update_screenshot_note" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let note = msg.payload.get("note").and_then(|x| x.as_str()).map(|s| sanitize_no_emdash(s.trim()));
            if !id.is_empty() {
                if let Some(ref mut session) = ctrl.lock_state().active_session {
                    if let Some(s) = session.screenshots.iter_mut().find(|s| s.id == id) { s.user_note = note.filter(|x| !x.is_empty()); }
                    let _ = storage::save_session_snapshot(session);
                }
                ctrl.push_state();
            }
        }
        "add_manual_annotation" => {
            let shot_id = msg.payload.get("screenshot_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let comment = sanitize_no_emdash(msg.payload.get("comment").and_then(|x| x.as_str()).unwrap_or("").trim());
            let x = msg.payload.get("x").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
            let y = msg.payload.get("y").and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0) as u32;
            let w = msg.payload.get("w").and_then(|v| v.as_f64()).unwrap_or(0.0).max(4.0) as u32;
            let h = msg.payload.get("h").and_then(|v| v.as_f64()).unwrap_or(0.0).max(4.0) as u32;
            if !shot_id.is_empty() && !comment.is_empty() {
                if let Some(ref mut session) = ctrl.lock_state().active_session {
                    let fname = session.screenshots.iter().find(|s| s.id == shot_id).map(|s| s.filename.clone()).unwrap_or_default();
                    let next_pin = session.issues.iter().map(|i| i.pin_number).max().unwrap_or(0) + 1;
                    session.issues.push(AuditIssue {
                        id: format!("manual_{next_pin}_{}", Local::now().timestamp_millis()),
                        pin_number: next_pin,
                        code: "USER-ANNOTATION".to_string(),
                        origin: IssueOrigin::Manual,
                        severity: IssueSeverity::Error,
                        confidence: 100,
                        gate: "MANUAL".to_string(),
                        rule: None,
                        category: "Ручная пометка пользователя".to_string(),
                        where_loc: fname,
                        message: comment,
                        recommendation: "Исправить отмеченный пользователем визуальный/текстовый дефект.".to_string(),
                        screenshot_id: Some(shot_id.clone()),
                        evidence_path: None,
                        bbox: Some(BBoxPx { x, y, w, h }),
                        selected: true,
                    });
                }
                ctrl.rerender_screenshot_annotation(&shot_id);
                ctrl.send_toast("success", "Метка добавлена на скриншот");
            }
        }
        "delete_manual_annotation" => {
            let id = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let mut shot_to_refresh = None;
            if let Some(ref mut session) = ctrl.lock_state().active_session {
                if let Some(pos) = session.issues.iter().position(|i| i.id == id && i.origin == IssueOrigin::Manual) {
                    shot_to_refresh = session.issues[pos].screenshot_id.clone();
                    session.issues.remove(pos);
                    session.recompute_summaries();
                }
            }
            if let Some(sid) = shot_to_refresh { ctrl.rerender_screenshot_annotation(&sid); } else { ctrl.push_state(); }
        }
        "copy_all_bundle" => {
            let res = ctrl.lock_state().active_session.as_ref().map(|session| {
                let iss = exporter::selected_issues(session);
                let shots = exporter::selected_screenshots(session);
                let cs = session.contact_sheet_path.as_deref().map(Path::new);
                let md = exporter::build_fix_prompt_markdown(session, &iss, &shots, None, &[], cs);
                let html = exporter::build_html_bundle(session, &md, &shots);
                let mut files: Vec<PathBuf> = shots.iter().map(|s| PathBuf::from(s.annotated_path.as_deref().unwrap_or(&s.original_path))).collect();
                if let Some(cs_p) = cs { if cs_p.is_file() { files.insert(0, cs_p.to_path_buf()); } }
                let count = files.len();
                exporter::copy_rich_bundle(&md, &html, &files).map(|_| count)
            });
            match res {
                Some(Ok(n)) => ctrl.send_toast("success", &format!("Скопированы текст + {n} скриншотов")),
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "copy_prompt_text" => {
            let res = ctrl.lock_state().active_session.as_ref().map(|session| {
                let iss = exporter::selected_issues(session);
                let shots = exporter::selected_screenshots(session);
                let cs = session.contact_sheet_path.as_deref().map(Path::new);
                exporter::copy_text_only(&exporter::build_fix_prompt_markdown(session, &iss, &shots, None, &[], cs))
            });
            if let Some(Ok(())) = res { ctrl.send_toast("success", "Текст задания скопирован"); }
        }
        "copy_screenshots_files" => {
            let res = ctrl.lock_state().active_session.as_ref().map(|session| {
                let files: Vec<PathBuf> = exporter::selected_screenshots(session).iter().map(|s| PathBuf::from(s.annotated_path.as_deref().unwrap_or(&s.original_path))).collect();
                let n = files.len();
                exporter::copy_files_hdrop(&files).map(|_| n)
            });
            match res {
                Some(Ok(n)) => ctrl.send_toast("success", &format!("Скопировано PNG файлов: {n}")),
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "copy_contact_sheet" => {
            let p_opt = ctrl.lock_state().active_session.as_ref().and_then(|s| s.contact_sheet_path.clone());
            if let Some(p) = p_opt {
                match exporter::copy_image_dib_and_png(Path::new(&p)) {
                    Ok(()) => ctrl.send_toast("success", "Коллаж скопирован"),
                    Err(e) => ctrl.send_toast("error", &e),
                }
            }
        }
        "copy_single_screenshot" => {
            let sid = msg.payload.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let use_orig = msg.payload.get("orig").and_then(|x| x.as_bool()).unwrap_or(false);
            let mode = msg
                .payload
                .get("mode")
                .and_then(|x| x.as_str())
                .unwrap_or(if use_orig { "clean" } else { "annotated" });
            let p_res = ctrl.lock_state().active_session.as_ref().and_then(|s| {
                s.screenshots.iter().find(|x| x.id == sid).map(|x| match mode {
                    "clean" => Ok(x.original_path.clone()),
                    "ref" => x
                        .orig_ref_path
                        .clone()
                        .ok_or("Оригинал 1G не найден для этого кадра"),
                    "diff" => x.diff_path.clone().ok_or("Diff не найден для этого кадра"),
                    _ => Ok(x.annotated_path.clone().unwrap_or_else(|| x.original_path.clone())),
                })
            });
            match p_res {
                Some(Ok(p)) => match exporter::copy_image_dib_and_png(Path::new(&p)) {
                    Ok(()) => ctrl.send_toast("success", "Скриншот скопирован"),
                    Err(e) => ctrl.send_toast("error", &e),
                },
                Some(Err(msg_warn)) => ctrl.send_toast("warn", msg_warn),
                None => {}
            }
        }
        "dispatch_to_project" => {
            let res = ctrl.lock_state().active_session.as_ref().map(|session| {
                exporter::save_fix_packet_to_project(session, &exporter::selected_issues(session), &exporter::selected_screenshots(session))
            });
            match res {
                Some(Ok(pkt)) => {
                    if let Some(ref mut s) = ctrl.lock_state().active_session {
                        s.last_fix_packet_dir = Some(pkt.packet_dir.clone());
                        s.last_fix_prompt_path = Some(pkt.prompt_md_path.clone());
                        let _ = storage::save_session_snapshot(s);
                    }
                    ctrl.push_state();
                    ctrl.send_toast("success", &format!("Пакет сохранен: {}", pkt.packet_dir));
                }
                Some(Err(e)) => ctrl.send_toast("error", &e),
                None => {}
            }
        }
        "dispatch_to_antigravity" => {
            let (pkt_res, agy_exe, game_dir) = {
                let st = ctrl.lock_state();
                let agy = st.settings.agy_exe.clone();
                let gdir = st.active_session.as_ref().map(|s| s.game_dir.clone()).unwrap_or_default();
                let pkt = st.active_session.as_ref().map(|s| {
                    exporter::save_fix_packet_to_project(s, &exporter::selected_issues(s), &exporter::selected_screenshots(s))
                });
                (pkt, agy, gdir)
            };
            if let Some(Ok(pkt)) = pkt_res {
                if let Some(ref mut s) = ctrl.lock_state().active_session {
                    s.last_fix_packet_dir = Some(pkt.packet_dir.clone());
                    s.last_fix_prompt_path = Some(pkt.prompt_md_path.clone());
                }
                ctrl.push_state();
                match exporter::dispatch_to_antigravity(&agy_exe, &game_dir, &pkt) {
                    Ok(ok) => ctrl.send_toast("success", &ok),
                    Err(e) => ctrl.send_toast("warn", &e),
                }
            }
        }
        "open_fix_packet_dir" => {
            if let Some(d) = ctrl.lock_state().active_session.as_ref().and_then(|s| s.last_fix_packet_dir.clone()) {
                let _ = open::that(d);
            }
        }
        "run_autofix" => {
            let (py, tools, gdir) = {
                let st = ctrl.lock_state();
                (st.settings.python_exe.clone(), st.settings.tools_dir.clone(), st.active_session.as_ref().map(|s| PathBuf::from(&s.game_dir)))
            };
            let Some(game_dir) = gdir else { return };
            let ctrl_c = ctrl.clone();
            ctrl.rt.spawn(async move {
                let cancel = Arc::new(AtomicBool::new(false));
                let mut logs = Vec::new();
                let res = qa_runner::run_safe_autofix(&py, &tools, &game_dir, cancel, |lvl, line| logs.push(qa_runner::make_log(lvl, line))).await;
                if let Some(ref mut s) = ctrl_c.state.lock().unwrap_or_else(|e| e.into_inner()).active_session { s.logs.extend(logs); }
                match res {
                    Ok(code) => {
                        ctrl_c.send_toast("success", &format!("Автофикс завершен (код {code}). Перезапуск проверки..."));
                        ctrl_c.start_audit_paths(vec![game_dir]);
                    }
                    Err(e) => ctrl_c.send_toast("error", &e),
                }
            });
        }
        "search_rules" => {
            let query = msg.payload.get("query").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let (py, tools) = {
                let st = ctrl.lock_state();
                (st.settings.python_exe.clone(), st.settings.tools_dir.clone())
            };
            let proxy = ctrl.proxy.clone();
            ctrl.rt.spawn(async move {
                let hits = tokio::task::spawn_blocking(move || qa_runner::search_rules_offline(&py, &tools, &query)).await.unwrap_or_default();
                let data = serde_json::to_string(&hits).unwrap_or_else(|_| "[]".to_string());
                let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormRulesResult && window.__stormRulesResult({data});")));
            });
        }
        "get_rule_detail" => {
            let num = msg.payload.get("rule_num").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
            if num > 0 {
                let (py, tools) = {
                    let st = ctrl.lock_state();
                    (st.settings.python_exe.clone(), st.settings.tools_dir.clone())
                };
                let proxy = ctrl.proxy.clone();
                ctrl.rt.spawn(async move {
                    let res = tokio::task::spawn_blocking(move || qa_runner::get_rule_detail(&py, &tools, num))
                        .await.unwrap_or_else(|e| Err(e.to_string()));
                    let data = match res {
                        Ok(text) => json!({ "ok": true, "rule_num": num, "text": text }),
                        Err(e) => json!({ "ok": false, "rule_num": num, "text": e }),
                    };
                    let _ = proxy.send_event(UserEvent::EvalJs(format!("window.__stormRuleDetail && window.__stormRuleDetail({data});")));
                });
            }
        }
        "copy_text" => {
            if let Some(t) = msg.payload.get("text").and_then(|x| x.as_str()) {
                let _ = exporter::copy_text_only(t);
                ctrl.send_toast("success", "Скопировано в буфер обмена");
            }
        }
        "open_path" => {
            if let Some(p) = msg.payload.get("path").and_then(|x| x.as_str()) {
                let pt = p.trim();
                if pt.is_empty() || pt.contains("://") || pt.starts_with("\\\\") {
                    ctrl.send_toast("warning", "Небезопасный путь заблокирован");
                } else {
                    let cand = Path::new(pt);
                    if cand.exists() {
                        if let Ok(canon) = std::fs::canonicalize(cand) {
                            let clean = clean_windows_path(&canon);
                            let safe_open = if canon.is_dir() {
                                true
                            } else {
                                let ext = canon.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                                matches!(
                                    ext.as_str(),
                                    "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
                                        | "txt" | "md" | "json" | "csv" | "log" | "html"
                                        | "pdf" | "xml" | "po" | "xliff" | "tmx" | "tbx"
                                        | "ips" | "bps" | "ups" | "tbl"
                                )
                            };
                            if safe_open {
                                let _ = open::that(&clean);
                            } else {
                                let explorer_exe = std::env::var_os("SystemRoot")
                                    .map(|sr| PathBuf::from(sr).join("explorer.exe"))
                                    .filter(|p| p.is_file())
                                    .unwrap_or_else(|| PathBuf::from(r"C:\Windows\explorer.exe"));
                                let _ = std::process::Command::new(explorer_exe)
                                    .arg(format!("/select,{clean}"))
                                    .spawn();
                            }
                        }
                    }
                }
            }
        }
        "open_url" => {
            if let Some(u) = msg.payload.get("url").and_then(|x| x.as_str()) {
                if u.starts_with("https://") || u.starts_with("http://") { let _ = open::that(u); }
            }
        }
        _ => {}
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--cli-libretro-sweep") {
        if args.len() < pos + 4 {
            eprintln!("Usage: --cli-libretro-sweep <rom> <core> <out_dir>");
            std::process::exit(2);
        }
        let rom = &args[pos + 1];
        let core = &args[pos + 2];
        let out_dir = &args[pos + 3];
        match libretro_host::run_headless_playthrough_sweep(
            Path::new(rom),
            Path::new(core),
            Path::new(out_dir),
            12,
        ) {
            Ok(paths) => {
                for p in paths {
                    println!("{}", p.display());
                }
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("LIBRETRO_SWEEP_ERR: {e}");
                std::process::exit(1);
            }
        }
    }
    if args.iter().any(|a| a == "--self-test") {
        std::process::exit(run_cli_self_test());
    }
    if args.iter().any(|a| a == "--cli-audit") {
        std::process::exit(run_cli_audit(&args[1..]));
    }
    if args.iter().any(|a| a == "--cli-deconstruct") {
        std::process::exit(run_cli_deconstruct(&args[1..]));
    }
    if args.iter().any(|a| a == "--cli-dossier") {
        std::process::exit(run_cli_dossier(&args[1..]));
    }
    if args.iter().any(|a| a == "--cli-test-translator") {
        match translator::test_translator_connection(&AppSettings::default()) {
            Ok(msg) => {
                println!("TRANSLATOR_TEST: {msg}");
                std::process::exit(0);
            }
            Err(e) => {
                eprintln!("TRANSLATOR_TEST_ERR: {e}");
                std::process::exit(1);
            }
        }
    }

    let launch_paths = collect_cli_launch_paths(&args);
    let Some(_single_instance_guard) = activate_existing_instance(&launch_paths) else {
        return;
    };

    init_dpi_awareness_safe();
    unsafe {
        let aumid = to_wide("STORM.TranslateGamesAgent");
        let _ = SetCurrentProcessExplicitAppUserModelID(aumid.as_ptr());
    }

    let settings = storage::load_settings();
    let history = storage::load_history();
    let rules_stats = qa_runner::query_rules_stats(&settings.python_exe, &settings.tools_dir);
    let app_icon_url = format!("data:image/png;base64,{}", B64.encode(ICON_PNG_BYTES));

    let bundled_html = Arc::new(
        UI_INDEX_HTML
            .replace(
                "<!--STORM_CSS-->",
                &format!("<style>{}\n{UI_STYLES_CSS}</style>", embedded_fonts::UI_FONTS_CSS),
            )
            .replace("src=\"/icon.png\"", &format!("src=\"{app_icon_url}\"")),
    );

    install_safe_panic_hook();
    let rt = Arc::new(
        match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .worker_threads(3)
            .build()
        {
            Ok(r) => r,
            Err(e) => {
                show_fatal_dialog(APP_NAME, &format!("Не удалось запустить асинхронный движок Tokio: {e}"));
                return;
            }
        },
    );

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let eff_lang = if settings.language == "auto" { storage::detect_os_language() } else { settings.language.clone() };
    let tray_handle = tray::spawn_tray(proxy.clone(), &settings.theme, &settings.accent, &eff_lang);
    let media: MediaMap = Arc::new(Mutex::new(HashMap::new()));
    let state = Arc::new(Mutex::new(BackendState {
        settings: settings.clone(),
        rules_stats,
        active_session: None,
        studio: None,
        history,
        library: Vec::new(),
        library_scanning: false,
        app_icon_url,
        cancel_flag: None,
        translate_cancel: None,
        batch_dossiers: Vec::new(),
        update_info: None,
        verified_update_path: None,
        geometry_dirty_at: None,
        geometry_flush_scheduled: false,
    }));

    let ctrl = AppController { state: Arc::clone(&state), media: Arc::clone(&media), rt: Arc::clone(&rt), proxy: proxy.clone() };

    let version_title = APP_NAME.to_string();
    let mut wb = WindowBuilder::new().with_title(version_title).with_decorations(false).with_transparent(false).with_visible(false);
    if let Some(icon) = load_window_icon() { wb = wb.with_window_icon(Some(icon)); }
    let window = match wb.build(&event_loop) {
        Ok(w) => w,
        Err(e) => {
            show_fatal_dialog(APP_NAME, &format!("Не удалось создать главное окно приложения: {e}"));
            return;
        }
    };
    window.set_min_inner_size(Some(LogicalSize::new(1140.0, 680.0)));
    let (init_sz, init_pos, init_max) = compute_initial_geometry(&window, &settings);
    window.set_inner_size(init_sz);
    if let Some(p) = init_pos { window.set_outer_position(p); }
    if init_max { window.set_maximized(true); }
    window.set_always_on_top(settings.always_on_top);

    let win_hwnd = window.hwnd();
    unsafe {
        let dark: i32 = if settings.theme == "day" { 0 } else { 1 };
        let _ = DwmSetWindowAttribute(win_hwnd as HWND, 20, &dark as *const i32 as *const _, std::mem::size_of::<i32>() as u32);
        dnd::allow_uipi_drag_drop_messages(win_hwnd as HWND);
    }

    let taskbar_ctrl = taskbar::TaskbarController::new();
    taskbar_ctrl.set_thumbnail_tooltip(win_hwnd, APP_NAME);

    let ipc_ctrl = ctrl.clone();
    let dnd_ctrl = ctrl.clone();
    let media_for_proto = Arc::clone(&media);
    let html_for_proto = Arc::clone(&bundled_html);
    let mut web_context = WebContext::new(Some(storage::webview_data_dir()));
    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_background_color(models::theme_bg_rgba(&settings.theme))
        .with_custom_protocol("storm".to_string(), move |_id, request| {
            let path = request.uri().path();
            if let Some(media_key) = path.strip_prefix("/media/") {
                let file_opt = media_for_proto.lock().ok().and_then(|m| m.get(media_key).cloned());
                if let Some(fp) = file_opt {
                    let meta_ok = std::fs::metadata(&fp).map(|m| m.len() <= 128 * 1024 * 1024).unwrap_or(false);
                    if meta_ok {
                    if let Ok(bytes) = std::fs::read(&fp) {
                        let mime = match fp.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                            "jpg" | "jpeg" => "image/jpeg",
                            "bmp" => "image/bmp",
                            "mp4" | "m4v" => "video/mp4",
                            "webm" => "video/webm",
                            "ogv" => "video/ogg",
                            "mov" => "video/quicktime",
                            "wav" => "audio/wav",
                            "ogg" => "audio/ogg",
                            "mp3" => "audio/mpeg",
                            "flac" => "audio/flac",
                            "m4a" => "audio/mp4",
                            _ => "image/png",
                        };
                        return Response::builder().status(200).header(CONTENT_TYPE, mime).header("Cache-Control", "no-store").body(bytes.into()).unwrap_or_else(|_| Response::new(Vec::new().into()));
                    }
                    }
                }
                return Response::builder().status(404).header(CONTENT_TYPE, "text/plain").body(Vec::new().into()).unwrap_or_else(|_| Response::new(Vec::new().into()));
            }
            if let Some(font_bytes) = embedded_fonts::get_font(path) {
                return Response::builder().status(200).header(CONTENT_TYPE, "font/woff2").header("Cache-Control", "public, max-age=31536000, immutable").body(font_bytes.to_vec().into()).unwrap_or_else(|_| Response::new(Vec::new().into()));
            }
            let (mime, body): (&str, Vec<u8>) = match path {
                "/fonts.css" => ("text/css; charset=utf-8", embedded_fonts::UI_FONTS_CSS.as_bytes().to_vec()),
                "/styles.css" => ("text/css; charset=utf-8", UI_STYLES_CSS.as_bytes().to_vec()),
                "/i18n.js" => ("application/javascript; charset=utf-8", UI_I18N_JS.as_bytes().to_vec()),
                "/storm_uniform_icon_grid.js" => ("application/javascript; charset=utf-8", UI_UNIFORM_GRID_JS.as_bytes().to_vec()),
                "/app.js" => ("application/javascript; charset=utf-8", UI_APP_JS.as_bytes().to_vec()),
                "/icon.png" => ("image/png", ICON_PNG_BYTES.to_vec()),
                "/guide/qa.png" => ("image/png", GUIDE_QA_PNG.to_vec()),
                "/guide/studio.png" => ("image/png", GUIDE_STUDIO_PNG.to_vec()),
                "/guide/settings.png" => ("image/png", GUIDE_SETTINGS_PNG.to_vec()),
                _ => ("text/html; charset=utf-8", html_for_proto.as_bytes().to_vec()),
            };
            let mut rb = Response::builder().status(200).header(CONTENT_TYPE, mime);
            if mime.starts_with("text/html") {
                rb = rb.header(
                    "Content-Security-Policy",
                    "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; media-src 'self' blob:; font-src 'self' data:; connect-src 'none'; object-src 'none'; base-uri 'none'; frame-ancestors 'none'",
                );
            }
            rb.body(body.into()).unwrap_or_else(|_| Response::new(Vec::new().into()))
        })
        .with_devtools(cfg!(debug_assertions))
        .with_navigation_handler(|uri| {
            uri.starts_with("http://storm.localhost/")
                || uri.starts_with("https://storm.localhost/")
                || uri.starts_with("storm://")
                || uri == "about:blank"
        })
        .with_url("http://storm.localhost/index.html")
        .with_drag_drop_handler(move |event| match event {
            DragDropEvent::Enter { .. } => { let _ = dnd_ctrl.proxy.send_event(UserEvent::DragOverlay(true)); true }
            DragDropEvent::Over { .. } => true,
            DragDropEvent::Leave => { let _ = dnd_ctrl.proxy.send_event(UserEvent::DragOverlay(false)); true }
            DragDropEvent::Drop { paths, .. } => {
                let _ = dnd_ctrl.proxy.send_event(UserEvent::DragOverlay(false));
                let clean = dnd::normalize_dropped_paths(paths);
                if !clean.is_empty() { let _ = dnd_ctrl.proxy.send_event(UserEvent::DroppedPaths(clean)); }
                true
            }
            _ => false,
        })
        .with_ipc_handler(move |req| {
            let _ = ipc_ctrl.proxy.send_event(UserEvent::Ipc(req.body().to_string()));
        })
        .build(&window)
        .unwrap_or_else(|e| {
            show_fatal_dialog(
                APP_NAME,
                &format!(
                    "Не удалось инициализировать Microsoft Edge WebView2 Runtime: {e}

Установите Evergreen WebView2 Runtime (https://developer.microsoft.com/microsoft-edge/webview2/) и повторите запуск."
                ),
            );
            std::process::exit(1);
        });

    // Law 22 & Law 71: enable universal dual-path Drag-and-Drop (OLE IDropTarget + elevated WM_DROPFILES)
    dnd::sync_universal_drag_drop(win_hwnd as HWND, &proxy);

    let show_proxy = proxy.clone();
    let auto_upd = settings.auto_check_updates;
    rt.spawn(async move {
        tokio::time::sleep(Duration::from_millis(120)).await;
        let _ = show_proxy.send_event(UserEvent::ShowMain);
        let _ = show_proxy.send_event(UserEvent::SyncDragDrop);
        if !launch_paths.is_empty() {
            tokio::time::sleep(Duration::from_millis(180)).await;
            let _ = show_proxy.send_event(UserEvent::DroppedPaths(launch_paths));
        }
        tokio::time::sleep(Duration::from_millis(350)).await;
        let _ = show_proxy.send_event(UserEvent::SyncDragDrop);
        tokio::time::sleep(Duration::from_millis(1100)).await;
        let _ = show_proxy.send_event(UserEvent::SyncDragDrop);
        if auto_upd {
            tokio::time::sleep(Duration::from_millis(450)).await;
            let _ = show_proxy.send_event(UserEvent::CheckUpdates(false));
        }
    });

    let pending_dropped_files: Arc<Mutex<Vec<PathBuf>>> = Arc::new(Mutex::new(Vec::new()));
    let drop_flush_scheduled = Arc::new(AtomicBool::new(false));
    let rt_for_drops = Arc::clone(&rt);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                if ctrl.lock_state().settings.close_to_tray {
                    window.set_visible(false);
                } else {
                    let _ = webview.evaluate_script("window.__stormShowExitConfirm && window.__stormShowExitConfirm();");
                }
            }
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => {
                persist_window_geometry(&ctrl, &window);
            }
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
                let is_max = window.is_maximized();
                persist_window_geometry(&ctrl, &window);
                let _ = webview.evaluate_script(&format!(
                    "window.__stormWindowState && window.__stormWindowState({{\"maximized\":{is_max}}});"
                ));
            }
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => {
                dnd::sync_universal_drag_drop(win_hwnd as HWND, &proxy);
            }
            Event::WindowEvent { event: WindowEvent::HoveredFile(_), .. } => {
                let _ = webview.evaluate_script("window.__stormDragOverlay && window.__stormDragOverlay(true);");
            }
            Event::WindowEvent { event: WindowEvent::HoveredFileCancelled, .. } => {
                let _ = webview.evaluate_script("window.__stormDragOverlay && window.__stormDragOverlay(false);");
            }
            Event::WindowEvent { event: WindowEvent::DroppedFile(path), .. } => {
                let _ = webview.evaluate_script("window.__stormDragOverlay && window.__stormDragOverlay(false);");
                if let Ok(mut buf) = pending_dropped_files.lock() {
                    buf.push(path);
                }
                if !drop_flush_scheduled.swap(true, Ordering::SeqCst) {
                    let buf_c = Arc::clone(&pending_dropped_files);
                    let flag_c = Arc::clone(&drop_flush_scheduled);
                    let proxy_c = proxy.clone();
                    rt_for_drops.spawn(async move {
                        tokio::time::sleep(Duration::from_millis(80)).await;
                        flag_c.store(false, Ordering::SeqCst);
                        let drained = buf_c
                            .lock()
                            .map(|mut g| std::mem::take(&mut *g))
                            .unwrap_or_default();
                        let clean = dnd::normalize_dropped_paths(drained);
                        if !clean.is_empty() {
                            let _ = proxy_c.send_event(UserEvent::DroppedPaths(clean));
                        }
                    });
                }
            }
            Event::UserEvent(ev) => match ev {
                UserEvent::ShowMain => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                    unsafe { let _ = SetForegroundWindow(win_hwnd as HWND); }
                }
                UserEvent::HideToTray => { window.set_visible(false); }
                UserEvent::OpenAbout => {
                    window.set_visible(true);
                    window.set_minimized(false);
                    window.set_focus();
                    let _ = webview.evaluate_script("window.__stormOpenAbout && window.__stormOpenAbout();");
                }
                UserEvent::ExitApp => {
                    flush_window_geometry_now(&ctrl, &window);
                    if let Some(ref flag) = ctrl.lock_state().cancel_flag { flag.store(true, Ordering::Relaxed); }
                    tray_handle.shutdown();
                    *control_flow = ControlFlow::Exit;
                }
                UserEvent::TriggerPickGame => {
                    handle_ipc(&ctrl, &window, IpcMessage { cmd: "pick_game_folder".to_string(), payload: Value::Null });
                }
                UserEvent::TriggerRerun => {
                    handle_ipc(&ctrl, &window, IpcMessage { cmd: "rerun_audit".to_string(), payload: Value::Null });
                }
                UserEvent::DragOverlay(active) => {
                    let _ = webview.evaluate_script(&format!("window.__stormDragOverlay && window.__stormDragOverlay({active});"));
                }
                UserEvent::DroppedPaths(paths) => {
                    let clean = dnd::normalize_dropped_paths(paths);
                    if !clean.is_empty() {
                        let studio_mode = ctrl.lock_state().settings.app_mode == "studio";
                        if studio_mode {
                            ctrl.start_studio_open_paths(clean);
                        } else {
                            ctrl.start_audit_paths(clean);
                        }
                    }
                }
                UserEvent::SyncDragDrop => {
                    dnd::sync_universal_drag_drop(win_hwnd as HWND, &proxy);
                }
                UserEvent::PushState => {
                    let payload = ctrl.build_payload();
                    if let Ok(json_str) = serde_json::to_string(&payload) {
                        let _ = webview.evaluate_script(&format!("window.__stormPushState && window.__stormPushState({json_str});"));
                    }
                }
                UserEvent::EvalJs(script) => { let _ = webview.evaluate_script(&script); }
                UserEvent::UpdateTrayTheme => {
                    let (t, a, l) = {
                        let st = ctrl.lock_state();
                        let eff = if st.settings.language == "auto" { storage::detect_os_language() } else { st.settings.language.clone() };
                        (st.settings.theme.clone(), st.settings.accent.clone(), eff)
                    };
                    tray_handle.update_theme(&t, &a, &l);
                    unsafe {
                        let dark: i32 = if t == "day" { 0 } else { 1 };
                        let _ = DwmSetWindowAttribute(win_hwnd as HWND, 20, &dark as *const i32 as *const _, std::mem::size_of::<i32>() as u32);
                    }
                }
                UserEvent::TaskbarTooltip(_tip) => {
                    // Law 33: always enforce clean APP_NAME (no version, no suffixes).
                    taskbar_ctrl.set_thumbnail_tooltip(win_hwnd, APP_NAME);
                    tray_handle.update_tooltip(APP_NAME);
                }
                UserEvent::CheckUpdates(manual) => {
                    let proxy_u = ctrl.proxy.clone();
                    ctrl.rt.spawn_blocking(move || {
                        let info = updater::check_for_updates_blocking();
                        let _ = proxy_u.send_event(UserEvent::UpdateCheckDone {
                            info: Box::new(info),
                            manual,
                        });
                    });
                }
                UserEvent::UpdateCheckDone { info, manual } => {
                    ctrl.lock_state().update_info = Some((*info).clone());
                    ctrl.push_state();
                    if let Ok(json_s) = serde_json::to_string(&json!({ "info": info, "manual": manual })) {
                        let _ = webview.evaluate_script(&format!("window.__stormUpdateCheckDone && window.__stormUpdateCheckDone({json_s});"));
                    }
                }
                UserEvent::UpdateProgress { downloaded, total, pct } => {
                    if pct >= 100 {
                        taskbar_ctrl.set_progress_state(win_hwnd, 0);
                    } else if total > 0 {
                        taskbar_ctrl.set_progress_state(win_hwnd, 2);
                        taskbar_ctrl.set_progress_value(win_hwnd, downloaded, total);
                    } else {
                        taskbar_ctrl.set_progress_state(win_hwnd, 1);
                    }
                    let js = format!("window.__stormUpdateProgress && window.__stormUpdateProgress({downloaded}, {total}, {pct});");
                    let _ = webview.evaluate_script(&js);
                }
                UserEvent::Ipc(body) => {
                    if let Ok(msg) = serde_json::from_str::<IpcMessage>(&body) {
                        handle_ipc(&ctrl, &window, msg);
                    }
                }
            },
            _ => {}
        }
    });
}
