use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::win_settings::WindowsTaskbarSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowFilterMode {
    AllDisplays,
    PrimaryAllSecondaryLocal,
    PerDisplay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Alignment {
    Center,
    Left,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackdropStyle {
    Solid,
    Acrylic,
    Blur,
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
    pub show_on_all_displays: Option<bool>,
    #[serde(default)]
    pub window_filter_mode: Option<WindowFilterMode>,
    #[serde(default)]
    pub disabled_monitors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutConfig {
    #[serde(default)]
    pub alignment: Option<Alignment>,
    #[serde(default = "default_true")]
    pub floating: bool,
    #[serde(default = "default_true")]
    pub fullscreen_work_area: bool,
    #[serde(default = "default_true")]
    pub hover_expand: bool,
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
    #[serde(default = "default_padding_x")]
    pub padding_x: f32,
    #[serde(default = "default_corner_radius")]
    pub corner_radius: f32,
    #[serde(default = "default_true")]
    pub show_start: bool,
    #[serde(default = "default_true")]
    pub show_media: bool,
    #[serde(default = "default_true")]
    pub show_visualizer: bool,
    #[serde(default = "default_true")]
    pub hide_dock_in_fullscreen: bool,
    #[serde(default = "default_true")]
    pub hide_visualizer_in_fullscreen: bool,
    #[serde(default = "default_true")]
    pub show_usage: bool,
    #[serde(default = "default_true")]
    pub show_tray_button: bool,
    #[serde(default = "default_true")]
    pub show_clock: bool,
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
            alignment: None,
            floating: true,
            fullscreen_work_area: true,
            hover_expand: true,
            hover_threshold: default_hover_threshold(),
            collapsed_width: default_collapsed_width(),
            collapsed_height: default_collapsed_height(),
            margin_bottom: default_margin_bottom(),
            height: default_height(),
            icon_size: default_icon_size(),
            icon_spacing: default_icon_spacing(),
            padding_x: default_padding_x(),
            corner_radius: default_corner_radius(),
            show_start: true,
            show_media: true,
            show_visualizer: true,
            hide_dock_in_fullscreen: true,
            hide_visualizer_in_fullscreen: true,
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
    #[serde(default = "default_backdrop")]
    pub backdrop: BackdropStyle,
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
    "catppuccin-mocha".to_string()
}
fn default_backdrop() -> BackdropStyle {
    BackdropStyle::Solid
}
fn default_bg_color() -> String {
    "#1E1E2EFF".to_string()
}
fn default_surface_color() -> String {
    "#313244FF".to_string()
}
fn default_border_color() -> String {
    "#45475AFF".to_string()
}
fn default_border_width() -> f32 {
    1.0
}
fn default_accent_color() -> String {
    "#B4BEFEFF".to_string()
}
fn default_hover_pill_color() -> String {
    "#313244FF".to_string()
}
fn default_text_color() -> String {
    "#CDD6F4FF".to_string()
}
fn default_muted_text_color() -> String {
    "#A6ADC8FF".to_string()
}
fn default_hover_scale() -> f32 {
    1.08
}

impl Default for AppearanceConfig {
    fn default() -> Self {
        Self {
            preset: default_preset(),
            backdrop: default_backdrop(),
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
    Controls,
    Notifications,
    Calendar,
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
        }
    }
}

impl ControlCenterLayoutConfig {
    pub fn is_enabled(&self, block: PanelBlock) -> bool {
        self.enabled_blocks.contains(&block)
    }

    pub fn normalized_stack(&self) -> Vec<PanelBlock> {
        let mut out = Vec::with_capacity(3);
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

    pub fn normalized_grid(&self) -> (Vec<PanelBlock>, Vec<PanelBlock>) {
        let mut left = Vec::new();
        let mut right = Vec::new();
        for &b in &self.grid_left {
            if self.is_enabled(b) && !left.contains(&b) && left.len() < 2 {
                left.push(b);
            }
        }
        for &b in &self.grid_right {
            if self.is_enabled(b) && !left.contains(&b) && !right.contains(&b) && right.len() < 2 {
                right.push(b);
            }
        }
        for &b in &self.enabled_blocks {
            if !left.contains(&b) && !right.contains(&b) {
                if left.len() < 2 {
                    left.push(b);
                } else {
                    right.push(b);
                }
            }
        }
        if left.is_empty() && right.len() >= 2 {
            if let Some(moved) = right.pop() {
                left.push(moved);
            }
        }
        if right.is_empty() && left.len() >= 2 {
            if let Some(moved) = left.pop() {
                right.push(moved);
            }
        }
        (left, right)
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartMenuConfig {
    #[serde(default = "default_true")]
    pub replace_win_key: bool,
    #[serde(default)]
    pub pinned_apps: Vec<String>,
}

impl Default for StartMenuConfig {
    fn default() -> Self {
        Self {
            replace_win_key: true,
            pinned_apps: Vec::new(),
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
    pub follow_windows_settings: bool,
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
    #[serde(default = "default_pinned_apps")]
    pub pinned_apps: Vec<PinnedApp>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            hide_native_taskbar: true,
            follow_windows_settings: true,
            auto_update: true,
            multi_monitor: MultiMonitorConfig::default(),
            layout: LayoutConfig::default(),
            appearance: AppearanceConfig::default(),
            usage_budgets: UsageBudgetsConfig::default(),
            control_center: ControlCenterConfig::default(),
            start_menu: StartMenuConfig::default(),
            pinned_apps: default_pinned_apps(),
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
    pub show_on_all_displays: bool,
    pub window_filter_mode: WindowFilterMode,
    pub alignment: Alignment,
}

impl EffectiveSettings {
    pub fn resolve(config: &Config, win: &WindowsTaskbarSettings) -> Self {
        if config.follow_windows_settings {
            Self {
                show_on_all_displays: config
                    .multi_monitor
                    .show_on_all_displays
                    .unwrap_or(win.mm_taskbar_enabled),
                window_filter_mode: config
                    .multi_monitor
                    .window_filter_mode
                    .unwrap_or(win.mm_taskbar_mode),
                alignment: config.layout.alignment.unwrap_or(win.alignment),
            }
        } else {
            Self {
                show_on_all_displays: config.multi_monitor.show_on_all_displays.unwrap_or(true),
                window_filter_mode: config
                    .multi_monitor
                    .window_filter_mode
                    .unwrap_or(WindowFilterMode::PerDisplay),
                alignment: config.layout.alignment.unwrap_or(Alignment::Center),
            }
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
                if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                    return cfg;
                }
            }
        }
        let cfg = Config::default();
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
                accent: "#E4E4E7FF".into(),
                text: "#F4F4F5FF".into(),
            },
            PresetInfo {
                id: "rose-pine".into(),
                name: "Rosé Pine".into(),
                background: "#191724FF".into(),
                surface: "#26233AFF".into(),
                border: "#403D52FF".into(),
                accent: "#C4A7E7FF".into(),
                text: "#E0DEF4FF".into(),
            },
            PresetInfo {
                id: "nord".into(),
                name: "Nord".into(),
                background: "#2E3440FF".into(),
                surface: "#3B4252FF".into(),
                border: "#4C566AFF".into(),
                accent: "#88C0D0FF".into(),
                text: "#ECEFF4FF".into(),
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
        ]
    }

    pub fn apply_preset(&mut self, preset_id: &str) {
        self.appearance.preset = preset_id.to_string();
        self.appearance.backdrop = BackdropStyle::Solid;
        match preset_id {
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
                self.appearance.accent_color = "#E4E4E7FF".into();
                self.appearance.hover_pill_color = "#27272BFF".into();
                self.appearance.text_color = "#F4F4F5FF".into();
                self.appearance.muted_text_color = "#A1A1AAFF".into();
            }
            "rose-pine" => {
                self.appearance.background_color = "#191724FF".into();
                self.appearance.surface_color = "#26233AFF".into();
                self.appearance.border_color = "#403D52FF".into();
                self.appearance.accent_color = "#C4A7E7FF".into();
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
            "gruvbox-dark" => {
                self.appearance.background_color = "#282828FF".into();
                self.appearance.surface_color = "#3C3836FF".into();
                self.appearance.border_color = "#504945FF".into();
                self.appearance.accent_color = "#FABD2FFF".into();
                self.appearance.hover_pill_color = "#3C3836FF".into();
                self.appearance.text_color = "#EBDBB2FF".into();
                self.appearance.muted_text_color = "#BDAE93FF".into();
            }
            _ => {}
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
