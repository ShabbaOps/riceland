export type WindowFilterMode =
  | "all_displays"
  | "primary_all_secondary_local"
  | "per_display";

export type VisualizerDisplayMode =
  | "audio_display"
  | "all_displays"
  | "primary_only";

export type PanelBlock =
  | "apps"
  | "controls"
  | "notifications"
  | "calendar"
  | "usage"
  | "tray"
  | "media";
export type PanelLayoutMode = "stack" | "grid2x2";
export type MenuButtonIcon =
  | "grid"
  | "sparkles"
  | "sliders"
  | "activity"
  | "tray"
  | "bell"
  | "calendar"
  | "music"
  | "layers";
export type DockModule =
  | "start"
  | "media"
  | "pinned_apps"
  | "open_apps"
  | "usage"
  | "tray"
  | "clock";

export interface DockMenuButton {
  id: string;
  label: string;
  icon: MenuButtonIcon;
  layout: ControlCenterLayoutConfig;
}

export interface ControlCenterLayoutConfig {
  mode: PanelLayoutMode;
  enabled_blocks: PanelBlock[];
  stack_order: PanelBlock[];
  grid_left: PanelBlock[];
  grid_right: PanelBlock[];
  grid_third?: PanelBlock[];
}

export interface CustomQuickToggle {
  id: string;
  label: string;
  command: string;
  args: string;
}

export interface ControlCenterConfig {
  layout: ControlCenterLayoutConfig;
  enabled_tiles: string[];
  custom_toggles: CustomQuickToggle[];
}

export interface StartMenuConfig {
  replace_win_key: boolean;
  pinned_apps: string[];
  layout: ControlCenterLayoutConfig;
}

export interface PinnedApp {
  id: string;
  name: string;
  path: string;
  args: string;
  icon_path?: string | null;
}

export type WidgetId =
  | "apps"
  | "calendar"
  | "notifications"
  | "media"
  | "volume"
  | "brightness"
  | "wifi"
  | "bluetooth"
  | "night_light"
  | "focus"
  | "snip"
  | "project"
  | "usage"
  | "tray"
  | "clock"
  | "controls";

export interface MenuTile {
  widget: WidgetId;
  x: number;
  y: number;
  w: number;
  h: number;
  off?: WidgetId[];
}

export interface MenuGrid {
  cols: number;
  rows: number;
  tiles: MenuTile[];
}

export type DockItem =
  | { id: string; type: "icon"; glyph: string }
  | { id: string; type: "clock" | "media" | "pins" | "windows" | "divider" };

export interface AppEntry {
  name: string;
  target: string;
  icon: string | null;
}

export interface StudioLayout {
  version: number;
  items: DockItem[];
  menus: Record<string, MenuGrid>;
  win_key: string | null;
}

export interface RicelandConfig {
  enabled: boolean;
  hide_native_taskbar: boolean;
  auto_update: boolean;
  multi_monitor: {
    window_filter_mode: WindowFilterMode | null;
    disabled_monitors: string[];
    visualizer_display_mode: VisualizerDisplayMode;
    visualizer_disabled_monitors: string[];
  };
  layout: {
    fullscreen_work_area: boolean;
    hover_expand: boolean;
    animations?: boolean;
    hover_threshold: number;
    collapsed_width: number;
    collapsed_height: number;
    margin_bottom: number;
    height: number;
    icon_size: number;
    icon_spacing: number;
    spread?: number;
    padding_x: number;
    corner_radius: number;
    module_order: DockModule[];
    show_start: boolean;
    show_media: boolean;
    show_pinned_apps: boolean;
    show_open_apps: boolean;
    show_pinned_divider?: boolean;
    show_visualizer: boolean;
    hide_dock_in_fullscreen: boolean;
    hide_visualizer_in_fullscreen: boolean;
    center_menus_on_icon: boolean;
    waves_match_dock: boolean;
    show_usage: boolean;
    show_tray_button: boolean;
    show_clock: boolean;
  };
  appearance: {
    preset: string;
    dock_opacity: number;
    bar_preset: string;
    bar_color?: string | null;
    bar_opacity: number;
    background_color: string;
    surface_color: string;
    border_color: string;
    border_width: number;
    accent_color: string;
    hover_pill_color: string;
    text_color: string;
    muted_text_color: string;
    hover_scale: number;
  };
  usage_budgets: {
    claude_5h_limit: number;
    claude_7d_limit: number;
    codex_5h_limit: number;
    codex_7d_limit: number;
    antigravity_5h_limit: number;
    antigravity_7d_limit: number;
  };
  control_center: ControlCenterConfig;
  start_menu: StartMenuConfig;
  dock_menus: DockMenuButton[];
  pinned_apps: PinnedApp[];
  studio: StudioLayout;
}

export interface WindowsTaskbarSettings {
  mm_taskbar_enabled: boolean;
  mm_taskbar_mode: WindowFilterMode;
  auto_hide: boolean;
}

export interface MonitorSummary {
  device_name: string;
  is_primary: boolean;
  left: number;
  top: number;
  width: number;
  height: number;
  dpi: number;
}

export interface PresetInfo {
  id: string;
  name: string;
  background: string;
  surface: string;
  border: string;
  accent: string;
  text: string;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string;
  update_available: boolean;
  setup_name: string;
  setup_url: string;
  sums_url: string;
}

export interface SystemSnapshot {
  config: RicelandConfig;
  win_settings: WindowsTaskbarSettings;
  monitors: MonitorSummary[];
  presets: PresetInfo[];
  config_path: string;
  dock_running: boolean;
}

export interface Canvas {
  width: number;
  height: number;
  windows: number | null;
  tray: number | null;
  media: boolean | null;
  open: string[];
}
