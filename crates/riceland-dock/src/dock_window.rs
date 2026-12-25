use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use riceland_core::{
    Alignment, Config, EffectiveSettings, UsageBudgetsConfig, WindowsTaskbarSettings,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, ReleaseCapture, SetCapture, TrackMouseEvent, UnregisterHotKey, MOD_ALT,
    MOD_CONTROL, MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT,
    VK_RETURN, VK_RIGHT, VK_SPACE, VK_UP,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow,
    FindWindowW, GetCursorPos, GetWindowRect, IsWindowVisible, KillTimer, LoadCursorW,
    PostMessageW, PostQuitMessage, RegisterClassExW, SetForegroundWindow, SetTimer, SetWindowPos,
    ShowWindow, TrackPopupMenu, CS_HREDRAW, CS_VREDRAW, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_SYSTEM_FOREGROUND,
    EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, HTCLIENT, HTTRANSPARENT, HWND_TOPMOST,
    IDC_ARROW, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WA_INACTIVE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_ACTIVATE,
    WM_APP, WM_CHAR, WM_COMMAND, WM_DESTROY, WM_DISPLAYCHANGE, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::control_center::{
    adjust_volume_delta, read_audio_state, refresh_radio_status_async, set_master_volume,
    toggle_mute, trigger_quick_tile, AudioState, QuickTileAction, RadioStatus,
};
use crate::icons::IconCache;
use crate::media::{
    seek_media_to, start_media_poller, trigger_media_action, MediaAction, MediaState,
};
use crate::monitors::{enumerate_monitors, MonitorInfo};
use crate::notifications::{
    clear_all_notifications, dismiss_notification, open_notification_access_settings,
    open_windows_action_center, start_notification_poller, NotificationState,
};
use crate::panels_ui::{
    MediaCardHover, MediaCardSurface, StartMenuSurface, TooltipSurface, UnifiedCenterSurface,
};
use crate::renderer::{
    apply_window_backdrop, compute_dock_layout, rect_contains, ActivePanel, D2DContext,
    DockLayoutMetrics, DockSurface, HoverWidget, TrayPopoverSurface, UsagePopoverSurface,
};
use crate::start_menu::{
    execute_power_action, filter_start_apps, index_start_menu_apps, launch_start_app, PowerAction,
    StartAppEntry,
};
use crate::taskbar::{
    expand_work_areas_to_fullscreen, hide_native_taskbars, restore_native_taskbars,
    restore_work_areas,
};
use crate::tray::{
    show_tray_context_menu, TrayManager, IDM_OPEN_CONFIG_DIR, IDM_QUIT, IDM_RELOAD, IDM_RESTART,
    IDM_SETTINGS, IDM_TOGGLE, WM_TRAY_ICON,
};
use crate::tray_apps::{
    activate_tray_app, collect_running_tray_apps, terminate_tray_app, TrayAppItem,
};
use crate::usage::{start_usage_poller, ToolUsage};
use crate::visualizer::{
    present_psp_bars_layered, start_visualizer_thread, CachedLayeredDib, SpectrumState,
};
use crate::windows_tracker::{
    activate_or_toggle_item, build_dock_items_for_monitor, close_item_windows,
    enumerate_user_windows, has_fullscreen_window_on_monitor, launch_app, make_pinned_from_item,
    DockItem,
};

pub const WM_APP_CONFIG_CHANGED: u32 = WM_APP + 20;
pub const WM_APP_WIN_SETTINGS_CHANGED: u32 = WM_APP + 21;
pub const WM_APP_WIN_EVENT: u32 = WM_APP + 22;
pub const WM_APP_WIDGETS_UPDATED: u32 = WM_APP + 23;

const HOTKEY_TOGGLE_DOCK: i32 = 1;
const HOTKEY_START_MENU: i32 = 2;

const TIMER_DEBOUNCE_REFRESH: usize = 1;
const TIMER_CLOCK: usize = 2;
const TIMER_ANIM: usize = 3;
const TIMER_HOVER_EXPAND: usize = 4;
const TIMER_TASKBAR_GUARD: usize = 6;
const TIMER_MEDIA_TICK: usize = 7;
const TIMER_VIZ: usize = 8;

const CTX_FOCUS: u32 = 2001;
const CTX_NEW_INSTANCE: u32 = 2002;
const CTX_TOGGLE_PIN: u32 = 2003;
const CTX_CLOSE: u32 = 2004;
const CTX_SETTINGS: u32 = 2006;
const CTX_RESTORE_TASKBAR: u32 = 2007;
const CTX_RESTART: u32 = 2008;
const CTX_QUIT: u32 = 2009;
const CTX_TOGGLE_MEDIA: u32 = 2010;
const CTX_TOGGLE_VIZ: u32 = 2011;

const TRAY_CTX_OPEN: u32 = 3001;
const TRAY_CTX_KILL: u32 = 3002;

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
    scale: f32,
    last_w_px: i32,
    last_h_px: i32,
}

struct UnifiedCenterPopup {
    hwnd: HWND,
    surface: Option<UnifiedCenterSurface>,
    visible: bool,
    owner_dock_key: Option<isize>,
    audio: AudioState,
    dragging_volume: bool,
    hover_tile: Option<QuickTileAction>,
    scroll_offset: usize,
    month_offset: i32,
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

struct HoverTooltipPopup {
    hwnd: HWND,
    surface: Option<TooltipSurface>,
    visible: bool,
    text: String,
    last_anchor_x: i32,
    last_w_px: i32,
    last_h_px: i32,
}

struct VisualizerOverlay {
    hwnd: HWND,
    visible: bool,
    dib: CachedLayeredDib,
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
    visible_on_screen: bool,
    is_expanded: bool,
    expand_progress: f32,
    is_fullscreen_hidden: bool,
    collapse_deadline: Option<Instant>,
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
    tooltip: Option<HoverTooltipPopup>,
    visualizer: Option<VisualizerOverlay>,
    start_apps: Arc<Mutex<Vec<StartAppEntry>>>,
    radio_status: Arc<Mutex<RadioStatus>>,
    viz_state: Arc<Mutex<SpectrumState>>,
    viz_enabled: Arc<AtomicBool>,
    viz_timer_running: bool,
    pub event_hooks: Vec<HWINEVENTHOOK>,
    pub anim_running: bool,
    pub last_anim_tick: Instant,
    pub menu_open: bool,
    pub media_state: Arc<Mutex<MediaState>>,
    pub usage_state: Arc<Mutex<Vec<ToolUsage>>>,
    pub usage_budgets: Arc<Mutex<UsageBudgetsConfig>>,
    pub notif_state: Arc<Mutex<NotificationState>>,
}

static CONTROLLER_HWND_GLOBAL: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP_STATE: RefCell<Option<AppState>> = const { RefCell::new(None) };
}

pub fn post_to_controller(msg: u32) {
    let raw = CONTROLLER_HWND_GLOBAL.load(Ordering::Relaxed);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(raw as *mut core::ffi::c_void),
                msg,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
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
    let radio_status = Arc::new(Mutex::new(RadioStatus::default()));
    let viz_state = Arc::new(Mutex::new(SpectrumState::default()));
    let viz_enabled = Arc::new(AtomicBool::new(
        config.enabled && config.layout.show_visualizer,
    ));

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
    });
    refresh_radio_status_async(radio_status.clone());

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
            (w!("RicelandTooltipClass"), popover_wndproc),
            (w!("RicelandVisualizerClass"), popover_wndproc),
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

        CONTROLLER_HWND_GLOBAL.store(controller_hwnd.0 as isize, Ordering::SeqCst);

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
            surface: UsagePopoverSurface::new(&d2d, hwnd, 380, 146, 96).ok(),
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
            surface: TrayPopoverSurface::new(&d2d, hwnd, 190, 140, 96).ok(),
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
            surface: StartMenuSurface::new(&d2d, hwnd, 440, 416, 96).ok(),
            visible: false,
            owner_dock_key: None,
            query: String::new(),
            scroll_offset: 0,
            selected_index: 0,
            hover_power: None,
            confirm_power: None,
            scale: 1.0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let unified_center = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandUnifiedCenterClass"),
            w!("Riceland Control & Notifications"),
            WS_POPUP,
            0,
            0,
            336,
            504,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| UnifiedCenterPopup {
            hwnd,
            surface: UnifiedCenterSurface::new(&d2d, hwnd, 336, 504, 96).ok(),
            visible: false,
            owner_dock_key: None,
            audio: AudioState::default(),
            dragging_volume: false,
            hover_tile: None,
            scroll_offset: 0,
            month_offset: 0,
            scale: 1.0,
            last_w_px: 0,
            last_h_px: 0,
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
            surface: MediaCardSurface::new(&d2d, hwnd, 316, 178, 96).ok(),
            visible: false,
            owner_dock_key: None,
            dragging_seek: false,
            hover: MediaCardHover::None,
            scale: 1.0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let tooltip = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            w!("RicelandTooltipClass"),
            w!("Riceland Tooltip"),
            WS_POPUP,
            0,
            0,
            120,
            26,
            None,
            None,
            hinstance,
            None,
        )
        .ok()
        .map(|hwnd| HoverTooltipPopup {
            hwnd,
            surface: TooltipSurface::new(&d2d, hwnd, 120, 26, 96).ok(),
            visible: false,
            text: String::new(),
            last_anchor_x: 0,
            last_w_px: 0,
            last_h_px: 0,
        });

        let visualizer = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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
        )
        .ok()
        .map(|hwnd| VisualizerOverlay {
            hwnd,
            visible: false,
            dib: CachedLayeredDib::default(),
        });

        let tray = TrayManager::new(controller_hwnd);

        let mut hooks = Vec::new();
        for &(min_ev, max_ev) in &[
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY),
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
            tooltip,
            visualizer,
            start_apps,
            radio_status,
            viz_state: viz_state.clone(),
            viz_enabled: viz_enabled.clone(),
            viz_timer_running: false,
            event_hooks: hooks,
            anim_running: false,
            last_anim_tick: Instant::now(),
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

unsafe extern "system" fn win_event_callback(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if id_object == 0 && id_child == 0 {
        post_to_controller(WM_APP_WIN_EVENT);
    }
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

    fn current_radios(&self) -> RadioStatus {
        self.radio_status
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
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
        } else if self
            .unified_center
            .as_ref()
            .map(|p| p.visible && p.owner_dock_key == Some(dock_key))
            .unwrap_or(false)
        {
            ActivePanel::UnifiedCenter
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
        self.hide_hover_tooltip();
        self.hide_usage_popover();
        self.hide_tray_popover();
        self.hide_start_menu();
        self.hide_unified_center();
        self.hide_media_card();
    }

    fn hide_hover_tooltip(&mut self) {
        if let Some(tt) = self.tooltip.as_mut() {
            if tt.visible {
                tt.visible = false;
                tt.text.clear();
                unsafe {
                    let _ = ShowWindow(tt.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn update_hover_tooltip(&mut self, dock_key: isize) {
        if self.any_popover_visible() || self.menu_open {
            self.hide_hover_tooltip();
            return;
        }
        let media = self.current_media();
        let target: Option<(MonitorInfo, i32, i32, String)> =
            self.docks.get(&dock_key).and_then(|dock| {
                if !dock.is_expanded || dock.expand_progress < 0.95 {
                    return None;
                }
                let scale = dock.monitor.scale;
                if let Some(idx) = dock.hover_index {
                    let slot = dock.layout.slots.get(idx)?;
                    let item = dock.items.get(idx)?;
                    let label = if !item.name.is_empty() {
                        item.name.clone()
                    } else {
                        item.key.clone()
                    };
                    let cx = dock.last_x_px
                        + (((slot.rect.left + slot.rect.right) * 0.5) * scale).round() as i32;
                    return Some((dock.monitor.clone(), cx, dock.last_y_px, label));
                }
                let (rect, label) = match dock.hover_widget {
                    HoverWidget::Start => {
                        (dock.layout.start_rect, "Start (Ctrl+Alt+Space)".to_string())
                    }
                    HoverWidget::MediaPrev
                    | HoverWidget::MediaPlayPause
                    | HoverWidget::MediaNext
                    | HoverWidget::MediaExpand => {
                        let m = dock.layout.media.as_ref()?;
                        let lbl = if media.title.is_empty() {
                            "Now Playing".to_string()
                        } else if media.artist.is_empty() {
                            media.title.clone()
                        } else {
                            format!("{} — {}", media.title, media.artist)
                        };
                        (m.container, lbl)
                    }
                    HoverWidget::Usage => (dock.layout.usage_rect?, "AI Usage Limits".to_string()),
                    HoverWidget::Tray => (dock.layout.tray_rect?, "System Tray".to_string()),
                    HoverWidget::Clock => (
                        dock.layout.clock_rect?,
                        "Control & Notifications (Scroll: Vol)".to_string(),
                    ),
                    HoverWidget::None => return None,
                };
                let cx = dock.last_x_px + (((rect.left + rect.right) * 0.5) * scale).round() as i32;
                Some((dock.monitor.clone(), cx, dock.last_y_px, label))
            });

        let Some((mon, anchor_x_px, dock_y_px, label)) = target else {
            self.hide_hover_tooltip();
            return;
        };

        let scale = mon.scale;
        let w_dip = TooltipSurface::compute_width_dip(&label);
        let h_dip = TooltipSurface::H_DIP;
        let w_px = (w_dip * scale).round() as i32;
        let h_px = (h_dip * scale).round() as i32;
        let x_px = (anchor_x_px - w_px / 2).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (6.0 * scale).round() as i32;
        let y_px = (dock_y_px - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(tt) = self.tooltip.as_mut() {
            if tt.visible && tt.text == label && (tt.last_anchor_x - anchor_x_px).abs() <= 2 {
                return;
            }
            let size_changed = w_px != tt.last_w_px || h_px != tt.last_h_px;
            tt.text = label.clone();
            tt.last_anchor_x = anchor_x_px;
            unsafe {
                let _ = SetWindowPos(
                    tt.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if size_changed || !tt.visible {
                tt.last_w_px = w_px;
                tt.last_h_px = h_px;
                apply_window_backdrop(
                    tt.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (7.0 * scale).round() as i32,
                    false,
                );
                if let Some(surf) = tt.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    tt.surface =
                        TooltipSurface::new(&self.d2d, tt.hwnd, w_px as u32, h_px as u32, mon.dpi)
                            .ok();
                }
            }
            tt.visible = true;
            if let Some(surf) = tt.surface.as_mut() {
                surf.render(&self.d2d, &self.config, &label, w_dip);
            }
        }
    }

    fn hide_media_card(&mut self) {
        let prev = self.media_card.as_mut().and_then(|mc| {
            if mc.visible {
                mc.visible = false;
                mc.dragging_seek = false;
                mc.hover = MediaCardHover::None;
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
                apply_window_backdrop(
                    mc.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (10.0 * scale).round() as i32,
                    false,
                );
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

    fn hide_usage_popover(&mut self) {
        let prev = self.usage_popover.as_mut().and_then(|pop| {
            if pop.visible {
                pop.visible = false;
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
                uc.dragging_volume = false;
                uc.hover_tile = None;
                uc.scroll_offset = 0;
                uc.month_offset = 0;
                unsafe {
                    let _ = ShowWindow(uc.hwnd, SW_HIDE);
                }
                uc.owner_dock_key.take()
            } else {
                None
            }
        });
        if let Some(k) = prev {
            self.redraw_dock(k);
        }
    }

    fn toggle_start_menu_for_dock(&mut self, dock_key: isize) {
        let already = self
            .start_menu
            .as_ref()
            .map(|s| s.visible && s.owner_dock_key == Some(dock_key))
            .unwrap_or(false);
        self.hide_all_popovers();
        if already {
            return;
        }

        let Some(dock) = self.docks.get(&dock_key) else {
            return;
        };
        let mon = dock.monitor.clone();
        let scale = mon.scale;
        let w_px = (StartMenuSurface::W_DIP * scale).round() as i32;
        let h_px = (StartMenuSurface::H_DIP * scale).round() as i32;
        let x_px = mon.rect.left + (mon.width() - w_px) / 2;
        let gap_px = (10.0 * scale).round() as i32;
        let anchor_y = if dock.is_expanded {
            dock.last_y_px
        } else {
            mon.rect.bottom - (self.config.layout.height as f32 * scale).round() as i32
        };
        let y_px = (anchor_y - h_px - gap_px).max(mon.rect.top + 8);

        if let Some(sm) = self.start_menu.as_mut() {
            let size_changed = w_px != sm.last_w_px || h_px != sm.last_h_px;
            sm.owner_dock_key = Some(dock_key);
            sm.query.clear();
            sm.scroll_offset = 0;
            sm.selected_index = 0;
            sm.confirm_power = None;
            sm.scale = scale;

            unsafe {
                let _ = SetWindowPos(
                    sm.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_SHOWWINDOW,
                );
                let _ = SetForegroundWindow(sm.hwnd);
            }
            if size_changed || !sm.visible {
                sm.last_w_px = w_px;
                sm.last_h_px = h_px;
                apply_window_backdrop(
                    sm.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (10.0 * scale).round() as i32,
                    false,
                );
                if let Some(surf) = sm.surface.as_mut() {
                    surf.resize(w_px.max(1) as u32, h_px.max(1) as u32, mon.dpi);
                } else {
                    sm.surface = StartMenuSurface::new(
                        &self.d2d,
                        sm.hwnd,
                        w_px as u32,
                        h_px as u32,
                        mon.dpi,
                    )
                    .ok();
                }
            }
            sm.visible = true;
        }
        self.redraw_start_menu();
        self.redraw_dock(dock_key);
    }

    fn redraw_start_menu(&mut self) {
        let apps = self
            .start_apps
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default();
        if let Some(sm) = self.start_menu.as_mut() {
            if !sm.visible {
                return;
            }
            let is_search = !sm.query.trim().is_empty();
            let filtered = filter_start_apps(&apps, &sm.query);
            if !filtered.is_empty() && sm.selected_index >= filtered.len() {
                sm.selected_index = filtered.len() - 1;
            }
            let total_rows = if is_search {
                filtered.len()
            } else {
                filtered.len().div_ceil(StartMenuSurface::GRID_COLS)
            };
            let visible_rows = if is_search {
                StartMenuSurface::LIST_MAX
            } else {
                StartMenuSurface::GRID_ROWS
            };
            let max_scroll = total_rows.saturating_sub(visible_rows);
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

    fn toggle_unified_center_for_dock(&mut self, dock_key: isize) {
        let already = self
            .unified_center
            .as_ref()
            .map(|uc| uc.visible && uc.owner_dock_key == Some(dock_key))
            .unwrap_or(false);
        self.hide_all_popovers();
        if already {
            return;
        }

        let Some(dock) = self.docks.get(&dock_key) else {
            return;
        };
        let mon = dock.monitor.clone();
        let scale = mon.scale;
        let w_px = (UnifiedCenterSurface::W_DIP * scale).round() as i32;
        let h_px = (UnifiedCenterSurface::H_DIP * scale).round() as i32;
        let right_edge = dock.last_x_px + dock.last_w_px;
        let x_px = (right_edge - w_px).clamp(
            mon.rect.left + 8,
            (mon.rect.right - w_px - 8).max(mon.rect.left),
        );
        let gap_px = (8.0 * scale).round() as i32;
        let y_px = (dock.last_y_px - h_px - gap_px).max(mon.rect.top + 8);

        let audio = read_audio_state();
        refresh_radio_status_async(self.radio_status.clone());
        if let Some(uc) = self.unified_center.as_mut() {
            let size_changed = w_px != uc.last_w_px || h_px != uc.last_h_px;
            uc.owner_dock_key = Some(dock_key);
            uc.audio = audio;
            uc.scroll_offset = 0;
            uc.month_offset = 0;
            uc.scale = scale;
            unsafe {
                let _ = SetWindowPos(
                    uc.hwnd,
                    HWND_TOPMOST,
                    x_px,
                    y_px,
                    w_px,
                    h_px,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            if size_changed || !uc.visible {
                uc.last_w_px = w_px;
                uc.last_h_px = h_px;
                apply_window_backdrop(
                    uc.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (10.0 * scale).round() as i32,
                    false,
                );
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
        self.redraw_unified_center();
        self.redraw_dock(dock_key);
    }

    fn redraw_unified_center(&mut self) {
        let radios = self.current_radios();
        let notifs = self.current_notifs();
        if let Some(uc) = self.unified_center.as_mut() {
            if uc.visible {
                let max_scroll = notifs
                    .items
                    .len()
                    .saturating_sub(UnifiedCenterSurface::VISIBLE_CARDS);
                if uc.scroll_offset > max_scroll {
                    uc.scroll_offset = max_scroll;
                }
                if let Some(surf) = uc.surface.as_mut() {
                    surf.render(
                        &self.d2d,
                        &self.config,
                        &uc.audio,
                        &radios,
                        uc.hover_tile,
                        &notifs,
                        uc.scroll_offset,
                        uc.month_offset,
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
                apply_window_backdrop(
                    pop.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (9.0 * scale).round() as i32,
                    false,
                );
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
                apply_window_backdrop(
                    pop.hwnd,
                    &self.config.appearance,
                    w_px,
                    h_px,
                    true,
                    (9.0 * scale).round() as i32,
                    false,
                );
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
        if let Some(v) = self.visualizer.as_mut() {
            if v.visible {
                v.visible = false;
                unsafe {
                    let _ = ShowWindow(v.hwnd, SW_HIDE);
                }
            }
        }
    }

    fn sync_visualizer_timer(&mut self) {
        let want = self.config.enabled && self.config.layout.show_visualizer;
        self.viz_enabled.store(want, Ordering::Relaxed);
        if want && !self.viz_timer_running {
            self.viz_timer_running = true;
            unsafe {
                let _ = SetTimer(self.controller_hwnd, TIMER_VIZ, 20, None);
            }
        } else if !want {
            if self.viz_timer_running {
                self.viz_timer_running = false;
                unsafe {
                    let _ = KillTimer(self.controller_hwnd, TIMER_VIZ);
                }
            }
            self.hide_visualizer();
        }
    }

    fn tick_visualizer(&mut self) {
        if !self.config.enabled
            || !self.config.layout.show_visualizer
            || self.any_popover_visible()
            || self.menu_open
        {
            self.hide_visualizer();
            return;
        }
        let spec = self.viz_state.lock().map(|g| g.clone()).unwrap_or_default();
        if !spec.active {
            self.hide_visualizer();
            return;
        }

        let target = self
            .docks
            .values()
            .find(|d| d.is_expanded && !d.is_fullscreen_hidden && d.last_w_px > 20)
            .or_else(|| {
                self.docks
                    .values()
                    .find(|d| d.monitor.is_primary && !d.is_fullscreen_hidden && d.last_w_px > 20)
            })
            .or_else(|| {
                self.docks
                    .values()
                    .find(|d| !d.is_fullscreen_hidden && d.last_w_px > 20)
            })
            .map(|d| {
                (
                    d.last_x_px,
                    d.last_y_px,
                    d.last_w_px,
                    d.monitor.scale,
                    d.expand_progress,
                )
            });

        let Some((dx, dy, dw, scale, exp)) = target else {
            self.hide_visualizer();
            return;
        };

        let h_dip = 14.0 + 12.0 * exp.clamp(0.0, 1.0);
        let h_px = (h_dip * scale).round() as i32;
        let gap_px = (1.0 * scale).round() as i32;
        let y_px = (dy - h_px - gap_px).max(0);

        if let Some(v) = self.visualizer.as_mut() {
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
                &mut v.dib,
                v.hwnd,
                dx,
                y_px,
                dw,
                h_px,
                scale,
                &self.config,
                &spec,
            );
        }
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
            if !self.effective.show_on_all_displays && !mon.is_primary {
                continue;
            }
            if self
                .config
                .multi_monitor
                .disabled_monitors
                .iter()
                .any(|d| d.eq_ignore_ascii_case(&mon.device_name))
            {
                continue;
            }

            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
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
            let surface = DockSurface::new(&self.d2d, mon.dpi).ok();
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
                    visible_on_screen: false,
                    is_expanded: !self.config.layout.hover_expand,
                    expand_progress: if self.config.layout.hover_expand {
                        0.0
                    } else {
                        1.0
                    },
                    is_fullscreen_hidden: false,
                    collapse_deadline: None,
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
            if let Some(dock) = self.docks.get_mut(&key) {
                let (items, _has_max) = build_dock_items_for_monitor(
                    &self.config,
                    &all_windows,
                    dock.monitor.hmonitor,
                    dock.monitor.is_primary,
                    self.effective.window_filter_mode,
                    &mut dock.stable_order,
                );
                let is_fs = !self.config.layout.fullscreen_work_area
                    && has_fullscreen_window_on_monitor(
                        &all_windows,
                        dock.monitor.hmonitor,
                        dock.monitor.rect,
                    );
                dock.is_fullscreen_hidden = is_fs;

                if dock.hover_amounts.len() != items.len() {
                    dock.hover_amounts = vec![0.0; items.len()];
                    dock.hover_index = None;
                }
                dock.items = items;

                let max_w_dip =
                    ((dock.monitor.width() as f32 / dock.monitor.scale) - 24.0).max(200.0);
                dock.layout =
                    compute_dock_layout(&self.config, &dock.items, &media, &usage, max_w_dip);

                if !self.config.layout.hover_expand {
                    dock.is_expanded = true;
                    dock.expand_progress = 1.0;
                }
            }
            self.position_and_render_dock(key, force_backdrop, &media);
        }
        self.redraw_unified_center();
        self.redraw_media_card();
    }

    fn position_and_render_dock(&mut self, key: isize, force_show: bool, media: &MediaState) {
        let active_panel = self.active_panel_for(key);
        let unread_notifs = self.current_notifs().items.len();
        let Some(dock) = self.docks.get_mut(&key) else {
            return;
        };

        if dock.is_fullscreen_hidden {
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
        let f_margin = if self.config.layout.floating {
            self.config.layout.margin_bottom as f32
        } else {
            0.0
        };

        let canvas_w_dip = fw.max(cw) + 2.0;
        let canvas_h_dip = fh + f_margin + 4.0;
        let canvas_w_px = (canvas_w_dip * scale).ceil() as i32;
        let canvas_h_px = (canvas_h_dip * scale).ceil() as i32;
        let canvas_x_px = if self.effective.alignment == Alignment::Center {
            dock.monitor.rect.left + (dock.monitor.width() - canvas_w_px) / 2
        } else {
            let left_margin = if self.config.layout.floating {
                (10.0 * scale).round() as i32
            } else {
                0
            };
            dock.monitor.rect.left + left_margin
        };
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
        dock.canvas_x_px = canvas_x_px;
        dock.canvas_y_px = canvas_y_px;
        dock.canvas_w_px = canvas_w_px;
        dock.canvas_h_px = canvas_h_px;
        dock.last_x_px = canvas_x_px + vis_l;
        dock.last_y_px = canvas_y_px + vis_t;
        dock.last_w_px = vis_w;
        dock.last_h_px = vis_h;

        if !dock.visible_on_screen || force_show {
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
            dock.surface = DockSurface::new(&self.d2d, dock.monitor.dpi).ok();
        }
        if let Some(surface) = dock.surface.as_mut() {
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
                unread_notifs,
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
        false
    }

    fn check_hover_expand(&mut self) {
        if !self.config.enabled || !self.config.layout.hover_expand || self.menu_open {
            return;
        }
        let mut cursor = POINT::default();
        unsafe {
            if GetCursorPos(&mut cursor).is_err() {
                return;
            }
        }

        let in_popover = self.cursor_in_any_popover(cursor);
        let start_open = self.start_menu.as_ref().map(|s| s.visible).unwrap_or(false);
        let keys: Vec<isize> = self.docks.keys().copied().collect();
        let now = Instant::now();
        let mut hide_pops = false;
        let mut need_anim = false;

        for key in keys {
            if let Some(dock) = self.docks.get_mut(&key) {
                let scale = dock.monitor.scale;
                let on_monitor = cursor.x >= dock.monitor.rect.left
                    && cursor.x <= dock.monitor.rect.right
                    && cursor.y >= dock.monitor.rect.top
                    && cursor.y <= dock.monitor.rect.bottom;

                if !dock.is_expanded {
                    let thresh_px = (self.config.layout.hover_threshold.clamp(6, 60) as f32 * scale)
                        .round() as i32;
                    let bar_half_w = ((self.config.layout.collapsed_width.max(120) as f32 * 0.75)
                        * scale)
                        .round() as i32;
                    let mon_cx = dock.monitor.rect.left + dock.monitor.width() / 2;
                    let near_bar_x = (cursor.x - mon_cx).abs() <= bar_half_w;
                    let near_bottom = on_monitor
                        && near_bar_x
                        && cursor.y >= dock.monitor.rect.bottom - thresh_px;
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

                    if in_dock_zone || in_popover || start_open {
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
        unsafe {
            if let Ok(primary) = FindWindowW(w!("Shell_TrayWnd"), None) {
                if !primary.0.is_null() && IsWindowVisible(primary).as_bool() {
                    hide_native_taskbars();
                }
            }
        }
    }

    fn ensure_anim_timer(&mut self) {
        if !self.anim_running {
            self.anim_running = true;
            self.last_anim_tick = Instant::now();
            unsafe {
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
                let rate = if target_exp > dock.expand_progress {
                    18.0f32
                } else {
                    30.0f32
                };
                let exp_alpha = 1.0 - (-rate * dt).exp();
                let exp_diff = target_exp - dock.expand_progress;
                if exp_diff.abs() > 0.004 {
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

            if need_render {
                self.position_and_render_dock(key, false, &media);
            }
        }

        if !any_active && self.anim_running {
            self.anim_running = false;
            unsafe {
                let _ = KillTimer(self.controller_hwnd, TIMER_ANIM);
            }
        }
    }

    fn toggle_enabled(&mut self) {
        self.config.enabled = !self.config.enabled;
        let _ = self.config.save();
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
                            st.hide_start_menu();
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
                        if let Some(sm) = st.start_menu.as_mut() {
                            let is_search = !sm.query.trim().is_empty();
                            let count = filter_start_apps(&apps, &sm.query).len();
                            let total_rows = if is_search {
                                count
                            } else {
                                count.div_ceil(StartMenuSurface::GRID_COLS)
                            };
                            let vis_rows = if is_search {
                                StartMenuSurface::LIST_MAX
                            } else {
                                StartMenuSurface::GRID_ROWS
                            };
                            let max_scroll = total_rows.saturating_sub(vis_rows);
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
                            if let Some(sm) = st.start_menu.as_mut() {
                                let is_search = !sm.query.trim().is_empty();
                                let count = filter_start_apps(&apps, &sm.query).len();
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
                            if let Some(sm) = st.start_menu.as_ref() {
                                let list = filter_start_apps(&apps, &sm.query);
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
                        let mut dirty = false;
                        if let Some(sm) = st.start_menu.as_mut() {
                            let x = x_px / sm.scale;
                            let y = y_px / sm.scale;
                            let is_search = !sm.query.trim().is_empty();
                            let page_start = if is_search {
                                sm.scroll_offset
                            } else {
                                sm.scroll_offset * StartMenuSurface::GRID_COLS
                            };
                            let page_cap = if is_search {
                                StartMenuSurface::LIST_MAX
                            } else {
                                StartMenuSurface::GRID_MAX
                            };
                            let total = filter_start_apps(&apps, &sm.query).len();
                            let visible_count = total.saturating_sub(page_start).min(page_cap);
                            for i in 0..visible_count {
                                let rect = if is_search {
                                    StartMenuSurface::list_row_rect(i)
                                } else {
                                    StartMenuSurface::grid_cell_rect(i)
                                };
                                if rect_contains(&rect, x, y) {
                                    let abs = page_start + i;
                                    if sm.selected_index != abs {
                                        sm.selected_index = abs;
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
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let apps = st.start_apps.lock().map(|g| g.clone()).unwrap_or_default();
                        let mut need_redraw = false;
                        if let Some(sm) = st.start_menu.as_mut() {
                            let x = x_px / sm.scale;
                            let y = y_px / sm.scale;
                            let is_search = !sm.query.trim().is_empty();
                            let page_start = if is_search {
                                sm.scroll_offset
                            } else {
                                sm.scroll_offset * StartMenuSurface::GRID_COLS
                            };
                            let page_cap = if is_search {
                                StartMenuSurface::LIST_MAX
                            } else {
                                StartMenuSurface::GRID_MAX
                            };
                            let filtered = filter_start_apps(&apps, &sm.query);
                            for (i, app) in
                                filtered.iter().skip(page_start).take(page_cap).enumerate()
                            {
                                let rect = if is_search {
                                    StartMenuSurface::list_row_rect(i)
                                } else {
                                    StartMenuSurface::grid_cell_rect(i)
                                };
                                if rect_contains(&rect, x, y) {
                                    launch = Some((*app).clone());
                                    break;
                                }
                            }
                            if launch.is_none() {
                                for (act, rect) in StartMenuSurface::power_button_rects() {
                                    if rect_contains(&rect, x, y) {
                                        let needs_confirm = matches!(
                                            act,
                                            PowerAction::Restart | PowerAction::Shutdown
                                        );
                                        if needs_confirm && sm.confirm_power != Some(act) {
                                            sm.confirm_power = Some(act);
                                            need_redraw = true;
                                        } else {
                                            run_power = Some(act);
                                        }
                                        break;
                                    }
                                }
                            }
                        }
                        if launch.is_some() || run_power.is_some() {
                            st.hide_start_menu();
                        } else if need_redraw {
                            st.redraw_start_menu();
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
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) as i16) as i32;
            let mut pt = POINT::default();
            let mut wr = RECT::default();
            unsafe {
                let _ = GetCursorPos(&mut pt);
                let _ = GetWindowRect(hwnd, &mut wr);
            }
            let rel_y_px = (pt.y - wr.top) as f32;
            let mut do_vol = false;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let total = st.current_notifs().items.len();
                        let max_scroll = total.saturating_sub(UnifiedCenterSurface::VISIBLE_CARDS);
                        if let Some(uc) = st.unified_center.as_mut() {
                            let y_dip = rel_y_px / uc.scale;
                            let nr = UnifiedCenterSurface::notif_area_rect();
                            if y_dip >= nr.top && y_dip <= nr.bottom {
                                if delta < 0 {
                                    uc.scroll_offset = (uc.scroll_offset + 1).min(max_scroll);
                                } else if delta > 0 {
                                    uc.scroll_offset = uc.scroll_offset.saturating_sub(1);
                                }
                            } else if y_dip < nr.top {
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
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            let sr = UnifiedCenterSurface::volume_track_rect();
                            if rect_contains(&sr, x, y) {
                                uc.dragging_volume = true;
                                let _ = SetCapture(hwnd);
                                let frac = ((x - sr.left) / (sr.right - sr.left)).clamp(0.0, 1.0);
                                uc.audio = set_master_volume(frac);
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
        WM_MOUSEMOVE => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let mut dirty = false;
                        if let Some(uc) = st.unified_center.as_mut() {
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            if uc.dragging_volume {
                                let sr = UnifiedCenterSurface::volume_track_rect();
                                let frac = ((x - sr.left) / (sr.right - sr.left)).clamp(0.0, 1.0);
                                uc.audio = set_master_volume(frac);
                                dirty = true;
                            } else {
                                let mut ht = None;
                                for (act, rect) in UnifiedCenterSurface::quick_tile_rects() {
                                    if rect_contains(&rect, x, y) {
                                        ht = Some(act);
                                        break;
                                    }
                                }
                                if ht != uc.hover_tile {
                                    uc.hover_tile = ht;
                                    dirty = true;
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
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;
            enum UnifiedClick {
                None,
                Redraw,
                Tile(QuickTileAction, Arc<Mutex<RadioStatus>>),
                ClearAll,
                OpenActionCenter,
                OpenAccessSettings,
                Dismiss(u32),
            }
            let mut action = UnifiedClick::None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        let ns = st.current_notifs();
                        let radios_arc = st.radio_status.clone();
                        if let Some(uc) = st.unified_center.as_mut() {
                            if uc.dragging_volume {
                                uc.dragging_volume = false;
                                let _ = ReleaseCapture();
                                return;
                            }
                            let x = x_px / uc.scale;
                            let y = y_px / uc.scale;
                            if rect_contains(&UnifiedCenterSurface::mute_rect(), x, y) {
                                uc.audio = toggle_mute();
                                action = UnifiedClick::Redraw;
                            } else if rect_contains(
                                &UnifiedCenterSurface::clear_or_action_rect(),
                                x,
                                y,
                            ) {
                                action = if ns.access_allowed && !ns.items.is_empty() {
                                    UnifiedClick::ClearAll
                                } else {
                                    UnifiedClick::OpenActionCenter
                                };
                            } else if rect_contains(&UnifiedCenterSurface::cal_prev_rect(), x, y) {
                                uc.month_offset -= 1;
                                action = UnifiedClick::Redraw;
                            } else if rect_contains(&UnifiedCenterSurface::cal_next_rect(), x, y) {
                                uc.month_offset += 1;
                                action = UnifiedClick::Redraw;
                            } else if rect_contains(&UnifiedCenterSurface::cal_header_rect(), x, y)
                            {
                                uc.month_offset = 0;
                                action = UnifiedClick::Redraw;
                            } else if !ns.access_allowed
                                && rect_contains(&UnifiedCenterSurface::grant_access_rect(), x, y)
                            {
                                action = UnifiedClick::OpenAccessSettings;
                            } else {
                                for (act, rect) in UnifiedCenterSurface::quick_tile_rects() {
                                    if rect_contains(&rect, x, y) {
                                        action = UnifiedClick::Tile(act, radios_arc.clone());
                                        break;
                                    }
                                }
                                if matches!(action, UnifiedClick::None) && ns.access_allowed {
                                    for (i, item) in ns
                                        .items
                                        .iter()
                                        .skip(uc.scroll_offset)
                                        .take(UnifiedCenterSurface::VISIBLE_CARDS)
                                        .enumerate()
                                    {
                                        if rect_contains(
                                            &UnifiedCenterSurface::dismiss_button_rect(i),
                                            x,
                                            y,
                                        ) {
                                            action = UnifiedClick::Dismiss(item.id);
                                            break;
                                        }
                                    }
                                }
                            }
                        }
                        match &action {
                            UnifiedClick::Redraw => st.redraw_unified_center(),
                            UnifiedClick::Tile(act, _) if *act != QuickTileAction::Bluetooth => {
                                st.hide_unified_center();
                            }
                            UnifiedClick::OpenAccessSettings | UnifiedClick::OpenActionCenter => {
                                st.hide_unified_center();
                            }
                            _ => {}
                        }
                    }
                }
            });
            match action {
                UnifiedClick::Tile(t, radios_arc) => trigger_quick_tile(t, radios_arc),
                UnifiedClick::ClearAll => clear_all_notifications(),
                UnifiedClick::Dismiss(id) => dismiss_notification(id),
                UnifiedClick::OpenAccessSettings => open_notification_access_settings(),
                UnifiedClick::OpenActionCenter => open_windows_action_center(),
                UnifiedClick::Redraw | UnifiedClick::None => {}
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
            let mut hit_item: Option<TrayAppItem> = None;
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.menu_open = true;
                        if let Some(pop) = st.tray_popover.as_ref() {
                            let x_dip = x_px / pop.scale;
                            let y_dip = y_px / pop.scale;
                            if let Some(idx) = (0..pop.items.len()).find(|&i| {
                                rect_contains(&TrayPopoverSurface::cell_rect(i), x_dip, y_dip)
                            }) {
                                hit_item = pop.items.get(idx).cloned();
                            }
                        }
                    }
                }
            });

            if let Some(item) = hit_item {
                if let Ok(hmenu) = CreatePopupMenu() {
                    let _ = AppendMenuW(hmenu, MF_STRING, TRAY_CTX_OPEN as usize, w!("Open"));
                    if !item.is_riceland {
                        let _ = AppendMenuW(
                            hmenu,
                            MF_STRING,
                            TRAY_CTX_KILL as usize,
                            w!("End Background Process"),
                        );
                    }
                    let mut pt = POINT::default();
                    let _ = GetCursorPos(&mut pt);
                    let _ = SetForegroundWindow(hwnd);
                    let sel = TrackPopupMenu(
                        hmenu,
                        TPM_LEFTALIGN
                            | TPM_BOTTOMALIGN
                            | TPM_RIGHTBUTTON
                            | TPM_RETURNCMD
                            | TPM_NONOTIFY,
                        pt.x,
                        pt.y,
                        0,
                        hwnd,
                        None,
                    );
                    let _ = DestroyMenu(hmenu);
                    let cmd = sel.0 as u32;
                    if cmd == TRAY_CTX_OPEN {
                        APP_STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    st.hide_tray_popover();
                                    if item.is_riceland {
                                        st.open_settings_gui();
                                    }
                                }
                            }
                        });
                        if !item.is_riceland {
                            activate_tray_app(&item);
                        }
                    } else if cmd == TRAY_CTX_KILL && !item.is_riceland {
                        terminate_tray_app(item.pid);
                        APP_STATE.with(|s| {
                            if let Ok(mut b) = s.try_borrow_mut() {
                                if let Some(st) = b.as_mut() {
                                    st.hide_tray_popover();
                                }
                            }
                        });
                    }
                }
            }
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.menu_open = false;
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
                        st.config = Config::load_or_create();
                        st.sync_taskbar_and_docks(true);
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
                        let changed = latest.mm_taskbar_enabled
                            != st.win_settings.mm_taskbar_enabled
                            || latest.mm_taskbar_mode != st.win_settings.mm_taskbar_mode
                            || latest.alignment != st.win_settings.alignment;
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
                        st.refresh_windows_and_redraw(false);
                    }
                }
            });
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
                        if let Ok(b) = s.try_borrow() {
                            if let Some(st) = b.as_ref() {
                                st.guard_hidden_taskbars();
                            }
                        }
                    });
                }
                TIMER_MEDIA_TICK => {
                    APP_STATE.with(|s| {
                        if let Ok(mut b) = s.try_borrow_mut() {
                            if let Some(st) = b.as_mut() {
                                st.redraw_media_card();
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
            CONTROLLER_HWND_GLOBAL.store(0, Ordering::SeqCst);
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(mut st) = b.take() {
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
                        if let Some(pop) = st.tooltip.take() {
                            let _ = DestroyWindow(pop.hwnd);
                        }
                        if let Some(v) = st.visualizer.take() {
                            st.viz_enabled.store(false, Ordering::Relaxed);
                            let _ = DestroyWindow(v.hwnd);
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
                        let mut start_anim = false;
                        let mut widget_changed = false;
                        let mut new_widget = HoverWidget::None;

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

                                if rect_contains(&dock.layout.start_rect, x_dip, y_dip) {
                                    new_widget = HoverWidget::Start;
                                } else if let Some(ref m) = dock.layout.media {
                                    if rect_contains(&m.prev, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaPrev;
                                    } else if rect_contains(&m.play_pause, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaPlayPause;
                                    } else if rect_contains(&m.next, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaNext;
                                    } else if rect_contains(&m.container, x_dip, y_dip) {
                                        new_widget = HoverWidget::MediaExpand;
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
                        st.update_hover_tooltip(key);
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
                        st.hide_hover_tooltip();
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
            let on_clock = APP_STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().and_then(|st| {
                            st.docks
                                .get(&key)
                                .map(|d| d.hover_widget == HoverWidget::Clock)
                        })
                    })
                    .unwrap_or(false)
            });
            if on_clock {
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
        WM_LBUTTONDOWN => LRESULT(0),
        WM_LBUTTONUP => {
            let x_px = (lparam.0 & 0xFFFF) as i16 as f32;
            let y_px = ((lparam.0 >> 16) & 0xFFFF) as i16 as f32;

            enum ClickResult {
                None,
                StartMenu,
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

                            if rect_contains(&dock.layout.start_rect, x_dip, y_dip) {
                                res = ClickResult::StartMenu;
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
            let on_media = APP_STATE.with(|s| {
                s.try_borrow()
                    .ok()
                    .and_then(|b| {
                        b.as_ref().and_then(|st| {
                            st.docks.get(&key).map(|d| {
                                d.layout.media.as_ref().is_some_and(|m| {
                                    let xd = (x_px - d.visible_client_rect.left as f32)
                                        / d.monitor.scale;
                                    let yd =
                                        (y_px - d.visible_client_rect.top as f32) / d.monitor.scale;
                                    rect_contains(&m.container, xd, yd)
                                })
                            })
                        })
                    })
                    .unwrap_or(false)
            });
            if on_media {
                APP_STATE.with(|s| {
                    if let Ok(mut b) = s.try_borrow_mut() {
                        if let Some(st) = b.as_mut() {
                            st.toggle_media_card_for_dock(key);
                        }
                    }
                });
            } else {
                handle_dock_right_click(hwnd, key, x_px, y_px);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn handle_dock_right_click(hwnd: HWND, key: isize, x_px: f32, y_px: f32) {
    let mut hit_item: Option<DockItem> = None;
    APP_STATE.with(|s| {
        if let Ok(mut b) = s.try_borrow_mut() {
            if let Some(st) = b.as_mut() {
                st.hide_all_popovers();
                st.menu_open = true;
                if let Some(dock) = st.docks.get(&key) {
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
                            hit_item = dock.items.get(slot.index).cloned();
                        }
                    }
                }
            }
        }
    });

    let Ok(hmenu) = CreatePopupMenu() else {
        APP_STATE.with(|s| {
            if let Ok(mut b) = s.try_borrow_mut() {
                if let Some(st) = b.as_mut() {
                    st.menu_open = false;
                }
            }
        });
        return;
    };

    if let Some(ref item) = hit_item {
        if item.is_running() {
            let _ = AppendMenuW(hmenu, MF_STRING, CTX_FOCUS as usize, w!("Focus / Minimize"));
        }
        if !item.exe_path.is_empty() {
            let _ = AppendMenuW(
                hmenu,
                MF_STRING,
                CTX_NEW_INSTANCE as usize,
                w!("Open New Window"),
            );
            let pin_label = if item.is_pinned {
                w!("Unpin from Dock")
            } else {
                w!("Pin to Dock")
            };
            let _ = AppendMenuW(hmenu, MF_STRING, CTX_TOGGLE_PIN as usize, pin_label);
        }
        if item.is_running() {
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
            let _ = AppendMenuW(hmenu, MF_STRING, CTX_CLOSE as usize, w!("Close Window"));
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
    }

    let (media_on, viz_on) = APP_STATE.with(|s| {
        s.try_borrow()
            .ok()
            .and_then(|b| {
                b.as_ref().map(|st| {
                    (
                        st.config.layout.show_media,
                        st.config.layout.show_visualizer,
                    )
                })
            })
            .unwrap_or((true, true))
    });
    let media_flag = MF_STRING | if media_on { MF_CHECKED } else { MF_UNCHECKED };
    let viz_flag = MF_STRING | if viz_on { MF_CHECKED } else { MF_UNCHECKED };
    let _ = AppendMenuW(
        hmenu,
        media_flag,
        CTX_TOGGLE_MEDIA as usize,
        w!("Music Widget in Dock"),
    );
    let _ = AppendMenuW(
        hmenu,
        viz_flag,
        CTX_TOGGLE_VIZ as usize,
        w!("PSP Audio Wave Bars"),
    );
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(
        hmenu,
        MF_STRING,
        CTX_SETTINGS as usize,
        w!("Riceland Settings"),
    );
    let _ = AppendMenuW(
        hmenu,
        MF_STRING,
        CTX_RESTORE_TASKBAR as usize,
        w!("Turn Off Dock (Restore Taskbar)"),
    );
    let _ = AppendMenuW(
        hmenu,
        MF_STRING,
        CTX_RESTART as usize,
        w!("Restart Riceland"),
    );
    let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
    let _ = AppendMenuW(hmenu, MF_STRING, CTX_QUIT as usize, w!("Quit Riceland"));

    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    let _ = SetForegroundWindow(hwnd);
    let selected = TrackPopupMenu(
        hmenu,
        TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
        pt.x,
        pt.y,
        0,
        hwnd,
        None,
    );
    let _ = DestroyMenu(hmenu);

    APP_STATE.with(|s| {
        if let Ok(mut b) = s.try_borrow_mut() {
            if let Some(st) = b.as_mut() {
                st.menu_open = false;
            }
        }
    });

    let cmd = selected.0 as u32;
    match cmd {
        CTX_TOGGLE_MEDIA => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.config.layout.show_media = !st.config.layout.show_media;
                        let _ = st.config.save();
                        st.refresh_windows_and_redraw(true);
                    }
                }
            });
            return;
        }
        CTX_TOGGLE_VIZ => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.config.layout.show_visualizer = !st.config.layout.show_visualizer;
                        let _ = st.config.save();
                        st.sync_visualizer_timer();
                    }
                }
            });
            return;
        }
        CTX_SETTINGS => {
            APP_STATE.with(|s| {
                if let Ok(b) = s.try_borrow() {
                    if let Some(st) = b.as_ref() {
                        st.open_settings_gui();
                    }
                }
            });
            return;
        }
        CTX_RESTORE_TASKBAR => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.toggle_enabled();
                    }
                }
            });
            return;
        }
        CTX_RESTART => {
            APP_STATE.with(|s| {
                if let Ok(mut b) = s.try_borrow_mut() {
                    if let Some(st) = b.as_mut() {
                        st.restart_self();
                    }
                }
            });
            return;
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
            return;
        }
        _ => {}
    }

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
                                st.config.pinned_apps.push(make_pinned_from_item(&item));
                            }
                            let _ = st.config.save();
                            st.refresh_windows_and_redraw(true);
                        }
                    }
                });
            }
            _ => {}
        }
    }
}
