use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::ptr;
use std::sync::{Arc, Mutex};

use tao::event_loop::EventLoopProxy;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetMonitorInfoW,
    InvalidateRect, LineTo, MonitorFromPoint, MoveToEx, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos,
    GetMessageW, GetWindowLongPtrW, LoadCursorW, LoadImageW, PostMessageW, PostQuitMessage,
    RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    TranslateMessage, CW_USEDEFAULT, GWLP_USERDATA, HICON, HWND_TOPMOST, IDC_ARROW, IMAGE_ICON,
    LR_DEFAULTSIZE, LR_SHARED, MSG, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CONTEXTMENU, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WNDCLASSW, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::models::{theme_tray_colors, TrayThemeColors, UserEvent};

const WM_TRAY_ICON: u32 = WM_APP + 52;
const WM_UPDATE_TOOLTIP: u32 = WM_APP + 53;
const WM_EXIT_TRAY_THREAD: u32 = WM_APP + 54;
const WM_MOUSELEAVE: u32 = 0x02A3;

const CMD_OPEN: usize = 1001;
const CMD_PICK: usize = 1002;
const CMD_RERUN: usize = 1003;
const CMD_EXIT: usize = 1004;

const MENU_WIDTH: i32 = 296;
const ITEM_HEIGHT: i32 = 34;
const SEP_HEIGHT: i32 = 9;
const PAD_V: i32 = 5;
const MENU_HEIGHT: i32 = PAD_V * 2 + ITEM_HEIGHT * 4 + SEP_HEIGHT;

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_DONOTROUND: u32 = 1;

#[derive(Clone)]
struct TraySharedState {
    colors: TrayThemeColors,
    language: String,
    tooltip: String,
}

pub struct TrayHandle {
    hwnd: isize,
    shared: Arc<Mutex<TraySharedState>>,
}

impl TrayHandle {
    pub fn update_theme(&self, theme: &str, accent: &str, language: &str) {
        if let Ok(mut s) = self.shared.lock() {
            s.colors = theme_tray_colors(theme, accent);
            s.language = language.to_string();
        }
    }

    pub fn update_tooltip(&self, tooltip: &str) {
        if let Ok(mut s) = self.shared.lock() {
            s.tooltip = tooltip.to_string();
        }
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_UPDATE_TOOLTIP, 0, 0);
        }
    }

    pub fn shutdown(&self) {
        unsafe {
            PostMessageW(self.hwnd as HWND, WM_EXIT_TRAY_THREAD, 0, 0);
        }
    }
}

struct ThreadCtx {
    proxy: EventLoopProxy<UserEvent>,
    shared: Arc<Mutex<TraySharedState>>,
    nid: NOTIFYICONDATAW,
    menu_hwnd: HWND,
    hovered_idx: i32,
    tracking_mouse: bool,
}

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

// Strict STORM standard: clean text only, ZERO icons or emoji in tray menu.
fn menu_labels(lang: &str) -> (&'static str, &'static str, &'static str, &'static str) {
    match lang {
        "ru" => (
            "Развернуть STORM TRANSLATE GAMES AGENT",
            "Выбрать игру / ROM...",
            "Повторить проверку",
            "Выход",
        ),
        "de" => (
            "STORM TRANSLATE GAMES AGENT öffnen",
            "Spiel / ROM wählen...",
            "Prüfung wiederholen",
            "Beenden",
        ),
        "fr" => (
            "Ouvrir STORM TRANSLATE GAMES AGENT",
            "Choisir un jeu / ROM...",
            "Relancer l'audit",
            "Quitter",
        ),
        "es" => (
            "Abrir STORM TRANSLATE GAMES AGENT",
            "Elegir juego / ROM...",
            "Repetir auditoría",
            "Salir",
        ),
        "it" => (
            "Apri STORM TRANSLATE GAMES AGENT",
            "Scegli gioco / ROM...",
            "Ripeti verifica",
            "Esci",
        ),
        "pt" => (
            "Abrir STORM TRANSLATE GAMES AGENT",
            "Escolher jogo / ROM...",
            "Repetir auditoria",
            "Sair",
        ),
        "zh" => (
            "打开 STORM TRANSLATE GAMES AGENT",
            "选择游戏 / ROM...",
            "重新检测",
            "退出",
        ),
        "ja" => (
            "STORM TRANSLATE GAMES AGENT を開く",
            "ゲーム / ROM を選択...",
            "再チェック",
            "終了",
        ),
        "ko" => (
            "STORM TRANSLATE GAMES AGENT 열기",
            "게임 / ROM 선택...",
            "다시 검사",
            "종료",
        ),
        "hi" => (
            "STORM TRANSLATE GAMES AGENT खोलें",
            "गेम / ROM चुनें...",
            "जांच दोहराएं",
            "बाहर निकलें",
        ),
        _ => (
            "Open STORM TRANSLATE GAMES AGENT",
            "Select Game / ROM...",
            "Re-run Audit",
            "Exit",
        ),
    }
}

#[derive(Clone, Copy)]
struct MenuRow {
    top: i32,
    bottom: i32,
    cmd: usize,
    is_bold: bool,
}

fn menu_rows() -> [MenuRow; 4] {
    let r0 = PAD_V;
    let r1 = r0 + ITEM_HEIGHT;
    let r2 = r1 + ITEM_HEIGHT;
    let r3 = r2 + ITEM_HEIGHT + SEP_HEIGHT;
    [
        MenuRow { top: r0, bottom: r0 + ITEM_HEIGHT, cmd: CMD_OPEN, is_bold: true },
        MenuRow { top: r1, bottom: r1 + ITEM_HEIGHT, cmd: CMD_PICK, is_bold: false },
        MenuRow { top: r2, bottom: r2 + ITEM_HEIGHT, cmd: CMD_RERUN, is_bold: false },
        MenuRow { top: r3, bottom: r3 + ITEM_HEIGHT, cmd: CMD_EXIT, is_bold: false },
    ]
}

fn hit_test_row(y: i32) -> i32 {
    for (idx, row) in menu_rows().iter().enumerate() {
        if y >= row.top && y < row.bottom {
            return idx as i32;
        }
    }
    -1
}

unsafe fn set_tip_buffer(nid: &mut NOTIFYICONDATAW, text: &str) {
    nid.szTip = [0u16; 128];
    let wide: Vec<u16> = text.encode_utf16().collect();
    let max_len = nid.szTip.len().saturating_sub(1);
    let n = wide.len().min(max_len);
    nid.szTip[..n].copy_from_slice(&wide[..n]);
}

unsafe fn create_menu_font(bold: bool) -> HFONT {
    let face = to_wide("Segoe UI");
    CreateFontW(
        -13,
        0,
        0,
        0,
        if bold { FW_BOLD } else { FW_NORMAL } as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        OUT_DEFAULT_PRECIS as u32,
        CLIP_DEFAULT_PRECIS as u32,
        CLEARTYPE_QUALITY as u32,
        DEFAULT_PITCH as u32 | FF_SWISS as u32,
        face.as_ptr(),
    )
}

unsafe fn paint_menu(hwnd: HWND, ctx: &ThreadCtx) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.is_null() {
        return;
    }
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);

    let mem_dc = CreateCompatibleDC(hdc);
    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, mem_bmp);

    let (colors, lang) = match ctx.shared.lock() {
        Ok(s) => (s.colors, s.language.clone()),
        Err(_) => (theme_tray_colors("midnight", "#8B5CF6"), "ru".to_string()),
    };

    let bg_brush = CreateSolidBrush(colors.bg);
    FillRect(mem_dc, &rc, bg_brush);
    DeleteObject(bg_brush);

    let border_pen = CreatePen(PS_SOLID as i32, 1, colors.border);
    let old_pen = SelectObject(mem_dc, border_pen);
    MoveToEx(mem_dc, 0, 0, ptr::null_mut());
    LineTo(mem_dc, w - 1, 0);
    LineTo(mem_dc, w - 1, h - 1);
    LineTo(mem_dc, 0, h - 1);
    LineTo(mem_dc, 0, 0);
    SelectObject(mem_dc, old_pen);
    DeleteObject(border_pen);

    let labels = menu_labels(&lang);
    let texts = [labels.0, labels.1, labels.2, labels.3];
    let rows = menu_rows();

    let sep_y = rows[2].bottom + SEP_HEIGHT / 2;
    let sep_pen = CreatePen(PS_SOLID as i32, 1, colors.hover);
    let old_spen = SelectObject(mem_dc, sep_pen);
    MoveToEx(mem_dc, 12, sep_y, ptr::null_mut());
    LineTo(mem_dc, w - 12, sep_y);
    SelectObject(mem_dc, old_spen);
    DeleteObject(sep_pen);

    let font_reg = create_menu_font(false);
    let font_bold = create_menu_font(true);
    SetBkMode(mem_dc, TRANSPARENT as i32);

    for (idx, row) in rows.iter().enumerate() {
        let hovered = idx as i32 == ctx.hovered_idx;
        if hovered {
            let hrc = RECT { left: 4, top: row.top, right: w - 4, bottom: row.bottom };
            let hbrush = CreateSolidBrush(colors.hover);
            FillRect(mem_dc, &hrc, hbrush);
            DeleteObject(hbrush);
        }
        let f = if row.is_bold { font_bold } else { font_reg };
        let old_f = SelectObject(mem_dc, f);
        SetTextColor(mem_dc, if idx == 3 && hovered { 0x005E3FF4 } else { colors.text });
        let mut trc = RECT { left: 16, top: row.top, right: w - 14, bottom: row.bottom };
        let mut wide = to_wide(texts[idx]);
        DrawTextW(mem_dc, wide.as_mut_ptr(), -1, &mut trc, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        SelectObject(mem_dc, old_f);
    }

    DeleteObject(font_reg);
    DeleteObject(font_bold);
    BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    DeleteObject(mem_bmp);
    DeleteDC(mem_dc);
    EndPaint(hwnd, &ps);
}

unsafe fn show_popup_menu(ctx: &mut ThreadCtx) {
    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    let border_col = ctx
        .shared
        .lock()
        .map(|s| s.colors.border)
        .unwrap_or(0x00F65C8B);
    let _ = DwmSetWindowAttribute(
        ctx.menu_hwnd,
        DWMWA_BORDER_COLOR,
        &border_col as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );

    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let (mut x, mut y) = (pt.x, pt.y - MENU_HEIGHT);
    if GetMonitorInfoW(mon, &mut mi) != 0 {
        let wa = mi.rcWork;
        if x + MENU_WIDTH > wa.right {
            x = wa.right - MENU_WIDTH - 4;
        }
        if x < wa.left {
            x = wa.left + 4;
        }
        if y < wa.top {
            y = pt.y + 4;
        }
        if y + MENU_HEIGHT > wa.bottom {
            y = wa.bottom - MENU_HEIGHT - 4;
        }
    }
    ctx.hovered_idx = -1;
    SetWindowPos(
        ctx.menu_hwnd,
        HWND_TOPMOST,
        x,
        y,
        MENU_WIDTH,
        MENU_HEIGHT,
        SWP_SHOWWINDOW | SWP_NOACTIVATE,
    );
    ShowWindow(ctx.menu_hwnd, SW_SHOW);
    SetForegroundWindow(ctx.menu_hwnd);
    InvalidateRect(ctx.menu_hwnd, ptr::null(), 0);
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ThreadCtx;
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ctx_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_menu(hwnd, ctx);
            0
        }
        WM_MOUSEMOVE => {
            if !ctx.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                ctx.tracking_mouse = true;
            }
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test_row(y);
            if hit != ctx.hovered_idx {
                ctx.hovered_idx = hit;
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            ctx.tracking_mouse = false;
            if ctx.hovered_idx != -1 {
                ctx.hovered_idx = -1;
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let hit = hit_test_row(y);
            ShowWindow(hwnd, SW_HIDE);
            if hit >= 0 {
                let cmd = menu_rows()[hit as usize].cmd;
                match cmd {
                    CMD_OPEN => {
                        let _ = ctx.proxy.send_event(UserEvent::ShowMain);
                    }
                    CMD_PICK => {
                        let _ = ctx.proxy.send_event(UserEvent::ShowMain);
                        let _ = ctx.proxy.send_event(UserEvent::TriggerPickGame);
                    }
                    CMD_RERUN => {
                        let _ = ctx.proxy.send_event(UserEvent::TriggerRerun);
                    }
                    CMD_EXIT => {
                        let _ = ctx.proxy.send_event(UserEvent::ExitApp);
                    }
                    _ => {}
                }
            }
            0
        }
        WM_KEYDOWN => {
            if wparam as u16 == VK_ESCAPE {
                ShowWindow(hwnd, SW_HIDE);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_KILLFOCUS => {
            ShowWindow(hwnd, SW_HIDE);
            0
        }
        WM_ACTIVATE => {
            if (wparam & 0xFFFF) as u32 == WA_INACTIVE {
                ShowWindow(hwnd, SW_HIDE);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ThreadCtx;
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &mut *ctx_ptr;
    match msg {
        WM_TRAY_ICON => {
            let ev = (lparam & 0xFFFF) as u32;
            match ev {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    let _ = ctx.proxy.send_event(UserEvent::ShowMain);
                }
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    show_popup_menu(ctx);
                }
                _ => {}
            }
            0
        }
        WM_UPDATE_TOOLTIP => {
            if let Ok(s) = ctx.shared.lock() {
                set_tip_buffer(&mut ctx.nid, &s.tooltip);
            }
            Shell_NotifyIconW(NIM_MODIFY, &ctx.nid);
            0
        }
        WM_EXIT_TRAY_THREAD => {
            Shell_NotifyIconW(NIM_DELETE, &ctx.nid);
            if !ctx.menu_hwnd.is_null() {
                DestroyWindow(ctx.menu_hwnd);
            }
            DestroyWindow(hwnd);
            PostQuitMessage(0);
            0
        }
        WM_DESTROY => {
            Shell_NotifyIconW(NIM_DELETE, &ctx.nid);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub fn spawn_tray(
    proxy: EventLoopProxy<UserEvent>,
    theme: &str,
    accent: &str,
    language: &str,
) -> TrayHandle {
    let shared = Arc::new(Mutex::new(TraySharedState {
        colors: theme_tray_colors(theme, accent),
        language: language.to_string(),
        tooltip: format!("STORM TRANSLATE GAMES AGENT {}", env!("CARGO_PKG_VERSION")),
    }));
    let shared_clone = Arc::clone(&shared);
    let (tx, rx) = std::sync::mpsc::channel::<isize>();

    std::thread::spawn(move || unsafe {
        let hinst = GetModuleHandleW(ptr::null());
        let tray_cls = to_wide("STORM_TGA_TRAY_HOST_V1");
        let menu_cls = to_wide("STORM_TGA_TRAY_MENU_V1");
        let wc_tray = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinst,
            lpszClassName: tray_cls.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_tray);

        let wc_menu = WNDCLASSW {
            lpfnWndProc: Some(menu_wnd_proc),
            hInstance: hinst,
            hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
            lpszClassName: menu_cls.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc_menu);

        let tray_hwnd = CreateWindowExW(
            0,
            tray_cls.as_ptr(),
            to_wide("STORM TGA TRAY").as_ptr(),
            0,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null_mut(),
        );
        let menu_hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            menu_cls.as_ptr(),
            to_wide("STORM TGA MENU").as_ptr(),
            WS_POPUP | WS_CLIPSIBLINGS,
            0,
            0,
            MENU_WIDTH,
            MENU_HEIGHT,
            ptr::null_mut(),
            ptr::null_mut(),
            hinst,
            ptr::null_mut(),
        );
        let corner = DWMWCP_DONOTROUND;
        let _ = DwmSetWindowAttribute(
            menu_hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let icon_handle = LoadImageW(
            hinst,
            1 as *const u16,
            IMAGE_ICON,
            16,
            16,
            LR_DEFAULTSIZE | LR_SHARED,
        ) as HICON;

        let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
        nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = tray_hwnd;
        nid.uID = 1;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = WM_TRAY_ICON;
        nid.hIcon = icon_handle;
        let init_tip = shared_clone
            .lock()
            .map(|s| s.tooltip.clone())
            .unwrap_or_else(|_| "STORM TRANSLATE GAMES AGENT".to_string());
        set_tip_buffer(&mut nid, &init_tip);
        Shell_NotifyIconW(NIM_ADD, &nid);

        let mut ctx = Box::new(ThreadCtx {
            proxy,
            shared: shared_clone,
            nid,
            menu_hwnd,
            hovered_idx: -1,
            tracking_mouse: false,
        });
        let raw_ctx = ctx.as_mut() as *mut ThreadCtx as isize;
        SetWindowLongPtrW(tray_hwnd, GWLP_USERDATA, raw_ctx);
        SetWindowLongPtrW(menu_hwnd, GWLP_USERDATA, raw_ctx);

        let _ = tx.send(tray_hwnd as isize);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });

    let hwnd = rx.recv().unwrap_or(0);
    TrayHandle { hwnd, shared }
}
