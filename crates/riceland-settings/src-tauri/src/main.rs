#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::Command;

use riceland_core::{Config, PresetInfo, WindowsTaskbarSettings};
use serde::Serialize;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, PostMessageW, MONITORINFOF_PRIMARY, SW_SHOWNORMAL, WM_APP,
};

const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 20;

#[derive(Debug, Clone, Serialize)]
struct MonitorSummary {
    device_name: String,
    is_primary: bool,
    width: i32,
    height: i32,
    dpi: u32,
}

#[derive(Debug, Clone, Serialize)]
struct SystemSnapshot {
    config: Config,
    win_settings: WindowsTaskbarSettings,
    monitors: Vec<MonitorSummary>,
    presets: Vec<PresetInfo>,
    config_path: string_alias::String,
    dock_running: bool,
}

mod string_alias {
    pub type String = std::string::String;
}

fn notify_running_dock() -> bool {
    unsafe {
        if let Ok(hwnd) = FindWindowW(w!("RicelandControllerClass"), None) {
            if !hwnd.0.is_null() {
                let _ = PostMessageW(hwnd, WM_APP_CONFIG_CHANGED, WPARAM(0), LPARAM(0));
                return true;
            }
        }
    }
    false
}

fn is_dock_running() -> bool {
    unsafe {
        FindWindowW(w!("RicelandControllerClass"), None)
            .map(|h| !h.0.is_null())
            .unwrap_or(false)
    }
}

fn enumerate_monitors() -> Vec<MonitorSummary> {
    let mut list: Vec<MonitorSummary> = Vec::new();
    unsafe {
        let ptr = &mut list as *mut Vec<MonitorSummary>;
        let _ = EnumDisplayMonitors(HDC::default(), None, Some(mon_cb), LPARAM(ptr as isize));
    }
    list.sort_by(|a, b| b.is_primary.cmp(&a.is_primary));
    list
}

unsafe extern "system" fn mon_cb(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    lparam: LPARAM,
) -> BOOL {
    let list = &mut *(lparam.0 as *mut Vec<MonitorSummary>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(hmonitor, &mut info.monitorInfo as *mut _ as *mut _).as_bool() {
        let len = info
            .szDevice
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(info.szDevice.len());
        let device_name = String::from_utf16_lossy(&info.szDevice[..len]);
        let mut dpi_x: u32 = 96;
        let mut dpi_y: u32 = 96;
        if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_err() {
            dpi_x = 96;
        }
        let r = info.monitorInfo.rcMonitor;
        list.push(MonitorSummary {
            device_name,
            is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
            width: r.right - r.left,
            height: r.bottom - r.top,
            dpi: dpi_x.max(96),
        });
    }
    BOOL(1)
}

#[tauri::command]
fn get_snapshot() -> SystemSnapshot {
    let config = Config::load_or_create();
    let win_settings = WindowsTaskbarSettings::read_from_registry();
    let monitors = enumerate_monitors();
    let presets = Config::presets();
    let config_path = Config::config_path().to_string_lossy().to_string();

    SystemSnapshot {
        config,
        win_settings,
        monitors,
        presets,
        config_path,
        dock_running: is_dock_running(),
    }
}

#[tauri::command]
fn save_config(config: Config) -> Result<(), String> {
    config.save()?;
    if !notify_running_dock() && config.enabled {
        spawn_dock_exe(false);
    }
    Ok(())
}

#[tauri::command]
fn apply_preset(preset_id: String) -> Result<Config, String> {
    let mut cfg = Config::load_or_create();
    cfg.apply_preset(&preset_id);
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
}

#[tauri::command]
fn open_config_folder() {
    let dir = Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);
    let wide: Vec<u16> = OsStr::new(&dir)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

#[tauri::command]
fn restart_dock() {
    let _ = Command::new("taskkill")
        .args(["/IM", "riceland.exe", "/F"])
        .output();
    spawn_dock_exe(true);
}

fn spawn_dock_exe(restarting: bool) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for candidate in [
                dir.join("riceland.exe"),
                dir.join("../release/riceland.exe"),
                dir.join("../debug/riceland.exe"),
            ] {
                if candidate.exists() {
                    let mut cmd = Command::new(candidate);
                    if restarting {
                        cmd.arg("--restarting");
                    }
                    let _ = cmd.spawn();
                    break;
                }
            }
        }
    }
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_config,
            apply_preset,
            open_config_folder,
            restart_dock
        ])
        .run(tauri::generate_context!())
        .expect("error while running Riceland Settings");
}
