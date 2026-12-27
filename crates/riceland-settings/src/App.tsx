import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AppWindow,
  AudioLines,
  Bell,
  Calendar,
  Check,
  ChevronUp,
  Clock,
  Code2,
  FolderOpen,
  GripVertical,
  Layers,
  LayoutGrid,
  Monitor,
  Music,
  Palette,
  Pin,
  Play,
  Plus,
  RefreshCw,
  RotateCcw,
  Settings2,
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import type {
  BackdropStyle,
  DockModule,
  MonitorSummary,
  PanelBlock,
  PanelLayoutMode,
  RicelandConfig,
  SystemSnapshot,
  UpdateCheckResult,
  WindowFilterMode,
} from "./types";

type TopView = "studio" | "json";
type StudioSection = "style" | "control_center" | "pinned" | "displays" | "behavior";
type StageMode = "hover" | "expanded" | "pill";

type DragPayload =
  | { kind: "bar_mod"; id: DockModule; label: string }
  | { kind: "add_viz"; label: string }
  | { kind: "block"; id: PanelBlock; label: string }
  | { kind: "tile"; id: string; label: string }
  | { kind: "pin"; id: string; label: string };

type ActiveDrag = {
  payload: DragPayload;
  startX: number;
  startY: number;
  x: number;
  y: number;
  moved: boolean;
};

const ALL_BAR_MODULES: DockModule[] = [
  "start",
  "media",
  "pinned_apps",
  "open_apps",
  "usage",
  "tray",
  "clock",
];

const BAR_MODULE_META: Record<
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

const BLOCK_META: Record<PanelBlock, { title: string; sub: string }> = {
  controls: { title: "Controls", sub: "Volume, audio output, quick toggles" },
  notifications: { title: "Notifications", sub: "Live alerts, DND & clear all" },
  calendar: { title: "Calendar", sub: "Month grid & quick navigation" },
};

const ALL_BLOCKS: PanelBlock[] = ["controls", "notifications", "calendar"];

const BUILTIN_TILES: { id: string; label: string; desc: string }[] = [
  { id: "wifi", label: "Wi-Fi", desc: "Live status & native radio toggle" },
  { id: "bluetooth", label: "Bluetooth", desc: "Live status & async toggle" },
  { id: "night_light", label: "Night Light", desc: "Toggle warm color filter" },
  { id: "focus", label: "Focus / DND", desc: "Silence notification toasts" },
  { id: "airplane", label: "Airplane Mode", desc: "Wireless radio settings" },
  { id: "power_saver", label: "Energy Saver", desc: "Power & battery settings" },
  { id: "snip", label: "Screen Snip", desc: "Launch Windows Snipping Tool" },
  { id: "project", label: "Project", desc: "Multi-display projection picker" },
  { id: "nearby_share", label: "Nearby Share", desc: "Share with nearby devices" },
  { id: "accessibility", label: "Accessibility", desc: "Windows accessibility options" },
];

const FILTER_OPTIONS: { id: WindowFilterMode | "auto"; title: string; desc: string }[] = [
  {
    id: "auto",
    title: "Follow Windows",
    desc: "Mirrors your native Windows taskbar setting",
  },
  {
    id: "all_displays",
    title: "All Displays",
    desc: "Every monitor shows all open windows",
  },
  {
    id: "primary_all_secondary_local",
    title: "Primary All + Local",
    desc: "Main screen shows all, others show local",
  },
  {
    id: "per_display",
    title: "Per Display",
    desc: "Each screen only lists its own windows",
  },
];

const SAMPLE_WAVE_HEIGHTS = [
  24, 38, 56, 72, 60, 88, 96, 74, 62, 82, 92, 68, 52, 76, 86, 66, 48, 36, 26,
];

function toRgb6(hex: string): string {
  const clean = hex.replace("#", "");
  return "#" + (clean.length >= 6 ? clean.slice(0, 6) : "141519");
}

function toHex8(rgb6: string): string {
  return "#" + rgb6.replace("#", "").slice(0, 6).toUpperCase() + "FF";
}

function hexWithAlpha(hex: string, alpha: number): string {
  const c = toRgb6(hex).replace("#", "");
  const r = parseInt(c.slice(0, 2), 16) || 20;
  const g = parseInt(c.slice(2, 4), 16) || 21;
  const b = parseInt(c.slice(4, 6), 16) || 25;
  return `rgba(${r}, ${g}, ${b}, ${Math.max(0, Math.min(1, alpha))})`;
}

function moduleGroup(m: DockModule): number {
  if (m === "start" || m === "media") return 0;
  if (m === "pinned_apps") return 1;
  if (m === "open_apps") return 2;
  return 3;
}

function normalizedOrder(raw: DockModule[] | undefined): DockModule[] {
  const out: DockModule[] = [];
  for (const m of raw ?? []) {
    if (ALL_BAR_MODULES.includes(m) && !out.includes(m)) out.push(m);
  }
  for (const m of ALL_BAR_MODULES) {
    if (!out.includes(m)) out.push(m);
  }
  return out;
}

export default function App() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [config, setConfig] = useState<RicelandConfig | null>(null);
  const [topView, setTopView] = useState<TopView>("studio");
  const [section, setSection] = useState<StudioSection>("style");
  const [stageMode, setStageMode] = useState<StageMode>("expanded");
  const [stageHovered, setStageHovered] = useState(false);
  const [previewVol, setPreviewVol] = useState(64);
  const [previewVolVisible, setPreviewVolVisible] = useState(false);
  const volTimerRef = useRef<number | null>(null);
  const [selectedMod, setSelectedMod] = useState<DockModule | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  const [jsonText, setJsonText] = useState("");
  const [jsonErr, setJsonErr] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [restartState, setRestartState] = useState<"idle" | "restarting" | "done">("idle");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateState, setUpdateState] = useState<"idle" | "checking" | "installing" | "error">(
    "idle"
  );
  const [updateMsg, setUpdateMsg] = useState<string | null>(null);

  const [newName, setNewName] = useState("");
  const [newPath, setNewPath] = useState("");
  const [newArgs, setNewArgs] = useState("");

  const [customLabel, setCustomLabel] = useState("");
  const [customCmd, setCustomCmd] = useState("");
  const [customArgs, setCustomArgs] = useState("");

  const [activeDrag, setActiveDrag] = useState<ActiveDrag | null>(null);
  const [dragOverZone, setDragOverZone] = useState<string | null>(null);
  const activeDragRef = useRef<ActiveDrag | null>(null);
  const suppressClickRef = useRef(false);
  const dropHandlersRef = useRef<{
    moveBarMod: (fromMod: DockModule, toMod?: DockModule) => void;
    enableViz: () => void;
    dropBlock: (block: PanelBlock, side: "left" | "right", before?: PanelBlock) => void;
    reorderTile: (fromId: string, toId: string) => void;
    reorderPin: (fromId: string, toId: string) => void;
  } | null>(null);

  const startDrag = (e: React.PointerEvent, payload: DragPayload) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest("[data-no-drag]")) return;
    const next: ActiveDrag = {
      payload,
      startX: e.clientX,
      startY: e.clientY,
      x: e.clientX,
      y: e.clientY,
      moved: false,
    };
    activeDragRef.current = next;
    setActiveDrag(next);
  };

  useEffect(() => {
    const resolveZone = (kind: DragPayload["kind"], x: number, y: number): string | null => {
      const el = document.elementFromPoint(x, y) as HTMLElement | null;
      if (!el) return null;
      if (kind === "bar_mod") {
        const mod = el.closest("[data-drop-mod]") as HTMLElement | null;
        if (mod?.dataset.dropMod) return `mod-${mod.dataset.dropMod}`;
        const stage = el.closest("[data-drop-stage]") as HTMLElement | null;
        if (stage) return "stage-bar";
        return null;
      }
      if (kind === "add_viz") {
        const stage = el.closest("[data-drop-stage]") as HTMLElement | null;
        if (stage) return "stage-bar";
        return null;
      }
      if (kind === "block") {
        const card = el.closest("[data-drop-card]") as HTMLElement | null;
        if (card?.dataset.dropCard) return `card-${card.dataset.dropCard}`;
        const col = el.closest("[data-drop-col]") as HTMLElement | null;
        if (col?.dataset.dropCol) return `col-${col.dataset.dropCol}`;
        return null;
      }
      if (kind === "tile") {
        const tile = el.closest("[data-drop-tile]") as HTMLElement | null;
        if (tile?.dataset.dropTile) return `tile-${tile.dataset.dropTile}`;
        return null;
      }
      const pin = el.closest("[data-drop-pin]") as HTMLElement | null;
      if (pin?.dataset.dropPin) return `pin-${pin.dataset.dropPin}`;
      return null;
    };

    const onMove = (e: PointerEvent) => {
      const cur = activeDragRef.current;
      if (!cur) return;
      const moved = cur.moved || Math.hypot(e.clientX - cur.startX, e.clientY - cur.startY) >= 5;
      const next: ActiveDrag = { ...cur, x: e.clientX, y: e.clientY, moved };
      activeDragRef.current = next;
      if (moved) {
        setActiveDrag(next);
        setDragOverZone(resolveZone(cur.payload.kind, e.clientX, e.clientY));
      }
    };

    const onEnd = (e: PointerEvent) => {
      const cur = activeDragRef.current;
      if (!cur) return;
      activeDragRef.current = null;
      setActiveDrag(null);
      setDragOverZone(null);
      if (!cur.moved) return;

      suppressClickRef.current = true;
      setTimeout(() => {
        suppressClickRef.current = false;
      }, 60);

      const el = document.elementFromPoint(e.clientX, e.clientY) as HTMLElement | null;
      const handlers = dropHandlersRef.current;
      if (!el || !handlers) return;

      if (cur.payload.kind === "bar_mod") {
        const mod = el.closest("[data-drop-mod]") as HTMLElement | null;
        if (mod?.dataset.dropMod) {
          handlers.moveBarMod(cur.payload.id, mod.dataset.dropMod as DockModule);
          return;
        }
        if (el.closest("[data-drop-stage]")) {
          handlers.moveBarMod(cur.payload.id);
        }
      } else if (cur.payload.kind === "add_viz") {
        if (el.closest("[data-drop-stage]")) {
          handlers.enableViz();
        }
      } else if (cur.payload.kind === "block") {
        const card = el.closest("[data-drop-card]") as HTMLElement | null;
        if (card?.dataset.dropCard && card.dataset.dropSide) {
          const target = card.dataset.dropCard as PanelBlock;
          const side = card.dataset.dropSide as "left" | "right";
          if (target !== cur.payload.id) {
            handlers.dropBlock(cur.payload.id, side, target);
          }
          return;
        }
        const col = el.closest("[data-drop-col]") as HTMLElement | null;
        if (col?.dataset.dropCol) {
          handlers.dropBlock(cur.payload.id, col.dataset.dropCol as "left" | "right");
        }
      } else if (cur.payload.kind === "tile") {
        const tile = el.closest("[data-drop-tile]") as HTMLElement | null;
        if (tile?.dataset.dropTile && tile.dataset.dropTile !== cur.payload.id) {
          handlers.reorderTile(cur.payload.id, tile.dataset.dropTile);
        }
      } else if (cur.payload.kind === "pin") {
        const pin = el.closest("[data-drop-pin]") as HTMLElement | null;
        if (pin?.dataset.dropPin && pin.dataset.dropPin !== cur.payload.id) {
          handlers.reorderPin(cur.payload.id, pin.dataset.dropPin);
        }
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onEnd);
    window.addEventListener("pointercancel", onEnd);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onEnd);
      window.removeEventListener("pointercancel", onEnd);
    };
  }, []);

  async function loadSnapshot() {
    const data = await invoke<SystemSnapshot>("get_snapshot");
    setSnap(data);
    setConfig(data.config);
    setJsonText(JSON.stringify(data.config, null, 2));
    setJsonErr(null);
  }

  useEffect(() => {
    loadSnapshot();
  }, []);

  async function persist(next: RicelandConfig) {
    setConfig(next);
    setJsonText(JSON.stringify(next, null, 2));
    await invoke("save_config", { config: next });
    setStatus("Saved");
    setTimeout(() => setStatus(null), 1200);
  }

  async function applyPreset(presetId: string) {
    const updated = await invoke<RicelandConfig>("apply_preset", { presetId });
    setConfig(updated);
    setJsonText(JSON.stringify(updated, null, 2));
    setStatus("Dock theme applied");
    setTimeout(() => setStatus(null), 1200);
  }

  async function applyBarPreset(presetId: string) {
    const updated = await invoke<RicelandConfig>("apply_bar_preset", { presetId });
    setConfig(updated);
    setJsonText(JSON.stringify(updated, null, 2));
    setStatus("Bar theme applied");
    setTimeout(() => setStatus(null), 1200);
  }

  async function handleResetDefaults() {
    if (!confirmReset) {
      setConfirmReset(true);
      setTimeout(() => setConfirmReset(false), 3000);
      return;
    }
    setConfirmReset(false);
    const fresh = await invoke<RicelandConfig>("reset_defaults");
    setConfig(fresh);
    setJsonText(JSON.stringify(fresh, null, 2));
    setStatus("Reset to defaults");
    setTimeout(() => setStatus(null), 1500);
  }

  async function restartDock() {
    if (restartState === "restarting") return;
    setRestartState("restarting");
    setStatus("Restarting...");
    try {
      await invoke<boolean>("restart_dock");
      await loadSnapshot();
      setRestartState("done");
      setStatus("Restarted");
      setTimeout(() => {
        setRestartState("idle");
        setStatus(null);
      }, 1500);
    } catch {
      setRestartState("idle");
      setStatus("Restart failed");
      setTimeout(() => setStatus(null), 1800);
    }
  }

  async function checkUpdates() {
    if (updateState === "checking" || updateState === "installing") return;
    setUpdateState("checking");
    setUpdateMsg("Checking GitHub Releases...");
    try {
      const res = await invoke<UpdateCheckResult>("check_for_updates");
      setUpdateInfo(res);
      setUpdateState("idle");
      setUpdateMsg(
        res.update_available
          ? `v${res.latest_version} available`
          : `Up to date (v${res.current_version})`
      );
    } catch (e) {
      setUpdateState("error");
      setUpdateMsg(String(e));
    }
  }

  async function runUpdateInstall() {
    if (!updateInfo || !updateInfo.update_available) return;
    setUpdateState("installing");
    setUpdateMsg(`Downloading & verifying v${updateInfo.latest_version}...`);
    try {
      await invoke("install_update", {
        setupName: updateInfo.setup_name,
        setupUrl: updateInfo.setup_url,
        sumsUrl: updateInfo.sums_url,
      });
      setUpdateMsg(`Installing v${updateInfo.latest_version}...`);
    } catch (e) {
      setUpdateState("error");
      setUpdateMsg(String(e));
    }
  }

  async function applyJson() {
    try {
      const parsed = JSON.parse(jsonText) as RicelandConfig;
      setJsonErr(null);
      await persist(parsed);
    } catch (e) {
      setJsonErr(String(e));
    }
  }

  if (!snap || !config) {
    return (
      <div className="flex h-screen items-center justify-center bg-[#101014] text-sm text-zinc-400">
        Loading Riceland Studio...
      </div>
    );
  }

  const barOrder = normalizedOrder(config.layout.module_order);
  const isModVisible = (m: DockModule) =>
    Boolean(config.layout[BAR_MODULE_META[m].toggleKey]);

  const setBarModVisible = (m: DockModule, val: boolean) => {
    const key = BAR_MODULE_META[m].toggleKey;
    persist({
      ...config,
      layout: {
        ...config.layout,
        module_order: barOrder,
        [key]: val,
      },
    });
  };

  const moveBarMod = (fromMod: DockModule, toMod?: DockModule) => {
    const key = BAR_MODULE_META[fromMod].toggleKey;
    const order = [...barOrder];
    if (toMod && toMod !== fromMod) {
      const fromIdx = order.indexOf(fromMod);
      const toIdx = order.indexOf(toMod);
      if (fromIdx >= 0 && toIdx >= 0) {
        order.splice(fromIdx, 1);
        order.splice(toIdx, 0, fromMod);
      }
    }
    persist({
      ...config,
      layout: {
        ...config.layout,
        module_order: order,
        [key]: true,
      },
    });
  };

  const toggleMonitor = (deviceName: string) => {
    const disabled = config.multi_monitor.disabled_monitors;
    const nextDisabled = disabled.includes(deviceName)
      ? disabled.filter((d) => d !== deviceName)
      : [...disabled, deviceName];
    persist({
      ...config,
      multi_monitor: {
        ...config.multi_monitor,
        disabled_monitors: nextDisabled,
      },
    });
  };

  const addPinned = () => {
    if (!newName.trim() || !newPath.trim()) return;
    const id =
      newName
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-") +
      "-" +
      Date.now().toString(36).slice(-4);
    persist({
      ...config,
      pinned_apps: [
        ...config.pinned_apps,
        {
          id,
          name: newName.trim(),
          path: newPath.trim(),
          args: newArgs.trim(),
          icon_path: null,
        },
      ],
    });
    setNewName("");
    setNewPath("");
    setNewArgs("");
  };

  const enabledBlocks = config.control_center.layout.enabled_blocks ?? ALL_BLOCKS;

  const getVisualColumns = (): { left: PanelBlock[]; right: PanelBlock[] } => {
    const enabledSet = new Set(enabledBlocks);
    if (config.control_center.layout.mode === "stack") {
      const ordered = [
        ...config.control_center.layout.stack_order.filter((b) => enabledSet.has(b)),
        ...enabledBlocks.filter(
          (b) => !config.control_center.layout.stack_order.includes(b)
        ),
      ];
      return { left: ordered, right: [] };
    }
    const left = config.control_center.layout.grid_left.filter((b) =>
      enabledSet.has(b)
    );
    const right = config.control_center.layout.grid_right.filter(
      (b) => enabledSet.has(b) && !left.includes(b)
    );
    for (const b of enabledBlocks) {
      if (!left.includes(b) && !right.includes(b)) {
        if (left.length < 2) left.push(b);
        else right.push(b);
      }
    }
    return { left, right };
  };

  const commitColumns = (
    left: PanelBlock[],
    right: PanelBlock[],
    nextEnabled: PanelBlock[]
  ) => {
    const cleanLeft = left.filter((b) => nextEnabled.includes(b));
    const cleanRight = right.filter(
      (b) => nextEnabled.includes(b) && !cleanLeft.includes(b)
    );
    const mode: PanelLayoutMode =
      cleanLeft.length > 0 && cleanRight.length > 0 ? "grid2x2" : "stack";
    const stackOrder = [...cleanLeft, ...cleanRight];
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        layout: {
          mode,
          enabled_blocks: nextEnabled,
          stack_order: stackOrder,
          grid_left: cleanLeft,
          grid_right: cleanRight,
        },
      },
    });
  };

  const disableBlock = (block: PanelBlock) => {
    const { left, right } = getVisualColumns();
    const nextEnabled = enabledBlocks.filter((b) => b !== block);
    commitColumns(
      left.filter((b) => b !== block),
      right.filter((b) => b !== block),
      nextEnabled
    );
  };

  const enableBlock = (block: PanelBlock, targetSide: "left" | "right" = "right") => {
    if (enabledBlocks.includes(block)) return;
    const { left, right } = getVisualColumns();
    const nextEnabled = [...enabledBlocks, block];
    if (targetSide === "left" && left.length < 2) {
      commitColumns([...left, block], right, nextEnabled);
    } else if (right.length < 2) {
      commitColumns(left, [...right, block], nextEnabled);
    } else {
      commitColumns([...left, block], right, nextEnabled);
    }
  };

  const dropBlockIntoColumn = (
    block: PanelBlock,
    side: "left" | "right",
    beforeBlock?: PanelBlock
  ) => {
    const { left, right } = getVisualColumns();
    const nextEnabled = enabledBlocks.includes(block)
      ? enabledBlocks
      : [...enabledBlocks, block];

    let nextLeft = left.filter((b) => b !== block);
    let nextRight = right.filter((b) => b !== block);

    const insertInto = (arr: PanelBlock[]) => {
      if (beforeBlock && arr.includes(beforeBlock)) {
        const idx = arr.indexOf(beforeBlock);
        arr.splice(idx, 0, block);
      } else {
        arr.push(block);
      }
    };

    if (side === "left") {
      insertInto(nextLeft);
      if (nextRight.length > 0 && nextLeft.length > 2) {
        const overflow = nextLeft.pop();
        if (overflow) nextRight.unshift(overflow);
      }
    } else {
      insertInto(nextRight);
      if (nextLeft.length > 0 && nextRight.length > 2) {
        const overflow = nextRight.pop();
        if (overflow) nextLeft.unshift(overflow);
      }
    }

    if (nextLeft.length === 0 && nextRight.length > 0) {
      nextLeft = nextRight;
      nextRight = [];
    }

    commitColumns(nextLeft, nextRight, nextEnabled);
  };

  const toggleBuiltinTile = (id: string) => {
    const cur = config.control_center.enabled_tiles;
    const next = cur.includes(id) ? cur.filter((x) => x !== id) : [...cur, id];
    persist({
      ...config,
      control_center: { ...config.control_center, enabled_tiles: next },
    });
  };

  const reorderTile = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const cur = [...config.control_center.enabled_tiles];
    const fromIdx = cur.indexOf(fromId);
    const toIdx = cur.indexOf(toId);
    if (fromIdx < 0) {
      if (BUILTIN_TILES.some((t) => t.id === fromId)) {
        const insertAt = toIdx >= 0 ? toIdx : cur.length;
        cur.splice(insertAt, 0, fromId);
        persist({
          ...config,
          control_center: { ...config.control_center, enabled_tiles: cur },
        });
      }
      return;
    }
    if (toIdx < 0) return;
    cur.splice(fromIdx, 1);
    cur.splice(toIdx, 0, fromId);
    persist({
      ...config,
      control_center: { ...config.control_center, enabled_tiles: cur },
    });
  };

  const reorderPinnedApp = (fromId: string, toId: string) => {
    if (fromId === toId) return;
    const cur = [...config.pinned_apps];
    const fromIdx = cur.findIndex((p) => p.id === fromId);
    const toIdx = cur.findIndex((p) => p.id === toId);
    if (fromIdx < 0 || toIdx < 0) return;
    const [moved] = cur.splice(fromIdx, 1);
    cur.splice(toIdx, 0, moved);
    persist({ ...config, pinned_apps: cur });
  };

  dropHandlersRef.current = {
    moveBarMod,
    enableViz: () =>
      persist({
        ...config,
        layout: { ...config.layout, show_visualizer: true },
      }),
    dropBlock: dropBlockIntoColumn,
    reorderTile,
    reorderPin: reorderPinnedApp,
  };

  const addCustomToggle = () => {
    if (!customLabel.trim() || !customCmd.trim()) return;
    const id =
      "custom-" +
      customLabel
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-") +
      "-" +
      Date.now().toString(36).slice(-4);
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        custom_toggles: [
          ...config.control_center.custom_toggles,
          {
            id,
            label: customLabel.trim(),
            command: customCmd.trim(),
            args: customArgs.trim(),
          },
        ],
      },
    });
    setCustomLabel("");
    setCustomCmd("");
    setCustomArgs("");
  };

  const removeCustomToggle = (id: string) => {
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        custom_toggles: config.control_center.custom_toggles.filter(
          (t) => t.id !== id
        ),
      },
    });
  };

  const triggerPreviewVolume = (delta: number) => {
    setPreviewVol((v) => Math.max(0, Math.min(100, v + delta)));
    setPreviewVolVisible(true);
    if (volTimerRef.current) window.clearTimeout(volTimerRef.current);
    volTimerRef.current = window.setTimeout(() => setPreviewVolVisible(false), 1400);
  };

  const bgHex = toRgb6(config.appearance.background_color);
  const surfHex = toRgb6(config.appearance.surface_color);
  const borderHex = toRgb6(config.appearance.border_color);
  const accentHex = toRgb6(config.appearance.accent_color);
  const textHex = toRgb6(config.appearance.text_color);
  const hoverHex = toRgb6(config.appearance.hover_pill_color);
  const dockOpacity = Math.max(0, Math.min(1, config.appearance.dock_opacity ?? 0.94));
  const barOpacity = Math.max(0, Math.min(1, config.appearance.bar_opacity ?? 0.86));
  const barColorHex = config.appearance.bar_color
    ? toRgb6(config.appearance.bar_color)
    : accentHex;
  const barPreset = config.appearance.bar_preset ?? "match";
  const backdropMult =
    config.appearance.backdrop === "acrylic"
      ? 0.78
      : config.appearance.backdrop === "blur"
        ? 0.86
        : 1.0;
  const effDockAlpha = dockOpacity * backdropMult;
  const effBorderAlpha = dockOpacity <= 0.03 ? 0 : Math.min(1, dockOpacity / 0.35);

  const visibleBarMods = barOrder.filter(isModVisible);
  const hiddenBarMods = ALL_BAR_MODULES.filter((m) => !isModVisible(m));

  const stageExpanded =
    stageMode === "expanded" ||
    (stageMode === "hover" && (stageHovered || dragOverZone === "stage-bar"));

  const onClickBarMod = (m: DockModule) => {
    if (suppressClickRef.current) return;
    setSelectedMod(m);
    if (m === "clock") setSection("control_center");
    else if (m === "pinned_apps") setSection("pinned");
    else setSection("style");
  };

  const renderBarModPreview = (m: DockModule) => {
    switch (m) {
      case "start":
        return <LayoutGrid className="h-3.5 w-3.5" />;
      case "media":
        return (
          <div
            className="flex items-center gap-1.5 rounded-md border px-2 py-1"
            style={{ background: surfHex, borderColor: borderHex }}
          >
            <SkipBack className="h-3 w-3 opacity-80" />
            <Play className="h-3 w-3" />
            <SkipForward className="h-3 w-3 opacity-80" />
          </div>
        );
      case "pinned_apps": {
        const pins =
          config.pinned_apps.length > 0
            ? config.pinned_apps.slice(0, 3)
            : [{ id: "p1", name: "Br" }];
        return (
          <div className="flex items-center gap-1">
            {pins.map((a) => (
              <div
                key={a.id}
                className="relative flex items-center justify-center rounded-md border border-white/10 font-mono text-[9px] font-semibold"
                style={{
                  width: Math.min(32, Math.max(20, config.layout.icon_size)),
                  height: Math.min(32, Math.max(20, config.layout.icon_size)),
                  background: surfHex,
                }}
              >
                {a.name.slice(0, 2).toUpperCase()}
              </div>
            ))}
          </div>
        );
      }
      case "open_apps":
        return (
          <div className="flex items-center gap-1">
            {["VS", "DC"].map((lbl, idx) => (
              <div
                key={lbl}
                className="relative flex items-center justify-center rounded-md border border-white/10 font-mono text-[9px] font-semibold"
                style={{
                  width: Math.min(32, Math.max(20, config.layout.icon_size)),
                  height: Math.min(32, Math.max(20, config.layout.icon_size)),
                  background: idx === 0 ? hoverHex : surfHex,
                }}
              >
                {lbl}
                <span
                  className="absolute -bottom-1 h-0.5 rounded-full"
                  style={{
                    width: idx === 0 ? 10 : 5,
                    background: accentHex,
                  }}
                />
              </div>
            ))}
          </div>
        );
      case "usage":
        return <Activity className="h-3.5 w-3.5" style={{ color: accentHex }} />;
      case "tray":
        return <ChevronUp className="h-3.5 w-3.5" />;
      case "clock":
        return <span className="px-1 text-[11px] font-semibold">1:42 PM</span>;
    }
  };

  return (
    <div
      className={`flex h-screen flex-col bg-[#101014] text-[#e4e4e7] ${
        activeDrag?.moved ? "cursor-grabbing select-none" : ""
      }`}
    >
      {activeDrag?.moved && (
        <div
          className="pointer-events-none fixed z-50 flex items-center gap-1.5 rounded-md border border-indigo-400/70 bg-[#232332] px-3 py-1.5 text-xs font-medium text-zinc-100 shadow-xl"
          style={{ left: activeDrag.x + 12, top: activeDrag.y + 12 }}
        >
          <GripVertical className="h-3.5 w-3.5 text-indigo-300" />
          <span>{activeDrag.payload.label}</span>
        </div>
      )}

      <header className="relative flex items-center justify-between border-b border-[#22222a] bg-[#15151a] px-5 py-2.5">
        <div className="flex items-center gap-3">
          <div
            className="flex h-6 w-6 items-center justify-center rounded-md border"
            style={{ background: surfHex, borderColor: borderHex }}
          >
            <div
              className="h-1.5 w-3.5 rounded-full"
              style={{ background: accentHex }}
            />
          </div>
          <span className="text-sm font-semibold tracking-tight text-zinc-100">
            Riceland Studio
          </span>
          <span className="rounded bg-[#22222a] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
            v0.2.6
          </span>
          <div className="ml-2 flex items-center rounded-md border border-[#262630] bg-[#101015] p-0.5 text-[11px]">
            <button
              onClick={() => setTopView("studio")}
              className={`flex items-center gap-1.5 rounded px-2.5 py-0.5 font-medium transition ${
                topView === "studio"
                  ? "bg-[#272733] text-zinc-100"
                  : "text-zinc-500 hover:text-zinc-300"
              }`}
            >
              <Layers className="h-3 w-3" />
              <span>Studio</span>
            </button>
            <button
              onClick={() => setTopView("json")}
              className={`flex items-center gap-1.5 rounded px-2.5 py-0.5 font-medium transition ${
                topView === "json"
                  ? "bg-[#272733] text-zinc-100"
                  : "text-zinc-500 hover:text-zinc-300"
              }`}
            >
              <Code2 className="h-3 w-3" />
              <span>JSON</span>
            </button>
          </div>
          {status && (
            <span className="text-xs text-emerald-400">· {status}</span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={handleResetDefaults}
            className={`flex items-center gap-1.5 rounded-md border px-2.5 py-1 text-xs font-medium transition ${
              confirmReset
                ? "border-amber-400/60 bg-amber-500/20 text-amber-200"
                : "border-[#2c2c35] bg-[#1d1d24] text-zinc-300 hover:bg-[#262630]"
            }`}
          >
            <RotateCcw className="h-3 w-3" />
            <span>{confirmReset ? "Click to Confirm Reset" : "Reset Defaults"}</span>
          </button>
          <button
            onClick={() => persist({ ...config, enabled: !config.enabled })}
            className={`rounded-md border px-3 py-1 text-xs font-medium transition ${
              config.enabled
                ? "border-zinc-500 bg-zinc-100 text-zinc-900 hover:bg-white"
                : "border-[#2e2e36] bg-[#1f1f26] text-zinc-300 hover:bg-[#282831]"
            }`}
          >
            {config.enabled ? "Bar: Active" : "Bar: Paused"}
          </button>
          <button
            onClick={restartDock}
            disabled={restartState === "restarting"}
            className={`flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition ${
              restartState === "done"
                ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                : restartState === "restarting"
                  ? "cursor-wait border-indigo-400/40 bg-indigo-500/15 text-indigo-200"
                  : "border-[#2e2e36] bg-[#1f1f26] text-zinc-200 hover:bg-[#282831]"
            }`}
          >
            {restartState === "done" ? (
              <Check className="h-3.5 w-3.5" />
            ) : (
              <RefreshCw
                className={`h-3.5 w-3.5 ${
                  restartState === "restarting" ? "animate-spin" : ""
                }`}
              />
            )}
            <span>
              {restartState === "restarting"
                ? "Restarting..."
                : restartState === "done"
                  ? "Restarted"
                  : "Restart"}
            </span>
          </button>
        </div>
        {restartState === "restarting" && (
          <div className="absolute inset-x-0 bottom-0 h-0.5 overflow-hidden bg-[#27272a]">
            <div className="h-full w-1/2 animate-pulse bg-indigo-400" />
          </div>
        )}
      </header>

      {topView === "json" ? (
        <main className="flex flex-1 flex-col space-y-3 overflow-hidden p-6">
          <div className="flex items-center justify-between">
            <div>
              <h2 className="text-xs font-semibold text-zinc-200">config.json</h2>
              <p className="text-[11px] text-zinc-500">{snap.config_path}</p>
            </div>
            <div className="flex gap-2">
              <button
                onClick={() => invoke("open_config_folder")}
                className="flex items-center gap-1.5 rounded-md border border-[#323238] bg-[#1d1d24] px-3 py-1 text-xs text-zinc-300 hover:bg-[#272731]"
              >
                <FolderOpen className="h-3.5 w-3.5" />
                <span>Open Folder</span>
              </button>
              <button
                onClick={() => setJsonText(JSON.stringify(config, null, 2))}
                className="rounded-md border border-[#323238] bg-[#222226] px-3 py-1 text-xs text-zinc-300 hover:bg-[#2a2a30]"
              >
                Revert
              </button>
              <button
                onClick={applyJson}
                className="rounded-md bg-zinc-200 px-3 py-1 text-xs font-medium text-zinc-900 hover:bg-white"
              >
                Apply JSON
              </button>
            </div>
          </div>

          {jsonErr && (
            <div className="rounded-md border border-red-900 bg-red-950/60 px-3 py-2 text-xs text-red-300">
              {jsonErr}
            </div>
          )}

          <textarea
            value={jsonText}
            onChange={(e) => setJsonText(e.target.value)}
            spellCheck={false}
            className="flex-1 resize-none select-text rounded-lg border border-[#2c2c34] bg-[#131318] p-4 font-mono text-xs leading-relaxed text-zinc-200 outline-none focus:border-zinc-500"
          />
        </main>
      ) : (
        <div className="flex flex-1 flex-col overflow-hidden">
          <div className="border-b border-[#22222a] bg-[#0d0d11] px-6 py-4">
            <div className="mx-auto max-w-4xl">
              <div className="mb-2.5 flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Sparkles className="h-3.5 w-3.5 text-indigo-400" />
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-300">
                    Interactive Dock & Bar Canvas
                  </span>
                  <span className="text-[11px] text-zinc-500">
                    · Drag blocks on the dock to reorder · Hover × to hide · Scroll for Volume HUD
                  </span>
                </div>
                <div className="flex items-center rounded-md border border-[#262630] bg-[#15151b] p-0.5 text-[11px]">
                  {(
                    [
                      ["expanded", "Dock"],
                      ["hover", "Hover Live"],
                      ["pill", "Bar"],
                    ] as [StageMode, string][]
                  ).map(([m, label]) => (
                    <button
                      key={m}
                      onClick={() => setStageMode(m)}
                      className={`rounded px-2 py-0.5 font-medium transition ${
                        stageMode === m
                          ? "bg-[#2a2a36] text-zinc-100"
                          : "text-zinc-500 hover:text-zinc-300"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>
              </div>

              <div
                data-drop-stage="true"
                onMouseEnter={() => setStageHovered(true)}
                onMouseLeave={() => setStageHovered(false)}
                onWheel={(e) => {
                  if (stageExpanded) {
                    e.preventDefault();
                    triggerPreviewVolume(e.deltaY < 0 ? 6 : -6);
                  }
                }}
                className={`relative flex h-40 flex-col items-center justify-end overflow-hidden rounded-xl border px-4 transition ${
                  dragOverZone === "stage-bar"
                    ? "border-indigo-400"
                    : "border-[#272732]"
                }`}
                style={{
                  background:
                    "radial-gradient(circle at 25% 20%, rgba(99, 102, 241, 0.16), transparent 52%), radial-gradient(circle at 78% 75%, rgba(56, 189, 248, 0.12), transparent 48%), linear-gradient(180deg, #13141c 0%, #0d0e14 100%)",
                }}
              >
                {stageMode === "pill" && (
                  <div
                    className="pointer-events-none absolute inset-x-0 bottom-0 border-t border-dashed border-indigo-400/50 bg-indigo-500/10"
                    style={{ height: Math.max(12, config.layout.hover_threshold) }}
                  >
                    <span className="absolute right-2.5 top-0.5 font-mono text-[9px] text-indigo-300/80">
                      trigger zone: {config.layout.hover_threshold}px
                    </span>
                  </div>
                )}

                <div
                  className="flex w-full flex-col items-center"
                  style={{
                    paddingBottom: stageExpanded
                      ? Math.min(20, Math.max(6, config.layout.margin_bottom))
                      : 6,
                  }}
                >
                  {previewVolVisible && stageExpanded ? (
                    <div
                      className="mb-2 flex items-center gap-2.5 rounded-full border px-3 py-1.5 shadow-lg transition-all"
                      style={{
                        background: bgHex,
                        borderColor: borderHex,
                        color: textHex,
                        width: 214,
                      }}
                    >
                      {previewVol === 0 ? (
                        <VolumeX className="h-3.5 w-3.5 shrink-0 opacity-60" />
                      ) : (
                        <Volume2 className="h-3.5 w-3.5 shrink-0" />
                      )}
                      <div
                        className="h-1.5 flex-1 overflow-hidden rounded-full"
                        style={{ background: surfHex }}
                      >
                        <div
                          className="h-full rounded-full transition-all duration-150"
                          style={{
                            width: `${previewVol}%`,
                            background: accentHex,
                          }}
                        />
                      </div>
                      <span className="w-8 text-right font-mono text-[10px]">
                        {previewVol}%
                      </span>
                    </div>
                  ) : (
                    config.layout.show_visualizer && (
                      <div className="group relative mb-1.5 flex h-6 items-end gap-1 px-2">
                        {SAMPLE_WAVE_HEIGHTS.map((pct, i) => (
                          <span
                            key={i}
                            className="w-1.5 rounded-t-sm transition-all duration-300"
                            style={{
                              height: `${Math.max(
                                18,
                                stageExpanded ? pct : pct * 0.5
                              )}%`,
                              background: accentHex,
                              opacity: 0.72,
                            }}
                          />
                        ))}
                        <button
                          onClick={() =>
                            persist({
                              ...config,
                              layout: { ...config.layout, show_visualizer: false },
                            })
                          }
                          className="absolute -right-4 -top-1 hidden rounded-full border border-white/20 bg-[#181822] p-0.5 text-zinc-300 hover:text-white group-hover:flex"
                        >
                          <X className="h-2.5 w-2.5" />
                        </button>
                      </div>
                    )
                  )}

                  {!stageExpanded ? (
                    <div
                      className="transition-all duration-200"
                      style={{
                        width: config.layout.collapsed_width,
                        height: Math.max(4, config.layout.collapsed_height),
                        borderRadius: 999,
                        background: hexWithAlpha(barColorHex, barOpacity),
                      }}
                    />
                  ) : (
                    <div
                      className="flex items-center gap-1 border px-2.5 shadow-xl transition-all duration-200"
                      style={{
                        height: Math.min(62, Math.max(36, config.layout.height)),
                        borderRadius: config.layout.floating
                          ? config.layout.corner_radius
                          : 0,
                        background: hexWithAlpha(bgHex, effDockAlpha),
                        borderColor: hexWithAlpha(borderHex, effBorderAlpha),
                        color: textHex,
                      }}
                    >
                      {visibleBarMods.map((m, idx) => {
                        const prevMod = idx > 0 ? visibleBarMods[idx - 1] : null;
                        const showDiv =
                          prevMod !== null && moduleGroup(prevMod) !== moduleGroup(m);
                        const isHot = dragOverZone === `mod-${m}`;
                        const isDraggingSelf =
                          activeDrag?.moved &&
                          activeDrag.payload.kind === "bar_mod" &&
                          activeDrag.payload.id === m;
                        return (
                          <div key={m} className="flex items-center gap-1">
                            {showDiv && (
                              <span
                                className="mx-1 h-4 w-px"
                                style={{
                                  background: hexWithAlpha(
                                    borderHex,
                                    0.35 + 0.65 * dockOpacity
                                  ),
                                }}
                              />
                            )}
                            <div
                              data-drop-mod={m}
                              onPointerDown={(e) =>
                                startDrag(e, {
                                  kind: "bar_mod",
                                  id: m,
                                  label: BAR_MODULE_META[m].label,
                                })
                              }
                              onClick={() => onClickBarMod(m)}
                              className={`group relative flex cursor-grab select-none items-center rounded-md px-1.5 py-1 transition active:cursor-grabbing ${
                                isDraggingSelf
                                  ? "opacity-40 ring-1 ring-indigo-400"
                                  : isHot
                                    ? "bg-indigo-500/25 ring-1 ring-indigo-400"
                                    : selectedMod === m
                                      ? "ring-1 ring-white/25"
                                      : "hover:bg-white/5"
                              }`}
                            >
                              {renderBarModPreview(m)}
                              <button
                                data-no-drag="true"
                                onClick={(e) => {
                                  e.stopPropagation();
                                  setBarModVisible(m, false);
                                }}
                                className="absolute -right-1.5 -top-1.5 hidden rounded-full border border-white/25 bg-[#171720] p-0.5 text-zinc-300 hover:text-white group-hover:flex"
                              >
                                <X className="h-2.5 w-2.5" />
                              </button>
                            </div>
                          </div>
                        );
                      })}
                      {visibleBarMods.length === 0 && (
                        <span className="px-3 text-[11px] opacity-60">
                          Drop modules here
                        </span>
                      )}
                    </div>
                  )}
                </div>
              </div>

              {(hiddenBarMods.length > 0 || !config.layout.show_visualizer) && (
                <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                  <span className="mr-1 text-[11px] text-zinc-500">
                    Hidden modules (drag or click to add):
                  </span>
                  {!config.layout.show_visualizer && (
                    <button
                      onPointerDown={(e) =>
                        startDrag(e, { kind: "add_viz", label: "Audio Waves" })
                      }
                      onClick={() => {
                        if (!suppressClickRef.current) {
                          persist({
                            ...config,
                            layout: { ...config.layout, show_visualizer: true },
                          });
                        }
                      }}
                      className="flex cursor-grab select-none items-center gap-1 rounded-md border border-dashed border-[#343442] bg-[#16161d] px-2.5 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:bg-[#20202a] active:cursor-grabbing"
                    >
                      <Plus className="h-3 w-3" />
                      <AudioLines className="h-3 w-3 text-zinc-400" />
                      <span>Audio Waves</span>
                    </button>
                  )}
                  {hiddenBarMods.map((m) => (
                    <button
                      key={m}
                      onPointerDown={(e) =>
                        startDrag(e, {
                          kind: "bar_mod",
                          id: m,
                          label: BAR_MODULE_META[m].label,
                        })
                      }
                      onClick={() => {
                        if (!suppressClickRef.current) setBarModVisible(m, true);
                      }}
                      className="flex cursor-grab select-none items-center gap-1 rounded-md border border-dashed border-[#343442] bg-[#16161d] px-2.5 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:bg-[#20202a] active:cursor-grabbing"
                    >
                      <Plus className="h-3 w-3" />
                      <span>{BAR_MODULE_META[m].label}</span>
                    </button>
                  ))}
                </div>
              )}

              <div className="mt-3 flex items-center gap-1.5">
                {(
                  [
                    ["style", "Themes & Style", Palette],
                    ["control_center", "Control Center", SlidersHorizontal],
                    ["pinned", "Pinned & Open Apps", Pin],
                    ["displays", "Displays", Monitor],
                    ["behavior", "Behavior & Updates", Settings2],
                  ] as [StudioSection, string, typeof Palette][]
                ).map(([id, label, Icon]) => (
                  <button
                    key={id}
                    onClick={() => setSection(id)}
                    className={`flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium transition ${
                      section === id
                        ? "border-indigo-400/60 bg-[#1e1e2b] text-zinc-100"
                        : "border-[#23232d] bg-[#14141a] text-zinc-400 hover:border-[#343442] hover:text-zinc-200"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    <span>{label}</span>
                  </button>
                ))}
              </div>
            </div>
          </div>

          <main className="flex-1 overflow-y-auto px-6 py-5">
            <div className="mx-auto max-w-4xl">
              {section === "style" && (
                <div className="space-y-6">
                  <Section title="Dock Themes">
                    <div className="grid grid-cols-4 gap-2.5">
                      {snap.presets.map((p) => {
                        const active = config.appearance.preset === p.id;
                        const pBg = toRgb6(p.background);
                        const pSurf = toRgb6(p.surface);
                        const pBorder = toRgb6(p.border);
                        const pAcc = toRgb6(p.accent);
                        return (
                          <button
                            key={p.id}
                            onClick={() => {
                              setStageMode("expanded");
                              applyPreset(p.id);
                            }}
                            className={`flex flex-col gap-2 rounded-lg border p-2.5 text-left transition ${
                              active
                                ? "border-indigo-400 bg-[#1e1e2c]"
                                : "border-[#252530] bg-[#15151c] hover:border-zinc-500"
                            }`}
                          >
                            <div
                              className="flex h-10 items-center justify-center rounded-md border border-white/5"
                              style={{ background: "#0d0d12" }}
                            >
                              <div
                                className="flex items-center gap-1 rounded-md border px-2 py-1"
                                style={{
                                  background: pBg,
                                  borderColor: pBorder,
                                }}
                              >
                                <span
                                  className="h-2.5 w-2.5 rounded-sm"
                                  style={{ background: pSurf }}
                                />
                                <span
                                  className="h-2.5 w-2.5 rounded-sm"
                                  style={{ background: pSurf }}
                                />
                                <span
                                  className="h-2.5 w-2.5 rounded-sm"
                                  style={{ background: pAcc }}
                                />
                                <span
                                  className="h-2.5 w-4 rounded-sm"
                                  style={{ background: pSurf }}
                                />
                              </div>
                            </div>
                            <div className="flex items-center justify-between">
                              <span className="truncate text-xs font-medium text-zinc-100">
                                {p.name}
                              </span>
                              {active && (
                                <Check className="h-3.5 w-3.5 shrink-0 text-indigo-300" />
                              )}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </Section>

                  <Section title="Bar Themes (Collapsed Gesture Bar)">
                    <div className="flex gap-2 overflow-x-auto pb-1">
                      <button
                        onClick={() => {
                          setStageMode("pill");
                          applyBarPreset("match");
                        }}
                        className={`flex w-28 shrink-0 flex-col gap-2 rounded-lg border p-2.5 text-left transition ${
                          barPreset === "match"
                            ? "border-indigo-400 bg-[#1e1e2c]"
                            : "border-[#252530] bg-[#15151c] hover:border-zinc-500"
                        }`}
                      >
                        <div className="flex h-7 items-center justify-center rounded-md border border-white/5 bg-[#0d0d12]">
                          <span
                            className="h-1.5 w-14 rounded-full"
                            style={{ background: accentHex }}
                          />
                        </div>
                        <div className="flex items-center justify-between">
                          <span className="truncate text-[11px] font-medium text-zinc-100">
                            Match Dock
                          </span>
                          {barPreset === "match" && (
                            <Check className="h-3 w-3 shrink-0 text-indigo-300" />
                          )}
                        </div>
                      </button>
                      {snap.presets.map((p) => {
                        const active = barPreset === p.id;
                        const pAcc = toRgb6(p.accent);
                        return (
                          <button
                            key={p.id}
                            onClick={() => {
                              setStageMode("pill");
                              applyBarPreset(p.id);
                            }}
                            className={`flex w-28 shrink-0 flex-col gap-2 rounded-lg border p-2.5 text-left transition ${
                              active
                                ? "border-indigo-400 bg-[#1e1e2c]"
                                : "border-[#252530] bg-[#15151c] hover:border-zinc-500"
                            }`}
                          >
                            <div className="flex h-7 items-center justify-center rounded-md border border-white/5 bg-[#0d0d12]">
                              <span
                                className="h-1.5 w-14 rounded-full"
                                style={{ background: pAcc }}
                              />
                            </div>
                            <div className="flex items-center justify-between">
                              <span className="truncate text-[11px] font-medium text-zinc-100">
                                {p.name}
                              </span>
                              {active && (
                                <Check className="h-3 w-3 shrink-0 text-indigo-300" />
                              )}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </Section>

                  <div className="grid grid-cols-2 gap-5">
                    <Section title="Dock Style & Sizing">
                      <div className="space-y-3 rounded-xl border border-[#23232d] bg-[#15151c] p-4">
                        <SliderRow
                          label="Dock opacity (0% clear floating icons)"
                          value={Math.round(dockOpacity * 100)}
                          min={0}
                          max={100}
                          step={2}
                          suffix="%"
                          onChange={(v) => {
                            setStageMode("expanded");
                            persist({
                              ...config,
                              appearance: {
                                ...config.appearance,
                                dock_opacity: v / 100,
                              },
                            });
                          }}
                        />
                        <div className="grid grid-cols-3 gap-1.5">
                          {(
                            [
                              ["solid", "Matte Solid"],
                              ["blur", "Soft Blur"],
                              ["acrylic", "Tinted"],
                            ] as [BackdropStyle, string][]
                          ).map(([id, title]) => {
                            const active = config.appearance.backdrop === id;
                            return (
                              <button
                                key={id}
                                onClick={() =>
                                  persist({
                                    ...config,
                                    appearance: {
                                      ...config.appearance,
                                      backdrop: id,
                                    },
                                  })
                                }
                                className={`rounded-md border py-1.5 text-xs font-medium transition ${
                                  active
                                    ? "border-indigo-400/70 bg-[#222232] text-zinc-100"
                                    : "border-[#272732] bg-[#181820] text-zinc-400 hover:border-zinc-500 hover:text-zinc-200"
                                }`}
                              >
                                {title}
                              </button>
                            );
                          })}
                        </div>
                        <SliderRow
                          label="Dock height"
                          value={config.layout.height}
                          min={36}
                          max={64}
                          step={2}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("expanded");
                            persist({
                              ...config,
                              layout: { ...config.layout, height: v },
                            });
                          }}
                        />
                        <SliderRow
                          label="Icon size"
                          value={config.layout.icon_size}
                          min={18}
                          max={40}
                          step={2}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("expanded");
                            persist({
                              ...config,
                              layout: { ...config.layout, icon_size: v },
                            });
                          }}
                        />
                        <SliderRow
                          label="Corner radius"
                          value={config.layout.corner_radius}
                          min={0}
                          max={18}
                          step={1}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("expanded");
                            persist({
                              ...config,
                              layout: { ...config.layout, corner_radius: v },
                            });
                          }}
                        />
                        <SliderRow
                          label="Bottom margin"
                          value={config.layout.margin_bottom}
                          min={0}
                          max={24}
                          step={1}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("expanded");
                            persist({
                              ...config,
                              layout: { ...config.layout, margin_bottom: v },
                            });
                          }}
                        />
                        <div className="grid grid-cols-2 gap-2 pt-1">
                          <ColorRow
                            label="Dock Bg"
                            value={config.appearance.background_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  background_color: v,
                                },
                              })
                            }
                          />
                          <ColorRow
                            label="Accent"
                            value={config.appearance.accent_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  accent_color: v,
                                },
                              })
                            }
                          />
                          <ColorRow
                            label="Surface"
                            value={config.appearance.surface_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  surface_color: v,
                                },
                              })
                            }
                          />
                          <ColorRow
                            label="Border"
                            value={config.appearance.border_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  border_color: v,
                                },
                              })
                            }
                          />
                          <ColorRow
                            label="Text"
                            value={config.appearance.text_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  text_color: v,
                                },
                              })
                            }
                          />
                          <ColorRow
                            label="Hover"
                            value={config.appearance.hover_pill_color}
                            onChange={(v) =>
                              persist({
                                ...config,
                                appearance: {
                                  ...config.appearance,
                                  preset: "custom",
                                  hover_pill_color: v,
                                },
                              })
                            }
                          />
                        </div>
                      </div>
                    </Section>

                    <Section title="Bar Style & Sizing (Gesture Bar)">
                      <div className="space-y-3 rounded-xl border border-[#23232d] bg-[#15151c] p-4">
                        <SliderRow
                          label="Bar opacity"
                          value={Math.round(barOpacity * 100)}
                          min={0}
                          max={100}
                          step={2}
                          suffix="%"
                          onChange={(v) => {
                            setStageMode("pill");
                            persist({
                              ...config,
                              appearance: {
                                ...config.appearance,
                                bar_opacity: v / 100,
                              },
                            });
                          }}
                        />
                        <div className="flex items-center gap-2">
                          <div className="flex-1">
                            <ColorRow
                              label="Bar Color"
                              value={config.appearance.bar_color ?? accentHex}
                              onChange={(v) => {
                                setStageMode("pill");
                                persist({
                                  ...config,
                                  appearance: {
                                    ...config.appearance,
                                    bar_preset: "custom",
                                    bar_color: v,
                                  },
                                });
                              }}
                            />
                          </div>
                          {config.appearance.bar_color && (
                            <button
                              onClick={() => applyBarPreset("match")}
                              className="rounded-md border border-[#2c2c38] bg-[#1b1b24] px-2.5 py-1.5 text-[11px] text-zinc-300 hover:bg-[#252531]"
                            >
                              Match
                            </button>
                          )}
                        </div>
                        <SliderRow
                          label="Bar width"
                          value={config.layout.collapsed_width}
                          min={60}
                          max={320}
                          step={10}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("pill");
                            persist({
                              ...config,
                              layout: { ...config.layout, collapsed_width: v },
                            });
                          }}
                        />
                        <SliderRow
                          label="Bar thickness"
                          value={config.layout.collapsed_height}
                          min={4}
                          max={12}
                          step={1}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("pill");
                            persist({
                              ...config,
                              layout: { ...config.layout, collapsed_height: v },
                            });
                          }}
                        />
                        <SliderRow
                          label="Hover trigger zone"
                          value={config.layout.hover_threshold}
                          min={6}
                          max={48}
                          step={2}
                          suffix="px"
                          onChange={(v) => {
                            setStageMode("pill");
                            persist({
                              ...config,
                              layout: { ...config.layout, hover_threshold: v },
                            });
                          }}
                        />
                      </div>
                    </Section>
                  </div>
                </div>
              )}

              {section === "control_center" &&
                (() => {
                  const { left: leftCols, right: rightCols } = getVisualColumns();
                  const disabledBlocks = ALL_BLOCKS.filter(
                    (b) => !enabledBlocks.includes(b)
                  );
                  const activeBuiltins = config.control_center.enabled_tiles
                    .map((id) => BUILTIN_TILES.find((t) => t.id === id))
                    .filter((t): t is (typeof BUILTIN_TILES)[number] => Boolean(t));
                  const inactiveBuiltins = BUILTIN_TILES.filter(
                    (t) => !config.control_center.enabled_tiles.includes(t.id)
                  );

                  const renderBlockIcon = (b: PanelBlock) => {
                    if (b === "controls")
                      return <SlidersHorizontal className="h-3.5 w-3.5 text-zinc-400" />;
                    if (b === "notifications")
                      return <Bell className="h-3.5 w-3.5 text-zinc-400" />;
                    return <Calendar className="h-3.5 w-3.5 text-zinc-400" />;
                  };

                  return (
                    <div className="space-y-6">
                      <Section title="Interactive Panel Grid">
                        <p className="text-[11px] text-zinc-500">
                          Drag panels between columns for a 2 × 2 layout (a lone
                          column stretches full height) or drop all in one column
                          for 1 × 3. Click × to disable any panel.
                        </p>

                        <div className="grid grid-cols-2 gap-3 pt-1">
                          {(["left", "right"] as const).map((side) => {
                            const blocks = side === "left" ? leftCols : rightCols;
                            const otherCount =
                              side === "left" ? rightCols.length : leftCols.length;
                            const stretched = blocks.length === 1 && otherCount > 0;
                            const zoneId = `col-${side}`;
                            const isOver = dragOverZone === zoneId;

                            return (
                              <div
                                key={side}
                                data-drop-col={side}
                                className={`flex min-h-[212px] flex-col gap-2.5 rounded-xl border p-3 transition ${
                                  isOver
                                    ? "border-indigo-400/70 bg-indigo-500/10"
                                    : blocks.length === 0
                                      ? "border-dashed border-[#34343e] bg-[#131318]"
                                      : "border-[#282832] bg-[#15151b]"
                                }`}
                              >
                                {blocks.length === 0 ? (
                                  <div className="flex flex-1 items-center justify-center text-center text-[11px] text-zinc-500">
                                    Drop a panel here for 2 × 2 grid
                                  </div>
                                ) : (
                                  blocks.map((blk) => {
                                    const cardZone = `card-${blk}`;
                                    const cardHot = dragOverZone === cardZone;
                                    const isDraggingSelf =
                                      activeDrag?.moved &&
                                      activeDrag.payload.kind === "block" &&
                                      activeDrag.payload.id === blk;
                                    return (
                                      <div
                                        key={blk}
                                        data-drop-card={blk}
                                        data-drop-side={side}
                                        onPointerDown={(e) =>
                                          startDrag(e, {
                                            kind: "block",
                                            id: blk,
                                            label: BLOCK_META[blk].title,
                                          })
                                        }
                                        className={`group flex cursor-grab select-none flex-col justify-between rounded-lg border p-3 transition active:cursor-grabbing ${
                                          stretched
                                            ? "min-h-[186px] flex-1"
                                            : "min-h-[88px]"
                                        } ${
                                          isDraggingSelf
                                            ? "border-indigo-400/60 bg-[#1e1e28] opacity-45"
                                            : cardHot
                                              ? "border-indigo-400 bg-[#252532]"
                                              : "border-[#32323d] bg-[#1b1b23] hover:border-zinc-500"
                                        }`}
                                      >
                                        <div className="flex items-start justify-between gap-2">
                                          <div className="flex items-center gap-2">
                                            <GripVertical className="h-3.5 w-3.5 text-zinc-500" />
                                            {renderBlockIcon(blk)}
                                            <span className="text-xs font-medium text-zinc-100">
                                              {BLOCK_META[blk].title}
                                            </span>
                                          </div>
                                          <button
                                            data-no-drag="true"
                                            onClick={() => disableBlock(blk)}
                                            className="rounded p-0.5 text-zinc-500 hover:bg-zinc-700/70 hover:text-zinc-100"
                                          >
                                            <X className="h-3.5 w-3.5" />
                                          </button>
                                        </div>

                                        <PanelWireframe
                                          block={blk}
                                          stretched={stretched}
                                          accent={accentHex}
                                          surface={surfHex}
                                        />
                                      </div>
                                    );
                                  })
                                )}
                              </div>
                            );
                          })}
                        </div>

                        {disabledBlocks.length > 0 && (
                          <div className="flex flex-wrap items-center gap-1.5 pt-1">
                            <span className="mr-1 text-[11px] text-zinc-500">
                              Disabled panels:
                            </span>
                            {disabledBlocks.map((blk) => (
                              <button
                                key={blk}
                                onPointerDown={(e) =>
                                  startDrag(e, {
                                    kind: "block",
                                    id: blk,
                                    label: BLOCK_META[blk].title,
                                  })
                                }
                                onClick={() => {
                                  if (!suppressClickRef.current) enableBlock(blk);
                                }}
                                className="flex cursor-grab select-none items-center gap-1.5 rounded-md border border-dashed border-[#383842] bg-[#1a1a1f] px-2.5 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:bg-[#24242b] active:cursor-grabbing"
                              >
                                <Plus className="h-3 w-3" />
                                <span>{BLOCK_META[blk].title}</span>
                              </button>
                            ))}
                          </div>
                        )}
                      </Section>

                      <Section title="Quick Toggles">
                        <div className="grid grid-cols-3 gap-2 pt-1">
                          {activeBuiltins.map((t) => {
                            const tileHot = dragOverZone === `tile-${t.id}`;
                            const tileSelf =
                              activeDrag?.moved &&
                              activeDrag.payload.kind === "tile" &&
                              activeDrag.payload.id === t.id;
                            return (
                              <div
                                key={t.id}
                                data-drop-tile={t.id}
                                onPointerDown={(e) =>
                                  startDrag(e, {
                                    kind: "tile",
                                    id: t.id,
                                    label: t.label,
                                  })
                                }
                                className={`flex cursor-grab select-none items-center justify-between rounded-md border px-2.5 py-2 transition active:cursor-grabbing ${
                                  tileSelf
                                    ? "border-indigo-400/60 bg-[#1e1e28] opacity-45"
                                    : tileHot
                                      ? "border-indigo-400 bg-[#252532]"
                                      : "border-[#323238] bg-[#1b1b22] hover:border-zinc-500"
                                }`}
                              >
                                <div className="flex min-w-0 items-center gap-2">
                                  <GripVertical className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                                  <div className="min-w-0">
                                    <div className="truncate text-xs font-medium text-zinc-100">
                                      {t.label}
                                    </div>
                                    <div className="truncate text-[10px] text-zinc-500">
                                      {t.desc}
                                    </div>
                                  </div>
                                </div>
                                <button
                                  data-no-drag="true"
                                  onClick={() => toggleBuiltinTile(t.id)}
                                  className="rounded p-0.5 text-zinc-500 hover:bg-zinc-700/70 hover:text-zinc-100"
                                >
                                  <X className="h-3.5 w-3.5" />
                                </button>
                              </div>
                            );
                          })}
                          {config.control_center.custom_toggles.map((ct) => (
                            <div
                              key={ct.id}
                              className="flex items-center justify-between rounded-md border border-indigo-500/30 bg-indigo-500/10 px-2.5 py-2"
                            >
                              <div className="min-w-0">
                                <div className="truncate text-xs font-medium text-zinc-100">
                                  {ct.label}
                                </div>
                                <div className="truncate text-[10px] text-zinc-400">
                                  {ct.command} {ct.args}
                                </div>
                              </div>
                              <button
                                onClick={() => removeCustomToggle(ct.id)}
                                className="rounded p-0.5 text-zinc-400 hover:bg-zinc-700/70 hover:text-rose-300"
                              >
                                <X className="h-3.5 w-3.5" />
                              </button>
                            </div>
                          ))}
                        </div>

                        {inactiveBuiltins.length > 0 && (
                          <div className="flex flex-wrap items-center gap-1.5 pt-1">
                            <span className="mr-1 text-[11px] text-zinc-500">
                              Available:
                            </span>
                            {inactiveBuiltins.map((t) => (
                              <button
                                key={t.id}
                                onPointerDown={(e) =>
                                  startDrag(e, {
                                    kind: "tile",
                                    id: t.id,
                                    label: t.label,
                                  })
                                }
                                onClick={() => {
                                  if (!suppressClickRef.current)
                                    toggleBuiltinTile(t.id);
                                }}
                                className="flex cursor-grab select-none items-center gap-1 rounded-md border border-dashed border-[#383842] bg-[#1a1a1f] px-2.5 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:bg-[#24242b] active:cursor-grabbing"
                              >
                                <Plus className="h-3 w-3" />
                                <span>{t.label}</span>
                              </button>
                            ))}
                          </div>
                        )}

                        <div className="grid grid-cols-3 gap-2 pt-2">
                          <input
                            value={customLabel}
                            onChange={(e) => setCustomLabel(e.target.value)}
                            placeholder="Custom label"
                            className="rounded-md border border-[#2c2c31] bg-[#141416] px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-zinc-500 focus:outline-none"
                          />
                          <input
                            value={customCmd}
                            onChange={(e) => setCustomCmd(e.target.value)}
                            placeholder="Command / URI / .exe"
                            className="rounded-md border border-[#2c2c31] bg-[#141416] px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-zinc-500 focus:outline-none"
                          />
                          <div className="flex gap-1.5">
                            <input
                              value={customArgs}
                              onChange={(e) => setCustomArgs(e.target.value)}
                              placeholder="Args (opt)"
                              className="min-w-0 flex-1 rounded-md border border-[#2c2c31] bg-[#141416] px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-zinc-500 focus:outline-none"
                            />
                            <button
                              onClick={addCustomToggle}
                              className="flex items-center gap-1 rounded-md border border-zinc-500 bg-zinc-200 px-2.5 py-1.5 text-xs font-medium text-zinc-900 hover:bg-white"
                            >
                              <Plus className="h-3.5 w-3.5" />
                              Add
                            </button>
                          </div>
                        </div>
                      </Section>
                    </div>
                  );
                })()}

              {section === "pinned" && (
                <div className="space-y-6">
                  <div className="grid grid-cols-2 gap-3">
                    <ToggleCard
                      label="Show Pinned Apps Block"
                      desc="Separate pinned shortcuts block (draggable anywhere on the bar)."
                      checked={config.layout.show_pinned_apps}
                      onChange={(v) => setBarModVisible("pinned_apps", v)}
                    />
                    <ToggleCard
                      label="Show Open Apps Block"
                      desc="Separate running windows block (draggable anywhere on the bar)."
                      checked={config.layout.show_open_apps}
                      onChange={(v) => setBarModVisible("open_apps", v)}
                    />
                  </div>

                  <Section title="Pinned Apps Order">
                    {config.pinned_apps.length === 0 && (
                      <div className="flex items-center gap-2 rounded-lg border border-dashed border-[#2b2b36] bg-[#14141a] p-4 text-xs text-zinc-500">
                        <AppWindow className="h-4 w-4" />
                        <span>
                          No pinned apps yet. Right-click any open app on the bar
                          or Start Menu to pin it, or add one below.
                        </span>
                      </div>
                    )}
                    <div className="space-y-2">
                      {config.pinned_apps.map((app) => {
                        const pinHot = dragOverZone === `pin-${app.id}`;
                        const pinSelf =
                          activeDrag?.moved &&
                          activeDrag.payload.kind === "pin" &&
                          activeDrag.payload.id === app.id;
                        return (
                          <div
                            key={app.id}
                            data-drop-pin={app.id}
                            onPointerDown={(e) =>
                              startDrag(e, {
                                kind: "pin",
                                id: app.id,
                                label: app.name,
                              })
                            }
                            className={`flex cursor-grab select-none items-center justify-between rounded-lg border px-3 py-2.5 transition active:cursor-grabbing ${
                              pinSelf
                                ? "border-indigo-400/60 bg-[#1e1e28] opacity-45"
                                : pinHot
                                  ? "border-indigo-400 bg-[#252532]"
                                  : "border-[#2a2a33] bg-[#181820] hover:border-zinc-500"
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2.5 pr-3">
                              <GripVertical className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                              <div
                                className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border font-mono text-[10px] font-semibold"
                                style={{
                                  background: surfHex,
                                  borderColor: borderHex,
                                  color: accentHex,
                                }}
                              >
                                {app.name.slice(0, 2).toUpperCase()}
                              </div>
                              <div className="min-w-0">
                                <p className="truncate text-xs font-medium text-zinc-100">
                                  {app.name}
                                </p>
                                <p className="truncate text-[11px] text-zinc-500">
                                  {app.path} {app.args}
                                </p>
                              </div>
                            </div>
                            <button
                              data-no-drag="true"
                              onClick={() =>
                                persist({
                                  ...config,
                                  pinned_apps: config.pinned_apps.filter(
                                    (p) => p.id !== app.id
                                  ),
                                })
                              }
                              className="rounded p-1 text-zinc-500 hover:bg-zinc-700/70 hover:text-zinc-100"
                            >
                              <X className="h-3.5 w-3.5" />
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  </Section>

                  <Section title="Add Pinned App">
                    <div className="space-y-2">
                      <div className="grid grid-cols-2 gap-2">
                        <input
                          value={newName}
                          onChange={(e) => setNewName(e.target.value)}
                          placeholder="Name (e.g. Brave)"
                          className="rounded-md border border-[#323238] bg-[#181820] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                        />
                        <input
                          value={newArgs}
                          onChange={(e) => setNewArgs(e.target.value)}
                          placeholder="Args (optional)"
                          className="rounded-md border border-[#323238] bg-[#181820] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                        />
                      </div>
                      <div className="flex gap-2">
                        <input
                          value={newPath}
                          onChange={(e) => setNewPath(e.target.value)}
                          placeholder="Executable path (.exe)"
                          className="flex-1 rounded-md border border-[#323238] bg-[#181820] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                        />
                        <button
                          onClick={addPinned}
                          className="rounded-md bg-zinc-200 px-4 py-1.5 text-xs font-medium text-zinc-900 hover:bg-white"
                        >
                          Add
                        </button>
                      </div>
                    </div>
                  </Section>
                </div>
              )}

              {section === "displays" && (
                <div className="space-y-6">
                  <Section title="Interactive Monitor Map">
                    <p className="text-[11px] text-zinc-500">
                      Click any display below to enable or disable the bar on
                      that screen.
                    </p>
                    <MonitorMap
                      monitors={snap.monitors}
                      disabledMonitors={config.multi_monitor.disabled_monitors}
                      accent={accentHex}
                      bg={bgHex}
                      border={borderHex}
                      onToggle={toggleMonitor}
                    />
                  </Section>

                  <Section title="Window Filtering">
                    <div className="grid grid-cols-2 gap-2.5">
                      {FILTER_OPTIONS.map((opt) => {
                        const active =
                          (config.multi_monitor.window_filter_mode ?? "auto") ===
                          opt.id;
                        return (
                          <button
                            key={opt.id}
                            onClick={() =>
                              persist({
                                ...config,
                                multi_monitor: {
                                  ...config.multi_monitor,
                                  window_filter_mode:
                                    opt.id === "auto" ? null : opt.id,
                                },
                              })
                            }
                            className={`rounded-lg border p-3 text-left transition ${
                              active
                                ? "border-indigo-400/70 bg-[#20202c]"
                                : "border-[#25252f] bg-[#16161c] hover:border-zinc-600"
                            }`}
                          >
                            <div className="flex items-center justify-between">
                              <span className="text-xs font-medium text-zinc-100">
                                {opt.title}
                              </span>
                              {active && (
                                <Check className="h-3.5 w-3.5 text-indigo-300" />
                              )}
                            </div>
                            <div className="mt-0.5 text-[10px] text-zinc-500">
                              {opt.desc}
                            </div>
                          </button>
                        );
                      })}
                    </div>
                  </Section>

                  <Section title="Windows Taskbar Sync">
                    <div className="rounded-lg border border-[#24242d] bg-[#16161c] p-3.5">
                      <Row
                        label="Follow Windows taskbar multi-display settings"
                        desc={`Windows currently sets: ${
                          snap.win_settings.mm_taskbar_enabled
                            ? "All displays"
                            : "Primary only"
                        }, ${snap.win_settings.mm_taskbar_mode.replace(/_/g, " ")}.`}
                      >
                        <Toggle
                          checked={config.follow_windows_settings}
                          onChange={(v) =>
                            persist({ ...config, follow_windows_settings: v })
                          }
                        />
                      </Row>
                    </div>
                  </Section>
                </div>
              )}

              {section === "behavior" && (
                <div className="space-y-6">
                  <Section title="Gesture Bar & Full-Screen">
                    <div className="grid grid-cols-2 gap-2.5">
                      <ToggleCard
                        label="Gesture Pill Auto-Collapse"
                        desc="Collapses to a slim bottom pill and morphs open on hover."
                        checked={config.layout.hover_expand}
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, hover_expand: v },
                          })
                        }
                      />
                      <ToggleCard
                        label="Replace Windows Start Key"
                        desc="Win tap opens Riceland Start & expands bar; Win+combos stay intact."
                        checked={config.start_menu.replace_win_key}
                        onChange={(v) =>
                          persist({
                            ...config,
                            start_menu: {
                              ...config.start_menu,
                              replace_win_key: v,
                            },
                          })
                        }
                      />
                      <ToggleCard
                        label="Hide Native Taskbar"
                        desc="Keeps Windows primary & secondary taskbars hidden."
                        checked={config.hide_native_taskbar}
                        onChange={(v) =>
                          persist({ ...config, hide_native_taskbar: v })
                        }
                      />
                      <ToggleCard
                        label="Full-Screen Work Area"
                        desc="Removes the bottom taskbar gap for maximized apps."
                        checked={config.layout.fullscreen_work_area}
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, fullscreen_work_area: v },
                          })
                        }
                      />
                      <ToggleCard
                        label="Hide Bar in Full-Screen"
                        desc="Hides bar automatically during fullscreen videos & games."
                        checked={config.layout.hide_dock_in_fullscreen}
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: {
                              ...config.layout,
                              hide_dock_in_fullscreen: v,
                            },
                          })
                        }
                      />
                      <ToggleCard
                        label="Hide Waves in Full-Screen"
                        desc="Hides audio wave bars during fullscreen videos & games."
                        checked={config.layout.hide_visualizer_in_fullscreen}
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: {
                              ...config.layout,
                              hide_visualizer_in_fullscreen: v,
                            },
                          })
                        }
                      />
                    </div>
                  </Section>

                  <Section title="Updates & Files">
                    <div className="space-y-3 rounded-xl border border-[#24242d] bg-[#16161c] p-4">
                      <Row
                        label="Automatic updates"
                        desc="Silently installs SHA-256 verified GitHub Releases in the background."
                      >
                        <Toggle
                          checked={config.auto_update}
                          onChange={(v) => persist({ ...config, auto_update: v })}
                        />
                      </Row>
                      <div className="flex items-center justify-between border-t border-[#23232c] pt-3">
                        <div className="text-xs text-zinc-400">
                          {updateMsg ?? "Current version: v0.2.6"} · Shortcut:
                          Ctrl+Alt+Shift+R
                        </div>
                        <div className="flex items-center gap-2">
                          <button
                            onClick={() => invoke("open_config_folder")}
                            className="flex items-center gap-1.5 rounded-md border border-[#323238] bg-[#202027] px-3 py-1 text-xs text-zinc-300 hover:bg-[#2a2a33]"
                          >
                            <FolderOpen className="h-3 w-3" />
                            <span>Config Folder</span>
                          </button>
                          {updateInfo?.update_available && (
                            <button
                              onClick={runUpdateInstall}
                              disabled={updateState === "installing"}
                              className="rounded-md border border-indigo-400/50 bg-indigo-500/20 px-3 py-1 text-xs font-medium text-indigo-200 hover:bg-indigo-500/30 disabled:opacity-50"
                            >
                              {updateState === "installing"
                                ? "Updating..."
                                : `Install v${updateInfo.latest_version}`}
                            </button>
                          )}
                          <button
                            onClick={checkUpdates}
                            disabled={
                              updateState === "checking" ||
                              updateState === "installing"
                            }
                            className="flex items-center gap-1.5 rounded-md border border-[#323238] bg-[#222228] px-3 py-1 text-xs text-zinc-200 hover:bg-[#2a2a33] disabled:opacity-50"
                          >
                            <RefreshCw
                              className={`h-3 w-3 ${
                                updateState === "checking" ? "animate-spin" : ""
                              }`}
                            />
                            <span>
                              {updateState === "checking"
                                ? "Checking..."
                                : "Check for updates"}
                            </span>
                          </button>
                        </div>
                      </div>
                    </div>
                  </Section>
                </div>
              )}
            </div>
          </main>
        </div>
      )}
    </div>
  );
}

function PanelWireframe({
  block,
  stretched,
  accent,
  surface,
}: {
  block: PanelBlock;
  stretched: boolean;
  accent: string;
  surface: string;
}) {
  if (block === "controls") {
    return (
      <div className="mt-2.5 space-y-2 pl-5">
        <div className="grid grid-cols-3 gap-1.5">
          <div
            className="h-4 rounded"
            style={{ background: accent, opacity: 0.7 }}
          />
          <div className="h-4 rounded" style={{ background: surface }} />
          <div className="h-4 rounded" style={{ background: surface }} />
        </div>
        <div className="flex items-center gap-1.5">
          <div
            className="h-1.5 flex-1 overflow-hidden rounded-full"
            style={{ background: surface }}
          >
            <div
              className="h-full w-2/3 rounded-full"
              style={{ background: accent }}
            />
          </div>
          <div className="h-3 w-3 rounded-sm" style={{ background: surface }} />
        </div>
      </div>
    );
  }
  if (block === "notifications") {
    const rows = stretched ? 3 : 2;
    return (
      <div className="mt-2.5 space-y-1.5 pl-5">
        {Array.from({ length: rows }).map((_, i) => (
          <div
            key={i}
            className="flex items-center justify-between rounded px-2 py-1"
            style={{ background: surface }}
          >
            <span className="h-1.5 w-20 rounded-full bg-white/25" />
            <span className="h-1.5 w-4 rounded-full bg-white/10" />
          </div>
        ))}
      </div>
    );
  }
  const dots = stretched ? 28 : 14;
  return (
    <div className="mt-2.5 grid grid-cols-7 gap-1 pl-5">
      {Array.from({ length: dots }).map((_, i) => (
        <span
          key={i}
          className="h-2 rounded-sm"
          style={{
            background: i === 9 ? accent : surface,
            opacity: i === 9 ? 1 : 0.85,
          }}
        />
      ))}
    </div>
  );
}

function MonitorMap({
  monitors,
  disabledMonitors,
  accent,
  bg,
  border,
  onToggle,
}: {
  monitors: MonitorSummary[];
  disabledMonitors: string[];
  accent: string;
  bg: string;
  border: string;
  onToggle: (deviceName: string) => void;
}) {
  if (monitors.length === 0) {
    return (
      <div className="rounded-lg border border-[#24242d] bg-[#14141a] p-6 text-center text-xs text-zinc-500">
        No displays detected.
      </div>
    );
  }

  const minX = Math.min(...monitors.map((m) => m.left));
  const minY = Math.min(...monitors.map((m) => m.top));
  const maxX = Math.max(...monitors.map((m) => m.left + m.width));
  const maxY = Math.max(...monitors.map((m) => m.top + m.height));
  const spanW = Math.max(1, maxX - minX);
  const spanH = Math.max(1, maxY - minY);
  const boxW = 620;
  const boxH = 200;
  const pad = 16;
  const scale = Math.min((boxW - pad * 2) / spanW, (boxH - pad * 2) / spanH);
  const usedW = spanW * scale;
  const usedH = spanH * scale;
  const offX = (boxW - usedW) * 0.5;
  const offY = (boxH - usedH) * 0.5;

  return (
    <div
      className="relative mx-auto overflow-hidden rounded-xl border border-[#25252f] bg-[#111116]"
      style={{
        height: boxH,
        backgroundImage:
          "radial-gradient(rgba(255,255,255,0.04) 1px, transparent 1px)",
        backgroundSize: "14px 14px",
      }}
    >
      <div className="relative mx-auto h-full" style={{ width: boxW }}>
        {monitors.map((m) => {
          const enabled = !disabledMonitors.includes(m.device_name);
          const x = offX + (m.left - minX) * scale;
          const y = offY + (m.top - minY) * scale;
          const w = Math.max(76, m.width * scale - 4);
          const h = Math.max(54, m.height * scale - 4);
          return (
            <button
              key={m.device_name}
              onClick={() => onToggle(m.device_name)}
              className={`absolute flex flex-col items-center justify-between rounded-lg border p-2 transition ${
                enabled
                  ? "border-indigo-400/70 bg-[#1b1b26] shadow-md hover:border-indigo-300"
                  : "border-dashed border-rose-400/50 bg-[#18131a] opacity-75 hover:opacity-100"
              }`}
              style={{ left: x + 2, top: y + 2, width: w, height: h }}
            >
              <div className="flex w-full items-center justify-between text-[10px]">
                <span className="truncate font-semibold text-zinc-200">
                  {m.device_name.replace("\\\\.\\", "")}
                </span>
                {m.is_primary && (
                  <span className="rounded bg-indigo-500/25 px-1 text-[9px] text-indigo-300">
                    Main
                  </span>
                )}
              </div>
              <div className="text-[10px] text-zinc-400">
                {m.width} × {m.height} · {Math.round((m.dpi / 96) * 100)}%
              </div>
              <div className="flex w-full justify-center pb-0.5">
                {enabled ? (
                  <div
                    className="h-1.5 w-12 rounded-full border"
                    style={{ background: bg, borderColor: border }}
                  >
                    <div
                      className="mx-auto mt-[1px] h-0.5 w-6 rounded-full"
                      style={{ background: accent }}
                    />
                  </div>
                ) : (
                  <span className="rounded bg-rose-500/20 px-1.5 py-0.5 text-[9px] font-medium text-rose-300">
                    Off · Click to Enable
                  </span>
                )}
              </div>
            </button>
          );
        })}
      </div>
    </div>
  );
}

function Section({
  title,
  children,
}: {
  title: string;
  children: React.ReactNode;
}) {
  return (
    <section className="space-y-3">
      <h2 className="border-b border-[#23232c] pb-1.5 text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
        {title}
      </h2>
      <div className="space-y-3">{children}</div>
    </section>
  );
}

function Row({
  label,
  desc,
  children,
}: {
  label: string;
  desc?: string;
  children: React.ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-4">
      <div>
        <div className="text-xs font-medium text-zinc-200">{label}</div>
        {desc && <div className="text-[11px] text-zinc-500">{desc}</div>}
      </div>
      {children}
    </div>
  );
}

function ToggleCard({
  label,
  desc,
  checked,
  onChange,
}: {
  label: string;
  desc: string;
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <div
      onClick={() => onChange(!checked)}
      className={`flex cursor-pointer items-start justify-between gap-3 rounded-lg border p-3 transition ${
        checked
          ? "border-[#323240] bg-[#191922]"
          : "border-[#23232c] bg-[#15151b] hover:border-zinc-600"
      }`}
    >
      <div className="min-w-0">
        <div className="text-xs font-medium text-zinc-100">{label}</div>
        <div className="mt-0.5 text-[10px] leading-snug text-zinc-500">
          {desc}
        </div>
      </div>
      <Toggle checked={checked} onChange={onChange} />
    </div>
  );
}

function Toggle({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`relative h-5 w-9 shrink-0 rounded-full transition ${
        checked ? "bg-indigo-400" : "bg-[#2e2e38]"
      }`}
    >
      <span
        className={`absolute left-0.5 top-0.5 h-4 w-4 rounded-full transition-transform ${
          checked ? "translate-x-4 bg-white" : "translate-x-0 bg-zinc-400"
        }`}
      />
    </button>
  );
}

function SliderRow({
  label,
  value,
  min,
  max,
  step,
  suffix,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  suffix: string;
  onChange: (v: number) => void;
}) {
  return (
    <div className="space-y-1">
      <div className="flex items-center justify-between text-xs">
        <span className="text-zinc-300">{label}</span>
        <span className="font-mono text-[11px] text-zinc-400">
          {value}
          {suffix}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        className="w-full accent-indigo-400"
      />
    </div>
  );
}

function ColorRow({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
}) {
  const rgb = toRgb6(value);
  return (
    <label className="flex cursor-pointer items-center justify-between rounded-md border border-[#272731] bg-[#191922] px-2.5 py-1.5 text-xs hover:border-zinc-500">
      <span className="text-zinc-300">{label}</span>
      <div className="flex items-center gap-1.5">
        <span className="font-mono text-[10px] text-zinc-500">{rgb}</span>
        <input
          type="color"
          value={rgb}
          onChange={(e) => onChange(toHex8(e.target.value))}
          className="h-4 w-6 cursor-pointer rounded border border-[#323238] bg-transparent"
        />
      </div>
    </label>
  );
}
