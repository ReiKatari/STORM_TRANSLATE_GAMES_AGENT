use std::cell::{Cell, RefCell};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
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
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    ChangeWindowMessageFilterEx, CreateWindowExW, DefWindowProcW, DestroyWindow,
    DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetWindowLongPtrW, LoadCursorW,
    LoadImageW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    CW_USEDEFAULT, GWLP_USERDATA, HICON, HWND_TOPMOST, IDC_ARROW, IMAGE_ICON, LR_DEFAULTSIZE,
    LR_SHARED, MSG, MSGFLT_ALLOW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, WA_INACTIVE,
    WM_ACTIVATE, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY, WM_ERASEBKGND,
    WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT,
    WM_RBUTTONUP, WNDCLASSW, WS_CLIPSIBLINGS, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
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

const BASE_MENU_WIDTH: i32 = 304;
const BASE_ITEM_HEIGHT: i32 = 34;
const BASE_SEP_HEIGHT: i32 = 9;
const BASE_PAD_V: i32 = 5;
const BASE_FONT_HEIGHT: i32 = 13;

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWCP_DONOTROUND: u32 = 1;

#[derive(Clone, Copy)]
struct TrayMetrics {
    menu_width: i32,
    item_height: i32,
    sep_height: i32,
    pad_v: i32,
    menu_height: i32,
    font_height: i32,
    pad_h: i32,
    hover_inset_x: i32,
    bar_width: i32,
    bar_inset_y: i32,
    sep_inset_x: i32,
}

fn scale_dpi(base_96: i32, dpi: i32) -> i32 {
    ((base_96 * dpi) + 48) / 96
}

fn metrics_for_dpi(dpi: i32) -> TrayMetrics {
    let eff_dpi = if (72..=480).contains(&dpi) { dpi } else { 96 };
    let menu_width = scale_dpi(BASE_MENU_WIDTH, eff_dpi);
    let item_height = scale_dpi(BASE_ITEM_HEIGHT, eff_dpi);
    let sep_height = scale_dpi(BASE_SEP_HEIGHT, eff_dpi);
    let pad_v = scale_dpi(BASE_PAD_V, eff_dpi);
    let menu_height = pad_v * 2 + item_height * 6 + sep_height;
    let font_height = -((BASE_FONT_HEIGHT * eff_dpi) / 96).max(9);
    TrayMetrics {
        menu_width,
        item_height,
        sep_height,
        pad_v,
        menu_height,
        font_height,
        pad_h: scale_dpi(16, eff_dpi),
        hover_inset_x: scale_dpi(4, eff_dpi),
        bar_width: scale_dpi(3, eff_dpi).max(2),
        bar_inset_y: scale_dpi(6, eff_dpi),
        sep_inset_x: scale_dpi(12, eff_dpi),
    }
}

unsafe fn tray_window_dpi(hwnd: HWND) -> i32 {
    if !hwnd.is_null() {
        let d = GetDpiForWindow(hwnd) as i32;
        if (72..=480).contains(&d) {
            return d;
        }
    }
    96
}

#[derive(Clone)]
struct TraySharedState {
    colors: TrayThemeColors,
    language: String,
    tooltip: String,
}

pub struct TrayHandle {
    hwnd: isize,
    shared: Arc<Mutex<TraySharedState>>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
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
        if self.hwnd != 0 {
            unsafe {
                let _ = PostMessageW(self.hwnd as HWND, WM_UPDATE_TOOLTIP, 0, 0);
            }
        }
    }

    pub fn shutdown(&self) {
        if self.hwnd != 0 {
            unsafe {
                let _ = PostMessageW(self.hwnd as HWND, WM_EXIT_TRAY_THREAD, 0, 0);
            }
        }
        let handle = match self.thread.lock() {
            Ok(mut guard) => guard.take(),
            Err(poisoned) => poisoned.into_inner().take(),
        };
        if let Some(h) = handle {
            if h.thread().id() != std::thread::current().id() {
                let _ = h.join();
            }
        }
    }
}

impl Drop for TrayHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct ThreadCtx {
    proxy: EventLoopProxy<UserEvent>,
    shared: Arc<Mutex<TraySharedState>>,
    nid: RefCell<NOTIFYICONDATAW>,
    menu_hwnd: HWND,
    hovered_idx: Cell<i32>,
    tracking_mouse: Cell<bool>,
    taskbar_created_msg: u32,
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

fn menu_rows(m: TrayMetrics) -> [MenuRow; 7] {
    let r0 = m.pad_v;
    let r1 = r0 + m.item_height;
    let r2 = r1 + m.item_height;
    let r3 = r2 + m.item_height;
    let r4 = r3 + m.item_height;
    let r5 = r4 + m.item_height;
    let r6 = r5 + m.sep_height;
    let r7 = r6 + m.item_height;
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

fn hit_test_row(y: i32, m: TrayMetrics) -> i32 {
    for (idx, row) in menu_rows(m).iter().enumerate() {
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

unsafe fn create_menu_font(bold: bool, font_height: i32) -> HFONT {
    let face = to_wide("Segoe UI");
    CreateFontW(
        font_height,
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
    let m = metrics_for_dpi(tray_window_dpi(hwnd));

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
    let rows = menu_rows(m);
    let hovered_idx = ctx.hovered_idx.get();

    let font_reg = create_menu_font(false, m.font_height);
    let font_bold = create_menu_font(true, m.font_height);
    SetBkMode(mem_dc, TRANSPARENT as i32);

    let draw_flags = if rtl {
        DT_RIGHT | DT_RTLREADING | DT_VCENTER | DT_SINGLELINE
    } else {
        DT_LEFT | DT_VCENTER | DT_SINGLELINE
    };

    for (idx, row) in rows.iter().enumerate() {
        if let Some(cmd) = row.cmd {
            let hovered = idx as i32 == hovered_idx;
            if hovered {
                let hrc = RECT {
                    left: m.hover_inset_x,
                    top: row.top + 1,
                    right: w - m.hover_inset_x,
                    bottom: row.bottom - 1,
                };
                let hbrush = CreateSolidBrush(colors.hover);
                FillRect(mem_dc, &hrc, hbrush);
                DeleteObject(hbrush);

                let bar_rc = if rtl {
                    RECT {
                        left: w - m.hover_inset_x - m.bar_width,
                        top: row.top + m.bar_inset_y,
                        right: w - m.hover_inset_x,
                        bottom: row.bottom - m.bar_inset_y,
                    }
                } else {
                    RECT {
                        left: m.hover_inset_x,
                        top: row.top + m.bar_inset_y,
                        right: m.hover_inset_x + m.bar_width,
                        bottom: row.bottom - m.bar_inset_y,
                    }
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
            let mut trc = RECT {
                left: m.pad_h,
                top: row.top,
                right: w - m.pad_h,
                bottom: row.bottom,
            };
            let mut wide = to_wide(text);
            let char_len = wide.len().saturating_sub(1) as i32;
            DrawTextW(mem_dc, wide.as_mut_ptr(), char_len, &mut trc, draw_flags);
            SelectObject(mem_dc, old_f);
        } else {
            let sep_y = (row.top + row.bottom) / 2;
            let sep_pen = CreatePen(PS_SOLID as i32, 1, colors.muted);
            let old_spen = SelectObject(mem_dc, sep_pen);
            MoveToEx(mem_dc, m.sep_inset_x, sep_y, ptr::null_mut());
            LineTo(mem_dc, w - m.sep_inset_x, sep_y);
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

fn clamp_popup_pos(pt: POINT, wa: RECT, m: TrayMetrics) -> (i32, i32) {
    let mut x = pt.x;
    let mut y = pt.y - m.menu_height;
    let margin = 4;
    if x + m.menu_width > wa.right {
        x = wa.right - m.menu_width - margin;
    }
    if x < wa.left {
        x = wa.left + margin;
    }
    if y < wa.top {
        y = pt.y + margin;
    }
    if y + m.menu_height > wa.bottom {
        y = wa.bottom - m.menu_height - margin;
    }
    (x, y)
}

unsafe fn show_popup_menu(ctx: &ThreadCtx) {
    let mut pt: POINT = std::mem::zeroed();
    GetCursorPos(&mut pt);
    let border_col = ctx
        .shared
        .lock()
        .map(|s| s.colors.border)
        .unwrap_or(0x00F65C8B);
    let menu_hwnd = ctx.menu_hwnd;
    let corner = DWMWCP_DONOTROUND;
    let _ = DwmSetWindowAttribute(
        menu_hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &corner as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );
    let _ = DwmSetWindowAttribute(
        menu_hwnd,
        DWMWA_BORDER_COLOR,
        &border_col as *const u32 as *const _,
        std::mem::size_of::<u32>() as u32,
    );

    let dpi_before = tray_window_dpi(menu_hwnd);
    let mut m = metrics_for_dpi(dpi_before);

    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let has_mon = GetMonitorInfoW(mon, &mut mi) != 0;
    let (mut x, mut y) = if has_mon {
        clamp_popup_pos(pt, mi.rcWork, m)
    } else {
        (pt.x, pt.y - m.menu_height)
    };

    ctx.hovered_idx.set(-1);
    ctx.tracking_mouse.set(false);
    SetWindowPos(
        menu_hwnd,
        HWND_TOPMOST,
        x,
        y,
        m.menu_width,
        m.menu_height,
        SWP_SHOWWINDOW | SWP_NOACTIVATE,
    );

    let dpi_after = tray_window_dpi(menu_hwnd);
    if dpi_after != dpi_before {
        m = metrics_for_dpi(dpi_after);
        if has_mon {
            (x, y) = clamp_popup_pos(pt, mi.rcWork, m);
        } else {
            y = pt.y - m.menu_height;
        }
        SetWindowPos(
            menu_hwnd,
            HWND_TOPMOST,
            x,
            y,
            m.menu_width,
            m.menu_height,
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
    }

    ShowWindow(menu_hwnd, SW_SHOW);
    SetForegroundWindow(menu_hwnd);
    InvalidateRect(menu_hwnd, ptr::null(), 0);
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ThreadCtx;
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &*ctx_ptr;
    match msg {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint_menu(hwnd, ctx);
            0
        }
        WM_MOUSEMOVE => {
            if !ctx.tracking_mouse.get() {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut tme);
                ctx.tracking_mouse.set(true);
            }
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let m = metrics_for_dpi(tray_window_dpi(hwnd));
            let hit = hit_test_row(y, m);
            if hit != ctx.hovered_idx.get() {
                ctx.hovered_idx.set(hit);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            ctx.tracking_mouse.set(false);
            if ctx.hovered_idx.get() != -1 {
                ctx.hovered_idx.set(-1);
                InvalidateRect(hwnd, ptr::null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let y = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let m = metrics_for_dpi(tray_window_dpi(hwnd));
            let hit = hit_test_row(y, m);
            ShowWindow(hwnd, SW_HIDE);
            if hit >= 0 {
                if let Some(cmd) = menu_rows(m)[hit as usize].cmd {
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
        WM_DESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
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
    let ctx_ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const ThreadCtx;
    if ctx_ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let ctx = &*ctx_ptr;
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
            let nid_copy = {
                let mut nid = ctx.nid.borrow_mut();
                set_tip_buffer(&mut nid, DEFAULT_TRAY_TOOLTIP);
                *nid
            };
            Shell_NotifyIconW(NIM_MODIFY, &nid_copy);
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
                if data.dwData == WM_COPYDATA_MAGIC
                    && !data.lpData.is_null()
                    && data.cbData > 0
                    && data.cbData <= 65_536
                {
                    let bytes =
                        std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize);
                    if let Ok(text) = std::str::from_utf8(bytes) {
                        let raw_paths: Vec<PathBuf> = text
                            .lines()
                            .map(|l| l.trim())
                            .filter(|l| !l.is_empty() && crate::dnd::is_safe_local_drop_path(l))
                            .map(PathBuf::from)
                            .filter(|p| p.exists())
                            .collect();
                        let paths = crate::dnd::normalize_dropped_paths(raw_paths);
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
        WM_CLOSE | WM_EXIT_TRAY_THREAD => {
            let nid_copy = *ctx.nid.borrow();
            Shell_NotifyIconW(NIM_DELETE, &nid_copy);
            if !ctx.menu_hwnd.is_null() {
                DestroyWindow(ctx.menu_hwnd);
            }
            DestroyWindow(hwnd);
            PostQuitMessage(0);
            0
        }
        WM_DESTROY => {
            let nid_copy = *ctx.nid.borrow();
            Shell_NotifyIconW(NIM_DELETE, &nid_copy);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            0
        }
        _ => {
            if ctx.taskbar_created_msg != 0 && msg == ctx.taskbar_created_msg {
                let nid_copy = *ctx.nid.borrow();
                Shell_NotifyIconW(NIM_ADD, &nid_copy);
                return 0;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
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

    let join_handle = std::thread::Builder::new()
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

            let taskbar_created_msg =
                RegisterWindowMessageW(to_wide("TaskbarCreated").as_ptr());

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
            if tray_hwnd.is_null() {
                let _ = tx.send(0);
                return;
            }

            // Law 68 UIPI: allow Medium-IL second instance to send WM_COPYDATA / WM_RESTORE_MAIN
            // to an Elevated first instance on tray_hwnd only (never process-wide WM_COPYDATA).
            let _ = ChangeWindowMessageFilterEx(
                tray_hwnd,
                WM_COPYDATA,
                MSGFLT_ALLOW,
                ptr::null_mut(),
            );
            let _ = ChangeWindowMessageFilterEx(
                tray_hwnd,
                WM_RESTORE_MAIN,
                MSGFLT_ALLOW,
                ptr::null_mut(),
            );

            let init_metrics = metrics_for_dpi(tray_window_dpi(tray_hwnd));
            let menu_hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                menu_cls.as_ptr(),
                to_wide("STORM_TGA_TRAY_MENU").as_ptr(),
                WS_POPUP | WS_CLIPSIBLINGS,
                0,
                0,
                init_metrics.menu_width,
                init_metrics.menu_height,
                ptr::null_mut(),
                ptr::null_mut(),
                hinst,
                ptr::null_mut(),
            );
            if !menu_hwnd.is_null() {
                let corner = DWMWCP_DONOTROUND;
                let _ = DwmSetWindowAttribute(
                    menu_hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &corner as *const u32 as *const _,
                    std::mem::size_of::<u32>() as u32,
                );
            }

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
                nid: RefCell::new(nid),
                menu_hwnd,
                hovered_idx: Cell::new(-1),
                tracking_mouse: Cell::new(false),
                taskbar_created_msg,
            });
            let ctx_ptr = Box::into_raw(ctx);
            SetWindowLongPtrW(tray_hwnd, GWLP_USERDATA, ctx_ptr as isize);
            if !menu_hwnd.is_null() {
                SetWindowLongPtrW(menu_hwnd, GWLP_USERDATA, ctx_ptr as isize);
            }

            let _ = tx.send(tray_hwnd as isize);

            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = Box::from_raw(ctx_ptr);
        })
        .ok();

    let hwnd = if join_handle.is_some() {
        rx.recv().unwrap_or(0)
    } else {
        0
    };
    TrayHandle {
        hwnd,
        shared,
        thread: Mutex::new(join_handle),
    }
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
    fn tray_dpi_metrics_scale_cleanly_at_100_to_250_percent() {
        let m96 = metrics_for_dpi(96);
        assert_eq!(m96.menu_width, 304);
        assert_eq!(m96.item_height, 34);
        assert_eq!(m96.font_height, -13);

        let m144 = metrics_for_dpi(144);
        assert_eq!(m144.menu_width, 456);
        assert_eq!(m144.item_height, 51);
        assert_eq!(m144.font_height, -19);

        let m192 = metrics_for_dpi(192);
        assert_eq!(m192.menu_width, 608);
        assert_eq!(m192.item_height, 68);
        assert_eq!(m192.font_height, -26);

        let m240 = metrics_for_dpi(240);
        assert_eq!(m240.menu_width, 760);
        assert_eq!(m240.item_height, 85);
        assert_eq!(m240.font_height, -32);

        let fallback = metrics_for_dpi(0);
        assert_eq!(fallback.menu_width, 304);
        assert_eq!(fallback.font_height, -13);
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
