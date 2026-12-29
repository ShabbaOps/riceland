use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use riceland_core::{expand_env_vars, Config, PinnedApp, WindowFilterMode};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed,
    PostMessageW, SetForegroundWindow, ShowWindow, GWL_EXSTYLE, GWL_STYLE, GW_OWNER, SW_MINIMIZE,
    SW_RESTORE, SW_SHOWNORMAL, WM_CLOSE, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    WS_THICKFRAME,
};

#[derive(Debug, Clone)]
pub struct TrackedWindow {
    pub hwnd: isize,
    pub title: String,
    pub exe_path: String,
    pub exe_name: String,
    pub hmonitor: isize,
    pub is_foreground: bool,
    pub is_minimized: bool,
    pub is_maximized: bool,
    pub is_borderless_fullscreen: bool,
    pub rect: RECT,
}

#[derive(Debug, Clone)]
pub struct DockItem {
    pub key: String,
    pub name: String,
    pub exe_path: String,
    pub args: String,
    pub is_pinned: bool,
    pub pinned_id: Option<String>,
    pub windows: Vec<TrackedWindow>,
    pub is_focused: bool,
}

impl DockItem {
    pub fn is_running(&self) -> bool {
        !self.windows.is_empty()
    }

    pub fn primary_hwnd(&self) -> Option<HWND> {
        self.windows
            .iter()
            .find(|w| w.is_foreground)
            .or_else(|| self.windows.first())
            .map(|w| HWND(w.hwnd as *mut core::ffi::c_void))
    }
}

pub fn enumerate_user_windows() -> Vec<TrackedWindow> {
    let my_pid = unsafe { GetCurrentProcessId() };
    let fg_hwnd = unsafe { GetForegroundWindow() };

    let mut ctx = EnumCtx {
        my_pid,
        fg_hwnd: fg_hwnd.0 as isize,
        out: Vec::new(),
    };

    unsafe {
        let _ = EnumWindows(
            Some(enum_win_proc),
            LPARAM(&mut ctx as *mut EnumCtx as isize),
        );
    }

    ctx.out
}

unsafe extern "system" fn enum_win_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }

    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.my_pid {
        return BOOL(1);
    }

    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    let is_tool = (ex_style & WS_EX_TOOLWINDOW.0) != 0;
    let is_app = (ex_style & WS_EX_APPWINDOW.0) != 0;
    if is_tool && !is_app {
        return BOOL(1);
    }

    let owner = GetWindow(hwnd, GW_OWNER).unwrap_or_default();
    if !owner.0.is_null() && !is_app && IsWindowVisible(owner).as_bool() {
        return BOOL(1);
    }

    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        &mut cloaked as *mut u32 as *mut core::ffi::c_void,
        std::mem::size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }

    let mut class_buf = [0u16; 128];
    let clen = GetClassNameW(hwnd, &mut class_buf) as usize;
    if clen > 0 {
        let class_name = String::from_utf16_lossy(&class_buf[..clen]);
        if matches!(
            class_name.as_str(),
            "Progman"
                | "WorkerW"
                | "Shell_TrayWnd"
                | "Shell_SecondaryTrayWnd"
                | "Windows.UI.Core.CoreWindow"
                | "ApplicationManager_ImmersiveShellWindow"
                | "EdgeUiInputTopWndClass"
        ) {
            return BOOL(1);
        }
    }

    let mut title_buf = [0u16; 256];
    let tlen = GetWindowTextW(hwnd, &mut title_buf) as usize;
    if tlen == 0 {
        return BOOL(1);
    }
    let title = String::from_utf16_lossy(&title_buf[..tlen]);

    let mut exe_path = query_exe_path(pid).unwrap_or_default();
    let mut exe_name = Path::new(&exe_path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if exe_name == "applicationframehost.exe" {
        if let Some(child_pid) = find_uwp_child_pid(hwnd, pid) {
            if let Some(real_path) = query_exe_path(child_pid) {
                exe_name = Path::new(&real_path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                exe_path = real_path;
            }
        }
    }

    if matches!(
        exe_name.as_str(),
        "shellexperiencehost.exe"
            | "searchhost.exe"
            | "startmenuexperiencehost.exe"
            | "textinputhost.exe"
            | "lockapp.exe"
            | "riceland.exe"
    ) {
        return BOOL(1);
    }

    let hmonitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST).0 as isize;
    let is_minimized = IsIconic(hwnd).as_bool();
    let is_maximized = IsZoomed(hwnd).as_bool();
    let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    let has_thick = (style & WS_THICKFRAME.0) != 0;
    let is_borderless_fullscreen = !has_caption || !has_thick;

    let mut rect = RECT::default();
    let got_ext = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut rect as *mut RECT as *mut core::ffi::c_void,
        std::mem::size_of::<RECT>() as u32,
    )
    .is_ok();
    if !got_ext {
        let _ = GetWindowRect(hwnd, &mut rect);
    }

    ctx.out.push(TrackedWindow {
        hwnd: hwnd.0 as isize,
        title,
        exe_path,
        exe_name,
        hmonitor,
        is_foreground: hwnd.0 as isize == ctx.fg_hwnd,
        is_minimized,
        is_maximized,
        is_borderless_fullscreen,
        rect,
    });

    BOOL(1)
}

#[repr(C)]
struct EnumCtx {
    my_pid: u32,
    fg_hwnd: isize,
    out: Vec<TrackedWindow>,
}

#[repr(C)]
struct UwpChildCtx {
    frame_pid: u32,
    found_pid: u32,
}

unsafe extern "system" fn uwp_child_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let ctx = &mut *(lparam.0 as *mut UwpChildCtx);
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid != 0 && pid != ctx.frame_pid {
        ctx.found_pid = pid;
        return BOOL(0);
    }
    BOOL(1)
}

unsafe fn find_uwp_child_pid(frame_hwnd: HWND, frame_pid: u32) -> Option<u32> {
    let mut ctx = UwpChildCtx {
        frame_pid,
        found_pid: 0,
    };
    let _ = EnumChildWindows(
        frame_hwnd,
        Some(uwp_child_proc),
        LPARAM(&mut ctx as *mut UwpChildCtx as isize),
    );
    (ctx.found_pid != 0).then_some(ctx.found_pid)
}

unsafe fn query_exe_path(pid: u32) -> Option<String> {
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

fn normalized_exe_key(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_lowercase()
}

fn pin_owns(pin: &str, exe_path: &str, exe_name: &str) -> bool {
    if let Some((family, _)) = pin
        .strip_prefix("shell:AppsFolder\\")
        .and_then(|id| id.split_once('!'))
    {
        let family = family.to_lowercase();
        let Some((name, publisher)) = family.rsplit_once('_') else {
            return false;
        };
        return exe_path.to_lowercase().split('\\').any(|folder| {
            folder == family
                || (folder.starts_with(&format!("{name}_"))
                    && folder.ends_with(&format!("_{publisher}")))
        });
    }
    let key = normalized_exe_key(pin);
    !key.is_empty()
        && (exe_name == key
            || pin.starts_with("shell:") && exe_name.strip_suffix(".exe") == Some(key.as_str()))
}

pub fn has_fullscreen_window_on_monitor(
    all_windows: &[TrackedWindow],
    monitor_hmonitor: isize,
    monitor_rect: RECT,
) -> bool {
    let mon_w = (monitor_rect.right - monitor_rect.left).max(1);
    let mon_h = (monitor_rect.bottom - monitor_rect.top).max(1);
    let topmost = all_windows.iter().find(|w| {
        !w.is_minimized
            && w.hmonitor == monitor_hmonitor
            && (w.rect.right - w.rect.left) * 2 >= mon_w
            && (w.rect.bottom - w.rect.top) * 2 >= mon_h
            && !matches!(
                w.exe_name.as_str(),
                "wallpaper64.exe" | "wallpaper32.exe" | "explorer.exe"
            )
    });
    let Some(w) = topmost else {
        return false;
    };
    let covers_screen = w.rect.left <= monitor_rect.left + 2
        && w.rect.top <= monitor_rect.top + 2
        && w.rect.right >= monitor_rect.right - 2
        && w.rect.bottom >= monitor_rect.bottom - 2;
    covers_screen && w.is_borderless_fullscreen
}

pub fn is_studio_exe(path: &str) -> bool {
    normalized_exe_key(path) == "riceland-settings.exe"
}

pub fn studio_covers_monitor(
    all_windows: &[TrackedWindow],
    monitor_hmonitor: isize,
    monitor_rect: RECT,
) -> bool {
    let wide = monitor_rect.right - monitor_rect.left;
    let tall = monitor_rect.bottom - monitor_rect.top;
    let mut here = all_windows
        .iter()
        .filter(|w| {
            let large = (w.rect.right - w.rect.left) * 2 >= wide
                && (w.rect.bottom - w.rect.top) * 2 >= tall;
            !w.is_minimized
                && w.hmonitor == monitor_hmonitor
                && (large || is_studio_exe(&w.exe_name))
        })
        .peekable();
    here.peek().is_some_and(|w| is_studio_exe(&w.exe_name))
        && here.any(|w| {
            is_studio_exe(&w.exe_name)
                && w.rect.left <= monitor_rect.left
                && w.rect.top <= monitor_rect.top
                && w.rect.right >= monitor_rect.right
                && w.rect.bottom >= monitor_rect.bottom
        })
}

pub fn build_dock_items_for_monitor(
    config: &Config,
    all_windows: &[TrackedWindow],
    monitor_hmonitor: isize,
    is_primary_monitor: bool,
    filter_mode: WindowFilterMode,
    stable_order: &mut Vec<String>,
) -> (Vec<DockItem>, bool) {
    let show_all = match filter_mode {
        WindowFilterMode::AllDisplays => true,
        WindowFilterMode::PrimaryAllSecondaryLocal => is_primary_monitor,
        WindowFilterMode::PerDisplay => false,
    };

    let visible_windows: Vec<&TrackedWindow> = all_windows
        .iter()
        .filter(|w| show_all || w.hmonitor == monitor_hmonitor)
        .collect();

    let has_maximized_on_monitor = all_windows
        .iter()
        .any(|w| w.hmonitor == monitor_hmonitor && w.is_maximized && !w.is_minimized);

    let mut pinned_items: Vec<DockItem> = Vec::new();
    let mut matched_hwnds: Vec<isize> = Vec::new();

    if config.layout.show_pinned_apps {
        for pin in &config.pinned_apps {
            let expanded = expand_env_vars(&pin.path);
            let mut group_wins = Vec::new();
            for w in &visible_windows {
                if pin_owns(&expanded, &w.exe_path, &w.exe_name) {
                    group_wins.push((*w).clone());
                    matched_hwnds.push(w.hwnd);
                }
            }
            let is_focused = group_wins.iter().any(|w| w.is_foreground);
            pinned_items.push(DockItem {
                key: format!("pin:{}", pin.id),
                name: pin.name.clone(),
                exe_path: expanded,
                args: pin.args.clone(),
                is_pinned: true,
                pinned_id: Some(pin.id.clone()),
                windows: group_wins,
                is_focused,
            });
        }
    }

    let mut unpinned_items: Vec<DockItem> = Vec::new();
    if config.layout.show_open_apps {
        for w in &visible_windows {
            if matched_hwnds.contains(&w.hwnd) {
                continue;
            }
            let group_key = if !w.exe_name.is_empty() && w.exe_name != "applicationframehost.exe" {
                format!("run:{}", w.exe_name)
            } else if w.exe_name == "applicationframehost.exe" {
                format!("run:uwp:{}", w.title.to_lowercase())
            } else {
                format!("run:hwnd:{}", w.hwnd)
            };
            if let Some(existing) = unpinned_items.iter_mut().find(|it| it.key == group_key) {
                if w.is_foreground {
                    existing.is_focused = true;
                }
                existing.windows.push((*w).clone());
            } else {
                let friendly_name = Path::new(&w.exe_path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(title_case_stem)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| w.title.clone());
                unpinned_items.push(DockItem {
                    key: group_key,
                    name: friendly_name,
                    exe_path: w.exe_path.clone(),
                    args: String::new(),
                    is_pinned: false,
                    pinned_id: None,
                    windows: vec![(*w).clone()],
                    is_focused: w.is_foreground,
                });
            }
        }
    }

    let active_keys: Vec<String> = unpinned_items.iter().map(|it| it.key.clone()).collect();
    stable_order.retain(|k| active_keys.contains(k));
    for k in &active_keys {
        if !stable_order.contains(k) {
            stable_order.push(k.clone());
        }
    }
    unpinned_items.sort_by_key(|it| {
        stable_order
            .iter()
            .position(|k| k == &it.key)
            .unwrap_or(usize::MAX)
    });

    for it in pinned_items.iter_mut().chain(unpinned_items.iter_mut()) {
        it.windows.sort_by_key(|w| w.hwnd);
    }

    pinned_items.extend(unpinned_items);
    (pinned_items, has_maximized_on_monitor)
}

fn title_case_stem(stem: &str) -> String {
    let mut chars = stem.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
    }
}

pub fn activate_or_toggle_item(item: &DockItem) {
    if let Some(hwnd) = item.primary_hwnd() {
        unsafe {
            let fg = GetForegroundWindow();
            let minimized = IsIconic(hwnd).as_bool();
            if minimized {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            } else if fg == hwnd && item.windows.len() == 1 {
                let _ = ShowWindow(hwnd, SW_MINIMIZE);
            } else if fg == hwnd && item.windows.len() > 1 {
                if let Some(pos) = item.windows.iter().position(|w| w.hwnd == hwnd.0 as isize) {
                    let next = &item.windows[(pos + 1) % item.windows.len()];
                    let nhwnd = HWND(next.hwnd as *mut core::ffi::c_void);
                    if IsIconic(nhwnd).as_bool() {
                        let _ = ShowWindow(nhwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(nhwnd);
                }
            } else {
                let _ = SetForegroundWindow(hwnd);
            }
        }
    } else if !item.exe_path.is_empty() {
        launch_app(&item.exe_path, &item.args);
    }
}

pub fn launch_app(path: &str, args: &str) {
    if path.starts_with("shell:") {
        return launch_app("explorer.exe", path);
    }
    let wide_path: Vec<u16> = OsStr::new(path)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let wide_args: Vec<u16> = OsStr::new(args)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let args_ptr = if args.is_empty() {
        PCWSTR::null()
    } else {
        PCWSTR(wide_args.as_ptr())
    };
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            windows::core::w!("open"),
            PCWSTR(wide_path.as_ptr()),
            args_ptr,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

pub fn close_item_windows(item: &DockItem) {
    unsafe {
        for w in &item.windows {
            let hwnd = HWND(w.hwnd as *mut core::ffi::c_void);
            let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}

pub fn make_pinned_from_item(item: &DockItem) -> PinnedApp {
    let id = normalized_exe_key(&item.exe_path)
        .trim_end_matches(".exe")
        .to_string();
    PinnedApp {
        id: if id.is_empty() {
            item.name.to_lowercase().replace(' ', "-")
        } else {
            id
        },
        name: item.name.clone(),
        path: item.exe_path.clone(),
        args: item.args.clone(),
        icon_path: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_claims_its_own_windows() {
        let store = r"C:\Program Files\WindowsApps\SpotifyAB.SpotifyMusic_1.2.3.0_x64__zpdnekdrzrea0\Spotify.exe";
        let pin = r"shell:AppsFolder\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify";
        assert!(pin_owns(pin, store, "spotify.exe"));
        assert!(!pin_owns(pin, r"C:\Other\spotify.exe", "spotify.exe"));
        let brave = r"C:\Program Files\Brave\brave.exe";
        assert!(pin_owns(brave, brave, "brave.exe"));
        assert!(pin_owns(r"shell:AppsFolder\Brave", brave, "brave.exe"));
        assert!(!pin_owns(r"C:\Files\Brave", brave, "brave.exe"));
        assert!(!pin_owns("https://claude.ai", brave, "brave.exe"));
    }
}
