use std::ffi::{c_char, c_uint, c_void, CString};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;
use std::sync::{Mutex, MutexGuard, OnceLock};

use image::RgbImage;
use windows_sys::Win32::Foundation::{FreeLibrary, HMODULE};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW, SetDllDirectoryW};

use crate::models::strip_unc_prefix;

const RETRO_API_VERSION: c_uint = 1;
const RETRO_DEVICE_JOYPAD: c_uint = 1;

const RETRO_PIXEL_FORMAT_0RGB1555: u32 = 0;
const RETRO_PIXEL_FORMAT_XRGB8888: u32 = 1;
const RETRO_PIXEL_FORMAT_RGB565: u32 = 2;

const RETRO_ENVIRONMENT_GET_OVERSCAN: c_uint = 2;
const RETRO_ENVIRONMENT_GET_CAN_DUPE: c_uint = 3;
const RETRO_ENVIRONMENT_SET_MESSAGE: c_uint = 6;
const RETRO_ENVIRONMENT_SHUTDOWN: c_uint = 7;
const RETRO_ENVIRONMENT_SET_PERFORMANCE_LEVEL: c_uint = 8;
const RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY: c_uint = 9;
const RETRO_ENVIRONMENT_SET_PIXEL_FORMAT: c_uint = 10;
const RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS: c_uint = 11;
const RETRO_ENVIRONMENT_SET_HW_RENDER: c_uint = 14;
const RETRO_ENVIRONMENT_GET_VARIABLE: c_uint = 15;
const RETRO_ENVIRONMENT_SET_VARIABLES: c_uint = 16;
const RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE: c_uint = 17;
const RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME: c_uint = 18;
const RETRO_ENVIRONMENT_GET_INPUT_DEVICE_CAPABILITIES: c_uint = 24;
const RETRO_ENVIRONMENT_GET_LOG_INTERFACE: c_uint = 27;
const RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY: c_uint = 30;
const RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY: c_uint = 31;
const RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO: c_uint = 32;
const RETRO_ENVIRONMENT_SET_CONTROLLER_INFO: c_uint = 35;
const RETRO_ENVIRONMENT_SET_GEOMETRY: c_uint = 37;
const RETRO_ENVIRONMENT_SET_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE: c_uint = 43;
const RETRO_ENVIRONMENT_GET_PREFERRED_HW_RENDER: c_uint = 56;

const BTN_B: u16 = 1 << 0;
const BTN_Y: u16 = 1 << 1;
const BTN_SELECT: u16 = 1 << 2;
const BTN_START: u16 = 1 << 3;
const BTN_UP: u16 = 1 << 4;
const BTN_DOWN: u16 = 1 << 5;
const BTN_LEFT: u16 = 1 << 6;
const BTN_RIGHT: u16 = 1 << 7;
const BTN_A: u16 = 1 << 8;
const BTN_X: u16 = 1 << 9;
const BTN_L: u16 = 1 << 10;
const BTN_R: u16 = 1 << 11;

const MAX_TOTAL_FRAMES: usize = 4200;
const MAX_ROM_BYTES: u64 = 256 * 1024 * 1024;
const SOFTWARE_CORES: &[&str] = &[
    "fceumm",
    "mesen",
    "nestopia",
    "snes9x",
    "bsnes",
    "gambatte",
    "mgba",
    "genesis_plus_gx",
    "picodrive",
    "mednafen_pce_fast",
    "mednafen_wswan",
    "mednafen_ngp",
    "stella",
    "prosystem",
    "handy",
    "fbneo",
];

#[repr(C)]
#[allow(dead_code)]
struct RetroSystemInfo {
    library_name: *const c_char,
    library_version: *const c_char,
    valid_extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

impl Default for RetroSystemInfo {
    fn default() -> Self {
        Self {
            library_name: ptr::null(),
            library_version: ptr::null(),
            valid_extensions: ptr::null(),
            need_fullpath: false,
            block_extract: false,
        }
    }
}

#[repr(C)]
#[allow(dead_code)]
struct RetroGameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
#[allow(dead_code)]
struct RetroVariable {
    key: *const c_char,
    value: *const c_char,
}

#[repr(C)]
#[allow(dead_code)]
struct RetroLogCallback {
    log: Option<unsafe extern "C" fn(level: c_uint, fmt: *const c_char)>,
}

type RetroEnvironmentFn = unsafe extern "C" fn(cmd: c_uint, data: *mut c_void) -> bool;
type RetroVideoRefreshFn =
    unsafe extern "C" fn(data: *const c_void, width: c_uint, height: c_uint, pitch: usize);
type RetroAudioSampleFn = unsafe extern "C" fn(left: i16, right: i16);
type RetroAudioSampleBatchFn = unsafe extern "C" fn(data: *const i16, frames: usize) -> usize;
type RetroInputPollFn = unsafe extern "C" fn();
type RetroInputStateFn =
    unsafe extern "C" fn(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16;

struct HostState {
    pixel_format: u32,
    joypad_mask: u16,
    frame_width: u32,
    frame_height: u32,
    frame_rgb: Vec<u8>,
    shutdown_requested: bool,
    system_dir_c: CString,
    save_dir_c: CString,
}

impl HostState {
    fn new(system_dir_c: CString, save_dir_c: CString) -> Self {
        Self {
            pixel_format: RETRO_PIXEL_FORMAT_0RGB1555,
            joypad_mask: 0,
            frame_width: 0,
            frame_height: 0,
            frame_rgb: Vec::new(),
            shutdown_requested: false,
            system_dir_c,
            save_dir_c,
        }
    }
}

static RUN_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static ACTIVE_HOST: OnceLock<Mutex<Option<HostState>>> = OnceLock::new();

fn lock_unpoisoned<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    match m.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn host_mutex() -> &'static Mutex<Option<HostState>> {
    ACTIVE_HOST.get_or_init(|| Mutex::new(None))
}

unsafe extern "C" fn retro_log_noop(_level: c_uint, _fmt: *const c_char) {}

unsafe extern "C" fn host_environment(cmd: c_uint, data: *mut c_void) -> bool {
    let mut guard = lock_unpoisoned(host_mutex());
    let Some(state) = guard.as_mut() else {
        return false;
    };

    match cmd {
        RETRO_ENVIRONMENT_GET_OVERSCAN => {
            if !data.is_null() {
                ptr::write(data as *mut bool, false);
            }
            true
        }
        RETRO_ENVIRONMENT_GET_CAN_DUPE => {
            if !data.is_null() {
                ptr::write(data as *mut bool, true);
            }
            true
        }
        RETRO_ENVIRONMENT_SET_MESSAGE
        | RETRO_ENVIRONMENT_SET_PERFORMANCE_LEVEL
        | RETRO_ENVIRONMENT_SET_INPUT_DESCRIPTORS
        | RETRO_ENVIRONMENT_SET_VARIABLES
        | RETRO_ENVIRONMENT_SET_SUPPORT_NO_GAME
        | RETRO_ENVIRONMENT_SET_SYSTEM_AV_INFO
        | RETRO_ENVIRONMENT_SET_CONTROLLER_INFO
        | RETRO_ENVIRONMENT_SET_GEOMETRY => true,
        RETRO_ENVIRONMENT_SHUTDOWN => {
            state.shutdown_requested = true;
            true
        }
        RETRO_ENVIRONMENT_GET_SYSTEM_DIRECTORY | RETRO_ENVIRONMENT_GET_CORE_ASSETS_DIRECTORY => {
            if !data.is_null() {
                ptr::write(data as *mut *const c_char, state.system_dir_c.as_ptr());
            }
            true
        }
        RETRO_ENVIRONMENT_GET_SAVE_DIRECTORY => {
            if !data.is_null() {
                ptr::write(data as *mut *const c_char, state.save_dir_c.as_ptr());
            }
            true
        }
        RETRO_ENVIRONMENT_SET_PIXEL_FORMAT => {
            if data.is_null() {
                return false;
            }
            let fmt = ptr::read(data as *const u32);
            if fmt <= RETRO_PIXEL_FORMAT_RGB565 {
                state.pixel_format = fmt;
                true
            } else {
                false
            }
        }
        RETRO_ENVIRONMENT_GET_VARIABLE => {
            if !data.is_null() {
                let var = &mut *(data as *mut RetroVariable);
                var.value = ptr::null();
            }
            false
        }
        RETRO_ENVIRONMENT_GET_VARIABLE_UPDATE => {
            if !data.is_null() {
                ptr::write(data as *mut bool, false);
            }
            true
        }
        RETRO_ENVIRONMENT_GET_INPUT_DEVICE_CAPABILITIES => {
            if !data.is_null() {
                ptr::write(data as *mut u64, 1u64 << RETRO_DEVICE_JOYPAD);
            }
            true
        }
        RETRO_ENVIRONMENT_GET_LOG_INTERFACE => {
            if !data.is_null() {
                ptr::write(
                    data as *mut RetroLogCallback,
                    RetroLogCallback {
                        log: Some(retro_log_noop),
                    },
                );
            }
            true
        }
        RETRO_ENVIRONMENT_SET_HW_RENDER
        | RETRO_ENVIRONMENT_SET_HW_RENDER_CONTEXT_NEGOTIATION_INTERFACE
        | RETRO_ENVIRONMENT_GET_PREFERRED_HW_RENDER => false,
        _ => false,
    }
}

unsafe extern "C" fn host_video_refresh(
    data: *const c_void,
    width: c_uint,
    height: c_uint,
    pitch: usize,
) {
    if data.is_null() || (data as isize) == -1 || width == 0 || height == 0 {
        return;
    }
    if width > 4096 || height > 4096 {
        return;
    }
    let mut guard = lock_unpoisoned(host_mutex());
    let Some(state) = guard.as_mut() else {
        return;
    };

    let bpp = if state.pixel_format == RETRO_PIXEL_FORMAT_XRGB8888 {
        4usize
    } else {
        2usize
    };
    let row_stride = if pitch >= (width as usize) * bpp {
        pitch
    } else {
        (width as usize) * bpp
    };
    let total_bytes = match row_stride.checked_mul(height as usize) {
        Some(v) => v,
        None => return,
    };
    let slice = std::slice::from_raw_parts(data as *const u8, total_bytes);
    write_converted_rgb8(
        slice,
        width,
        height,
        row_stride,
        state.pixel_format,
        &mut state.frame_rgb,
    );
    state.frame_width = width;
    state.frame_height = height;
}

unsafe extern "C" fn host_audio_sample(_left: i16, _right: i16) {}

unsafe extern "C" fn host_audio_sample_batch(_data: *const i16, frames: usize) -> usize {
    frames
}

unsafe extern "C" fn host_input_poll() {}

unsafe extern "C" fn host_input_state(
    port: c_uint,
    device: c_uint,
    index: c_uint,
    id: c_uint,
) -> i16 {
    if port != 0 || device != RETRO_DEVICE_JOYPAD || index != 0 {
        return 0;
    }
    let guard = lock_unpoisoned(host_mutex());
    let Some(state) = guard.as_ref() else {
        return 0;
    };
    if id == 256 {
        return state.joypad_mask as i16;
    }
    if id < 16 && (state.joypad_mask & (1u16 << id)) != 0 {
        1
    } else {
        0
    }
}

/// Returns true for known 2D software Libretro cores suitable for headless sweep.
pub fn is_software_libretro_core(core_path: &Path) -> bool {
    let Some(fname) = core_path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let mut low = fname.to_ascii_lowercase();
    if let Some(stripped) = low.strip_suffix(".dll") {
        low = stripped.to_string();
    }
    if let Some(stripped) = low.strip_suffix("_libretro") {
        low = stripped.to_string();
    }
    SOFTWARE_CORES.iter().any(|&core| {
        if low == core {
            return true;
        }
        if let Some(rest) = low.strip_prefix(core) {
            return rest.starts_with('_')
                || rest.starts_with('-')
                || rest.bytes().next().map(|b| b.is_ascii_digit()).unwrap_or(false);
        }
        false
    })
}

pub(crate) fn convert_framebuffer_to_rgb8(
    data: &[u8],
    width: u32,
    height: u32,
    pitch: usize,
    pixel_format: u32,
) -> Vec<u8> {
    let mut out = Vec::new();
    write_converted_rgb8(data, width, height, pitch, pixel_format, &mut out);
    out
}

fn write_converted_rgb8(
    data: &[u8],
    width: u32,
    height: u32,
    pitch: usize,
    pixel_format: u32,
    out: &mut Vec<u8>,
) {
    let w = width as usize;
    let h = height as usize;
    let needed = match w.checked_mul(h).and_then(|px| px.checked_mul(3)) {
        Some(n) if n > 0 => n,
        _ => {
            out.clear();
            return;
        }
    };
    out.resize(needed, 0);

    let bpp = if pixel_format == RETRO_PIXEL_FORMAT_XRGB8888 {
        4usize
    } else {
        2usize
    };
    let stride = if pitch >= w * bpp { pitch } else { w * bpp };

    for y in 0..h {
        let row_start = y * stride;
        let row_end = row_start + w * bpp;
        if row_end > data.len() {
            break;
        }
        let row = &data[row_start..row_end];
        let dst_row = &mut out[y * w * 3..(y + 1) * w * 3];

        match pixel_format {
            RETRO_PIXEL_FORMAT_XRGB8888 => {
                for x in 0..w {
                    let off = x * 4;
                    let px = u32::from_le_bytes([row[off], row[off + 1], row[off + 2], row[off + 3]]);
                    dst_row[x * 3] = ((px >> 16) & 0xFF) as u8;
                    dst_row[x * 3 + 1] = ((px >> 8) & 0xFF) as u8;
                    dst_row[x * 3 + 2] = (px & 0xFF) as u8;
                }
            }
            RETRO_PIXEL_FORMAT_RGB565 => {
                for x in 0..w {
                    let off = x * 2;
                    let px = u16::from_le_bytes([row[off], row[off + 1]]);
                    let r5 = (px >> 11) & 0x1F;
                    let g6 = (px >> 5) & 0x3F;
                    let b5 = px & 0x1F;
                    dst_row[x * 3] = ((r5 << 3) | (r5 >> 2)) as u8;
                    dst_row[x * 3 + 1] = ((g6 << 2) | (g6 >> 4)) as u8;
                    dst_row[x * 3 + 2] = ((b5 << 3) | (b5 >> 2)) as u8;
                }
            }
            _ => {
                // RETRO_PIXEL_FORMAT_0RGB1555
                for x in 0..w {
                    let off = x * 2;
                    let px = u16::from_le_bytes([row[off], row[off + 1]]);
                    let r5 = (px >> 10) & 0x1F;
                    let g5 = (px >> 5) & 0x1F;
                    let b5 = px & 0x1F;
                    dst_row[x * 3] = ((r5 << 3) | (r5 >> 2)) as u8;
                    dst_row[x * 3 + 1] = ((g5 << 3) | (g5 >> 2)) as u8;
                    dst_row[x * 3 + 2] = ((b5 << 3) | (b5 >> 2)) as u8;
                }
            }
        }
    }
}

pub(crate) fn frame_luma_stats(rgb: &[u8]) -> (f32, f32) {
    let pixel_count = rgb.len() / 3;
    if pixel_count == 0 {
        return (0.0, 0.0);
    }
    let mut sum = 0.0f64;
    let mut sum_sq = 0.0f64;
    for chunk in rgb.chunks_exact(3) {
        let luma = (77u32 * chunk[0] as u32 + 150u32 * chunk[1] as u32 + 29u32 * chunk[2] as u32) as f64 / 256.0;
        sum += luma;
        sum_sq += luma * luma;
    }
    let n = pixel_count as f64;
    let mean = sum / n;
    let var = (sum_sq / n - mean * mean).max(0.0);
    (mean as f32, var.sqrt() as f32)
}

pub(crate) fn is_non_blank_frame(rgb: &[u8]) -> bool {
    let (mean, std_dev) = frame_luma_stats(rgb);
    mean > 6.0 && std_dev > 8.0
}

pub(crate) fn compute_dhash64(rgb: &[u8], width: u32, height: u32) -> u64 {
    if width == 0 || height == 0 || rgb.len() < (width as usize) * (height as usize) * 3 {
        return 0;
    }
    let mut grid = [[0.0f32; 9]; 8];
    let w = width as usize;
    let h = height as usize;

    for gy in 0..8usize {
        let y0 = (gy * h) / 8;
        let y1 = (((gy + 1) * h) / 8).max(y0 + 1).min(h);
        for gx in 0..9usize {
            let x0 = (gx * w) / 9;
            let x1 = (((gx + 1) * w) / 9).max(x0 + 1).min(w);
            let mut acc = 0.0f32;
            let mut cnt = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = (y * w + x) * 3;
                    let luma = (77u32 * rgb[idx] as u32
                        + 150u32 * rgb[idx + 1] as u32
                        + 29u32 * rgb[idx + 2] as u32) as f32
                        / 256.0;
                    acc += luma;
                    cnt += 1;
                }
            }
            grid[gy][gx] = if cnt > 0 { acc / cnt as f32 } else { 0.0 };
        }
    }

    let mut hash = 0u64;
    for gy in 0..8usize {
        for gx in 0..8usize {
            if grid[gy][gx] > grid[gy][gx + 1] {
                hash |= 1u64 << (gy * 8 + gx);
            }
        }
    }
    hash
}

pub(crate) fn dhash_hamming(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

pub(crate) fn downsample_mean_abs_diff(
    rgb_a: &[u8],
    wa: u32,
    ha: u32,
    rgb_b: &[u8],
    wb: u32,
    hb: u32,
) -> f32 {
    if wa == 0 || ha == 0 || wb == 0 || hb == 0 {
        return 0.0;
    }
    if rgb_a.len() < (wa as usize) * (ha as usize) * 3
        || rgb_b.len() < (wb as usize) * (hb as usize) * 3
    {
        return 0.0;
    }
    const GRID: usize = 64;
    let mut total_diff = 0u64;
    for gy in 0..GRID {
        let ya = ((gy * ha as usize) / GRID).min(ha as usize - 1);
        let yb = ((gy * hb as usize) / GRID).min(hb as usize - 1);
        for gx in 0..GRID {
            let xa = ((gx * wa as usize) / GRID).min(wa as usize - 1);
            let xb = ((gx * wb as usize) / GRID).min(wb as usize - 1);
            let ia = (ya * wa as usize + xa) * 3;
            let ib = (yb * wb as usize + xb) * 3;
            total_diff += rgb_a[ia].abs_diff(rgb_b[ib]) as u64;
            total_diff += rgb_a[ia + 1].abs_diff(rgb_b[ib + 1]) as u64;
            total_diff += rgb_a[ia + 2].abs_diff(rgb_b[ib + 2]) as u64;
        }
    }
    total_diff as f32 / (GRID * GRID * 3) as f32
}

struct CoreApi {
    hmod: HMODULE,
    retro_api_version: unsafe extern "C" fn() -> c_uint,
    retro_init: unsafe extern "C" fn(),
    retro_deinit: unsafe extern "C" fn(),
    retro_set_environment: unsafe extern "C" fn(RetroEnvironmentFn),
    retro_set_video_refresh: unsafe extern "C" fn(RetroVideoRefreshFn),
    retro_set_audio_sample: unsafe extern "C" fn(RetroAudioSampleFn),
    retro_set_audio_sample_batch: unsafe extern "C" fn(RetroAudioSampleBatchFn),
    retro_set_input_poll: unsafe extern "C" fn(RetroInputPollFn),
    retro_set_input_state: unsafe extern "C" fn(RetroInputStateFn),
    retro_get_system_info: unsafe extern "C" fn(*mut RetroSystemInfo),
    retro_set_controller_port_device: Option<unsafe extern "C" fn(c_uint, c_uint)>,
    retro_load_game: unsafe extern "C" fn(*const RetroGameInfo) -> bool,
    retro_unload_game: unsafe extern "C" fn(),
    retro_run: unsafe extern "C" fn(),
}

struct LibretroSessionGuard<'a> {
    api: &'a CoreApi,
    initialized: bool,
    game_loaded: bool,
    temp_dirs: Vec<PathBuf>,
}

impl<'a> Drop for LibretroSessionGuard<'a> {
    fn drop(&mut self) {
        unsafe {
            if self.game_loaded {
                (self.api.retro_unload_game)();
            }
            if self.initialized {
                (self.api.retro_deinit)();
            }
            *lock_unpoisoned(host_mutex()) = None;
            if !self.api.hmod.is_null() {
                let _ = FreeLibrary(self.api.hmod);
            }
        }
        for d in &self.temp_dirs {
            let _ = std::fs::remove_dir_all(d);
        }
    }
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

unsafe fn load_core_dll(core_dll: &Path) -> Result<HMODULE, String> {
    let clean = strip_unc_prefix(&core_dll.to_string_lossy());
    let wide = to_wide_null(&clean);
    let mut hmod = LoadLibraryW(wide.as_ptr());
    if hmod.is_null() {
        if let Some(parent) = core_dll.parent() {
            let parent_clean = strip_unc_prefix(&parent.to_string_lossy());
            let parent_w = to_wide_null(&parent_clean);
            let _ = SetDllDirectoryW(parent_w.as_ptr());
            hmod = LoadLibraryW(wide.as_ptr());
            let _ = SetDllDirectoryW(ptr::null());
        }
    }
    if hmod.is_null() {
        if let Some(grand) = core_dll.parent().and_then(|p| p.parent()) {
            let grand_clean = strip_unc_prefix(&grand.to_string_lossy());
            let grand_w = to_wide_null(&grand_clean);
            let _ = SetDllDirectoryW(grand_w.as_ptr());
            hmod = LoadLibraryW(wide.as_ptr());
            let _ = SetDllDirectoryW(ptr::null());
        }
    }
    if hmod.is_null() {
        return Err(format!("Не удалось загрузить ядро Libretro: {clean}"));
    }
    Ok(hmod)
}

unsafe fn resolve_sym<T>(hmod: HMODULE, sym: &[u8]) -> Result<T, String> {
    let proc_fn = GetProcAddress(hmod, sym.as_ptr());
    match proc_fn {
        Some(f) => Ok(std::mem::transmute_copy(&f)),
        None => {
            let name = String::from_utf8_lossy(sym).trim_end_matches('\0').to_string();
            Err(format!("В ядре Libretro отсутствует символ: {name}"))
        }
    }
}

unsafe fn resolve_opt_sym<T>(hmod: HMODULE, sym: &[u8]) -> Option<T> {
    let proc_fn = GetProcAddress(hmod, sym.as_ptr())?;
    Some(std::mem::transmute_copy(&proc_fn))
}

fn load_core_api(core_dll: &Path) -> Result<CoreApi, String> {
    let hmod = unsafe { load_core_dll(core_dll)? };
    let res = (|| unsafe {
        Ok(CoreApi {
            hmod,
            retro_api_version: resolve_sym(hmod, b"retro_api_version\0")?,
            retro_init: resolve_sym(hmod, b"retro_init\0")?,
            retro_deinit: resolve_sym(hmod, b"retro_deinit\0")?,
            retro_set_environment: resolve_sym(hmod, b"retro_set_environment\0")?,
            retro_set_video_refresh: resolve_sym(hmod, b"retro_set_video_refresh\0")?,
            retro_set_audio_sample: resolve_sym(hmod, b"retro_set_audio_sample\0")?,
            retro_set_audio_sample_batch: resolve_sym(hmod, b"retro_set_audio_sample_batch\0")?,
            retro_set_input_poll: resolve_sym(hmod, b"retro_set_input_poll\0")?,
            retro_set_input_state: resolve_sym(hmod, b"retro_set_input_state\0")?,
            retro_get_system_info: resolve_sym(hmod, b"retro_get_system_info\0")?,
            retro_set_controller_port_device: resolve_opt_sym(
                hmod,
                b"retro_set_controller_port_device\0",
            ),
            retro_load_game: resolve_sym(hmod, b"retro_load_game\0")?,
            retro_unload_game: resolve_sym(hmod, b"retro_unload_game\0")?,
            retro_run: resolve_sym(hmod, b"retro_run\0")?,
        })
    })();
    if res.is_err() {
        unsafe {
            let _ = FreeLibrary(hmod);
        }
    }
    res
}

struct SweepRunner<'a> {
    api: &'a CoreApi,
    out_dir: &'a Path,
    max_screens: usize,
    total_frames: usize,
    saved_paths: Vec<PathBuf>,
    saved_hashes: Vec<u64>,
    saved_frames: Vec<(Vec<u8>, u32, u32)>,
}

impl<'a> SweepRunner<'a> {
    fn new(api: &'a CoreApi, out_dir: &'a Path, max_screens: usize) -> Self {
        Self {
            api,
            out_dir,
            max_screens: if max_screens == 0 { 12 } else { max_screens },
            total_frames: 0,
            saved_paths: Vec::new(),
            saved_hashes: Vec::new(),
            saved_frames: Vec::new(),
        }
    }

    fn can_continue(&self) -> bool {
        if self.total_frames >= MAX_TOTAL_FRAMES || self.saved_paths.len() >= self.max_screens {
            return false;
        }
        let guard = lock_unpoisoned(host_mutex());
        guard.as_ref().map(|s| !s.shutdown_requested).unwrap_or(false)
    }

    fn step_frames(&mut self, buttons: u16, count: usize) -> bool {
        {
            let mut guard = lock_unpoisoned(host_mutex());
            if let Some(state) = guard.as_mut() {
                state.joypad_mask = buttons;
            }
        }
        for _ in 0..count {
            if !self.can_continue() {
                return false;
            }
            unsafe {
                (self.api.retro_run)();
            }
            self.total_frames += 1;
        }
        true
    }

    fn pulse_button(&mut self, buttons: u16, hold: usize, wait: usize) -> bool {
        if !self.step_frames(buttons, hold) {
            return false;
        }
        self.step_frames(0, wait)
    }

    fn snapshot_current(&self) -> Option<(Vec<u8>, u32, u32)> {
        let guard = lock_unpoisoned(host_mutex());
        let state = guard.as_ref()?;
        if state.frame_width == 0 || state.frame_height == 0 || state.frame_rgb.is_empty() {
            return None;
        }
        Some((state.frame_rgb.clone(), state.frame_width, state.frame_height))
    }

    fn is_distinct_from_all(&self, rgb: &[u8], w: u32, h: u32, allow_mad_fallback: bool) -> bool {
        if !is_non_blank_frame(rgb) {
            return false;
        }
        let h64 = compute_dhash64(rgb, w, h);
        for (idx, &prev_h) in self.saved_hashes.iter().enumerate() {
            let hamming = dhash_hamming(h64, prev_h);
            if hamming < 6 {
                if allow_mad_fallback {
                    if let Some((prev_rgb, pw, ph)) = self.saved_frames.get(idx) {
                        if downsample_mean_abs_diff(rgb, w, h, prev_rgb, *pw, *ph) > 6.0 {
                            continue;
                        }
                    }
                }
                return false;
            }
        }
        true
    }

    fn save_frame(&mut self, filename: &str, rgb: Vec<u8>, w: u32, h: u32) -> Result<bool, String> {
        if self.saved_paths.len() >= self.max_screens {
            return Ok(false);
        }
        let Some(img) = RgbImage::from_raw(w, h, rgb.clone()) else {
            return Err("Некорректный размер буфера RGB8 для PNG.".to_string());
        };
        let path = self.out_dir.join(filename);
        img.save(&path)
            .map_err(|e| format!("Не удалось сохранить кадр {}: {e}", path.display()))?;
        let h64 = compute_dhash64(&rgb, w, h);
        self.saved_paths.push(path);
        self.saved_hashes.push(h64);
        self.saved_frames.push((rgb, w, h));
        Ok(true)
    }

    fn try_save_distinct(
        &mut self,
        filename: &str,
        allow_mad_fallback: bool,
    ) -> Result<bool, String> {
        let Some((rgb, w, h)) = self.snapshot_current() else {
            return Ok(false);
        };
        if !self.is_distinct_from_all(&rgb, w, h, allow_mad_fallback) {
            return Ok(false);
        }
        self.save_frame(filename, rgb, w, h)
    }

    fn run_sweep(&mut self) -> Result<(), String> {
        // Phase 0 (0..180): boot -> save 01_boot_frame.png
        let _ = self.step_frames(0, 60);
        let mut boot_saved = false;
        while self.total_frames < 180 && self.can_continue() {
            let _ = self.step_frames(0, 1);
            if let Some((rgb, _, _)) = self.snapshot_current() {
                if is_non_blank_frame(&rgb) {
                    let settle = 180usize.saturating_sub(self.total_frames).min(15);
                    let _ = self.step_frames(0, settle);
                    if let Some((settled_rgb, sw, sh)) = self.snapshot_current() {
                        if is_non_blank_frame(&settled_rgb) {
                            boot_saved = self.save_frame("01_boot_frame.png", settled_rgb, sw, sh)?;
                            break;
                        }
                    }
                }
            }
        }
        if !boot_saved && self.can_continue() {
            let rem = 180usize.saturating_sub(self.total_frames);
            if rem > 0 {
                let _ = self.step_frames(0, rem);
            }
            if let Some((rgb, w, h)) = self.snapshot_current() {
                let _ = self.save_frame("01_boot_frame.png", rgb, w, h)?;
            }
        }

        // Phase 1 (180..360): settle title -> save 02_title_frame.png if visually distinct
        let phase1_rem = 360usize.saturating_sub(self.total_frames);
        if phase1_rem > 0 && self.can_continue() {
            let half = phase1_rem / 2;
            let _ = self.step_frames(0, half);
            let mut title_saved = self.try_save_distinct("02_title_frame.png", true)?;
            let rest = 360usize.saturating_sub(self.total_frames);
            if rest > 0 && self.can_continue() {
                let _ = self.step_frames(0, rest);
            }
            if !title_saved {
                title_saved = self.try_save_distinct("02_title_frame.png", true)?;
            }
            let _ = title_saved;
        }

        // Phase 2 (Title -> Menu): pulse START, A, START, SELECT until transition -> 03_main_menu.png
        let title_pulses = [
            BTN_START, BTN_A, BTN_START, BTN_A, BTN_SELECT, BTN_START, BTN_A, BTN_START, BTN_A,
            BTN_START,
        ];
        for &btn in &title_pulses {
            if !self.can_continue() {
                break;
            }
            let _ = self.pulse_button(btn, 8, 30);
            if self.try_save_distinct("03_main_menu.png", false)? {
                break;
            }
        }

        // Phase 3 (Menu / New Game / Options): DOWN -> 04_menu_select.png, UP + A/START -> 05_intro_or_start.png
        if self.can_continue() {
            let _ = self.pulse_button(BTN_DOWN, 8, 30);
            let _ = self.try_save_distinct("04_menu_select.png", false)?;
        }
        if self.can_continue() {
            let _ = self.pulse_button(BTN_UP, 8, 24);
            let _ = self.pulse_button(BTN_A, 8, 36);
            if !self.try_save_distinct("05_intro_or_start.png", false)? && self.can_continue() {
                let _ = self.pulse_button(BTN_START, 8, 36);
                let _ = self.try_save_distinct("05_intro_or_start.png", false)?;
            }
        }

        // Phase 4 (Dialogue / Cutscene advance): cycle A/B/START over ~1200 frames
        let dialogue_targets = ["06_dialogue_1.png", "07_dialogue_2.png", "08_gameplay.png"];
        let mut dlg_idx = 0usize;
        let phase4_limit = (self.total_frames + 1200).min(MAX_TOTAL_FRAMES);
        let dialogue_cycle = [BTN_A, BTN_A, BTN_B, BTN_A, BTN_START];
        let mut cycle_pos = 0usize;
        while self.total_frames < phase4_limit
            && dlg_idx < dialogue_targets.len()
            && self.can_continue()
        {
            let btn = dialogue_cycle[cycle_pos % dialogue_cycle.len()];
            cycle_pos += 1;
            let _ = self.pulse_button(btn, 8, 32);
            if self.try_save_distinct(dialogue_targets[dlg_idx], false)? {
                dlg_idx += 1;
            }
        }

        // Phase 5 (Gameplay walk + Pause/Status/Inventory/Options probes up to max_screens)
        let extra_names = [
            "09_gameplay_move.png",
            "10_pause_menu.png",
            "11_status_screen.png",
            "12_inventory_map.png",
        ];
        let mut extra_idx = 0usize;
        let next_extra_name = |idx: usize| -> String {
            if let Some(&fixed) = extra_names.get(idx) {
                fixed.to_string()
            } else {
                format!("{:02}_screen.png", idx + 9)
            }
        };

        let gameplay_probes: &[(u16, usize, usize)] = &[
            (BTN_RIGHT, 24, 18),
            (BTN_DOWN, 24, 18),
            (BTN_LEFT, 24, 18),
            (BTN_UP, 24, 18),
            (BTN_A, 8, 24),
            (BTN_START, 8, 36),
            (BTN_DOWN, 8, 24),
            (BTN_A, 8, 36),
            (BTN_B, 8, 30),
            (BTN_SELECT, 8, 36),
            (BTN_X, 8, 36),
            (BTN_Y, 8, 36),
            (BTN_L, 8, 30),
            (BTN_R, 8, 30),
            (BTN_START, 8, 30),
            (BTN_DOWN, 8, 24),
            (BTN_A, 8, 36),
        ];

        for &(btn, hold, wait) in gameplay_probes {
            if !self.can_continue() {
                break;
            }
            let _ = self.pulse_button(btn, hold, wait);
            let fname = next_extra_name(extra_idx);
            if self.try_save_distinct(&fname, false)? {
                extra_idx += 1;
            }
        }

        Ok(())
    }
}

/// Runs a headless Libretro playthrough sweep and returns saved unique PNG paths.
pub fn run_headless_playthrough_sweep(
    rom_path: &Path,
    core_dll: &Path,
    out_dir: &Path,
    max_screens: usize,
) -> Result<Vec<PathBuf>, String> {
    if !rom_path.is_file() {
        return Err(format!("ROM-файл не найден: {}", rom_path.display()));
    }
    if !core_dll.is_file() {
        return Err(format!("Ядро Libretro не найдено: {}", core_dll.display()));
    }
    let rom_meta = std::fs::metadata(rom_path)
        .map_err(|e| format!("Не удалось прочитать метаданные ROM: {e}"))?;
    if rom_meta.len() > MAX_ROM_BYTES {
        return Err("Размер ROM превышает допустимый лимит 256 МБ.".to_string());
    }
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Не удалось создать папку вывода: {e}"))?;

    let _run_guard = lock_unpoisoned(RUN_LOCK.get_or_init(|| Mutex::new(())));

    let api = load_core_api(core_dll)?;
    let ver = unsafe { (api.retro_api_version)() };
    if ver != RETRO_API_VERSION {
        unsafe {
            let _ = FreeLibrary(api.hmod);
        }
        return Err(format!("Неподдерживаемая версия Libretro API: {ver}"));
    }

    let pid = std::process::id();
    let scratch_root = std::env::temp_dir().join(format!("storm_lr_host_{pid}"));
    let save_dir = scratch_root.join("save");
    let _ = std::fs::create_dir_all(&save_dir);

    let ra_system_dir = core_dll
        .parent()
        .and_then(|p| p.parent())
        .map(|p| p.join("system"))
        .filter(|p| p.is_dir());
    let sys_dir = match ra_system_dir {
        Some(dir) => dir,
        None => {
            let fallback_sys = scratch_root.join("system");
            let _ = std::fs::create_dir_all(&fallback_sys);
            fallback_sys
        }
    };

    let sys_c = CString::new(strip_unc_prefix(&sys_dir.to_string_lossy()))
        .map_err(|_| "Некорректный путь system_dir.".to_string())?;
    let save_c = CString::new(strip_unc_prefix(&save_dir.to_string_lossy()))
        .map_err(|_| "Некорректный путь save_dir.".to_string())?;

    *lock_unpoisoned(host_mutex()) = Some(HostState::new(sys_c, save_c));

    let mut guard = LibretroSessionGuard {
        api: &api,
        initialized: false,
        game_loaded: false,
        temp_dirs: vec![scratch_root],
    };

    unsafe {
        (api.retro_set_environment)(host_environment);
        (api.retro_set_video_refresh)(host_video_refresh);
        (api.retro_set_audio_sample)(host_audio_sample);
        (api.retro_set_audio_sample_batch)(host_audio_sample_batch);
        (api.retro_set_input_poll)(host_input_poll);
        (api.retro_set_input_state)(host_input_state);
        (api.retro_init)();
    }
    guard.initialized = true;

    let mut sys_info = RetroSystemInfo::default();
    unsafe {
        (api.retro_get_system_info)(&mut sys_info);
    }

    let clean_rom = strip_unc_prefix(&rom_path.to_string_lossy());
    let rom_c =
        CString::new(clean_rom).map_err(|_| "Путь к ROM содержит нулевой байт.".to_string())?;
    let rom_bytes = if sys_info.need_fullpath {
        Vec::new()
    } else {
        std::fs::read(rom_path).map_err(|e| format!("Не удалось прочитать ROM: {e}"))?
    };

    let game_info = RetroGameInfo {
        path: rom_c.as_ptr(),
        data: if sys_info.need_fullpath {
            ptr::null()
        } else {
            rom_bytes.as_ptr() as *const c_void
        },
        size: if sys_info.need_fullpath {
            0
        } else {
            rom_bytes.len()
        },
        meta: ptr::null(),
    };

    let loaded = unsafe { (api.retro_load_game)(&game_info) };
    if !loaded {
        return Err("Ядро Libretro отклонило загрузку ROM (retro_load_game == false).".to_string());
    }
    guard.game_loaded = true;

    if let Some(set_port) = api.retro_set_controller_port_device {
        unsafe {
            set_port(0, RETRO_DEVICE_JOYPAD);
        }
    }

    let mut runner = SweepRunner::new(&api, out_dir, max_screens);
    runner.run_sweep()?;

    Ok(runner.saved_paths)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_software_libretro_cores() {
        for name in [
            "fceumm_libretro.dll",
            "mesen_libretro.dll",
            "nestopia_libretro.dll",
            "snes9x_libretro.dll",
            "bsnes_libretro.dll",
            "gambatte_libretro.dll",
            "mgba_libretro.dll",
            "genesis_plus_gx_libretro.dll",
            "picodrive_libretro.dll",
            "mednafen_pce_fast_libretro.dll",
            "mednafen_wswan_libretro.dll",
            "mednafen_ngp_libretro.dll",
            "stella_libretro.dll",
            "prosystem_libretro.dll",
            "handy_libretro.dll",
            "fbneo_libretro.dll",
        ] {
            let p = Path::new("C:/RetroArch/cores").join(name);
            assert!(is_software_libretro_core(&p), "expected software core: {name}");
        }
        for hw in [
            "mupen64plus_next_libretro.dll",
            "flycast_libretro.dll",
            "dolphin_libretro.dll",
            "swanstation_libretro.dll",
            "ppsspp_libretro.dll",
            "mednafen_psx_hw_libretro.dll",
        ] {
            let p = Path::new("C:/RetroArch/cores").join(hw);
            assert!(!is_software_libretro_core(&p), "unexpected software core: {hw}");
        }
    }

    #[test]
    fn converts_xrgb8888_rgb565_and_0rgb1555_to_rgb8() {
        // XRGB8888: 0x00_AA_55_11 -> R=0xAA, G=0x55, B=0x11
        let xrgb = 0x00AA_5511u32.to_le_bytes();
        let out_xrgb = convert_framebuffer_to_rgb8(&xrgb, 1, 1, 4, RETRO_PIXEL_FORMAT_XRGB8888);
        assert_eq!(out_xrgb, vec![0xAA, 0x55, 0x11]);

        // RGB565: max red (31 << 11), mid green (32 << 5), zero blue
        let px565: u16 = (31u16 << 11) | (32u16 << 5) | 0u16;
        let out_565 = convert_framebuffer_to_rgb8(
            &px565.to_le_bytes(),
            1,
            1,
            2,
            RETRO_PIXEL_FORMAT_RGB565,
        );
        assert_eq!(out_565[0], 255);
        assert!(out_565[1] >= 128 && out_565[1] <= 136);
        assert_eq!(out_565[2], 0);

        // 0RGB1555: zero red, max green (31 << 5), max blue (31)
        let px1555: u16 = (31u16 << 5) | 31u16;
        let out_1555 = convert_framebuffer_to_rgb8(
            &px1555.to_le_bytes(),
            1,
            1,
            2,
            RETRO_PIXEL_FORMAT_0RGB1555,
        );
        assert_eq!(out_1555, vec![0, 255, 255]);
    }

    #[test]
    fn rejects_blank_and_flat_frames() {
        let black = vec![0u8; 32 * 32 * 3];
        assert!(!is_non_blank_frame(&black));

        let flat_gray = vec![120u8; 32 * 32 * 3];
        assert!(!is_non_blank_frame(&flat_gray));

        let mut high_contrast = vec![20u8; 32 * 32 * 3];
        for i in (0..high_contrast.len()).step_by(6) {
            high_contrast[i] = 240;
            high_contrast[i + 1] = 240;
            high_contrast[i + 2] = 240;
        }
        assert!(is_non_blank_frame(&high_contrast));
    }

    #[test]
    fn dhash64_deduplicates_similar_and_separates_distinct_frames() {
        let w = 72u32;
        let h = 64u32;
        let mut frame_a = vec![0u8; (w * h * 3) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 3) as usize;
                let v = ((x * 255) / w) as u8;
                frame_a[idx] = v;
                frame_a[idx + 1] = v;
                frame_a[idx + 2] = v;
            }
        }
        let mut frame_a_noisy = frame_a.clone();
        frame_a_noisy[0] = 200;
        frame_a_noisy[1] = 200;
        frame_a_noisy[2] = 200;

        let mut frame_b = vec![0u8; (w * h * 3) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 3) as usize;
                let v = if (x / 8 + y / 8) % 2 == 0 { 230 } else { 15 };
                frame_b[idx] = v;
                frame_b[idx + 1] = v;
                frame_b[idx + 2] = v;
            }
        }

        let ha = compute_dhash64(&frame_a, w, h);
        let ha_noisy = compute_dhash64(&frame_a_noisy, w, h);
        let hb = compute_dhash64(&frame_b, w, h);

        assert!(dhash_hamming(ha, ha_noisy) < 6);
        assert!(dhash_hamming(ha, hb) >= 6);
    }
}
