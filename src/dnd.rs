//! Universal Windows Drag-and-Drop Engine (STORM UI Law 22 & Law 71 / G-DRAG-DROP-LIVE).
//!
//! Solves both normal-privilege and elevated (UAC Administrator) Drag-and-Drop across
//! WebView2 (`WRY_WEBVIEW` -> `Chrome_WidgetWin_0` -> `Chrome_WidgetWin_1` -> `Chrome_RenderWidgetHostHWND`)
//! and top-level `tao` HWNDs:
//! - Normal (`TokenElevation == 0`): preserves `wry`'s OLE `IDropTarget` (glowing drag overlay +
//!   long-path `IShellItemArray`), while also allowing `WM_DROPFILES` fallback and `tao`
//!   `WindowEvent::DroppedFile`.
//! - Elevated (`TokenElevation == 1`): Windows UIPI unconditionally blocks OLE `IDropTarget`
//!   from Medium-Integrity Explorer. Revoking OLE `IDropTarget` (`RevokeDragDrop`) on the main
//!   window and every child HWND (`EnumChildWindows`) lets Explorer fall back cleanly to
//!   `WM_DROPFILES` across 100% of the window surface, backed by `ChangeWindowMessageFilterEx`
//!   for all 3 UIPI messages (`WM_DROPFILES 0x0233`, `WM_COPYDATA 0x004A`,
//!   `WM_COPYGLOBALDATA 0x0049`), `DragAcceptFiles`, and `SetWindowSubclass` (`WM_DROPFILES`).

use std::collections::HashSet;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr;
use std::sync::{Mutex, OnceLock};

use tao::event_loop::EventLoopProxy;
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows_sys::Win32::System::Ole::RevokeDragDrop;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetCurrentProcessId, GetCurrentThreadId, OpenProcessToken,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, DragAcceptFiles, DragFinish, DragQueryFileW, RemoveWindowSubclass,
    SetWindowSubclass, HDROP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilter, ChangeWindowMessageFilterEx, EnumChildWindows,
    GetWindowThreadProcessId, MSGFLT_ALLOW,
};

use crate::models::{clean_windows_path, UserEvent};

pub const WM_DROPFILES_MSG: u32 = 0x0233;
pub const WM_COPYDATA_MSG: u32 = 0x004A;
pub const WM_COPYGLOBALDATA_MSG: u32 = 0x0049;
const WM_NCDESTROY_MSG: u32 = 0x0082;
const DND_SUBCLASS_ID: usize = 0x5354_444E; // "STDN"

pub const UIPI_DRAG_DROP_MESSAGES: [u32; 3] = [
    WM_DROPFILES_MSG,
    WM_COPYDATA_MSG,
    WM_COPYGLOBALDATA_MSG,
];

static SUBCLASSED_HWNDS: OnceLock<Mutex<HashSet<isize>>> = OnceLock::new();
static DND_PROXY: OnceLock<EventLoopProxy<UserEvent>> = OnceLock::new();
static IS_ELEVATED_CACHE: OnceLock<bool> = OnceLock::new();
static PROCESS_WIDE_DND_FILTER: OnceLock<()> = OnceLock::new();

fn subclassed_set() -> &'static Mutex<HashSet<isize>> {
    SUBCLASSED_HWNDS.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Returns `true` when the current process token is elevated (Administrator / High Integrity).
pub fn is_process_elevated() -> bool {
    *IS_ELEVATED_CACHE.get_or_init(|| unsafe {
        let mut token: HANDLE = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return false;
        }
        let mut elev = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            &mut elev as *mut TOKEN_ELEVATION as *mut _,
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        let _ = CloseHandle(token);
        ok != 0 && elev.TokenIsElevated != 0
    })
}

/// Decide whether OLE `IDropTarget` must be revoked so Explorer falls back to `WM_DROPFILES`.
pub fn should_revoke_ole_drop_target(elevated: bool) -> bool {
    elevated
}

/// Returns `true` only for safe local drive paths (`C:\...`, `F:\...`, `\\?\C:\...`).
/// Rejects remote UNC paths (`\\server\share`, `//server/share`, `\\?\UNC\...`) and
/// Win32 device / NT namespace paths (`\\.\...`, `\\?\GLOBALROOT...`, `\\?\Volume...`).
pub fn is_safe_local_drop_path(path_str: &str) -> bool {
    let trimmed = path_str.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return false;
    }
    let norm = trimmed.replace('/', "\\");
    if let Some(rest) = norm.strip_prefix(r"\\?\") {
        let bytes = rest.as_bytes();
        return bytes.len() >= 3
            && bytes[0].is_ascii_alphabetic()
            && bytes[1] == b':'
            && bytes[2] == b'\\';
    }
    if norm.starts_with(r"\\") || norm.starts_with('\\') {
        return false;
    }
    let bytes = norm.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\'
}

/// Normalize, filter unsafe UNC/device paths, strip `\\?\` extended prefixes, and deduplicate.
pub fn normalize_dropped_paths(raw: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(raw.len());
    for p in raw {
        let raw_str = p.to_string_lossy();
        if !is_safe_local_drop_path(&raw_str) {
            continue;
        }
        let cleaned = clean_windows_path(&p);
        let trimmed = cleaned.trim();
        if trimmed.is_empty() || !is_safe_local_drop_path(trimmed) {
            continue;
        }
        let key = trimmed.to_lowercase();
        if seen.insert(key) {
            out.push(PathBuf::from(trimmed));
        }
    }
    out
}

/// Allow UIPI messages required for cross-integrity `WM_DROPFILES` delivery on `hwnd`.
/// Process-wide filter is applied once for `WM_DROPFILES` and `WM_COPYGLOBALDATA` only;
/// `WM_COPYDATA` is strictly scoped per-HWND via `ChangeWindowMessageFilterEx`.
pub unsafe fn allow_uipi_drag_drop_messages(hwnd: HWND) {
    PROCESS_WIDE_DND_FILTER.get_or_init(|| {
        let _ = ChangeWindowMessageFilter(WM_DROPFILES_MSG, MSGFLT_ALLOW);
        let _ = ChangeWindowMessageFilter(WM_COPYGLOBALDATA_MSG, MSGFLT_ALLOW);
    });
    if !hwnd.is_null() {
        for &msg in &UIPI_DRAG_DROP_MESSAGES {
            let _ = ChangeWindowMessageFilterEx(hwnd, msg, MSGFLT_ALLOW, ptr::null_mut());
        }
    }
}

/// Extract all dropped file/folder paths from a Win32 `HDROP` handle (dynamic length, Unicode-safe).
/// Caller remains responsible for calling `DragFinish(hdrop)` after extraction.
pub unsafe fn extract_hdrop_paths(hdrop: HDROP) -> Vec<PathBuf> {
    if hdrop.is_null() {
        return Vec::new();
    }
    let count = DragQueryFileW(hdrop, 0xFFFF_FFFF, ptr::null_mut(), 0);
    if count == 0 || count == 0xFFFF_FFFF {
        return Vec::new();
    }
    let capped = count.min(4096);
    let mut paths = Vec::with_capacity(capped as usize);
    for idx in 0..capped {
        let len = DragQueryFileW(hdrop, idx, ptr::null_mut(), 0) as usize;
        if len == 0 {
            continue;
        }
        let mut buf = vec![0u16; len + 1];
        let copied = DragQueryFileW(hdrop, idx, buf.as_mut_ptr(), (len + 1) as u32) as usize;
        if copied > 0 {
            let os = OsString::from_wide(&buf[..copied]);
            paths.push(PathBuf::from(os));
        }
    }
    normalize_dropped_paths(paths)
}

unsafe extern "system" fn dnd_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    if msg == WM_DROPFILES_MSG {
        let hdrop = wparam as HDROP;
        let paths = extract_hdrop_paths(hdrop);
        DragFinish(hdrop);
        if !paths.is_empty() {
            if let Some(proxy) = DND_PROXY.get() {
                let _ = proxy.send_event(UserEvent::DragOverlay(false));
                let _ = proxy.send_event(UserEvent::DroppedPaths(paths));
            }
        }
        return 0;
    }
    if msg == WM_NCDESTROY_MSG {
        if let Ok(mut set) = subclassed_set().lock() {
            set.remove(&(hwnd as isize));
        }
        let _ = RemoveWindowSubclass(hwnd, Some(dnd_subclass_proc), uid_subclass);
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

unsafe fn install_wm_dropfiles_subclass(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let key = hwnd as isize;
    {
        let Ok(mut set) = subclassed_set().lock() else {
            return;
        };
        if !set.insert(key) {
            return;
        }
    }
    if SetWindowSubclass(hwnd, Some(dnd_subclass_proc), DND_SUBCLASS_ID, 0) == 0 {
        if let Ok(mut set) = subclassed_set().lock() {
            set.remove(&key);
        }
    }
}

unsafe extern "system" fn collect_child_hwnds_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam != 0 {
        let list = &mut *(lparam as *mut Vec<HWND>);
        list.push(hwnd);
    }
    1
}

/// Synchronize Drag-and-Drop across `main_hwnd` and all child HWNDs (including WebView2 children).
/// Idempotent: safe to call after WebView creation, after `ShowMain`, and on window focus.
pub fn sync_universal_drag_drop(main_hwnd: HWND, proxy: &EventLoopProxy<UserEvent>) {
    if main_hwnd.is_null() {
        return;
    }
    let _ = DND_PROXY.set(proxy.clone());
    let elevated = is_process_elevated();
    let revoke_ole = should_revoke_ole_drop_target(elevated);
    unsafe {
        let current_pid = GetCurrentProcessId();
        let current_tid = GetCurrentThreadId();
        let mut hwnds: Vec<HWND> = vec![main_hwnd];
        let _ = EnumChildWindows(
            main_hwnd,
            Some(collect_child_hwnds_cb),
            &mut hwnds as *mut Vec<HWND> as LPARAM,
        );

        for h in hwnds {
            let mut owner_pid: u32 = 0;
            let owner_tid = GetWindowThreadProcessId(h, &mut owner_pid);

            if revoke_ole {
                // When elevated (TokenElevation == 1), Windows UIPI blocks OLE IDropTarget.
                // Revoking OLE IDropTarget on main + WebView2 child HWNDs allows Explorer to
                // walk up to the first WS_EX_ACCEPTFILES ancestor and deliver WM_DROPFILES.
                let _ = RevokeDragDrop(h);
            }

            if owner_pid == current_pid && owner_tid == current_tid {
                allow_uipi_drag_drop_messages(h);
                DragAcceptFiles(h, 1);
                install_wm_dropfiles_subclass(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows_sys::Win32::UI::Shell::DROPFILES;

    unsafe fn build_test_hdrop(paths: &[&str]) -> HDROP {
        let mut wide_chars: Vec<u16> = Vec::new();
        for p in paths {
            wide_chars.extend(OsStr::new(p).encode_wide());
            wide_chars.push(0);
        }
        wide_chars.push(0); // double-null terminator

        let header_size = std::mem::size_of::<DROPFILES>();
        let total_bytes = header_size + wide_chars.len() * std::mem::size_of::<u16>();
        let hmem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes);
        assert!(!hmem.is_null(), "GlobalAlloc failed");
        let base = GlobalLock(hmem) as *mut u8;
        assert!(!base.is_null(), "GlobalLock failed");

        let df = base as *mut DROPFILES;
        (*df).pFiles = header_size as u32;
        (*df).pt = POINT { x: 0, y: 0 };
        (*df).fNC = 0;
        (*df).fWide = 1;

        ptr::copy_nonoverlapping(
            wide_chars.as_ptr() as *const u8,
            base.add(header_size),
            wide_chars.len() * std::mem::size_of::<u16>(),
        );
        GlobalUnlock(hmem);
        hmem as HDROP
    }

    #[test]
    fn test_uipi_message_constants_complete() {
        assert!(UIPI_DRAG_DROP_MESSAGES.contains(&0x0233)); // WM_DROPFILES
        assert!(UIPI_DRAG_DROP_MESSAGES.contains(&0x004A)); // WM_COPYDATA
        assert!(UIPI_DRAG_DROP_MESSAGES.contains(&0x0049)); // WM_COPYGLOBALDATA
    }

    #[test]
    fn test_should_revoke_ole_only_when_elevated() {
        assert!(!should_revoke_ole_drop_target(false));
        assert!(should_revoke_ole_drop_target(true));
    }

    #[test]
    fn test_is_safe_local_drop_path_blocks_unc_and_device_paths() {
        assert!(is_safe_local_drop_path(r"C:\Games\Test\rom.nes"));
        assert!(is_safe_local_drop_path(r"F:\TRANSLATE GAMES\Игра 1"));
        assert!(is_safe_local_drop_path("C:/Games/Test/rom.nes"));
        assert!(is_safe_local_drop_path(r"\\?\C:\Very\Long\Path\rom.nes"));
        assert!(is_safe_local_drop_path(r"\\?\F:\"));

        assert!(!is_safe_local_drop_path(""));
        assert!(!is_safe_local_drop_path("   "));
        assert!(!is_safe_local_drop_path(r"\\server\share\file.iso"));
        assert!(!is_safe_local_drop_path("//server/share/file.iso"));
        assert!(!is_safe_local_drop_path(r"\\?\UNC\server\share\file.iso"));
        assert!(!is_safe_local_drop_path(r"\\?\unc\server\share\file.iso"));
        assert!(!is_safe_local_drop_path(r"\\.\PhysicalDrive0"));
        assert!(!is_safe_local_drop_path(r"\\.\C:"));
        assert!(!is_safe_local_drop_path("//./pipe/storm"));
        assert!(!is_safe_local_drop_path(r"\\?\GLOBALROOT\Device\Harddisk0"));
        assert!(!is_safe_local_drop_path(
            r"\\?\Volume{12345678-1234-1234-1234-123456789abc}\rom.nes"
        ));
        assert!(!is_safe_local_drop_path(r"\??\C:\Windows\System32"));
        assert!(!is_safe_local_drop_path("C:"));
        assert!(!is_safe_local_drop_path("C:\\bad\0path"));
    }

    #[test]
    fn test_normalize_dropped_paths_strips_unc_and_dedups() {
        let raw = vec![
            PathBuf::from(r"\\?\F:\TRANSLATE GAMES\Игра 1\rom.nes"),
            PathBuf::from(r"F:\TRANSLATE GAMES\игра 1\ROM.NES"),
            PathBuf::from(r"\\attacker\share\evil.iso"),
            PathBuf::from(r"\\?\UNC\attacker\share\evil2.iso"),
            PathBuf::from(r"\\.\PhysicalDrive0"),
            PathBuf::from(r"\\?\GLOBALROOT\Device\Harddisk0"),
            PathBuf::from("   "),
            PathBuf::from(r"F:\TRANSLATE GAMES\Game 2"),
        ];
        let out = normalize_dropped_paths(raw);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0], PathBuf::from(r"F:\TRANSLATE GAMES\Игра 1\rom.nes"));
        assert_eq!(out[1], PathBuf::from(r"F:\TRANSLATE GAMES\Game 2"));
    }

    #[test]
    fn test_extract_hdrop_paths_reads_unicode_and_filters_unsafe() {
        unsafe {
            let input = [
                r"F:\TRANSLATE GAMES\Shadow Man (N64)\Shadow Man.z64",
                r"\\evil\share\payload.iso",
                r"F:\TRANSLATE GAMES\Кириллица Папка\Хроники Игры.iso",
                r"\\.\PhysicalDrive0",
            ];
            let hdrop = build_test_hdrop(&input);
            let extracted = extract_hdrop_paths(hdrop);
            DragFinish(hdrop);
            assert_eq!(extracted.len(), 2);
            assert_eq!(extracted[0], PathBuf::from(input[0]));
            assert_eq!(extracted[1], PathBuf::from(input[2]));
        }
    }
}
