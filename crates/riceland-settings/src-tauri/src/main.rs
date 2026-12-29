#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;

use riceland_core::{Config, PinnedApp, PresetInfo, WindowsTaskbarSettings};
use serde::Serialize;
use tauri::Manager;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    GetLastError, BOOL, ERROR_ALREADY_EXISTS, HWND, LPARAM, POINT, RECT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
    MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetCursorPos, GetWindowRect, IsIconic, IsWindowVisible, PostMessageW,
    SendMessageTimeoutW, SetForegroundWindow, SetWindowPos, ShowWindow, MONITORINFOF_PRIMARY,
    SMTO_ABORTIFHUNG, SWP_NOACTIVATE, SWP_NOZORDER, SW_RESTORE, SW_SHOWNORMAL, WM_APP,
};

const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 20;
const WM_APP_COUNT_WINDOWS: u32 = WM_APP + 27;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const REPO_LATEST_API: &str = "https://api.github.com/repos/ShabbaOps/riceland/releases/latest";

#[derive(Debug, Clone, Serialize)]
struct UpdateCheckResult {
    current_version: std::string::String,
    latest_version: std::string::String,
    update_available: bool,
    setup_name: std::string::String,
    setup_url: std::string::String,
    sums_url: std::string::String,
}

#[derive(Debug, Clone, Serialize)]
struct MonitorSummary {
    device_name: String,
    is_primary: bool,
    left: i32,
    top: i32,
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
    list.sort_by_key(|m| !m.is_primary);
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
            left: r.left,
            top: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            dpi: dpi_x.max(96),
        });
    }
    BOOL(1)
}

#[derive(Debug, Clone, Serialize)]
struct Canvas {
    width: f64,
    height: f64,
    windows: Option<usize>,
    tray: Option<usize>,
    media: Option<bool>,
    open: Vec<String>,
}

fn count_from_dock(monitor: HMONITOR, what: isize) -> Option<usize> {
    unsafe {
        let dock = FindWindowW(w!("RicelandControllerClass"), None).ok()?;
        let mut count = 0usize;
        let sent = SendMessageTimeoutW(
            dock,
            WM_APP_COUNT_WINDOWS,
            WPARAM(monitor.0 as usize),
            LPARAM(what),
            SMTO_ABORTIFHUNG,
            400,
            Some(&mut count),
        );
        (sent.0 != 0).then(|| count.checked_sub(1)).flatten()
    }
}

#[tauri::command]
async fn get_canvas(window: tauri::WebviewWindow) -> Result<Canvas, String> {
    let raw = window.hwnd().map_err(|e| e.to_string())?;
    let hwnd = HWND(raw.0 as *mut _);
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    cover(hwnd, monitor);
    let rect = monitor_rect(monitor).ok_or("No display")?;
    let (mut dpi, mut dpi_y) = (96u32, 96u32);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y) };
    let scale = f64::from(dpi.max(96)) / 96.0;
    Ok(Canvas {
        width: f64::from(rect.right - rect.left) / scale,
        height: f64::from(rect.bottom - rect.top) / scale,
        windows: count_from_dock(monitor, 0),
        tray: count_from_dock(monitor, 1),
        media: count_from_dock(monitor, 2).map(|on| on > 0),
        open: apps::open_exes(),
    })
}

fn monitor_rect(monitor: HMONITOR) -> Option<RECT> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe { GetMonitorInfoW(monitor, &mut info) }
        .as_bool()
        .then_some(info.rcMonitor)
}

fn cover(hwnd: HWND, monitor: HMONITOR) {
    let Some(want) = monitor_rect(monitor) else {
        return;
    };
    for _ in 0..2 {
        let mut now = RECT::default();
        unsafe {
            if IsIconic(hwnd).as_bool() || GetWindowRect(hwnd, &mut now).is_err() || now == want {
                return;
            }
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                want.left,
                want.top,
                want.right - want.left,
                want.bottom - want.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

fn cursor_monitor() -> HMONITOR {
    let mut at = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut at);
        MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST)
    }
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
fn save_config(mut config: Config, from_json: Option<bool>) -> Result<(), String> {
    if !from_json.unwrap_or(false) {
        let on_disk = Config::load_or_create();
        config.start_menu.pinned_apps = on_disk.start_menu.pinned_apps;
        config.pinned_apps = on_disk.pinned_apps;
    }
    config.normalize();
    config.save()?;
    if !notify_running_dock() && config.enabled {
        spawn_dock_exe(false);
    }
    Ok(())
}

#[tauri::command]
async fn pin_app(target: String, name: String) -> Result<Config, String> {
    let (path, app) = apps::pin_path(target)?;
    let mut cfg = Config::load_or_create();
    if !cfg
        .pinned_apps
        .iter()
        .any(|p| p.path.eq_ignore_ascii_case(&path))
    {
        let mut id = path.to_lowercase();
        while cfg.pinned_apps.iter().any(|p| p.id == id) {
            id.push('_');
        }
        cfg.pinned_apps.push(PinnedApp {
            id,
            name,
            path,
            args: String::new(),
            icon_path: app,
        });
    }
    if let Some(studio) = cfg.studio.as_mut() {
        studio.ensure_pins();
    }
    cfg.normalize();
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
}

#[tauri::command]
fn unpin_app(id: String) -> Result<Config, String> {
    let mut cfg = Config::load_or_create();
    cfg.pinned_apps.retain(|p| p.id != id);
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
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

#[tauri::command(async)]
fn restart_dock() -> bool {
    let _ = Command::new("taskkill")
        .args(["/IM", "riceland.exe", "/F"])
        .output();
    std::thread::sleep(std::time::Duration::from_millis(220));
    spawn_dock_exe(true);
    for _ in 0..25 {
        std::thread::sleep(std::time::Duration::from_millis(120));
        if is_dock_running() {
            return true;
        }
    }
    is_dock_running()
}

fn parse_semver(tag: &str) -> Option<(u32, u32, u32)> {
    let clean = tag.trim().trim_start_matches(['v', 'V']);
    let core = clean.split('-').next().unwrap_or(clean);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

#[tauri::command(async)]
fn check_for_updates() -> Result<UpdateCheckResult, String> {
    let cur_str = env!("CARGO_PKG_VERSION").to_string();
    let cur = parse_semver(&cur_str).unwrap_or((0, 0, 0));
    let script = format!(
        "$ProgressPreference = 'SilentlyContinue'; \
         $hdr = @{{ 'User-Agent' = 'Riceland-Updater' }}; \
         $rel = Invoke-RestMethod -Uri '{REPO_LATEST_API}' -Headers $hdr -TimeoutSec 15; \
         $tag = [string]$rel.tag_name; \
         $setup = $rel.assets | Where-Object {{ $_.name -like 'Riceland-*-Setup-x64.exe' }} | Select-Object -First 1; \
         $sums = $rel.assets | Where-Object {{ $_.name -eq 'SHA256SUMS.txt' }} | Select-Object -First 1; \
         if ($setup -and $sums) {{ Write-Output \"$tag|$($setup.name)|$($setup.browser_download_url)|$($sums.browser_download_url)\" }}"
    );
    let out = Command::new("powershell.exe")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Failed to check updates: {e}"))?;
    if !out.status.success() {
        return Err("Could not reach GitHub Releases".into());
    }
    let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let mut parts = line.split('|');
    let tag = parts.next().unwrap_or("").trim().to_string();
    let setup_name = parts.next().unwrap_or("").trim().to_string();
    let setup_url = parts.next().unwrap_or("").trim().to_string();
    let sums_url = parts.next().unwrap_or("").trim().to_string();
    let latest_ver = tag.trim_start_matches(['v', 'V']).to_string();
    let available = parse_semver(&tag).is_some_and(|l| l > cur) && !setup_url.is_empty();
    Ok(UpdateCheckResult {
        current_version: cur_str,
        latest_version: if latest_ver.is_empty() {
            env!("CARGO_PKG_VERSION").to_string()
        } else {
            latest_ver
        },
        update_available: available,
        setup_name,
        setup_url,
        sums_url,
    })
}

#[tauri::command(async)]
fn install_update(setup_name: String, setup_url: String, sums_url: String) -> Result<(), String> {
    if !setup_url.starts_with("https://github.com/ShabbaOps/riceland/releases/")
        || !sums_url.starts_with("https://github.com/ShabbaOps/riceland/releases/")
    {
        return Err("Untrusted release URL".into());
    }
    let install_script = format!(
        "$ErrorActionPreference = 'Stop'; \
         $ProgressPreference = 'SilentlyContinue'; \
         $dir = Join-Path $env:TEMP 'RicelandUpdate'; \
         New-Item -ItemType Directory -Force -Path $dir | Out-Null; \
         $setupPath = Join-Path $dir '{setup_name}'; \
         $sumsPath = Join-Path $dir 'SHA256SUMS.txt'; \
         $hdr = @{{ 'User-Agent' = 'Riceland-Updater' }}; \
         Invoke-WebRequest -Uri '{setup_url}' -Headers $hdr -OutFile $setupPath -TimeoutSec 120; \
         Invoke-WebRequest -Uri '{sums_url}' -Headers $hdr -OutFile $sumsPath -TimeoutSec 30; \
         $expected = (Get-Content $sumsPath | Where-Object {{ $_ -like '* {setup_name}' }} | Select-Object -First 1).Split(' ')[0].Trim().ToLowerInvariant(); \
         $actual = (Get-FileHash -Path $setupPath -Algorithm SHA256).Hash.ToLowerInvariant(); \
         if (-not $expected -or $actual -ne $expected) {{ Remove-Item -Force -ErrorAction SilentlyContinue $setupPath; throw 'SHA256 checksum mismatch'; }} \
         Start-Process -FilePath $setupPath -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART /SP-'"
    );
    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-Command",
            &install_script,
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|e| format!("Update failed: {e}"))?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() {
            "Installer verification failed".into()
        } else {
            err
        });
    }
    Ok(())
}

#[tauri::command]
fn apply_bar_preset(preset_id: String) -> Result<Config, String> {
    let mut cfg = Config::load_or_create();
    cfg.apply_bar_preset(&preset_id);
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
}

#[tauri::command]
fn reset_defaults() -> Result<Config, String> {
    let mut cfg = Config::default();
    cfg.normalize();
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
}

#[tauri::command]
fn win_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

#[tauri::command]
fn studio_ready(window: tauri::WebviewWindow) {
    if !window.is_visible().unwrap_or(true) {
        let _ = window.show();
        let _ = window.set_focus();
    }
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

fn focus_existing_studio() -> bool {
    unsafe {
        if let Ok(hwnd) = FindWindowW(None, w!("Riceland Studio")) {
            if !hwnd.0.is_null() {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                if IsWindowVisible(hwnd).as_bool() {
                    cover(hwnd, cursor_monitor());
                    let _ = SetForegroundWindow(hwnd);
                }
                return true;
            }
        }
    }
    false
}

fn starting_elsewhere() -> bool {
    unsafe {
        CreateMutexW(None, false, w!("RicelandStudioOpen")).is_ok()
            && GetLastError() == ERROR_ALREADY_EXISTS
    }
}

fn main() {
    if focus_existing_studio() {
        return;
    }
    if starting_elsewhere() {
        for _ in 0..30 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if focus_existing_studio() {
                return;
            }
        }
    }
    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                cover(HWND(win.hwnd()?.0 as *mut _), cursor_monitor());
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(20));
                    if !win.is_visible().unwrap_or(true) {
                        win.app_handle().exit(1);
                    }
                });
            }
            Ok(())
        })
        .on_window_event(|win, event| {
            let shifted = matches!(
                event,
                tauri::WindowEvent::Resized(_)
                    | tauri::WindowEvent::Moved(_)
                    | tauri::WindowEvent::ScaleFactorChanged { .. }
            );
            if !shifted || win.label() != "main" {
                return;
            }
            if let Ok(raw) = win.hwnd() {
                let hwnd = HWND(raw.0 as *mut _);
                cover(hwnd, unsafe {
                    MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST)
                });
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_config,
            apply_preset,
            apply_bar_preset,
            reset_defaults,
            open_config_folder,
            restart_dock,
            check_for_updates,
            install_update,
            win_close,
            get_canvas,
            studio_ready,
            pin_app,
            unpin_app,
            apps::list_apps,
            apps::file_icons
        ])
        .run(tauri::generate_context!())
        .expect("error while running Riceland Studio");
}
