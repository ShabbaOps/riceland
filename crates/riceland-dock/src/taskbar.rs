use std::sync::atomic::{AtomicI32, Ordering};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_B,
    VK_LWIN, VK_RETURN,
};
use windows::Win32::UI::Shell::{
    SHAppBarMessage, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, ShowWindow, SW_HIDE, SW_SHOW, SW_SHOWNA,
};

/// Saved original taskbar auto-hide state (-1 = not yet saved, 0 = normal, 1 = autohide)
static ORIGINAL_TASKBAR_STATE: AtomicI32 = AtomicI32::new(-1);

fn set_windows_taskbar_autohide(enable: bool) {
    unsafe {
        let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return;
        };
        if primary.0.is_null() {
            return;
        }
        let mut abd = APPBARDATA {
            cbSize: std::mem::size_of::<APPBARDATA>() as u32,
            hWnd: primary,
            ..Default::default()
        };

        if ORIGINAL_TASKBAR_STATE.load(Ordering::Relaxed) == -1 {
            let cur = SHAppBarMessage(ABM_GETSTATE, &mut abd) as i32;
            ORIGINAL_TASKBAR_STATE.store(cur & (ABS_AUTOHIDE as i32), Ordering::SeqCst);
        }

        abd.lParam = LPARAM(if enable { ABS_AUTOHIDE as isize } else { 0 });
        let _ = SHAppBarMessage(ABM_SETSTATE, &mut abd);
    }
}

/// Expands all monitors' Windows work areas to 100% fullscreen cleanly by toggling
/// Windows' native AppBar auto-hide state while Shell_TrayWnd is hidden.
/// Automatically resizes already-maximized windows to fill 100% of every display!
pub fn expand_work_areas_to_fullscreen() {
    set_windows_taskbar_autohide(true);
}

/// Restores the user's original Windows taskbar auto-hide state & work areas.
pub fn restore_work_areas() {
    let orig = ORIGINAL_TASKBAR_STATE.load(Ordering::SeqCst);
    let want_autohide = if orig == -1 { false } else { orig != 0 };
    set_windows_taskbar_autohide(want_autohide);
}

fn collect_secondary_taskbars() -> Vec<HWND> {
    let mut list = Vec::new();
    unsafe {
        let mut prev = HWND::default();
        for _ in 0..32 {
            match FindWindowExW(HWND::default(), prev, w!("Shell_SecondaryTrayWnd"), None) {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    if list.contains(&hwnd) {
                        break;
                    }
                    list.push(hwnd);
                    prev = hwnd;
                }
                _ => break,
            }
        }
    }
    list
}

/// Hides the native Windows primary taskbar and all secondary-monitor taskbars.
pub fn hide_native_taskbars() {
    let secondaries = collect_secondary_taskbars();
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !primary.0.is_null() {
                let _ = ShowWindow(primary, SW_HIDE);
            }
        }
        for hwnd in secondaries {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

/// Restores native Windows taskbars and original monitor work areas.
pub fn restore_native_taskbars() {
    restore_work_areas();
    let secondaries = collect_secondary_taskbars();
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !primary.0.is_null() {
                let _ = ShowWindow(primary, SW_SHOW);
            }
        }
        for hwnd in secondaries {
            let _ = ShowWindow(hwnd, SW_SHOWNA);
        }
    }
}

/// Temporarily reveals the Windows taskbar and opens the real Windows System Tray overflow
/// (Win+B, Enter) so the user can interact with any tray icon (Twinkle Tray, WARP, etc.).
#[allow(dead_code)]
pub fn open_windows_tray_overflow() {
    unsafe {
        if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
            if !primary.0.is_null() {
                let _ = ShowWindow(primary, SW_SHOWNA);
            }
        }
    }
    std::thread::spawn(|| {
        std::thread::sleep(std::time::Duration::from_millis(60));
        send_key_combo(&[VK_LWIN, VK_B]);
        std::thread::sleep(std::time::Duration::from_millis(120));
        send_key_combo(&[VK_RETURN]);
    });
}

#[allow(dead_code)]
fn send_key_combo(keys: &[VIRTUAL_KEY]) {
    let mut inputs = Vec::with_capacity(keys.len() * 2);
    for &vk in keys {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in keys.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// RAII guard ensuring native taskbars & work areas are always restored when Riceland exits.
pub struct TaskbarGuard;

impl Drop for TaskbarGuard {
    fn drop(&mut self) {
        restore_native_taskbars();
    }
}
