#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicIsize, Ordering};

use riceland_core::{Config, PresetInfo, WindowsTaskbarSettings};
use serde::Serialize;
use tauri::Manager;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW,
    DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    CallWindowProcW, FindWindowW, GetWindowLongPtrW, GetWindowRect, IsZoomed, PostMessageW,
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_WNDPROC, GWL_STYLE,
    HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT,
    MINMAXINFO, MONITORINFOF_PRIMARY, NCCALCSIZE_PARAMS, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_RESTORE, SW_SHOWNORMAL, WM_APP, WM_GETMINMAXINFO,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCPAINT, WM_SIZE, WNDPROC, WS_CAPTION,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

static ORIG_WNDPROC: AtomicIsize = AtomicIsize::new(0);

const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 20;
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

#[tauri::command]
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

#[tauri::command]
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
    let cfg = Config::default();
    cfg.save()?;
    let _ = notify_running_dock();
    Ok(cfg)
}

#[tauri::command]
fn win_minimize(window: tauri::WebviewWindow) {
    let _ = window.minimize();
}

#[tauri::command]
fn win_toggle_maximize(window: tauri::WebviewWindow) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
    if let Ok(raw) = window.hwnd() {
        strip_native_caption(HWND(raw.0 as *mut _));
    }
}

fn strip_native_caption(hwnd: HWND) {
    unsafe {
        let style = GetWindowLongPtrW(hwnd, GWL_STYLE) as u32;
        let cleaned = (style & !(WS_CAPTION.0 | WS_SYSMENU.0))
            | WS_POPUP.0
            | WS_THICKFRAME.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0;
        if cleaned != style {
            SetWindowLongPtrW(hwnd, GWL_STYLE, cleaned as isize);
            let _ = SetWindowPos(
                hwnd,
                HWND::default(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

fn update_window_corners(hwnd: HWND) {
    unsafe {
        let corner = if IsZoomed(hwnd).as_bool() {
            DWMWCP_DONOTROUND
        } else {
            DWMWCP_ROUND
        };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner as *const _ as *const _,
            std::mem::size_of_val(&corner) as u32,
        );
    }
}

unsafe extern "system" fn frameless_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 && IsZoomed(hwnd).as_bool() {
                let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
                let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                let mut mi = MONITORINFO {
                    cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                if GetMonitorInfoW(mon, &mut mi).as_bool() {
                    params.rgrc[0] = mi.rcWork;
                }
            }
            return LRESULT(0);
        }
        WM_NCPAINT => {
            return LRESULT(0);
        }
        WM_NCACTIVATE => {
            return LRESULT(1);
        }
        WM_NCHITTEST => {
            if IsZoomed(hwnd).as_bool() {
                return LRESULT(HTCLIENT as isize);
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT::default();
            if GetWindowRect(hwnd, &mut wr).is_ok() {
                let b = 7;
                let left = x < wr.left + b;
                let right = x >= wr.right - b;
                let top = y < wr.top + b;
                let bottom = y >= wr.bottom - b;
                let hit = match (left, right, top, bottom) {
                    (true, _, true, _) => HTTOPLEFT,
                    (_, true, true, _) => HTTOPRIGHT,
                    (true, _, _, true) => HTBOTTOMLEFT,
                    (_, true, _, true) => HTBOTTOMRIGHT,
                    (true, _, _, _) => HTLEFT,
                    (_, true, _, _) => HTRIGHT,
                    (_, _, true, _) => HTTOP,
                    (_, _, _, true) => HTBOTTOM,
                    _ => HTCLIENT,
                };
                return LRESULT(hit as isize);
            }
            return LRESULT(HTCLIENT as isize);
        }
        WM_GETMINMAXINFO => {
            let orig = ORIG_WNDPROC.load(Ordering::Acquire);
            if orig != 0 {
                let proc: WNDPROC = Some(std::mem::transmute::<
                    isize,
                    unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
                >(orig));
                let _ = CallWindowProcW(proc, hwnd, msg, wparam, lparam);
            }
            let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(mon, &mut mi).as_bool() {
                let mmi = &mut *(lparam.0 as *mut MINMAXINFO);
                mmi.ptMaxPosition.x = mi.rcWork.left - mi.rcMonitor.left;
                mmi.ptMaxPosition.y = mi.rcWork.top - mi.rcMonitor.top;
                mmi.ptMaxSize.x = mi.rcWork.right - mi.rcWork.left;
                mmi.ptMaxSize.y = mi.rcWork.bottom - mi.rcWork.top;
            }
            return LRESULT(0);
        }
        WM_SIZE => {
            update_window_corners(hwnd);
        }
        _ => {}
    }

    let orig = ORIG_WNDPROC.load(Ordering::Acquire);
    if orig != 0 {
        let proc: WNDPROC = Some(std::mem::transmute::<
            isize,
            unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
        >(orig));
        CallWindowProcW(proc, hwnd, msg, wparam, lparam)
    } else {
        LRESULT(0)
    }
}

fn install_frameless_subclass(hwnd: HWND) {
    unsafe {
        if ORIG_WNDPROC.load(Ordering::Acquire) == 0 {
            let prev =
                SetWindowLongPtrW(hwnd, GWLP_WNDPROC, frameless_wndproc as *const () as isize);
            ORIG_WNDPROC.store(prev, Ordering::Release);
        }
    }
}

#[tauri::command]
fn win_close(window: tauri::WebviewWindow) {
    let _ = window.close();
}

#[tauri::command]
fn win_start_drag(window: tauri::WebviewWindow) {
    let _ = window.start_dragging();
}

fn apply_glass_window(hwnd: HWND) {
    install_frameless_subclass(hwnd);
    strip_native_caption(hwnd);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            HWND::default(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        let dark: i32 = 1;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
        update_window_corners(hwnd);
        let backdrop = DWMSBT_TRANSIENTWINDOW;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const _,
            std::mem::size_of_val(&backdrop) as u32,
        );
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
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
                return true;
            }
        }
    }
    false
}

fn main() {
    if focus_existing_studio() {
        return;
    }
    tauri::Builder::default()
        .setup(|app| {
            if let Some(win) = app.get_webview_window("main") {
                if let Ok(raw) = win.hwnd() {
                    apply_glass_window(HWND(raw.0 as *mut _));
                }
            }
            Ok(())
        })
        .on_window_event(|win, event| {
            if matches!(event, tauri::WindowEvent::Resized(_)) {
                if let Ok(raw) = win.hwnd() {
                    strip_native_caption(HWND(raw.0 as *mut _));
                }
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
            win_minimize,
            win_toggle_maximize,
            win_close,
            win_start_drag
        ])
        .run(tauri::generate_context!())
        .expect("error while running Riceland Settings");
}
