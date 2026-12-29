use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 20;
pub const WM_APP_WIN_SETTINGS_CHANGED: u32 = WM_APP + 21;
pub const WM_APP_WIN_EVENT: u32 = WM_APP + 22;
pub const WM_APP_WIDGETS_UPDATED: u32 = WM_APP + 23;
pub const WM_APP_TOGGLE_START_MENU: u32 = WM_APP + 24;
pub const WM_APP_VIZ_WAKE: u32 = WM_APP + 25;
pub const WM_APP_TRIM_RAM: u32 = WM_APP + 26;
pub const WM_APP_COUNT_WINDOWS: u32 = WM_APP + 27;

static CONTROLLER_HWND_GLOBAL: AtomicIsize = AtomicIsize::new(0);

pub fn set_controller_hwnd(hwnd: HWND) {
    CONTROLLER_HWND_GLOBAL.store(hwnd.0 as isize, Ordering::SeqCst);
}

pub fn clear_controller_hwnd() {
    CONTROLLER_HWND_GLOBAL.store(0, Ordering::SeqCst);
}

pub fn post_to_controller(msg: u32) {
    let raw = CONTROLLER_HWND_GLOBAL.load(Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(raw as *mut core::ffi::c_void),
                msg,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}
