use serde::{Deserialize, Serialize};
use windows::core::w;
use windows::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY,
    REG_DWORD, REG_VALUE_TYPE,
};

use crate::config::{Alignment, WindowFilterMode};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsTaskbarSettings {
    /// HKCU\...\Explorer\Advanced\MMTaskbarEnabled (1 = show on all displays, 0 = primary only)
    pub mm_taskbar_enabled: bool,
    /// HKCU\...\Explorer\Advanced\MMTaskbarMode (0 = all, 1 = primary all + secondary local, 2 = per display)
    pub mm_taskbar_mode: WindowFilterMode,
    /// HKCU\...\Explorer\Advanced\TaskbarAl (0 = left, 1 = center)
    pub alignment: Alignment,
    /// HKCU\...\Explorer\StuckRects3\Settings byte 8 bit 0x01
    pub auto_hide: bool,
}

impl Default for WindowsTaskbarSettings {
    fn default() -> Self {
        Self {
            mm_taskbar_enabled: true,
            mm_taskbar_mode: WindowFilterMode::AllDisplays,
            alignment: Alignment::Center,
            auto_hide: false,
        }
    }
}

impl WindowsTaskbarSettings {
    pub fn read_from_registry() -> Self {
        let mut settings = Self::default();

        unsafe {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
                0,
                KEY_READ,
                &mut hkey,
            )
            .is_ok()
            {
                if let Some(v) = query_dword(hkey, w!("MMTaskbarEnabled")) {
                    settings.mm_taskbar_enabled = v != 0;
                }
                if let Some(v) = query_dword(hkey, w!("MMTaskbarMode")) {
                    settings.mm_taskbar_mode = match v {
                        0 => WindowFilterMode::AllDisplays,
                        1 => WindowFilterMode::PrimaryAllSecondaryLocal,
                        2 => WindowFilterMode::PerDisplay,
                        _ => WindowFilterMode::AllDisplays,
                    };
                }
                if let Some(v) = query_dword(hkey, w!("TaskbarAl")) {
                    settings.alignment = if v == 0 {
                        Alignment::Left
                    } else {
                        Alignment::Center
                    };
                }
                let _ = RegCloseKey(hkey);
            }

            let mut stuck_key = HKEY::default();
            if RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3"),
                0,
                KEY_READ,
                &mut stuck_key,
            )
            .is_ok()
            {
                if let Some(bytes) = query_binary(stuck_key, w!("Settings")) {
                    if bytes.len() > 8 {
                        settings.auto_hide = (bytes[8] & 0x01) != 0;
                    }
                }
                let _ = RegCloseKey(stuck_key);
            }
        }

        settings
    }
}

unsafe fn query_dword(hkey: HKEY, name: windows::core::PCWSTR) -> Option<u32> {
    let mut val: u32 = 0;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let mut reg_type = REG_VALUE_TYPE(0);
    if RegQueryValueExW(
        hkey,
        name,
        None,
        Some(&mut reg_type),
        Some(&mut val as *mut u32 as *mut u8),
        Some(&mut size),
    )
    .is_ok()
        && reg_type == REG_DWORD
    {
        Some(val)
    } else {
        None
    }
}

unsafe fn query_binary(hkey: HKEY, name: windows::core::PCWSTR) -> Option<Vec<u8>> {
    let mut size: u32 = 0;
    let mut reg_type = REG_VALUE_TYPE(0);
    if RegQueryValueExW(hkey, name, None, Some(&mut reg_type), None, Some(&mut size)).is_err()
        || reg_type != REG_BINARY
        || size == 0
    {
        return None;
    }
    let mut buf = vec![0u8; size as usize];
    if RegQueryValueExW(
        hkey,
        name,
        None,
        Some(&mut reg_type),
        Some(buf.as_mut_ptr()),
        Some(&mut size),
    )
    .is_ok()
    {
        Some(buf)
    } else {
        None
    }
}
