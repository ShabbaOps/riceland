use windows::core::w;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, SetForegroundWindow,
    SetMenuDefaultItem, TrackPopupMenu, HICON, MF_SEPARATOR, MF_STRING, TPM_BOTTOMALIGN,
    TPM_LEFTALIGN, TPM_RIGHTBUTTON, WM_APP,
};

use crate::icons::load_embedded_hicon;

pub const WM_TRAY_ICON: u32 = WM_APP + 10;

pub const IDM_SETTINGS: usize = 1001;
pub const IDM_TOGGLE: usize = 1002;
pub const IDM_RESTART: usize = 1003;
pub const IDM_RELOAD: usize = 1004;
pub const IDM_OPEN_CONFIG_DIR: usize = 1005;
pub const IDM_QUIT: usize = 1006;

pub struct TrayManager {
    hwnd: HWND,
    hicon: Option<HICON>,
    added: bool,
}

impl TrayManager {
    pub fn new(hwnd: HWND) -> Self {
        let hicon = load_embedded_hicon(32);
        let mut mgr = Self {
            hwnd,
            hicon,
            added: false,
        };
        mgr.add();
        mgr
    }

    fn add(&mut self) {
        unsafe {
            let mut nid = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_TIP | NIF_ICON,
                uCallbackMessage: WM_TRAY_ICON,
                hIcon: self.hicon.unwrap_or_default(),
                ..Default::default()
            };
            let tip = "Riceland — Windows Dock";
            for (dst, ch) in nid.szTip.iter_mut().zip(tip.encode_utf16()) {
                *dst = ch;
            }
            self.added = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
        }
    }

    #[allow(dead_code)]
    pub fn show_context_menu(&self, dock_enabled: bool) {
        show_tray_context_menu(self.hwnd, dock_enabled);
    }
}

pub fn show_tray_context_menu(hwnd: HWND, dock_enabled: bool) {
    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };

        let _ = AppendMenuW(hmenu, MF_STRING, IDM_SETTINGS, w!("Open Riceland Settings"));
        let _ = SetMenuDefaultItem(hmenu, IDM_SETTINGS as u32, 0);
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);

        let toggle_label = if dock_enabled {
            w!("Turn Off Dock (Restore Taskbar)")
        } else {
            w!("Turn On Dock")
        };
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_TOGGLE, toggle_label);
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_RESTART, w!("Restart Riceland"));
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_RELOAD, w!("Reload config.json"));
        let _ = AppendMenuW(
            hmenu,
            MF_STRING,
            IDM_OPEN_CONFIG_DIR,
            w!("Open Config Folder"),
        );
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, IDM_QUIT, w!("Quit Riceland"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let _ = SetForegroundWindow(hwnd);
        let _ = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
    }
}

impl Drop for TrayManager {
    fn drop(&mut self) {
        unsafe {
            if self.added {
                let nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: self.hwnd,
                    uID: 1,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            }
            if let Some(icon) = self.hicon.take() {
                let _ = DestroyIcon(icon);
            }
        }
    }
}
