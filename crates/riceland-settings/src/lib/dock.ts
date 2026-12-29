import type { DockItem, RicelandConfig } from "../types";
import { clamp } from "./pointer";

export const BAR_REST = 3;

export const LIMITS = {
  height: [36, 64],
  icon: [18, 40],
  radius: [0, 18],
  lift: [0, 24],
  barWidth: [60, 320],
  barHeight: [4, 12],
  zone: [6, 48],
  spread: [-6, 48],
} as const satisfies Record<string, readonly [number, number]>;

export interface DockGeometry {
  width: number;
  height: number;
  icon: number;
  slot: number;
  spacing: number;
  cell: number;
  pad: number;
  margin: number;
  radius: number;
  text: number;
  windows: number;
  placed: { item: DockItem; x: number; w: number }[];
}

const isGroup = (it: DockItem | undefined) => it?.type === "windows" || it?.type === "pins";

export function hasMenu(it: DockItem | undefined): boolean {
  return it?.type === "clock" || it?.type === "icon";
}

export function dockGeometry(
  config: RicelandConfig,
  items: DockItem[],
  windows = 2,
  room = Infinity
): DockGeometry {
  const at = (spread: number) => layOut({ ...config, layout: { ...config.layout, spread } }, items, windows, room);
  const spread = config.layout.spread ?? 0;
  const wide = at(spread);
  if (wide.natural <= room || spread <= 0) return wide;
  const least = at(0).natural;
  return at(spread * clamp((room - least) / Math.max(1, wide.natural - least), 0, 1));
}

function layOut(
  config: RicelandConfig,
  items: DockItem[],
  windows = 2,
  room = Infinity
): DockGeometry & { natural: number } {
  const { layout } = config;
  const height = Math.max(36, layout.height);
  const icon = clamp(layout.icon_size, 18, height - 10);
  const margin = Math.min(clamp(Math.round(icon * 0.12), 3, 5), (height - icon) / 2 - 3);
  const cell = icon + margin * 2;
  const pad = (height - cell) / 2;
  const spread = layout.spread ?? 0;
  const fullSpacing = clamp(clamp(Math.min(pad, layout.icon_spacing), 2, 8) + spread, 2, 56);
  const ends = pad + clamp(spread, 0, 48);
  const radius = clamp(Math.min(layout.corner_radius, height / 2) - pad, 5, cell / 2);
  const text = clamp(icon / 26, 0.8, 1.25);
  const count = (it: DockItem) =>
    it.type === "pins" ? Math.max(1, config.pinned_apps.length) : it.type === "windows" ? Math.max(1, windows) : 0;
  const run = (n: number, slot: number, spacing: number) => n * slot + (n - 1) * spacing;
  let slot = cell;
  let spacing = fullSpacing;
  const widthOf = (it: DockItem) => {
    switch (it.type) {
      case "icon":
        return cell;
      case "pins":
      case "windows":
        return run(count(it), slot, spacing);
      case "media":
        return 84 * text;
      case "clock":
        return 45 * text + (margin + 3) * 2;
      case "divider":
        return fullSpacing * 2 + 1;
    }
  };
  const gap = (item: DockItem, prev: DockItem | undefined) =>
    !prev || prev.type === "divider" || item.type === "divider" ? 0 : fullSpacing;
  const groups = items.filter(isGroup).reduce((sum, it) => sum + widthOf(it), 0);
  const fixed = items.reduce((sum, it, i) => sum + gap(it, items[i - 1]) + (isGroup(it) ? 0 : widthOf(it)), ends * 2);
  const shrink = groups > 0 ? clamp(Math.max(80, room - fixed) / groups, 0.58, 1) : 1;
  slot *= shrink;
  spacing *= shrink;
  const natural = fixed + groups * shrink;
  let x = ends + Math.max(0, (height - natural) / 2);
  const placed = items.map((item, i) => {
    x += gap(item, items[i - 1]);
    const at = { item, x, w: widthOf(item) };
    x += at.w;
    return at;
  });
  return { width: Math.max(height, Math.min(room, natural)), height, icon, slot, spacing, cell, pad, margin, radius, text, windows: Math.max(1, windows), placed, natural: fixed + groups };
}

export function liveItems(items: DockItem[], pins: number, windows: number, media: boolean, room: number): DockItem[] {
  const seen: DockItem[] = [];
  for (const it of items) {
    if (it.type === "media" && !(media && room >= 380)) continue;
    if (it.type === "pins" && pins === 0) continue;
    if (it.type === "windows" && windows === 0) continue;
    if (it.type === "divider" && (seen[seen.length - 1]?.type ?? "divider") === "divider") continue;
    seen.push(it);
  }
  while (seen[seen.length - 1]?.type === "divider") seen.pop();
  return seen;
}
