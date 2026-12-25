use std::collections::{HashMap, HashSet};
use std::path::Path;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{BOOL, CloseHandle, HWND, LPARAM};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    SW_SHOW,
};

use crate::windows_tracker::launch_app;

#[derive(Debug, Clone)]
pub struct TrayAppItem {
    pub name: String,
    pub exe_path: String,
    pub pid: u32,
    pub is_riceland: bool,
}

/// Discovers currently running Windows system tray apps by intersecting live running processes
/// with HKCU\Control Panel\NotifyIconSettings — never touches Shell_TrayWnd!
pub fn collect_running_tray_apps() -> Vec<TrayAppItem> {
    let running = enumerate_running_processes();
    let reg_entries = read_notify_icon_settings();

    let mut seen_exes: HashSet<String> = HashSet::new();
    let mut items: Vec<TrayAppItem> = Vec::new();

    // Always include Riceland first for quick Settings access
    if let Ok(self_exe) = std::env::current_exe() {
        let p = self_exe.to_string_lossy().to_string();
        seen_exes.insert("riceland.exe".into());
        items.push(TrayAppItem {
            name: "Riceland".into(),
            exe_path: p,
            pid: std::process::id(),
            is_riceland: true,
        });
    }

    for (reg_fname, reg_tooltip) in reg_entries {
        if matches!(
            reg_fname.as_str(),
            "explorer.exe" | "officeclicktorun.exe" | "riceland.exe" | "riceland-settings.exe"
        ) {
            continue;
        }
        if seen_exes.contains(&reg_fname) {
            continue;
        }
        if let Some((pid, live_path)) = running.get(&reg_fname) {
            seen_exes.insert(reg_fname.clone());
            let clean_name = clean_tooltip(&reg_tooltip, live_path);
            items.push(TrayAppItem {
                name: clean_name,
                exe_path: live_path.clone(),
                pid: *pid,
                is_riceland: false,
            });
        }
    }

    // Sort alphabetically after Riceland
    if items.len() > 1 {
        items[1..].sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    }
    items
}

fn clean_tooltip(raw_tooltip: &str, exe_path: &str) -> String {
    let first_line = raw_tooltip
        .lines()
        .map(|l| l.trim().trim_matches(|c: char| c.is_control() || c == '\u{202a}' || c == '\u{202c}'))
        .find(|l| !l.is_empty())
        .unwrap_or("");
    if !first_line.is_empty() && first_line.len() <= 36 {
        return first_line.to_string();
    }
    let stem = Path::new(exe_path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("App");
    match stem.to_lowercase().as_str() {
        "vgtray" => "Riot Vanguard".into(),
        "securityhealthsystray" => "Windows Security".into(),
        "lghub_system_tray" => "Logitech G HUB".into(),
        "nvdisplay.container" | "nvcontainer" => "NVIDIA Settings".into(),
        "wallpaper64" | "wallpaper32" => "Wallpaper Engine".into(),
        "whatsapp.root" => "WhatsApp".into(),
        "asusns" => "Sonic Suite".into(),
        _ => stem.to_string(),
    }
}

fn enumerate_running_processes() -> HashMap<String, (u32, String)> {
    let mut map: HashMap<String, (u32, String)> = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return map;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let fname = String::from_utf16_lossy(&entry.szExeFile[..len]).to_lowercase();
                if !map.contains_key(&fname) {
                    if let Some(full) = query_process_path(entry.th32ProcessID) {
                        map.insert(fname, (entry.th32ProcessID, full));
                    }
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    map
}

unsafe fn query_process_path(pid: u32) -> Option<String> {
    let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
    let mut buf = [0u16; 1024];
    let mut size = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        handle,
        PROCESS_NAME_WIN32,
        PWSTR(buf.as_mut_ptr()),
        &mut size,
    )
    .is_ok();
    let _ = CloseHandle(handle);
    if ok && size > 0 {
        Some(String::from_utf16_lossy(&buf[..size as usize]))
    } else {
        None
    }
}

/// Reads (lowercase exe filename, best tooltip) pairs from HKCU\Control Panel\NotifyIconSettings.
fn read_notify_icon_settings() -> Vec<(String, String)> {
    let mut best_by_file: HashMap<String, String> = HashMap::new();
    unsafe {
        let mut root = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Control Panel\NotifyIconSettings"),
            0,
            KEY_READ,
            &mut root,
        )
        .is_err()
        {
            return Vec::new();
        }

        let mut index = 0u32;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            if RegEnumKeyExW(
                root,
                index,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                PWSTR::null(),
                None,
                None,
            )
            .is_err()
            {
                break;
            }
            index += 1;

            let mut sub = HKEY::default();
            if RegOpenKeyExW(
                root,
                PCWSTR(name_buf.as_ptr()),
                0,
                KEY_READ,
                &mut sub,
            )
            .is_ok()
            {
                if let Some(exe_path) = query_reg_string(sub, w!("ExecutablePath")) {
                    if let Some(fname) = Path::new(&exe_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_lowercase())
                    {
                        let tip = query_reg_string(sub, w!("InitialTooltip")).unwrap_or_default();
                        let entry = best_by_file.entry(fname).or_default();
                        if entry.is_empty() && !tip.is_empty() {
                            *entry = tip;
                        }
                    }
                }
                let _ = RegCloseKey(sub);
            }
        }
        let _ = RegCloseKey(root);
    }

    best_by_file.into_iter().collect()
}

unsafe fn query_reg_string(hkey: HKEY, name: PCWSTR) -> Option<String> {
    let mut size: u32 = 0;
    let mut reg_type = REG_VALUE_TYPE(0);
    if RegQueryValueExW(hkey, name, None, Some(&mut reg_type), None, Some(&mut size)).is_err()
        || reg_type != REG_SZ
        || size < 2
    {
        return None;
    }
    let mut buf = vec![0u16; (size as usize) / 2];
    if RegQueryValueExW(
        hkey,
        name,
        None,
        Some(&mut reg_type),
        Some(buf.as_mut_ptr() as *mut u8),
        Some(&mut size),
    )
    .is_ok()
    {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    } else {
        None
    }
}

/// Activates a tray app: focuses its existing window if found, otherwise triggers its single-instance exe.
pub fn activate_tray_app(item: &TrayAppItem) {
    struct FindCtx {
        pid: u32,
        found: Option<HWND>,
    }
    let mut ctx = FindCtx {
        pid: item.pid,
        found: None,
    };

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut FindCtx);
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if wpid == ctx.pid {
            // Check for a real titled window belonging to this tray process
            let mut title = [0u16; 64];
            if windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(hwnd, &mut title) > 0 {
                ctx.found = Some(hwnd);
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut FindCtx as isize));
        if let Some(hwnd) = ctx.found {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
            return;
        }
    }

    // Fallback: re-invoke exe (most tray apps like Twinkle Tray, Everything, PowerToys, WARP
    // detect single-instance and pop open their main UI cleanly!)
    if !item.exe_path.is_empty() {
        launch_app(&item.exe_path, "");
    }
}

pub fn terminate_tray_app(pid: u32) {
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let _ = TerminateProcess(handle, 0);
            let _ = CloseHandle(handle);
        }
    }
}
