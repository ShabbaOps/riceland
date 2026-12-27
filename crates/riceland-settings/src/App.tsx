import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AlignCenter,
  AlignLeft,
  AudioLines,
  Bell,
  Calendar,
  Check,
  ChevronUp,
  Clock,
  Code2,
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
  SkipBack,
  SkipForward,
  SlidersHorizontal,
  Sparkles,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import type {
  Alignment,
  BackdropStyle,
  MonitorSummary,
  PanelBlock,
  PanelLayoutMode,
  RicelandConfig,
  SystemSnapshot,
  UpdateCheckResult,
  WindowFilterMode,
} from "./types";

type Tab = "studio" | "control_center" | "theme" | "displays" | "pinned" | "json";
type StageMode = "hover" | "expanded" | "pill";

type DragPayload =
  | { kind: "block"; id: PanelBlock; label: string }
  | { kind: "tile"; id: string; label: string }
  | { kind: "pin"; id: string; label: string }
  | { kind: "module"; id: DockModuleKey; label: string };

type ActiveDrag = {
  payload: DragPayload;
  startX: number;
  startY: number;
  x: number;
  y: number;
  moved: boolean;
};

const BLOCK_META: Record<PanelBlock, { title: string; sub: string }> = {
  controls: { title: "Controls", sub: "Volume, audio output, quick toggles" },
  notifications: { title: "Notifications", sub: "Live alerts, DND & clear all" },
  calendar: { title: "Calendar", sub: "Month grid & quick navigation" },
};

const ALL_BLOCKS: PanelBlock[] = ["controls", "notifications", "calendar"];

type DockModuleKey =
  | "show_start"
  | "show_media"
  | "show_visualizer"
  | "show_usage"
  | "show_tray_button"
  | "show_clock";

const DOCK_MODULES: {
  key: DockModuleKey;
  label: string;
  desc: string;
  zone: "above" | "left" | "right";
}[] = [
  {
    key: "show_visualizer",
    label: "Audio Waves",
    desc: "Live FFT bars above dock",
    zone: "above",
  },
  {
    key: "show_start",
    label: "Start",
    desc: "App launcher & Win key",
    zone: "left",
  },
  {
    key: "show_media",
    label: "Music Pill",
    desc: "Cover-backed controls",
    zone: "left",
  },
  {
    key: "show_usage",
    label: "AI Usage",
    desc: "5h & 7d quota popover",
    zone: "right",
  },
  {
    key: "show_tray_button",
    label: "Tray",
    desc: "Running tray icons",
    zone: "right",
  },
  {
    key: "show_clock",
    label: "Clock & Center",
    desc: "Time + Control Center",
    zone: "right",
  },
];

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
  return "#" + (clean.length >= 6 ? clean.slice(0, 6) : "1e1e2e");
}

function toHex8(rgb6: string): string {
  return "#" + rgb6.replace("#", "").slice(0, 6).toUpperCase() + "FF";
}

function renderModuleIcon(key: DockModuleKey, cls = "h-3.5 w-3.5") {
  switch (key) {
    case "show_visualizer":
      return <AudioLines className={cls} />;
    case "show_start":
      return <LayoutGrid className={cls} />;
    case "show_media":
      return <Music className={cls} />;
    case "show_usage":
      return <Activity className={cls} />;
    case "show_tray_button":
      return <ChevronUp className={cls} />;
    case "show_clock":
      return <Clock className={cls} />;
  }
}

export default function App() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [config, setConfig] = useState<RicelandConfig | null>(null);
  const [tab, setTab] = useState<Tab>("studio");
  const [stageMode, setStageMode] = useState<StageMode>("expanded");
  const [stageHovered, setStageHovered] = useState(false);
  const [previewVol, setPreviewVol] = useState(64);
  const [previewVolVisible, setPreviewVolVisible] = useState(false);
  const volTimerRef = useRef<number | null>(null);
  const [selectedModule, setSelectedModule] = useState<DockModuleKey | null>(null);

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
    dropBlock: (block: PanelBlock, side: "left" | "right", before?: PanelBlock) => void;
    reorderTile: (fromId: string, toId: string) => void;
    reorderPin: (fromId: string, toId: string) => void;
    enableModule: (key: DockModuleKey) => void;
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
      if (kind === "module") {
        const stage = el.closest("[data-drop-stage]") as HTMLElement | null;
        if (stage) return "stage-bar";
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

      if (cur.payload.kind === "block") {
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
      } else if (cur.payload.kind === "module") {
        if (el.closest("[data-drop-stage]")) {
          handlers.enableModule(cur.payload.id);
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
    setStatus("Theme applied");
    setTimeout(() => setStatus(null), 1200);
  }

  async function restartDock() {
    if (restartState === "restarting") return;
    setRestartState("restarting");
    setStatus("Restarting dock...");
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
      <div className="flex h-screen items-center justify-center bg-[#121216] text-sm text-zinc-400">
        Loading Studio...
      </div>
    );
  }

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

  const commitColumns = (left: PanelBlock[], right: PanelBlock[], nextEnabled: PanelBlock[]) => {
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

  const setDockModule = (key: DockModuleKey, value: boolean) => {
    persist({
      ...config,
      layout: { ...config.layout, [key]: value },
    });
  };

  dropHandlersRef.current = {
    dropBlock: dropBlockIntoColumn,
    reorderTile,
    reorderPin: reorderPinnedApp,
    enableModule: (k) => setDockModule(k, true),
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

  const stageExpanded =
    stageMode === "expanded" ||
    (stageMode === "hover" && (stageHovered || dragOverZone === "stage-bar"));
  const effectiveAlign = config.layout.alignment ?? snap.win_settings.alignment;
  const showStage = tab === "studio" || tab === "theme" || tab === "pinned";

  return (
    <div
      className={`flex h-screen flex-col bg-[#121216] text-[#e4e4e7] ${
        activeDrag?.moved ? "select-none cursor-grabbing" : ""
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

      <header className="relative flex items-center justify-between border-b border-[#232329] bg-[#16161b] px-5 py-2.5">
        <div className="flex items-center gap-2.5">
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
          <span className="rounded bg-[#222229] px-1.5 py-0.5 font-mono text-[10px] text-zinc-400">
            v0.2.3
          </span>
          {status && (
            <span className="text-xs text-emerald-400">· {status}</span>
          )}
        </div>

        <div className="flex items-center gap-2">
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

      <div className="flex flex-1 overflow-hidden">
        <aside className="flex w-48 flex-col justify-between border-r border-[#232329] bg-[#15151a] p-2.5">
          <nav className="space-y-1">
            {(
              [
                ["studio", "Bar Studio", Layers],
                ["control_center", "Control Center", SlidersHorizontal],
                ["theme", "Theme & Style", Palette],
                ["displays", "Displays", Monitor],
                ["pinned", "Pinned Apps", Pin],
                ["json", "JSON Config", Code2],
              ] as [Tab, string, typeof Layers][]
            ).map(([id, label, Icon]) => (
              <button
                key={id}
                onClick={() => setTab(id)}
                className={`flex w-full items-center gap-2.5 rounded-md px-3 py-2 text-left text-xs font-medium transition ${
                  tab === id
                    ? "bg-[#25252d] text-zinc-100"
                    : "text-zinc-400 hover:bg-[#1d1d24] hover:text-zinc-200"
                }`}
              >
                <Icon className="h-3.5 w-3.5 shrink-0" />
                <span>{label}</span>
              </button>
            ))}
          </nav>

          <div className="space-y-2 border-t border-[#232329] pt-2.5">
            <button
              onClick={() => invoke("open_config_folder")}
              className="w-full rounded-md border border-[#2a2a33] bg-[#1c1c22] py-1.5 text-xs text-zinc-300 hover:bg-[#24242d]"
            >
              Open Config Folder
            </button>
            <p className="px-1 text-[10px] text-zinc-500">
              Toggle Bar: Ctrl+Alt+Shift+R
            </p>
          </div>
        </aside>

        <div className="flex flex-1 flex-col overflow-hidden">
          {showStage && (
            <div className="border-b border-[#232329] bg-[#0e0e12] px-6 py-4">
              <div className="mb-2.5 flex items-center justify-between">
                <div className="flex items-center gap-2">
                  <Sparkles className="h-3.5 w-3.5 text-indigo-400" />
                  <span className="text-[11px] font-semibold uppercase tracking-wider text-zinc-400">
                    Live Interactive Bar Canvas
                  </span>
                  <span className="text-[11px] text-zinc-500">
                    · Drag modules here · Scroll bar to test Volume HUD
                  </span>
                </div>
                <div className="flex items-center rounded-md border border-[#26262f] bg-[#16161c] p-0.5 text-[11px]">
                  {(
                    [
                      ["expanded", "Expanded"],
                      ["hover", "Hover Live"],
                      ["pill", "Gesture Pill"],
                    ] as [StageMode, string][]
                  ).map(([m, label]) => (
                    <button
                      key={m}
                      onClick={() => setStageMode(m)}
                      className={`rounded px-2 py-0.5 font-medium transition ${
                        stageMode === m
                          ? "bg-[#2a2a35] text-zinc-100"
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
                className={`relative flex h-36 flex-col justify-end overflow-hidden rounded-xl border px-4 transition ${
                  dragOverZone === "stage-bar"
                    ? "border-indigo-400 bg-[#151524]"
                    : "border-[#25252e] bg-[#131318]"
                }`}
                style={{
                  backgroundImage:
                    "radial-gradient(rgba(255,255,255,0.05) 1px, transparent 1px)",
                  backgroundSize: "16px 16px",
                }}
              >
                {stageMode === "pill" && (
                  <div
                    className="pointer-events-none absolute inset-x-0 bottom-0 border-t border-dashed border-indigo-400/50 bg-indigo-500/5"
                    style={{ height: Math.max(12, config.layout.hover_threshold) }}
                  >
                    <span className="absolute right-2.5 top-0.5 font-mono text-[9px] text-indigo-300/80">
                      trigger zone: {config.layout.hover_threshold}px
                    </span>
                  </div>
                )}

                <div
                  className={`flex w-full flex-col ${
                    effectiveAlign === "center" ? "items-center" : "items-start"
                  }`}
                  style={{
                    paddingBottom: stageExpanded
                      ? Math.min(20, Math.max(4, config.layout.margin_bottom))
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
                        width: 210,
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
                      <div className="group relative mb-1 flex h-6 items-end gap-1 px-2">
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
                          onClick={() => setDockModule("show_visualizer", false)}
                          className="absolute -right-4 -top-1 hidden rounded-full border border-white/15 bg-[#1a1a22] p-0.5 text-zinc-300 hover:text-white group-hover:block"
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
                        height: Math.max(5, config.layout.collapsed_height),
                        borderRadius: 999,
                        background: accentHex,
                        opacity: 0.88,
                      }}
                    />
                  ) : (
                    <div
                      className="flex items-center gap-1.5 border px-2.5 shadow-xl transition-all duration-200"
                      style={{
                        height: Math.min(60, Math.max(36, config.layout.height)),
                        borderRadius: config.layout.floating
                          ? config.layout.corner_radius
                          : 0,
                        background: bgHex,
                        borderColor: borderHex,
                        color: textHex,
                      }}
                    >
                      {config.layout.show_start && (
                        <StageChip
                          selected={selectedModule === "show_start"}
                          hoverBg={hoverHex}
                          onSelect={() => setSelectedModule("show_start")}
                          onRemove={() => setDockModule("show_start", false)}
                        >
                          <LayoutGrid className="h-3.5 w-3.5" />
                        </StageChip>
                      )}

                      {config.layout.show_media && (
                        <StageChip
                          selected={selectedModule === "show_media"}
                          hoverBg={surfHex}
                          onSelect={() => setSelectedModule("show_media")}
                          onRemove={() => setDockModule("show_media", false)}
                          bordered
                          borderColor={borderHex}
                        >
                          <div className="flex items-center gap-1.5 px-1">
                            <SkipBack className="h-3 w-3 opacity-80" />
                            <Play className="h-3 w-3" />
                            <SkipForward className="h-3 w-3 opacity-80" />
                          </div>
                        </StageChip>
                      )}

                      {(config.layout.show_start || config.layout.show_media) && (
                        <span
                          className="mx-0.5 h-4 w-px opacity-40"
                          style={{ background: borderHex }}
                        />
                      )}

                      <div className="flex items-center gap-1.5 px-1">
                        {(config.pinned_apps.length > 0
                          ? config.pinned_apps.slice(0, 4)
                          : [
                              { id: "d1", name: "App" },
                              { id: "d2", name: "Web" },
                              { id: "d3", name: "Code" },
                            ]
                        ).map((a, idx) => (
                          <div
                            key={a.id}
                            className="relative flex items-center justify-center rounded-md border border-white/10 font-mono text-[9px] font-semibold"
                            style={{
                              width: Math.min(34, Math.max(20, config.layout.icon_size)),
                              height: Math.min(34, Math.max(20, config.layout.icon_size)),
                              background: idx === 0 ? hoverHex : surfHex,
                            }}
                          >
                            {a.name.slice(0, 2).toUpperCase()}
                            {idx < 2 && (
                              <span
                                className="absolute -bottom-1 h-0.5 rounded-full"
                                style={{
                                  width: idx === 0 ? 10 : 5,
                                  background: accentHex,
                                }}
                              />
                            )}
                          </div>
                        ))}
                      </div>

                      {(config.layout.show_usage ||
                        config.layout.show_tray_button ||
                        config.layout.show_clock) && (
                        <span
                          className="mx-0.5 h-4 w-px opacity-40"
                          style={{ background: borderHex }}
                        />
                      )}

                      {config.layout.show_usage && (
                        <StageChip
                          selected={selectedModule === "show_usage"}
                          hoverBg={hoverHex}
                          onSelect={() => setSelectedModule("show_usage")}
                          onRemove={() => setDockModule("show_usage", false)}
                        >
                          <Activity className="h-3.5 w-3.5" style={{ color: accentHex }} />
                        </StageChip>
                      )}

                      {config.layout.show_tray_button && (
                        <StageChip
                          selected={selectedModule === "show_tray_button"}
                          hoverBg={hoverHex}
                          onSelect={() => setSelectedModule("show_tray_button")}
                          onRemove={() => setDockModule("show_tray_button", false)}
                        >
                          <ChevronUp className="h-3.5 w-3.5" />
                        </StageChip>
                      )}

                      {config.layout.show_clock && (
                        <StageChip
                          selected={selectedModule === "show_clock"}
                          hoverBg={hoverHex}
                          onSelect={() => setSelectedModule("show_clock")}
                          onRemove={() => setDockModule("show_clock", false)}
                        >
                          <span className="px-1 text-[11px] font-semibold">1:42 PM</span>
                        </StageChip>
                      )}
                    </div>
                  )}
                </div>
              </div>
            </div>
          )}

          <main className="flex-1 overflow-y-auto p-6">
            {tab === "studio" && (
              <div className="max-w-2xl space-y-6">
                <Section title="UI Kit Component Shelf">
                  <p className="text-[11px] text-zinc-500">
                    Click any component to toggle it on your bar, or drag hidden
                    components straight onto the Live Canvas above.
                  </p>
                  <div className="grid grid-cols-3 gap-2">
                    {DOCK_MODULES.map((m) => {
                      const active = config.layout[m.key];
                      const selected = selectedModule === m.key;
                      return (
                        <div
                          key={m.key}
                          onPointerDown={(e) => {
                            if (!active) {
                              startDrag(e, {
                                kind: "module",
                                id: m.key,
                                label: m.label,
                              });
                            }
                          }}
                          onClick={() => {
                            if (suppressClickRef.current) return;
                            setSelectedModule(m.key);
                            setDockModule(m.key, !active);
                          }}
                          className={`flex cursor-pointer select-none items-center justify-between rounded-lg border px-3 py-2.5 transition ${
                            active
                              ? selected
                                ? "border-indigo-400/70 bg-[#20202c]"
                                : "border-[#32323d] bg-[#1a1a22] hover:border-zinc-500"
                              : "cursor-grab border-dashed border-[#2d2d37] bg-[#141419] opacity-75 hover:border-zinc-500 hover:opacity-100 active:cursor-grabbing"
                          }`}
                        >
                          <div className="flex min-w-0 items-center gap-2.5">
                            <div
                              className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border"
                              style={{
                                background: active ? surfHex : "#18181f",
                                borderColor: active ? borderHex : "#282832",
                                color: active ? accentHex : "#71717a",
                              }}
                            >
                              {renderModuleIcon(m.key)}
                            </div>
                            <div className="min-w-0">
                              <div className="truncate text-xs font-medium text-zinc-100">
                                {m.label}
                              </div>
                              <div className="truncate text-[10px] text-zinc-500">
                                {m.desc}
                              </div>
                            </div>
                          </div>
                          <span
                            className={`flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[10px] ${
                              active
                                ? "bg-emerald-500/20 text-emerald-300"
                                : "bg-zinc-800 text-zinc-400"
                            }`}
                          >
                            {active ? (
                              <Check className="h-3 w-3" />
                            ) : (
                              <Plus className="h-3 w-3" />
                            )}
                          </span>
                        </div>
                      );
                    })}
                  </div>
                </Section>

                <Section title="Gesture Pill & Geometry">
                  <div className="grid grid-cols-2 gap-3">
                    <div className="space-y-3 rounded-lg border border-[#24242d] bg-[#16161c] p-3.5">
                      <SliderRow
                        label="Bar height"
                        value={config.layout.height}
                        min={36}
                        max={64}
                        step={2}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, height: v },
                          })
                        }
                      />
                      <SliderRow
                        label="Icon size"
                        value={config.layout.icon_size}
                        min={18}
                        max={40}
                        step={2}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, icon_size: v },
                          })
                        }
                      />
                      <SliderRow
                        label="Corner radius"
                        value={config.layout.corner_radius}
                        min={0}
                        max={18}
                        step={1}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, corner_radius: v },
                          })
                        }
                      />
                    </div>
                    <div className="space-y-3 rounded-lg border border-[#24242d] bg-[#16161c] p-3.5">
                      <SliderRow
                        label="Bottom margin"
                        value={config.layout.margin_bottom}
                        min={0}
                        max={24}
                        step={1}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, margin_bottom: v },
                          })
                        }
                      />
                      <SliderRow
                        label="Gesture pill width"
                        value={config.layout.collapsed_width}
                        min={80}
                        max={280}
                        step={10}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, collapsed_width: v },
                          })
                        }
                      />
                      <SliderRow
                        label="Hover trigger zone"
                        value={config.layout.hover_threshold}
                        min={6}
                        max={48}
                        step={2}
                        suffix="px"
                        onChange={(v) =>
                          persist({
                            ...config,
                            layout: { ...config.layout, hover_threshold: v },
                          })
                        }
                      />
                    </div>
                  </div>

                  <div className="grid grid-cols-3 gap-2 pt-1">
                    {(
                      [
                        ["auto", "Follow Windows", AlignCenter],
                        ["center", "Centered", AlignCenter],
                        ["left", "Left Docked", AlignLeft],
                      ] as [Alignment | "auto", string, typeof AlignCenter][]
                    ).map(([val, lbl, Icon]) => {
                      const active = (config.layout.alignment ?? "auto") === val;
                      return (
                        <button
                          key={val}
                          onClick={() =>
                            persist({
                              ...config,
                              layout: {
                                ...config.layout,
                                alignment: val === "auto" ? null : val,
                              },
                            })
                          }
                          className={`flex items-center justify-center gap-2 rounded-lg border py-2 text-xs font-medium transition ${
                            active
                              ? "border-indigo-400/70 bg-[#222230] text-zinc-100"
                              : "border-[#25252f] bg-[#16161c] text-zinc-400 hover:border-zinc-600 hover:text-zinc-200"
                          }`}
                        >
                          <Icon className="h-3.5 w-3.5" />
                          <span>{lbl}</span>
                        </button>
                      );
                    })}
                  </div>
                </Section>

                <Section title="Behavior & Full-Screen">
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
                      desc="Hides dock during fullscreen games & videos."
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
                      desc="Hides audio equalizer bars in fullscreen apps."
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

                <Section title="Updates">
                  <div className="rounded-lg border border-[#24242d] bg-[#16161c] p-3.5 space-y-3">
                    <Row
                      label="Automatic updates"
                      desc="Silently installs SHA-256 verified GitHub Releases in the background."
                    >
                      <Toggle
                        checked={config.auto_update}
                        onChange={(v) => persist({ ...config, auto_update: v })}
                      />
                    </Row>
                    <div className="flex items-center justify-between border-t border-[#23232c] pt-2.5">
                      <div className="text-xs text-zinc-400">
                        {updateMsg ?? "Current version: v0.2.3"}
                      </div>
                      <div className="flex items-center gap-2">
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

            {tab === "control_center" &&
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
                  <div className="max-w-2xl space-y-6">
                    <Section title="Interactive Panel Grid">
                      <p className="text-[11px] text-zinc-500">
                        Drag blocks between columns to build a 2 × 2 layout (a
                        lone column stretches full height) or stack everything in
                        one column for 1 × 3. Click × to disable any panel.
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
                      <p className="text-[11px] text-zinc-500">
                        Drag tiles to reorder, click × to remove, or drag/click
                        available toggles below.
                      </p>

                      <div className="grid grid-cols-2 gap-2 pt-1">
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

            {tab === "theme" && (
              <div className="max-w-2xl space-y-6">
                <Section title="Theme Gallery">
                  <div className="grid grid-cols-3 gap-2.5 pt-1">
                    {snap.presets.map((p) => {
                      const active = config.appearance.preset === p.id;
                      const pBg = toRgb6(p.background);
                      const pSurf = toRgb6(p.surface);
                      const pBorder = toRgb6(p.border);
                      const pAcc = toRgb6(p.accent);
                      return (
                        <button
                          key={p.id}
                          onClick={() => applyPreset(p.id)}
                          className={`group flex flex-col gap-2.5 rounded-lg border p-3 text-left transition ${
                            active
                              ? "border-indigo-400 bg-[#1e1e2a]"
                              : "border-[#272730] bg-[#16161c] hover:border-zinc-500"
                          }`}
                        >
                          <div
                            className="flex h-12 flex-col items-center justify-end gap-1.5 rounded-md border border-white/5 pb-2"
                            style={{ background: "#0e0e13" }}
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
                            <span
                              className="h-1 w-10 rounded-full"
                              style={{ background: pAcc }}
                            />
                          </div>
                          <div className="flex items-center justify-between">
                            <span className="text-xs font-medium text-zinc-100">
                              {p.name}
                            </span>
                            {active && (
                              <Check className="h-3.5 w-3.5 text-indigo-300" />
                            )}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </Section>

                <Section title="Surface Finish">
                  <div className="grid grid-cols-3 gap-2">
                    {(
                      [
                        ["solid", "Matte Solid", "Crisp flat developer surface"],
                        ["blur", "Soft Blur", "Subtle translucent backing"],
                        ["acrylic", "Tinted Matte", "Lighter translucent tone"],
                      ] as [BackdropStyle, string, string][]
                    ).map(([id, title, desc]) => {
                      const active = config.appearance.backdrop === id;
                      return (
                        <button
                          key={id}
                          onClick={() =>
                            persist({
                              ...config,
                              appearance: { ...config.appearance, backdrop: id },
                            })
                          }
                          className={`rounded-lg border p-3 text-left transition ${
                            active
                              ? "border-indigo-400/70 bg-[#20202c]"
                              : "border-[#25252f] bg-[#16161c] hover:border-zinc-600"
                          }`}
                        >
                          <div className="text-xs font-medium text-zinc-100">
                            {title}
                          </div>
                          <div className="mt-0.5 text-[10px] text-zinc-500">
                            {desc}
                          </div>
                        </button>
                      );
                    })}
                  </div>
                </Section>

                <Section title="Color Tokens">
                  <div className="grid grid-cols-2 gap-2.5 pt-1">
                    <ColorRow
                      label="Background"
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
                      label="Surface / Pills"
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
                      label="Hover Highlight"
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
                </Section>
              </div>
            )}

            {tab === "displays" && (
              <div className="max-w-2xl space-y-6">
                <Section title="Interactive Monitor Map">
                  <p className="text-[11px] text-zinc-500">
                    Click any screen below to toggle the bar on or off for that
                    display.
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
                      label="Follow Windows taskbar settings"
                      desc={`Windows currently sets: ${
                        snap.win_settings.mm_taskbar_enabled
                          ? "All displays"
                          : "Primary only"
                      }, ${snap.win_settings.mm_taskbar_mode.replace(
                        /_/g,
                        " "
                      )}, ${snap.win_settings.alignment}.`}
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

            {tab === "pinned" && (
              <div className="max-w-2xl space-y-6">
                <Section title="Pinned Apps">
                  {config.pinned_apps.length === 0 && (
                    <p className="text-xs text-zinc-500">
                      No pinned apps yet. Right-click any open app on the bar or
                      Start Menu to pin it, or add one below.
                    </p>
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

                <Section title="Add App">
                  <div className="space-y-2">
                    <div className="grid grid-cols-2 gap-2">
                      <input
                        value={newName}
                        onChange={(e) => setNewName(e.target.value)}
                        placeholder="Name (e.g. Brave)"
                        className="rounded-md border border-[#323238] bg-[#1c1c22] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                      />
                      <input
                        value={newArgs}
                        onChange={(e) => setNewArgs(e.target.value)}
                        placeholder="Args (optional)"
                        className="rounded-md border border-[#323238] bg-[#1c1c22] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                      />
                    </div>
                    <div className="flex gap-2">
                      <input
                        value={newPath}
                        onChange={(e) => setNewPath(e.target.value)}
                        placeholder="Executable path (.exe)"
                        className="flex-1 rounded-md border border-[#323238] bg-[#1c1c22] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                      />
                      <button
                        onClick={addPinned}
                        className="rounded-md bg-zinc-200 px-3.5 py-1.5 text-xs font-medium text-zinc-900 hover:bg-white"
                      >
                        Add
                      </button>
                    </div>
                  </div>
                </Section>
              </div>
            )}

            {tab === "json" && (
              <div className="flex h-full flex-col space-y-3">
                <div className="flex items-center justify-between">
                  <div>
                    <h2 className="text-xs font-semibold text-zinc-200">
                      config.json
                    </h2>
                    <p className="text-[11px] text-zinc-500">
                      {snap.config_path}
                    </p>
                  </div>
                  <div className="flex gap-2">
                    <button
                      onClick={() =>
                        setJsonText(JSON.stringify(config, null, 2))
                      }
                      className="rounded-md border border-[#323238] bg-[#222226] px-3 py-1 text-xs text-zinc-300 hover:bg-[#2a2a30]"
                    >
                      Reset
                    </button>
                    <button
                      onClick={applyJson}
                      className="rounded-md bg-zinc-200 px-3 py-1 text-xs font-medium text-zinc-900 hover:bg-white"
                    >
                      Apply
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
                  className="flex-1 resize-none select-text rounded-md border border-[#2c2c31] bg-[#111115] p-3 font-mono text-xs leading-relaxed text-zinc-200 outline-none focus:border-zinc-500"
                />
              </div>
            )}
          </main>
        </div>
      </div>
    </div>
  );
}

function StageChip({
  children,
  selected,
  hoverBg,
  bordered,
  borderColor,
  onSelect,
  onRemove,
}: {
  children: React.ReactNode;
  selected: boolean;
  hoverBg: string;
  bordered?: boolean;
  borderColor?: string;
  onSelect: () => void;
  onRemove: () => void;
}) {
  return (
    <div
      onClick={onSelect}
      className={`group relative flex h-7 cursor-pointer items-center justify-center rounded-md px-1.5 transition ${
        selected ? "ring-1 ring-indigo-400" : ""
      }`}
      style={{
        background: bordered ? hoverBg : "transparent",
        border: bordered ? `1px solid ${borderColor ?? "transparent"}` : undefined,
      }}
    >
      {children}
      <button
        onClick={(e) => {
          e.stopPropagation();
          onRemove();
        }}
        className="absolute -right-1.5 -top-1.5 hidden rounded-full border border-white/20 bg-[#181820] p-0.5 text-zinc-300 hover:text-white group-hover:flex"
      >
        <X className="h-2.5 w-2.5" />
      </button>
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
          <div
            className="h-3 w-3 rounded-sm"
            style={{ background: surface }}
          />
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
  const boxW = 540;
  const boxH = 190;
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
          const w = Math.max(70, m.width * scale - 4);
          const h = Math.max(52, m.height * scale - 4);
          return (
            <button
              key={m.device_name}
              onClick={() => onToggle(m.device_name)}
              className={`absolute flex flex-col items-center justify-between rounded-lg border p-2 transition ${
                enabled
                  ? "border-indigo-400/70 bg-[#1b1b26] shadow-md hover:border-indigo-300"
                  : "border-dashed border-[#343440] bg-[#14141a] opacity-55 hover:opacity-85"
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
                  <span className="text-[9px] text-zinc-500">Disabled</span>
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
    <label className="flex cursor-pointer items-center justify-between rounded-lg border border-[#272731] bg-[#16161c] px-3 py-2 text-xs hover:border-zinc-500">
      <span className="text-zinc-300">{label}</span>
      <div className="flex items-center gap-2">
        <span className="font-mono text-[11px] text-zinc-500">{rgb}</span>
        <input
          type="color"
          value={rgb}
          onChange={(e) => onChange(toHex8(e.target.value))}
          className="h-5 w-7 cursor-pointer rounded border border-[#323238] bg-transparent"
        />
      </div>
    </label>
  );
}
