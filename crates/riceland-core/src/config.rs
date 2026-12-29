use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::studio::StudioLayout;
use crate::win_settings::WindowsTaskbarSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowFilterMode {
    AllDisplays,
    PrimaryAllSecondaryLocal,
    PerDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VisualizerDisplayMode {
    #[default]
    AudioDisplay,
    AllDisplays,
    PrimaryOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PinnedApp {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub args: String,
    #[serde(default)]
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MultiMonitorConfig {
    #[serde(default)]
    pub window_filter_mode: Option<WindowFilterMode>,
    #[serde(default)]
    pub disabled_monitors: Vec<String>,
    #[serde(default)]
    pub visualizer_display_mode: VisualizerDisplayMode,
    #[serde(default)]
    pub visualizer_disabled_monitors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DockModule {
    Start,
    Media,
    PinnedApps,
    OpenApps,
    Usage,
    Tray,
    Clock,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutConfig {
    #[serde(default = "default_true")]
    pub fullscreen_work_area: bool,
    #[serde(default = "default_true")]
    pub hover_expand: bool,
    #[serde(default = "default_true")]
    pub animations: bool,
    #[serde(default = "default_hover_threshold")]
    pub hover_threshold: i32,
    #[serde(default = "default_collapsed_width")]
    pub collapsed_width: i32,
    #[serde(default = "default_collapsed_height")]
    pub collapsed_height: i32,
    #[serde(default = "default_margin_bottom")]
    pub margin_bottom: i32,
    #[serde(default = "default_height")]
    pub height: i32,
    #[serde(default = "default_icon_size")]
    pub icon_size: f32,
    #[serde(default = "default_icon_spacing")]
    pub icon_spacing: f32,
    #[serde(default)]
    pub spread: f32,
    #[serde(default = "default_padding_x")]
    pub padding_x: f32,
    #[serde(default = "default_corner_radius")]
    pub corner_radius: f32,
    #[serde(default = "default_module_order")]
    pub module_order: Vec<DockModule>,
    #[serde(default = "default_true")]
    pub show_start: bool,
    #[serde(default = "default_true")]
    pub show_media: bool,
    #[serde(default = "default_true")]
    pub show_pinned_apps: bool,
    #[serde(default = "default_true")]
    pub show_open_apps: bool,
    #[serde(default = "default_true")]
    pub show_pinned_divider: bool,
    #[serde(default = "default_true")]
    pub show_visualizer: bool,
    #[serde(default = "default_true")]
    pub hide_dock_in_fullscreen: bool,
    #[serde(default = "default_true")]
    pub hide_visualizer_in_fullscreen: bool,
    #[serde(default)]
    pub center_menus_on_icon: bool,
    #[serde(default)]
    pub waves_match_dock: bool,
    #[serde(default = "default_true")]
    pub show_usage: bool,
    #[serde(default = "default_true")]
    pub show_tray_button: bool,
    #[serde(default = "default_true")]
    pub show_clock: bool,
}

fn default_module_order() -> Vec<DockModule> {
    vec![
        DockModule::Start,
        DockModule::Media,
        DockModule::PinnedApps,
        DockModule::OpenApps,
        DockModule::Usage,
        DockModule::Tray,
        DockModule::Clock,
    ]
}

impl LayoutConfig {
    pub fn normalized_module_order(&self) -> Vec<DockModule> {
        let mut out = Vec::with_capacity(7);
        for &m in &self.module_order {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        for m in default_module_order() {
            if !out.contains(&m) {
                out.push(m);
            }
        }
        out
    }
}

fn default_true() -> bool {
    true
}
fn default_hover_threshold() -> i32 {
    18
}
fn default_collapsed_width() -> i32 {
    140
}
fn default_collapsed_height() -> i32 {
    5
}
fn default_margin_bottom() -> i32 {
    8
}
fn default_height() -> i32 {
    46
}
fn default_icon_size() -> f32 {
    26.0
}
fn default_icon_spacing() -> f32 {
    8.0
}
fn default_padding_x() -> f32 {
    12.0
}
fn default_corner_radius() -> f32 {
    10.0
}

impl Default for LayoutConfig {
    fn default() -> Self {
        Self {
            fullscreen_work_area: true,
            hover_expand: true,
            animations: true,
            hover_threshold: default_hover_threshold(),
            collapsed_width: default_collapsed_width(),
            collapsed_height: default_collapsed_height(),
            margin_bottom: default_margin_bottom(),
            height: default_height(),
            icon_size: default_icon_size(),
            icon_spacing: default_icon_spacing(),
            spread: 0.0,
            padding_x: default_padding_x(),
            corner_radius: default_corner_radius(),
            module_order: default_module_order(),
            show_start: true,
            show_media: true,
            show_pinned_apps: true,
            show_open_apps: true,
            show_pinned_divider: true,
            show_visualizer: true,
            hide_dock_in_fullscreen: true,
            hide_visualizer_in_fullscreen: true,
            center_menus_on_icon: false,
            waves_match_dock: false,
            show_usage: true,
            show_tray_button: true,
            show_clock: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppearanceConfig {
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default = "default_dock_opacity")]
    pub dock_opacity: f32,
    #[serde(default = "default_bar_preset")]
    pub bar_preset: String,
    #[serde(default)]
    pub bar_color: Option<String>,
    #[serde(default = "default_bar_opacity")]
    pub bar_opacity: f32,
    #[serde(default = "default_bg_color")]
    pub background_color: String,
    #[serde(default = "default_surface_color")]
    pub surface_color: String,
    #[serde(default = "default_border_color")]
    pub border_color: String,
    #[serde(default = "default_border_width")]
    pub border_width: f32,
    #[serde(default = "default_accent_color")]
    pub accent_color: String,
    #[serde(default = "default_hover_pill_color")]
    pub hover_pill_color: String,
    #[serde(default = "default_text_color")]
    pub text_color: String,
    #[serde(default = "default_muted_text_color")]
    pub muted_text_color: String,
    #[serde(default = "default_hover_scale")]
    pub hover_scale: f32,
}

fn default_preset() -> String {
    "obsidian".to_string()
}
fn default_dock_opacity() -> f32 {
    0.94
}
fn default_bar_preset() -> String {
    "match".to_string()
}
fn default_bar_opacity() -> f32 {
    0.86
}
fn default_bg_color() -> String {
    "#141519FF".to_string()
}
fn default_surface_color() -> String {
    "#202229FF".to_string()
}
fn default_border_color() -> String {
    "#30333EFF".to_string()
}
fn default_border_width() -> f32 {
    1.0
}
fn default_accent_color() -> String {
    "#E2E8F0FF".to_string()
}
fn default_hover_pill_color() -> String {
    "#272A34FF".to_string()
}
fn default_text_color() -> String {
    "#F1F5F9FF".to_string()
}
fn default_muted_text_color() -> String {
    "#94A3B8FF".to_string()
}
fn default_hover_scale() -> f32 {
    1.08
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            preset: default_preset(),
            dock_opacity: default_dock_opacity(),
            bar_preset: default_bar_preset(),
            bar_color: None,
            bar_opacity: default_bar_opacity(),
            background_color: default_bg_color(),
            surface_color: default_surface_color(),
            border_color: default_border_color(),
            border_width: default_border_width(),
            accent_color: default_accent_color(),
            hover_pill_color: default_hover_pill_color(),
            text_color: default_text_color(),
            muted_text_color: default_muted_text_color(),
            hover_scale: default_hover_scale(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageBudgetsConfig {
    #[serde(default = "default_claude_5h")]
    pub claude_5h_limit: u32,
    #[serde(default = "default_claude_7d")]
    pub claude_7d_limit: u32,
    #[serde(default = "default_codex_5h")]
    pub codex_5h_limit: u32,
    #[serde(default = "default_codex_7d")]
    pub codex_7d_limit: u32,
    #[serde(default = "default_agy_5h")]
    pub antigravity_5h_limit: u32,
    #[serde(default = "default_agy_7d")]
    pub antigravity_7d_limit: u32,
}

fn default_claude_5h() -> u32 {
    250
}
fn default_claude_7d() -> u32 {
    3000
}
fn default_codex_5h() -> u32 {
    120
}
fn default_codex_7d() -> u32 {
    1200
}
fn default_agy_5h() -> u32 {
    450
}
fn default_agy_7d() -> u32 {
    3000
}

impl Default for UsageBudgetsConfig {
    fn default() -> Self {
        Self {
            claude_5h_limit: default_claude_5h(),
            claude_7d_limit: default_claude_7d(),
            codex_5h_limit: default_codex_5h(),
            codex_7d_limit: default_codex_7d(),
            antigravity_5h_limit: default_agy_5h(),
            antigravity_7d_limit: default_agy_7d(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelBlock {
    Apps,
    Controls,
    Notifications,
    Calendar,
    Usage,
    Tray,
    Media,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MenuButtonIcon {
    Grid,
    Sparkles,
    Sliders,
    Activity,
    Tray,
    Bell,
    Calendar,
    Music,
    Layers,
}

fn default_menu_icon() -> MenuButtonIcon {
    MenuButtonIcon::Layers
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DockMenuButton {
    pub id: String,
    pub label: String,
    #[serde(default = "default_menu_icon")]
    pub icon: MenuButtonIcon,
    #[serde(default)]
    pub layout: ControlCenterLayoutConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelLayoutMode {
    Stack,
    Grid2x2,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlCenterLayoutConfig {
    #[serde(default = "default_panel_layout_mode")]
    pub mode: PanelLayoutMode,
    #[serde(default = "default_enabled_blocks")]
    pub enabled_blocks: Vec<PanelBlock>,
    #[serde(default = "default_stack_order")]
    pub stack_order: Vec<PanelBlock>,
    #[serde(default = "default_grid_left")]
    pub grid_left: Vec<PanelBlock>,
    #[serde(default = "default_grid_right")]
    pub grid_right: Vec<PanelBlock>,
    #[serde(default)]
    pub grid_third: Vec<PanelBlock>,
}

fn default_panel_layout_mode() -> PanelLayoutMode {
    PanelLayoutMode::Grid2x2
}

fn default_enabled_blocks() -> Vec<PanelBlock> {
    vec![
        PanelBlock::Controls,
        PanelBlock::Notifications,
        PanelBlock::Calendar,
    ]
}

fn default_stack_order() -> Vec<PanelBlock> {
    vec![
        PanelBlock::Calendar,
        PanelBlock::Notifications,
        PanelBlock::Controls,
    ]
}

fn default_grid_left() -> Vec<PanelBlock> {
    vec![PanelBlock::Calendar, PanelBlock::Controls]
}

fn default_grid_right() -> Vec<PanelBlock> {
    vec![PanelBlock::Notifications]
}

impl Default for ControlCenterLayoutConfig {
    fn default() -> Self {
        Self {
            mode: default_panel_layout_mode(),
            enabled_blocks: default_enabled_blocks(),
            stack_order: default_stack_order(),
            grid_left: default_grid_left(),
            grid_right: default_grid_right(),
            grid_third: Vec::new(),
        }
    }
}

impl ControlCenterLayoutConfig {
    pub fn is_enabled(&self, block: PanelBlock) -> bool {
        self.enabled_blocks.contains(&block)
    }

    pub fn normalized_stack(&self) -> Vec<PanelBlock> {
        let mut out = Vec::with_capacity(self.enabled_blocks.len());
        for &b in &self.stack_order {
            if self.is_enabled(b) && !out.contains(&b) {
                out.push(b);
            }
        }
        for &b in &self.enabled_blocks {
            if !out.contains(&b) {
                out.push(b);
            }
        }
        out
    }

    pub fn normalized_columns(&self) -> Vec<Vec<PanelBlock>> {
        let mut cols: [Vec<PanelBlock>; 3] = [Vec::new(), Vec::new(), Vec::new()];
        let mut seen: Vec<PanelBlock> = Vec::new();
        for (ci, src) in [&self.grid_left, &self.grid_right, &self.grid_third]
            .into_iter()
            .enumerate()
        {
            for &b in src {
                if self.is_enabled(b) && !seen.contains(&b) && cols[ci].len() < 5 {
                    cols[ci].push(b);
                    seen.push(b);
                }
            }
        }
        for &b in &self.enabled_blocks {
            if !seen.contains(&b) {
                let target = if cols[0].len() <= cols[1].len() { 0 } else { 1 };
                cols[target].push(b);
                seen.push(b);
            }
        }
        let mut non_empty: Vec<Vec<PanelBlock>> =
            cols.into_iter().filter(|c| !c.is_empty()).collect();
        if non_empty.len() == 1 && non_empty[0].len() >= 2 && self.mode == PanelLayoutMode::Grid2x2
        {
            if let Some(moved) = non_empty[0].pop() {
                non_empty.push(vec![moved]);
            }
        }
        non_empty
    }

    pub fn apps_hub_default() -> Self {
        Self {
            mode: PanelLayoutMode::Grid2x2,
            enabled_blocks: vec![
                PanelBlock::Apps,
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            stack_order: vec![
                PanelBlock::Apps,
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            grid_left: vec![PanelBlock::Apps],
            grid_right: vec![
                PanelBlock::Usage,
                PanelBlock::Tray,
                PanelBlock::Notifications,
            ],
            grid_third: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomQuickToggle {
    pub id: String,
    pub label: String,
    pub command: String,
    #[serde(default)]
    pub args: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlCenterConfig {
    #[serde(default)]
    pub layout: ControlCenterLayoutConfig,
    #[serde(default = "default_enabled_tiles")]
    pub enabled_tiles: Vec<String>,
    #[serde(default)]
    pub custom_toggles: Vec<CustomQuickToggle>,
}

fn default_enabled_tiles() -> Vec<String> {
    vec![
        "wifi".into(),
        "bluetooth".into(),
        "night_light".into(),
        "focus".into(),
        "snip".into(),
        "project".into(),
    ]
}

impl Default for ControlCenterConfig {
    fn default() -> Self {
        Self {
            layout: ControlCenterLayoutConfig::default(),
            enabled_tiles: default_enabled_tiles(),
            custom_toggles: Vec::new(),
        }
    }
}

fn default_start_layout() -> ControlCenterLayoutConfig {
    ControlCenterLayoutConfig::apps_hub_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartMenuConfig {
    #[serde(default = "default_true")]
    pub replace_win_key: bool,
    #[serde(default)]
    pub pinned_apps: Vec<String>,
    #[serde(default = "default_start_layout")]
    pub layout: ControlCenterLayoutConfig,
}

impl Default for StartMenuConfig {
    fn default() -> Self {
        Self {
            replace_win_key: true,
            pinned_apps: Vec::new(),
            layout: default_start_layout(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_true")]
    pub hide_native_taskbar: bool,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default)]
    pub multi_monitor: MultiMonitorConfig,
    #[serde(default)]
    pub layout: LayoutConfig,
    #[serde(default)]
    pub appearance: AppearanceConfig,
    #[serde(default)]
    pub usage_budgets: UsageBudgetsConfig,
    #[serde(default)]
    pub control_center: ControlCenterConfig,
    #[serde(default)]
    pub start_menu: StartMenuConfig,
    #[serde(default)]
    pub dock_menus: Vec<DockMenuButton>,
    #[serde(default = "default_pinned_apps")]
    pub pinned_apps: Vec<PinnedApp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub studio: Option<StudioLayout>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            hide_native_taskbar: true,
            auto_update: true,
            multi_monitor: MultiMonitorConfig::default(),
            layout: LayoutConfig::default(),
            appearance: AppearanceConfig::default(),
            usage_budgets: UsageBudgetsConfig::default(),
            control_center: ControlCenterConfig::default(),
            start_menu: StartMenuConfig::default(),
            dock_menus: Vec::new(),
            pinned_apps: default_pinned_apps(),
            studio: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetInfo {
    pub id: String,
    pub name: String,
    pub background: String,
    pub surface: String,
    pub border: String,
    pub accent: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub struct ColorRgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl ColorRgba {
    pub fn from_hex(hex: &str) -> Self {
        let s = hex.trim().trim_start_matches('#');
        let bytes = match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(30);
                let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(30);
                let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(46);
                (r, g, b, 255)
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).unwrap_or(30);
                let g = u8::from_str_radix(&s[2..4], 16).unwrap_or(30);
                let b = u8::from_str_radix(&s[4..6], 16).unwrap_or(46);
                let a = u8::from_str_radix(&s[6..8], 16).unwrap_or(255);
                (r, g, b, a)
            }
            _ => (30, 30, 46, 255),
        };
        Self {
            r: bytes.0 as f32 / 255.0,
            g: bytes.1 as f32 / 255.0,
            b: bytes.2 as f32 / 255.0,
            a: bytes.3 as f32 / 255.0,
        }
    }

    pub fn to_abgr_u32(self) -> u32 {
        let r = (self.r.clamp(0.0, 1.0) * 255.0).round() as u32;
        let g = (self.g.clamp(0.0, 1.0) * 255.0).round() as u32;
        let b = (self.b.clamp(0.0, 1.0) * 255.0).round() as u32;
        let a = (self.a.clamp(0.0, 1.0) * 255.0).round() as u32;
        (a << 24) | (b << 16) | (g << 8) | r
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EffectiveSettings {
    pub window_filter_mode: WindowFilterMode,
}

impl EffectiveSettings {
    pub fn resolve(config: &Config, win: &WindowsTaskbarSettings) -> Self {
        Self {
            window_filter_mode: config
                .multi_monitor
                .window_filter_mode
                .unwrap_or(win.mm_taskbar_mode),
        }
    }
}

impl Config {
    pub fn config_dir() -> PathBuf {
        if let Ok(appdata) = std::env::var("APPDATA") {
            PathBuf::from(appdata).join("Riceland")
        } else {
            PathBuf::from(".").join(".riceland")
        }
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    pub fn load_or_create() -> Self {
        let path = Self::config_path();
        if path.exists() {
            if let Ok(raw) = fs::read_to_string(&path) {
                if let Ok(mut cfg) = serde_json::from_str::<Config>(&raw) {
                    cfg.normalize();
                    return cfg;
                }
            }
        }
        let mut cfg = Config::default();
        cfg.normalize();
        let _ = cfg.save();
        cfg
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::config_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Create dir error: {e}"))?;
        let path = Self::config_path();
        let pretty =
            serde_json::to_string_pretty(self).map_err(|e| format!("Serialize error: {e}"))?;
        fs::write(&path, pretty).map_err(|e| format!("Write config error: {e}"))
    }

    pub fn presets() -> Vec<PresetInfo> {
        vec![
            PresetInfo {
                id: "obsidian".into(),
                name: "Obsidian".into(),
                background: "#141519FF".into(),
                surface: "#202229FF".into(),
                border: "#30333EFF".into(),
                accent: "#E2E8F0FF".into(),
                text: "#F1F5F9FF".into(),
            },
            PresetInfo {
                id: "catppuccin-mocha".into(),
                name: "Catppuccin Mocha".into(),
                background: "#1E1E2EFF".into(),
                surface: "#313244FF".into(),
                border: "#45475AFF".into(),
                accent: "#B4BEFEFF".into(),
                text: "#CDD6F4FF".into(),
            },
            PresetInfo {
                id: "tokyo-night".into(),
                name: "Tokyo Night".into(),
                background: "#1A1B26FF".into(),
                surface: "#24283BFF".into(),
                border: "#414868FF".into(),
                accent: "#7AA2F7FF".into(),
                text: "#C0CAF5FF".into(),
            },
            PresetInfo {
                id: "antigravity-dark".into(),
                name: "Antigravity Dark".into(),
                background: "#161618FF".into(),
                surface: "#222226FF".into(),
                border: "#323238FF".into(),
                accent: "#818CF8FF".into(),
                text: "#F4F4F5FF".into(),
            },
            PresetInfo {
                id: "vesper".into(),
                name: "Vesper OLED".into(),
                background: "#0B0B0CFF".into(),
                surface: "#18181BFF".into(),
                border: "#29292EFF".into(),
                accent: "#FFC799FF".into(),
                text: "#F4F4F5FF".into(),
            },
            PresetInfo {
                id: "rose-pine".into(),
                name: "Rosé Pine".into(),
                background: "#191724FF".into(),
                surface: "#26233AFF".into(),
                border: "#403D52FF".into(),
                accent: "#EBBCBAFF".into(),
                text: "#E0DEF4FF".into(),
            },
            PresetInfo {
                id: "nord".into(),
                name: "Nord Frost".into(),
                background: "#2E3440FF".into(),
                surface: "#3B4252FF".into(),
                border: "#4C566AFF".into(),
                accent: "#88C0D0FF".into(),
                text: "#ECEFF4FF".into(),
            },
            PresetInfo {
                id: "kanagawa".into(),
                name: "Kanagawa Wave".into(),
                background: "#1F1F28FF".into(),
                surface: "#2A2A37FF".into(),
                border: "#54546DFF".into(),
                accent: "#7E9CD8FF".into(),
                text: "#DCD7BAFF".into(),
            },
            PresetInfo {
                id: "everforest".into(),
                name: "Everforest".into(),
                background: "#232A2EFF".into(),
                surface: "#2D353BFF".into(),
                border: "#475258FF".into(),
                accent: "#A7C080FF".into(),
                text: "#D3C6AAFF".into(),
            },
            PresetInfo {
                id: "gruvbox-dark".into(),
                name: "Gruvbox Dark".into(),
                background: "#282828FF".into(),
                surface: "#3C3836FF".into(),
                border: "#504945FF".into(),
                accent: "#FABD2FFF".into(),
                text: "#EBDBB2FF".into(),
            },
            PresetInfo {
                id: "dracula".into(),
                name: "Dracula".into(),
                background: "#21222CFF".into(),
                surface: "#2E303EFF".into(),
                border: "#44475AFF".into(),
                accent: "#BD93F9FF".into(),
                text: "#F8F8F2FF".into(),
            },
            PresetInfo {
                id: "monokai-pro".into(),
                name: "Monokai Pro".into(),
                background: "#221F22FF".into(),
                surface: "#2D2A2EFF".into(),
                border: "#49464AFF".into(),
                accent: "#FF6188FF".into(),
                text: "#FCFCFAFF".into(),
            },
        ]
    }

    pub fn apply_preset(&mut self, preset_id: &str) {
        self.appearance.preset = preset_id.to_string();
        match preset_id {
            "obsidian" => {
                self.appearance.background_color = "#141519FF".into();
                self.appearance.surface_color = "#202229FF".into();
                self.appearance.border_color = "#30333EFF".into();
                self.appearance.accent_color = "#E2E8F0FF".into();
                self.appearance.hover_pill_color = "#272A34FF".into();
                self.appearance.text_color = "#F1F5F9FF".into();
                self.appearance.muted_text_color = "#94A3B8FF".into();
            }
            "catppuccin-mocha" => {
                self.appearance.background_color = "#1E1E2EFF".into();
                self.appearance.surface_color = "#313244FF".into();
                self.appearance.border_color = "#45475AFF".into();
                self.appearance.accent_color = "#B4BEFEFF".into();
                self.appearance.hover_pill_color = "#313244FF".into();
                self.appearance.text_color = "#CDD6F4FF".into();
                self.appearance.muted_text_color = "#A6ADC8FF".into();
            }
            "tokyo-night" => {
                self.appearance.background_color = "#1A1B26FF".into();
                self.appearance.surface_color = "#24283BFF".into();
                self.appearance.border_color = "#414868FF".into();
                self.appearance.accent_color = "#7AA2F7FF".into();
                self.appearance.hover_pill_color = "#292E42FF".into();
                self.appearance.text_color = "#C0CAF5FF".into();
                self.appearance.muted_text_color = "#787C99FF".into();
            }
            "antigravity-dark" => {
                self.appearance.background_color = "#161618FF".into();
                self.appearance.surface_color = "#222226FF".into();
                self.appearance.border_color = "#323238FF".into();
                self.appearance.accent_color = "#818CF8FF".into();
                self.appearance.hover_pill_color = "#27272BFF".into();
                self.appearance.text_color = "#F4F4F5FF".into();
                self.appearance.muted_text_color = "#A1A1AAFF".into();
            }
            "vesper" => {
                self.appearance.background_color = "#0B0B0CFF".into();
                self.appearance.surface_color = "#18181BFF".into();
                self.appearance.border_color = "#29292EFF".into();
                self.appearance.accent_color = "#FFC799FF".into();
                self.appearance.hover_pill_color = "#222226FF".into();
                self.appearance.text_color = "#F4F4F5FF".into();
                self.appearance.muted_text_color = "#A0A0A0FF".into();
            }
            "rose-pine" => {
                self.appearance.background_color = "#191724FF".into();
                self.appearance.surface_color = "#26233AFF".into();
                self.appearance.border_color = "#403D52FF".into();
                self.appearance.accent_color = "#EBBCBAFF".into();
                self.appearance.hover_pill_color = "#26233AFF".into();
                self.appearance.text_color = "#E0DEF4FF".into();
                self.appearance.muted_text_color = "#908CAAFF".into();
            }
            "nord" => {
                self.appearance.background_color = "#2E3440FF".into();
                self.appearance.surface_color = "#3B4252FF".into();
                self.appearance.border_color = "#4C566AFF".into();
                self.appearance.accent_color = "#88C0D0FF".into();
                self.appearance.hover_pill_color = "#434C5EFF".into();
                self.appearance.text_color = "#ECEFF4FF".into();
                self.appearance.muted_text_color = "#D8DEE9FF".into();
            }
            "kanagawa" => {
                self.appearance.background_color = "#1F1F28FF".into();
                self.appearance.surface_color = "#2A2A37FF".into();
                self.appearance.border_color = "#54546DFF".into();
                self.appearance.accent_color = "#7E9CD8FF".into();
                self.appearance.hover_pill_color = "#363646FF".into();
                self.appearance.text_color = "#DCD7BAFF".into();
                self.appearance.muted_text_color = "#727169FF".into();
            }
            "everforest" => {
                self.appearance.background_color = "#232A2EFF".into();
                self.appearance.surface_color = "#2D353BFF".into();
                self.appearance.border_color = "#475258FF".into();
                self.appearance.accent_color = "#A7C080FF".into();
                self.appearance.hover_pill_color = "#343F44FF".into();
                self.appearance.text_color = "#D3C6AAFF".into();
                self.appearance.muted_text_color = "#859289FF".into();
            }
            "gruvbox-dark" => {
                self.appearance.background_color = "#282828FF".into();
                self.appearance.surface_color = "#3C3836FF".into();
                self.appearance.border_color = "#504945FF".into();
                self.appearance.accent_color = "#FABD2FFF".into();
                self.appearance.hover_pill_color = "#3C3836FF".into();
                self.appearance.text_color = "#EBDBB2FF".into();
                self.appearance.muted_text_color = "#BDAE93FF".into();
            }
            "dracula" => {
                self.appearance.background_color = "#21222CFF".into();
                self.appearance.surface_color = "#2E303EFF".into();
                self.appearance.border_color = "#44475AFF".into();
                self.appearance.accent_color = "#BD93F9FF".into();
                self.appearance.hover_pill_color = "#383A4CFF".into();
                self.appearance.text_color = "#F8F8F2FF".into();
                self.appearance.muted_text_color = "#6272A4FF".into();
            }
            "monokai-pro" => {
                self.appearance.background_color = "#221F22FF".into();
                self.appearance.surface_color = "#2D2A2EFF".into();
                self.appearance.border_color = "#49464AFF".into();
                self.appearance.accent_color = "#FF6188FF".into();
                self.appearance.hover_pill_color = "#3B373CFF".into();
                self.appearance.text_color = "#FCFCFAFF".into();
                self.appearance.muted_text_color = "#939293FF".into();
            }
            _ => {}
        }
    }

    pub fn apply_bar_preset(&mut self, preset_id: &str) {
        self.appearance.bar_preset = preset_id.to_string();
        if preset_id == "match" {
            self.appearance.bar_color = None;
            return;
        }
        if let Some(p) = Self::presets().into_iter().find(|p| p.id == preset_id) {
            self.appearance.bar_color = Some(p.accent);
        }
    }
}

fn default_pinned_apps() -> Vec<PinnedApp> {
    let mut apps = Vec::new();
    let brave_paths = [
        r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
        r"%LOCALAPPDATA%\BraveSoftware\Brave-Browser\Application\brave.exe",
    ];

    for raw_path in brave_paths {
        let expanded = expand_env_vars(raw_path);
        if Path::new(&expanded).exists() {
            apps.push(PinnedApp {
                id: "brave".to_string(),
                name: "Brave Browser".to_string(),
                path: expanded,
                args: String::new(),
                icon_path: None,
            });
            break;
        }
    }
    apps
}

pub fn expand_env_vars(input: &str) -> String {
    let mut out = input.to_string();
    for var in [
        "LOCALAPPDATA",
        "APPDATA",
        "USERPROFILE",
        "ProgramFiles",
        "WINDIR",
    ] {
        let token = format!("%{var}%");
        if out.contains(&token) {
            if let Ok(val) = std::env::var(var) {
                out = out.replace(&token, &val);
            }
        }
    }
    out
}
