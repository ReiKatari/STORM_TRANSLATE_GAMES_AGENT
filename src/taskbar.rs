use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::ptr;

use windows_sys::core::{GUID, HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{HWND, S_FALSE, S_OK};
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};

const CLSID_TASKBAR_LIST: GUID = GUID {
    data1: 0x56FDF344,
    data2: 0xFD6D,
    data3: 0x11d0,
    data4: [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90],
};

const IID_ITASKBAR_LIST3: GUID = GUID {
    data1: 0xEA1AFB91,
    data2: 0x9E28,
    data3: 0x4B86,
    data4: [0x90, 0xE9, 0x9E, 0x9F, 0x8A, 0x5E, 0xEF, 0xAF],
};

#[repr(C)]
struct ComObject {
    vtbl: *const *const c_void,
}

pub struct TaskbarController {
    ptr: *mut ComObject,
    com_initialized: bool,
}

impl TaskbarController {
    pub fn new() -> Self {
        unsafe {
            let init_hr = CoInitializeEx(ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let com_initialized = init_hr == S_OK || init_hr == S_FALSE;
            let mut raw: *mut c_void = ptr::null_mut();
            let hr = CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut raw,
            );
            if hr >= 0 && !raw.is_null() {
                let obj = raw as *mut ComObject;
                let hr_init_ptr = *(*obj).vtbl.add(3);
                let hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT =
                    std::mem::transmute(hr_init_ptr);
                if hr_init(raw) >= 0 {
                    return Self {
                        ptr: obj,
                        com_initialized,
                    };
                }
                let release_ptr = *(*obj).vtbl.add(2);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(release_ptr);
                release(raw);
            }
            Self {
                ptr: ptr::null_mut(),
                com_initialized,
            }
        }
    }

    pub fn set_thumbnail_tooltip(&self, hwnd: isize, text: &str) {
        if self.ptr.is_null() || hwnd == 0 {
            return;
        }
        let mut wide: Vec<u16> = OsStr::new(text).encode_wide().take(259).collect();
        wide.push(0);
        unsafe {
            let set_tip_ptr = *(*self.ptr).vtbl.add(19);
            let set_tip: unsafe extern "system" fn(*mut c_void, HWND, PCWSTR) -> HRESULT =
                std::mem::transmute(set_tip_ptr);
            let _ = set_tip(self.ptr as *mut c_void, hwnd as HWND, wide.as_ptr());
        }
    }

    /// ITaskbarList3::SetProgressValue (vtable slot 9)
    pub fn set_progress_value(&self, hwnd: isize, completed: u64, total: u64) {
        if self.ptr.is_null() || hwnd == 0 {
            return;
        }
        unsafe {
            let f_ptr = *(*self.ptr).vtbl.add(9);
            let func: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT =
                std::mem::transmute(f_ptr);
            let _ = func(self.ptr as *mut c_void, hwnd as HWND, completed, total.max(1));
        }
    }

    /// ITaskbarList3::SetProgressState (vtable slot 10): 0=NOPROGRESS, 1=INDETERMINATE, 2=NORMAL, 4=ERROR, 8=PAUSED
    pub fn set_progress_state(&self, hwnd: isize, flags: u32) {
        if self.ptr.is_null() || hwnd == 0 {
            return;
        }
        unsafe {
            let f_ptr = *(*self.ptr).vtbl.add(10);
            let func: unsafe extern "system" fn(*mut c_void, HWND, u32) -> HRESULT =
                std::mem::transmute(f_ptr);
            let _ = func(self.ptr as *mut c_void, hwnd as HWND, flags);
        }
    }
}

impl Drop for TaskbarController {
    fn drop(&mut self) {
        unsafe {
            if !self.ptr.is_null() {
                let release_ptr = *(*self.ptr).vtbl.add(2);
                let release: unsafe extern "system" fn(*mut c_void) -> u32 =
                    std::mem::transmute(release_ptr);
                release(self.ptr as *mut c_void);
                self.ptr = ptr::null_mut();
            }
            if self.com_initialized {
                CoUninitialize();
                self.com_initialized = false;
            }
        }
    }
}
