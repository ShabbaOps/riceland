use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::config::{
    Config, ControlCenterLayoutConfig, DockModule, MenuButtonIcon, PanelBlock, PanelLayoutMode,
};

pub const GRID_CELL: f32 = 28.0;
pub const GRID_GAP: f32 = 8.0;
pub const GRID_PAD: f32 = 12.0;
pub const GRID_MAX_COLS: u32 = 48;
pub const GRID_MAX_ROWS: u32 = 32;
pub const STUDIO_VERSION: u32 = 2;
const MENU_COLUMN: u32 = 4;
const OLD_MAX_COLS: u32 = 12;
const OLD_MAX_ROWS: u32 = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WidgetId {
    Search,
    Apps,
    Calendar,
    Notifications,
    Media,
    Clock,
    Usage,
    Tray,
    Volume,
    Brightness,
    Wifi,
    Bluetooth,
    Focus,
    NightLight,
    Snip,
    Project,
    Controls,
    Power,
}

impl WidgetId {
    pub const PANEL: [Self; 8] = [
        Self::Volume,
        Self::Brightness,
        Self::Wifi,
        Self::Bluetooth,
        Self::NightLight,
        Self::Focus,
        Self::Snip,
        Self::Project,
    ];

    fn default_size(self) -> (u32, u32) {
        match self {
            Self::Search | Self::Volume | Self::Brightness => (4, 1),
            Self::Apps => (4, 5),
            Self::Calendar => (3, 3),
            Self::Notifications => (4, 3),
            Self::Media | Self::Tray | Self::Usage => (4, 2),
            Self::Controls => (4, 4),
            Self::Power => (1, 1),
            _ => (2, 1),
        }
    }

    pub fn min_size(self) -> (u32, u32) {
        match self {
            Self::Apps => (5, 6),
            Self::Calendar => (5, 5),
            Self::Notifications => (5, 3),
            Self::Media | Self::Usage => (4, 2),
            Self::Clock => (3, 2),
            _ => (2, 2),
        }
    }

    pub fn toggle_id(self) -> Option<&'static str> {
        match self {
            Self::Wifi => Some("wifi"),
            Self::Bluetooth => Some("bluetooth"),
            Self::Focus => Some("focus"),
            Self::NightLight => Some("night_light"),
            Self::Snip => Some("snip"),
            Self::Project => Some("project"),
            _ => None,
        }
    }

    fn from_toggle_id(id: &str) -> Option<Self> {
        [
            Self::Wifi,
            Self::Bluetooth,
            Self::Focus,
            Self::NightLight,
            Self::Snip,
            Self::Project,
        ]
        .into_iter()
        .find(|w| w.toggle_id() == Some(id))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuTile {
    pub widget: WidgetId,
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub off: Vec<WidgetId>,
}

impl MenuTile {
    pub fn new(widget: WidgetId, x: u32, y: u32, w: u32, h: u32) -> Self {
        Self {
            widget,
            x,
            y,
            w,
            h,
            off: Vec::new(),
        }
    }

    pub fn panel_items(&self) -> Vec<WidgetId> {
        WidgetId::PANEL
            .into_iter()
            .filter(|w| !self.off.contains(w))
            .collect()
    }

    fn right(&self) -> u32 {
        self.x.saturating_add(self.w)
    }

    fn bottom(&self) -> u32 {
        self.y.saturating_add(self.h)
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    fn around(&self, other: &Self) -> Self {
        let (x, y) = (self.x.min(other.x), self.y.min(other.y));
        Self {
            x,
            y,
            w: self.right().max(other.right()) - x,
            h: self.bottom().max(other.bottom()) - y,
            ..self.clone()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuGrid {
    pub cols: u32,
    pub rows: u32,
    #[serde(default)]
    pub tiles: Vec<MenuTile>,
}

impl MenuGrid {
    pub fn has(&self, widget: WidgetId) -> bool {
        self.tiles.iter().any(|t| t.widget == widget)
    }

    fn pack(cols: u32, widgets: &[(WidgetId, u32, u32)]) -> Self {
        let mut tiles: Vec<MenuTile> = Vec::with_capacity(widgets.len());
        for &(widget, w, h) in widgets {
            let w = w.min(cols);
            let mut spot = None;
            'search: for y in 0..64 {
                for x in 0..=(cols - w) {
                    let free = tiles
                        .iter()
                        .all(|t| x >= t.x + t.w || t.x >= x + w || y >= t.y + t.h || t.y >= y + h);
                    if free {
                        spot = Some((x, y));
                        break 'search;
                    }
                }
            }
            if let Some((x, y)) = spot {
                tiles.push(MenuTile::new(widget, x, y, w, h));
            }
        }
        let rows = tiles.iter().map(|t| t.y + t.h).max().unwrap_or(1);
        Self { cols, rows, tiles }
    }

    fn block_tiles(block: PanelBlock, toggles: &[WidgetId]) -> Vec<(WidgetId, u32, u32)> {
        let full = |w: WidgetId| (w, MENU_COLUMN, w.default_size().1);
        match block {
            PanelBlock::Apps => vec![full(WidgetId::Apps)],
            PanelBlock::Calendar => vec![full(WidgetId::Calendar)],
            PanelBlock::Notifications => vec![full(WidgetId::Notifications)],
            PanelBlock::Usage => vec![full(WidgetId::Usage)],
            PanelBlock::Tray => vec![full(WidgetId::Tray)],
            PanelBlock::Media => vec![full(WidgetId::Media)],
            PanelBlock::Controls => [WidgetId::Volume, WidgetId::Brightness]
                .into_iter()
                .chain(toggles.iter().copied())
                .map(|w| (w, w.default_size().0, 1))
                .collect(),
        }
    }

    fn stretch(tiles: &mut [(WidgetId, u32, u32)], mut spare: u32) {
        let limit = |w: WidgetId| match w {
            WidgetId::Apps | WidgetId::Notifications | WidgetId::Tray => OLD_MAX_ROWS,
            WidgetId::Calendar | WidgetId::Media => 4,
            WidgetId::Usage => 3,
            _ => 1,
        };
        while spare > 0 {
            let before = spare;
            for (widget, _, h) in tiles.iter_mut() {
                if spare > 0 && *h < limit(*widget) {
                    *h += 1;
                    spare -= 1;
                }
            }
            if spare == before {
                break;
            }
        }
    }

    fn from_layout(layout: &ControlCenterLayoutConfig, toggle_ids: &[String]) -> Self {
        let mut toggles: Vec<WidgetId> = Vec::new();
        for w in toggle_ids
            .iter()
            .filter_map(|id| WidgetId::from_toggle_id(id))
        {
            if !toggles.contains(&w) {
                toggles.push(w);
            }
        }
        let stack = layout.normalized_stack();
        let blocks = if layout.mode == PanelLayoutMode::Stack || stack.len() <= 1 {
            vec![stack]
        } else {
            layout.normalized_columns()
        };
        let rows_of = |tiles: &[(WidgetId, u32, u32)]| Self::pack(MENU_COLUMN, tiles).rows;
        let mut columns: Vec<Vec<(WidgetId, u32, u32)>> = Vec::new();
        for column in blocks.iter().filter(|c| !c.is_empty()) {
            let mut current: Vec<(WidgetId, u32, u32)> = Vec::new();
            for &block in column {
                let mut next = current.clone();
                next.extend(Self::block_tiles(block, &toggles));
                if !current.is_empty() && rows_of(&next) > OLD_MAX_ROWS {
                    columns.push(std::mem::take(&mut current));
                    next = Self::block_tiles(block, &toggles);
                }
                current = next;
            }
            columns.push(current);
        }
        let most = (OLD_MAX_COLS / MENU_COLUMN) as usize;
        if columns.len() > most {
            let all: Vec<_> = columns.into_iter().flatten().collect();
            return Self::pack(OLD_MAX_COLS, &all);
        }
        let rows = columns.iter().map(|c| rows_of(c)).max().unwrap_or(1);
        let mut tiles = Vec::new();
        for (i, column) in columns.iter_mut().enumerate() {
            let spare = rows - rows_of(column);
            Self::stretch(column, spare);
            for mut tile in Self::pack(MENU_COLUMN, column).tiles {
                tile.x += i as u32 * MENU_COLUMN;
                tiles.push(tile);
            }
        }
        Self {
            cols: MENU_COLUMN * columns.len().max(1) as u32,
            rows,
            tiles,
        }
    }

    fn free_for(&self, tile: &MenuTile) -> bool {
        self.tiles
            .iter()
            .all(|t| t.widget == tile.widget || !t.overlaps(tile))
    }

    fn join_apps(&mut self) {
        let take = |tiles: &mut Vec<MenuTile>, widget: WidgetId| {
            let at = tiles.iter().position(|t| t.widget == widget)?;
            Some(tiles.remove(at))
        };
        let search = take(&mut self.tiles, WidgetId::Search);
        let power = take(&mut self.tiles, WidgetId::Power);
        if let Some(mut apps) = take(&mut self.tiles, WidgetId::Apps) {
            let whole = [&search, &power]
                .into_iter()
                .flatten()
                .fold(apps.clone(), |all, part| all.around(part));
            let with_search = search
                .as_ref()
                .map_or_else(|| apps.clone(), |part| apps.around(part));
            if let Some(joined) = [whole, with_search]
                .into_iter()
                .find(|tile| self.free_for(tile))
            {
                apps = joined;
            }
            self.tiles.push(apps);
        } else if let Some(search) = search {
            let (w, h) = WidgetId::Apps.min_size();
            let mut apps = MenuTile {
                widget: WidgetId::Apps,
                w: search.w.max(w),
                h: search.h.max(h),
                ..search
            };
            self.cols = self.cols.max(apps.w);
            apps.x = apps.x.min(self.cols - apps.w);
            if !self.free_for(&apps) {
                apps.x = 0;
                apps.y = self.tiles.iter().map(MenuTile::bottom).max().unwrap_or(0);
            }
            self.rows = self.rows.max(apps.bottom());
            self.tiles.push(apps);
        }
    }

    fn trim(&mut self) {
        let left = self.tiles.iter().map(|t| t.x).min().unwrap_or(0);
        let top = self.tiles.iter().map(|t| t.y).min().unwrap_or(0);
        for tile in &mut self.tiles {
            tile.x -= left;
            tile.y -= top;
        }
        if !self.tiles.is_empty() {
            self.cols = self.tiles.iter().map(MenuTile::right).max().unwrap_or(1);
            self.rows = self.tiles.iter().map(MenuTile::bottom).max().unwrap_or(1);
        }
    }

    fn upgrade(&mut self) {
        self.cols = self.cols.clamp(1, OLD_MAX_COLS) * 2;
        self.rows = self.rows.clamp(1, GRID_MAX_ROWS / 2) * 2;
        for t in &mut self.tiles {
            for v in [&mut t.x, &mut t.y, &mut t.w, &mut t.h] {
                *v = v.saturating_mul(2);
            }
        }
        self.tidy();
        self.join_apps();
        self.trim();
        self.make_room();
    }

    fn make_room(&mut self) {
        for i in 0..self.tiles.len() {
            let tile = self.tiles[i].clone();
            let (min_w, min_h) = tile.widget.min_size();
            let wider = min_w.saturating_sub(tile.w);
            if wider > 0 && self.cols + wider <= GRID_MAX_COLS {
                let line = tile.right();
                for t in &mut self.tiles {
                    if t.x >= line {
                        t.x += wider;
                    } else if t.right() >= line {
                        t.w += wider;
                    }
                }
                self.cols += wider;
            }
            let taller = min_h.saturating_sub(tile.h);
            if taller > 0 && self.rows + taller <= GRID_MAX_ROWS {
                let line = tile.bottom();
                for t in &mut self.tiles {
                    if t.y >= line {
                        t.y += taller;
                    } else if t.bottom() >= line {
                        t.h += taller;
                    }
                }
                self.rows += taller;
            }
        }
    }

    fn tidy(&mut self) {
        self.cols = self.cols.clamp(1, GRID_MAX_COLS);
        self.rows = self.rows.clamp(1, GRID_MAX_ROWS);
        let mut kept: Vec<MenuTile> = Vec::with_capacity(self.tiles.len());
        for mut tile in self.tiles.drain(..) {
            tile.w = tile.w.clamp(1, self.cols);
            tile.h = tile.h.clamp(1, self.rows);
            let fits = tile.right() <= self.cols && tile.bottom() <= self.rows;
            let clear = kept
                .iter()
                .all(|t| t.widget != tile.widget && !t.overlaps(&tile));
            if fits && clear {
                kept.push(tile);
            }
        }
        self.tiles = kept;
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StudioItem {
    Icon { id: String, glyph: String },
    Pins { id: String },
    Windows { id: String },
    Media { id: String },
    Clock { id: String },
    Divider { id: String },
}

impl StudioItem {
    pub fn id(&self) -> &str {
        match self {
            Self::Icon { id, .. }
            | Self::Pins { id }
            | Self::Windows { id }
            | Self::Media { id }
            | Self::Clock { id }
            | Self::Divider { id } => id,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StudioLayout {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub items: Vec<StudioItem>,
    #[serde(default)]
    pub menus: BTreeMap<String, MenuGrid>,
    #[serde(default)]
    pub win_key: Option<String>,
}

fn menu_glyph(icon: MenuButtonIcon) -> &'static str {
    match icon {
        MenuButtonIcon::Grid => "grid",
        MenuButtonIcon::Sparkles => "sparkles",
        MenuButtonIcon::Sliders => "sliders",
        MenuButtonIcon::Activity => "activity",
        MenuButtonIcon::Tray => "tray",
        MenuButtonIcon::Bell => "bell",
        MenuButtonIcon::Calendar => "calendar",
        MenuButtonIcon::Music => "music",
        MenuButtonIcon::Layers => "layers",
    }
}

impl StudioLayout {
    pub fn from_config(config: &Config) -> Self {
        let layout = &config.layout;
        let menu_icon = |id: &str, glyph: &str| StudioItem::Icon {
            id: id.into(),
            glyph: glyph.into(),
        };
        let mut groups: Vec<Vec<StudioItem>> = vec![Vec::new()];
        let customs: Vec<StudioItem> = config
            .dock_menus
            .iter()
            .map(|m| menu_icon(&m.id, menu_glyph(m.icon)))
            .collect();
        if !layout.show_start {
            groups.push(customs.clone());
        }
        let mut last = 0u8;
        for module in layout.normalized_module_order() {
            let (group, items) = match module {
                DockModule::Start if layout.show_start => {
                    let mut items = vec![menu_icon("start", "grid")];
                    items.extend(customs.iter().cloned());
                    (1, items)
                }
                DockModule::Media if layout.show_media => {
                    (1, vec![StudioItem::Media { id: "media".into() }])
                }
                DockModule::PinnedApps if layout.show_pinned_apps => {
                    (2, vec![StudioItem::Pins { id: "pins".into() }])
                }
                DockModule::OpenApps if layout.show_open_apps => (
                    if layout.show_pinned_divider { 3 } else { 2 },
                    vec![StudioItem::Windows {
                        id: "windows".into(),
                    }],
                ),
                DockModule::Usage if layout.show_usage => (4, vec![menu_icon("usage", "activity")]),
                DockModule::Tray if layout.show_tray_button => (4, vec![menu_icon("tray", "tray")]),
                DockModule::Clock if layout.show_clock => {
                    (4, vec![StudioItem::Clock { id: "clock".into() }])
                }
                _ => continue,
            };
            if group == last {
                if let Some(current) = groups.last_mut() {
                    current.extend(items);
                }
            } else {
                groups.push(items);
            }
            last = group;
        }
        let mut items: Vec<StudioItem> = Vec::new();
        for group in groups.into_iter().filter(|g| !g.is_empty()) {
            if !items.is_empty() {
                items.push(StudioItem::Divider {
                    id: format!("divider-{}", items.len()),
                });
            }
            items.extend(group);
        }

        let toggles = &config.control_center.enabled_tiles;
        let mut menus = BTreeMap::new();
        menus.insert(
            "start".to_string(),
            MenuGrid::from_layout(&config.start_menu.layout, toggles),
        );
        menus.insert(
            "clock".to_string(),
            MenuGrid::from_layout(&config.control_center.layout, toggles),
        );
        menus.insert(
            "usage".to_string(),
            MenuGrid::pack(4, &[(WidgetId::Usage, 4, 2)]),
        );
        menus.insert(
            "tray".to_string(),
            MenuGrid::pack(4, &[(WidgetId::Tray, 4, 3)]),
        );
        for m in &config.dock_menus {
            menus.insert(m.id.clone(), MenuGrid::from_layout(&m.layout, toggles));
        }
        let mut layout = Self {
            version: 1,
            items,
            menus,
            win_key: config
                .start_menu
                .replace_win_key
                .then(|| "start".to_string()),
        };
        layout.upgrade();
        layout
    }

    fn upgrade(&mut self) {
        if self.version >= STUDIO_VERSION {
            return;
        }
        let mut grids = self.menus.values();
        let unmarked = self.version == 0
            && !grids.any(|g| g.has(WidgetId::Search) || g.has(WidgetId::Power))
            && self
                .menus
                .values()
                .any(|g| g.cols > OLD_MAX_COLS || g.rows > OLD_MAX_ROWS);
        if !unmarked {
            for grid in self.menus.values_mut() {
                grid.upgrade();
            }
        }
        self.version = STUDIO_VERSION;
    }

    pub fn ensure_pins(&mut self) {
        if self
            .items
            .iter()
            .any(|it| matches!(it, StudioItem::Pins { .. }))
        {
            return;
        }
        let at = self
            .items
            .iter()
            .position(|it| matches!(it, StudioItem::Windows { .. }))
            .unwrap_or(self.items.len());
        self.items
            .insert(at, StudioItem::Pins { id: "pins".into() });
    }

    pub fn toggle_media(&mut self) {
        let before = self.items.len();
        self.items
            .retain(|it| !matches!(it, StudioItem::Media { .. }));
        if self.items.len() == before {
            let at = usize::from(matches!(self.items.first(), Some(StudioItem::Icon { .. })));
            self.items
                .insert(at, StudioItem::Media { id: "media".into() });
        }
    }
}

impl Config {
    pub fn normalize(&mut self) {
        if self.studio.is_none() {
            self.studio = Some(StudioLayout::from_config(self));
        }
        self.hide_native_taskbar = true;
        self.layout.fullscreen_work_area = true;
        let Some(studio) = self.studio.as_mut() else {
            return;
        };
        studio.upgrade();
        for grid in studio.menus.values_mut() {
            grid.tiles
                .retain(|t| !matches!(t.widget, WidgetId::Search | WidgetId::Power));
            grid.tiles
                .retain(|t| t.widget != WidgetId::Controls || !t.panel_items().is_empty());
            grid.tidy();
        }
        let has = |f: fn(&StudioItem) -> bool| studio.items.iter().any(f);
        self.layout.show_media = has(|it| matches!(it, StudioItem::Media { .. }));
        self.layout.show_pinned_apps = has(|it| matches!(it, StudioItem::Pins { .. }));
        self.layout.show_open_apps = has(|it| matches!(it, StudioItem::Windows { .. }));
        self.layout.show_clock = has(|it| matches!(it, StudioItem::Clock { .. }));
        self.start_menu.replace_win_key = studio.win_key.is_some();
    }

    pub fn studio(&self) -> StudioLayout {
        self.studio
            .clone()
            .unwrap_or_else(|| StudioLayout::from_config(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles_fit(grid: &MenuGrid) -> bool {
        grid.tiles.iter().enumerate().all(|(i, a)| {
            a.x + a.w <= grid.cols
                && a.y + a.h <= grid.rows
                && grid.tiles[i + 1..].iter().all(|b| {
                    a.x >= b.x + b.w || b.x >= a.x + a.w || a.y >= b.y + b.h || b.y >= a.y + a.h
                })
        })
    }

    #[test]
    fn upgrading_keeps_every_block() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        let layout = &mut cfg.start_menu.layout;
        layout.mode = PanelLayoutMode::Grid2x2;
        layout.grid_left = vec![PanelBlock::Calendar];
        layout.grid_right = vec![PanelBlock::Usage];
        layout.grid_third = vec![
            PanelBlock::Media,
            PanelBlock::Controls,
            PanelBlock::Apps,
            PanelBlock::Tray,
        ];
        layout.enabled_blocks = vec![
            PanelBlock::Calendar,
            PanelBlock::Usage,
            PanelBlock::Media,
            PanelBlock::Controls,
            PanelBlock::Apps,
            PanelBlock::Tray,
        ];
        cfg.studio = None;
        cfg.normalize();
        let grid = &cfg.studio().menus["start"];
        assert!(tiles_fit(grid));
        for widget in [
            WidgetId::Calendar,
            WidgetId::Usage,
            WidgetId::Media,
            WidgetId::Volume,
            WidgetId::Apps,
            WidgetId::Tray,
        ] {
            assert!(
                grid.tiles.iter().any(|t| t.widget == widget),
                "{widget:?} is gone"
            );
        }
    }

    #[test]
    fn small_old_tiles_grow_and_new_grids_are_not_doubled() {
        let grid = |cols, rows, tiles: &[(WidgetId, u32, u32, u32, u32)]| MenuGrid {
            cols,
            rows,
            tiles: tiles
                .iter()
                .map(|&(widget, x, y, w, h)| MenuTile::new(widget, x, y, w, h))
                .collect(),
        };
        let mut old = grid(
            4,
            3,
            &[(WidgetId::Apps, 0, 0, 4, 2), (WidgetId::Volume, 0, 2, 4, 1)],
        );
        old.upgrade();
        assert!(tiles_fit(&old));
        let at = |w| old.tiles.iter().find(|t| t.widget == w).map(|t| (t.y, t.h));
        assert_eq!(at(WidgetId::Apps), Some((0, 6)));
        assert_eq!((at(WidgetId::Volume), old.rows), (Some((6, 2)), 8));

        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        cfg.normalize();
        let new = grid(
            16,
            14,
            &[(WidgetId::Tray, 0, 0, 8, 6), (WidgetId::Apps, 8, 0, 8, 14)],
        );
        let studio = cfg.studio.as_mut().unwrap();
        studio.version = 0;
        studio.menus = BTreeMap::from([("start".to_string(), new.clone())]);
        cfg.normalize();
        assert_eq!(cfg.studio().menus["start"], new);
    }

    #[test]
    fn older_config_becomes_icons_and_tiles() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        cfg.layout.show_media = false;
        cfg.start_menu.layout.enabled_blocks = vec![
            PanelBlock::Apps,
            PanelBlock::Tray,
            PanelBlock::Notifications,
            PanelBlock::Controls,
            PanelBlock::Usage,
        ];
        cfg.normalize();
        let studio = cfg.studio();
        assert!(!cfg.layout.show_media);
        assert_eq!(studio.items[0].id(), "start");
        assert_eq!(studio.win_key.as_deref(), Some("start"));
        for grid in studio.menus.values() {
            assert!(tiles_fit(grid));
            assert!(grid.rows <= GRID_MAX_ROWS && grid.cols <= GRID_MAX_COLS);
        }
        for w in [
            WidgetId::Apps,
            WidgetId::Tray,
            WidgetId::Notifications,
            WidgetId::Volume,
            WidgetId::Wifi,
            WidgetId::Usage,
        ] {
            assert!(studio.menus["start"].has(w));
        }
    }

    #[test]
    fn menu_columns_keep_their_order_and_fill_the_height() {
        use PanelBlock::*;
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        let layout = &mut cfg.start_menu.layout;
        layout.mode = PanelLayoutMode::Grid2x2;
        layout.enabled_blocks = vec![Apps, Tray, Notifications, Controls, Usage];
        layout.grid_left = vec![Tray, Usage];
        layout.grid_right = vec![Apps];
        layout.grid_third = vec![Notifications, Controls];
        cfg.control_center.layout.mode = PanelLayoutMode::Stack;
        cfg.control_center.layout.enabled_blocks =
            vec![Calendar, Notifications, Controls, Usage, Tray, Media];
        cfg.normalize();
        let menus = cfg.studio().menus;
        let start = &menus["start"];
        assert!(tiles_fit(start) && start.cols == 24);
        let x = |w| start.tiles.iter().find(|t| t.widget == w).map(|t| t.x);
        assert_eq!(x(WidgetId::Tray), Some(0));
        assert_eq!(x(WidgetId::Apps), Some(8));
        assert_eq!(x(WidgetId::Notifications), Some(16));
        for left in [0, 8, 16] {
            let bottom = start
                .tiles
                .iter()
                .filter(|t| t.x / 8 * 8 == left)
                .map(|t| t.y + t.h)
                .max();
            assert_eq!(bottom, Some(start.rows));
        }
        let all = &menus["clock"];
        assert!(tiles_fit(all));
        for w in [
            WidgetId::Calendar,
            WidgetId::Media,
            WidgetId::Tray,
            WidgetId::Volume,
        ] {
            assert!(all.has(w));
        }
    }

    fn menu_from(json: &str) -> MenuGrid {
        let mut cfg = Config::default();
        cfg.normalize();
        let grid: MenuGrid = serde_json::from_str(json).unwrap();
        if let Some(studio) = cfg.studio.as_mut() {
            studio.version = 0;
            studio.menus = BTreeMap::from([("start".to_string(), grid)]);
        }
        cfg.normalize();
        let once = cfg.studio();
        cfg.normalize();
        assert_eq!(once, cfg.studio());
        once.menus["start"].clone()
    }

    #[test]
    fn search_apps_and_power_become_one_tile() {
        let grid = menu_from(
            r#"{"cols":8,"rows":8,"tiles":[
                {"widget":"search","x":4,"y":1,"w":3,"h":1},
                {"widget":"power","x":7,"y":1,"w":1,"h":1},
                {"widget":"apps","x":4,"y":2,"w":4,"h":6},
                {"widget":"tray","x":0,"y":1,"w":4,"h":3}]}"#,
        );
        assert!(tiles_fit(&grid) && grid.tiles.len() == 2);
        assert_eq!((grid.cols, grid.rows), (16, 14));
        let apps = grid.tiles.iter().find(|t| t.widget == WidgetId::Apps);
        assert_eq!(apps.map(|t| (t.x, t.y, t.w, t.h)), Some((8, 0, 8, 14)));
    }

    #[test]
    fn joining_the_apps_tile_never_covers_a_neighbour() {
        let grid = menu_from(
            r#"{"cols":6,"rows":5,"tiles":[
                {"widget":"search","x":0,"y":0,"w":4,"h":1},
                {"widget":"volume","x":0,"y":1,"w":4,"h":1},
                {"widget":"apps","x":0,"y":2,"w":4,"h":3},
                {"widget":"power","x":5,"y":0,"w":1,"h":1}]}"#,
        );
        assert!(tiles_fit(&grid) && grid.has(WidgetId::Volume) && grid.has(WidgetId::Apps));
        let lone = menu_from(
            r#"{"cols":2,"rows":2,"tiles":[
                {"widget":"search","x":0,"y":0,"w":2,"h":1},
                {"widget":"wifi","x":0,"y":1,"w":1,"h":1}]}"#,
        );
        assert!(tiles_fit(&lone) && lone.has(WidgetId::Apps) && lone.has(WidgetId::Wifi));
    }

    #[test]
    fn broken_tiles_are_dropped_without_a_crash() {
        let grid = menu_from(
            r#"{"cols":0,"rows":4000000000,"tiles":[
                {"widget":"wifi","x":4294967295,"y":4294967295,"w":4294967295,"h":0},
                {"widget":"focus","x":0,"y":0,"w":1,"h":1},
                {"widget":"focus","x":0,"y":1,"w":1,"h":1},
                {"widget":"snip","x":0,"y":0,"w":1,"h":2}]}"#,
        );
        assert!(tiles_fit(&grid) && grid.tiles.len() == 1);
    }

    #[test]
    fn studio_layout_survives_a_save() {
        let mut cfg = Config::default();
        cfg.normalize();
        if let Some(studio) = cfg.studio.as_mut() {
            studio.items.push(StudioItem::Icon {
                id: "icon-1".into(),
                glyph: "bot".into(),
            });
            studio.win_key = Some("icon-1".into());
        }
        let raw = serde_json::to_string(&cfg).unwrap();
        let mut back: Config = serde_json::from_str(&raw).unwrap();
        back.normalize();
        assert_eq!(back.studio, cfg.studio);
    }

    #[test]
    fn taking_an_item_off_the_dock_hides_it() {
        let mut cfg = Config::default();
        cfg.normalize();
        if let Some(studio) = cfg.studio.as_mut() {
            studio
                .items
                .retain(|it| !matches!(it, StudioItem::Pins { .. }));
        }
        cfg.normalize();
        assert!(!cfg.layout.show_pinned_apps);
        cfg.studio.as_mut().unwrap().ensure_pins();
        cfg.normalize();
        assert!(cfg.layout.show_pinned_apps);
    }

    #[test]
    fn control_panel_remembers_what_is_crossed_off_and_goes_when_empty() {
        let mut cfg: Config = serde_json::from_str("{}").unwrap();
        cfg.normalize();
        let mut some = MenuTile::new(WidgetId::Controls, 0, 0, 8, 8);
        some.off = vec![WidgetId::Snip, WidgetId::Volume];
        let mut none = some.clone();
        none.off = WidgetId::PANEL.to_vec();
        let grid = |tile| MenuGrid {
            cols: 8,
            rows: 8,
            tiles: vec![tile],
        };
        let studio = cfg.studio.as_mut().unwrap();
        studio.menus = BTreeMap::from([("a".into(), grid(some.clone())), ("b".into(), grid(none))]);
        let text = serde_json::to_string(&cfg).unwrap();
        let mut back: Config = serde_json::from_str(&text).unwrap();
        back.normalize();
        let menus = back.studio().menus;
        assert_eq!(menus["a"].tiles, vec![some]);
        assert_eq!(menus["a"].tiles[0].panel_items().len(), 6);
        assert!(menus["b"].tiles.is_empty());
        let plain = serde_json::to_string(&MenuTile::new(WidgetId::Clock, 0, 0, 4, 2)).unwrap();
        assert!(!plain.contains("off"));
    }
}
