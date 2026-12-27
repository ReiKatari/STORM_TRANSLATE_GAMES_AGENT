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
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_RIGHT,
    DT_RTLREADING, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_BOLD, FW_NORMAL, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, SRCCOPY, TRANSPARENT,
};
use std::path::PathBuf;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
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
    WA_INACTIVE, WM_ACTIVATE, WM_APP, WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONUP,
    WNDCLASSW, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::models::{theme_tray_colors, TrayThemeColors, UserEvent, APP_NAME};

pub const DEFAULT_TRAY_TOOLTIP: &str = APP_NAME;

const WM_TRAY_ICON: u32 = WM_APP + 52;
const WM_UPDATE_TOOLTIP: u32 = WM_APP + 53;
const WM_EXIT_TRAY_THREAD: u32 = WM_APP + 54;
pub const WM_RESTORE_MAIN: u32 = WM_APP + 55;
pub const WM_COPYDATA_MAGIC: usize = 0x5354_4741;
pub const TRAY_HOST_CLASS: &str = "STORM_TGA_TRAY_HOST_V1";
const WM_MOUSELEAVE: u32 = 0x02A3;

const CMD_OPEN: usize = 1001;
const CMD_PICK: usize = 1002;
const CMD_RERUN: usize = 1003;
const CMD_UPDATES: usize = 1004;
const CMD_ABOUT: usize = 1005;
const CMD_EXIT: usize = 1006;

const MENU_WIDTH: i32 = 304;
const ITEM_HEIGHT: i32 = 34;
const SEP_HEIGHT: i32 = 9;
const PAD_V: i32 = 5;
const MENU_HEIGHT: i32 = PAD_V * 2 + ITEM_HEIGHT * 6 + SEP_HEIGHT;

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

    // Law 33: System tray tooltip must ALWAYS be strictly the clean APP_NAME
    // (no version number, no underscores, no suffixes or counters).
    pub fn update_tooltip(&self, _tooltip: &str) {
        if let Ok(mut s) = self.shared.lock() {
            s.tooltip = DEFAULT_TRAY_TOOLTIP.to_string();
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

fn is_rtl_lang(lang: &str) -> bool {
    matches!(lang, "ar" | "ur")
}

// Strict STORM standard: clean text only, ZERO icons or emoji in tray menu.
fn menu_labels(
    lang: &str,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match lang {
        "de" => (
            "STORM TRANSLATE GAMES AGENT öffnen",
            "Spiel / ROM wählen...",
            "Prüfung wiederholen",
            "Nach Updates suchen",
            "Über das Programm",
            "Beenden",
        ),
        "es" => (
            "Abrir STORM TRANSLATE GAMES AGENT",
            "Elegir juego / ROM...",
            "Repetir auditoría",
            "Buscar actualizaciones",
            "Acerca de",
            "Salir",
        ),
        "fr" => (
            "Ouvrir STORM TRANSLATE GAMES AGENT",
            "Choisir un jeu / ROM...",
            "Relancer l'audit",
            "Vérifier les mises à jour",
            "À propos",
            "Quitter",
        ),
        "it" => (
            "Apri STORM TRANSLATE GAMES AGENT",
            "Scegli gioco / ROM...",
            "Ripeti verifica",
            "Controlla aggiornamenti",
            "Informazioni",
            "Esci",
        ),
        "pt-BR" | "pt" => (
            "Abrir STORM TRANSLATE GAMES AGENT",
            "Escolher jogo / ROM...",
            "Repetir auditoria",
            "Verificar atualizações",
            "Sobre",
            "Sair",
        ),
        "vi" => (
            "Mở STORM TRANSLATE GAMES AGENT",
            "Chọn game / ROM...",
            "Kiểm tra lại",
            "Kiểm tra cập nhật",
            "Giới thiệu",
            "Thoát",
        ),
        "be" => (
            "Адкрыць STORM TRANSLATE GAMES AGENT",
            "Выбраць гульню / ROM...",
            "Паўтарыць праверку",
            "Праверыць абнаўленні",
            "Пра праграму",
            "Выхад",
        ),
        "ru" => (
            "Развернуть STORM TRANSLATE GAMES AGENT",
            "Выбрать игру / ROM...",
            "Повторить проверку",
            "Проверить обновления",
            "О программе",
            "Выход",
        ),
        "uk" => (
            "Відкрити STORM TRANSLATE GAMES AGENT",
            "Вибрати гру / ROM...",
            "Повторити перевірку",
            "Перевірити оновлення",
            "Про програму",
            "Вихід",
        ),
        "ur" => (
            "STORM TRANSLATE GAMES AGENT کھولیں",
            "گیم / ROM منتخب کریں...",
            "دوبارہ جانچ کریں",
            "اپ ڈیٹس چیک کریں",
            "پروگرام کے بارے میں",
            "باہر نکلیں",
        ),
        "ar" => (
            "فتح STORM TRANSLATE GAMES AGENT",
            "اختر لعبة / ROM...",
            "إعادة الفحص",
            "التحقق من التحديثات",
            "حول البرنامج",
            "خروج",
        ),
        "hi" => (
            "STORM TRANSLATE GAMES AGENT खोलें",
            "गेम / ROM चुनें...",
            "जांच दोहराएं",
            "अपडेट जांचें",
            "प्रोग्राम के बारे में",
            "बाहर निकलें",
        ),
        "bn" => (
            "STORM TRANSLATE GAMES AGENT খুলুন",
            "গেম / ROM নির্বাচন...",
            "পুনরায় পরীক্ষা",
            "আপডেট পরীক্ষা করুন",
            "অ্যাপ সম্পর্কে",
            "প্রস্থান",
        ),
        "ja" => (
            "STORM TRANSLATE GAMES AGENT を開く",
            "ゲーム / ROM を選択...",
            "再チェック",
            "更新を確認",
            "アプリについて",
            "終了",
        ),
        "zh" => (
            "打开 STORM TRANSLATE GAMES AGENT",
            "选择游戏 / ROM...",
            "重新检测",
            "检查更新",
            "关于程序",
            "退出",
        ),
        _ => (
            "Open STORM TRANSLATE GAMES AGENT",
            "Select Game / ROM...",
            "Re-run Audit",
            "Check for Updates",
            "About",
            "Exit",
        ),
    }
}

#[derive(Clone, Copy)]
struct MenuRow {
    top: i32,
    bottom: i32,
    cmd: Option<usize>,
    is_bold: bool,
}

fn menu_rows() -> [MenuRow; 7] {
    let r0 = PAD_V;
    let r1 = r0 + ITEM_HEIGHT;
    let r2 = r1 + ITEM_HEIGHT;
    let r3 = r2 + ITEM_HEIGHT;
    let r4 = r3 + ITEM_HEIGHT;
    let r5 = r4 + ITEM_HEIGHT;
    let r6 = r5 + SEP_HEIGHT;
    let r7 = r6 + ITEM_HEIGHT;
    [
        MenuRow { top: r0, bottom: r1, cmd: Some(CMD_OPEN), is_bold: true },
        MenuRow { top: r1, bottom: r2, cmd: Some(CMD_PICK), is_bold: false },
        MenuRow { top: r2, bottom: r3, cmd: Some(CMD_RERUN), is_bold: false },
        MenuRow { top: r3, bottom: r4, cmd: Some(CMD_UPDATES), is_bold: false },
        MenuRow { top: r4, bottom: r5, cmd: Some(CMD_ABOUT), is_bold: false },
        MenuRow { top: r5, bottom: r6, cmd: None, is_bold: false },
        MenuRow { top: r6, bottom: r7, cmd: Some(CMD_EXIT), is_bold: false },
    ]
}

fn hit_test_row(y: i32) -> i32 {
    for (idx, row) in menu_rows().iter().enumerate() {
        if row.cmd.is_some() && y >= row.top && y < row.bottom {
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
        Err(_) => (theme_tray_colors("midnight", "#8B5CF6"), "en".to_string()),
    };
    let rtl = is_rtl_lang(&lang);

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
    let rows = menu_rows();

    let font_reg = create_menu_font(false);
    let font_bold = create_menu_font(true);
    SetBkMode(mem_dc, TRANSPARENT as i32);

    let draw_flags = if rtl {
        DT_RIGHT | DT_RTLREADING | DT_VCENTER | DT_SINGLELINE
    } else {
        DT_LEFT | DT_VCENTER | DT_SINGLELINE
    };

    for (idx, row) in rows.iter().enumerate() {
        if let Some(cmd) = row.cmd {
            let hovered = idx as i32 == ctx.hovered_idx;
            if hovered {
                let hrc = RECT {
                    left: 4,
                    top: row.top + 1,
                    right: w - 4,
                    bottom: row.bottom - 1,
                };
                let hbrush = CreateSolidBrush(colors.hover);
                FillRect(mem_dc, &hrc, hbrush);
                DeleteObject(hbrush);

                let bar_rc = if rtl {
                    RECT { left: w - 7, top: row.top + 6, right: w - 4, bottom: row.bottom - 6 }
                } else {
                    RECT { left: 4, top: row.top + 6, right: 7, bottom: row.bottom - 6 }
                };
                let bbrush = CreateSolidBrush(colors.border);
                FillRect(mem_dc, &bar_rc, bbrush);
                DeleteObject(bbrush);
            }
            let text = match cmd {
                CMD_OPEN => labels.0,
                CMD_PICK => labels.1,
                CMD_RERUN => labels.2,
                CMD_UPDATES => labels.3,
                CMD_ABOUT => labels.4,
                CMD_EXIT => labels.5,
                _ => "",
            };
            let f = if row.is_bold { font_bold } else { font_reg };
            let old_f = SelectObject(mem_dc, f);
            SetTextColor(
                mem_dc,
                if cmd == CMD_EXIT && hovered { 0x005E3FF4 } else { colors.text },
            );
            let mut trc = RECT { left: 16, top: row.top, right: w - 16, bottom: row.bottom };
            let mut wide = to_wide(text);
            let char_len = wide.len().saturating_sub(1) as i32;
            DrawTextW(mem_dc, wide.as_mut_ptr(), char_len, &mut trc, draw_flags);
            SelectObject(mem_dc, old_f);
        } else {
            let sep_y = (row.top + row.bottom) / 2;
            let sep_pen = CreatePen(PS_SOLID as i32, 1, colors.muted);
            let old_spen = SelectObject(mem_dc, sep_pen);
            MoveToEx(mem_dc, 12, sep_y, ptr::null_mut());
            LineTo(mem_dc, w - 12, sep_y);
            SelectObject(mem_dc, old_spen);
            DeleteObject(sep_pen);
        }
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
    let corner = DWMWCP_DONOTROUND;
    let _ = DwmSetWindowAttribute(
        ctx.menu_hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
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
    ctx.tracking_mouse = false;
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
                if let Some(cmd) = menu_rows()[hit as usize].cmd {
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
                        CMD_UPDATES => {
                            let _ = ctx.proxy.send_event(UserEvent::CheckUpdates(true));
                        }
                        CMD_ABOUT => {
                            let _ = ctx.proxy.send_event(UserEvent::OpenAbout);
                        }
                        CMD_EXIT => {
                            let _ = ctx.proxy.send_event(UserEvent::ExitApp);
                        }
                        _ => {}
                    }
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
                    ShowWindow(ctx.menu_hwnd, SW_HIDE);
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
            // Law 33: always enforce clean APP_NAME without version or suffixes.
            set_tip_buffer(&mut ctx.nid, DEFAULT_TRAY_TOOLTIP);
            Shell_NotifyIconW(NIM_MODIFY, &ctx.nid);
            0
        }
        WM_RESTORE_MAIN => {
            ShowWindow(ctx.menu_hwnd, SW_HIDE);
            let _ = ctx.proxy.send_event(UserEvent::ShowMain);
            0
        }
        WM_COPYDATA => {
            let cds = lparam as *const COPYDATASTRUCT;
            if !cds.is_null() {
                let data = &*cds;
                if data.dwData == WM_COPYDATA_MAGIC && !data.lpData.is_null() && data.cbData > 0 && data.cbData <= 65_536 {
                    let bytes = std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
                    if let Ok(text) = std::str::from_utf8(bytes) {
                        let paths: Vec<PathBuf> = text
                            .lines()
                            .map(|l| l.trim())
                            .filter(|l| !l.is_empty())
                            .map(PathBuf::from)
                            .filter(|p| p.exists())
                            .collect();
                        ShowWindow(ctx.menu_hwnd, SW_HIDE);
                        let _ = ctx.proxy.send_event(UserEvent::ShowMain);
                        if !paths.is_empty() {
                            let _ = ctx.proxy.send_event(UserEvent::DroppedPaths(paths));
                        }
                        return 1;
                    }
                }
            }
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
        tooltip: DEFAULT_TRAY_TOOLTIP.to_string(),
    }));
    let shared_clone = Arc::clone(&shared);
    let (tx, rx) = std::sync::mpsc::channel::<isize>();

    std::thread::Builder::new()
        .name("storm-tray".to_string())
        .spawn(move || unsafe {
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
                to_wide("STORM_TGA_TRAY_HOST").as_ptr(),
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
                to_wide("STORM_TGA_TRAY_MENU").as_ptr(),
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
                1usize as *const u16,
                IMAGE_ICON,
                0,
                0,
                LR_DEFAULTSIZE | LR_SHARED,
            ) as HICON;

            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = tray_hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            nid.uCallbackMessage = WM_TRAY_ICON;
            nid.hIcon = icon_handle;
            set_tip_buffer(&mut nid, DEFAULT_TRAY_TOOLTIP);
            Shell_NotifyIconW(NIM_ADD, &nid);

            let ctx = Box::new(ThreadCtx {
                proxy,
                shared: shared_clone,
                nid,
                menu_hwnd,
                hovered_idx: -1,
                tracking_mouse: false,
            });
            let ctx_ptr = Box::into_raw(ctx);
            SetWindowLongPtrW(tray_hwnd, GWLP_USERDATA, ctx_ptr as isize);
            SetWindowLongPtrW(menu_hwnd, GWLP_USERDATA, ctx_ptr as isize);

            let _ = tx.send(tray_hwnd as isize);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = Box::from_raw(ctx_ptr);
        })
        .expect("Failed to spawn tray thread");

    let hwnd = rx.recv().unwrap_or(0);
    TrayHandle { hwnd, shared }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_tooltip_is_clean_app_name_without_version() {
        assert_eq!(DEFAULT_TRAY_TOOLTIP, APP_NAME);
        assert!(!DEFAULT_TRAY_TOOLTIP.contains('_'));
        assert!(!DEFAULT_TRAY_TOOLTIP.chars().any(|c| c.is_ascii_digit()));
        assert_eq!(DEFAULT_TRAY_TOOLTIP, DEFAULT_TRAY_TOOLTIP.to_ascii_uppercase());
    }

    #[test]
    fn all_16_tray_languages_are_clean_and_ascii_hyphen() {
        let langs = [
            "de", "en", "es", "fr", "it", "pt-BR", "vi", "be", "ru", "uk", "ur", "ar", "hi", "bn",
            "ja", "zh",
        ];
        let forbidden = ['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}'];
        for l in langs {
            let (a, b, c, d, e, f) = menu_labels(l);
            for txt in [a, b, c, d, e, f] {
                assert!(!txt.trim().is_empty(), "empty label for {l}");
                for ch in forbidden {
                    assert!(!txt.contains(ch), "forbidden dash in {l}: {txt}");
                }
                assert!(
                    !txt.chars().any(|ch| ('\u{1F300}'..='\u{1FAFF}').contains(&ch)),
                    "emoji found in tray label for {l}: {txt}"
                );
            }
        }
    }
}
