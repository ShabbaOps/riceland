#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod control_center;
mod dock_window;
mod icons;
mod media;
mod monitors;
mod notifications;
mod panels_ui;
mod renderer;
mod start_menu;
mod taskbar;
mod tray;
mod tray_apps;
mod usage;
mod visualizer;
mod windows_tracker;

use std::time::Duration;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use riceland_core::Config;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Registry::{
    RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_NOTIFY,
    REG_NOTIFY_CHANGE_LAST_SET,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, TranslateMessage, MSG,
};

use crate::dock_window::{
    init_and_create_controller, post_to_controller, WM_APP_CONFIG_CHANGED,
    WM_APP_WIN_SETTINGS_CHANGED,
};
use crate::taskbar::{restore_native_taskbars, TaskbarGuard};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--restore-taskbar") {
        restore_native_taskbars();
        return;
    }

    let restarting = args.iter().any(|a| a == "--restarting");
    if restarting {
        std::thread::sleep(Duration::from_millis(350));
    }

    // Panic hook: ALWAYS restore native Windows taskbars on any panic
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore_native_taskbars();
        prev_hook(info);
    }));

    // Single-instance guard
    let mutex = unsafe { CreateMutexW(None, true, w!("Local\\RicelandDockSingleInstance")) };
    let Ok(mutex_handle) = mutex else {
        return;
    };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let _ = CloseHandle(mutex_handle);
        }
        return;
    }

    let _taskbar_guard = TaskbarGuard;

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    if let Err(err) = init_and_create_controller() {
        eprintln!("Riceland init error: {err}");
        restore_native_taskbars();
        unsafe {
            CoUninitialize();
            let _ = CloseHandle(mutex_handle);
        }
        return;
    }

    // Start live watcher on %APPDATA%\Riceland\config.json
    let _config_watcher = start_config_watcher();

    // Start live Windows Taskbar Registry watcher thread
    start_registry_watcher();

    // Standard Win32 message loop (0% idle CPU)
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        CoUninitialize();
        let _ = CloseHandle(mutex_handle);
    }
}

fn start_config_watcher() -> Option<RecommendedWatcher> {
    let dir = Config::config_dir();
    let _ = std::fs::create_dir_all(&dir);

    let mut watcher = notify::recommended_watcher(|res: Result<Event, notify::Error>| {
        if let Ok(event) = res {
            let touches_config = event
                .paths
                .iter()
                .any(|p| p.file_name().and_then(|n| n.to_str()) == Some("config.json"));
            if touches_config {
                post_to_controller(WM_APP_CONFIG_CHANGED);
            }
        }
    })
    .ok()?;

    let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
    Some(watcher)
}

fn start_registry_watcher() {
    std::thread::spawn(|| unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced"),
            0,
            KEY_NOTIFY,
            &mut hkey,
        )
        .is_err()
        {
            return;
        }
        loop {
            if RegNotifyChangeKeyValue(hkey, false, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_err()
            {
                break;
            }
            post_to_controller(WM_APP_WIN_SETTINGS_CHANGED);
            std::thread::sleep(Duration::from_millis(120));
        }
        let _ = RegCloseKey(hkey);
    });
}
