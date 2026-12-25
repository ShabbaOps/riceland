use std::collections::{HashMap, HashSet};
use std::path::Path;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, KEY_READ,
    REG_BINARY, REG_SZ, REG_VALUE_TYPE,
};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, TerminateProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_B,
    VK_LWIN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetForegroundWindow, ShowWindow,
    GWL_STYLE, SW_RESTORE, SW_SHOW, WS_CAPTION, WS_OVERLAPPEDWINDOW,
};

use crate::icons::query_pid_aumid;
use crate::windows_tracker::launch_app;

#[derive(Debug, Clone)]
pub struct TrayAppItem {
    pub name: String,
    pub exe_path: String,
    pub aumid: Option<String>,
    pub icon_snapshot: Option<Vec<u8>>,
    pub pids: Vec<u32>,
    pub is_riceland: bool,
}

pub fn collect_running_tray_apps() -> Vec<TrayAppItem> {
    let running = enumerate_running_processes();
    let reg_entries = read_notify_icon_settings();

    let mut seen_exes: HashSet<String> = HashSet::new();
    let mut items: Vec<TrayAppItem> = Vec::new();

    if let Ok(self_exe) = std::env::current_exe() {
        let p = self_exe.to_string_lossy().to_string();
        let pid = std::process::id();
        seen_exes.insert("riceland.exe".into());
        items.push(TrayAppItem {
            name: "Riceland".into(),
            exe_path: p,
            aumid: None,
            icon_snapshot: None,
            pids: vec![pid],
            is_riceland: true,
        });
    }

    for (reg_fname, candidates) in reg_entries {
        if matches!(
            reg_fname.as_str(),
            "explorer.exe" | "officeclicktorun.exe" | "riceland.exe" | "riceland-settings.exe"
        ) {
            continue;
        }
        if seen_exes.contains(&reg_fname) {
            continue;
        }
        if let Some((pids, live_path)) = running.get(&reg_fname) {
            seen_exes.insert(reg_fname.clone());
            let live_tail = live_path
                .split('\\')
                .rev()
                .take(2)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>()
                .join("\\")
                .to_lowercase();
            let reg_tooltip = candidates
                .iter()
                .find(|(ep, tip, _)| !tip.is_empty() && ep.to_lowercase().ends_with(&live_tail))
                .or_else(|| candidates.iter().find(|(_, tip, _)| !tip.is_empty()))
                .map(|(_, tip, _)| tip.as_str())
                .unwrap_or("");
            let icon_snapshot = candidates
                .iter()
                .find(|(ep, _, snap)| snap.is_some() && ep.to_lowercase().ends_with(&live_tail))
                .or_else(|| candidates.iter().find(|(_, _, snap)| snap.is_some()))
                .and_then(|(_, _, snap)| snap.clone());
            let aumid = pids.iter().find_map(|&pid| query_pid_aumid(pid));
            let clean_name = clean_tooltip(reg_tooltip, live_path);
            items.push(TrayAppItem {
                name: clean_name,
                exe_path: live_path.clone(),
                aumid,
                icon_snapshot,
                pids: pids.clone(),
                is_riceland: false,
            });
        }
    }

    if items.len() > 1 {
        items[1..].sort_by_key(|a| a.name.to_lowercase());
    }
    items
}

fn clean_tooltip(raw_tooltip: &str, exe_path: &str) -> String {
    let first_line = raw_tooltip
        .lines()
        .map(|l| {
            l.trim()
                .trim_matches(|c: char| c.is_control() || c == '\u{202a}' || c == '\u{202c}')
        })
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
        "twinkle tray" => "Twinkle Tray".into(),
        _ => stem.to_string(),
    }
}

fn enumerate_running_processes() -> HashMap<String, (Vec<u32>, String)> {
    let mut map: HashMap<String, (Vec<u32>, String)> = HashMap::new();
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
                if let Some((pids, _)) = map.get_mut(&fname) {
                    pids.push(entry.th32ProcessID);
                } else if let Some(full) = query_process_path(entry.th32ProcessID) {
                    map.insert(fname, (vec![entry.th32ProcessID], full));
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

type NotifyIconCandidate = (String, String, Option<Vec<u8>>);

fn read_notify_icon_settings() -> Vec<(String, Vec<NotifyIconCandidate>)> {
    let mut by_file: HashMap<String, Vec<NotifyIconCandidate>> = HashMap::new();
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
            if RegOpenKeyExW(root, PCWSTR(name_buf.as_ptr()), 0, KEY_READ, &mut sub).is_ok() {
                if let Some(exe_path) = query_reg_string(sub, w!("ExecutablePath")) {
                    if let Some(fname) = Path::new(&exe_path)
                        .file_name()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_lowercase())
                    {
                        let tip = query_reg_string(sub, w!("InitialTooltip")).unwrap_or_default();
                        let snap = query_reg_binary(sub, w!("IconSnapshot"));
                        by_file
                            .entry(fname)
                            .or_default()
                            .push((exe_path, tip, snap));
                    }
                }
                let _ = RegCloseKey(sub);
            }
        }
        let _ = RegCloseKey(root);
    }

    by_file.into_iter().collect()
}

unsafe fn query_reg_binary(hkey: HKEY, name: PCWSTR) -> Option<Vec<u8>> {
    let mut size: u32 = 0;
    let mut reg_type = REG_VALUE_TYPE(0);
    if RegQueryValueExW(hkey, name, None, Some(&mut reg_type), None, Some(&mut size)).is_err()
        || reg_type != REG_BINARY
        || size == 0
        || size > 256 * 1024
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
        buf.truncate(size as usize);
        Some(buf)
    } else {
        None
    }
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

pub fn activate_tray_app(item: &TrayAppItem) {
    let fname = Path::new(&item.exe_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if fname == "twinkle tray.exe" && !item.exe_path.is_empty() {
        launch_app(&item.exe_path, "--Overlay");
        return;
    }

    struct FindCtx {
        pids: Vec<u32>,
        best_visible: Option<HWND>,
        best_hidden: Option<HWND>,
    }
    let mut ctx = FindCtx {
        pids: item.pids.clone(),
        best_visible: None,
        best_hidden: None,
    };

    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut FindCtx);
        let mut wpid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut wpid));
        if !ctx.pids.contains(&wpid) {
            return BOOL(1);
        }

        let mut cls_buf = [0u16; 128];
        let clen = GetClassNameW(hwnd, &mut cls_buf) as usize;
        let cls = String::from_utf16_lossy(&cls_buf[..clen]);
        if cls.contains("IME")
            || cls.contains("NotifyIcon")
            || cls.contains("PowerMonitor")
            || cls.contains("SystemPreferences")
            || cls.contains("MessageWindow")
            || cls == "Chrome_WidgetWin_0"
        {
            return BOOL(1);
        }

        let mut title = [0u16; 128];
        let tlen = GetWindowTextW(hwnd, &mut title) as usize;
        if tlen == 0 {
            return BOOL(1);
        }

        let mut rect = RECT::default();
        let _ = GetWindowRect(hwnd, &mut rect);
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let has_frame = (style & (WS_OVERLAPPEDWINDOW.0 | WS_CAPTION.0)) != 0;

        if IsWindowVisible(hwnd).as_bool() && (has_frame || (w >= 260 && h >= 180)) {
            ctx.best_visible = Some(hwnd);
            return BOOL(0);
        }
        if has_frame && w >= 260 && h >= 180 && ctx.best_hidden.is_none() {
            ctx.best_hidden = Some(hwnd);
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut FindCtx as isize));
        if let Some(hwnd) = ctx.best_visible.or(ctx.best_hidden) {
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            } else {
                let _ = ShowWindow(hwnd, SW_SHOW);
            }
            let _ = SetForegroundWindow(hwnd);
            return;
        }
    }

    if !item.exe_path.is_empty() {
        launch_app(&item.exe_path, "");
    }
}

pub fn open_native_tray_focus() {
    std::thread::spawn(|| {
        let keys: [VIRTUAL_KEY; 2] = [VK_LWIN, VK_B];
        let mut inputs = Vec::with_capacity(4);
        for &vk in &keys {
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
    });
}

pub fn terminate_tray_app(pids: &[u32]) {
    unsafe {
        for &pid in pids {
            if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
                let _ = TerminateProcess(handle, 0);
                let _ = CloseHandle(handle);
            }
        }
    }
}
