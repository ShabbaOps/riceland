import { mockIPC } from "@tauri-apps/api/mocks";
import type { AppEntry, DockItem, MenuTile, PresetInfo, RicelandConfig, StudioLayout, SystemSnapshot, WidgetId } from "../types";

type DevPreset = PresetInfo & { hover: string; muted: string };

const STORAGE_KEY = "riceland-dev-config-7";

const PRESETS: DevPreset[] = [
  { id: "obsidian", name: "Obsidian", background: "#141519FF", surface: "#202229FF", border: "#30333EFF", accent: "#E2E8F0FF", text: "#F1F5F9FF", hover: "#272A34FF", muted: "#94A3B8FF" },
  { id: "catppuccin-mocha", name: "Catppuccin Mocha", background: "#1E1E2EFF", surface: "#313244FF", border: "#45475AFF", accent: "#B4BEFEFF", text: "#CDD6F4FF", hover: "#313244FF", muted: "#A6ADC8FF" },
  { id: "tokyo-night", name: "Tokyo Night", background: "#1A1B26FF", surface: "#24283BFF", border: "#414868FF", accent: "#7AA2F7FF", text: "#C0CAF5FF", hover: "#292E42FF", muted: "#787C99FF" },
  { id: "antigravity-dark", name: "Antigravity Dark", background: "#161618FF", surface: "#222226FF", border: "#323238FF", accent: "#818CF8FF", text: "#F4F4F5FF", hover: "#27272BFF", muted: "#A1A1AAFF" },
  { id: "vesper", name: "Vesper OLED", background: "#0B0B0CFF", surface: "#18181BFF", border: "#29292EFF", accent: "#FFC799FF", text: "#F4F4F5FF", hover: "#222226FF", muted: "#A0A0A0FF" },
  { id: "rose-pine", name: "Rosé Pine", background: "#191724FF", surface: "#26233AFF", border: "#403D52FF", accent: "#EBBCBAFF", text: "#E0DEF4FF", hover: "#26233AFF", muted: "#908CAAFF" },
  { id: "nord", name: "Nord Frost", background: "#2E3440FF", surface: "#3B4252FF", border: "#4C566AFF", accent: "#88C0D0FF", text: "#ECEFF4FF", hover: "#434C5EFF", muted: "#D8DEE9FF" },
  { id: "kanagawa", name: "Kanagawa Wave", background: "#1F1F28FF", surface: "#2A2A37FF", border: "#54546DFF", accent: "#7E9CD8FF", text: "#DCD7BAFF", hover: "#363646FF", muted: "#727169FF" },
  { id: "everforest", name: "Everforest", background: "#232A2EFF", surface: "#2D353BFF", border: "#475258FF", accent: "#A7C080FF", text: "#D3C6AAFF", hover: "#343F44FF", muted: "#859289FF" },
  { id: "gruvbox-dark", name: "Gruvbox Dark", background: "#282828FF", surface: "#3C3836FF", border: "#504945FF", accent: "#FABD2FFF", text: "#EBDBB2FF", hover: "#3C3836FF", muted: "#BDAE93FF" },
  { id: "dracula", name: "Dracula", background: "#21222CFF", surface: "#2E303EFF", border: "#44475AFF", accent: "#BD93F9FF", text: "#F8F8F2FF", hover: "#383A4CFF", muted: "#6272A4FF" },
  { id: "monokai-pro", name: "Monokai Pro", background: "#221F22FF", surface: "#2D2A2EFF", border: "#49464AFF", accent: "#FF6188FF", text: "#FCFCFAFF", hover: "#3B373CFF", muted: "#939293FF" },
];

const APPS: AppEntry[] = [
  ["Calculator", "#5b6ee1"], ["Discord", "#5865f2"], ["File Explorer", "#f2b632"], ["Firefox", "#ff7139"],
  ["Mail", "#2f8fe8"], ["Microsoft Edge", "#1fa39a"], ["Notepad", "#58b7e8"], ["Obsidian", "#8b5cf6"],
  ["Paint", "#e25c8a"], ["Photos", "#3fa7f5"], ["Settings", "#7c8596"], ["Spotify", "#1ed760"],
  ["Steam", "#2a6fa8"], ["Terminal", "#3b3f4a"], ["Visual Studio Code", "#2489ca"], ["Weather", "#4aa3ff"],
].map(([name, color]) => ({
  name,
  target: `shell:AppsFolder\\${name}`,
  icon: `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect x="3" y="3" width="42" height="42" rx="11" fill="${color}"/><text x="24" y="33" font-family="Segoe UI" font-size="25" font-weight="700" fill="#fff" text-anchor="middle">${name[0]}</text></svg>`)}`,
}));

const tile = (widget: WidgetId, x: number, y: number, w: number, h: number): MenuTile => ({
  widget,
  x: x * 2,
  y: y * 2,
  w: w * 2,
  h: h * 2,
});
const controls = (x: number, y: number) => [
  tile("volume", x, y, 4, 1),
  tile("brightness", x, y + 1, 4, 1),
  tile("wifi", x, y + 2, 2, 1),
  tile("bluetooth", x + 2, y + 2, 2, 1),
  tile("night_light", x, y + 3, 2, 1),
  tile("focus", x + 2, y + 3, 2, 1),
  tile("snip", x, y + 4, 2, 1),
  tile("project", x + 2, y + 4, 2, 1),
];
const menuIcon = (id: string, glyph: string): DockItem => ({ id, type: "icon", glyph });

const STUDIO: StudioLayout = {
  version: 2,
  items: [
    menuIcon("start", "grid"),
    { id: "media", type: "media" },
    { id: "divider-1", type: "divider" },
    { id: "pins", type: "pins" },
    { id: "divider-2", type: "divider" },
    { id: "windows", type: "windows" },
    { id: "divider-3", type: "divider" },
    menuIcon("usage", "activity"),
    menuIcon("tray", "tray"),
    { id: "clock", type: "clock" },
  ],
  menus: {
    start: {
      cols: 24,
      rows: 16,
      tiles: [
        tile("tray", 0, 0, 4, 5),
        tile("usage", 0, 5, 4, 3),
        tile("apps", 4, 0, 4, 8),
        tile("notifications", 8, 0, 4, 3),
        ...controls(8, 3),
      ],
    },
    clock: { cols: 8, rows: 16, tiles: [tile("notifications", 0, 0, 4, 3), ...controls(0, 3)] },
    usage: { cols: 8, rows: 4, tiles: [tile("usage", 0, 0, 4, 2)] },
    tray: { cols: 8, rows: 6, tiles: [tile("tray", 0, 0, 4, 3)] },
  },
  win_key: "start",
};

const pinOf = (target: string, name: string) => ({
  id: target.toLowerCase(),
  name,
  path: target,
  args: "",
  icon_path: target.startsWith("shell:") ? target : null,
});

function defaults(): RicelandConfig {
  const base = PRESETS[0];
  return {
    enabled: true,
    hide_native_taskbar: true,
    auto_update: true,
    multi_monitor: {
      window_filter_mode: null,
      disabled_monitors: [],
      visualizer_display_mode: "audio_display",
      visualizer_disabled_monitors: [],
    },
    layout: {
      fullscreen_work_area: true,
      hover_expand: true,
      hover_threshold: 18,
      collapsed_width: 140,
      collapsed_height: 5,
      margin_bottom: 8,
      height: 46,
      icon_size: 26,
      icon_spacing: 8,
      padding_x: 12,
      corner_radius: 10,
      module_order: ["start", "media", "pinned_apps", "open_apps", "usage", "tray", "clock"],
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
    },
    appearance: {
      preset: base.id,
      dock_opacity: 0.94,
      bar_preset: "match",
      bar_color: null,
      bar_opacity: 0.86,
      background_color: base.background,
      surface_color: base.surface,
      border_color: base.border,
      border_width: 1,
      accent_color: base.accent,
      hover_pill_color: base.hover,
      text_color: base.text,
      muted_text_color: base.muted,
      hover_scale: 1.08,
    },
    usage_budgets: {
      claude_5h_limit: 250,
      claude_7d_limit: 3000,
      codex_5h_limit: 120,
      codex_7d_limit: 1200,
      antigravity_5h_limit: 450,
      antigravity_7d_limit: 3000,
    },
    control_center: {
      layout: {
        mode: "grid2x2",
        enabled_blocks: ["controls", "notifications", "calendar"],
        stack_order: ["calendar", "notifications", "controls"],
        grid_left: ["calendar", "controls"],
        grid_right: ["notifications"],
        grid_third: [],
      },
      enabled_tiles: ["wifi", "bluetooth", "night_light", "focus", "snip", "project"],
      custom_toggles: [],
    },
    start_menu: {
      replace_win_key: true,
      pinned_apps: [],
      layout: {
        mode: "grid2x2",
        enabled_blocks: ["apps", "usage", "tray", "notifications"],
        stack_order: ["apps", "usage", "tray", "notifications"],
        grid_left: ["apps"],
        grid_right: ["usage", "tray", "notifications"],
        grid_third: [],
      },
    },
    dock_menus: [],
    studio: STUDIO,
    pinned_apps: ["Spotify", "Steam"].map((name) => pinOf(`shell:AppsFolder\\${name}`, name)),
  };
}

function load(): RicelandConfig {
  const raw = localStorage.getItem(STORAGE_KEY);
  return raw ? (JSON.parse(raw) as RicelandConfig) : defaults();
}

function save(config: RicelandConfig): RicelandConfig {
  localStorage.setItem(STORAGE_KEY, JSON.stringify(config));
  return config;
}

function withPreset(config: RicelandConfig, id: string): RicelandConfig {
  const p = PRESETS.find((x) => x.id === id);
  if (!p) return config;
  return {
    ...config,
    appearance: {
      ...config.appearance,
      preset: p.id,
      background_color: p.background,
      surface_color: p.surface,
      border_color: p.border,
      accent_color: p.accent,
      text_color: p.text,
      hover_pill_color: p.hover,
      muted_text_color: p.muted,
    },
  };
}

function withBarPreset(config: RicelandConfig, id: string): RicelandConfig {
  const accent = PRESETS.find((x) => x.id === id)?.accent ?? null;
  return {
    ...config,
    appearance: { ...config.appearance, bar_preset: id, bar_color: accent },
  };
}

function snapshot(): SystemSnapshot {
  return {
    config: load(),
    win_settings: { mm_taskbar_enabled: true, mm_taskbar_mode: "all_displays", auto_hide: false },
    monitors: [
      { device_name: "DISPLAY1", is_primary: true, left: 0, top: 0, width: 2560, height: 1440, dpi: 96 },
      { device_name: "DISPLAY2", is_primary: false, left: 2560, top: 180, width: 1920, height: 1080, dpi: 96 },
    ],
    presets: PRESETS,
    config_path: "Browser preview",
    dock_running: true,
  };
}

export function installBrowserBackend() {
  mockIPC((cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    switch (cmd) {
      case "get_canvas":
        return { width: window.innerWidth, height: window.innerHeight, windows: 4, tray: 18, media: true, open: ["open:0", "open:1", "open:2", "open:3"] };
      case "get_snapshot":
        return snapshot();
      case "save_config":
        save(args.config as RicelandConfig);
        return null;
      case "apply_preset":
        return save(withPreset(load(), args.presetId as string));
      case "apply_bar_preset":
        return save(withBarPreset(load(), args.presetId as string));
      case "reset_defaults":
        return save(defaults());
      case "list_apps":
        return APPS;
      case "file_icons":
        return Object.fromEntries(
          (args.paths as string[]).flatMap((p) => {
            const app = APPS.find((a) => a.target === p) ?? (p.startsWith("open:") && APPS[[2, 3, 13, 14][Number(p.slice(5))]]);
            return app ? [[p, app.icon]] : [];
          })
        );
      case "pin_app": {
        const now = load();
        return save({ ...now, pinned_apps: [...now.pinned_apps, pinOf(args.target as string, args.name as string)] });
      }
      case "unpin_app": {
        const now = load();
        return save({ ...now, pinned_apps: now.pinned_apps.filter((p) => p.id !== args.id) });
      }
      case "studio_ready":
        return null;
      case "win_close":
        document.body.dataset.closed = "true";
        return null;
      case "restart_dock":
        return true;
      case "check_for_updates":
        throw new Error("Unavailable in the browser preview");
      default:
        return null;
    }
  });
}
