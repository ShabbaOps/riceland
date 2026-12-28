use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use riceland_core::{
    ColorRgba, Config, ControlCenterLayoutConfig, EffectiveSettings, PanelBlock, PinnedApp,
    UsageBudgetsConfig, VisualizerDisplayMode, WindowsTaskbarSettings,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateRoundRectRgn, EndPaint, SetWindowRgn, PAINTSTRUCT,
};
use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcess, GetCurrentThreadId, SetProcessWorkingSetSize,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SendInput, SetActiveWindow, SetCapture, SetFocus,
    TrackMouseEvent, UnregisterHotKey, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    MOD_ALT, MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VIRTUAL_KEY, VK_BACK, VK_DOWN,
    VK_ESCAPE, VK_LEFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RIGHT, VK_RWIN, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos,
    GetForegroundWindow, GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
    KillTimer, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowPos, SetWindowsHookExW, ShowWindow,
    UnhookWindowsHookEx, CS_HREDRAW, CS_VREDRAW, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, HHOOK, HTCLIENT,
    HTTRANSPARENT, HWND_TOPMOST, IDC_ARROW, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_RESTORE, SW_SHOWNORMAL,
    WA_INACTIVE, WH_KEYBOARD_LL, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE,
    WM_CAPTURECHANGED, WM_CHAR, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY,
    WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::brightness::{BrightnessController, BrightnessState};
use crate::context_menu::{ContextMenuEntry, ContextMenuIcon, ContextMenuItem, ContextMenuSurface};

use crate::control_center::{
    adjust_volume_delta, list_audio_output_devices, read_audio_state, refresh_bluetooth_async,
    refresh_system_status_async, refresh_wifi_async, set_default_audio_output, set_master_volume,
    tile_is_async_toggle, toggle_bluetooth_device_async, toggle_mute, toggle_wifi_network_async,
    trigger_tile_by_id, AudioOutputDevice, AudioState, BluetoothListState, SystemControlStatus,
    WifiListState,
};
use crate::events::{
    clear_controller_hwnd, post_to_controller, set_controller_hwnd, WM_APP_CONFIG_CHANGED,
    WM_APP_TOGGLE_START_MENU, WM_APP_TRIM_RAM, WM_APP_VIZ_WAKE, WM_APP_WIDGETS_UPDATED,
    WM_APP_WIN_EVENT, WM_APP_WIN_SETTINGS_CHANGED,
};
use crate::icons::IconCache;
use crate::media::{
    seek_media_to, start_media_poller, trigger_media_action, MediaAction, MediaState,
};
use crate::monitors::{enumerate_monitors, MonitorInfo};
use crate::notifications::{
    clear_all_notifications, dismiss_notification, open_notification_access_settings,
    start_notification_poller, NotificationState,
};
use crate::panels_ui::{MediaCardHover, MediaCardSurface, StartMenuSurface};
use crate::renderer::{
    apply_window_backdrop, compute_dock_layout, rect_contains, ActivePanel, D2DContext,
    DockLayoutMetrics, DockSurface, HoverWidget, TrayPopoverSurface, UsagePopoverSurface,
};
use crate::start_menu::{
    execute_power_action, filter_start_apps, index_start_menu_apps, launch_start_app,
    uninstall_start_app, PowerAction, StartAppEntry, StartEntryKind,
};
use crate::taskbar::{
    any_native_taskbar_visible, expand_work_areas_to_fullscreen, hide_native_taskbars,
    hide_single_taskbar_hwnd, is_native_taskbar_hwnd, restore_native_taskbars, restore_work_areas,
};
use crate::tray::{
    show_tray_context_menu, TrayManager, IDM_OPEN_CONFIG_DIR, IDM_QUIT, IDM_RELOAD, IDM_RESTART,
    IDM_SETTINGS, IDM_TOGGLE, WM_TRAY_ICON,
};
use crate::tray_apps::{
    activate_tray_app, collect_running_tray_apps, open_native_tray_focus, terminate_tray_app,
    TrayAppItem,
};
use crate::unified_ui::{
    compute_unified_layout, ControlsSubView, UnifiedCenterSurface, UnifiedLayout,
    UnifiedRenderInput,
};
use crate::updater::start_auto_updater;
use crate::usage::{start_usage_poller, ToolUsage};
use crate::visualizer::{
    present_psp_bars_layered, resolve_audio_monitors, start_visualizer_thread, CachedLayeredDib,
    SpectrumState, VizStyle,
};
use crate::volume_hud::VolumeHudSurface;
use crate::window_preview::{PreviewHit, WindowPreviewSurface};
use crate::windows_tracker::{
    activate_or_toggle_item, build_dock_items_for_monitor, close_item_windows,
    enumerate_user_windows, has_fullscreen_window_on_monitor, launch_app, make_pinned_from_item,
    DockItem, TrackedWindow,
};

const HOTKEY_TOGGLE_DOCK: i32 = 1;
const HOTKEY_START_MENU: i32 = 2;

const TIMER_DEBOUNCE_REFRESH: usize = 1;
const TIMER_CLOCK: usize = 2;
const TIMER_ANIM: usize = 3;
const TIMER_HOVER_EXPAND: usize = 4;
const TIMER_TASKBAR_GUARD: usize = 6;
const TIMER_MEDIA_TICK: usize = 7;
const TIMER_VIZ: usize = 8;
const TIMER_UNIFIED_ANIM: usize = 9;
const PREVIEW_HOVER_DELAY_MS: u64 = 380;

const CTX_FOCUS: u32 = 2001;
const CTX_NEW_INSTANCE: u32 = 2002;
const CTX_TOGGLE_PIN: u32 = 2003;
const CTX_CLOSE: u32 = 2004;
const CTX_TASK_MANAGER: u32 = 2005;
const CTX_SETTINGS: u32 = 2006;
const CTX_RESTORE_TASKBAR: u32 = 2007;
const CTX_RESTART: u32 = 2008;
const CTX_QUIT: u32 = 2009;
const CTX_TOGGLE_MEDIA: u32 = 2010;
const CTX_TOGGLE_VIZ: u32 = 2011;
const CTX_OPEN_TERMINAL: u32 = 2012;
const CTX_OPEN_EXPLORER: u32 = 2013;
const CTX_OPEN_WIN_SETTINGS: u32 = 2014;
const CTX_OPEN_MEDIA_CARD: u32 = 2015;
const CTX_MEDIA_PLAY_PAUSE: u32 = 2016;
const CTX_MEDIA_NEXT: u32 = 2017;
const CTX_OPEN_CONTROL_CENTER: u32 = 2018;
const CTX_OPEN_SOUND_SETTINGS: u32 = 2019;
const CTX_OPEN_DATE_SETTINGS: u32 = 2020;
const CTX_OPEN_NOTIF_SETTINGS: u32 = 2021;
const CTX_OPEN_USAGE: u32 = 2022;
const CTX_HIDE_USAGE: u32 = 2023;
const CTX_OPEN_TRAY: u32 = 2024;
const CTX_HIDE_TRAY: u32 = 2025;
const CTX_OPEN_APPS_FEATURES: u32 = 2026;
const CTX_OPEN_DISPLAY_SETTINGS: u32 = 2027;
const CTX_OPEN_SYSTEM_INFO: u32 = 2028;
const CTX_OPEN_DEVICE_MGR: u32 = 2029;
const CTX_OPEN_DISK_MGR: u32 = 2030;
const CTX_OPEN_NETWORK_SETTINGS: u32 = 2031;
const CTX_OPEN_RUN: u32 = 2032;
const CTX_OPEN_CUSTOM_MENU: u32 = 2033;

const TRAY_CTX_OPEN: u32 = 3001;
const TRAY_CTX_KILL: u32 = 3002;
const TRAY_CTX_NATIVE: u32 = 3003;

const START_CTX_OPEN: u32 = 4001;
const START_CTX_PIN_START: u32 = 4002;
const START_CTX_PIN_DOCK: u32 = 4003;
const START_CTX_UNINSTALL: u32 = 4004;

const POWER_CTX_LOCK: u32 = 5001;
const POWER_CTX_SLEEP: u32 = 5002;
const POWER_CTX_RESTART: u32 = 5003;
const POWER_CTX_SHUTDOWN: u32 = 5004;

static WIN_KEY_REPLACE_ENABLED: AtomicBool = AtomicBool::new(true);
static WIN_KEY_DOWN: AtomicBool = AtomicBool::new(false);
static WIN_KEY_USED_COMBO: AtomicBool = AtomicBool::new(false);
static HIDE_NATIVE_TASKBAR_ACTIVE: AtomicBool = AtomicBool::new(true);

fn focus_popup_window(hwnd: HWND) {
    unsafe {
        if GetForegroundWindow() == hwnd {
            let _ = SetFocus(hwnd);
            return;
        }
        let _ = SetForegroundWindow(hwnd);
        if GetForegroundWindow() == hwnd {
            let _ = SetFocus(hwnd);
            return;
        }
        let fg = GetForegroundWindow();
        let cur_tid = GetCurrentThreadId();
        let fg_tid = if !fg.0.is_null() {
            GetWindowThreadProcessId(fg, None)
        } else {
            0
        };
        let attached =
            fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(fg_tid, cur_tid, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetActiveWindow(hwnd);
        let _ = SetFocus(hwnd);
        if attached {
            let _ = AttachThreadInput(fg_tid, cur_tid, false);
        }
        if GetForegroundWindow() != hwnd {
            let unlock = [INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VK_MENU,
                        dwFlags: KEYEVENTF_KEYUP,
                        ..Default::default()
                    },
                },
            }];
            let _ = SendInput(&unlock, std::mem::size_of::<INPUT>() as i32);
            let _ = BringWindowToTop(hwnd);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetActiveWindow(hwnd);
            let _ = SetFocus(hwnd);
        }
    }
}

enum ContextMenuTarget {
    Dock {
        dock_key: isize,
        hit_item: Option<DockItem>,
        custom_menu_id: Option<String>,
    },
    StartApp {
        app: StartAppEntry,
        is_pinned: bool,
    },
    TrayApp {
        item: TrayAppItem,
    },
    PowerMenu,
}

struct ContextMenuPopup {
    hwnd: HWND,
    surface: Option<ContextMenuSurface>,
    visible: bool,
    entries: Vec<ContextMenuEntry>,
    hover_index: Option<usize>,
    tracking_mouse: bool,
    target: Option<ContextMenuTarget>,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    dpi: u32,
    scale: f32,
}

struct VolumeHudPopup {
    hwnd: HWND,
    surface: Option<VolumeHudSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    target_level: f32,
    display_level: f32,
    muted: bool,
    opacity: f32,
    hide_deadline: Option<Instant>,
    x_px: i32,
    y_px: i32,
    w_px: i32,
    h_px: i32,
    dpi: u32,
    scale: f32,
}

struct UsagePopover {
    hwnd: HWND,
    surface: Option<UsagePopoverSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    last_w_px: i32,
    last_h_px: i32,
}

struct TrayPopover {
    hwnd: HWND,
    surface: Option<TrayPopoverSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    items: Vec<TrayAppItem>,
    hover_index: Option<usize>,
    tracking_mouse: bool,
    scale: f32,
    w_dip: f32,
    h_dip: f32,
    last_w_px: i32,
    last_h_px: i32,
}

struct StartMenuPopup {
    hwnd: HWND,
    surface: Option<StartMenuSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    query: String,
    scroll_offset: usize,
    selected_index: usize,
    hover_power: Option<PowerAction>,
    confirm_power: Option<PowerAction>,
    last_deactivated: Option<Instant>,
    scale: f32,
}

struct UnifiedCenterPopup {
    hwnd: HWND,
    surface: Option<UnifiedCenterSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    active_menu_id: String,
    focus_dismiss: bool,
    last_deactivated: Option<Instant>,
    audio: AudioState,
    audio_devices: Vec<AudioOutputDevice>,
    subview: ControlsSubView,
    subview_scroll: usize,
    hover_subview_key: Option<String>,
    dragging_volume: bool,
    dragging_brightness: Option<String>,
    hover_tile: Option<String>,
    pending_tiles: HashMap<String, Instant>,
    pressed_tile: Option<(String, Instant)>,
    layout: UnifiedLayout,
    scroll_offset: usize,
    month_offset: i32,
    apps_query: String,
    apps_scroll: usize,
    apps_selected: Option<usize>,
    apps_hover_power: Option<PowerAction>,
    apps_confirm_power: Option<PowerAction>,
    tray_items: Vec<TrayAppItem>,
    tray_hover: Option<usize>,
    tray_scroll: usize,
    hover_media_btn: Option<MediaAction>,
    tracking_mouse: bool,
    open_progress: f32,
    target_x_px: i32,
    target_y_px: i32,
    scale: f32,
    last_w_px: i32,
    last_h_px: i32,
}

struct MediaCardPopup {
    hwnd: HWND,
    surface: Option<MediaCardSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    dragging_seek: bool,
    hover: MediaCardHover,
    scale: f32,
    last_w_px: i32,
    last_h_px: i32,
}

struct WindowPreviewPopup {
    hwnd: HWND,
    surface: Option<WindowPreviewSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    item_key: String,
    windows: Vec<TrackedWindow>,
    hover: PreviewHit,
    tracking_mouse: bool,
    pending_target: Option<(isize, String, Instant)>,
    hide_deadline: Option<Instant>,
    scale: f32,
    w_dip: f32,
    h_dip: f32,
    last_anchor_x: i32,
    last_w_px: i32,
    last_h_px: i32,
}

struct VisualizerOverlay {
    hwnd: HWND,
    visible: bool,
    dib: CachedLayeredDib,
}

struct DockIconDrag {
    item_key: String,
    pinned_id: Option<String>,
    is_pinned: bool,
    start_x_dip: f32,
    cur_x_dip: f32,
    active: bool,
    config_dirty: bool,
}

pub(crate) struct DockInstance {
    hwnd: HWND,
    monitor: MonitorInfo,
    surface: Option<DockSurface>,
    items: Vec<DockItem>,
    stable_order: Vec<String>,
    layout: DockLayoutMetrics,
    hover_index: Option<usize>,
    hover_widget: HoverWidget,
    hover_amounts: Vec<f32>,
    tracking_mouse: bool,
    last_x_px: i32,
    last_y_px: i32,
    last_w_px: i32,
    last_h_px: i32,
    canvas_x_px: i32,
    canvas_y_px: i32,
    canvas_w_px: i32,
    canvas_h_px: i32,
    visible_client_rect: RECT,
    last_rgn_rect: RECT,
    last_rgn_rad: i32,
    visible_on_screen: bool,
    is_expanded: bool,
    expand_progress: f32,
    has_fullscreen_app: bool,
    is_fullscreen_hidden: bool,
    collapse_deadline: Option<Instant>,
    icon_drag: Option<DockIconDrag>,
}

pub struct AppState {
    pub controller_hwnd: HWND,
    pub d2d: D2DContext,
    pub config: Config,
    pub win_settings: WindowsTaskbarSettings,
    pub effective: EffectiveSettings,
    pub icon_cache: IconCache,
    pub tray: Option<TrayManager>,
    pub(crate) docks: HashMap<isize, DockInstance>,
    usage_popover: Option<UsagePopover>,
    tray_popover: Option<TrayPopover>,
    start_menu: Option<StartMenuPopup>,
    unified_center: Option<UnifiedCenterPopup>,
    media_card: Option<MediaCardPopup>,
    window_preview: Option<WindowPreviewPopup>,
    visualizers: HashMap<isize, VisualizerOverlay>,
    viz_audio_monitors_cache: Vec<isize>,
    viz_audio_cache_at: Option<Instant>,
    viz_audio_cached_pids: Vec<u32>,
    volume_hud: Option<VolumeHudPopup>,
    context_menu: Option<ContextMenuPopup>,
    start_apps: Arc<Mutex<Vec<StartAppEntry>>>,
    start_apps_indexed_at: Instant,
    system_status: Arc<Mutex<SystemControlStatus>>,
    brightness: BrightnessController,
    bt_state: Arc<Mutex<BluetoothListState>>,
    wifi_state: Arc<Mutex<WifiListState>>,
    viz_state: Arc<Mutex<SpectrumState>>,
    viz_enabled: Arc<AtomicBool>,
    auto_update_enabled: Arc<AtomicBool>,
    viz_timer_running: bool,
    unified_anim_running: bool,
    pub kb_hook: Option<HHOOK>,
    pub event_hooks: Vec<HWINEVENTHOOK>,
    pub anim_running: bool,
    pub last_anim_tick: Instant,
    pub self_save_until: Option<Instant>,
    pub menu_open: bool,
    pub media_state: Arc<Mutex<MediaState>>,
    pub usage_state: Arc<Mutex<Vec<ToolUsage>>>,
    pub usage_budgets: Arc<Mutex<UsageBudgetsConfig>>,
    pub notif_state: Arc<Mutex<NotificationState>>,
}

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn init_and_create_controller() -> Result<HWND, String> {
    let d2d = D2DContext::new()?;
    let config = Config::load_or_create();
    let win_settings = WindowsTaskbarSettings::read_from_registry();
    let effective = EffectiveSettings::resolve(&config, &win_settings);

    let media_state = Arc::new(Mutex::new(MediaState::default()));
    let usage_state = Arc::new(Mutex::new(Vec::new()));
    let usage_budgets = Arc::new(Mutex::new(config.usage_budgets.clone()));
    let notif_state = Arc::new(Mutex::new(NotificationState::default()));
    let start_apps = Arc::new(Mutex::new(Vec::new()));
    let system_status = Arc::new(Mutex::new(SystemControlStatus::default()));
    let brightness = BrightnessController::new();
    let bt_state = Arc::new(Mutex::new(BluetoothListState::default()));
    let wifi_state = Arc::new(Mutex::new(WifiListState::default()));
    let viz_state = Arc::new(Mutex::new(SpectrumState::default()));
    let viz_enabled = Arc::new(AtomicBool::new(
        config.enabled && config.layout.show_visualizer,
    ));
    let auto_update_enabled = Arc::new(AtomicBool::new(config.auto_update));
    WIN_KEY_REPLACE_ENABLED.store(
        config.enabled && config.start_menu.replace_win_key,
        Ordering::Relaxed,
    );

    let start_apps_bg = start_apps.clone();
    std::thread::spawn(move || {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
            );
        }
        let indexed = index_start_menu_apps();
        if let Ok(mut g) = start_apps_bg.lock() {
            *g = indexed;
        }
        unsafe {
            windows::Win32::System::Com::CoUninitialize();
        }
        post_to_controller(WM_APP_TRIM_RAM);
    });
    refresh_system_status_async(system_status.clone());
    brightness.refresh_async();

    unsafe {
        let hinstance = GetModuleHandleW(None).map_err(|e| format!("GetModuleHandleW: {e}"))?;
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();

        for (name, proc) in [
            (
                w!("RicelandControllerClass"),
                controller_wndproc
                    as unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT,
            ),
            (w!("RicelandDockWindowClass"), dock_wndproc),
            (w!("RicelandUsagePopoverClass"), popover_wndproc),
            (w!("RicelandTrayPopoverClass"), tray_popover_wndproc),
            (w!("RicelandStartMenuClass"), start_menu_wndproc),
            (w!("RicelandUnifiedCenterClass"), unified_center_wndproc),
            (w!("RicelandMediaCardClass"), media_card_wndproc),
            (w!("RicelandWindowPreviewClass"), window_preview_wndproc),
            (w!("RicelandVisualizerClass"), popover_wndproc),
            (w!("RicelandVolumeHudClass"), volume_hud_wndproc),
            (w!("RicelandContextMenuClass"), context_menu_wndproc),
        ] {
            let cls = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(proc),
                hInstance: hinstance.into(),
                hCursor: arrow,
                lpszClassName: name,
                ..Default::default()
            };
            RegisterClassExW(&cls);
        }

        let controller_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            w!("RicelandControllerClass"),
            w!("RicelandController"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        )
        .map_err(|e| format!("CreateWindowExW controller failed: {e}"))?;

        set_controller_hwnd(controller_hwnd);

        let usage_popover = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandUsagePopoverClass"),
            w!("RicelandUsagePopover"),
            WS_POPUP,
            0,
            0,
            380,
            146,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| UsagePopover {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            last_w_px: 0,
            last_h_px: 0,
        });

        let tray_popover = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandTrayPopoverClass"),
            w!("RicelandTrayPopover"),
            WS_POPUP,
            0,
            0,
            190,
            140,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| TrayPopover {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            items: Vec::new(),
            hover_index: None,
            tracking_mouse: false,
            scale: 1.0,
            w_dip: 190.0,
            h_dip: 140.0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let start_menu = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("RicelandStartMenuClass"),
            w!("Riceland Start"),
            WS_POPUP,
            0,
            0,
            440,
            416,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| StartMenuPopup {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            query: String::new(),
            scroll_offset: 0,
            selected_index: 0,
            hover_power: None,
            confirm_power: None,
            last_deactivated: None,
            scale: 1.0,
        });

        let init_bt = BluetoothListState::default();
        let init_wifi = WifiListState::default();
        let init_brightness = BrightnessState::default();
        let init_unified_layout = compute_unified_layout(
            &config,
            &config.control_center.layout,
            &[],
            &init_brightness,
            &init_bt,
            &init_wifi,
            ControlsSubView::Main,
            0,
            &[],
            0,
            false,
            0,
            &[],
            0,
            984.0,
            620.0,
        );
        let unified_center = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("RicelandUnifiedCenterClass"),
            w!("Riceland Control & Notifications"),
            WS_POPUP,
            0,
            0,
            init_unified_layout.width_dip.round() as i32,
            init_unified_layout.height_dip.round() as i32,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| {
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
            UnifiedCenterPopup {
                hwnd,
                surface: None,
                visible: false,
                owner_dock_key: None,
                active_menu_id: "clock".into(),
                focus_dismiss: false,
                last_deactivated: None,
                audio: AudioState::default(),
                audio_devices: Vec::new(),
                subview: ControlsSubView::Main,
                subview_scroll: 0,
                hover_subview_key: None,
                dragging_volume: false,
                dragging_brightness: None,
                hover_tile: None,
                pending_tiles: HashMap::new(),
                pressed_tile: None,
                layout: init_unified_layout,
                scroll_offset: 0,
                month_offset: 0,
                apps_query: String::new(),
                apps_scroll: 0,
                apps_selected: None,
                apps_hover_power: None,
                apps_confirm_power: None,
                tray_items: Vec::new(),
                tray_hover: None,
                tray_scroll: 0,
                hover_media_btn: None,
                tracking_mouse: false,
                open_progress: 1.0,
                target_x_px: 0,
                target_y_px: 0,
                scale: 1.0,
                last_w_px: 0,
                last_h_px: 0,
            }
        });

        let media_card = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandMediaCardClass"),
            w!("Riceland Media"),
            WS_POPUP,
            0,
            0,
            316,
            178,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| MediaCardPopup {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            dragging_seek: false,
            hover: MediaCardHover::None,
            scale: 1.0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let window_preview = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandWindowPreviewClass"),
            w!("Riceland Window Preview"),
            WS_POPUP,
            0,
            0,
            224,
            168,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| WindowPreviewPopup {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            item_key: String::new(),
            windows: Vec::new(),
            hover: PreviewHit::None,
            tracking_mouse: false,
            pending_target: None,
            hide_deadline: None,
            scale: 1.0,
            w_dip: 224.0,
            h_dip: 168.0,
            last_anchor_x: 0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let volume_hud = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandVolumeHudClass"),
            w!("Riceland Volume"),
            WS_POPUP,
            0,
            0,
            228,
            38,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| VolumeHudPopup {
            hwnd,
            surface: None,
            visible: false,
            owner_dock_key: None,
            target_level: 0.5,
            display_level: 0.5,
            muted: false,
            opacity: 0.0,
            hide_deadline: None,
            x_px: 0,
            y_px: 0,
            w_px: 228,
            h_px: 38,
            dpi: 96,
            scale: 1.0,
        });

        let context_menu = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            w!("RicelandContextMenuClass"),
            w!("Riceland Menu"),
            WS_POPUP,
            0,
            0,
            244,
            200,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| ContextMenuPopup {
            hwnd,
            surface: None,
            visible: false,
            entries: Vec::new(),
            hover_index: None,
            tracking_mouse: false,
            target: None,
            x_px: 0,
            y_px: 0,
            w_px: 244,
            h_px: 200,
            dpi: 96,
            scale: 1.0,
        });

        let tray = TrayManager::new(controller_hwnd);

        let mut hooks = Vec::new();
        for &(min_ev, max_ev) in &[
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
        ] {
            let h = SetWinEventHook(
                min_ev,
                max_ev,
                None,
                Some(win_event_callback),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            if !h.is_invalid() {
                hooks.push(h);
            }
        }

        let kb_hook =
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_keyboard_proc), hinstance, 0).ok();

        let state = AppState {
            controller_hwnd,
            d2d,
            config,
            win_settings,
            effective,
            icon_cache: IconCache::new(),
            tray: Some(tray),
            docks: HashMap::new(),
            usage_popover,
            tray_popover,
            start_menu,
            unified_center,
            media_card,
            window_preview,
            visualizers: HashMap::new(),
            viz_audio_monitors_cache: Vec::new(),
            viz_audio_cache_at: None,
            viz_audio_cached_pids: Vec::new(),
            volume_hud,
            context_menu,
            start_apps,
            start_apps_indexed_at: Instant::now(),
            system_status,
            brightness,
            bt_state,
            wifi_state,
            viz_state: viz_state.clone(),
            viz_enabled: viz_enabled.clone(),
            auto_update_enabled: auto_update_enabled.clone(),
            viz_timer_running: false,
            unified_anim_running: false,
            kb_hook,
            event_hooks: hooks,
            anim_running: false,
            last_anim_tick: Instant::now(),
            self_save_until: None,
            menu_open: false,
            media_state: media_state.clone(),
            usage_state: usage_state.clone(),
            usage_budgets: usage_budgets.clone(),
            notif_state: notif_state.clone(),
        };

        APP_STATE.with(|s| *s.borrow_mut() = Some(state));

        start_media_poller(media_state);
        start_usage_poller(usage_state, usage_budgets);
        start_notification_poller(notif_state);
        start_visualizer_thread(viz_state, viz_enabled);
        start_auto_updater(auto_update_enabled);

        let _ = RegisterHotKey(
            controller_hwnd,
            HOTKEY_TOGGLE_DOCK,
            MOD_CONTROL | MOD_ALT | MOD_SHIFT,
            b'R' as u32,
        );
        let _ = RegisterHotKey(
            controller_hwnd,
            HOTKEY_START_MENU,
            MOD_CONTROL | MOD_ALT,
            VK_SPACE.0 as u32,
        );

        let _ = SetTimer(controller_hwnd, TIMER_CLOCK, 15_000, None);
        let _ = SetTimer(controller_hwnd, TIMER_HOVER_EXPAND, 16, None);
        let _ = SetTimer(controller_hwnd, TIMER_TASKBAR_GUARD, 600, None);

        APP_STATE.with(|s| {
            if let Ok(mut b) = s.try_borrow_mut() {
                if let Some(st) = b.as_mut() {
                    st.sync_taskbar_and_docks(true);
                }
            }
        });

        Ok(controller_hwnd)
    }
}

unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && WIN_KEY_REPLACE_ENABLED.load(Ordering::Relaxed) {
        let kb = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        if (kb.flags.0 & LLKHF_INJECTED.0) == 0 {
            let msg = wparam.0 as u32;
            let vk = kb.vkCode as u16;
            let is_win = vk == VK_LWIN.0 || vk == VK_RWIN.0;
            match msg {
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    if is_win {
                        if !WIN_KEY_DOWN.swap(true, Ordering::SeqCst) {
                            WIN_KEY_USED_COMBO.store(false, Ordering::SeqCst);
                        }
                    } else if WIN_KEY_DOWN.load(Ordering::SeqCst) {
                        WIN_KEY_USED_COMBO.store(true, Ordering::SeqCst);
                    }
                }
                WM_KEYUP | WM_SYSKEYUP
                    if is_win
                        && WIN_KEY_DOWN.swap(false, Ordering::SeqCst)
                        && !WIN_KEY_USED_COMBO.load(Ordering::SeqCst) =>
                {
                    let mask_vk = VIRTUAL_KEY(0xE8);
                    let inputs = [
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: mask_vk,
                                    ..Default::default()
                                },
                            },
                        },
                        INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: mask_vk,
                                    dwFlags: KEYEVENTF_KEYUP,
                                    ..Default::default()
                                },
                            },
                        },
                    ];
                    let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
                    post_to_controller(WM_APP_TOGGLE_START_MENU);
                }
                _ => {}
            }
        }
    }
    CallNextHookEx(HHOOK::default(), code, wparam, lparam)
}

unsafe extern "system" fn win_event_callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object != 0 || id_child != 0 || hwnd.0.is_null() {
        return;
    }
    if event == EVENT_OBJECT_SHOW
        && HIDE_NATIVE_TASKBAR_ACTIVE.load(Ordering::Relaxed)
        && is_native_taskbar_hwnd(hwnd)
    {
        hide_single_taskbar_hwnd(hwnd);
        return;
    }
    if event == EVENT_OBJECT_LOCATIONCHANGE {
        if hwnd != GetForegroundWindow() {
            return;
        }
    } else if (event == EVENT_OBJECT_NAMECHANGE || event == EVENT_OBJECT_SHOW)
        && !IsWindowVisible(hwnd).as_bool()
    {
        return;
    }
    post_to_controller(WM_APP_WIN_EVENT);
}

impl AppState {
    fn current_media(&self) -> MediaState {
        self.media_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn current_usage(&self) -> Vec<ToolUsage> {
        self.usage_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn current_notifs(&self) -> NotificationState {
        self.notif_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn current_system_status(&self) -> SystemControlStatus {
        self.system_status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn current_bt(&self) -> BluetoothListState {
        self.bt_state.lock().map(|g| g.clone()).unwrap_or_default()
    }

    fn current_wifi(&self) -> WifiListState {
        self.wifi_state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    fn layout_for_menu_id(&self, menu_id: &str) -> ControlCenterLayoutConfig {
        if menu_id == "start" {
            self.config.start_menu.layout.clone()
        } else if menu_id == "clock" {
            self.config.control_center.layout.clone()
        } else {
            self.config
                .dock_menus
                .iter()
                .find(|m| m.id == menu_id)
                .map(|m| m.layout.clone())
                .unwrap_or_else(ControlCenterLayoutConfig::default)
        }
    }

    fn active_panel_for(&self, dock_key: isize) -> ActivePanel {
        if self
            .start_menu
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
        {
            ActivePanel::Start
        } else if self
            .media_card
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
        {
            ActivePanel::Media
        } else if self
            .usage_popover
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
        {
            ActivePanel::Usage
        } else if self
            .tray_popover
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
        {
            ActivePanel::Tray
        } else if let Some(uc) = self
            .unified_center
            .as_ref()
            .filter(|p| p.visible && p.owner_dock_key == Some(dock_key))
        {
            if uc.active_menu_id == "start" {
                ActivePanel::Start
            } else if uc.active_menu_id == "clock" {
                ActivePanel::UnifiedCenter
            } else if let Some(idx) = self
                .config
                .dock_menus
                .iter()
                .position(|m| m.id == uc.active_menu_id)
            {
                ActivePanel::CustomMenu(idx)
            } else {
                ActivePanel::UnifiedCenter
            }
        } else {
            ActivePanel::None
        }
    }

    fn any_popover_visible(&self) -> bool {
        self.usage_popover
            .as_ref()
            .map(|p| p.visible)
            .unwrap_or(false)
            || self
                .tray_popover
                .as_ref()
                .map(|p| p.visible)
                .unwrap_or(false)
            || self.start_menu.as_ref().map(|p| p.visible).unwrap_or(false)
            || self
                .unified_center
                .as_ref()
                .map(|p| p.visible)
                .unwrap_or(false)
            || self.media_card.as_ref().map(|p| p.visible).unwrap_or(false)
    }

    fn is_tray_open_for(&self, dock_key: isize) -> bool {
        self.tray_popover
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
    }

    fn hide_all_popovers(&mut self) {
        self.hide_context_menu(false);
        self.hide_window_preview();
        self.hide_usage_popover();
        self.hide_tray_popover();
        self.hide_start_menu();
        self.hide_unified_center();
        self.hide_media_card();
    }

    fn hide_context_menu(&mut self, restore_start_focus: bool) {
        let mut was_visible = false;
        if let Some(cm) = self.context_menu.as_mut() {
            was_visible = cm.visible;
            cm.visible = false;
            cm.entries.clear();
            cm.hover_index = None;
            cm.tracking_mouse = false;
            cm.target = None;
            cm.surface = None;
            if was_visible {
                unsafe {
                    let _ = ShowWindow(cm.hwnd, SW_HIDE);
                }
            }
        }
        if restore_start_focus {
            if let Some(sm) = self.start_menu.as_ref() {
                if sm.visible {
                    focus_popup_window(sm.hwnd);
                }
            }
            if let Some(uc) = self.unified_center.as_ref() {
                if uc.visible && uc.focus_dismiss {
                    focus_popup_window(uc.hwnd);
                }
            }
        }
        if was_visible {
            self.menu_open = false;
        }
    }

    fn show_context_menu(
        &mut self,
        entries: Vec<ContextMenuEntry>,
        target: ContextMenuTarget,
        anchor: POINT,
        mon: MonitorInfo,
        open_above: bool,
    ) {
        self.hide_window_preview();
        self.hide_visualizer();
        self.menu_open = true;

        let scale = mon.scale;
        let (w_dip, h_dip) = ContextMenuSurface::compute_size_dip(&entries);
        let w_px = (w_dip * scale).round() as i32;
        let h_px = (h_dip * scale).round() as i32;

        let mut x_px = anchor.x;
        if x_px + w_px > mon.rect.right - 8 {
            x_px = anchor.x - w_px;
        }
        x_px = x_px.clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );

        let mut y_px = if open_above {
            anchor.y - h_px - (6.0 * scale).round() as i32
        } else {
            anchor.y + (4.0 * scale).round() as i32
        };
        if y_px + h_px > mon.rect.bottom - 8 {
            y_px = anchor.y - h_px - (6.0 * scale).round() as i32;
        }
        y_px = y_px.clamp(
            mon.rect.top + 8,
            (mon.rect.bottom - h_px - 8).max(mon.rect.top),
        );

        if let Some(cm) = self.context_menu.as_mut() {
            cm.entries = entries;
            cm.hover_index = None;
            cm.tracking_mouse = false;
            cm.target = Some(target);
            cm.x_px = x_px;
            cm.y_px = y_px;
            cm.w_px = w_px;
            cm.h_px = h_px;
            cm.dpi = mon.dpi;
            cm.scale = scale;
            cm.visible = true;
            if cm.surface.is_none() {
                cm.surface = ContextMenuSurface::new(&self.d2d, mon.dpi).ok();
            }
            unsafe {
                let _ = SetWindowPos(
                    cm.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_SHOWWINDOW,
                );
            }
            focus_popup_window(cm.hwnd);
        }
        self.redraw_context_menu();
    }

    fn redraw_context_menu(&mut self) {
        if let Some(cm) = self.context_menu.as_mut() {
            if !cm.visible {
                return;
            }
            if cm.surface.is_none() {
                cm.surface = ContextMenuSurface::new(&self.d2d, cm.dpi).ok();
            }
            if let Some(surf) = cm.surface.as_mut() {
                let _ = surf.render_layered(
                    cm.hwnd,
                    cm.x_px,
                    cm.y_px,
                    cm.w_px,
                    cm.h_px,
                    cm.dpi,
                    &cm.entries,
                    cm.hover_index,
                    &self.d2d,
                    &self.config,
                );
            }
        }
    }

    fn hide_window_preview(&mut self) {
        if let Some(wp) = self.window_preview.as_mut() {
            wp.hide_deadline = None;
            wp.pending_target = None;
            if wp.visible {
                wp.visible = false;
                wp.item_key.clear();
                wp.windows.clear();
                wp.hover = PreviewHit::None;
                wp.tracking_mouse = false;
                wp.owner_dock_key = None;
                if let Some(surf) = wp.surface.as_mut() {
                    surf.clear_thumbnails();
                }
                wp.surface = None;
                unsafe {
                    let _ = ShowWindow(wp.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn update_window_preview(&mut self, dock_key: isize) {
        let vol_open = self.volume_hud.as_ref().is_some_and(|v| v.visible);
        if self.any_popover_visible() || self.menu_open || vol_open {
            self.hide_window_preview();
            return;
        }
        let target: Option<(MonitorInfo, i32, i32, String, Vec<TrackedWindow>)> =
            self.docks.get(&dock_key).and_then(|dock| {
                if !dock.is_expanded || dock.expand_progress < 0.92 {
                    return None;
                }
                let idx = dock.hover_index?;
                let slot = dock.layout.slots.get(idx)?;
                let item = dock.items.get(idx)?;
                if item.windows.is_empty() {
                    return None;
                }
                let scale = dock.monitor.scale;
                let cx = dock.last_x_px
                    + (((slot.rect.left + slot.rect.right) * 0.5) * scale).round() as i32;
                Some((
                    dock.monitor.clone(),
                    cx,
                    dock.last_y_px,
                    item.key.clone(),
                    item.windows.clone(),
                ))
            });

        let Some((mon, anchor_x_px, dock_y_px, item_key, windows)) = target else {
            if let Some(wp) = self.window_preview.as_mut() {
                wp.pending_target = None;
                if wp.visible && wp.hide_deadline.is_none() {
                    wp.hide_deadline = Some(Instant::now() + Duration::from_millis(220));
                }
            }
            return;
        };

        if let Some(wp) = self.window_preview.as_mut() {
            if !wp.visible {
                let now = Instant::now();
                let ready = match &wp.pending_target {
                    Some((p_dock, p_key, show_at)) if *p_dock == dock_key && p_key == &item_key => {
                        now >= *show_at
                    }
                    _ => {
                        wp.pending_target = Some((
                            dock_key,
                            item_key.clone(),
                            now + Duration::from_millis(PREVIEW_HOVER_DELAY_MS),
                        ));
                        false
                    }
                };
                if !ready {
                    return;
                }
            }
            wp.pending_target = None;
        }

        let scale = mon.scale;
        let (w_dip, h_dip) = WindowPreviewSurface::compute_size_dip(windows.len());
        let w_px = (w_dip * scale).round() as i32;
        let h_px = (h_dip * scale).round() as i32;
        let x_px = (anchor_x_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (8.0 * scale).round() as i32;
        let y_px = (dock_y_px - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(wp) = self.window_preview.as_mut() {
            wp.hide_deadline = None;
            let same_windows = wp.visible
                && wp.item_key == item_key
                && wp.windows.len() == windows.len()
                && wp
                    .windows
                    .iter()
                    .zip(windows.iter())
                    .all(|(a, b)| a.hwnd == b.hwnd && a.title == b.title)
                && (wp.last_anchor_x - anchor_x_px).abs() <= 2;
            if same_windows {
                return;
            }
            let size_changed = w_px != wp.last_w_px || h_px != wp.last_h_px;
            wp.owner_dock_key = Some(dock_key);
            wp.item_key = item_key;
            wp.windows = windows;
            wp.hover = PreviewHit::None;
            wp.scale = scale;
            wp.w_dip = w_dip;
            wp.h_dip = h_dip;
            wp.last_anchor_x = anchor_x_px;
            unsafe {
                let _ = SetWindowPos(
                    wp.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if size_changed || !wp.visible {
                wp.last_w_px = w_px;
                wp.last_h_px = h_px;
                apply_window_backdrop(wp.hwnd, w_px, h_px, (10.0 * scale).round() as i32);
                if let Some(surf) = wp.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    wp.surface = WindowPreviewSurface::new(
                        &self.d2d,
                        wp.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            wp.visible = true;
            if let Some(surf) = wp.surface.as_mut() {
                surf.render(&self.d2d, &self.config, &wp.windows, wp.hover, w_dip, h_dip);
                surf.sync_thumbnails(wp.hwnd, &wp.windows, scale);
            }
        }
    }

    fn redraw_window_preview(&mut self) {
        if let Some(wp) = self.window_preview.as_mut() {
            if wp.visible {
                if let Some(surf) = wp.surface.as_mut() {
                    surf.render(
                        &self.d2d,
                        &self.config,
                        &wp.windows,
                        wp.hover,
                        wp.w_dip,
                        wp.h_dip,
                    );
                }
            }
        }
    }

    fn hide_media_card(&mut self) {
        let prev = self.media_card.as_mut().and_then(|mc| {
            if mc.visible {
                mc.visible = false;
                mc.dragging_seek = false;
                mc.hover = MediaCardHover::None;
                mc.surface = None;
                unsafe {
                    let _ = ShowWindow(mc.hwnd, SW_HIDE);
                }
                mc.owner_dock_key.take()
            } else {
                None
            }
        });
        unsafe {
            let _ = KillTimer(self.controller_hwnd, TIMER_MEDIA_TICK);
        }
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn toggle_media_card_for_dock(&mut self, dock_key: isize) {
        let already = self
            .media_card
            .as_ref()
            .map(|m| m.visible && m.owner_dock_key == Some(dock_key))
            .unwrap_or(false);
        self.hide_all_popovers();
        if already {
            return;
        }
        let anchor = match self.docks.get(&dock_key) {
            Some(d) => match d.layout.media.as_ref() {
                Some(m) => (
                    d.monitor.clone(),
                    d.last_x_px,
                    d.last_y_px,
                    (m.container.left + m.container.right) * 0.5,
                ),
                None => return,
            },
            None => return,
        };
        let (mon, dock_x_px, dock_y_px, icon_cx_dip) = anchor;
        let scale = mon.scale;
        let w_px = (MediaCardSurface::W_DIP * scale).round() as i32;
        let h_px = (MediaCardSurface::H_DIP * scale).round() as i32;
        let cx_px = dock_x_px + (icon_cx_dip * scale).round() as i32;
        let x_px = (cx_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (8.0 * scale).round() as i32;
        let y_px = (dock_y_px - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(mc) = self.media_card.as_mut() {
            let size_changed = w_px != mc.last_w_px || h_px != mc.last_h_px;
            mc.owner_dock_key = Some(dock_key);
            mc.scale = scale;
            mc.hover = MediaCardHover::None;
            unsafe {
                let _ = SetWindowPos(
                    mc.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let _ = SetTimer(self.controller_hwnd, TIMER_MEDIA_TICK, 500, None);
            }
            if size_changed || !mc.visible {
                mc.last_w_px = w_px;
                mc.last_h_px = h_px;
                apply_window_backdrop(mc.hwnd, w_px, h_px, (10.0 * scale).round() as i32);
                if let Some(surf) = mc.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    mc.surface = MediaCardSurface::new(
                        &self.d2d,
                        mc.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            mc.visible = true;
        }
        self.redraw_media_card();
        self.redraw_dock(dock_key);
    }

    fn redraw_media_card(&mut self) {
        let media = self.current_media();
        if let Some(mc) = self.media_card.as_mut() {
            if mc.visible {
                if let Some(surf) = mc.surface.as_mut() {
                    surf.render(&self.d2d, &self.config, &media, mc.hover);
                }
            }
        }
    }

    fn hide_volume_hud(&mut self) {
        if let Some(vh) = self.volume_hud.as_mut() {
            vh.hide_deadline = None;
            vh.opacity = 0.0;
            vh.owner_dock_key = None;
            vh.surface = None;
            if vh.visible {
                vh.visible = false;
                unsafe {
                    let _ = ShowWindow(vh.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn show_volume_hud(&mut self, dock_key: isize, audio: AudioState) {
        let Some(dock) = self.docks.get(&dock_key) else {
            return;
        };
        let mon = dock.monitor.clone();
        let scale = mon.scale;
        let w_px = (VolumeHudSurface::W_DIP * scale).round() as i32;
        let h_px = (VolumeHudSurface::H_DIP * scale).round() as i32;
        let dock_cx_px = dock.last_x_px + dock.last_w_px / 2;
        let x_px = (dock_cx_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (10.0 * scale).round() as i32;
        let y_px = (dock.last_y_px - h_px - gap_px).max(mon.rect.top + 8);

        self.hide_visualizer();
        self.hide_window_preview();

        if let Some(vh) = self.volume_hud.as_mut() {
            if !vh.visible {
                vh.display_level = audio.volume;
                vh.opacity = 0.08;
                unsafe {
                    let _ = SetWindowPos(
                        vh.hwnd,
                        HWND_TOPMOST,
                        x_px,
                        y_px,
                        w_px,
                        h_px,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW,
                    );
                }
            }
            vh.owner_dock_key = Some(dock_key);
            vh.target_level = audio.volume;
            vh.muted = audio.muted;
            vh.x_px = x_px;
            vh.y_px = y_px;
            vh.w_px = w_px;
            vh.h_px = h_px;
            vh.dpi = mon.dpi;
            vh.scale = scale;
            vh.visible = true;
            vh.hide_deadline = Some(Instant::now() + Duration::from_millis(1400));
            if vh.surface.is_none() {
                vh.surface = VolumeHudSurface::new(&self.d2d, mon.dpi).ok();
            }
            if let Some(surf) = vh.surface.as_mut() {
                let _ = surf.render_layered(
                    vh.hwnd,
                    vh.x_px,
                    vh.y_px,
                    vh.w_px,
                    vh.h_px,
                    vh.dpi,
                    vh.opacity,
                    vh.display_level,
                    vh.muted,
                    &self.d2d,
                    &self.config,
                );
            }
        }
        self.ensure_anim_timer();
    }

    fn hide_usage_popover(&mut self) {
        let prev = self.usage_popover.as_mut().and_then(|pop| {
            if pop.visible {
                pop.visible = false;
                pop.surface = None;
                unsafe {
                    let _ = ShowWindow(pop.hwnd, SW_HIDE);
                }
                pop.owner_dock_key.take()
            } else {
                None
            }
        });
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn hide_tray_popover(&mut self) {
        let prev = self.tray_popover.as_mut().and_then(|p| {
            if p.visible {
                p.visible = false;
                p.hover_index = None;
                p.surface = None;
                unsafe {
                    let _ = ShowWindow(p.hwnd, SW_HIDE);
                }
                p.owner_dock_key.take()
            } else {
                None
            }
        });
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn hide_start_menu(&mut self) {
        let prev = self.start_menu.as_mut().and_then(|sm| {
            if sm.visible {
                sm.visible = false;
                sm.query.clear();
                sm.scroll_offset = 0;
                sm.selected_index = 0;
                sm.confirm_power = None;
                sm.hover_power = None;
                sm.surface = None;
                unsafe {
                    let _ = ShowWindow(sm.hwnd, SW_HIDE);
                }
                sm.owner_dock_key.take()
            } else {
                None
            }
        });
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn hide_unified_center(&mut self) {
        let prev = self.unified_center.as_mut().and_then(|uc| {
            if uc.visible {
                uc.visible = false;
                uc.focus_dismiss = false;
                uc.dragging_volume = false;
                uc.hover_tile = None;
                uc.hover_subview_key = None;
                uc.subview = ControlsSubView::Main;
                uc.subview_scroll = 0;
                uc.pending_tiles.clear();
                uc.pressed_tile = None;
                uc.scroll_offset = 0;
                uc.month_offset = 0;
                uc.apps_query.clear();
                uc.apps_scroll = 0;
                uc.apps_selected = None;
                uc.apps_hover_power = None;
                uc.apps_confirm_power = None;
                uc.tray_hover = None;
                uc.tray_scroll = 0;
                uc.hover_media_btn = None;
                uc.tracking_mouse = false;
                uc.surface = None;
                unsafe {
                    let _ = ShowWindow(uc.hwnd, SW_HIDE);
                    if !self.media_card.as_ref().map(|m| m.visible).unwrap_or(false) {
                        let _ = KillTimer(self.controller_hwnd, TIMER_MEDIA_TICK);
                    }
                }
                uc.owner_dock_key.take()
            } else {
                None
            }
        });
        self.stop_unified_anim_timer();
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn ensure_unified_anim_timer(&mut self) {
        if !self.unified_anim_running {
            self.unified_anim_running = true;
            unsafe {
                let _ = SetTimer(self.controller_hwnd, TIMER_UNIFIED_ANIM, 30, None);
            }
        }
    }

    fn stop_unified_anim_timer(&mut self) {
        if self.unified_anim_running {
            self.unified_anim_running = false;
            unsafe {
                let _ = KillTimer(self.controller_hwnd, TIMER_UNIFIED_ANIM);
            }
        }
    }

    fn tick_unified_animations(&mut self) {
        let now = Instant::now();
        let mut keep_running = false;
        let mut visible = false;
        if let Some(uc) = self.unified_center.as_mut() {
            visible = uc.visible;
            if visible {
                uc.pending_tiles
                    .retain(|_, started| now.duration_since(*started).as_secs_f32() < 4.5);
                if let Some((_, pt)) = &uc.pressed_tile {
                    if now.duration_since(*pt).as_secs_f32() >= 0.22 {
                        uc.pressed_tile = None;
                    }
                }
                keep_running = !uc.pending_tiles.is_empty() || uc.pressed_tile.is_some();
            }
        }
        if visible {
            self.redraw_unified_center();
        }
        if !visible || !keep_running {
            self.stop_unified_anim_timer();
        }
    }

    fn save_config_silently(&mut self) {
        self.self_save_until = Some(Instant::now() + Duration::from_millis(1200));
        let _ = self.config.save();
    }

    fn dock_key_for_cursor(&self) -> Option<isize> {
        let mut cursor = POINT::default();
        if unsafe { GetCursorPos(&mut cursor).is_ok() } {
            if let Some((&k, _)) = self.docks.iter().find(|(_, d)| {
                cursor.x >= d.monitor.rect.left
                    && cursor.x < d.monitor.rect.right
                    && cursor.y >= d.monitor.rect.top
                    && cursor.y < d.monitor.rect.bottom
            }) {
                return Some(k);
            }
        }
        self.primary_dock_key()
    }

    fn toggle_start_menu_for_dock(&mut self, dock_key: isize) {
        self.open_unified_menu(dock_key, "start");
    }

    fn toggle_custom_menu_for_dock(&mut self, dock_key: isize, menu_id: &str) {
        self.open_unified_menu(dock_key, menu_id);
    }

    fn open_unified_menu(&mut self, dock_key: isize, menu_id: &str) {
        let already = self
            .unified_center
            .as_ref()
            .map(|uc| {
                uc.visible && uc.owner_dock_key == Some(dock_key) && uc.active_menu_id == menu_id
            })
            .unwrap_or(false);
        let just_dismissed = self
            .unified_center
            .as_mut()
            .and_then(|uc| {
                if uc.active_menu_id == menu_id {
                    uc.last_deactivated.take()
                } else {
                    None
                }
            })
            .is_some_and(|t| t.elapsed() < Duration::from_millis(260));
        self.hide_all_popovers();
        if already || just_dismissed {
            return;
        }

        let layout_cfg = self.layout_for_menu_id(menu_id);
        if layout_cfg.enabled_blocks.is_empty() {
            return;
        }

        if menu_id == "start" {
            if let Some(dock) = self.docks.get_mut(&dock_key) {
                dock.is_expanded = true;
                dock.collapse_deadline = None;
            }
            self.ensure_anim_timer();
        }

        let has_controls = layout_cfg.enabled_blocks.contains(&PanelBlock::Controls);
        let has_apps = layout_cfg.enabled_blocks.contains(&PanelBlock::Apps);
        let has_tray = layout_cfg.enabled_blocks.contains(&PanelBlock::Tray);

        if has_apps && self.start_apps_indexed_at.elapsed() > Duration::from_secs(30) {
            self.start_apps_indexed_at = Instant::now();
            let start_apps_bg = self.start_apps.clone();
            std::thread::spawn(move || {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(
                        None,
                        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                    );
                }
                let indexed = index_start_menu_apps();
                if let Ok(mut g) = start_apps_bg.lock() {
                    *g = indexed;
                }
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
                post_to_controller(WM_APP_WIDGETS_UPDATED);
            });
        }

        let audio = if has_controls {
            read_audio_state()
        } else {
            AudioState::default()
        };
        let audio_devices = if has_controls {
            list_audio_output_devices()
        } else {
            Vec::new()
        };
        if has_controls {
            refresh_system_status_async(self.system_status.clone());
            self.brightness.refresh_async();
            refresh_bluetooth_async(self.bt_state.clone(), false);
            refresh_wifi_async(self.wifi_state.clone(), false);
        }
        let tray_items = if has_tray {
            collect_running_tray_apps()
        } else {
            Vec::new()
        };

        if let Some(uc) = self.unified_center.as_mut() {
            uc.owner_dock_key = Some(dock_key);
            uc.active_menu_id = menu_id.to_string();
            uc.focus_dismiss = has_apps;
            uc.audio = audio;
            uc.audio_devices = audio_devices;
            uc.subview = ControlsSubView::Main;
            uc.subview_scroll = 0;
            uc.hover_subview_key = None;
            uc.hover_tile = None;
            uc.scroll_offset = 0;
            uc.month_offset = 0;
            uc.apps_query.clear();
            uc.apps_scroll = 0;
            uc.apps_selected = None;
            uc.apps_hover_power = None;
            uc.apps_confirm_power = None;
            uc.tray_items = tray_items;
            uc.tray_hover = None;
            uc.tray_scroll = 0;
            uc.hover_media_btn = None;
            uc.tracking_mouse = false;
            uc.open_progress = if self.config.layout.animations {
                0.0
            } else {
                1.0
            };
        }
        if layout_cfg.enabled_blocks.contains(&PanelBlock::Media) {
            unsafe {
                let _ = SetTimer(self.controller_hwnd, TIMER_MEDIA_TICK, 500, None);
            }
        }
        self.position_and_resize_unified_center(dock_key);
        self.redraw_unified_center();
        if has_apps {
            if let Some(uc) = self.unified_center.as_ref() {
                focus_popup_window(uc.hwnd);
            }
        }
        if self.config.layout.animations {
            self.last_anim_tick = Instant::now();
            self.ensure_anim_timer();
        }
        self.redraw_dock(dock_key);
    }

    fn redraw_start_menu(&mut self) {
        let apps = self
            .start_apps
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if self.start_apps_indexed_at.elapsed() > Duration::from_secs(30) {
            self.start_apps_indexed_at = Instant::now();
            let start_apps_bg = self.start_apps.clone();
            std::thread::spawn(move || {
                unsafe {
                    let _ = windows::Win32::System::Com::CoInitializeEx(
                        None,
                        windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
                    );
                }
                let indexed = index_start_menu_apps();
                if let Ok(mut g) = start_apps_bg.lock() {
                    *g = indexed;
                }
                unsafe {
                    windows::Win32::System::Com::CoUninitialize();
                }
            });
        }

        if let Some(sm) = self.start_menu.as_mut() {
            if !sm.visible {
                return;
            }
            let is_search = !sm.query.trim().is_empty();
            let filtered = filter_start_apps(&apps, &sm.query, &self.config.start_menu.pinned_apps);
            if !filtered.is_empty() && sm.selected_index >= filtered.len() {
                sm.selected_index = filtered.len() - 1;
            }
            let vis = StartMenuSurface::compute_visible_layout(
                &filtered,
                &self.config.start_menu.pinned_apps,
                is_search,
                sm.scroll_offset,
            );
            let max_scroll = vis.total_rows.saturating_sub(vis.visible_rows);
            if sm.scroll_offset > max_scroll {
                sm.scroll_offset = max_scroll;
            }
            if let Some(surf) = sm.surface.as_mut() {
                surf.render(
                    &self.d2d,
                    &self.config,
                    &sm.query,
                    &filtered,
                    sm.scroll_offset,
                    sm.selected_index,
                    sm.hover_power,
                    sm.confirm_power,
                    &mut self.icon_cache,
                );
            }
        }
    }

    fn position_and_resize_unified_center(&mut self, dock_key: isize) {
        let Some(dock) = self.docks.get(&dock_key) else {
            return;
        };
        let mon = dock.monitor.clone();
        let scale = mon.scale;
        let dock_x_px = dock.last_x_px;
        let dock_y_px = dock.last_y_px;
        let active_menu_id = self
            .unified_center
            .as_ref()
            .map(|uc| uc.active_menu_id.clone())
            .unwrap_or_else(|| "clock".into());

        let center_x_px = if active_menu_id == "start" {
            mon.rect.left + mon.width() / 2
        } else if active_menu_id == "clock" {
            let anchor_cx_dip = dock
                .layout
                .clock_rect
                .map(|cr| (cr.left + cr.right) * 0.5)
                .unwrap_or(dock.layout.width_dip * 0.5);
            dock_x_px + (anchor_cx_dip * scale).round() as i32
        } else if let Some((_, _, cr)) = dock
            .layout
            .custom_menu_rects
            .iter()
            .find(|(id, _, _)| id == &active_menu_id)
        {
            let anchor_cx_dip = (cr.left + cr.right) * 0.5;
            dock_x_px + (anchor_cx_dip * scale).round() as i32
        } else {
            mon.rect.left + mon.width() / 2
        };

        let anchor_y = if active_menu_id == "start" {
            let margin_px = (self.config.layout.margin_bottom as f32 * scale).round() as i32;
            let dock_h_px = (self.config.layout.height.max(36) as f32 * scale).round() as i32;
            mon.rect.bottom - margin_px - dock_h_px
        } else {
            dock_y_px
        };

        let layout_cfg = self.layout_for_menu_id(&active_menu_id);
        let brightness = self
            .brightness
            .state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let bt = self.current_bt();
        let wifi = self.current_wifi();
        let all_apps = self
            .start_apps
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();

        if let Some(uc) = self.unified_center.as_mut() {
            let apps_is_search = !uc.apps_query.trim().is_empty();
            let apps_filtered = filter_start_apps(
                &all_apps,
                &uc.apps_query,
                &self.config.start_menu.pinned_apps,
            );
            let apps_pinned_count = if !apps_is_search {
                apps_filtered
                    .iter()
                    .filter(|a| {
                        self.config.start_menu.pinned_apps.iter().any(|p| {
                            p.eq_ignore_ascii_case(&a.lnk_path) || p.eq_ignore_ascii_case(&a.name)
                        })
                    })
                    .count()
            } else {
                0
            };
            let max_w_dip = ((mon.width() as f32 / scale) - 24.0).max(320.0);
            let max_h_dip = (((anchor_y - mon.rect.top) as f32 / scale) - 24.0).clamp(280.0, 660.0);
            let layout = compute_unified_layout(
                &self.config,
                &layout_cfg,
                &uc.audio_devices,
                &brightness,
                &bt,
                &wifi,
                uc.subview,
                uc.subview_scroll,
                &apps_filtered,
                apps_pinned_count,
                apps_is_search,
                uc.apps_scroll,
                &uc.tray_items,
                uc.tray_scroll,
                max_w_dip,
                max_h_dip,
            );
            let w_px = (layout.width_dip * scale).round() as i32;
            let h_px = (layout.height_dip * scale).round() as i32;
            let x_px = (center_x_px - w_px / 2).clamp(
                mon.rect.left + 8,
                (mon.rect.right - w_px - 8).max(mon.rect.left),
            );
            let gap_px = (8.0 * scale).round() as i32;
            let y_px = (anchor_y - h_px - gap_px).max(mon.rect.top + 8);
            let size_changed = w_px != uc.last_w_px || h_px != uc.last_h_px;
            let should_focus = layout.apps_rect.is_some() && !uc.visible;
            uc.layout = layout;
            uc.scale = scale;
            uc.target_x_px = x_px;
            uc.target_y_px = y_px;
            if !self.config.layout.animations {
                uc.open_progress = 1.0;
            }
            let p = uc.open_progress.clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - p).powi(3);
            let draw_y = y_px + ((1.0 - eased) * 20.0 * scale).round() as i32;
            let raw_alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
            let alpha = if should_focus {
                raw_alpha.max(1)
            } else {
                raw_alpha
            };

            let flags = if should_focus {
                SWP_SHOWWINDOW
            } else {
                SWP_NOACTIVATE | SWP_SHOWWINDOW
            };
            unsafe {
                let _ = SetLayeredWindowAttributes(uc.hwnd, COLORREF(0), alpha, LWA_ALPHA);
                let _ = SetWindowPos(uc.hwnd, HWND_TOPMOST, x_px, draw_y, w_px, h_px, flags);
            }
            if should_focus {
                focus_popup_window(uc.hwnd);
            }
            if size_changed || !uc.visible {
                uc.last_w_px = w_px;
                uc.last_h_px = h_px;
                apply_window_backdrop(uc.hwnd, w_px, h_px, (11.0 * scale).round() as i32);
                if let Some(surf) = uc.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    uc.surface = UnifiedCenterSurface::new(
                        &self.d2d,
                        uc.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            uc.visible = true;
        }
    }

    fn toggle_unified_center_for_dock(&mut self, dock_key: isize) {
        self.open_unified_menu(dock_key, "clock");
    }

    fn show_power_menu(&mut self, owner_dock_key: Option<isize>) {
        let mon = owner_dock_key
            .and_then(|k| self.docks.get(&k).map(|d| d.monitor.clone()))
            .or_else(|| {
                self.primary_dock_key()
                    .and_then(|k| self.docks.get(&k).map(|d| d.monitor.clone()))
            })
            .or_else(|| enumerate_monitors().into_iter().next());
        let Some(mon) = mon else {
            return;
        };
        let entries = vec![
            ContextMenuEntry::Action(ContextMenuItem {
                id: POWER_CTX_LOCK,
                label: "Lock".into(),
                icon: ContextMenuIcon::Lock,
                checked: None,
                danger: false,
                shortcut: None,
            }),
            ContextMenuEntry::Action(ContextMenuItem {
                id: POWER_CTX_SLEEP,
                label: "Sleep".into(),
                icon: ContextMenuIcon::Sleep,
                checked: None,
                danger: false,
                shortcut: None,
            }),
            ContextMenuEntry::Separator,
            ContextMenuEntry::Action(ContextMenuItem {
                id: POWER_CTX_RESTART,
                label: "Restart".into(),
                icon: ContextMenuIcon::Refresh,
                checked: None,
                danger: false,
                shortcut: None,
            }),
            ContextMenuEntry::Action(ContextMenuItem {
                id: POWER_CTX_SHUTDOWN,
                label: "Shut down".into(),
                icon: ContextMenuIcon::Power,
                checked: None,
                danger: true,
                shortcut: None,
            }),
        ];
        let mut pt = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        self.show_context_menu(entries, ContextMenuTarget::PowerMenu, pt, mon, false);
    }

    fn redraw_unified_center(&mut self) {
        let status = self.current_system_status();
        let brightness = self
            .brightness
            .state
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let notifs = self.current_notifs();
        let bt = self.current_bt();
        let wifi = self.current_wifi();
        let usage = self.current_usage();
        let media = self.current_media();
        let all_apps = self
            .start_apps
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        let active_menu_id = self
            .unified_center
            .as_ref()
            .map(|uc| uc.active_menu_id.clone())
            .unwrap_or_else(|| "clock".into());
        let layout_cfg = self.layout_for_menu_id(&active_menu_id);
        let mon_bounds_dip = self
            .unified_center
            .as_ref()
            .and_then(|uc| uc.owner_dock_key)
            .and_then(|k| self.docks.get(&k))
            .map(|d| {
                let sc = d.monitor.scale;
                let mw = ((d.monitor.width() as f32 / sc) - 24.0).max(320.0);
                let dock_h = self.config.layout.height.max(36) as f32
                    + self.config.layout.margin_bottom as f32;
                let mh =
                    (((d.monitor.rect.bottom - d.monitor.rect.top) as f32 / sc) - dock_h - 32.0)
                        .clamp(280.0, 660.0);
                (mw, mh)
            })
            .unwrap_or((984.0, 620.0));
        let now = Instant::now();

        if let Some(uc) = self.unified_center.as_mut() {
            if uc.visible {
                let apps_is_search = !uc.apps_query.trim().is_empty();
                let apps_filtered = filter_start_apps(
                    &all_apps,
                    &uc.apps_query,
                    &self.config.start_menu.pinned_apps,
                );
                let apps_pinned_count = if !apps_is_search {
                    apps_filtered
                        .iter()
                        .filter(|a| {
                            self.config.start_menu.pinned_apps.iter().any(|p| {
                                p.eq_ignore_ascii_case(&a.lnk_path)
                                    || p.eq_ignore_ascii_case(&a.name)
                            })
                        })
                        .count()
                } else {
                    0
                };
                if let Some(sel) = uc.apps_selected {
                    if apps_filtered.is_empty() {
                        uc.apps_selected = None;
                    } else if sel >= apps_filtered.len() {
                        uc.apps_selected = Some(apps_filtered.len() - 1);
                    }
                }
                let subview_total = match uc.subview {
                    ControlsSubView::AudioOutputs => uc.audio_devices.len(),
                    ControlsSubView::Brightness => {
                        let n = brightness.monitors.len();
                        if n >= 2 {
                            n + 1
                        } else {
                            n
                        }
                    }
                    ControlsSubView::Bluetooth => bt.devices.len(),
                    ControlsSubView::Wifi => wifi.networks.len(),
                    ControlsSubView::Main => 0,
                };
                let max_sub_scroll = subview_total.saturating_sub(uc.layout.visible_subview_rows);
                if uc.subview_scroll > max_sub_scroll {
                    uc.subview_scroll = max_sub_scroll;
                }
                let max_scroll = notifs
                    .items
                    .len()
                    .saturating_sub(uc.layout.visible_notif_cards);
                if uc.scroll_offset > max_scroll {
                    uc.scroll_offset = max_scroll;
                }
                uc.layout = compute_unified_layout(
                    &self.config,
                    &layout_cfg,
                    &uc.audio_devices,
                    &brightness,
                    &bt,
                    &wifi,
                    uc.subview,
                    uc.subview_scroll,
                    &apps_filtered,
                    apps_pinned_count,
                    apps_is_search,
                    uc.apps_scroll,
                    &uc.tray_items,
                    uc.tray_scroll,
                    mon_bounds_dip.0,
                    mon_bounds_dip.1,
                );
                let max_apps_scroll = uc
                    .layout
                    .apps_total_rows
                    .saturating_sub(uc.layout.apps_visible_rows.max(1));
                let max_tray_scroll = uc
                    .layout
                    .tray_total_rows
                    .saturating_sub(uc.layout.tray_visible_rows.max(1));
                let mut need_recompute = false;
                if uc.apps_scroll > max_apps_scroll {
                    uc.apps_scroll = max_apps_scroll;
                    need_recompute = true;
                }
                if uc.tray_scroll > max_tray_scroll {
                    uc.tray_scroll = max_tray_scroll;
                    need_recompute = true;
                }
                if need_recompute {
                    uc.layout = compute_unified_layout(
                        &self.config,
                        &layout_cfg,
                        &uc.audio_devices,
                        &brightness,
                        &bt,
                        &wifi,
                        uc.subview,
                        uc.subview_scroll,
                        &apps_filtered,
                        apps_pinned_count,
                        apps_is_search,
                        uc.apps_scroll,
                        &uc.tray_items,
                        uc.tray_scroll,
                        mon_bounds_dip.0,
                        mon_bounds_dip.1,
                    );
                }
                let pending_secs: HashMap<String, f32> = uc
                    .pending_tiles
                    .iter()
                    .map(|(k, t)| (k.clone(), now.duration_since(*t).as_secs_f32()))
                    .collect();
                let pressed = uc
                    .pressed_tile
                    .as_ref()
                    .map(|(id, t)| (id.as_str(), now.duration_since(*t).as_secs_f32()));
                let input = UnifiedRenderInput {
                    audio: &uc.audio,
                    audio_total_count: uc.audio_devices.len(),
                    brightness: &brightness,
                    bt: &bt,
                    wifi: &wifi,
                    subview: uc.subview,
                    subview_scroll: uc.subview_scroll,
                    status: &status,
                    hover_tile: uc.hover_tile.as_deref(),
                    hover_subview_key: uc.hover_subview_key.as_deref(),
                    pending_tiles: &pending_secs,
                    pressed_tile: pressed,
                    notifs: &notifs,
                    notif_scroll: uc.scroll_offset,
                    month_offset: uc.month_offset,
                    apps_query: &uc.apps_query,
                    apps_filtered: &apps_filtered,
                    apps_selected: uc.apps_selected,
                    apps_hover_power: uc.apps_hover_power,
                    apps_confirm_power: uc.apps_confirm_power,
                    usage: &usage,
                    tray_items: &uc.tray_items,
                    tray_hover: uc.tray_hover,
                    tray_scroll: uc.tray_scroll,
                    media: &media,
                    hover_media_btn: uc.hover_media_btn,
                };
                if let Some(surf) = uc.surface.as_mut() {
                    surf.render(
                        &self.d2d,
                        &self.config,
                        &uc.layout,
                        &input,
                        &mut self.icon_cache,
                    );
                }
            }
        }
    }

    fn toggle_tray_popover_for_dock(&mut self, dock_key: isize) {
        let already = self.is_tray_open_for(dock_key);
        self.hide_all_popovers();
        if already {
            return;
        }

        let anchor = match self.docks.get(&dock_key) {
            Some(d) => match d.layout.tray_rect {
                Some(tr) => (
                    d.monitor.clone(),
                    d.last_x_px,
                    d.last_y_px,
                    (tr.left + tr.right) * 0.5,
                ),
                None => return,
            },
            None => return,
        };

        let items = collect_running_tray_apps();
        let (mon, dock_x_px, dock_y_px, chevron_center_dip) = anchor;
        let scale = mon.scale;
        let (w_dip, h_dip) = TrayPopoverSurface::compute_size_dip(items.len());
        let w_px = (w_dip * scale).round() as i32;
        let h_px = (h_dip * scale).round() as i32;

        let center_x_px = dock_x_px + (chevron_center_dip * scale).round() as i32;
        let x_px = (center_x_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (8.0 * scale).round() as i32;
        let y_px = (dock_y_px - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(pop) = self.tray_popover.as_mut() {
            let size_changed = w_px != pop.last_w_px || h_px != pop.last_h_px;
            pop.items = items;
            pop.hover_index = None;
            pop.owner_dock_key = Some(dock_key);
            pop.scale = scale;
            pop.w_dip = w_dip;
            pop.h_dip = h_dip;

            unsafe {
                let _ = SetWindowPos(
                    pop.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if size_changed || !pop.visible {
                pop.last_w_px = w_px;
                pop.last_h_px = h_px;
                apply_window_backdrop(pop.hwnd, w_px, h_px, (9.0 * scale).round() as i32);
                if let Some(surf) = pop.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    pop.surface = TrayPopoverSurface::new(
                        &self.d2d,
                        pop.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            pop.visible = true;
            if let Some(surf) = pop.surface.as_mut() {
                surf.render(
                    &self.d2d,
                    &self.config,
                    &pop.items,
                    pop.hover_index,
                    &mut self.icon_cache,
                    w_dip,
                    h_dip,
                );
            }
        }
        self.redraw_dock(dock_key);
    }

    fn redraw_tray_popover(&mut self) {
        if let Some(pop) = self.tray_popover.as_mut() {
            if pop.visible {
                if let Some(surf) = pop.surface.as_mut() {
                    surf.render(
                        &self.d2d,
                        &self.config,
                        &pop.items,
                        pop.hover_index,
                        &mut self.icon_cache,
                        pop.w_dip,
                        pop.h_dip,
                    );
                }
            }
        }
    }

    fn toggle_usage_popover_for_dock(&mut self, dock_key: isize) {
        let already = self
            .usage_popover
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false);
        self.hide_all_popovers();
        if already {
            return;
        }
        let usage = self.current_usage();
        if usage.is_empty() {
            return;
        }
        let anchor = match self.docks.get(&dock_key) {
            Some(d) => match d.layout.usage_rect {
                Some(ur) => (
                    d.monitor.clone(),
                    d.last_x_px,
                    d.last_y_px,
                    (ur.left + ur.right) * 0.5,
                ),
                None => return,
            },
            None => return,
        };

        let (mon, dock_x_px, dock_y_px, icon_center_dip) = anchor;
        let scale = mon.scale;
        let (w_dip, h_dip) = UsagePopoverSurface::compute_size_dip(usage.len());
        let w_px = (w_dip * scale).round() as i32;
        let h_px = (h_dip * scale).round() as i32;

        let center_x_px = dock_x_px + (icon_center_dip * scale).round() as i32;
        let x_px = (center_x_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (8.0 * scale).round() as i32;
        let y_px = (dock_y_px - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(pop) = self.usage_popover.as_mut() {
            let size_changed = w_px != pop.last_w_px || h_px != pop.last_h_px;
            pop.owner_dock_key = Some(dock_key);
            unsafe {
                let _ = SetWindowPos(
                    pop.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if size_changed || !pop.visible {
                pop.last_w_px = w_px;
                pop.last_h_px = h_px;
                apply_window_backdrop(pop.hwnd, w_px, h_px, (9.0 * scale).round() as i32);
                if let Some(surf) = pop.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    pop.surface = UsagePopoverSurface::new(
                        &self.d2d,
                        pop.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            pop.visible = true;
            if let Some(surf) = pop.surface.as_mut() {
                surf.render(&self.d2d, &self.config, &usage, w_dip, h_dip);
            }
        }
        self.redraw_dock(dock_key);
    }

    #[allow(dead_code)]
    fn any_click_panel_open(&self) -> bool {
        self.tray_popover
            .as_ref()
            .map(|p| p.visible)
            .unwrap_or(false)
            || self.start_menu.as_ref().map(|p| p.visible).unwrap_or(false)
            || self
                .unified_center
                .as_ref()
                .map(|p| p.visible)
                .unwrap_or(false)
            || self.media_card.as_ref().map(|p| p.visible).unwrap_or(false)
    }

    fn hide_visualizer(&mut self) {
        for v in self.visualizers.values_mut() {
            if v.visible {
                v.visible = false;
                unsafe {
                    let _ = ShowWindow(v.hwnd, SW_HIDE);
                }
            }
            v.dib.release();
        }
    }

    fn dock_has_popup(&self, mon_key: isize) -> bool {
        if self.menu_open {
            return true;
        }
        let usage_on = self
            .usage_popover
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let tray_on = self
            .tray_popover
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let start_on = self
            .start_menu
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let unified_on = self
            .unified_center
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let media_on = self
            .media_card
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let preview_on = self
            .window_preview
            .as_ref()
            .is_some_and(|p| p.visible && p.owner_dock_key == Some(mon_key));
        let vol_on = self
            .volume_hud
            .as_ref()
            .is_some_and(|v| v.visible && v.owner_dock_key == Some(mon_key));
        usage_on || tray_on || start_on || unified_on || media_on || preview_on || vol_on
    }

    fn ensure_visualizer_for_monitor(&mut self, mon_key: isize) -> Option<&mut VisualizerOverlay> {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.visualizers.entry(mon_key) {
            unsafe {
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                if let Ok(hwnd) = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOPMOST
                        | WS_EX_TOOLWINDOW
                        | WS_EX_NOACTIVATE,
                    w!("RicelandVisualizerClass"),
                    w!("Riceland Audio Waves"),
                    WS_POPUP,
                    0,
                    0,
                    200,
                    32,
                    None,
                    None,
                    hinstance,
                    None,
                ) {
                    entry.insert(VisualizerOverlay {
                        hwnd,
                        visible: false,
                        dib: CachedLayeredDib::default(),
                    });
                }
            }
        }
        self.visualizers.get_mut(&mon_key)
    }

    fn resolve_cached_audio_monitors(&mut self, pids: &[u32]) -> Vec<isize> {
        let now = Instant::now();
        let fresh = self
            .viz_audio_cache_at
            .is_some_and(|t| now.duration_since(t) < Duration::from_millis(260))
            && self.viz_audio_cached_pids == pids;
        if fresh {
            return self.viz_audio_monitors_cache.clone();
        }
        let media_title = self
            .media_state
            .lock()
            .ok()
            .and_then(|m| {
                if m.is_playing && !m.title.is_empty() {
                    Some(m.title.clone())
                } else {
                    None
                }
            })
            .unwrap_or_default();
        let resolved = resolve_audio_monitors(pids, &media_title);
        self.viz_audio_monitors_cache = resolved.clone();
        self.viz_audio_cached_pids = pids.to_vec();
        self.viz_audio_cache_at = Some(now);
        resolved
    }

    fn start_viz_timer_if_needed(&mut self) {
        let want = self.config.enabled && self.config.layout.show_visualizer;
        if want && !self.viz_timer_running {
            self.viz_timer_running = true;
            unsafe {
                let _ = SetTimer(self.controller_hwnd, TIMER_VIZ, 20, None);
            }
        }
    }

    fn stop_viz_timer(&mut self) {
        if self.viz_timer_running {
            self.viz_timer_running = false;
            unsafe {
                let _ = KillTimer(self.controller_hwnd, TIMER_VIZ);
            }
        }
    }

    fn sync_visualizer_timer(&mut self) {
        WIN_KEY_REPLACE_ENABLED.store(
            self.config.enabled && self.config.start_menu.replace_win_key,
            Ordering::Relaxed,
        );
        HIDE_NATIVE_TASKBAR_ACTIVE.store(
            self.config.enabled && self.config.hide_native_taskbar,
            Ordering::Relaxed,
        );
        self.auto_update_enabled
            .store(self.config.auto_update, Ordering::Relaxed);
        let want = self.config.enabled && self.config.layout.show_visualizer;
        self.viz_enabled.store(want, Ordering::Relaxed);
        if want {
            let active = self.viz_state.lock().map(|g| g.active).unwrap_or(false);
            if active {
                self.start_viz_timer_if_needed();
            }
        } else {
            self.stop_viz_timer();
            self.hide_visualizer();
            self.hide_window_preview();
        }
    }

    fn tick_visualizer(&mut self) {
        if !self.config.enabled || !self.config.layout.show_visualizer {
            self.hide_visualizer();
            self.stop_viz_timer();
            return;
        }
        let spec = self.viz_state.lock().map(|g| g.clone()).unwrap_or_default();
        if !spec.active {
            self.hide_visualizer();
            self.stop_viz_timer();
            return;
        }

        let desired_keys: Vec<isize> = match self.config.multi_monitor.visualizer_display_mode {
            VisualizerDisplayMode::AllDisplays => self.docks.keys().copied().collect(),
            VisualizerDisplayMode::PrimaryOnly => self
                .docks
                .iter()
                .find(|(_, d)| d.monitor.is_primary)
                .map(|(&k, _)| vec![k])
                .unwrap_or_default(),
            VisualizerDisplayMode::AudioDisplay => {
                let resolved = self.resolve_cached_audio_monitors(&spec.active_audio_pids);
                if resolved.is_empty() {
                    self.docks
                        .iter()
                        .find(|(_, d)| d.monitor.is_primary)
                        .map(|(&k, _)| vec![k])
                        .unwrap_or_default()
                } else {
                    resolved
                        .into_iter()
                        .filter(|k| self.docks.contains_key(k))
                        .collect()
                }
            }
        };

        let hide_viz_fs = self.config.layout.hide_visualizer_in_fullscreen;
        let disabled_viz = &self.config.multi_monitor.visualizer_disabled_monitors;
        let targets: Vec<(isize, i32, i32, i32, i32, f32, f32)> = desired_keys
            .into_iter()
            .filter_map(|k| {
                let d = self.docks.get(&k)?;
                if disabled_viz
                    .iter()
                    .any(|name| name == &d.monitor.device_name)
                {
                    return None;
                }
                if d.is_fullscreen_hidden
                    || !d.visible_on_screen
                    || (hide_viz_fs && d.has_fullscreen_app)
                    || d.last_w_px <= 20
                    || self.dock_has_popup(k)
                {
                    return None;
                }
                Some((
                    k,
                    d.monitor.rect.top,
                    d.last_x_px,
                    d.last_y_px,
                    d.last_w_px,
                    d.monitor.scale,
                    d.expand_progress,
                ))
            })
            .collect();

        let stale_keys: Vec<isize> = self
            .visualizers
            .keys()
            .copied()
            .filter(|k| !self.docks.contains_key(k))
            .collect();
        for k in stale_keys {
            if let Some(v) = self.visualizers.remove(&k) {
                unsafe {
                    let _ = DestroyWindow(v.hwnd);
                }
            }
        }

        for (&k, v) in self.visualizers.iter_mut() {
            if !targets.iter().any(|(tk, _, _, _, _, _, _)| *tk == k) {
                if v.visible {
                    v.visible = false;
                    unsafe {
                        let _ = ShowWindow(v.hwnd, SW_HIDE);
                    }
                }
                v.dib.release();
            }
        }

        if targets.is_empty() {
            return;
        }

        let viz_style = VizStyle {
            accent: ColorRgba::from_hex(&self.config.appearance.accent_color),
            text: ColorRgba::from_hex(&self.config.appearance.text_color),
            corner_radius: self.config.layout.corner_radius,
        };

        for (mon_key, mon_top, dx, dy, dw, scale, exp) in targets {
            let h_dip = 14.0 + 12.0 * exp.clamp(0.0, 1.0);
            let h_px = (h_dip * scale).round() as i32;
            let gap_px = (1.0 * scale).round() as i32;
            let y_px = (dy - h_px - gap_px).max(mon_top);

            if let Some(v) = self.ensure_visualizer_for_monitor(mon_key) {
                if !v.visible {
                    unsafe {
                        let _ = SetWindowPos(
                            v.hwnd,
                            HWND_TOPMOST,
                            dx,
                            y_px,
                            dw,
                            h_px,
                            SWP_NOACTIVATE | SWP_SHOWWINDOW,
                        );
                    }
                    v.visible = true;
                }
                present_psp_bars_layered(
                    &mut v.dib, v.hwnd, dx, y_px, dw, h_px, scale, viz_style, &spec,
                );
            }
        }
    }

    fn apply_config_update(&mut self, prev: &Config) {
        self.effective = EffectiveSettings::resolve(&self.config, &self.win_settings);
        if let Ok(mut b) = self.usage_budgets.lock() {
            *b = self.config.usage_budgets.clone();
        }
        self.sync_visualizer_timer();

        if !self.config.enabled {
            self.destroy_all_docks();
            restore_native_taskbars();
            return;
        }

        let taskbar_changed = prev.enabled != self.config.enabled
            || prev.hide_native_taskbar != self.config.hide_native_taskbar
            || prev.layout.fullscreen_work_area != self.config.layout.fullscreen_work_area;
        if taskbar_changed {
            if self.config.hide_native_taskbar {
                if self.config.layout.fullscreen_work_area {
                    expand_work_areas_to_fullscreen();
                } else {
                    restore_work_areas();
                }
                hide_native_taskbars();
            } else {
                restore_native_taskbars();
            }
        }

        let monitors_changed = prev.enabled != self.config.enabled
            || prev.multi_monitor.disabled_monitors != self.config.multi_monitor.disabled_monitors
            || prev.layout.hover_expand != self.config.layout.hover_expand
            || self.docks.is_empty();
        if monitors_changed {
            self.hide_all_popovers();
            self.rebuild_dock_windows();
        }
        if let Some(k) = self
            .unified_center
            .as_ref()
            .filter(|uc| uc.visible)
            .and_then(|uc| uc.owner_dock_key)
        {
            self.position_and_resize_unified_center(k);
        }
        self.refresh_windows_and_redraw(true);
    }

    fn sync_taskbar_and_docks(&mut self, rebuild_monitors: bool) {
        self.effective = EffectiveSettings::resolve(&self.config, &self.win_settings);
        if let Ok(mut b) = self.usage_budgets.lock() {
            *b = self.config.usage_budgets.clone();
        }
        self.hide_all_popovers();
        self.sync_visualizer_timer();

        if !self.config.enabled {
            self.destroy_all_docks();
            restore_native_taskbars();
            return;
        }

        if self.config.hide_native_taskbar {
            if self.config.layout.fullscreen_work_area {
                expand_work_areas_to_fullscreen();
            } else {
                restore_work_areas();
            }
            hide_native_taskbars();
        } else {
            restore_native_taskbars();
        }

        if rebuild_monitors {
            self.rebuild_dock_windows();
        }
        self.refresh_windows_and_redraw(true);
    }

    fn destroy_all_docks(&mut self) {
        self.hide_all_popovers();
        for (_, dock) in self.docks.drain() {
            unsafe {
                let _ = DestroyWindow(dock.hwnd);
            }
        }
    }

    fn rebuild_dock_windows(&mut self) {
        let mut saved_orders: HashMap<String, Vec<String>> = HashMap::new();
        for (_, dock) in self.docks.drain() {
            saved_orders.insert(dock.monitor.device_name.clone(), dock.stable_order);
            unsafe {
                let _ = DestroyWindow(dock.hwnd);
            }
        }

        let monitors = enumerate_monitors();
        let hinstance = unsafe { GetModuleHandleW(None).unwrap_or_default() };
        let media = self.current_media();
        let usage = self.current_usage();

        for mon in monitors {
            if self
                .config
                .multi_monitor
                .disabled_monitors
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&mon.device_name))
            {
                continue;
            }

            let use_gpu = self.d2d.has_gpu_dcomp();
            let ex_style = if use_gpu {
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            } else {
                WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE
            };

            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    w!("RicelandDockWindowClass"),
                    w!("RicelandDock"),
                    WS_POPUP,
                    mon.rect.left,
                    mon.rect.bottom - 64,
                    200,
                    64,
                    None,
                    None,
                    hinstance,
                    None,
                )
            };
            let Ok(hwnd) = hwnd else { continue };

            let max_w_dip = ((mon.width() as f32 / mon.scale) - 24.0).max(200.0);
            let layout = compute_dock_layout(&self.config, &[], &media, &usage, max_w_dip);
            let surface = DockSurface::new_for_hwnd(&self.d2d, hwnd, 200, 64, mon.dpi).ok();
            let stable_order = saved_orders.remove(&mon.device_name).unwrap_or_default();

            self.docks.insert(
                hwnd.0 as isize,
                DockInstance {
                    hwnd,
                    monitor: mon,
                    surface,
                    items: Vec::new(),
                    stable_order,
                    layout,
                    hover_index: None,
                    hover_widget: HoverWidget::None,
                    hover_amounts: Vec::new(),
                    tracking_mouse: false,
                    last_x_px: 0,
                    last_y_px: 0,
                    last_w_px: 0,
                    last_h_px: 0,
                    canvas_x_px: 0,
                    canvas_y_px: 0,
                    canvas_w_px: 0,
                    canvas_h_px: 0,
                    visible_client_rect: RECT::default(),
                    last_rgn_rect: RECT::default(),
                    last_rgn_rad: -1,
                    visible_on_screen: false,
                    is_expanded: !self.config.layout.hover_expand,
                    expand_progress: if self.config.layout.hover_expand {
                        0.0
                    } else {
                        1.0
                    },
                    has_fullscreen_app: false,
                    is_fullscreen_hidden: false,
                    collapse_deadline: None,
                    icon_drag: None,
                },
            );
        }
    }

    fn refresh_windows_and_redraw(&mut self, force_backdrop: bool) {
        if !self.config.enabled {
            return;
        }
        let all_windows = enumerate_user_windows();
        let media = self.current_media();
        let usage = self.current_usage();
        let keys: Vec<isize> = self.docks.keys().copied().collect();

        for key in keys {
            let mut need_redraw = force_backdrop;
            if let Some(dock) = self.docks.get_mut(&key) {
                let (items, _has_max) = build_dock_items_for_monitor(
                    &self.config,
                    &all_windows,
                    dock.monitor.hmonitor,
                    dock.monitor.is_primary,
                    self.effective.window_filter_mode,
                    &mut dock.stable_order,
                );
                let has_fs = has_fullscreen_window_on_monitor(
                    &all_windows,
                    dock.monitor.hmonitor,
                    dock.monitor.rect,
                );
                let next_fs_hidden = has_fs && self.config.layout.hide_dock_in_fullscreen;

                if !need_redraw {
                    let same_items = dock.items.len() == items.len()
                        && dock.items.iter().zip(items.iter()).all(|(a, b)| {
                            a.key == b.key
                                && a.is_focused == b.is_focused
                                && a.is_pinned == b.is_pinned
                                && a.windows.len() == b.windows.len()
                        });
                    if !same_items
                        || dock.has_fullscreen_app != has_fs
                        || dock.is_fullscreen_hidden != next_fs_hidden
                    {
                        need_redraw = true;
                    }
                }

                dock.has_fullscreen_app = has_fs;
                if next_fs_hidden && !dock.is_fullscreen_hidden {
                    dock.is_expanded = false;
                    dock.expand_progress = 0.0;
                    dock.collapse_deadline = None;
                }
                dock.is_fullscreen_hidden = next_fs_hidden;

                if dock.hover_amounts.len() != items.len() {
                    dock.hover_amounts = vec![0.0; items.len()];
                    dock.hover_index = None;
                }
                dock.items = items;

                let max_w_dip =
                    ((dock.monitor.width() as f32 / dock.monitor.scale) - 24.0).max(200.0);
                let next_layout =
                    compute_dock_layout(&self.config, &dock.items, &media, &usage, max_w_dip);
                if (next_layout.width_dip - dock.layout.width_dip).abs() > 0.5
                    || next_layout.media.is_some() != dock.layout.media.is_some()
                {
                    need_redraw = true;
                }
                dock.layout = next_layout;

                if !self.config.layout.hover_expand {
                    dock.is_expanded = true;
                    dock.expand_progress = 1.0;
                }
            }
            if need_redraw {
                self.position_and_render_dock(key, force_backdrop, &media);
            }
        }
        self.redraw_unified_center();
        self.redraw_media_card();
    }

    fn position_and_render_dock(&mut self, key: isize, force_show: bool, media: &MediaState) {
        let active_panel = self.active_panel_for(key);
        let Some(dock) = self.docks.get_mut(&key) else {
            return;
        };

        if dock.is_fullscreen_hidden && active_panel == ActivePanel::None {
            if dock.visible_on_screen {
                dock.visible_on_screen = false;
                unsafe {
                    let _ = ShowWindow(dock.hwnd, SW_HIDE);
                }
            }
            return;
        }

        let scale = dock.monitor.scale;
        let t = if !self.config.layout.hover_expand {
            1.0f32
        } else {
            dock.expand_progress.clamp(0.0, 1.0)
        };
        let cw = self.config.layout.collapsed_width.clamp(60, 320) as f32;
        let ch = self.config.layout.collapsed_height.clamp(4, 12) as f32;
        let fw = dock.layout.width_dip;
        let fh = dock.layout.height_dip;
        let f_margin = self.config.layout.margin_bottom as f32;

        let canvas_w_dip = fw.max(cw) + 2.0;
        let canvas_h_dip = fh + f_margin + 4.0;
        let canvas_w_px = (canvas_w_dip * scale).ceil() as i32;
        let canvas_h_px = (canvas_h_dip * scale).ceil() as i32;
        let canvas_x_px = dock.monitor.rect.left + (dock.monitor.width() - canvas_w_px) / 2;
        let canvas_y_px = dock.monitor.rect.bottom - canvas_h_px;

        let cur_w_dip = cw + (fw - cw) * t;
        let cur_h_dip = ch + (fh - ch) * t;
        let cur_margin_dip = 3.0 + (f_margin - 3.0) * t;
        let cur_left_dip = (canvas_w_dip - cur_w_dip) * 0.5;
        let cur_top_dip = canvas_h_dip - cur_margin_dip - cur_h_dip;
        let cur_rect_dip = D2D_RECT_F {
            left: cur_left_dip,
            top: cur_top_dip,
            right: cur_left_dip + cur_w_dip,
            bottom: cur_top_dip + cur_h_dip,
        };

        let vis_l = (cur_left_dip * scale).round() as i32;
        let vis_t = (cur_top_dip * scale).round() as i32;
        let vis_w = (cur_w_dip * scale).round() as i32;
        let vis_h = (cur_h_dip * scale).round() as i32;
        dock.visible_client_rect = RECT {
            left: vis_l,
            top: vis_t,
            right: vis_l + vis_w,
            bottom: vis_t + vis_h,
        };
        let canvas_changed = dock.canvas_x_px != canvas_x_px
            || dock.canvas_y_px != canvas_y_px
            || dock.canvas_w_px != canvas_w_px
            || dock.canvas_h_px != canvas_h_px;
        dock.canvas_x_px = canvas_x_px;
        dock.canvas_y_px = canvas_y_px;
        dock.canvas_w_px = canvas_w_px;
        dock.canvas_h_px = canvas_h_px;
        dock.last_x_px = canvas_x_px + vis_l;
        dock.last_y_px = canvas_y_px + vis_t;
        dock.last_w_px = vis_w;
        dock.last_h_px = vis_h;

        if !dock.visible_on_screen || force_show || canvas_changed {
            dock.visible_on_screen = true;
            unsafe {
                let _ = SetWindowPos(
                    dock.hwnd,
                    HWND_TOPMOST,
                    canvas_x_px,
                    canvas_y_px,
                    canvas_w_px,
                    canvas_h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }

        if dock.surface.is_none() {
            dock.surface = DockSurface::new_for_hwnd(
                &self.d2d,
                dock.hwnd,
                canvas_w_px.max(2) as u32,
                canvas_h_px.max(2) as u32,
                dock.monitor.dpi,
            )
            .ok();
        }
        if dock.surface.as_ref().is_some_and(|s| s.is_gpu()) {
            let k_bg = (t / 0.50).clamp(0.0, 1.0);
            let target_rad = self.config.layout.corner_radius.min(cur_h_dip * 0.5);
            let cur_rad = (cur_h_dip * 0.5) + (target_rad - cur_h_dip * 0.5) * k_bg;
            let rad_px = (cur_rad * scale).round() as i32;
            if dock.last_rgn_rect != dock.visible_client_rect || dock.last_rgn_rad != rad_px {
                let diam = (rad_px * 2).min(vis_h.max(1));
                unsafe {
                    let rgn = CreateRoundRectRgn(
                        vis_l,
                        vis_t,
                        vis_l + vis_w + 1,
                        vis_t + vis_h + 1,
                        diam,
                        diam,
                    );
                    let _ = SetWindowRgn(dock.hwnd, rgn, false);
                }
                dock.last_rgn_rect = dock.visible_client_rect;
                dock.last_rgn_rad = rad_px;
            }
        }
        if let Some(surface) = dock.surface.as_mut() {
            let drag_vis = dock
                .icon_drag
                .as_ref()
                .filter(|d| d.active)
                .map(|d| (d.item_key.as_str(), d.cur_x_dip));
            let ok = surface.render_morph_layered(
                dock.hwnd,
                canvas_x_px,
                canvas_y_px,
                canvas_w_px,
                canvas_h_px,
                dock.monitor.dpi,
                t,
                cur_rect_dip,
                &self.d2d,
                &self.config,
                &dock.layout,
                &dock.items,
                media,
                &dock.hover_amounts,
                dock.hover_widget,
                active_panel,
                drag_vis,
                &mut self.icon_cache,
            );
            if !ok {
                dock.surface = None;
            }
        }
    }

    fn redraw_dock(&mut self, hwnd_key: isize) {
        let media = self.current_media();
        self.position_and_render_dock(hwnd_key, false, &media);
    }

    fn cursor_in_hwnd_padded(hwnd: HWND, cursor: POINT, pad: i32) -> bool {
        let mut r = RECT::default();
        unsafe {
            if GetWindowRect(hwnd, &mut r).is_ok() {
                return cursor.x >= r.left - pad
                    && cursor.x <= r.right + pad
                    && cursor.y >= r.top - pad
                    && cursor.y <= r.bottom + pad + 10;
            }
        }
        false
    }

    fn cursor_in_any_popover(&self, cursor: POINT) -> bool {
        if let Some(p) = self.usage_popover.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.tray_popover.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.start_menu.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.unified_center.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.media_card.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.window_preview.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 12) {
                return true;
            }
        }
        if let Some(p) = self.volume_hud.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        if let Some(p) = self.context_menu.as_ref() {
            if p.visible && Self::cursor_in_hwnd_padded(p.hwnd, cursor, 10) {
                return true;
            }
        }
        false
    }

    fn check_hover_expand(&mut self) {
        if !self.config.enabled || self.menu_open {
            return;
        }
        let mut cursor = POINT::default();
        unsafe {
            if GetCursorPos(&mut cursor).is_err() {
                return;
            }
        }

        let now = Instant::now();
        let mut hide_preview = false;
        let mut trigger_pending_preview: Option<isize> = None;
        if let Some(wp) = self.window_preview.as_mut() {
            if wp.visible {
                let in_preview = Self::cursor_in_hwnd_padded(wp.hwnd, cursor, 12);
                let in_owner_dock = wp
                    .owner_dock_key
                    .and_then(|k| self.docks.get(&k))
                    .map(|d| d.hover_index.is_some())
                    .unwrap_or(false);
                if in_preview || in_owner_dock {
                    wp.hide_deadline = None;
                } else {
                    match wp.hide_deadline {
                        None => {
                            wp.hide_deadline = Some(now + Duration::from_millis(180));
                        }
                        Some(dl) if now >= dl => {
                            hide_preview = true;
                        }
                        _ => {}
                    }
                }
            } else if let Some((p_dock, ref p_key, show_at)) = wp.pending_target {
                let still_hovering = self.docks.get(&p_dock).is_some_and(|d| {
                    d.is_expanded
                        && d.hover_index
                            .and_then(|i| d.items.get(i))
                            .is_some_and(|it| it.key == *p_key)
                });
                if !still_hovering {
                    wp.pending_target = None;
                } else if now >= show_at {
                    trigger_pending_preview = Some(p_dock);
                }
            }
        }
        if hide_preview {
            self.hide_window_preview();
        } else if let Some(p_dock) = trigger_pending_preview {
            self.update_window_preview(p_dock);
        }

        if !self.config.layout.hover_expand {
            return;
        }

        let in_popover = self.cursor_in_any_popover(cursor);
        let start_open = self.start_menu.as_ref().map(|s| s.visible).unwrap_or(false)
            || self
                .unified_center
                .as_ref()
                .map(|u| u.visible)
                .unwrap_or(false);
        let keys: Vec<isize> = self.docks.keys().copied().collect();
        let mut hide_pops = false;
        let mut need_anim = false;

        for key in keys {
            if let Some(dock) = self.docks.get_mut(&key) {
                if dock.is_fullscreen_hidden && !start_open {
                    dock.is_expanded = false;
                    dock.collapse_deadline = None;
                    continue;
                }
                let scale = dock.monitor.scale;
                let on_monitor = cursor.x >= dock.monitor.rect.left
                    && cursor.x < dock.monitor.rect.right
                    && cursor.y >= dock.monitor.rect.top
                    && cursor.y <= dock.monitor.rect.bottom;

                if !dock.is_expanded {
                    let cw = self.config.layout.collapsed_width.clamp(60, 320) as f32;
                    let ch = self.config.layout.collapsed_height.clamp(4, 12) as f32;
                    let mon_cx = dock.monitor.rect.left + dock.monitor.width() / 2;
                    let bar_half_w = ((cw * 0.5) * scale).round() as i32;
                    let bar_top_px = dock.monitor.rect.bottom - ((3.0 + ch) * scale).round() as i32;
                    let thresh_px = (self.config.layout.hover_threshold.clamp(4, 60) as f32 * scale)
                        .round() as i32;
                    let near_bar_x = (cursor.x - mon_cx).abs() <= bar_half_w + thresh_px;
                    let near_bottom =
                        on_monitor && near_bar_x && cursor.y >= bar_top_px - thresh_px;
                    if near_bottom {
                        dock.is_expanded = true;
                        dock.collapse_deadline = None;
                        need_anim = true;
                    }
                } else {
                    let pad = (24.0 * scale).round() as i32;
                    let in_dock_zone = on_monitor
                        && cursor.x >= dock.last_x_px - pad
                        && cursor.x <= dock.last_x_px + dock.last_w_px + pad
                        && cursor.y >= dock.last_y_px - pad;

                    if in_dock_zone || in_popover || start_open || dock.icon_drag.is_some() {
                        dock.collapse_deadline = None;
                    } else {
                        match dock.collapse_deadline {
                            None => {
                                dock.collapse_deadline =
                                    Some(now + std::time::Duration::from_millis(160));
                            }
                            Some(dl) if now >= dl => {
                                dock.is_expanded = false;
                                dock.hover_index = None;
                                dock.hover_widget = HoverWidget::None;
                                dock.collapse_deadline = None;
                                need_anim = true;
                                hide_pops = true;
                            }
                            _ => {}
                        }
                    }
                }
            }
        }

        if hide_pops {
            self.hide_all_popovers();
        }
        if need_anim {
            self.ensure_anim_timer();
        }
    }

    fn guard_hidden_taskbars(&self) {
        if !self.config.enabled || !self.config.hide_native_taskbar {
            return;
        }
        if any_native_taskbar_visible() {
            hide_native_taskbars();
        }
    }

    fn ensure_anim_timer(&mut self) {
        if !self.anim_running {
            self.anim_running = true;
            self.last_anim_tick = Instant::now();
            unsafe {
                let _ = timeBeginPeriod(1);
                let _ = SetTimer(self.controller_hwnd, TIMER_ANIM, 8, None);
            }
        }
    }

    fn step_animations(&mut self) {
        let now = Instant::now();
        let dt = now
            .duration_since(self.last_anim_tick)
            .as_secs_f32()
            .clamp(0.001, 0.05);
        self.last_anim_tick = now;

        let animations_on = self.config.layout.animations;
        let mut any_active = false;
        let icon_alpha = 1.0 - (-24.0 * dt).exp();
        let media = self.current_media();
        let keys: Vec<isize> = self.docks.keys().copied().collect();

        for key in keys {
            let mut need_render = false;

            if let Some(dock) = self.docks.get_mut(&key) {
                let target_exp = if !self.config.layout.hover_expand || dock.is_expanded {
                    1.0f32
                } else {
                    0.0f32
                };
                if !animations_on {
                    if (dock.expand_progress - target_exp).abs() > 0.0 {
                        dock.expand_progress = target_exp;
                        need_render = true;
                    }
                    if dock.expand_progress > 0.1 {
                        for (i, val) in dock.hover_amounts.iter_mut().enumerate() {
                            let target = if dock.hover_index == Some(i) {
                                1.0
                            } else {
                                0.0
                            };
                            if (*val - target).abs() > 0.0 {
                                *val = target;
                                need_render = true;
                            }
                        }
                    }
                } else {
                    let rate = if target_exp > dock.expand_progress {
                        20.0f32
                    } else {
                        28.0f32
                    };
                    let exp_alpha = 1.0 - (-rate * dt).exp();
                    let exp_diff = target_exp - dock.expand_progress;
                    if exp_diff.abs() > 0.0015 {
                        dock.expand_progress += exp_diff * exp_alpha;
                        need_render = true;
                        any_active = true;
                    } else if (dock.expand_progress - target_exp).abs() > 0.0 {
                        dock.expand_progress = target_exp;
                        need_render = true;
                    }

                    if dock.expand_progress > 0.1 {
                        for (i, val) in dock.hover_amounts.iter_mut().enumerate() {
                            let target = if dock.hover_index == Some(i) {
                                1.0
                            } else {
                                0.0
                            };
                            let diff = target - *val;
                            if diff.abs() > 0.008 {
                                *val += diff * icon_alpha;
                                need_render = true;
                                any_active = true;
                            } else if (*val - target).abs() > 0.0 {
                                *val = target;
                                need_render = true;
                            }
                        }
                    }
                }
            }

            if need_render {
                self.position_and_render_dock(key, false, &media);
            }
        }

        if let Some(uc) = self.unified_center.as_mut() {
            if uc.visible && uc.open_progress < 1.0 {
                uc.open_progress = if animations_on {
                    (uc.open_progress + dt / 0.19).min(1.0)
                } else {
                    1.0
                };
                let p = uc.open_progress.clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - p).powi(3);
                let draw_y = uc.target_y_px + ((1.0 - eased) * 20.0 * uc.scale).round() as i32;
                let alpha = (eased * 255.0).round().clamp(0.0, 255.0) as u8;
                unsafe {
                    let _ = SetLayeredWindowAttributes(uc.hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    let _ = SetWindowPos(
                        uc.hwnd,
                        HWND_TOPMOST,
                        uc.target_x_px,
                        draw_y,
                        0,
                        0,
                        SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                if uc.open_progress < 1.0 {
                    any_active = true;
                }
            }
        }

        let mut hide_vol = false;
        if let Some(vh) = self.volume_hud.as_mut() {
            if vh.visible {
                let mut vol_dirty = false;
                let lv_alpha = 1.0 - (-28.0 * dt).exp();
                let lv_diff = vh.target_level - vh.display_level;
                if lv_diff.abs() > 0.002 {
                    vh.display_level += lv_diff * lv_alpha;
                    vol_dirty = true;
                } else if (vh.display_level - vh.target_level).abs() > 0.0 {
                    vh.display_level = vh.target_level;
                    vol_dirty = true;
                }

                let expired = vh.hide_deadline.is_some_and(|dl| now >= dl);
                if expired {
                    vh.opacity = (vh.opacity - dt * 6.5).max(0.0);
                    vol_dirty = true;
                    if vh.opacity <= 0.01 {
                        hide_vol = true;
                    }
                } else if vh.opacity < 0.999 {
                    vh.opacity = (vh.opacity + dt * 11.0).min(1.0);
                    vol_dirty = true;
                }

                if !hide_vol {
                    any_active = true;
                    if vol_dirty {
                        if let Some(surf) = vh.surface.as_mut() {
                            let _ = surf.render_layered(
                                vh.hwnd,
                                vh.x_px,
                                vh.y_px,
                                vh.w_px,
                                vh.h_px,
                                vh.dpi,
                                vh.opacity,
                                vh.display_level,
                                vh.muted,
                                &self.d2d,
                                &self.config,
                            );
                        }
                    }
                }
            }
        }
        if hide_vol {
            self.hide_volume_hud();
        }

        if !any_active && self.anim_running {
            self.anim_running = false;
            unsafe {
                let _ = KillTimer(self.controller_hwnd, TIMER_ANIM);
                let _ = timeEndPeriod(1);
            }
        }
    }

    fn toggle_enabled(&mut self) {
        self.config.enabled = !self.config.enabled;
        self.save_config_silently();
        self.sync_taskbar_and_docks(true);
    }

    fn primary_dock_key(&self) -> Option<isize> {
        self.docks
            .iter()
            .find(|(_, d)| d.monitor.is_primary)
            .or_else(|| self.docks.iter().next())
            .map(|(&k, _)| k)
    }

    fn open_settings_gui(&self) {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                for rel in [
                    "riceland-settings.exe",
                    "../release/riceland-settings.exe",
                    "../debug/riceland-settings.exe",
                ] {
                    let p = dir.join(rel);
                    if p.exists() {
                        let _ = Command::new(p).spawn();
                        return;
                    }
                }
            }
        }
        open_config_folder();
    }

    fn restart_self(&mut self) {
        restore_native_taskbars();
        if let Ok(exe) = std::env::current_exe() {
            let _ = Command::new(exe).arg("--restarting").spawn();
        }
        unsafe {
            PostQuitMessage(0);
        }
    }
}

fn open_task_manager() {
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            w!("taskmgr.exe"),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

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

unsafe extern "system" fn context_menu_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_context_menu();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let next_hwnd = HWND(lparam.0 as *mut core::ffi::c_void);
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let is_start_target = st
                                .context_menu
                                .as_ref()
                                .and_then(|cm| cm.target.as_ref())
                                .is_some_and(|t| matches!(t, ContextMenuTarget::StartApp { .. }));
                            let start_hwnd = st.start_menu.as_ref().map(|sm| sm.hwnd);
                            let back_to_start = is_start_target && start_hwnd == Some(next_hwnd);
                            st.hide_context_menu(back_to_start);
                            if is_start_target && !back_to_start {
                                st.hide_start_menu();
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(cm) = st.context_menu.as_mut() {
                            if !cm.tracking_mouse {
                                let mut tme = TRACKMOUSEEVENT {
                                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: hwnd,
                                    dwHoverTime: 0,
                                };
                                let _ = TrackMouseEvent(&mut tme);
                                cm.tracking_mouse = true;
                            }
                            let hit = ContextMenuSurface::hit_test(
                                &cm.entries,
                                x_px / cm.scale.max(0.5),
                                y_px / cm.scale.max(0.5),
                            );
                            if hit != cm.hover_index {
                                cm.hover_index = hit;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_context_menu();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(cm) = st.context_menu.as_mut() {
                            cm.tracking_mouse = false;
                            if cm.hover_index.is_some() {
                                cm.hover_index = None;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_context_menu();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let is_start = st
                                .context_menu
                                .as_ref()
                                .and_then(|cm| cm.target.as_ref())
                                .is_some_and(|t| matches!(t, ContextMenuTarget::StartApp { .. }));
                            st.hide_context_menu(is_start);
                        }
                    }
                });
            } else if vk == VK_UP.0 || vk == VK_DOWN.0 {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if let Some(cm) = st.context_menu.as_mut() {
                                let action_indices: Vec<usize> = cm
                                    .entries
                                    .iter()
                                    .enumerate()
                                    .filter_map(|(i, e)| {
                                        matches!(e, ContextMenuEntry::Action(_)).then_some(i)
                                    })
                                    .collect();
                                if !action_indices.is_empty() {
                                    let next = match cm.hover_index.and_then(|cur| {
                                        action_indices.iter().position(|&i| i == cur)
                                    }) {
                                        Some(pos) if vk == VK_DOWN.0 => {
                                            action_indices[(pos + 1) % action_indices.len()]
                                        }
                                        Some(pos) => {
                                            action_indices[(pos + action_indices.len() - 1)
                                                % action_indices.len()]
                                        }
                                        None if vk == VK_DOWN.0 => action_indices[0],
                                        None => *action_indices.last().unwrap(),
                                    };
                                    cm.hover_index = Some(next);
                                }
                            }
                            st.redraw_context_menu();
                        }
                    }
                });
            } else if vk == VK_RETURN.0 {
                let picked = APP_STATE.with(|s| {
                    s.try_borrow_mut().ok().and_then(|mut b| {
                        b.as_mut().and_then(|st| {
                            let idx = st.context_menu.as_ref()?.hover_index?;
                            let cmd = match st.context_menu.as_ref()?.entries.get(idx)? {
                                ContextMenuEntry::Action(item) => item.id,
                                ContextMenuEntry::Separator => return None,
                            };
                            let target = st.context_menu.as_mut()?.target.take()?;
                            Some((cmd, target))
                        })
                    })
                });
                if let Some((cmd, target)) = picked {
                    execute_context_menu_command(cmd, target);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => LRESULT(0),
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let picked = APP_STATE.with(|s| {
                s.try_borrow_mut().ok().and_then(|mut b| {
                    b.as_mut().and_then(|st| {
                        let cm = st.context_menu.as_mut()?;
                        let idx = ContextMenuSurface::hit_test(
                            &cm.entries,
                            x_px / cm.scale.max(0.5),
                            y_px / cm.scale.max(0.5),
                        )?;
                        let cmd = match cm.entries.get(idx)? {
                            ContextMenuEntry::Action(item) => item.id,
                            ContextMenuEntry::Separator => return None,
                        };
                        let target = cm.target.take()?;
                        Some((cmd, target))
                    })
                })
            });
            if let Some((cmd, target)) = picked {
                execute_context_menu_command(cmd, target);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn open_shell_target(target: &str) {
    let wide: Vec<u16> = OsStr::new(target)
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

unsafe fn execute_context_menu_command(cmd: u32, target: ContextMenuTarget) {
    match target {
        ContextMenuTarget::Dock {
            dock_key,
            hit_item,
            custom_menu_id,
        } => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.hide_context_menu(false);
                    }
                }
            });
            match cmd {
                CTX_TASK_MANAGER => {
                    open_task_manager();
                }
                CTX_OPEN_TERMINAL => {
                    open_shell_target("wt.exe");
                }
                CTX_OPEN_EXPLORER => {
                    open_shell_target("explorer.exe");
                }
                CTX_OPEN_WIN_SETTINGS => {
                    open_shell_target("ms-settings:");
                }
                CTX_OPEN_APPS_FEATURES => {
                    open_shell_target("ms-settings:appsfeatures");
                }
                CTX_OPEN_DISPLAY_SETTINGS => {
                    open_shell_target("ms-settings:display");
                }
                CTX_OPEN_SYSTEM_INFO => {
                    open_shell_target("ms-settings:about");
                }
                CTX_OPEN_DEVICE_MGR => {
                    open_shell_target("devmgmt.msc");
                }
                CTX_OPEN_DISK_MGR => {
                    open_shell_target("diskmgmt.msc");
                }
                CTX_OPEN_NETWORK_SETTINGS => {
                    open_shell_target("ms-settings:network");
                }
                CTX_OPEN_RUN => {
                    let _ = Command::new("explorer.exe")
                        .arg("shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}")
                        .spawn();
                }
                CTX_OPEN_SOUND_SETTINGS => {
                    open_shell_target("ms-settings:sound");
                }
                CTX_OPEN_DATE_SETTINGS => {
                    open_shell_target("ms-settings:dateandtime");
                }
                CTX_OPEN_NOTIF_SETTINGS => {
                    open_shell_target("ms-settings:notifications");
                }
                CTX_OPEN_MEDIA_CARD => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_media_card_for_dock(dock_key);
                            }
                        }
                    });
                }
                CTX_MEDIA_PLAY_PAUSE => {
                    trigger_media_action(MediaAction::PlayPause);
                }
                CTX_MEDIA_NEXT => {
                    trigger_media_action(MediaAction::Next);
                }
                CTX_OPEN_CONTROL_CENTER => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_unified_center_for_dock(dock_key);
                            }
                        }
                    });
                }
                CTX_OPEN_CUSTOM_MENU => {
                    if let Some(mid) = custom_menu_id {
                        APP_STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    st.toggle_custom_menu_for_dock(dock_key, &mid);
                                }
                            }
                        });
                    }
                }
                CTX_OPEN_USAGE => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_usage_popover_for_dock(dock_key);
                            }
                        }
                    });
                }
                CTX_HIDE_USAGE => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.config.layout.show_usage = false;
                                st.save_config_silently();
                                st.refresh_windows_and_redraw(true);
                            }
                        }
                    });
                }
                CTX_OPEN_TRAY => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_tray_popover_for_dock(dock_key);
                            }
                        }
                    });
                }
                CTX_HIDE_TRAY => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.config.layout.show_tray_button = false;
                                st.save_config_silently();
                                st.refresh_windows_and_redraw(true);
                            }
                        }
                    });
                }
                CTX_TOGGLE_MEDIA => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.config.layout.show_media = !st.config.layout.show_media;
                                st.save_config_silently();
                                st.refresh_windows_and_redraw(true);
                            }
                        }
                    });
                }
                CTX_TOGGLE_VIZ => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.config.layout.show_visualizer =
                                    !st.config.layout.show_visualizer;
                                st.save_config_silently();
                                st.sync_visualizer_timer();
                            }
                        }
                    });
                }
                CTX_SETTINGS => {
                    APP_STATE.with(|s| {
                        if let Ok(b) = s.try_borrow() {
                            if let Some(st) = b.as_ref() {
                                st.open_settings_gui();
                            }
                        }
                    });
                }
                CTX_RESTORE_TASKBAR => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_enabled();
                            }
                        }
                    });
                }
                CTX_RESTART => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.restart_self();
                            }
                        }
                    });
                }
                CTX_QUIT => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.destroy_all_docks();
                            }
                        }
                    });
                    restore_native_taskbars();
                    PostQuitMessage(0);
                }
                _ => {
                    if let Some(item) = hit_item {
                        match cmd {
                            CTX_FOCUS => activate_or_toggle_item(&item),
                            CTX_NEW_INSTANCE => launch_app(&item.exe_path, &item.args),
                            CTX_CLOSE => close_item_windows(&item),
                            CTX_TOGGLE_PIN => {
                                APP_STATE.with(|s| {
                                    if let Ok(mut b) = s.try_borrow_mut() {
                                        if let Some(st) = b.as_mut() {
                                            if let Some(ref pid) = item.pinned_id {
                                                st.config.pinned_apps.retain(|p| p.id != *pid);
                                            } else {
                                                st.config
                                                    .pinned_apps
                                                    .push(make_pinned_from_item(&item));
                                            }
                                            st.save_config_silently();
                                            st.refresh_windows_and_redraw(true);
                                        }
                                    }
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
        ContextMenuTarget::StartApp { app, is_pinned } => {
            if cmd == START_CTX_OPEN {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.hide_context_menu(false);
                            st.hide_start_menu();
                            st.hide_unified_center();
                        }
                    }
                });
                launch_start_app(&app);
            } else if cmd == START_CTX_PIN_START {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if is_pinned {
                                st.config.start_menu.pinned_apps.retain(|p| {
                                    !p.eq_ignore_ascii_case(&app.lnk_path)
                                        && !p.eq_ignore_ascii_case(&app.name)
                                });
                            } else {
                                st.config.start_menu.pinned_apps.push(app.lnk_path.clone());
                            }
                            st.save_config_silently();
                            st.hide_context_menu(true);
                            st.redraw_start_menu();
                            st.redraw_unified_center();
                        }
                    }
                });
            } else if cmd == START_CTX_PIN_DOCK {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let id = app.name_lower.replace(' ', "-");
                            if !st
                                .config
                                .pinned_apps
                                .iter()
                                .any(|p| p.path.eq_ignore_ascii_case(&app.lnk_path))
                            {
                                st.config.pinned_apps.push(PinnedApp {
                                    id,
                                    name: app.name.clone(),
                                    path: app.lnk_path.clone(),
                                    args: String::new(),
                                    icon_path: app.icon_path.clone(),
                                });
                                st.save_config_silently();
                                st.refresh_windows_and_redraw(true);
                            }
                            st.hide_context_menu(true);
                            st.redraw_start_menu();
                            st.redraw_unified_center();
                        }
                    }
                });
            } else if cmd == START_CTX_UNINSTALL {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.hide_context_menu(false);
                            st.hide_start_menu();
                            st.hide_unified_center();
                        }
                    }
                });
                uninstall_start_app(&app);
            }
        }
        ContextMenuTarget::PowerMenu => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.hide_context_menu(false);
                        st.hide_start_menu();
                        st.hide_unified_center();
                    }
                }
            });
            match cmd {
                POWER_CTX_LOCK => execute_power_action(PowerAction::Lock),
                POWER_CTX_SLEEP => execute_power_action(PowerAction::Sleep),
                POWER_CTX_RESTART => execute_power_action(PowerAction::Restart),
                POWER_CTX_SHUTDOWN => execute_power_action(PowerAction::Shutdown),
                _ => {}
            }
        }
        ContextMenuTarget::TrayApp { item } => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.hide_context_menu(false);
                    }
                }
            });
            if cmd == TRAY_CTX_OPEN {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.hide_tray_popover();
                            st.hide_unified_center();
                            if item.is_riceland {
                                st.open_settings_gui();
                            }
                        }
                    }
                });
                if !item.is_riceland {
                    activate_tray_app(&item);
                }
            } else if cmd == TRAY_CTX_NATIVE {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.hide_tray_popover();
                            st.hide_unified_center();
                        }
                    }
                });
                open_native_tray_focus();
            } else if cmd == TRAY_CTX_KILL && !item.is_riceland {
                terminate_tray_app(&item.pids);
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let mut should_hide = false;
                            if let Some(pop) = st.tray_popover.as_mut() {
                                pop.items
                                    .retain(|it| !it.exe_path.eq_ignore_ascii_case(&item.exe_path));
                                pop.hover_index = None;
                                if pop.items.is_empty() {
                                    should_hide = true;
                                }
                            }
                            if let Some(uc) = st.unified_center.as_mut() {
                                uc.tray_items
                                    .retain(|it| !it.exe_path.eq_ignore_ascii_case(&item.exe_path));
                                uc.tray_hover = None;
                            }
                            if should_hide {
                                st.hide_tray_popover();
                            } else {
                                st.redraw_tray_popover();
                            }
                            st.redraw_unified_center();
                        }
                    }
                });
            }
        }
    }
}

unsafe extern "system" fn volume_hud_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let step = if delta > 0 { 0.04 } else { -0.04 };
            let mut next_audio = adjust_volume_delta(step);
            if delta > 0 && next_audio.muted {
                next_audio = toggle_mute();
            }
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(uc) = st.unified_center.as_mut() {
                            uc.audio = next_audio.clone();
                        }
                        st.redraw_unified_center();
                        if let Some(k) = st
                            .volume_hud
                            .as_ref()
                            .and_then(|vh| vh.owner_dock_key)
                            .or_else(|| st.dock_key_for_cursor())
                        {
                            st.show_volume_hud(k, next_audio);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let hit = APP_STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().and_then(|st| {
                            st.volume_hud.as_ref().map(|vh| {
                                let xd = x_px / vh.scale.max(0.5);
                                let yd = y_px / vh.scale.max(0.5);
                                let track = VolumeHudSurface::bar_track_rect();
                                if rect_contains(&VolumeHudSurface::speaker_hit_rect(), xd, yd) {
                                    (1u8, 0.0f32)
                                } else if xd >= track.left - 4.0 && xd <= track.right + 4.0 {
                                    let lv = ((xd - track.left) / (track.right - track.left))
                                        .clamp(0.0, 1.0);
                                    (2u8, lv)
                                } else {
                                    (0u8, 0.0f32)
                                }
                            })
                        })
                    })
                    .unwrap_or((0, 0.0))
            });
            if hit.0 != 0 {
                let next_audio = if hit.0 == 1 {
                    toggle_mute()
                } else {
                    set_master_volume(hit.1)
                };
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if let Some(uc) = st.unified_center.as_mut() {
                                uc.audio = next_audio.clone();
                            }
                            st.redraw_unified_center();
                            if let Some(k) = st
                                .volume_hud
                                .as_ref()
                                .and_then(|vh| vh.owner_dock_key)
                                .or_else(|| st.dock_key_for_cursor())
                            {
                                st.show_volume_hud(k, next_audio);
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn popover_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn start_menu_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_start_menu();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if !st.menu_open {
                                if let Some(sm) = st.start_menu.as_mut() {
                                    if sm.visible {
                                        sm.last_deactivated = Some(Instant::now());
                                    }
                                }
                                st.hide_start_menu();
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if !ch.is_control() {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                if let Some(sm) = st.start_menu.as_mut() {
                                    if sm.query.len() < 40 {
                                        sm.query.push(ch);
                                        sm.scroll_offset = 0;
                                        sm.selected_index = 0;
                                        sm.confirm_power = None;
                                    }
                                }
                                st.redraw_start_menu();
                            }
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();
                        if let Some(sm) = st.start_menu.as_mut() {
                            let is_search = !sm.query.trim().is_empty();
                            let filtered = filter_start_apps(&apps, &sm.query, &pins);
                            let vis = StartMenuSurface::compute_visible_layout(
                                &filtered,
                                &pins,
                                is_search,
                                sm.scroll_offset,
                            );
                            let max_scroll = vis.total_rows.saturating_sub(vis.visible_rows);
                            if delta < 0 {
                                sm.scroll_offset = (sm.scroll_offset + 1).min(max_scroll);
                            } else if delta > 0 {
                                sm.scroll_offset = sm.scroll_offset.saturating_sub(1);
                            }
                        }
                        st.redraw_start_menu();
                    }
                }
            });
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.hide_start_menu();
                        }
                    }
                });
            } else if vk == VK_BACK.0 {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if let Some(sm) = st.start_menu.as_mut() {
                                sm.query.pop();
                                sm.scroll_offset = 0;
                                sm.selected_index = 0;
                            }
                            st.redraw_start_menu();
                        }
                    }
                });
            } else if vk == VK_UP.0 || vk == VK_DOWN.0 || vk == VK_LEFT.0 || vk == VK_RIGHT.0 {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                            let pins = st.config.start_menu.pinned_apps.clone();
                            if let Some(sm) = st.start_menu.as_mut() {
                                let is_search = !sm.query.trim().is_empty();
                                let count = filter_start_apps(&apps, &sm.query, &pins).len();
                                if count > 0 {
                                    let step = if is_search {
                                        1
                                    } else {
                                        StartMenuSurface::GRID_COLS
                                    };
                                    if vk == VK_DOWN.0 {
                                        sm.selected_index =
                                            (sm.selected_index + step).min(count - 1);
                                    } else if vk == VK_UP.0 {
                                        sm.selected_index = sm.selected_index.saturating_sub(step);
                                    } else if vk == VK_RIGHT.0 {
                                        sm.selected_index = (sm.selected_index + 1).min(count - 1);
                                    } else if vk == VK_LEFT.0 {
                                        sm.selected_index = sm.selected_index.saturating_sub(1);
                                    }
                                    let sel_row = if is_search {
                                        sm.selected_index
                                    } else {
                                        sm.selected_index / StartMenuSurface::GRID_COLS
                                    };
                                    let vis_rows = if is_search {
                                        StartMenuSurface::LIST_MAX
                                    } else {
                                        StartMenuSurface::GRID_ROWS
                                    };
                                    if sel_row < sm.scroll_offset {
                                        sm.scroll_offset = sel_row;
                                    } else if sel_row >= sm.scroll_offset + vis_rows {
                                        sm.scroll_offset = sel_row + 1 - vis_rows;
                                    }
                                }
                            }
                            st.redraw_start_menu();
                        }
                    }
                });
            } else if vk == VK_RETURN.0 {
                let mut to_launch: Option<StartAppEntry> = None;
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                            let pins = st.config.start_menu.pinned_apps.clone();
                            if let Some(sm) = st.start_menu.as_ref() {
                                let list = filter_start_apps(&apps, &sm.query, &pins);
                                to_launch = list.get(sm.selected_index).map(|a| (*a).clone());
                            }
                            if to_launch.is_some() {
                                st.hide_start_menu();
                            }
                        }
                    }
                });
                if let Some(app) = to_launch {
                    launch_start_app(&app);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();
                        let mut dirty = false;
                        if let Some(sm) = st.start_menu.as_mut() {
                            let x = x_px / sm.scale;
                            let y = y_px / sm.scale;
                            let is_search = !sm.query.trim().is_empty();
                            let filtered = filter_start_apps(&apps, &sm.query, &pins);
                            let vis = StartMenuSurface::compute_visible_layout(
                                &filtered,
                                &pins,
                                is_search,
                                sm.scroll_offset,
                            );
                            for cell in &vis.cells {
                                if rect_contains(&cell.rect, x, y) {
                                    if sm.selected_index != cell.app_index {
                                        sm.selected_index = cell.app_index;
                                        dirty = true;
                                    }
                                    break;
                                }
                            }
                            let mut hp = None;
                            for (act, rect) in StartMenuSurface::power_button_rects() {
                                if rect_contains(&rect, x, y) {
                                    hp = Some(act);
                                    break;
                                }
                            }
                            if hp != sm.hover_power {
                                sm.hover_power = hp;
                                dirty = true;
                            }
                        }
                        if dirty {
                            st.redraw_start_menu();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut launch: Option<StartAppEntry> = None;
            let mut run_power: Option<PowerAction> = None;
            let mut open_power_menu: Option<Option<isize>> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();
                        if let Some(sm) = st.start_menu.as_mut() {
                            let owner_key = sm.owner_dock_key;
                            let x = x_px / sm.scale;
                            let y = y_px / sm.scale;
                            let is_search = !sm.query.trim().is_empty();
                            let filtered = filter_start_apps(&apps, &sm.query, &pins);
                            let vis = StartMenuSurface::compute_visible_layout(
                                &filtered,
                                &pins,
                                is_search,
                                sm.scroll_offset,
                            );
                            for cell in &vis.cells {
                                if rect_contains(&cell.rect, x, y) {
                                    if let Some(app) = filtered.get(cell.app_index) {
                                        launch = Some((*app).clone());
                                    }
                                    break;
                                }
                            }
                            if launch.is_none() {
                                for (act, rect) in StartMenuSurface::power_button_rects() {
                                    if rect_contains(&rect, x, y) {
                                        if act == PowerAction::PowerMenu {
                                            open_power_menu = Some(owner_key);
                                        } else {
                                            run_power = Some(act);
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                        if let Some(owner_key) = open_power_menu {
                            st.show_power_menu(owner_key);
                        } else if launch.is_some() || run_power.is_some() {
                            st.hide_start_menu();
                        }
                    }
                }
            });
            if let Some(app) = launch {
                launch_start_app(&app);
            } else if let Some(act) = run_power {
                execute_power_action(act);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();
                        let mut hit_app: Option<(StartAppEntry, bool)> = None;
                        let mut owner_key = None;
                        if let Some(sm) = st.start_menu.as_ref() {
                            owner_key = sm.owner_dock_key;
                            let x = x_px / sm.scale;
                            let y = y_px / sm.scale;
                            let is_search = !sm.query.trim().is_empty();
                            let filtered = filter_start_apps(&apps, &sm.query, &pins);
                            let vis = StartMenuSurface::compute_visible_layout(
                                &filtered,
                                &pins,
                                is_search,
                                sm.scroll_offset,
                            );
                            for cell in &vis.cells {
                                if rect_contains(&cell.rect, x, y) {
                                    if let Some(app) = filtered.get(cell.app_index) {
                                        let is_pinned = StartMenuSurface::is_app_pinned(app, &pins);
                                        hit_app = Some(((*app).clone(), is_pinned));
                                    }
                                    break;
                                }
                            }
                        }
                        if let Some((app, is_pinned)) = hit_app {
                            let mon = owner_key
                                .and_then(|k| st.docks.get(&k).map(|d| d.monitor.clone()))
                                .or_else(|| {
                                    st.primary_dock_key()
                                        .and_then(|k| st.docks.get(&k).map(|d| d.monitor.clone()))
                                });
                            if let Some(mon) = mon {
                                let mut entries = vec![ContextMenuEntry::Action(ContextMenuItem {
                                    id: START_CTX_OPEN,
                                    label: "Open".into(),
                                    icon: ContextMenuIcon::Open,
                                    checked: None,
                                    danger: false,
                                    shortcut: None,
                                })];
                                if app.kind == StartEntryKind::App {
                                    entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                        id: START_CTX_PIN_START,
                                        label: if is_pinned {
                                            "Unpin from Top".into()
                                        } else {
                                            "Pin to Top".into()
                                        },
                                        icon: ContextMenuIcon::Pin,
                                        checked: None,
                                        danger: false,
                                        shortcut: None,
                                    }));
                                    if !app.lnk_path.starts_with("shell:") {
                                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                            id: START_CTX_PIN_DOCK,
                                            label: "Pin to Bar".into(),
                                            icon: ContextMenuIcon::NewWindow,
                                            checked: None,
                                            danger: false,
                                            shortcut: None,
                                        }));
                                    }
                                    if !app.lnk_path.starts_with("playnite://") {
                                        entries.push(ContextMenuEntry::Separator);
                                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                            id: START_CTX_UNINSTALL,
                                            label: "Uninstall".into(),
                                            icon: ContextMenuIcon::Trash,
                                            checked: None,
                                            danger: true,
                                            shortcut: None,
                                        }));
                                    }
                                }
                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                st.show_context_menu(
                                    entries,
                                    ContextMenuTarget::StartApp { app, is_pinned },
                                    pt,
                                    mon,
                                    false,
                                );
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn unified_center_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_unified_center();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if !st.menu_open {
                                let should_dismiss = st
                                    .unified_center
                                    .as_mut()
                                    .map(|uc| {
                                        if uc.visible && uc.focus_dismiss {
                                            uc.last_deactivated = Some(Instant::now());
                                            true
                                        } else {
                                            false
                                        }
                                    })
                                    .unwrap_or(false);
                                if should_dismiss {
                                    st.hide_unified_center();
                                }
                            }
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if !ch.is_control() {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                let mut changed = false;
                                if let Some(uc) = st.unified_center.as_mut() {
                                    if uc.layout.apps_rect.is_some() && uc.apps_query.len() < 40 {
                                        uc.apps_query.push(ch);
                                        uc.apps_scroll = 0;
                                        uc.apps_selected = Some(0);
                                        uc.apps_confirm_power = None;
                                        changed = true;
                                    }
                                }
                                if changed {
                                    st.redraw_unified_center();
                                }
                            }
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            let mut launch_entry: Option<StartAppEntry> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if vk == VK_ESCAPE.0 {
                            let sub_open = st
                                .unified_center
                                .as_ref()
                                .map(|uc| uc.subview != ControlsSubView::Main)
                                .unwrap_or(false);
                            if sub_open {
                                let owner = st.unified_center.as_mut().and_then(|uc| {
                                    uc.subview = ControlsSubView::Main;
                                    uc.subview_scroll = 0;
                                    uc.hover_subview_key = None;
                                    uc.owner_dock_key
                                });
                                if let Some(k) = owner {
                                    st.position_and_resize_unified_center(k);
                                }
                                st.redraw_unified_center();
                            } else if st
                                .unified_center
                                .as_ref()
                                .is_some_and(|uc| !uc.apps_query.is_empty())
                            {
                                if let Some(uc) = st.unified_center.as_mut() {
                                    uc.apps_query.clear();
                                    uc.apps_scroll = 0;
                                    uc.apps_selected = None;
                                }
                                st.redraw_unified_center();
                            } else {
                                st.hide_unified_center();
                            }
                        } else if vk == VK_BACK.0 {
                            let mut changed = false;
                            if let Some(uc) = st.unified_center.as_mut() {
                                if uc.layout.apps_rect.is_some() && uc.apps_query.pop().is_some() {
                                    uc.apps_scroll = 0;
                                    uc.apps_selected = if uc.apps_query.trim().is_empty() {
                                        None
                                    } else {
                                        Some(0)
                                    };
                                    changed = true;
                                }
                            }
                            if changed {
                                st.redraw_unified_center();
                            }
                        } else if vk == VK_UP.0
                            || vk == VK_DOWN.0
                            || vk == VK_LEFT.0
                            || vk == VK_RIGHT.0
                        {
                            let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                            let pins = st.config.start_menu.pinned_apps.clone();
                            let mut changed = false;
                            if let Some(uc) = st.unified_center.as_mut() {
                                if uc.layout.apps_rect.is_some() {
                                    let filtered = filter_start_apps(&apps, &uc.apps_query, &pins);
                                    if !filtered.is_empty() {
                                        let cols = if uc.layout.apps_is_grid {
                                            uc.layout.apps_grid_cols.max(1)
                                        } else {
                                            1
                                        };
                                        let next = match uc.apps_selected {
                                            None => 0,
                                            Some(cur) => {
                                                if vk == VK_DOWN.0 {
                                                    (cur + cols).min(filtered.len() - 1)
                                                } else if vk == VK_UP.0 {
                                                    cur.saturating_sub(cols)
                                                } else if vk == VK_RIGHT.0 && uc.layout.apps_is_grid
                                                {
                                                    (cur + 1).min(filtered.len() - 1)
                                                } else if vk == VK_LEFT.0 {
                                                    cur.saturating_sub(1)
                                                } else {
                                                    cur
                                                }
                                            }
                                        };
                                        uc.apps_selected = Some(next);
                                        let row = next / cols;
                                        let vis = uc.layout.apps_visible_rows.max(1);
                                        if row < uc.apps_scroll {
                                            uc.apps_scroll = row;
                                        } else if row >= uc.apps_scroll + vis {
                                            uc.apps_scroll = row + 1 - vis;
                                        }
                                        changed = true;
                                    }
                                }
                            }
                            if changed {
                                st.redraw_unified_center();
                            }
                        } else if vk == VK_RETURN.0 {
                            let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                            let pins = st.config.start_menu.pinned_apps.clone();
                            if let Some(uc) = st.unified_center.as_ref() {
                                if uc.layout.apps_rect.is_some() {
                                    let filtered = filter_start_apps(&apps, &uc.apps_query, &pins);
                                    let idx = uc.apps_selected.or_else(|| {
                                        if !uc.apps_query.trim().is_empty() {
                                            Some(0)
                                        } else {
                                            None
                                        }
                                    });
                                    if let Some(entry) = idx.and_then(|i| filtered.get(i)) {
                                        launch_entry = Some((*entry).clone());
                                    }
                                }
                            }
                            if launch_entry.is_some() {
                                st.hide_unified_center();
                            }
                        }
                    }
                }
            });
            if let Some(app) = launch_entry {
                launch_start_app(&app);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let mut pt = POINT::default();
            let mut wr = RECT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let rel_x_px = (pt.x - wr.left) as f32;
            let rel_y_px = (pt.y - wr.top) as f32;
            let mut do_vol = false;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let total_notifs = st.current_notifs().items.len();
                        let bt_len = st.current_bt().devices.len();
                        let wifi_len = st.current_wifi().networks.len();
                        if let Some(uc) = st.unified_center.as_mut() {
                            let x_dip = rel_x_px / uc.scale;
                            let y_dip = rel_y_px / uc.scale;
                            if uc.subview != ControlsSubView::Main
                                && uc
                                    .layout
                                    .subview_list_area
                                    .is_some_and(|ar| rect_contains(&ar, x_dip, y_dip))
                            {
                                let total = match uc.subview {
                                    ControlsSubView::AudioOutputs => uc.audio_devices.len(),
                                    ControlsSubView::Brightness => {
                                        let n = st
                                            .brightness
                                            .state
                                            .lock()
                                            .map(|g| g.monitors.len())
                                            .unwrap_or(0);
                                        if n >= 2 {
                                            n + 1
                                        } else {
                                            n
                                        }
                                    }
                                    ControlsSubView::Bluetooth => bt_len,
                                    ControlsSubView::Wifi => wifi_len,
                                    ControlsSubView::Main => 0,
                                };
                                let max_scroll =
                                    total.saturating_sub(uc.layout.visible_subview_rows.max(1));
                                if delta < 0 {
                                    uc.subview_scroll = (uc.subview_scroll + 1).min(max_scroll);
                                } else if delta > 0 {
                                    uc.subview_scroll = uc.subview_scroll.saturating_sub(1);
                                }
                            } else if uc
                                .layout
                                .apps_list_area
                                .is_some_and(|ar| rect_contains(&ar, x_dip, y_dip))
                            {
                                let max_scroll = uc
                                    .layout
                                    .apps_total_rows
                                    .saturating_sub(uc.layout.apps_visible_rows.max(1));
                                if delta < 0 {
                                    uc.apps_scroll = (uc.apps_scroll + 1).min(max_scroll);
                                } else if delta > 0 {
                                    uc.apps_scroll = uc.apps_scroll.saturating_sub(1);
                                }
                            } else if uc
                                .layout
                                .tray_list_area
                                .is_some_and(|tr| rect_contains(&tr, x_dip, y_dip))
                            {
                                let max_scroll = uc
                                    .layout
                                    .tray_total_rows
                                    .saturating_sub(uc.layout.tray_visible_rows.max(1));
                                if delta < 0 {
                                    uc.tray_scroll = (uc.tray_scroll + 1).min(max_scroll);
                                } else if delta > 0 {
                                    uc.tray_scroll = uc.tray_scroll.saturating_sub(1);
                                }
                            } else if uc
                                .layout
                                .notifications_rect
                                .is_some_and(|nr| rect_contains(&nr, x_dip, y_dip))
                            {
                                let max_scroll =
                                    total_notifs.saturating_sub(uc.layout.visible_notif_cards);
                                if delta < 0 {
                                    uc.scroll_offset = (uc.scroll_offset + 1).min(max_scroll);
                                } else if delta > 0 {
                                    uc.scroll_offset = uc.scroll_offset.saturating_sub(1);
                                }
                            } else if uc
                                .layout
                                .brightness_row_rect
                                .is_some_and(|br| rect_contains(&br, x_dip, y_dip))
                            {
                                let cur = st
                                    .brightness
                                    .state
                                    .lock()
                                    .map(|g| g.average_percent())
                                    .unwrap_or(100);
                                let next = if delta > 0 {
                                    (cur + 5).min(100)
                                } else {
                                    cur.saturating_sub(5)
                                };
                                st.brightness.set_all_percent(next);
                            } else if uc.subview != ControlsSubView::Main {
                                if uc
                                    .layout
                                    .volume_row_rect
                                    .is_some_and(|vr| rect_contains(&vr, x_dip, y_dip))
                                {
                                    do_vol = true;
                                }
                            } else if uc
                                .layout
                                .controls_rect
                                .is_some_and(|cr| rect_contains(&cr, x_dip, y_dip))
                            {
                                do_vol = true;
                            }
                        }
                        if !do_vol {
                            st.redraw_unified_center();
                        }
                    }
                }
            });
            if do_vol {
                let step = if delta > 0 { 0.04 } else { -0.04 };
                let next_audio = adjust_volume_delta(step);
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if let Some(uc) = st.unified_center.as_mut() {
                                uc.audio = next_audio;
                            }
                            st.redraw_unified_center();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut dirty = false;
                        if let Some(uc) = st.unified_center.as_mut() {
                            if uc.layout.apps_rect.is_some() && GetForegroundWindow() != hwnd {
                                focus_popup_window(hwnd);
                            }
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            if let Some(sr) = uc.layout.volume_track_rect {
                                if rect_contains(&sr, x, y) {
                                    uc.dragging_volume = true;
                                    let _ = SetCapture(hwnd);
                                    let frac =
                                        ((x - sr.left) / (sr.right - sr.left)).clamp(0.0, 1.0);
                                    uc.audio = set_master_volume(frac);
                                    dirty = true;
                                }
                            }
                            if !dirty {
                                if let Some(br) = uc.layout.brightness_track_rect {
                                    if rect_contains(&br, x, y) {
                                        uc.dragging_brightness = Some("__all__".into());
                                        let _ = SetCapture(hwnd);
                                        let pct = (((x - br.left) / (br.right - br.left))
                                            .clamp(0.0, 1.0)
                                            * 100.0)
                                            .round()
                                            as u32;
                                        st.brightness.set_all_percent(pct);
                                        dirty = true;
                                    }
                                }
                            }
                            if !dirty && uc.subview == ControlsSubView::Brightness {
                                for (mon_id, _, _, _, tr) in
                                    uc.layout.brightness_monitor_sliders.clone()
                                {
                                    let hit = D2D_RECT_F {
                                        left: tr.left - 6.0,
                                        top: tr.top - 6.0,
                                        right: tr.right + 6.0,
                                        bottom: tr.bottom + 6.0,
                                    };
                                    if rect_contains(&hit, x, y) {
                                        let pct = (((x - tr.left) / (tr.right - tr.left))
                                            .clamp(0.0, 1.0)
                                            * 100.0)
                                            .round()
                                            as u32;
                                        uc.dragging_brightness = Some(mon_id.clone());
                                        let _ = SetCapture(hwnd);
                                        if mon_id == "__all__" {
                                            st.brightness.set_all_percent(pct);
                                        } else {
                                            st.brightness.set_monitor_percent(&mon_id, pct);
                                        }
                                        dirty = true;
                                        break;
                                    }
                                }
                            }
                        }
                        if dirty {
                            st.redraw_unified_center();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut dirty = false;
                        if let Some(uc) = st.unified_center.as_mut() {
                            if !uc.tracking_mouse {
                                let mut tme = TRACKMOUSEEVENT {
                                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: uc.hwnd,
                                    dwHoverTime: 0,
                                };
                                let _ = TrackMouseEvent(&mut tme);
                                uc.tracking_mouse = true;
                            }
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            if uc.dragging_volume {
                                if let Some(sr) = uc.layout.volume_track_rect {
                                    let frac =
                                        ((x - sr.left) / (sr.right - sr.left)).clamp(0.0, 1.0);
                                    uc.audio = set_master_volume(frac);
                                    dirty = true;
                                }
                            } else if let Some(drag_id) = uc.dragging_brightness.clone() {
                                if uc.subview == ControlsSubView::Main {
                                    if let Some(br) = uc.layout.brightness_track_rect {
                                        let pct = (((x - br.left) / (br.right - br.left))
                                            .clamp(0.0, 1.0)
                                            * 100.0)
                                            .round()
                                            as u32;
                                        st.brightness.set_all_percent(pct);
                                        dirty = true;
                                    }
                                } else if let Some((_, _, _, _, tr)) = uc
                                    .layout
                                    .brightness_monitor_sliders
                                    .iter()
                                    .find(|(id, _, _, _, _)| id == &drag_id)
                                {
                                    let pct =
                                        (((x - tr.left) / (tr.right - tr.left)).clamp(0.0, 1.0)
                                            * 100.0)
                                            .round() as u32;
                                    if drag_id == "__all__" {
                                        st.brightness.set_all_percent(pct);
                                    } else {
                                        st.brightness.set_monitor_percent(&drag_id, pct);
                                    }
                                    dirty = true;
                                }
                            } else {
                                if uc.subview != ControlsSubView::Main {
                                    let mut hk = None;
                                    match uc.subview {
                                        ControlsSubView::AudioOutputs => {
                                            for (id, _, _, rect) in &uc.layout.audio_device_rects {
                                                if rect_contains(rect, x, y) {
                                                    hk = Some(id.clone());
                                                    break;
                                                }
                                            }
                                        }
                                        ControlsSubView::Bluetooth => {
                                            for (addr, rect) in &uc.layout.bt_device_rects {
                                                if rect_contains(rect, x, y) {
                                                    hk = Some(addr.to_string());
                                                    break;
                                                }
                                            }
                                        }
                                        ControlsSubView::Wifi => {
                                            for (ssid, rect) in &uc.layout.wifi_net_rects {
                                                if rect_contains(rect, x, y) {
                                                    hk = Some(ssid.clone());
                                                    break;
                                                }
                                            }
                                        }
                                        ControlsSubView::Brightness | ControlsSubView::Main => {}
                                    }
                                    if hk != uc.hover_subview_key {
                                        uc.hover_subview_key = hk;
                                        dirty = true;
                                    }
                                } else {
                                    let mut ht = None;
                                    for tile in &uc.layout.tiles {
                                        if rect_contains(&tile.rect, x, y) {
                                            ht = Some(tile.id.clone());
                                            break;
                                        }
                                    }
                                    if ht != uc.hover_tile {
                                        uc.hover_tile = ht;
                                        dirty = true;
                                    }
                                }

                                if uc.layout.apps_rect.is_some() {
                                    let next_app = uc
                                        .layout
                                        .apps_row_rects
                                        .iter()
                                        .find(|(_, rr)| rect_contains(rr, x, y))
                                        .map(|(abs, _)| *abs);
                                    if next_app != uc.apps_selected {
                                        uc.apps_selected = next_app;
                                        dirty = true;
                                    }
                                    let hp = uc
                                        .layout
                                        .apps_power_rects
                                        .iter()
                                        .find(|(_, r)| rect_contains(r, x, y))
                                        .map(|(a, _)| *a);
                                    if hp != uc.apps_hover_power {
                                        uc.apps_hover_power = hp;
                                        dirty = true;
                                    }
                                }

                                if uc.layout.tray_rect.is_some() {
                                    let th = uc
                                        .layout
                                        .tray_item_rects
                                        .iter()
                                        .find(|(_, r)| rect_contains(r, x, y))
                                        .map(|(idx, _)| *idx);
                                    if th != uc.tray_hover {
                                        uc.tray_hover = th;
                                        dirty = true;
                                    }
                                }

                                if uc.layout.media_rect.is_some() {
                                    let mh = if uc
                                        .layout
                                        .media_prev_rect
                                        .is_some_and(|r| rect_contains(&r, x, y))
                                    {
                                        Some(MediaAction::Prev)
                                    } else if uc
                                        .layout
                                        .media_play_rect
                                        .is_some_and(|r| rect_contains(&r, x, y))
                                    {
                                        Some(MediaAction::PlayPause)
                                    } else if uc
                                        .layout
                                        .media_next_rect
                                        .is_some_and(|r| rect_contains(&r, x, y))
                                    {
                                        Some(MediaAction::Next)
                                    } else {
                                        None
                                    };
                                    if mh != uc.hover_media_btn {
                                        uc.hover_media_btn = mh;
                                        dirty = true;
                                    }
                                }
                            }
                        }
                        if dirty {
                            st.redraw_unified_center();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut dirty = false;
                        if let Some(uc) = st.unified_center.as_mut() {
                            uc.tracking_mouse = false;
                            if uc.apps_selected.is_some() {
                                uc.apps_selected = None;
                                dirty = true;
                            }
                            if uc.apps_hover_power.is_some() {
                                uc.apps_hover_power = None;
                                dirty = true;
                            }
                            if uc.hover_tile.is_some() {
                                uc.hover_tile = None;
                                dirty = true;
                            }
                            if uc.hover_subview_key.is_some() {
                                uc.hover_subview_key = None;
                                dirty = true;
                            }
                            if uc.tray_hover.is_some() {
                                uc.tray_hover = None;
                                dirty = true;
                            }
                            if uc.hover_media_btn.is_some() {
                                uc.hover_media_btn = None;
                                dirty = true;
                            }
                        }
                        if dirty {
                            st.redraw_unified_center();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();
                        let mut app_hit: Option<(StartAppEntry, bool, isize)> = None;
                        let mut tray_hit: Option<(TrayAppItem, isize)> = None;
                        if let Some(uc) = st.unified_center.as_ref() {
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            let owner = uc.owner_dock_key.unwrap_or(0);
                            if let Some(&(abs, _)) = uc
                                .layout
                                .apps_row_rects
                                .iter()
                                .find(|(_, r)| rect_contains(r, x, y))
                            {
                                let filtered = filter_start_apps(&apps, &uc.apps_query, &pins);
                                if let Some(entry) = filtered.get(abs) {
                                    let is_pinned = pins.iter().any(|p| {
                                        p.eq_ignore_ascii_case(&entry.lnk_path)
                                            || p.eq_ignore_ascii_case(&entry.name)
                                    });
                                    app_hit = Some(((*entry).clone(), is_pinned, owner));
                                }
                            } else if let Some(&(tidx, _)) = uc
                                .layout
                                .tray_item_rects
                                .iter()
                                .find(|(_, r)| rect_contains(r, x, y))
                            {
                                if let Some(item) = uc.tray_items.get(tidx).cloned() {
                                    tray_hit = Some((item, owner));
                                }
                            }
                        }

                        if let Some((app, is_pinned, owner)) = app_hit {
                            let mon = st
                                .docks
                                .get(&owner)
                                .map(|d| d.monitor.clone())
                                .or_else(|| enumerate_monitors().into_iter().next());
                            if let Some(mon) = mon {
                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                let mut entries = vec![ContextMenuEntry::Action(ContextMenuItem {
                                    id: START_CTX_OPEN,
                                    label: "Open".into(),
                                    icon: ContextMenuIcon::Open,
                                    checked: None,
                                    danger: false,
                                    shortcut: None,
                                })];
                                if app.kind == StartEntryKind::App {
                                    entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                        id: START_CTX_PIN_START,
                                        label: if is_pinned {
                                            "Unpin from Top".into()
                                        } else {
                                            "Pin to Top".into()
                                        },
                                        icon: ContextMenuIcon::Pin,
                                        checked: None,
                                        danger: false,
                                        shortcut: None,
                                    }));
                                    if !app.lnk_path.starts_with("shell:") {
                                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                            id: START_CTX_PIN_DOCK,
                                            label: "Pin to Dock".into(),
                                            icon: ContextMenuIcon::NewWindow,
                                            checked: None,
                                            danger: false,
                                            shortcut: None,
                                        }));
                                    }
                                    if !app.lnk_path.starts_with("playnite://") {
                                        entries.push(ContextMenuEntry::Separator);
                                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                            id: START_CTX_UNINSTALL,
                                            label: "Uninstall".into(),
                                            icon: ContextMenuIcon::Trash,
                                            checked: None,
                                            danger: true,
                                            shortcut: None,
                                        }));
                                    }
                                }
                                st.show_context_menu(
                                    entries,
                                    ContextMenuTarget::StartApp { app, is_pinned },
                                    pt,
                                    mon,
                                    false,
                                );
                            }
                        } else if let Some((item, owner)) = tray_hit {
                            let mon = st
                                .docks
                                .get(&owner)
                                .map(|d| d.monitor.clone())
                                .or_else(|| enumerate_monitors().into_iter().next());
                            if let Some(mon) = mon {
                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                let mut entries = vec![
                                    ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_OPEN,
                                        label: if item.is_riceland {
                                            "Open Riceland Studio".into()
                                        } else {
                                            format!("Open {}", item.name)
                                        },
                                        icon: ContextMenuIcon::Open,
                                        checked: None,
                                        danger: false,
                                        shortcut: None,
                                    }),
                                    ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_NATIVE,
                                        label: "Open Windows Tray".into(),
                                        icon: ContextMenuIcon::Taskbar,
                                        checked: None,
                                        danger: false,
                                        shortcut: None,
                                    }),
                                ];
                                if !item.is_riceland {
                                    entries.push(ContextMenuEntry::Separator);
                                    entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_KILL,
                                        label: "End Background Process".into(),
                                        icon: ContextMenuIcon::Close,
                                        checked: None,
                                        danger: true,
                                        shortcut: None,
                                    }));
                                }
                                st.show_context_menu(
                                    entries,
                                    ContextMenuTarget::TrayApp { item },
                                    pt,
                                    mon,
                                    false,
                                );
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            enum UnifiedClick {
                None,
                Redraw,
                ResizeAndRedraw,
                SelectAudioDevice(String),
                ToggleBtDevice(
                    crate::control_center::BluetoothDeviceEntry,
                    Arc<Mutex<BluetoothListState>>,
                ),
                ToggleWifiNet(
                    crate::control_center::WifiNetworkEntry,
                    Arc<Mutex<WifiListState>>,
                ),
                ScanBt(Arc<Mutex<BluetoothListState>>),
                ScanWifi(Arc<Mutex<WifiListState>>),
                Tile(
                    String,
                    Vec<riceland_core::CustomQuickToggle>,
                    Arc<Mutex<SystemControlStatus>>,
                ),
                ClearAll(Arc<Mutex<NotificationState>>),
                OpenAccessSettings,
                Dismiss(u32, Arc<Mutex<NotificationState>>),
                LaunchApp(StartAppEntry),
                Power(PowerAction),
                TrayActivate(TrayAppItem),
                MediaAct(MediaAction),
                MediaSeek(f64),
            }
            let mut action = UnifiedClick::None;
            let mut owner_key_for_resize: Option<isize> = None;
            let mut start_anim = false;

            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let ns = st.current_notifs();
                        let bt = st.current_bt();
                        let wifi = st.current_wifi();
                        let media = st.current_media();
                        let status_arc = st.system_status.clone();
                        let notif_arc = st.notif_state.clone();
                        let bt_arc = st.bt_state.clone();
                        let wifi_arc = st.wifi_state.clone();
                        let custom_toggles = st.config.control_center.custom_toggles.clone();
                        let all_apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let pins = st.config.start_menu.pinned_apps.clone();

                        if let Some(uc) = st.unified_center.as_mut() {
                            if uc.dragging_volume {
                                uc.dragging_volume = false;
                                let _ = ReleaseCapture();
                                return;
                            }
                            if uc.dragging_brightness.is_some() {
                                uc.dragging_brightness = None;
                                let _ = ReleaseCapture();
                                return;
                            }
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;

                            if uc.layout.mute_rect.is_some_and(|r| rect_contains(&r, x, y)) {
                                uc.audio = toggle_mute();
                                action = UnifiedClick::Redraw;
                            } else if uc
                                .layout
                                .audio_picker_btn_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.subview = if uc.subview == ControlsSubView::AudioOutputs {
                                    ControlsSubView::Main
                                } else {
                                    uc.audio_devices = list_audio_output_devices();
                                    ControlsSubView::AudioOutputs
                                };
                                uc.subview_scroll = 0;
                                uc.hover_subview_key = None;
                                owner_key_for_resize = uc.owner_dock_key;
                                action = UnifiedClick::ResizeAndRedraw;
                            } else if uc
                                .layout
                                .brightness_picker_btn_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.subview = if uc.subview == ControlsSubView::Brightness {
                                    ControlsSubView::Main
                                } else {
                                    st.brightness.refresh_async();
                                    ControlsSubView::Brightness
                                };
                                uc.subview_scroll = 0;
                                uc.hover_subview_key = None;
                                owner_key_for_resize = uc.owner_dock_key;
                                action = UnifiedClick::ResizeAndRedraw;
                            } else if uc.subview != ControlsSubView::Main
                                && uc
                                    .layout
                                    .subview_back_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.subview = ControlsSubView::Main;
                                uc.subview_scroll = 0;
                                uc.hover_subview_key = None;
                                owner_key_for_resize = uc.owner_dock_key;
                                action = UnifiedClick::ResizeAndRedraw;
                            } else if uc.subview != ControlsSubView::Main
                                && uc
                                    .layout
                                    .subview_scan_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                if uc.subview == ControlsSubView::Bluetooth {
                                    action = UnifiedClick::ScanBt(bt_arc.clone());
                                } else if uc.subview == ControlsSubView::Wifi {
                                    action = UnifiedClick::ScanWifi(wifi_arc.clone());
                                } else if uc.subview == ControlsSubView::Brightness {
                                    st.brightness.refresh_async();
                                    action = UnifiedClick::Redraw;
                                }
                            } else if uc
                                .layout
                                .silent_btn_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.pending_tiles.insert("focus".into(), Instant::now());
                                start_anim = true;
                                action = UnifiedClick::Tile(
                                    "focus".into(),
                                    custom_toggles.clone(),
                                    status_arc.clone(),
                                );
                            } else if ns.access_allowed
                                && !ns.items.is_empty()
                                && uc
                                    .layout
                                    .clear_all_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                action = UnifiedClick::ClearAll(notif_arc.clone());
                            } else if uc
                                .layout
                                .cal_prev_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.month_offset -= 1;
                                action = UnifiedClick::Redraw;
                            } else if uc
                                .layout
                                .cal_next_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.month_offset += 1;
                                action = UnifiedClick::Redraw;
                            } else if uc
                                .layout
                                .cal_header_rect
                                .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                uc.month_offset = 0;
                                action = UnifiedClick::Redraw;
                            } else if !ns.access_allowed
                                && uc
                                    .layout
                                    .grant_access_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                            {
                                action = UnifiedClick::OpenAccessSettings;
                            } else if uc.subview == ControlsSubView::AudioOutputs
                                && uc
                                    .layout
                                    .controls_rect
                                    .is_some_and(|cr| rect_contains(&cr, x, y))
                            {
                                for (dev_id, _, _, rect) in &uc.layout.audio_device_rects {
                                    if rect_contains(rect, x, y) {
                                        owner_key_for_resize = uc.owner_dock_key;
                                        action = UnifiedClick::SelectAudioDevice(dev_id.clone());
                                        break;
                                    }
                                }
                            } else if uc.subview == ControlsSubView::Bluetooth
                                && uc
                                    .layout
                                    .controls_rect
                                    .is_some_and(|cr| rect_contains(&cr, x, y))
                            {
                                for (addr, rect) in &uc.layout.bt_device_rects {
                                    if rect_contains(rect, x, y) {
                                        if let Some(dev) =
                                            bt.devices.iter().find(|d| d.address == *addr)
                                        {
                                            action = UnifiedClick::ToggleBtDevice(
                                                dev.clone(),
                                                bt_arc.clone(),
                                            );
                                        }
                                        break;
                                    }
                                }
                            } else if uc.subview == ControlsSubView::Wifi
                                && uc
                                    .layout
                                    .controls_rect
                                    .is_some_and(|cr| rect_contains(&cr, x, y))
                            {
                                for (ssid, rect) in &uc.layout.wifi_net_rects {
                                    if rect_contains(rect, x, y) {
                                        if let Some(net) =
                                            wifi.networks.iter().find(|n| n.ssid == *ssid)
                                        {
                                            action = UnifiedClick::ToggleWifiNet(
                                                net.clone(),
                                                wifi_arc.clone(),
                                            );
                                        }
                                        break;
                                    }
                                }
                            } else {
                                for tile in &uc.layout.tiles {
                                    if tile.chevron_rect.is_some_and(|cr| rect_contains(&cr, x, y))
                                    {
                                        if tile.id == "wifi" {
                                            uc.subview = ControlsSubView::Wifi;
                                            uc.subview_scroll = 0;
                                            uc.hover_subview_key = None;
                                            owner_key_for_resize = uc.owner_dock_key;
                                            refresh_wifi_async(wifi_arc.clone(), false);
                                            action = UnifiedClick::ResizeAndRedraw;
                                        } else if tile.id == "bluetooth" {
                                            uc.subview = ControlsSubView::Bluetooth;
                                            uc.subview_scroll = 0;
                                            uc.hover_subview_key = None;
                                            owner_key_for_resize = uc.owner_dock_key;
                                            refresh_bluetooth_async(bt_arc.clone(), false);
                                            action = UnifiedClick::ResizeAndRedraw;
                                        }
                                        break;
                                    } else if rect_contains(&tile.rect, x, y) {
                                        let id = tile.id.clone();
                                        uc.pressed_tile = Some((id.clone(), Instant::now()));
                                        if tile_is_async_toggle(&id) {
                                            uc.pending_tiles.insert(id.clone(), Instant::now());
                                        }
                                        start_anim = true;
                                        action = UnifiedClick::Tile(
                                            id,
                                            custom_toggles.clone(),
                                            status_arc.clone(),
                                        );
                                        break;
                                    }
                                }
                            }

                            if matches!(action, UnifiedClick::None) && ns.access_allowed {
                                for (i, item) in ns
                                    .items
                                    .iter()
                                    .skip(uc.scroll_offset)
                                    .take(uc.layout.visible_notif_cards)
                                    .enumerate()
                                {
                                    if let Some(xr) = uc.layout.dismiss_rects.get(i) {
                                        if rect_contains(xr, x, y) {
                                            action =
                                                UnifiedClick::Dismiss(item.id, notif_arc.clone());
                                            break;
                                        }
                                    }
                                }
                            }

                            if matches!(action, UnifiedClick::None) {
                                if let Some(&(abs, _)) = uc
                                    .layout
                                    .apps_row_rects
                                    .iter()
                                    .find(|(_, r)| rect_contains(r, x, y))
                                {
                                    let filtered =
                                        filter_start_apps(&all_apps, &uc.apps_query, &pins);
                                    if let Some(entry) = filtered.get(abs) {
                                        action = UnifiedClick::LaunchApp((*entry).clone());
                                    }
                                } else if let Some(&(pwr, _)) = uc
                                    .layout
                                    .apps_power_rects
                                    .iter()
                                    .find(|(_, r)| rect_contains(r, x, y))
                                {
                                    if pwr == PowerAction::PowerMenu {
                                        owner_key_for_resize = uc.owner_dock_key;
                                        action = UnifiedClick::Power(PowerAction::PowerMenu);
                                    } else {
                                        uc.apps_confirm_power = None;
                                        action = UnifiedClick::Power(pwr);
                                    }
                                } else if let Some(&(tidx, _)) = uc
                                    .layout
                                    .tray_item_rects
                                    .iter()
                                    .find(|(_, r)| rect_contains(r, x, y))
                                {
                                    if let Some(item) = uc.tray_items.get(tidx).cloned() {
                                        action = UnifiedClick::TrayActivate(item);
                                    }
                                } else if uc
                                    .layout
                                    .media_prev_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                                {
                                    action = UnifiedClick::MediaAct(MediaAction::Prev);
                                } else if uc
                                    .layout
                                    .media_play_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                                {
                                    action = UnifiedClick::MediaAct(MediaAction::PlayPause);
                                } else if uc
                                    .layout
                                    .media_next_rect
                                    .is_some_and(|r| rect_contains(&r, x, y))
                                {
                                    action = UnifiedClick::MediaAct(MediaAction::Next);
                                } else if let Some(sr) = uc.layout.media_seek_rect {
                                    if media.can_seek && rect_contains(&sr, x, y) {
                                        let frac =
                                            ((x - sr.left) / (sr.right - sr.left)).clamp(0.0, 1.0);
                                        action = UnifiedClick::MediaSeek(
                                            frac as f64 * media.duration_secs,
                                        );
                                    }
                                }
                            }
                        }

                        if start_anim {
                            st.ensure_unified_anim_timer();
                            st.redraw_unified_center();
                        }

                        match &action {
                            UnifiedClick::Redraw => st.redraw_unified_center(),
                            UnifiedClick::ResizeAndRedraw => {
                                if let Some(k) = owner_key_for_resize {
                                    st.position_and_resize_unified_center(k);
                                }
                                st.redraw_unified_center();
                            }
                            UnifiedClick::SelectAudioDevice(dev_id) => {
                                let _ = set_default_audio_output(dev_id);
                                if let Some(uc) = st.unified_center.as_mut() {
                                    uc.audio = read_audio_state();
                                    uc.audio_devices = list_audio_output_devices();
                                    uc.subview = ControlsSubView::Main;
                                    uc.subview_scroll = 0;
                                    uc.hover_subview_key = None;
                                }
                                if let Some(k) = owner_key_for_resize {
                                    st.position_and_resize_unified_center(k);
                                }
                                st.redraw_unified_center();
                            }
                            UnifiedClick::Power(PowerAction::PowerMenu) => {
                                st.show_power_menu(owner_key_for_resize);
                            }
                            UnifiedClick::OpenAccessSettings
                            | UnifiedClick::LaunchApp(_)
                            | UnifiedClick::Power(_) => {
                                st.hide_unified_center();
                            }
                            UnifiedClick::TrayActivate(item) => {
                                st.hide_unified_center();
                                if item.is_riceland {
                                    st.open_settings_gui();
                                }
                            }
                            _ => {}
                        }
                    }
                }
            });

            match action {
                UnifiedClick::Tile(id, customs, status_arc) => {
                    let close_after = trigger_tile_by_id(&id, &customs, status_arc);
                    if close_after {
                        APP_STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    st.hide_unified_center();
                                }
                            }
                        });
                    }
                }
                UnifiedClick::ToggleBtDevice(dev, arc) => toggle_bluetooth_device_async(dev, arc),
                UnifiedClick::ToggleWifiNet(net, arc) => toggle_wifi_network_async(net, arc),
                UnifiedClick::ScanBt(arc) => refresh_bluetooth_async(arc, true),
                UnifiedClick::ScanWifi(arc) => refresh_wifi_async(arc, true),
                UnifiedClick::ClearAll(arc) => clear_all_notifications(arc),
                UnifiedClick::Dismiss(id, arc) => dismiss_notification(id, arc),
                UnifiedClick::OpenAccessSettings => open_notification_access_settings(),
                UnifiedClick::LaunchApp(app) => launch_start_app(&app),
                UnifiedClick::Power(act) => execute_power_action(act),
                UnifiedClick::TrayActivate(item) => {
                    if !item.is_riceland {
                        activate_tray_app(&item);
                    }
                }
                UnifiedClick::MediaAct(act) => trigger_media_action(act),
                UnifiedClick::MediaSeek(pos) => seek_media_to(pos),
                UnifiedClick::Redraw
                | UnifiedClick::ResizeAndRedraw
                | UnifiedClick::SelectAudioDevice(_)
                | UnifiedClick::None => {}
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn window_preview_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_window_preview();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(wp) = st.window_preview.as_mut() {
                            if !wp.tracking_mouse {
                                let mut tme = TRACKMOUSEEVENT {
                                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: hwnd,
                                    dwHoverTime: 0,
                                };
                                let _ = TrackMouseEvent(&mut tme);
                                wp.tracking_mouse = true;
                            }
                            wp.hide_deadline = None;
                            let hit = WindowPreviewSurface::hit_test(
                                wp.windows.len(),
                                x_px / wp.scale,
                                y_px / wp.scale,
                            );
                            if hit != wp.hover {
                                wp.hover = hit;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_window_preview();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(wp) = st.window_preview.as_mut() {
                            wp.tracking_mouse = false;
                            if wp.hover != PreviewHit::None {
                                wp.hover = PreviewHit::None;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_window_preview();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => LRESULT(0),
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut focus_hwnd: Option<isize> = None;
            let mut close_hwnd: Option<isize> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(wp) = st.window_preview.as_ref() {
                            match WindowPreviewSurface::hit_test(
                                wp.windows.len(),
                                x_px / wp.scale,
                                y_px / wp.scale,
                            ) {
                                PreviewHit::Card(idx) => {
                                    focus_hwnd = wp.windows.get(idx).map(|w| w.hwnd);
                                }
                                PreviewHit::Close(idx) => {
                                    close_hwnd = wp.windows.get(idx).map(|w| w.hwnd);
                                }
                                PreviewHit::None => {}
                            }
                        }
                        if focus_hwnd.is_some() || close_hwnd.is_some() {
                            st.hide_window_preview();
                        }
                    }
                }
            });
            if let Some(raw) = focus_hwnd {
                let target = HWND(raw as *mut core::ffi::c_void);
                if IsIconic(target).as_bool() {
                    let _ = ShowWindow(target, SW_RESTORE);
                }
                let _ = SetForegroundWindow(target);
                post_to_controller(WM_APP_WIN_EVENT);
            } else if let Some(raw) = close_hwnd {
                let target = HWND(raw as *mut core::ffi::c_void);
                let _ = PostMessageW(target, WM_CLOSE, WPARAM(0), LPARAM(0));
                post_to_controller(WM_APP_WIN_EVENT);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn media_card_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_media_card();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut seek_to: Option<f64> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let media = st.current_media();
                        if let Some(mc) = st.media_card.as_mut() {
                            let x = x_px / mc.scale;
                            let y = y_px / mc.scale;
                            let tl = MediaCardSurface::timeline_rect();
                            if media.can_seek && rect_contains(&tl, x, y) {
                                mc.dragging_seek = true;
                                let _ = SetCapture(hwnd);
                                let frac = ((x - tl.left) / (tl.right - tl.left)).clamp(0.0, 1.0);
                                seek_to = Some(frac as f64 * media.duration_secs);
                            }
                        }
                    }
                }
            });
            if let Some(pos) = seek_to {
                seek_media_to(pos);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut dirty = false;
                        if let Some(mc) = st.media_card.as_mut() {
                            let x = x_px / mc.scale;
                            let y = y_px / mc.scale;
                            let (pr, pl, nx) = MediaCardSurface::transport_rects();
                            let h = if rect_contains(&pr, x, y) {
                                MediaCardHover::Prev
                            } else if rect_contains(&pl, x, y) {
                                MediaCardHover::PlayPause
                            } else if rect_contains(&nx, x, y) {
                                MediaCardHover::Next
                            } else {
                                MediaCardHover::None
                            };
                            if h != mc.hover {
                                mc.hover = h;
                                dirty = true;
                            }
                        }
                        if dirty {
                            st.redraw_media_card();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut action: Option<MediaAction> = None;
            let mut seek_to: Option<f64> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let media = st.current_media();
                        if let Some(mc) = st.media_card.as_mut() {
                            let x = x_px / mc.scale;
                            let y = y_px / mc.scale;
                            if mc.dragging_seek {
                                mc.dragging_seek = false;
                                let _ = ReleaseCapture();
                                if media.can_seek {
                                    let tl = MediaCardSurface::timeline_rect();
                                    let frac =
                                        ((x - tl.left) / (tl.right - tl.left)).clamp(0.0, 1.0);
                                    seek_to = Some(frac as f64 * media.duration_secs);
                                }
                                return;
                            }
                            let (pr, pl, nx) = MediaCardSurface::transport_rects();
                            if rect_contains(&pr, x, y) {
                                action = Some(MediaAction::Prev);
                            } else if rect_contains(&pl, x, y) {
                                action = Some(MediaAction::PlayPause);
                            } else if rect_contains(&nx, x, y) {
                                action = Some(MediaAction::Next);
                            }
                        }
                    }
                }
            });
            if let Some(pos) = seek_to {
                seek_media_to(pos);
            } else if let Some(act) = action {
                trigger_media_action(act);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn tray_popover_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.redraw_tray_popover();
                    }
                }
            });
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(pop) = st.tray_popover.as_mut() {
                            if !pop.tracking_mouse {
                                let mut tme = TRACKMOUSEEVENT {
                                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: hwnd,
                                    dwHoverTime: 0,
                                };
                                let _ = TrackMouseEvent(&mut tme);
                                pop.tracking_mouse = true;
                            }
                            let x_dip = x_px / pop.scale;
                            let y_dip = y_px / pop.scale;
                            let hit = (0..pop.items.len()).find(|&i| {
                                rect_contains(&TrayPopoverSurface::cell_rect(i), x_dip, y_dip)
                            });
                            if hit != pop.hover_index {
                                pop.hover_index = hit;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_tray_popover();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut changed = false;
                        if let Some(pop) = st.tray_popover.as_mut() {
                            pop.tracking_mouse = false;
                            if pop.hover_index.is_some() {
                                pop.hover_index = None;
                                changed = true;
                            }
                        }
                        if changed {
                            st.redraw_tray_popover();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONDOWN => LRESULT(0),
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut clicked: Option<TrayAppItem> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(pop) = st.tray_popover.as_ref() {
                            let x_dip = x_px / pop.scale;
                            let y_dip = y_px / pop.scale;
                            if let Some(idx) = (0..pop.items.len()).find(|&i| {
                                rect_contains(&TrayPopoverSurface::cell_rect(i), x_dip, y_dip)
                            }) {
                                clicked = pop.items.get(idx).cloned();
                            }
                        }
                        if clicked.is_some() {
                            st.hide_tray_popover();
                        }
                    }
                }
            });
            if let Some(item) = clicked {
                if item.is_riceland {
                    APP_STATE.with(|s| {
                        if let Ok(b) = s.try_borrow() {
                            if let Some(st) = b.as_ref() {
                                st.open_settings_gui();
                            }
                        }
                    });
                } else {
                    activate_tray_app(&item);
                }
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut hit_item: Option<TrayAppItem> = None;
                        let mut owner_key = None;
                        if let Some(pop) = st.tray_popover.as_ref() {
                            owner_key = pop.owner_dock_key;
                            let x_dip = x_px / pop.scale;
                            let y_dip = y_px / pop.scale;
                            if let Some(idx) = (0..pop.items.len()).find(|&i| {
                                rect_contains(&TrayPopoverSurface::cell_rect(i), x_dip, y_dip)
                            }) {
                                hit_item = pop.items.get(idx).cloned();
                            }
                        }
                        if let Some(item) = hit_item {
                            let mon = owner_key
                                .and_then(|k| st.docks.get(&k).map(|d| d.monitor.clone()))
                                .or_else(|| {
                                    st.primary_dock_key()
                                        .and_then(|k| st.docks.get(&k).map(|d| d.monitor.clone()))
                                });
                            if let Some(mon) = mon {
                                let mut entries = vec![
                                    ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_OPEN,
                                        label: "Open".into(),
                                        icon: ContextMenuIcon::Open,
                                        checked: None,
                                        danger: false,
                                        shortcut: None,
                                    }),
                                    ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_NATIVE,
                                        label: "Windows Tray".into(),
                                        icon: ContextMenuIcon::Tray,
                                        checked: None,
                                        danger: false,
                                        shortcut: Some("Win+B".into()),
                                    }),
                                ];
                                if !item.is_riceland {
                                    entries.push(ContextMenuEntry::Separator);
                                    entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                        id: TRAY_CTX_KILL,
                                        label: "End Background Process".into(),
                                        icon: ContextMenuIcon::Close,
                                        checked: None,
                                        danger: true,
                                        shortcut: None,
                                    }));
                                }
                                let mut pt = POINT::default();
                                let _ = GetCursorPos(&mut pt);
                                st.show_context_menu(
                                    entries,
                                    ContextMenuTarget::TrayApp { item },
                                    pt,
                                    mon,
                                    true,
                                );
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn controller_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_ICON => {
            let ev = (lparam.0 & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                let enabled = APP_STATE.with(|s| {
                    s.try_borrow()
                        .ok()
                        .and_then(|b| b.as_ref().map(|st| st.config.enabled))
                        .unwrap_or(true)
                });
                show_tray_context_menu(hwnd, enabled);
            } else if ev == WM_LBUTTONDBLCLK {
                APP_STATE.with(|s| {
                    if let Ok(b) = s.try_borrow() {
                        if let Some(st) = b.as_ref() {
                            st.open_settings_gui();
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let cmd = wparam.0 & 0xFFFF;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        match cmd {
                            IDM_SETTINGS => st.open_settings_gui(),
                            IDM_TOGGLE => st.toggle_enabled(),
                            IDM_RESTART => st.restart_self(),
                            IDM_RELOAD => {
                                st.config = Config::load_or_create();
                                st.win_settings = WindowsTaskbarSettings::read_from_registry();
                                st.sync_taskbar_and_docks(true);
                            }
                            IDM_OPEN_CONFIG_DIR => open_config_folder(),
                            IDM_QUIT => {
                                st.destroy_all_docks();
                                restore_native_taskbars();
                                PostQuitMessage(0);
                            }
                            _ => {}
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_CONFIG_CHANGED => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if st
                            .self_save_until
                            .is_some_and(|until| Instant::now() < until)
                        {
                            return;
                        }
                        let prev = st.config.clone();
                        st.config = Config::load_or_create();
                        st.apply_config_update(&prev);
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_WIN_SETTINGS_CHANGED | WM_SETTINGCHANGE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let latest = WindowsTaskbarSettings::read_from_registry();
                        let changed = latest.mm_taskbar_mode != st.win_settings.mm_taskbar_mode;
                        if changed {
                            st.win_settings = latest;
                            st.sync_taskbar_and_docks(true);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.sync_taskbar_and_docks(true);
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_WIN_EVENT => {
            let _ = SetTimer(hwnd, TIMER_DEBOUNCE_REFRESH, 60, None);
            LRESULT(0)
        }
        WM_APP_WIDGETS_UPDATED => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(uc) = st.unified_center.as_mut() {
                            uc.pending_tiles.clear();
                        }
                        st.refresh_windows_and_redraw(false);
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_TOGGLE_START_MENU => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(k) = st.dock_key_for_cursor() {
                            st.toggle_start_menu_for_dock(k);
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_VIZ_WAKE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.start_viz_timer_if_needed();
                    }
                }
            });
            LRESULT(0)
        }
        WM_APP_TRIM_RAM => {
            let _ = SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
            LRESULT(0)
        }
        WM_TIMER => {
            match wparam.0 {
                TIMER_DEBOUNCE_REFRESH => {
                    let _ = KillTimer(hwnd, TIMER_DEBOUNCE_REFRESH);
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.refresh_windows_and_redraw(false);
                            }
                        }
                    });
                }
                TIMER_CLOCK => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                if st.config.enabled && st.config.layout.show_clock {
                                    let keys: Vec<isize> = st.docks.keys().copied().collect();
                                    for k in keys {
                                        st.redraw_dock(k);
                                    }
                                }
                            }
                        }
                    });
                }
                TIMER_ANIM => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.step_animations();
                            }
                        }
                    });
                }
                TIMER_HOVER_EXPAND => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.check_hover_expand();
                            }
                        }
                    });
                }
                TIMER_TASKBAR_GUARD => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.guard_hidden_taskbars();
                                if st.config.enabled
                                    && (st.config.layout.hide_dock_in_fullscreen
                                        || st.config.layout.hide_visualizer_in_fullscreen)
                                {
                                    st.refresh_windows_and_redraw(false);
                                }
                            }
                        }
                    });
                }
                TIMER_MEDIA_TICK => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.redraw_media_card();
                                if st
                                    .unified_center
                                    .as_ref()
                                    .is_some_and(|uc| uc.visible && uc.layout.media_rect.is_some())
                                {
                                    st.redraw_unified_center();
                                }
                            }
                        }
                    });
                }
                TIMER_VIZ => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.tick_visualizer();
                            }
                        }
                    });
                }
                TIMER_UNIFIED_ANIM => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.tick_unified_animations();
                            }
                        }
                    });
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            let id = wparam.0 as i32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if id == HOTKEY_TOGGLE_DOCK {
                            st.toggle_enabled();
                        } else if id == HOTKEY_START_MENU {
                            if let Some(k) = st.primary_dock_key() {
                                st.toggle_start_menu_for_dock(k);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = UnregisterHotKey(hwnd, HOTKEY_TOGGLE_DOCK);
            let _ = UnregisterHotKey(hwnd, HOTKEY_START_MENU);
            clear_controller_hwnd();
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(mut st) = b.take() {
                        if let Some(kh) = st.kb_hook.take() {
                            let _ = UnhookWindowsHookEx(kh);
                        }
                        for h in st.event_hooks.drain(..) {
                            let _ = UnhookWinEvent(h);
                        }
                        if let Some(pop) = st.usage_popover.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(pop) = st.tray_popover.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(pop) = st.start_menu.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(pop) = st.unified_center.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(pop) = st.media_card.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(pop) = st.window_preview.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        st.viz_enabled.store(false, Ordering::Relaxed);
                        for (_, v) in st.visualizers.drain() {
                            let _ = DestroyWindow(v.hwnd);
                        }
                        if let Some(vh) = st.volume_hud.take() {
                            let _ = DestroyWindow(vh.hwnd);
                        }
                        if let Some(cm) = st.context_menu.take() {
                            let _ = DestroyWindow(cm.hwnd);
                        }
                        if st.anim_running {
                            let _ = timeEndPeriod(1);
                        }
                        st.destroy_all_docks();
                        st.tray = None;
                    }
                }
            });
            restore_native_taskbars();
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn dock_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let key = hwnd.0 as isize;
    match msg {
        WM_NCHITTEST => {
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hit = APP_STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().and_then(|st| {
                            st.docks.get(&key).map(|d| {
                                let cx = sx - d.canvas_x_px;
                                let cy = sy - d.canvas_y_px;
                                let r = d.visible_client_rect;
                                cx >= r.left && cx <= r.right && cy >= r.top && cy <= r.bottom
                            })
                        })
                    })
                    .unwrap_or(false)
            });
            LRESULT(if hit {
                HTCLIENT as isize
            } else {
                HTTRANSPARENT as isize
            })
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut drag_handled = false;
                        let mut hide_pops_for_drag = false;
                        let mut rebuild_dock_items = false;

                        if let Some(dock) = st.docks.get_mut(&key) {
                            if let Some(ref mut drag) = dock.icon_drag {
                                let x_dip = (x_px - dock.visible_client_rect.left as f32)
                                    / dock.monitor.scale;
                                drag.cur_x_dip = x_dip;
                                if !drag.active && (x_dip - drag.start_x_dip).abs() >= 6.0 {
                                    drag.active = true;
                                    hide_pops_for_drag = true;
                                }
                                if drag.active {
                                    drag_handled = true;
                                    let target_slot = dock
                                        .layout
                                        .slots
                                        .iter()
                                        .min_by(|a, b| {
                                            let ac = (a.rect.left + a.rect.right) * 0.5;
                                            let bc = (b.rect.left + b.rect.right) * 0.5;
                                            (ac - x_dip)
                                                .abs()
                                                .partial_cmp(&(bc - x_dip).abs())
                                                .unwrap_or(std::cmp::Ordering::Equal)
                                        })
                                        .and_then(|sl| dock.items.get(sl.index).cloned());

                                    if let Some(target_item) = target_slot {
                                        if target_item.key != drag.item_key {
                                            if drag.is_pinned && target_item.is_pinned {
                                                if let (Some(from_pid), Some(to_pid)) = (
                                                    drag.pinned_id.as_deref(),
                                                    target_item.pinned_id.as_deref(),
                                                ) {
                                                    let fi = st
                                                        .config
                                                        .pinned_apps
                                                        .iter()
                                                        .position(|p| p.id == from_pid);
                                                    let ti = st
                                                        .config
                                                        .pinned_apps
                                                        .iter()
                                                        .position(|p| p.id == to_pid);
                                                    if let (Some(f), Some(t)) = (fi, ti) {
                                                        let moved = st.config.pinned_apps.remove(f);
                                                        st.config.pinned_apps.insert(t, moved);
                                                        drag.config_dirty = true;
                                                        rebuild_dock_items = true;
                                                    }
                                                }
                                            } else if !drag.is_pinned && !target_item.is_pinned {
                                                let fi = dock
                                                    .stable_order
                                                    .iter()
                                                    .position(|k| k == &drag.item_key);
                                                let ti = dock
                                                    .stable_order
                                                    .iter()
                                                    .position(|k| k == &target_item.key);
                                                if let (Some(f), Some(t)) = (fi, ti) {
                                                    let moved = dock.stable_order.remove(f);
                                                    dock.stable_order.insert(t, moved);
                                                    rebuild_dock_items = true;
                                                }
                                            } else if !drag.is_pinned
                                                && target_item.is_pinned
                                                && st.config.layout.show_pinned_apps
                                            {
                                                if let Some(src_item) = dock
                                                    .items
                                                    .iter()
                                                    .find(|it| it.key == drag.item_key)
                                                    .cloned()
                                                {
                                                    if !src_item.exe_path.is_empty() {
                                                        let new_pin =
                                                            make_pinned_from_item(&src_item);
                                                        let new_id = new_pin.id.clone();
                                                        let insert_at = target_item
                                                            .pinned_id
                                                            .as_deref()
                                                            .and_then(|pid| {
                                                                st.config
                                                                    .pinned_apps
                                                                    .iter()
                                                                    .position(|p| p.id == pid)
                                                            })
                                                            .unwrap_or(st.config.pinned_apps.len());
                                                        st.config
                                                            .pinned_apps
                                                            .insert(insert_at, new_pin);
                                                        drag.is_pinned = true;
                                                        drag.pinned_id = Some(new_id.clone());
                                                        drag.item_key = format!("pin:{}", new_id);
                                                        drag.config_dirty = true;
                                                        rebuild_dock_items = true;
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }

                        if hide_pops_for_drag {
                            st.hide_all_popovers();
                        }
                        if rebuild_dock_items {
                            let all_windows = enumerate_user_windows();
                            let media = st.current_media();
                            let usage = st.current_usage();
                            if let Some(dock) = st.docks.get_mut(&key) {
                                let (items, _) = build_dock_items_for_monitor(
                                    &st.config,
                                    &all_windows,
                                    dock.monitor.hmonitor,
                                    dock.monitor.is_primary,
                                    st.effective.window_filter_mode,
                                    &mut dock.stable_order,
                                );
                                dock.hover_amounts = vec![0.0; items.len()];
                                dock.hover_index = None;
                                dock.items = items;
                                let max_w_dip =
                                    ((dock.monitor.width() as f32 / dock.monitor.scale) - 24.0)
                                        .max(200.0);
                                dock.layout = compute_dock_layout(
                                    &st.config,
                                    &dock.items,
                                    &media,
                                    &usage,
                                    max_w_dip,
                                );
                            }
                        }
                        if drag_handled {
                            st.redraw_dock(key);
                            return;
                        }

                        let mut start_anim = false;
                        let mut widget_changed = false;
                        let mut new_widget = HoverWidget::None;

                        let hover_expand_enabled = st.config.layout.hover_expand;
                        if let Some(dock) = st.docks.get_mut(&key) {
                            if !dock.tracking_mouse {
                                let mut tme = TRACKMOUSEEVENT {
                                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: hwnd,
                                    dwHoverTime: 0,
                                };
                                let _ = TrackMouseEvent(&mut tme);
                                dock.tracking_mouse = true;
                            }
                            if !dock.is_expanded
                                && hover_expand_enabled
                                && !dock.is_fullscreen_hidden
                            {
                                dock.is_expanded = true;
                                dock.collapse_deadline = None;
                                start_anim = true;
                            }
                            if dock.is_expanded {
                                let x_dip = (x_px - dock.visible_client_rect.left as f32)
                                    / dock.monitor.scale;
                                let y_dip = (y_px - dock.visible_client_rect.top as f32)
                                    / dock.monitor.scale;

                                let hit = dock
                                    .layout
                                    .slots
                                    .iter()
                                    .find(|slot| rect_contains(&slot.rect, x_dip, y_dip))
                                    .map(|slot| slot.index);
                                if hit != dock.hover_index {
                                    dock.hover_index = hit;
                                    start_anim = true;
                                }

                                if dock
                                    .layout
                                    .start_rect
                                    .is_some_and(|sr| rect_contains(&sr, x_dip, y_dip))
                                {
                                    new_widget = HoverWidget::Start;
                                } else if let Some((cidx, _)) = dock
                                    .layout
                                    .custom_menu_rects
                                    .iter()
                                    .enumerate()
                                    .find(|(_, (_, _, cr))| rect_contains(cr, x_dip, y_dip))
                                {
                                    new_widget = HoverWidget::CustomMenu(cidx);
                                } else if let Some(ref m) = dock.layout.media {
                                    if rect_contains(&m.prev, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaPrev;
                                    } else if rect_contains(&m.play_pause, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaPlayPause;
                                    } else if rect_contains(&m.next, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaNext;
                                    } else if rect_contains(&m.container, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaPill;
                                    }
                                }
                                if new_widget == HoverWidget::None {
                                    if let Some(ur) = dock.layout.usage_rect {
                                        if rect_contains(&ur, x_dip, y_dip) {
                                            new_widget = HoverWidget::Usage;
                                        }
                                    }
                                }
                                if new_widget == HoverWidget::None {
                                    if let Some(tr) = dock.layout.tray_rect {
                                        if rect_contains(&tr, x_dip, y_dip) {
                                            new_widget = HoverWidget::Tray;
                                        }
                                    }
                                }
                                if new_widget == HoverWidget::None {
                                    if let Some(cr) = dock.layout.clock_rect {
                                        if rect_contains(&cr, x_dip, y_dip) {
                                            new_widget = HoverWidget::Clock;
                                        }
                                    }
                                }

                                if new_widget != dock.hover_widget {
                                    dock.hover_widget = new_widget;
                                    widget_changed = true;
                                }
                            }
                        }

                        if widget_changed {
                            st.redraw_dock(key);
                        }
                        if start_anim {
                            st.ensure_anim_timer();
                        }
                        st.update_window_preview(key);
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut start_anim = false;
                        let mut widget_changed = false;
                        if let Some(dock) = st.docks.get_mut(&key) {
                            dock.tracking_mouse = false;
                            if dock.hover_index.is_some() {
                                dock.hover_index = None;
                                start_anim = true;
                            }
                            if dock.hover_widget != HoverWidget::None {
                                dock.hover_widget = HoverWidget::None;
                                widget_changed = true;
                            }
                        }
                        if let Some(wp) = st.window_preview.as_mut() {
                            if wp
                                .pending_target
                                .as_ref()
                                .is_some_and(|(dk, _, _)| *dk == key)
                            {
                                wp.pending_target = None;
                            }
                        }
                        if widget_changed {
                            st.redraw_dock(key);
                        }
                        if start_anim {
                            st.ensure_anim_timer();
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let expanded = APP_STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref()
                            .and_then(|st| st.docks.get(&key).map(|d| d.is_expanded))
                    })
                    .unwrap_or(false)
            });
            if expanded {
                let step = if delta > 0 { 0.04 } else { -0.04 };
                let mut next_audio = adjust_volume_delta(step);
                if delta > 0 && next_audio.muted {
                    next_audio = toggle_mute();
                }
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            if let Some(uc) = st.unified_center.as_mut() {
                                uc.audio = next_audio.clone();
                            }
                            st.redraw_unified_center();
                            st.show_volume_hud(key, next_audio);
                        }
                    }
                });
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut captured = false;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(dock) = st.docks.get_mut(&key) {
                            if dock.is_expanded {
                                let x_dip = (x_px - dock.visible_client_rect.left as f32)
                                    / dock.monitor.scale;
                                let y_dip = (y_px - dock.visible_client_rect.top as f32)
                                    / dock.monitor.scale;
                                if let Some(slot) = dock
                                    .layout
                                    .slots
                                    .iter()
                                    .find(|sl| rect_contains(&sl.rect, x_dip, y_dip))
                                {
                                    if let Some(it) = dock.items.get(slot.index) {
                                        dock.icon_drag = Some(DockIconDrag {
                                            item_key: it.key.clone(),
                                            pinned_id: it.pinned_id.clone(),
                                            is_pinned: it.is_pinned,
                                            start_x_dip: x_dip,
                                            cur_x_dip: x_dip,
                                            active: false,
                                            config_dirty: false,
                                        });
                                        captured = true;
                                    }
                                }
                            }
                        }
                    }
                }
            });
            if captured {
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let finished = st.docks.get_mut(&key).and_then(|d| d.icon_drag.take());
                        if let Some(drag) = finished {
                            if drag.config_dirty {
                                st.save_config_silently();
                                st.refresh_windows_and_redraw(true);
                            } else if drag.active {
                                st.redraw_dock(key);
                            }
                        }
                    }
                }
            });
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let mut finished_drag = false;
            let mut had_capture = false;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        if let Some(drag) = st.docks.get_mut(&key).and_then(|d| d.icon_drag.take())
                        {
                            had_capture = true;
                            if drag.active {
                                finished_drag = true;
                                if drag.config_dirty {
                                    st.save_config_silently();
                                    st.refresh_windows_and_redraw(true);
                                } else {
                                    st.redraw_dock(key);
                                }
                            }
                        }
                    }
                }
            });
            if had_capture {
                let _ = ReleaseCapture();
            }
            if finished_drag {
                return LRESULT(0);
            }

            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

            enum ClickResult {
                None,
                StartMenu,
                CustomMenu(String),
                ToggleMediaCard,
                MediaAction(MediaAction),
                App(DockItem),
                ToggleUsage,
                ToggleTray,
                UnifiedCenter,
            }

            let mut res = ClickResult::None;
            APP_STATE.with(|s| {
                if let Ok(b) = s.try_borrow() {
                    if let Some(st) = b.as_ref() {
                        if let Some(dock) = st.docks.get(&key) {
                            if !dock.is_expanded {
                                return;
                            }
                            let x_dip =
                                (x_px - dock.visible_client_rect.left as f32) / dock.monitor.scale;
                            let y_dip =
                                (y_px - dock.visible_client_rect.top as f32) / dock.monitor.scale;

                            if dock
                                .layout
                                .start_rect
                                .is_some_and(|sr| rect_contains(&sr, x_dip, y_dip))
                            {
                                res = ClickResult::StartMenu;
                            } else if let Some((cid, _, _)) = dock
                                .layout
                                .custom_menu_rects
                                .iter()
                                .find(|(_, _, cr)| rect_contains(cr, x_dip, y_dip))
                            {
                                res = ClickResult::CustomMenu(cid.clone());
                            } else if let Some(ref m) = dock.layout.media {
                                if rect_contains(&m.prev, x_dip, y_dip) {
                                    res = ClickResult::MediaAction(MediaAction::Prev);
                                } else if rect_contains(&m.play_pause, x_dip, y_dip) {
                                    res = ClickResult::MediaAction(MediaAction::PlayPause);
                                } else if rect_contains(&m.next, x_dip, y_dip) {
                                    res = ClickResult::MediaAction(MediaAction::Next);
                                } else if rect_contains(&m.container, x_dip, y_dip) {
                                    res = ClickResult::ToggleMediaCard;
                                }
                            }
                            if matches!(res, ClickResult::None) {
                                if let Some(slot) = dock
                                    .layout
                                    .slots
                                    .iter()
                                    .find(|sl| rect_contains(&sl.rect, x_dip, y_dip))
                                {
                                    if let Some(it) = dock.items.get(slot.index) {
                                        res = ClickResult::App(it.clone());
                                    }
                                }
                            }
                            if matches!(res, ClickResult::None) {
                                if let Some(ref ur) = dock.layout.usage_rect {
                                    if rect_contains(ur, x_dip, y_dip) {
                                        res = ClickResult::ToggleUsage;
                                    }
                                }
                            }
                            if matches!(res, ClickResult::None) {
                                if let Some(ref tr) = dock.layout.tray_rect {
                                    if rect_contains(tr, x_dip, y_dip) {
                                        res = ClickResult::ToggleTray;
                                    }
                                }
                            }
                            if matches!(res, ClickResult::None) {
                                if let Some(ref cr) = dock.layout.clock_rect {
                                    if rect_contains(cr, x_dip, y_dip) {
                                        res = ClickResult::UnifiedCenter;
                                    }
                                }
                            }
                        }
                    }
                }
            });

            match res {
                ClickResult::StartMenu => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_start_menu_for_dock(key);
                            }
                        }
                    });
                }
                ClickResult::CustomMenu(cid) => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_custom_menu_for_dock(key, &cid);
                            }
                        }
                    });
                }
                ClickResult::ToggleMediaCard => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_media_card_for_dock(key);
                            }
                        }
                    });
                }
                ClickResult::MediaAction(act) => trigger_media_action(act),
                ClickResult::App(item) => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.hide_all_popovers();
                            }
                        }
                    });
                    activate_or_toggle_item(&item);
                    post_to_controller(WM_APP_WIN_EVENT);
                }
                ClickResult::ToggleUsage => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_usage_popover_for_dock(key);
                            }
                        }
                    });
                }
                ClickResult::ToggleTray => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_tray_popover_for_dock(key);
                            }
                        }
                    });
                }
                ClickResult::UnifiedCenter => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.toggle_unified_center_for_dock(key);
                            }
                        }
                    });
                }
                ClickResult::None => {}
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            let mut path_args: Option<(String, String)> = None;
            let mut media_quick_toggle = false;
            APP_STATE.with(|s| {
                if let Ok(b) = s.try_borrow() {
                    if let Some(st) = b.as_ref() {
                        if let Some(dock) = st.docks.get(&key) {
                            let x_dip =
                                (x_px - dock.visible_client_rect.left as f32) / dock.monitor.scale;
                            let y_dip =
                                (y_px - dock.visible_client_rect.top as f32) / dock.monitor.scale;
                            if let Some(ref m) = dock.layout.media {
                                if rect_contains(&m.container, x_dip, y_dip) {
                                    media_quick_toggle = true;
                                    return;
                                }
                            }
                            if let Some(slot) = dock
                                .layout
                                .slots
                                .iter()
                                .find(|sl| rect_contains(&sl.rect, x_dip, y_dip))
                            {
                                if let Some(it) = dock.items.get(slot.index) {
                                    if !it.exe_path.is_empty() {
                                        path_args = Some((it.exe_path.clone(), it.args.clone()));
                                    }
                                }
                            }
                        }
                    }
                }
            });
            if media_quick_toggle {
                trigger_media_action(MediaAction::PlayPause);
            } else if let Some((path, args)) = path_args {
                launch_app(&path, &args);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            handle_dock_right_click(hwnd, key, x_px, y_px);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

enum DockRightClickZone {
    EmptyBar,
    App(DockItem),
    Start,
    CustomMenu(String, String),
    Media,
    Usage,
    Tray,
    Clock,
}

unsafe fn handle_dock_right_click(_hwnd: HWND, key: isize, x_px: f32, y_px: f32) {
    APP_STATE.with(|s| {
        if let Ok(mut b) = s.try_borrow_mut() {
            if let Some(st) = b.as_mut() {
                st.hide_all_popovers();
                let mut zone = DockRightClickZone::EmptyBar;
                let mut mon_opt: Option<MonitorInfo> = None;
                if let Some(dock) = st.docks.get(&key) {
                    mon_opt = Some(dock.monitor.clone());
                    if dock.is_expanded {
                        let x_dip =
                            (x_px - dock.visible_client_rect.left as f32) / dock.monitor.scale;
                        let y_dip =
                            (y_px - dock.visible_client_rect.top as f32) / dock.monitor.scale;
                        if let Some(slot) = dock
                            .layout
                            .slots
                            .iter()
                            .find(|sl| rect_contains(&sl.rect, x_dip, y_dip))
                        {
                            if let Some(item) = dock.items.get(slot.index).cloned() {
                                zone = DockRightClickZone::App(item);
                            }
                        } else if dock
                            .layout
                            .start_rect
                            .as_ref()
                            .is_some_and(|r| rect_contains(r, x_dip, y_dip))
                        {
                            zone = DockRightClickZone::Start;
                        } else if let Some((cid, _, _)) = dock
                            .layout
                            .custom_menu_rects
                            .iter()
                            .find(|(_, _, r)| rect_contains(r, x_dip, y_dip))
                        {
                            let label = st
                                .config
                                .dock_menus
                                .iter()
                                .find(|m| m.id == *cid)
                                .map(|m| m.label.clone())
                                .unwrap_or_else(|| "Menu".into());
                            zone = DockRightClickZone::CustomMenu(cid.clone(), label);
                        } else if dock
                            .layout
                            .media
                            .as_ref()
                            .is_some_and(|m| rect_contains(&m.container, x_dip, y_dip))
                        {
                            zone = DockRightClickZone::Media;
                        } else if dock
                            .layout
                            .usage_rect
                            .as_ref()
                            .is_some_and(|r| rect_contains(r, x_dip, y_dip))
                        {
                            zone = DockRightClickZone::Usage;
                        } else if dock
                            .layout
                            .tray_rect
                            .as_ref()
                            .is_some_and(|r| rect_contains(r, x_dip, y_dip))
                        {
                            zone = DockRightClickZone::Tray;
                        } else if dock
                            .layout
                            .clock_rect
                            .as_ref()
                            .is_some_and(|r| rect_contains(r, x_dip, y_dip))
                        {
                            zone = DockRightClickZone::Clock;
                        }
                    }
                }
                let Some(mon) = mon_opt else {
                    return;
                };

                let mut entries: Vec<ContextMenuEntry> = Vec::new();
                let mut hit_item: Option<DockItem> = None;
                let mut custom_menu_id: Option<String> = None;

                match zone {
                    DockRightClickZone::App(item) => {
                        if item.is_running() {
                            entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                id: CTX_FOCUS,
                                label: "Focus / Minimize".into(),
                                icon: ContextMenuIcon::Open,
                                checked: None,
                                danger: false,
                                shortcut: None,
                            }));
                        }
                        if !item.exe_path.is_empty() {
                            entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                id: CTX_NEW_INSTANCE,
                                label: if item.is_running() {
                                    "Open New Window".into()
                                } else {
                                    "Open".into()
                                },
                                icon: ContextMenuIcon::NewWindow,
                                checked: None,
                                danger: false,
                                shortcut: None,
                            }));
                            entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                id: CTX_TOGGLE_PIN,
                                label: if item.is_pinned {
                                    "Unpin from Dock".into()
                                } else {
                                    "Pin to Dock".into()
                                },
                                icon: ContextMenuIcon::Pin,
                                checked: None,
                                danger: false,
                                shortcut: None,
                            }));
                        }
                        if item.is_running() {
                            entries.push(ContextMenuEntry::Separator);
                            entries.push(ContextMenuEntry::Action(ContextMenuItem {
                                id: CTX_CLOSE,
                                label: "Close Window".into(),
                                icon: ContextMenuIcon::Close,
                                checked: None,
                                danger: true,
                                shortcut: None,
                            }));
                        }
                        hit_item = Some(item);
                    }
                    DockRightClickZone::Start => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_APPS_FEATURES,
                            label: "Installed Apps".into(),
                            icon: ContextMenuIcon::Taskbar,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_DISPLAY_SETTINGS,
                            label: "Display Settings".into(),
                            icon: ContextMenuIcon::NewWindow,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_SYSTEM_INFO,
                            label: "System".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_DEVICE_MGR,
                            label: "Device Manager".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_DISK_MGR,
                            label: "Disk Management".into(),
                            icon: ContextMenuIcon::Taskbar,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_NETWORK_SETTINGS,
                            label: "Network Connections".into(),
                            icon: ContextMenuIcon::Waves,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Separator);
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_TERMINAL,
                            label: "Terminal".into(),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_TASK_MANAGER,
                            label: "Task Manager".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: Some("Ctrl+Shift+Esc".into()),
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_WIN_SETTINGS,
                            label: "Windows Settings".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_EXPLORER,
                            label: "File Explorer".into(),
                            icon: ContextMenuIcon::NewWindow,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_RUN,
                            label: "Run".into(),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: Some("Win+R".into()),
                        }));
                        entries.push(ContextMenuEntry::Separator);
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_SETTINGS,
                            label: "Riceland Studio".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                    }
                    DockRightClickZone::CustomMenu(cid, label) => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_CUSTOM_MENU,
                            label: format!("Open {label}"),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_SETTINGS,
                            label: "Configure in Studio".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        custom_menu_id = Some(cid);
                    }
                    DockRightClickZone::Media => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_MEDIA_CARD,
                            label: "Open Media Card".into(),
                            icon: ContextMenuIcon::Music,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_MEDIA_PLAY_PAUSE,
                            label: "Play / Pause".into(),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_MEDIA_NEXT,
                            label: "Next Track".into(),
                            icon: ContextMenuIcon::NewWindow,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Separator);
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_TOGGLE_VIZ,
                            label: "Audio Wave Bars".into(),
                            icon: ContextMenuIcon::Waves,
                            checked: Some(st.config.layout.show_visualizer),
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_TOGGLE_MEDIA,
                            label: "Hide Music Widget".into(),
                            icon: ContextMenuIcon::Close,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                    }
                    DockRightClickZone::Clock => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_CONTROL_CENTER,
                            label: "Open Control Center".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Separator);
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_SOUND_SETTINGS,
                            label: "Sound Settings".into(),
                            icon: ContextMenuIcon::Music,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_DATE_SETTINGS,
                            label: "Date & Time Settings".into(),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_NOTIF_SETTINGS,
                            label: "Notification Settings".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                    }
                    DockRightClickZone::Usage => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_USAGE,
                            label: "Open AI Usage".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_HIDE_USAGE,
                            label: "Hide AI Usage".into(),
                            icon: ContextMenuIcon::Close,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                    }
                    DockRightClickZone::Tray => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_OPEN_TRAY,
                            label: "Open System Tray".into(),
                            icon: ContextMenuIcon::Open,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_TASK_MANAGER,
                            label: "Task Manager".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: Some("Ctrl+Shift+Esc".into()),
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_HIDE_TRAY,
                            label: "Hide Tray Button".into(),
                            icon: ContextMenuIcon::Close,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                    }
                    DockRightClickZone::EmptyBar => {
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_TASK_MANAGER,
                            label: "Task Manager".into(),
                            icon: ContextMenuIcon::Activity,
                            checked: None,
                            danger: false,
                            shortcut: Some("Ctrl+Shift+Esc".into()),
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_SETTINGS,
                            label: "Riceland Studio".into(),
                            icon: ContextMenuIcon::Sliders,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Separator);
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_RESTORE_TASKBAR,
                            label: "Restore Windows Taskbar".into(),
                            icon: ContextMenuIcon::Taskbar,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_RESTART,
                            label: "Restart Riceland".into(),
                            icon: ContextMenuIcon::Refresh,
                            checked: None,
                            danger: false,
                            shortcut: None,
                        }));
                        entries.push(ContextMenuEntry::Action(ContextMenuItem {
                            id: CTX_QUIT,
                            label: "Quit Riceland".into(),
                            icon: ContextMenuIcon::Power,
                            checked: None,
                            danger: true,
                            shortcut: None,
                        }));
                    }
                }

                let mut pt = POINT::default();
                let _ = GetCursorPos(&mut pt);
                if let Some(dock) = st.docks.get(&key) {
                    pt.y = dock.last_y_px;
                }
                st.show_context_menu(
                    entries,
                    ContextMenuTarget::Dock {
                        dock_key: key,
                        hit_item,
                        custom_menu_id,
                    },
                    pt,
                    mon,
                    true,
                );
            }
        }
    });
}
