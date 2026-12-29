import type { MenuGrid, MenuTile, WidgetId } from "../types";
import { clamp } from "./pointer";

export const CELL = 28;
export const GAP = 8;
export const PAD = 12;
export const COLS = [2, 48] as const;
export const ROWS = [2, 32] as const;

type Spec = { name: string; w: number; h: number; min: [number, number] };
type Axis = "x" | "y";
export type Side = -1 | 0 | 1;
export type Limits = { cols: number; rows: number };

const toggle = (name: string): Spec => ({ name, w: 4, h: 2, min: [2, 2] });

export const WIDGETS: Record<WidgetId, Spec> = {
  apps: { name: "Apps", w: 8, h: 10, min: [5, 6] },
  calendar: { name: "Calendar", w: 6, h: 6, min: [5, 5] },
  notifications: { name: "Alerts", w: 8, h: 6, min: [5, 3] },
  media: { name: "Music", w: 8, h: 4, min: [4, 2] },
  clock: { name: "Clock", w: 4, h: 2, min: [3, 2] },
  usage: { name: "AI usage", w: 8, h: 4, min: [4, 2] },
  tray: { name: "Tray", w: 8, h: 4, min: [2, 2] },
  volume: { name: "Volume", w: 8, h: 2, min: [2, 2] },
  brightness: { name: "Brightness", w: 8, h: 2, min: [2, 2] },
  wifi: toggle("Wi-Fi"),
  bluetooth: toggle("Bluetooth"),
  focus: toggle("Focus"),
  night_light: toggle("Night light"),
  snip: toggle("Snip"),
  project: toggle("Project"),
  controls: { name: "Control panel", w: 8, h: 8, min: [6, 6] },
};

export const PANEL: WidgetId[] = ["volume", "brightness", "wifi", "bluetooth", "night_light", "focus", "snip", "project"];

export const panelItems = (off: WidgetId[] = []) => PANEL.filter((id) => !off.includes(id));

const isSlider = (id: WidgetId): boolean => id === "volume" || id === "brightness";

export function smallest(t: MenuTile): [number, number] {
  if (t.widget !== "controls") return WIDGETS[t.widget].min;
  const items = panelItems(t.off);
  const toggles = items.filter((id) => !isSlider(id)).length;
  const height = 10 + (items.length - toggles) * 36 + Math.ceil(toggles / 3) * 50;
  return [toggles > 2 ? 6 : 4, Math.max(2, Math.ceil((height + GAP) / (CELL + GAP)))];
}

export function panelCells(w: number, h: number, items: WidgetId[]) {
  const pad = 8;
  const gap = 6;
  const sliders = items.filter(isSlider);
  const toggles = items.filter((id) => !isSlider(id));
  const wide = w - pad * 2;
  const arrange = (high: number) => {
    const shapes = Array.from({ length: Math.max(1, toggles.length) }, (_, i) => {
      const rows = Math.ceil(toggles.length / (i + 1));
      const lines = sliders.length + rows;
      const each = (high - gap * (lines - 1)) / Math.max(1, lines);
      const slider = rows === 0 ? each : Math.min(each, 40);
      const left = high - sliders.length * (slider + gap);
      return { cols: i + 1, slider, h: (left + gap) / Math.max(1, rows) - gap, w: (wide + gap) / (i + 1) - gap };
    });
    const roomyOnes = shapes.filter((s) => s.w > 100 && s.h >= 36);
    return (
      roomyOnes[roomyOnes.length - 1] ??
      shapes.reduce((a, b) => (Math.min(b.w, b.h) >= Math.min(a.w, a.h) ? b : a))
    );
  };
  const full = arrange(h - pad * 2);
  const less = arrange(h - pad * 2 - 24);
  const titled =
    less.cols === full.cols &&
    (sliders.length === 0 || less.slider >= 32) &&
    (toggles.length === 0 || less.h >= (less.w > 100 ? 40 : 46));
  const best = titled ? less : full;
  const start = pad + (titled ? 24 : 0);
  const cells = sliders.map((id: WidgetId, i) => ({ id, x: pad, y: start + i * (best.slider + gap), w: wide, h: best.slider }));
  const top = start + sliders.length * (best.slider + gap);
  toggles.forEach((id, i) => {
    const row = Math.floor(i / best.cols);
    const inRow = Math.min(best.cols, toggles.length - row * best.cols);
    const step = (wide + gap) / inRow;
    cells.push({ id, x: pad + (i % best.cols) * step, y: top + row * (best.h + gap), w: step - gap, h: best.h });
  });
  return { titled, cells };
}

export const span = (n: number, cell = CELL) => n * cell + (n - 1) * GAP;

export const fitting = (room: number) => Math.floor((room - PAD * 2 + GAP) / (CELL + GAP));

export function cellSize(grid: MenuGrid, room: { w: number; h: number }): number {
  const fit = (space: number, n: number) => (space - PAD * 2 - GAP * (n - 1)) / n;
  return Math.max(12, Math.min(CELL, fit(room.w, grid.cols), fit(room.h, grid.rows)));
}

const overlaps = (a: MenuTile, b: MenuTile) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

const size = (axis: Axis) => (axis === "x" ? "w" : "h");
const least = (t: MenuTile, axis: Axis) =>
  Math.min(smallest(t)[axis === "x" ? 0 : 1], Math.max(1, t[size(axis)]));

type Span = { from: number; to: number; min: number };

function arrange(tiles: MenuTile[], axis: Axis, length: number, spans: Span[]): MenuTile[] | null {
  const side = size(axis);
  const cross: Axis = axis === "x" ? "y" : "x";
  const breadth = size(cross);
  const order = tiles.map((_, i) => i).sort((a, b) => tiles[a][axis] - tiles[b][axis]);
  const before = (a: number, b: number) =>
    tiles[a][axis] + tiles[a][side] <= tiles[b][axis] &&
    tiles[a][cross] < tiles[b][cross] + tiles[b][breadth] &&
    tiles[b][cross] < tiles[a][cross] + tiles[a][breadth];
  const last = new Array<number>(tiles.length).fill(length);
  for (const i of [...order].reverse())
    for (const next of order) if (before(i, next)) last[i] = Math.min(last[i], last[next] - spans[next].min);
  const start = new Array<number>(tiles.length).fill(0);
  const end = new Array<number>(tiles.length).fill(0);
  for (const i of order) {
    let floor = 0;
    for (const prev of order) if (before(prev, i)) floor = Math.max(floor, end[prev]);
    if (floor + spans[i].min > last[i]) return null;
    start[i] = clamp(spans[i].from, floor, last[i] - spans[i].min);
    end[i] = clamp(spans[i].to, start[i] + spans[i].min, last[i]);
  }
  return tiles.map((t, i) => ({ ...t, [axis]: start[i], [side]: end[i] - start[i] }));
}

function shortest(tiles: MenuTile[], axis: Axis): number {
  const spans = tiles.map((t) => ({ from: 0, to: 0, min: least(t, axis) }));
  const tight = arrange(tiles, axis, 10_000, spans) ?? tiles;
  return Math.max(1, ...tight.map((t) => t[axis] + t[size(axis)]));
}

function dropEmpty(tiles: MenuTile[], axis: Axis, length: number, spare: number): [MenuTile[], number] {
  const side = size(axis);
  let next = tiles;
  let now = length;
  for (let at = length - 1; at >= 0 && spare > 0; at--) {
    if (next.some((t) => t[axis] <= at && at < t[axis] + t[side])) continue;
    next = next.map((t) => (t[axis] > at ? { ...t, [axis]: t[axis] - 1 } : t));
    now--;
    spare--;
  }
  return [next, now];
}

function slide(tiles: MenuTile[], axis: Axis, now: number, to: number): MenuTile[] | null {
  const side = size(axis);
  const lines = [...new Set([0, now, ...tiles.flatMap((t) => [t[axis], t[axis] + t[side]])])].sort((a, b) => a - b);
  const last = new Map<number, number>();
  for (let i = lines.length - 1; i >= 0; i--) {
    let most = i === lines.length - 1 ? to : last.get(lines[i + 1])!;
    for (const t of tiles)
      if (t[axis] === lines[i]) most = Math.min(most, last.get(t[axis] + t[side])! - least(t, axis));
    last.set(lines[i], most);
  }
  if (last.get(0)! < 0) return null;
  const at = new Map<number, number>([[0, 0]]);
  for (let i = 1; i < lines.length; i++) {
    let floor = at.get(lines[i - 1])!;
    for (const t of tiles)
      if (t[axis] + t[side] === lines[i]) floor = Math.max(floor, at.get(t[axis])! + least(t, axis));
    at.set(lines[i], i === lines.length - 1 ? to : clamp(Math.round((lines[i] * to) / now), floor, last.get(lines[i])!));
  }
  return tiles.map((t) => {
    const from = at.get(t[axis])!;
    return { ...t, [axis]: from, [side]: at.get(t[axis] + t[side])! - from };
  });
}

function stretch(tiles: MenuTile[], axis: Axis, length: number, target: number): [MenuTile[], number] {
  const side = size(axis);
  const [kept, now] = dropEmpty(tiles, axis, length, length - target);
  const to = Math.max(target, shortest(kept, axis));
  if (to === now) return [kept, now];
  for (let n = to; n <= Math.max(now, to); n++) {
    const slid = slide(kept, axis, now, n);
    if (slid) return [slid, n];
  }
  const at = (edge: number) => Math.round((edge * to) / now);
  const spans = kept.map((t) => ({ from: at(t[axis]), to: at(t[axis] + t[side]), min: least(t, axis) }));
  const next = arrange(kept, axis, to, spans);
  return next ? [next, to] : [tiles, length];
}

export function resizeMenu(grid: MenuGrid, cols: number, rows: number): MenuGrid {
  const [wide, nextCols] = stretch(grid.tiles, "x", grid.cols, clamp(cols, COLS[0], COLS[1]));
  const [tiles, nextRows] = stretch(wide, "y", grid.rows, clamp(rows, ROWS[0], ROWS[1]));
  return { cols: nextCols, rows: nextRows, tiles };
}

const mirror = (tiles: MenuTile[], axis: Axis, length: number) =>
  tiles.map((t) => ({ ...t, [axis]: length - t[axis] - t[size(axis)] }));

function pull(
  tiles: MenuTile[],
  widget: WidgetId,
  axis: Axis,
  length: number,
  most: number,
  edge: Side,
  want: number
): [MenuTile[], number] {
  const side = size(axis);
  const flip = edge < 0;
  const from = flip ? mirror(tiles, axis, length) : tiles;
  const own = from.find((t) => t.widget === widget);
  if (!own || edge === 0) return [tiles, length];
  const reach = Math.max(length, most);
  const goal = clamp(want, least(own, axis), Math.max(own[side], reach - own[axis]));
  const spans = (w: number) =>
    from.map((t) =>
      t.widget === widget
        ? { from: t[axis], to: t[axis] + w, min: w }
        : { from: t[axis], to: t[axis] + t[side], min: least(t, axis) }
    );
  for (let w = goal; w >= Math.min(goal, own[side]); w--) {
    for (let len = Math.max(length, own[axis] + w); len <= reach; len++) {
      const next = arrange(from, axis, len, spans(w));
      if (!next || next.find((t) => t.widget === widget)?.[axis] !== own[axis]) continue;
      return [flip ? mirror(next, axis, len) : next, len];
    }
  }
  return [tiles, length];
}

export function resizeTile(
  grid: MenuGrid,
  widget: WidgetId,
  edges: [Side, Side],
  by: [number, number],
  limits: Limits
): MenuGrid {
  const own = grid.tiles.find((t) => t.widget === widget);
  if (!own) return grid;
  if (edges[0] !== 0 && by[1] * edges[1] < 0) {
    const short = resizeTile(grid, widget, [0, edges[1]], by, limits);
    return resizeTile(short, widget, [edges[0], 0], by, limits);
  }
  const [wide, cols] = pull(grid.tiles, widget, "x", grid.cols, limits.cols, edges[0], own.w + by[0] * edges[0]);
  const [tiles, rows] = pull(wide, widget, "y", grid.rows, limits.rows, edges[1], own.h + by[1] * edges[1]);
  return { cols, rows, tiles };
}

const inside = (t: MenuTile, x: number, y: number) => x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h;

const roomy = (tile: MenuTile, at: MenuTile) => at.w >= smallest(tile)[0] && at.h >= smallest(tile)[1];

function settle(tiles: MenuTile[], cols: number, rows: number, lead: MenuTile): MenuTile[] | null {
  const placed = [lead, ...tiles.filter((t) => !overlaps(t, lead))];
  for (const t of tiles.filter((t) => overlaps(t, lead)).sort((a, b) => a.y - b.y || a.x - b.x)) {
    let best: MenuTile | null = null;
    let score = Infinity;
    for (let y = 0; y <= rows - t.h; y++) {
      for (let x = 0; x <= cols - t.w; x++) {
        const d = Math.abs(x - t.x) + Math.abs(y - t.y) * 1.1;
        if (d >= score) continue;
        const at = { ...t, x, y };
        if (placed.some((p) => overlaps(p, at))) continue;
        score = d;
        best = at;
      }
    }
    if (!best) return null;
    placed.push(best);
  }
  return placed;
}

function carve(t: MenuTile, lead: MenuTile): MenuTile | null {
  if (!overlaps(t, lead)) return t;
  const right = lead.x + lead.w;
  const low = lead.y + lead.h;
  const parts = [
    { ...t, w: lead.x - t.x },
    { ...t, x: right, w: t.x + t.w - right },
    { ...t, h: lead.y - t.y },
    { ...t, y: low, h: t.y + t.h - low },
  ].filter((p) => p.w >= least(t, "x") && p.h >= least(t, "y"));
  return parts.sort((a, b) => b.w * b.h - a.w * a.h)[0] ?? null;
}

export function dropTile(
  grid: MenuGrid,
  tile: MenuTile,
  pointer: { x: number; y: number },
  limits: Limits
): MenuGrid {
  const own = grid.tiles.find((t) => t.widget === tile.widget);
  const rest = grid.tiles.filter((t) => t.widget !== tile.widget);
  const under = rest.find((t) => inside(t, pointer.x, pointer.y));
  if (own && under && roomy(tile, under) && roomy(under, own)) {
    const { x, y, w, h } = under;
    return {
      ...grid,
      tiles: [
        ...rest.map((t) => (t === under ? { ...t, x: own.x, y: own.y, w: own.w, h: own.h } : t)),
        { ...tile, x, y, w, h },
      ],
    };
  }
  const fits = tile.x + tile.w <= grid.cols && tile.y + tile.h <= grid.rows;
  if (fits && rest.every((t) => !overlaps(t, tile))) return { ...grid, tiles: [...rest, tile] };
  if (own && !under && fits) return grid;
  if (fits) {
    const cut = rest.map((t) => carve(t, tile));
    if (cut.every((t) => t !== null)) return { ...grid, tiles: [...cut, tile] };
  }
  const cols = Math.max(grid.cols, tile.x + tile.w);
  for (let rows = Math.max(grid.rows, tile.y + tile.h); rows <= Math.max(grid.rows, limits.rows); rows++) {
    const next = settle(rest, cols, rows, tile);
    if (next) return { cols, rows, tiles: next };
  }
  return grid;
}

export function crossOff(grid: MenuGrid, id: WidgetId, limits: Limits): MenuGrid {
  const own = grid.tiles.find((t) => t.widget === "controls");
  if (!own) return grid;
  const was = own.off ?? [];
  const off = was.includes(id) ? was.filter((w) => w !== id) : [...was, id];
  const rest = grid.tiles.filter((t) => t !== own);
  if (panelItems(off).length === 0) return { ...grid, tiles: rest };
  const next = { ...own, off };
  const tiles = grid.tiles.map((t) => (t === own ? next : t));
  const more = smallest(next).map((n, i) => Math.max(0, n - [own.w, own.h][i])) as [number, number];
  return more[0] + more[1] > 0
    ? resizeTile({ ...grid, tiles }, "controls", [1, 1], more, limits)
    : { ...grid, tiles };
}

export function addTile(grid: MenuGrid, widget: WidgetId, limits: Limits): MenuGrid | null {
  const { w, h, min } = WIDGETS[widget];
  const free = (tile: MenuTile) => grid.tiles.every((t) => !overlaps(t, tile));
  if (grid.tiles.length === 0) {
    const tile = { widget, x: 0, y: 0, w: Math.min(w, limits.cols), h: Math.min(h, limits.rows) };
    return { cols: tile.w, rows: tile.h, tiles: [tile] };
  }
  let best: MenuTile | null = null;
  for (let y = 0; y <= grid.rows - min[1]; y++) {
    for (let x = 0; x <= grid.cols - min[0]; x++) {
      let tile: MenuTile = { widget, x, y, w: min[0], h: min[1] };
      if (!free(tile)) continue;
      for (let grew = true; grew; ) {
        grew = false;
        const wider = { ...tile, w: tile.w + 1 };
        if (wider.w <= w && x + wider.w <= grid.cols && free(wider)) [tile, grew] = [wider, true];
        const taller = { ...tile, h: tile.h + 1 };
        if (taller.h <= h && y + taller.h <= grid.rows && free(taller)) [tile, grew] = [taller, true];
      }
      if (!best || tile.w * tile.h > best.w * best.h) best = tile;
    }
  }
  const filled = best && { ...grid, tiles: [...grid.tiles, best] };
  if (best && best.w * best.h * 2 >= w * h) return filled;
  const wide = clamp(w, min[0], Math.max(min[0], grid.cols));
  if (grid.cols >= min[0] && grid.rows + min[1] <= limits.rows) {
    const tall = Math.min(h, limits.rows - grid.rows);
    const tile = { widget, x: 0, y: grid.rows, w: wide, h: tall };
    return { ...grid, rows: grid.rows + tall, tiles: [...grid.tiles, tile] };
  }
  if (grid.cols + min[0] <= limits.cols) {
    const across = Math.min(w, limits.cols - grid.cols);
    const rows = Math.max(grid.rows, min[1]);
    const tile = { widget, x: grid.cols, y: 0, w: across, h: Math.min(h, rows) };
    return { cols: grid.cols + across, rows, tiles: [...grid.tiles, tile] };
  }
  return filled;
}
