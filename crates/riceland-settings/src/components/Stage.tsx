import type React from "react";
import { ArrowUpRight, LayoutGrid, Palette as PaletteIcon, Pin, PinOff, Plus, Shapes, SquareSplitHorizontal, Trash2 } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import type { Canvas, DockItem, MenuGrid, MenuTile, PresetInfo, RicelandConfig, WidgetId } from "../types";
import { alpha, hex8, mix, rgb6 } from "../lib/color";
import { useApps } from "../lib/apps";
import { BAR_REST, dockGeometry, liveItems, hasMenu, LIMITS } from "../lib/dock";
import { addTile, cellSize, COLS, crossOff, dropTile, fitting, GAP, PAD, resizeMenu, resizeTile, ROWS, span, WIDGETS, type Side } from "../lib/grid";
import { clamp, trackPointer, type Point } from "../lib/pointer";
import { ColorShelf } from "./ColorShelf";
import { ContextMenu, type MenuEntry, type OpenMenu } from "./ContextMenu";
import { DockArt, type Palette } from "./DockArt";
import { Glyph, GLYPHS } from "./Glyph";
import { Grip } from "./Grip";
import { PinShelf } from "./PinShelf";
import type { View } from "./Sidebar";
import { WIDGET_ICONS, WidgetArt } from "./WidgetArt";

type Look = RicelandConfig["appearance"];
type DockDrag = { item: DockItem; at: Point; docked: boolean; index: number };
type TileDrag = { grid: MenuGrid; tile: MenuTile; at: Point; grab: Point; inside: boolean };
type Anchor = { left: number; right: number; side: Side; cell: number };
type ShelfAt = { kind: "low" | "top" | "side"; tuck?: boolean; style: React.CSSProperties };

const SHELF = 172;
const MENU_GAP = 8;
const WAVE = [22, 36, 54, 70, 58, 86, 96, 74, 62, 82, 92, 68, 52, 76, 86, 66, 48, 34, 24];
const PARTS: [keyof Palette, keyof Look, string][] = [
  ["bg", "background_color", "Dock"],
  ["surface", "surface_color", "Tiles"],
  ["border", "border_color", "Lines"],
  ["accent", "accent_color", "Accent"],
  ["text", "text_color", "Icons and text"],
  ["hover", "hover_pill_color", "Active window"],
];
const SIDEBAR = 96;
const EMPTY: MenuGrid = { cols: 8, rows: 6, tiles: [] };
const EDGES: [Side, Side][] = [[0, -1], [0, 1], [-1, 0], [1, 0], [-1, -1], [1, -1], [-1, 1], [1, 1]];
const cursorFor = ([x, y]: [Side, Side]) => (x === 0 ? "ns" : y === 0 ? "ew" : x === y ? "nwse" : "nesw") + "-resize";
const place = (a: Side, b: Side) => ["start", "mid", "end"][a + 1] + "-" + ["start", "mid", "end"][b + 1];

function WinMark({ size = 13 }: { size?: number | string }) {
  return (
    <svg width={size} height={size} viewBox="0 0 14 14" fill="none" stroke="currentColor" strokeWidth={1.5} strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x={1.5} y={1.5} width={11} height={11} rx={2.5} />
      <path d="M4.5 9.2h5" />
    </svg>
  );
}

export function Stage({
  view,
  host,
  onHost,
  onView,
  config,
  presets,
  save,
  remember,
  run,
  canvas,
  sidebar,
  onClose,
}: {
  view: Exclude<View, "settings" | "json">;
  host: DockItem | undefined;
  onHost: (id: string | null) => void;
  onView: (view: View, id?: string | null) => void;
  config: RicelandConfig;
  presets: PresetInfo[];
  save: (next: RicelandConfig) => void;
  remember: () => void;
  run: (command: string, args?: Record<string, unknown>) => Promise<void>;
  canvas: Canvas;
  sidebar: (at: "left" | "right", tuck: boolean) => React.ReactNode;
  onClose: () => void;
}) {
  const stageRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: window.innerWidth, h: window.innerHeight });
  const [ctx, setCtx] = useState<OpenMenu | null>(null);
  const [framed, setFramed] = useState<{ id: string; at: number } | null>(null);
  const [sizing, setSizing] = useState(false);
  const [part, setPart] = useState<keyof Palette>("bg");
  const [shaping, setShaping] = useState(false);
  const [anchor, setAnchor] = useState<Anchor | null>(null);
  const [nudge, setNudge] = useState<Point>({ x: 0, y: 0 });
  const aroundWas = useRef<{ shelf: ShelfAt; sideAt: "left" | "right"; tuck: boolean } | null>(null);
  const { list: apps, icons } = useApps();
  const [drag, setDrag] = useState<DockDrag | null>(null);
  const [tileDrag, setTileDrag] = useState<TileDrag | null>(null);
  const [keycap, setKeycap] = useState<{ x: number; over: string | null } | null>(null);
  const [wavePull, setWavePull] = useState<Point | null>(null);
  const [big, setBig] = useState<string | null>(null);
  const bigTimer = useRef<number | undefined>(undefined);
  const wheelTimer = useRef<number | undefined>(undefined);
  const gripGrid = useRef<MenuGrid>(EMPTY);
  const reshaped = useRef<MenuGrid | null>(null);
  const begun = useRef(config);
  const latest = useRef(config);
  latest.current = config;

  useLayoutEffect(() => {
    const el = stageRef.current;
    if (!el) return;
    const measure = () => setSize({ w: el.clientWidth, h: el.clientHeight });
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  useEffect(() => setCtx(null), [view]);
  const closeCtx = useCallback(() => setCtx(null), []);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (ctx) setCtx(null);
      else if (view === "dock" && host) onHost(null);
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });
  useEffect(
    () => () => {
      window.clearTimeout(bigTimer.current);
      window.clearTimeout(wheelTimer.current);
    },
    []
  );

  const commit = (next: RicelandConfig) => {
    latest.current = next;
    save(next);
  };
  const setLayout = (patch: Partial<RicelandConfig["layout"]>) =>
    commit({ ...latest.current, layout: { ...latest.current.layout, ...patch } });
  const setLook = (patch: Partial<Look>) =>
    commit({ ...latest.current, appearance: { ...latest.current.appearance, ...patch } });
  const setStudio = (patch: Partial<RicelandConfig["studio"]>) =>
    commit({ ...latest.current, studio: { ...latest.current.studio, ...patch } });
  const show = (text: string) => {
    window.clearTimeout(bigTimer.current);
    setBig(text);
    bigTimer.current = window.setTimeout(() => setBig(null), 900);
  };

  const { layout, appearance: look } = config;
  const { studio, pinned_apps: pins } = config;
  const tail = (path: string) => (path.split("\\").pop() ?? "").toLowerCase().replace(/\.exe$/, "");
  const open = canvas.open.filter((path) => !pins.some((p) => tail(p.path) === tail(path)));
  const isBar = view === "bar";
  const isDock = view === "dock";
  const zoom = size.w / Math.max(1, canvas.width);
  const windows = canvas.windows ?? 2;
  const dockRoom = Math.max(200, size.w / zoom - 24);
  const room = {
    w: Math.max(320, size.w / zoom - 24),
    h: Math.max(280, size.h / zoom - Math.max(36, layout.height) - layout.margin_bottom - 20),
  };
  const hosted = !isBar && !isDock && hasMenu(host) && host ? (studio.menus[host.id] ?? EMPTY) : null;
  const tall = hosted ? (span(hosted.rows, cellSize(hosted, room)) + PAD * 2) * zoom : 0;
  const roomy = size.h - tall - (layout.height + layout.margin_bottom + MENU_GAP) * zoom >= SHELF + 28;
  const saved = view === "theme" && !roomy ? null : hosted;
  const grid = saved && tileDrag ? tileDrag.grid : saved;

  const palette: Palette = {
    bg: rgb6(look.background_color),
    surface: rgb6(look.surface_color),
    border: rgb6(look.border_color),
    accent: rgb6(look.accent_color),
    text: rgb6(look.text_color),
    muted: rgb6(look.muted_text_color),
    hover: rgb6(look.hover_pill_color),
  };
  const barColor = rgb6(look.bar_color ?? look.accent_color);
  const dockAlpha = clamp(look.dock_opacity ?? 0.94, 0, 1);
  const barAlpha = clamp(look.bar_opacity ?? 0.86, 0, 1);

  const resting = drag ? studio.items.filter((it) => it.id !== drag.item.id) : studio.items;
  const shown = drag?.docked
    ? [...resting.slice(0, drag.index), drag.item, ...resting.slice(drag.index)]
    : resting;
  const seen =
    !isDock && !isBar
      ? liveItems(shown, pins.length, windows, canvas.media ?? true, dockRoom)
      : shown.filter((it) => drag || it.type !== "windows" || windows > 0);
  const geo = dockGeometry(config, seen, windows, dockRoom);
  const limits = {
    cols: clamp(fitting(room.w), COLS[0], COLS[1]),
    rows: clamp(fitting(room.h), ROWS[0], ROWS[1]),
  };
  const cell = anchor?.cell ?? (grid ? cellSize(grid, room) : 1);
  const pitch = cell + GAP;

  const shell = isBar
    ? {
        w: clamp(layout.collapsed_width, 60, 320) * zoom,
        h: clamp(layout.collapsed_height, 4, 12) * zoom,
        lift: BAR_REST * zoom,
        r: 99,
      }
    : {
        w: geo.width * zoom,
        h: geo.height * zoom,
        lift: layout.margin_bottom * zoom,
        r: Math.min(layout.corner_radius, geo.height / 2) * zoom,
      };
  const gripW = Math.max(24, shell.w - 52);
  const left = (size.w - shell.w) / 2;
  const top = size.h - shell.lift - shell.h;
  const hostAt = geo.placed.find((p) => p.item.id === host?.id);
  const hostX = hostAt && layout.center_menus_on_icon ? left + (hostAt.x + hostAt.w / 2) * zoom : size.w / 2;
  const panel = grid && {
    w: (span(grid.cols, cell) + PAD * 2) * zoom,
    h: (span(grid.rows, cell) + PAD * 2) * zoom,
  };
  const edge = 8 * zoom;
  const within = (x: number, w: number) => clamp(x, edge, Math.max(edge, size.w - edge - w));
  const homeLeft = panel ? within(hostX - panel.w / 2, panel.w) : 0;
  const panelLeft = panel && anchor ? within(anchor.side < 0 ? anchor.right - panel.w : anchor.left, panel.w) : homeLeft;
  const panelTop = panel ? Math.max(edge, top - MENU_GAP * zoom - panel.h) : 0;

  const before = panel ? homeLeft : size.w;
  const after = panel ? size.w - homeLeft - panel.w : size.w;
  const sideAt = before < SIDEBAR && after >= SIDEBAR ? "right" : "left";
  const shelfAt = (): ShelfAt => {
    const wide = Math.min(1060, size.w - 210);
    const centred = { left: (size.w - wide) / 2, width: wide, height: SHELF };
    if (!panel) {
      const floor = isBar ? top - layout.hover_threshold * zoom - 44 : top - 62 * zoom;
      return { kind: "low", style: { ...centred, top: Math.max(12, floor - SHELF) } };
    }
    if (panelTop >= SHELF + 28) return { kind: "top", style: { ...centred, top: 14 } };
    const free = { left: before - (sideAt === "left" ? SIDEBAR : 0), right: after - (sideAt === "right" ? SIDEBAR : 0) };
    if (Math.max(free.left, free.right) < 268) return { kind: "top", tuck: true, style: { ...centred, top: 0 } };
    const box = { width: 244, height: Math.min(640, size.h - 48), top: 24 };
    const x = free.right >= free.left ? size.w - 256 - (sideAt === "right" ? SIDEBAR : 0) : homeLeft - 256;
    return { kind: "side", style: { ...box, left: x } };
  };
  const busy = shaping || anchor !== null || drag !== null || tileDrag !== null;
  const calm = { shelf: shelfAt(), sideAt, tuck: before < SIDEBAR && after < SIDEBAR } as const;
  const around = busy && aroundWas.current ? aroundWas.current : calm;
  aroundWas.current = around;
  const { shelf } = around;
  useEffect(() => setNudge({ x: 0, y: 0 }), [shelf.kind, shelf.tuck, view, host?.id]);

  const toField = (ev: { clientX: number; clientY: number }): Point => {
    const box = stageRef.current?.getBoundingClientRect();
    return { x: ev.clientX - (box?.left ?? 0), y: ev.clientY - (box?.top ?? 0) };
  };
  const begin = () => {
    remember();
    begun.current = latest.current;
  };
  const hold = () => {
    begin();
    setShaping(true);
  };
  const release = (cancelled = false) => {
    setShaping(false);
    setAnchor(null);
    if (cancelled) commit(begun.current);
  };
  const pin = (side: Side) => {
    if (panel) setAnchor({ left: panelLeft, right: panelLeft + panel.w, side, cell });
  };
  const shape = (apply: (v: number) => Partial<RicelandConfig["layout"]>) => (v: number) => {
    setLayout(apply(v));
  };

  const putItem = (item: DockItem, index: number | null) => {
    remember();
    const now = latest.current.studio;
    const others = now.items.filter((it) => it.id !== item.id);
    const items =
      index === null ? others : [...others.slice(0, index), item, ...others.slice(index)];
    setStudio({
      items,
      win_key: index === null && now.win_key === item.id ? null : now.win_key,
      menus:
        item.type === "icon" && !now.menus[item.id]
          ? { ...now.menus, [item.id]: EMPTY }
          : now.menus,
    });
  };
  const openItem = (item: DockItem) => {
    if (view === "theme") {
      setPart(({ divider: "border", media: "surface", windows: "hover" } as const)[item.type as "divider"] ?? "text");
    } else if (isDock) {
      const can = item.type === "icon" || item.type === "clock" || item.type === "pins";
      onHost(!can || item.id === host?.id ? null : item.id);
    } else if (hasMenu(item)) onHost(item.id);
  };
  const addItem = (item: DockItem) => {
    putItem(item, latest.current.studio.items.length);
    if (item.type === "icon" || item.type === "pins") onHost(item.id);
  };
  const dropItem = (item: DockItem) => {
    putItem(item, null);
    if (item.id === host?.id) onHost(null);
  };
  const setWinKey = (id: string) => {
    remember();
    setStudio({ win_key: studio.win_key === id ? null : id });
  };
  const openMenu = (e: React.MouseEvent, entries: MenuEntry[]) => {
    e.preventDefault();
    e.stopPropagation();
    if (!busy && entries.length > 0) setCtx({ ...toField(e), entries });
  };
  const itemMenu = (e: React.MouseEvent, item: DockItem) => {
    const id = (e.target as Element).closest<HTMLElement>("[data-pin]")?.dataset.pin;
    const pinned = pins.find((p) => p.id === id);
    const entries: MenuEntry[] = [];
    if (pinned) entries.push({ label: `Unpin ${pinned.name}`, icon: PinOff, run: () => unpin(pinned.id) });
    if (item.type === "pins") entries.push({ label: "Pin more", icon: Pin, run: () => onView("dock", item.id) });
    if (hasMenu(item) && view !== "menu") entries.push({ label: "Edit menu", icon: LayoutGrid, run: () => onView("menu", item.id) });
    if (item.type === "icon" && !(isDock && host?.id === item.id))
      entries.push({ label: "Change icon", icon: Shapes, run: () => onView("dock", item.id) });
    if (hasMenu(item))
      entries.push({ label: "Windows key", icon: WinMark as MenuEntry["icon"], on: studio.win_key === item.id, run: () => setWinKey(item.id) });
    entries.push({ label: item.type === "pins" ? "Remove all pinned apps" : "Remove", icon: Trash2, danger: true, run: () => dropItem(item) });
    openMenu(e, entries);
  };
  const shellMenu = (e: React.MouseEvent) =>
    openMenu(
      e,
      isBar
        ? [{ label: "Match theme", icon: PaletteIcon, on: look.bar_preset === "match", run: () => pickBar("match") }]
        : [
            { label: "Add icon", icon: Plus, run: () => {
              const item = newIcon();
              addItem(item);
              onView("dock", item.id);
            } },
            { label: "Add divider", icon: SquareSplitHorizontal, run: () => addItem(newDivider()) },
            ...(view === "theme" ? [] : [{ label: "Theme", icon: PaletteIcon, run: () => onView("theme") }]),
          ]
    );
  const pickBar = (presetId: string) => {
    remember();
    run("apply_bar_preset", { presetId });
  };
  const pinIt = (target: string, name: string) => run("pin_app", { target, name });
  const unpin = (id: string) => run("unpin_app", { id });
  const dragItem = (e: React.PointerEvent, item: DockItem, fresh: boolean, onClick: () => void) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    if (!isDock) {
      onClick();
      return;
    }
    const others = studio.items.filter((it) => it.id !== item.id);
    const bare = dockGeometry(config, others, windows, dockRoom);
    const originX = (size.w - bare.width * zoom) / 2;
    const resolve = (ev: PointerEvent): DockDrag => {
      const at = toField(ev);
      const dip = (at.x - originX) / zoom;
      return {
        item,
        at,
        docked: Math.abs(at.y - top - shell.h / 2) < shell.h / 2 + 34 && dip > -80 && dip < bare.width + 80,
        index: bare.placed.filter((p) => p.x + p.w / 2 < dip).length,
      };
    };
    trackPointer(
      e,
      (_dx, _dy, ev) => {
        setShaping(true);
        setDrag(resolve(ev));
      },
      (moved, ev) => {
        setDrag(null);
        release();
        if (ev.type === "pointercancel") return;
        if (!moved) {
          onClick();
          return;
        }
        const last = resolve(ev);
        if (last.docked) {
          putItem(item, last.index);
          if (fresh && (item.type === "icon" || item.type === "pins")) onHost(item.id);
        } else if (!fresh) dropItem(item);
      }
    );
  };

  const setGrid = (next: MenuGrid) => {
    if (!host) return;
    setStudio({ menus: { ...latest.current.studio.menus, [host.id]: next } });
  };
  const editTile = (next: MenuGrid) => {
    remember();
    setGrid(next);
  };
  const removeTile = (widget: WidgetId) => {
    if (saved) editTile({ ...saved, tiles: saved.tiles.filter((t) => t.widget !== widget) });
  };
  const cross = (id: WidgetId) => {
    if (saved) editTile(crossOff(saved, id, limits));
  };
  const nudgeTile = (t: MenuTile, [x, y]: readonly [number, number], stretching: boolean) => {
    if (!saved) return;
    if (stretching) {
      editTile(resizeTile(saved, t.widget, [1, 1], [x, y], limits));
      return;
    }
    const to = { ...t, x: Math.max(0, t.x + x), y: Math.max(0, t.y + y) };
    const ahead = (at: number, length: number, step: number) =>
      step > 0 ? at + length + 0.5 : step < 0 ? at - 0.5 : at + length / 2;
    editTile(dropTile(saved, to, { x: ahead(t.x, t.w, x), y: ahead(t.y, t.h, y) }, limits));
  };
  const dragTile = (e: React.PointerEvent, widget: WidgetId, onClick: () => void) => {
    if (e.button !== 0 || !saved || !panel) return;
    e.stopPropagation();
    const own = saved.tiles.find((t) => t.widget === widget);
    const base: MenuTile = own ?? {
      widget,
      x: 0,
      y: 0,
      w: Math.min(WIDGETS[widget].w, Math.max(WIDGETS[widget].min[0], saved.cols)),
      h: WIDGETS[widget].h,
    };
    const rest = saved.tiles.filter((t) => t.widget !== widget);
    const home = { left: panelLeft, top: panelTop, w: panel.w, h: panel.h };
    const startAt = toField(e);
    const inPanel = (at: Point) => ({ x: (at.x - home.left) / zoom - PAD, y: (at.y - home.top) / zoom - PAD });
    const from = inPanel(startAt);
    const grab = own
      ? { x: from.x - own.x * pitch, y: from.y - own.y * pitch }
      : { x: span(base.w, cell) / 2, y: span(base.h, cell) / 2 };
    let last: TileDrag | null = null;
    const resolve = (ev: PointerEvent): TileDrag => {
      const at = toField(ev);
      const inside =
        at.x > home.left - 36 && at.x < home.left + home.w + 36 && at.y > home.top - 36 && at.y < home.top + home.h + 36;
      if (!inside) return { grid: { ...saved, tiles: rest }, tile: base, at, grab, inside };
      const p = inPanel(at);
      const tile = {
        ...base,
        x: clamp(Math.round((p.x - grab.x) / pitch), 0, Math.max(0, saved.cols - base.w)),
        y: clamp(Math.round((p.y - grab.y) / pitch), 0, Math.max(saved.rows, limits.rows) - base.h),
      };
      const next = dropTile(saved, tile, { x: p.x / pitch, y: p.y / pitch }, limits);
      return { grid: next, tile, at, grab, inside };
    };
    trackPointer(
      e,
      (_dx, _dy, ev) => {
        if (!last) pin(1);
        last = resolve(ev);
        setTileDrag(last);
      },
      (moved, ev) => {
        setTileDrag(null);
        release();
        if (ev.type === "pointercancel") return;
        if (!moved) onClick();
        else if (last && (last.inside || own)) {
          remember();
          setGrid(last.grid);
        }
      }
    );
  };
  const stretchTile = (e: React.PointerEvent, widget: WidgetId, edges: [Side, Side]) => {
    if (e.button !== 0 || !saved) return;
    e.stopPropagation();
    begin();
    pin(edges[0]);
    trackPointer(
      e,
      (dx, dy) => {
        const by: [number, number] = [Math.round(dx / zoom / pitch), Math.round(dy / zoom / pitch)];
        setGrid(resizeTile(saved, widget, edges, by, limits));
      },
      (_moved, ev) => release(ev.type === "pointercancel"),
      2
    );
  };
  const mostCols = Math.max(limits.cols, saved?.cols ?? 0);
  const mostRows = Math.max(limits.rows, saved?.rows ?? 0);
  const shapeMenu = (cols: number, rows: number) => {
    reshaped.current = resizeMenu(gripGrid.current, cols, rows);
    setGrid(reshaped.current);
  };
  const holdMenu = (side: Side) => {
    if (saved && JSON.stringify(saved) !== JSON.stringify(reshaped.current)) gripGrid.current = saved;
    hold();
    pin(side);
  };
  const pullCorner = (e: React.PointerEvent, side: -1 | 1) => {
    if (e.button !== 0 || !saved) return;
    e.stopPropagation();
    holdMenu(side);
    trackPointer(
      e,
      (dx, dy) =>
        shapeMenu(
          clamp(Math.round(saved.cols + (dx * side) / zoom / pitch), COLS[0], mostCols),
          clamp(Math.round(saved.rows - dy / zoom / pitch), ROWS[0], mostRows)
        ),
      (_moved, ev) => release(ev.type === "pointercancel"),
      2
    );
  };
  const toggleWidget = (widget: WidgetId) => {
    if (!saved) return;
    const own = saved.tiles.find((t) => t.widget === widget);
    if (own) {
      removeTile(widget);
      return;
    }
    const next = addTile(saved, widget, limits);
    if (next) editTile(next);
    else show("Full");
  };

  const dragKeycap = (e: React.PointerEvent) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const spots = geo.placed.filter((p) => p.item.type === "icon" || p.item.type === "clock");
    let over: string | null = null;
    trackPointer(
      e,
      (_dx, _dy, ev) => {
        const { x } = toField(ev);
        const dip = (x - left) / zoom;
        over = spots.reduce<{ id: string; d: number } | null>((best, p) => {
          const d = Math.abs(p.x + p.w / 2 - dip);
          return !best || d < best.d ? { id: p.item.id, d } : best;
        }, null)?.id ?? null;
        setKeycap({ x, over });
      },
      (moved, ev) => {
        setKeycap(null);
        if (!moved || ev.type === "pointercancel" || !over) return;
        remember();
        setStudio({ win_key: over });
      }
    );
  };

  const setAlpha = (v: number) => {
    const next = Math.round(clamp(v, 0, 1) * 1000) / 1000;
    setLook(isBar ? { bar_opacity: next } : { dock_opacity: next });
    show(`${Math.round(next * 100)}%`);
  };
  const onWheel = (e: React.WheelEvent) => {
    if (wheelTimer.current === undefined) remember();
    window.clearTimeout(wheelTimer.current);
    wheelTimer.current = window.setTimeout(() => (wheelTimer.current = undefined), 400);
    const now = latest.current.appearance;
    setAlpha((isBar ? now.bar_opacity : now.dock_opacity) - clamp(e.deltaY, -100, 100) * 0.0004);
  };

  const accentWave = mix(palette.accent, palette.text, 0.22);
  const waves = (count: number, color = accentWave) =>
    Array.from({ length: count }, (_, i) => (
      <i
        key={i}
        style={{
          height: `${WAVE[Math.round((i / Math.max(1, count - 1)) * (WAVE.length - 1))]}%`,
          background: color,
          animationDelay: `${-((i * 37) % 90) / 40}s`,
        }}
      />
    ));
  const waveInset = Math.max(5, layout.corner_radius * 0.75) * zoom;
  const winAt = geo.placed.find((p) => p.item.id === (keycap?.over ?? studio.win_key));
  const spots = geo.placed.flatMap(({ item, x, w }) => {
    const run = item.type === "windows" ? geo.windows : item.type === "pins" ? pins.length : 0;
    return Array.from({ length: run }, (_, at) => ({ id: item.id, at, mid: x + at * (geo.slot + geo.spacing) + geo.slot / 2, box: geo.icon })).concat(
      item.type === "icon" ? [{ id: item.id, at: 0, mid: x + w / 2, box: geo.icon }] : []
    );
  });
  const widthAt = (from: RicelandConfig, spread: number) =>
    dockGeometry({ ...from, layout: { ...from.layout, spread } }, seen, windows, dockRoom).width;
  const spreadFor = (width: number) => {
    const from = begun.current;
    if (Math.abs(widthAt(from, 0) - width) < 0.6) return 0;
    let [low, high]: number[] = [...LIMITS.spread];
    for (let i = 0; i < 14; i++) {
      const mid = (low + high) / 2;
      if (widthAt(from, mid) < width) low = mid;
      else high = mid;
    }
    return Math.round(high * 10) / 10;
  };
  const main =
    spots.find((s) => s.id === framed?.id && s.at === framed.at) ?? spots.find((s) => geo.placed.some((p) => p.item.id === s.id && p.item.type !== "icon")) ?? spots[0];
  const frameApp = (e: React.PointerEvent, item: DockItem) => {
    const dip = (toField(e).x - left) / zoom;
    const own = spots.filter((s) => s.id === item.id);
    if (e.buttons || own.length === 0) return;
    const near = own.reduce((a, b) => (Math.abs(b.mid - dip) < Math.abs(a.mid - dip) ? b : a));
    if (near.id !== framed?.id || near.at !== framed.at) setFramed({ id: near.id, at: near.at });
  };
  const zone = layout.hover_threshold * zoom;
  const active = PARTS.find(([key]) => key === part) ?? PARTS[0];
  const singles: DockItem[] = [
    { id: "clock", type: "clock" },
    { id: "media", type: "media" },
    { id: "pins", type: "pins" },
    { id: "windows", type: "windows" },
  ];
  const names = { clock: "Clock", media: "Music", pins: "Pinned apps", windows: "Open apps", divider: "Divider", icon: "Icon" };
  const itemName = (it: DockItem) =>
    it.type === "icon" ? `${it.glyph} icon` : names[it.type];
  const shelfGeo = dockGeometry({ ...config, layout: { ...layout, height: 46, icon_size: 24 } }, []);
  const newIcon = (): DockItem => ({
    id: `icon-${Date.now().toString(36)}`,
    type: "icon",
    glyph: "star",
  });
  const newDivider = (): DockItem => ({ id: `divider-${Date.now().toString(36)}`, type: "divider" });
  const setGlyph = (glyph: string) => {
    remember();
    setStudio({
      items: latest.current.studio.items.map((it) => (it.id === host?.id && it.type === "icon" ? { ...it, glyph } : it)),
    });
  };
  const hideWaves = () => {
    remember();
    setLayout({ show_visualizer: false });
  };

  return (
    <div
      ref={stageRef}
      className={`stage ${shaping && !drag ? "shaping" : ""} ${anchor ? "pinning" : ""} ${drag || tileDrag ? "holding" : ""}`}
    >
      {sidebar(around.sideAt, around.tuck)}
      <div className="field">
        <div
          className="field-hit"
          onClick={() => {
            if (isDock) onHost(null);
          }}
        />
        {big && (
          <output
            className={panel ? "big big-side" : "big"}
            style={panel ? (panelLeft + panel.w / 2 > size.w / 2 ? { left: 28 } : { right: 28 }) : undefined}
          >
            {big}
          </output>
        )}

        {isBar && (
          <>
            <div
              className="zone"
              style={{ left: left - zone, width: shell.w + zone * 2, height: shell.lift + shell.h + zone, background: alpha(barColor, 0.16) }}
            />
            <Grip
              label="Hover area"
              shape="y"
              value={layout.hover_threshold}
              limits={LIMITS.zone}
              initial={18}
              cursor="ns-resize"
              style={{ left: left - zone, width: shell.w + zone * 2, top: top - zone - 6, height: 12 }}
              read={(_dx, dy) => -dy / zoom}
              onStart={hold}
              onStop={release}
              onChange={shape((v) => ({ hover_threshold: v }))}
            />
          </>
        )}

        {layout.show_visualizer && !isBar && !panel && (
          <div
            className="waves morph"
            data-solid={layout.waves_match_dock}
            title="Audio waves"
            onContextMenu={(e) => openMenu(e, [{ label: "Remove", icon: Trash2, danger: true, run: hideWaves }])}
            style={{
              left: left + waveInset,
              width: Math.max(16, shell.w - waveInset * 2),
              top: top - 28 * zoom,
              height: 26 * zoom,
              translate: wavePull ? `${wavePull.x}px ${wavePull.y}px` : undefined,
              opacity: wavePull && Math.hypot(wavePull.x, wavePull.y) > 90 ? 0.35 : undefined,
            }}
            onPointerDown={(e) => {
              if (e.button !== 0 || !isDock) return;
              let far = false;
              trackPointer(
                e,
                (x, y) => {
                  far = Math.hypot(x, y) > 90;
                  setWavePull({ x, y });
                },
                () => {
                  setWavePull(null);
                  if (far) hideWaves();
                }
              );
            }}
          >
            {waves(clamp(Math.round(shell.w / (5.5 * zoom)), 10, 160), layout.waves_match_dock ? palette.bg : undefined)}
          </div>
        )}

        {grid && panel && host && (
          <div
            key={host.id}
            className="panel"
            role="group"
            aria-label="Menu"
            data-still={view === "theme"}
            onPointerDown={() => view === "theme" && setPart("bg")}
            style={{
              left: panelLeft,
              top: panelTop,
              width: panel.w,
              height: panel.h,
              borderRadius: 11 * zoom,
              background: alpha(palette.bg, Math.max(0.6, dockAlpha)),
              boxShadow: view === "theme" ? `inset 0 0 0 1px ${alpha(palette.border, dockAlpha)}` : undefined,
              transformOrigin: `${hostX - panelLeft}px 100%`,
            }}
          >
            <div className="cells" style={{ width: span(grid.cols, cell), height: span(grid.rows, cell), left: PAD * zoom, top: PAD * zoom, scale: String(zoom) }}>
              <i
                className="grid-lines"
                style={{
                  color: alpha(palette.text, busy ? 0.13 : 0.05),
                  backgroundSize: `${pitch}px ${pitch}px`,
                  ["--cell" as string]: `${cell}px`,
                }}
              />
              {grid.tiles.map((t) => {
                const held = tileDrag?.tile.widget === t.widget;
                const pos = held && tileDrag
                  ? {
                      left: (tileDrag.at.x - panelLeft) / zoom - PAD - tileDrag.grab.x,
                      top: (tileDrag.at.y - panelTop) / zoom - PAD - tileDrag.grab.y,
                    }
                  : { left: t.x * pitch, top: t.y * pitch };
                const shape = held && tileDrag ? tileDrag.tile : t;
                const box = { width: span(shape.w, cell), height: span(shape.h, cell) };
                return (
                  <div key={t.widget} className="tile-wrap">
                    {held && (
                      <i
                        className="landing"
                        style={{ left: t.x * pitch, top: t.y * pitch, width: span(t.w, cell), height: span(t.h, cell), borderColor: palette.accent }}
                      />
                    )}
                    <div
                      role="button"
                      tabIndex={0}
                      aria-label={WIDGETS[t.widget].name}
                      title={WIDGETS[t.widget].name}
                      className={`tile ${held ? "tile-held" : ""}`}
                      style={{ ...pos, ...box }}
                      onPointerDown={(e) => {
                        if (view !== "theme") return dragTile(e, t.widget, () => {});
                        e.stopPropagation();
                        setPart("surface");
                      }}
                      onContextMenu={(e) =>
                        openMenu(e, [
                          ...(t.off ?? []).map((id) => ({ label: `Add ${WIDGETS[id].name}`, icon: WIDGET_ICONS[id], run: () => cross(id) })),
                          { label: "Remove", icon: Trash2, danger: true, run: () => removeTile(t.widget) },
                        ])
                      }
                      onKeyDown={(e) => {
                        if (view === "theme" || e.target !== e.currentTarget) return;
                        const step = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[e.key];
                        if (e.key === "Delete" || e.key === "Backspace") removeTile(t.widget);
                        if (!step) return;
                        e.preventDefault();
                        nudgeTile(t, [step[0], step[1]], e.shiftKey);
                      }}
                    >
                      <WidgetArt widget={t.widget} off={t.off} onCross={view === "menu" && !busy ? cross : undefined} w={box.width} h={box.height} palette={palette} tray={canvas.tray} pins={config.start_menu.pinned_apps} />
                      {!held && view !== "theme" &&
                        EDGES.map((edges) => (
                          <span
                            key={place(...edges)}
                            className={`pull pull-${place(...edges)}`}
                            style={{ cursor: cursorFor(edges) }}
                            aria-hidden="true"
                            onPointerDown={(e) => stretchTile(e, t.widget, edges)}
                          />
                        ))}
                    </div>
                  </div>
                );
              })}
            </div>
            {view === "menu" && <Grip
              label="Menu height"
              shape="y"
              value={grid.rows}
              limits={[ROWS[0], mostRows]}
              cursor="ns-resize"
              style={{ left: 20, right: 20, top: -7, height: 14 }}
              read={(_dx, dy) => -dy / zoom / pitch}
              onStart={() => holdMenu(0)}
              onStop={release}
              onChange={(rows) => shapeMenu(saved?.cols ?? 0, rows)}
            />}
            {view === "menu" && ([-1, 1] as const).map((side) => (
              <Grip
                key={side}
                label="Menu width"
                shape="x"
                value={grid.cols}
                limits={[COLS[0], mostCols]}
                cursor="ew-resize"
                style={{ top: 20, bottom: 20, width: 14, [side < 0 ? "left" : "right"]: -7 }}
                read={(dx) => (dx * side) / zoom / pitch}
                onStart={() => holdMenu(side)}
                onStop={release}
                onChange={(cols) => shapeMenu(cols, saved?.rows ?? 0)}
              />
            ))}
            {view === "menu" && ([-1, 1] as const).map((side) => (
              <span
                key={side}
                className="panel-corner"
                data-side={side}
                style={{ cursor: side < 0 ? "nwse-resize" : "nesw-resize" }}
                aria-hidden="true"
                onPointerDown={(e) => pullCorner(e, side)}
              />
            ))}
          </div>
        )}

        <div
          className="shell morph"
          role="button"
          tabIndex={0}
          aria-label={isBar ? "Bar" : "Dock colours"}
          onContextMenu={shellMenu}
          onWheel={onWheel}
          onClick={() => (isDock ? onView("theme") : setPart("bg"))}
          onKeyDown={(e) => {
            if (e.target === e.currentTarget && e.key === "Enter" && isDock) onView("theme");
          }}
          style={{
            left,
            top,
            width: shell.w,
            height: shell.h,
            borderRadius: shell.r,
            background: isBar ? alpha(barColor, barAlpha) : alpha(palette.bg, dockAlpha),
            boxShadow: isBar ? "none" : `inset 0 0 0 1px ${alpha(palette.border, dockAlpha)}`,
          }}
        >
          <div
            className="dock-in"
            style={{
              width: geo.width,
              height: geo.height,
              scale: String(isBar ? 0.6 : zoom),
              opacity: isBar ? 0 : 1,
              visibility: isBar ? "hidden" : "visible",
              transitionDelay: isBar ? "0ms" : "180ms",
            }}
          >
            {geo.placed.map(({ item, x, w }) => (
              <div
                key={item.id}
                role="button"
                tabIndex={0}
                aria-label={itemName(item)}
                className={`item ${drag?.item.id === item.id ? "item-gap" : ""}`}
                data-on={host?.id === item.id && view !== "theme"}
                data-dim={view === "menu" && !hasMenu(item)}
                onContextMenu={(e) => itemMenu(e, item)}
                onPointerMove={isDock ? (e) => frameApp(e, item) : undefined}
                style={{ left: x, width: w, height: geo.height }}
                onClick={(e) => e.stopPropagation()}
                onPointerDown={(e) => dragItem(e, item, false, () => openItem(item))}
                onKeyDown={(e) => {
                  const i = studio.items.findIndex((it) => it.id === item.id);
                  if (e.key === "Enter") openItem(item);
                  else if (!isDock) return;
                  else if (e.key === "Delete" || e.key === "Backspace") dropItem(item);
                  else if (e.key === "ArrowLeft" && i > 0) putItem(item, i - 1);
                  else if (e.key === "ArrowRight" && i < studio.items.length - 1) putItem(item, i + 1);
                }}
              >
                {host?.id === item.id && view !== "theme" && <i className="item-on" style={{ background: palette.hover, top: geo.pad, bottom: geo.pad, borderRadius: geo.radius }} />}
                <DockArt item={item} geo={geo} palette={palette} pins={pins} open={open} />
              </div>
            ))}
          </div>
        </div>

        {view === "dock" && !panel && winAt && !drag && (
          <button
            className={`keycap ${keycap ? "keycap-held" : ""}`}
            title="Windows key"
            aria-label="Windows key opens this"
            onPointerDown={dragKeycap}
            style={{ left: keycap?.x ?? left + (winAt.x + winAt.w / 2) * zoom, top: top - (keycap ? 36 : 21) }}
          >
            <WinMark size={11} />
          </button>
        )}
        {keycap && winAt && (
          <i
            className="keycap-target"
            style={{ left: left + (winAt.x - 3) * zoom, width: (winAt.w + 6) * zoom, top: top + 4 * zoom, height: shell.h - 8 * zoom }}
          />
        )}

        {isBar && (
          <>
            <Grip
              label="Bar thickness"
              shape="y"
              value={layout.collapsed_height}
              limits={LIMITS.barHeight}
              initial={5}
              cursor="ns-resize"
              style={{ left: left + 14, width: shell.w - 28, top: top - 6, height: 7 }}
              read={(_dx, dy) => -dy / zoom}
              onStart={hold}
              onStop={release}
              onChange={shape((v) => ({ collapsed_height: v }))}
            />
            {([-1, 1] as const).map((side) => (
              <Grip
                key={side}
                label="Bar width"
                shape="x"
                value={layout.collapsed_width}
                limits={LIMITS.barWidth}
                initial={140}
                cursor="ew-resize"
                style={{ left: (side < 0 ? left - 12 : left + shell.w) - 1, top: top + shell.h / 2 - 13, width: 14, height: 26 }}
                read={(dx) => (dx * side * 2) / zoom}
                onStart={hold}
                onStop={release}
                onChange={shape((v) => ({ collapsed_width: v }))}
              />
            ))}
          </>
        )}
        {view === "dock" && !panel && !drag && (
          <>
            <Grip
              label="Dock height"
              shape="y"
              value={layout.height}
              limits={LIMITS.height}
              initial={46}
              cursor="ns-resize"
              style={{ left: left + (shell.w - gripW) / 2, width: gripW, top: top - 6, height: 11 }}
              read={(_dx, dy) => -dy / zoom}
              onStart={hold}
              onStop={release}
              onChange={shape((v) => ({ height: v }))}
            />
            <Grip
              label="Gap below"
              shape="y"
              value={layout.margin_bottom}
              limits={LIMITS.lift}
              initial={8}
              cursor="ns-resize"
              style={{ left: left + (shell.w - gripW) / 2, width: gripW, top: top + shell.h - 5, height: 12 }}
              read={(_dx, dy) => -dy / zoom}
              onStart={hold}
              onStop={release}
              onChange={shape((v) => ({ margin_bottom: v }))}
            />
            {([-1, 1] as const).map((side) => (
              <Grip
                key={`width-${side}`}
                label="Dock width"
                shape="x"
                value={Math.round(geo.width)}
                limits={[Math.ceil(widthAt(config, LIMITS.spread[0])), Math.floor(widthAt(config, LIMITS.spread[1]))]}
                initial={Math.round(widthAt(config, 0))}
                cursor="ew-resize"
                style={{ left: (side < 0 ? left - 13 : left + shell.w) - 1, top: top + shell.h / 2 - 11, width: 15, height: 26 }}
                read={(dx) => (dx * side * 2) / zoom}
                onStart={hold}
                onStop={release}
                onChange={shape((v) => ({ spread: spreadFor(v) }))}
              />
            ))}
            {([-1, 1] as const).map((side) => (
              <Grip
                key={side}
                label="Corners"
                shape={side < 0 ? "corner-left" : "corner-right"}
                value={layout.corner_radius}
                limits={LIMITS.radius}
                initial={10}
                cursor={side < 0 ? "nwse-resize" : "nesw-resize"}
                style={{ left: side < 0 ? left - 9 : left + shell.w - 13, top: top - 9, width: 22, height: 22 }}
                read={(dx, dy) => (dy - dx * side) / 2 / zoom}
                onStart={hold}
                onStop={release}
                onChange={shape((v) => ({ corner_radius: v }))}
              />
            ))}
            {main &&
              (sizing ? spots : [main]).map((s) => (
                <i
                  key={`${s.id}-${s.at}`}
                  className="frame"
                  style={{
                    left: left + (s.mid - s.box / 2) * zoom - 3,
                    top: top + ((geo.height - s.box) / 2) * zoom - 3,
                    width: s.box * zoom + 6,
                    height: s.box * zoom + 6,
                  }}
                />
              ))}
            {main && (
              <Grip
                label="Icon size"
                shape="dot"
                value={layout.icon_size}
                limits={LIMITS.icon}
                initial={26}
                cursor="nwse-resize"
                style={{
                  left: left + (main.mid + main.box / 2) * zoom - 8,
                  top: top + ((geo.height + main.box) / 2) * zoom - 8,
                  width: 20,
                  height: 20,
                }}
                read={(dx, dy) => (dx + dy) / zoom}
                onStart={() => {
                  hold();
                  setSizing(true);
                }}
                onStop={(cancelled) => {
                  release(cancelled);
                  setSizing(false);
                }}
                onChange={shape((v) => ({
                  icon_size: v,
                  height: Math.max(begun.current.layout.height, v + 10),
                }))}
              />
            )}
          </>
        )}
      </div>

      <div
        className={`shelf shelf-${shelf.kind}`}
        data-tuck={shelf.tuck}
        style={{ ...shelf.style, translate: shelf.tuck ? undefined : `${nudge.x}px ${nudge.y}px` }}
      >
        <span
          className="shelf-grip"
          aria-hidden="true"
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            const from = nudge;
            trackPointer(e, (x, y) => setNudge({ x: from.x + x, y: from.y + y }), () => {});
          }}
        />
        {isBar && (
          <ColorShelf
            color={barColor}
            opacity={barAlpha}
            presets={presets}
            preset={look.bar_preset}
            face={(p) => ({ base: alpha(rgb6(p.accent), 0.16), mark: rgb6(p.accent) })}
            onStart={remember}
            onColor={(hex) => setLook({ bar_preset: "custom", bar_color: hex8(hex) })}
            onOpacity={setAlpha}
            onPreset={pickBar}
          />
        )}
        {view === "theme" && (
          <ColorShelf
            parts={PARTS.map(([key, , label]) => ({ key, label, color: palette[key] }))}
            part={part}
            onPart={(key) => setPart(key as keyof Palette)}
            color={palette[active[0]]}
            opacity={part === "bg" ? dockAlpha : null}
            presets={presets}
            preset={look.preset}
            face={(p) => ({ base: rgb6(p.background), mark: rgb6(p.accent) })}
            onStart={remember}
            onColor={(hex) => setLook({ preset: "custom", [active[1]]: hex8(hex) })}
            onOpacity={setAlpha}
            onPreset={(presetId) => {
              remember();
              run("apply_preset", { presetId });
            }}
          />
        )}
        {isDock && !host && (
          <div className="pieces">
            <button
              className="piece"
              onPointerDown={(e) => {
                const item = newIcon();
                dragItem(e, item, true, () => addItem(item));
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") addItem(newIcon());
              }}
            >
              <span className="piece-new">+</span>
              Icon
            </button>
            {singles.map((item) => {
              const on = studio.items.some((it) => it.id === item.id);
              const flip = () => (on ? dropItem(item) : addItem(item));
              return (
                <button
                  key={item.id}
                  className="piece"
                  aria-pressed={on}
                  onPointerDown={(e) => dragItem(e, item, true, flip)}
                  onClick={(e) => e.detail === 0 && flip()}
                >
                  <span className="piece-art">
                    <DockArt item={item} geo={shelfGeo} palette={palette} pins={pins.slice(0, 3)} open={open} />
                  </span>
                  {names[item.type]}
                </button>
              );
            })}
            <button
              className="piece"
              aria-pressed={layout.show_visualizer}
              onClick={() => {
                remember();
                setLayout({ show_visualizer: !layout.show_visualizer });
              }}
            >
              <span className="piece-art">
                <span className="waves" style={{ width: 64, height: 26, position: "relative" }}>{waves(12)}</span>
              </span>
              Audio waves
            </button>
            <button
              className="piece"
              onPointerDown={(e) => {
                const item = newDivider();
                dragItem(e, item, true, () => addItem(item));
              }}
              onKeyDown={(e) => e.key === "Enter" && addItem(newDivider())}
            >
              <span className="piece-art">
                <i style={{ width: 2, height: 26, background: palette.text, opacity: 0.6 }} />
              </span>
              Divider
            </button>
          </div>
        )}
        {isDock && host?.type === "pins" && (
          <PinShelf apps={apps} icons={icons} pins={pins} onPin={pinIt} onUnpin={unpin} />
        )}
        {isDock && host && hasMenu(host) && (
          <>
            <div className="who">
              <span className={`who-icon ${host.type === "clock" ? "who-clock" : ""}`}>
                {host.type === "icon" ? <Glyph name={host.glyph} size={34} /> : "1:42"}
              </span>
              <div>
                <button className="winkey" aria-pressed={studio.win_key === host.id} onClick={() => setWinKey(host.id)}>
                  <WinMark /> Windows key
                </button>
                <button className="winkey" onClick={() => onView("menu", host.id)}>
                  Edit menu <ArrowUpRight size={16} />
                </button>
              </div>
            </div>
            {host.type === "icon" && (
              <div className="glyphs" role="group" aria-label="Icons">
                {Object.keys(GLYPHS).map((name) => (
                  <button key={name} aria-label={name} aria-pressed={host.glyph === name} onClick={() => setGlyph(name)}>
                    <Glyph name={name} size={21} />
                  </button>
                ))}
              </div>
            )}
          </>
        )}
        {view === "menu" && host && (
          <>
            <div className="hosts" role="group" aria-label="Menu to edit">
              {studio.items.filter(hasMenu).map((it) => (
                <button
                  key={it.id}
                  aria-label={itemName(it)}
                  title={itemName(it)}
                  aria-pressed={it.id === host.id}
                  onClick={() => onHost(it.id)}
                  onContextMenu={(e) => itemMenu(e, it)}
                >
                  {it.type === "icon" ? <Glyph name={it.glyph} size={24} /> : <b>1:42</b>}
                </button>
              ))}
            </div>
            <div className="widgets" role="group" aria-label="Tiles">
              {(Object.keys(WIDGETS) as WidgetId[]).map((id) => {
                const Icon = WIDGET_ICONS[id];
                return (
                  <button
                    key={id}
                    title={WIDGETS[id].name}
                    aria-pressed={saved?.tiles.some((t) => t.widget === id) ?? false}
                    onPointerDown={(e) => dragTile(e, id, () => toggleWidget(id))}
                    onKeyDown={(e) => e.key === "Enter" && toggleWidget(id)}
                  >
                    <Icon size={19} />
                    {WIDGETS[id].name}
                  </button>
                );
              })}
            </div>
          </>
        )}
      </div>

      {drag && (
        <div className="held" data-off={!drag.docked} style={{ left: drag.at.x, top: drag.at.y, scale: String(zoom), background: palette.bg }}>
          <DockArt item={drag.item} geo={geo} palette={palette} pins={pins} open={open} />
        </div>
      )}
      {tileDrag && !(tileDrag.inside && tileDrag.grid.tiles.some((t) => t.widget === tileDrag.tile.widget)) && (
        <div
          className="held held-tile"
          data-off
          style={{ left: tileDrag.at.x, top: tileDrag.at.y, width: span(tileDrag.tile.w, cell), height: span(tileDrag.tile.h, cell), scale: String(zoom) }}
        >
          <WidgetArt widget={tileDrag.tile.widget} off={tileDrag.tile.off} w={span(tileDrag.tile.w, cell)} h={span(tileDrag.tile.h, cell)} palette={palette} tray={canvas.tray} pins={config.start_menu.pinned_apps} />
        </div>
      )}
      {ctx && <ContextMenu menu={ctx} onClose={closeCtx} />}
    </div>
  );
}
