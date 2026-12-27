import type {
  ControlCenterLayoutConfig,
  DockModule,
  MenuButtonIcon,
  PanelBlock,
  RicelandConfig,
  VisualizerDisplayMode,
  WindowFilterMode,
} from "../types";

export type NavTab =
  | "style"
  | "control_center"
  | "displays"
  | "pinned"
  | "system"
  | "json";
export type StageMode = "hover" | "expanded" | "pill";

export type DragPayload =
  | { kind: "bar_mod"; id: DockModule; label: string }
  | { kind: "add_viz"; label: string }
  | { kind: "block"; id: PanelBlock; label: string }
  | { kind: "tile"; id: string; label: string }
  | { kind: "pin"; id: string; label: string };

export type ActiveDrag = {
  payload: DragPayload;
  startX: number;
  startY: number;
  x: number;
  y: number;
  moved: boolean;
};

export const ALL_BAR_MODULES: DockModule[] = [
  "start",
  "media",
  "pinned_apps",
  "open_apps",
  "usage",
  "tray",
  "clock",
];

export const BAR_MODULE_META: Record<
  DockModule,
  { label: string; toggleKey: keyof RicelandConfig["layout"] }
> = {
  start: { label: "Start", toggleKey: "show_start" },
  media: { label: "Music", toggleKey: "show_media" },
  pinned_apps: { label: "Pinned Apps", toggleKey: "show_pinned_apps" },
  open_apps: { label: "Open Apps", toggleKey: "show_open_apps" },
  usage: { label: "AI Usage", toggleKey: "show_usage" },
  tray: { label: "Tray", toggleKey: "show_tray_button" },
  clock: { label: "Clock", toggleKey: "show_clock" },
};

export const BLOCK_META: Record<PanelBlock, { title: string; sub: string }> = {
  apps: { title: "Apps", sub: "Search, pinned apps & power" },
  controls: { title: "Controls", sub: "Volume, brightness, audio, Wi-Fi & Bluetooth" },
  notifications: { title: "Notifications", sub: "Live alerts, DND & clear all" },
  calendar: { title: "Calendar", sub: "Month grid & quick navigation" },
  usage: { title: "AI Usage", sub: "Antigravity, Claude & Codex limits" },
  tray: { title: "System Tray", sub: "Running background apps" },
  media: { title: "Now Playing", sub: "Cover art, seek & transport" },
};

export const ALL_BLOCKS: PanelBlock[] = [
  "apps",
  "controls",
  "notifications",
  "calendar",
  "usage",
  "tray",
  "media",
];

export const MENU_ICON_OPTIONS: { id: MenuButtonIcon; label: string }[] = [
  { id: "grid", label: "Grid" },
  { id: "sparkles", label: "Hub" },
  { id: "sliders", label: "Controls" },
  { id: "activity", label: "Usage" },
  { id: "tray", label: "Tray" },
  { id: "bell", label: "Alerts" },
  { id: "calendar", label: "Calendar" },
  { id: "music", label: "Media" },
  { id: "layers", label: "Layers" },
];

export const APPS_HUB_LAYOUT: ControlCenterLayoutConfig = {
  mode: "grid2x2",
  enabled_blocks: ["apps", "usage", "tray", "notifications"],
  stack_order: ["apps", "usage", "tray", "notifications"],
  grid_left: ["apps"],
  grid_right: ["usage", "tray", "notifications"],
  grid_third: [],
};

export const BUILTIN_TILES: { id: string; label: string; desc: string }[] = [
  { id: "wifi", label: "Wi-Fi", desc: "Networks, scan & radio toggle" },
  { id: "bluetooth", label: "Bluetooth", desc: "Paired devices, scan & toggle" },
  { id: "night_light", label: "Night Light", desc: "Warm color filter" },
  { id: "focus", label: "Focus / DND", desc: "Silence toasts" },
  { id: "airplane", label: "Airplane Mode", desc: "Wireless radio settings" },
  { id: "power_saver", label: "Energy Saver", desc: "Power & battery" },
  { id: "snip", label: "Screen Snip", desc: "Snipping Tool" },
  { id: "project", label: "Project", desc: "Display projection" },
  { id: "nearby_share", label: "Nearby Share", desc: "Nearby devices" },
  { id: "accessibility", label: "Accessibility", desc: "Accessibility options" },
];

export const FILTER_OPTIONS: {
  id: WindowFilterMode | "auto";
  title: string;
  desc: string;
}[] = [
  {
    id: "auto",
    title: "Follow Windows",
    desc: "Mirrors your Windows taskbar setting",
  },
  {
    id: "all_displays",
    title: "All Displays",
    desc: "Every screen shows all open windows",
  },
  {
    id: "primary_all_secondary_local",
    title: "Primary All + Local",
    desc: "Main screen shows all, others show local",
  },
  {
    id: "per_display",
    title: "Per Display",
    desc: "Each screen lists only its own windows",
  },
];

export const VIZ_DISPLAY_OPTIONS: {
  id: VisualizerDisplayMode;
  title: string;
  desc: string;
}[] = [
  {
    id: "audio_display",
    title: "Audio App Display",
    desc: "Follows the display playing audio",
  },
  {
    id: "all_displays",
    title: "All Displays",
    desc: "Shows audio waves on every enabled display",
  },
  {
    id: "primary_only",
    title: "Primary Display",
    desc: "Shows audio waves on your main display",
  },
];

export const SAMPLE_WAVE_HEIGHTS = [
  22, 36, 54, 70, 58, 86, 96, 74, 62, 82, 92, 68, 52, 76, 86, 66, 48, 34, 24,
];

export function toRgb6(hex: string): string {
  const clean = hex.replace("#", "");
  return "#" + (clean.length >= 6 ? clean.slice(0, 6) : "141519");
}

export function toHex8(rgb6: string): string {
  return "#" + rgb6.replace("#", "").slice(0, 6).toUpperCase() + "FF";
}

export function hexWithAlpha(hex: string, alpha: number): string {
  const c = toRgb6(hex).replace("#", "");
  const r = parseInt(c.slice(0, 2), 16) || 20;
  const g = parseInt(c.slice(2, 4), 16) || 21;
  const b = parseInt(c.slice(4, 6), 16) || 25;
  return `rgba(${r}, ${g}, ${b}, ${Math.max(0, Math.min(1, alpha))})`;
}

export function moduleGroup(m: DockModule, showPinnedDivider = true): number {
  if (m === "start" || m === "media") return 0;
  if (m === "pinned_apps") return 1;
  if (m === "open_apps") return showPinnedDivider ? 2 : 1;
  return 3;
}

export function normalizedOrder(raw: DockModule[] | undefined): DockModule[] {
  const out: DockModule[] = [];
  for (const m of raw ?? []) {
    if (ALL_BAR_MODULES.includes(m) && !out.includes(m)) out.push(m);
  }
  for (const m of ALL_BAR_MODULES) {
    if (!out.includes(m)) out.push(m);
  }
  return out;
}
