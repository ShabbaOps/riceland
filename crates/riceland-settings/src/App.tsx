import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Activity,
  AudioLines,
  Bell,
  Calendar,
  Check,
  ChevronUp,
  Clock,
  GripVertical,
  LayoutGrid,
  Music,
  Plus,
  RefreshCw,
  SlidersHorizontal,
  X,
} from "lucide-react";
import type {
  Alignment,
  PanelBlock,
  PanelLayoutMode,
  RicelandConfig,
  SystemSnapshot,
  UpdateCheckResult,
  WindowFilterMode,
} from "./types";

type Tab = "general" | "control_center" | "theme" | "displays" | "pinned" | "json";

type DragPayload =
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

const BLOCK_META: Record<PanelBlock, { title: string; sub: string }> = {
  controls: { title: "Controls", sub: "Volume, audio output, quick toggles" },
  notifications: { title: "Notifications", sub: "Live alerts, dismiss & clear all" },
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

const DOCK_MODULES: { key: DockModuleKey; label: string; group: "top" | "left" | "right" }[] = [
  { key: "show_visualizer", label: "Audio Wave Bars", group: "top" },
  { key: "show_start", label: "Start", group: "left" },
  { key: "show_media", label: "Music", group: "left" },
  { key: "show_usage", label: "AI Usage", group: "right" },
  { key: "show_tray_button", label: "Tray", group: "right" },
  { key: "show_clock", label: "Clock", group: "right" },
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

const FILTER_LABELS: Record<WindowFilterMode, string> = {
  all_displays: "All displays show all open apps",
  primary_all_secondary_local: "Primary shows all, others show local apps",
  per_display: "Each display shows only its own apps",
};

function toRgb6(hex: string): string {
  const clean = hex.replace("#", "");
  return "#" + (clean.length >= 6 ? clean.slice(0, 6) : "1e1e2e");
}

function toHex8(rgb6: string): string {
  return "#" + rgb6.replace("#", "").slice(0, 6).toUpperCase() + "FF";
}

export default function App() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [config, setConfig] = useState<RicelandConfig | null>(null);
  const [tab, setTab] = useState<Tab>("general");
  const [jsonText, setJsonText] = useState("");
  const [jsonErr, setJsonErr] = useState<string | null>(null);
  const [status, setStatus] = useState<string | null>(null);
  const [restartState, setRestartState] = useState<"idle" | "restarting" | "done">("idle");
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateState, setUpdateState] = useState<"idle" | "checking" | "installing" | "error">("idle");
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
      <div className="flex h-screen items-center justify-center bg-[#18181b] text-sm text-zinc-400">
        Loading...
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
    const next = cur.includes(id)
      ? cur.filter((x) => x !== id)
      : [...cur, id];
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
    dropBlock: dropBlockIntoColumn,
    reorderTile,
    reorderPin: reorderPinnedApp,
  };

  const setDockModule = (key: DockModuleKey, value: boolean) => {
    persist({
      ...config,
      layout: { ...config.layout, [key]: value },
    });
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

  return (
    <div
      className={`flex h-screen flex-col bg-[#18181b] text-[#e4e4e7] ${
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
      <header className="relative flex items-center justify-between border-b border-[#27272a] bg-[#141416] px-5 py-3">
        <div className="flex items-center gap-2.5">
          <span className="text-sm font-semibold text-zinc-100">Riceland</span>
          {status && (
            <span className="text-xs text-zinc-400">· {status}</span>
          )}
        </div>

        <div className="flex items-center gap-2">
          <button
            onClick={() => persist({ ...config, enabled: !config.enabled })}
            className={`rounded-md border px-3 py-1 text-xs font-medium transition ${
              config.enabled
                ? "border-zinc-600 bg-zinc-200 text-zinc-900 hover:bg-white"
                : "border-[#323238] bg-[#222226] text-zinc-300 hover:bg-[#2a2a30]"
            }`}
          >
            {config.enabled ? "Dock: On" : "Dock: Off"}
          </button>
          <button
            onClick={restartDock}
            disabled={restartState === "restarting"}
            className={`flex items-center gap-1.5 rounded-md border px-3 py-1 text-xs font-medium transition ${
              restartState === "done"
                ? "border-emerald-500/40 bg-emerald-500/15 text-emerald-300"
                : restartState === "restarting"
                  ? "border-indigo-400/40 bg-indigo-500/15 text-indigo-200 cursor-wait"
                  : "border-[#323238] bg-[#222226] text-zinc-200 hover:bg-[#2a2a30]"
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
        <aside className="flex w-44 flex-col justify-between border-r border-[#27272a] bg-[#141416] p-2.5">
          <nav className="space-y-0.5">
            {(
              [
                ["general", "General"],
                ["control_center", "Control Center"],
                ["theme", "Theme"],
                ["displays", "Displays"],
                ["pinned", "Pinned Apps"],
                ["json", "JSON Config"],
              ] as [Tab, string][]
            ).map(([id, label]) => (
              <button
                key={id}
                onClick={() => setTab(id)}
                className={`block w-full rounded-md px-3 py-1.5 text-left text-xs font-medium ${
                  tab === id
                    ? "bg-[#27272a] text-zinc-100"
                    : "text-zinc-400 hover:bg-[#1f1f23] hover:text-zinc-200"
                }`}
              >
                {label}
              </button>
            ))}
          </nav>

          <div className="border-t border-[#27272a] pt-2.5 space-y-2">
            <button
              onClick={() => invoke("open_config_folder")}
              className="w-full rounded-md border border-[#2c2c31] bg-[#1c1c20] py-1.5 text-xs text-zinc-300 hover:bg-[#26262b]"
            >
              Open Config Folder
            </button>
            <p className="px-1 text-[11px] text-zinc-500">
              Shortcut: Ctrl+Alt+Shift+R
            </p>
          </div>
        </aside>

        <main className="flex-1 overflow-y-auto p-6">
          {tab === "general" && (
            <div className="max-w-xl space-y-6">
              <Section title="Dock Behavior">
                <Row
                  label="Enable Riceland Dock"
                  desc="Turn off to restore your native Windows taskbar immediately."
                >
                  <Toggle
                    checked={config.enabled}
                    onChange={(v) => persist({ ...config, enabled: v })}
                  />
                </Row>
                <Row
                  label="Hide native Windows taskbar"
                  desc="Hides Windows taskbar while Riceland is enabled."
                >
                  <Toggle
                    checked={config.hide_native_taskbar}
                    onChange={(v) =>
                      persist({ ...config, hide_native_taskbar: v })
                    }
                  />
                </Row>
                <Row
                  label="Full-screen maximized windows"
                  desc="Removes the bottom taskbar gap so windows fill the entire screen."
                >
                  <Toggle
                    checked={config.layout.fullscreen_work_area}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, fullscreen_work_area: v },
                      })
                    }
                  />
                </Row>
                <Row
                  label="Hover-expand bottom bar"
                  desc="Stays as a thin bottom bar and expands when your cursor nears it."
                >
                  <Toggle
                    checked={config.layout.hover_expand}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, hover_expand: v },
                      })
                    }
                  />
                </Row>
                <SliderRow
                  label="Hover trigger distance"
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
                <SliderRow
                  label="Collapsed bar width"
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
              </Section>

              <Section title="Full-Screen & Start Menu">
                <Row
                  label="Replace Windows Start key"
                  desc="Tapping the Win key opens Riceland Start Menu while keeping Win+key shortcuts intact."
                >
                  <Toggle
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
                </Row>
                <Row
                  label="Hide dock in full-screen apps"
                  desc="Automatically hides the dock when a game or full-screen video is active."
                >
                  <Toggle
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
                </Row>
                <Row
                  label="Hide audio wave bars in full-screen"
                  desc="Automatically hides the equalizer wave bars during full-screen apps."
                >
                  <Toggle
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
                </Row>
              </Section>

              <Section title="Interactive Dock Builder">
                <p className="text-[11px] text-zinc-500">
                  Click × on any module directly in the preview to hide it from
                  your dock, or restore hidden modules below.
                </p>

                <div className="flex flex-col items-center gap-2 rounded-lg border border-[#2c2c31] bg-[#121215] px-4 py-5">
                  {config.layout.show_visualizer && (
                    <div className="group flex items-center gap-2 rounded-full border border-[#323238] bg-[#1d1d22] px-3 py-1 text-[11px] text-zinc-300">
                      <AudioLines className="h-3.5 w-3.5 text-zinc-400" />
                      <span>Audio Wave Bars</span>
                      <button
                        onClick={() => setDockModule("show_visualizer", false)}
                        className="rounded-full p-0.5 text-zinc-500 hover:bg-zinc-700/60 hover:text-zinc-100"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </div>
                  )}

                  <div
                    className="flex flex-wrap items-center justify-center gap-1.5 rounded-xl border px-3 py-2 shadow-lg"
                    style={{
                      background: toRgb6(config.appearance.background_color),
                      borderColor: toRgb6(config.appearance.border_color),
                    }}
                  >
                    {config.layout.show_start && (
                      <DockModuleChip
                        icon={<LayoutGrid className="h-3.5 w-3.5" />}
                        label="Start"
                        surface={toRgb6(config.appearance.surface_color)}
                        onRemove={() => setDockModule("show_start", false)}
                      />
                    )}
                    {config.layout.show_media && (
                      <DockModuleChip
                        icon={<Music className="h-3.5 w-3.5" />}
                        label="Music"
                        surface={toRgb6(config.appearance.surface_color)}
                        onRemove={() => setDockModule("show_media", false)}
                      />
                    )}

                    {(config.layout.show_start || config.layout.show_media) && (
                      <span className="mx-0.5 h-5 w-px bg-white/10" />
                    )}

                    <div className="flex items-center gap-1 px-1.5 py-1 text-[11px] text-zinc-400">
                      <span className="h-5 w-5 rounded bg-white/10" />
                      <span className="h-5 w-5 rounded bg-white/10" />
                      <span className="h-5 w-5 rounded bg-white/10" />
                    </div>

                    {(config.layout.show_usage ||
                      config.layout.show_tray_button ||
                      config.layout.show_clock) && (
                      <span className="mx-0.5 h-5 w-px bg-white/10" />
                    )}

                    {config.layout.show_usage && (
                      <DockModuleChip
                        icon={<Activity className="h-3.5 w-3.5" />}
                        label="AI Usage"
                        surface={toRgb6(config.appearance.surface_color)}
                        onRemove={() => setDockModule("show_usage", false)}
                      />
                    )}
                    {config.layout.show_tray_button && (
                      <DockModuleChip
                        icon={<ChevronUp className="h-3.5 w-3.5" />}
                        label="Tray"
                        surface={toRgb6(config.appearance.surface_color)}
                        onRemove={() => setDockModule("show_tray_button", false)}
                      />
                    )}
                    {config.layout.show_clock && (
                      <DockModuleChip
                        icon={<Clock className="h-3.5 w-3.5" />}
                        label="Clock"
                        surface={toRgb6(config.appearance.surface_color)}
                        onRemove={() => setDockModule("show_clock", false)}
                      />
                    )}
                  </div>
                </div>

                {DOCK_MODULES.some((m) => !config.layout[m.key]) && (
                  <div className="flex flex-wrap items-center gap-1.5 pt-1">
                    <span className="mr-1 text-[11px] text-zinc-500">
                      Hidden:
                    </span>
                    {DOCK_MODULES.filter((m) => !config.layout[m.key]).map(
                      (m) => (
                        <button
                          key={m.key}
                          onClick={() => setDockModule(m.key, true)}
                          className="flex items-center gap-1 rounded-md border border-dashed border-[#383842] bg-[#1a1a1f] px-2.5 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:bg-[#24242b]"
                        >
                          <Plus className="h-3 w-3" />
                          <span>{m.label}</span>
                        </button>
                      )
                    )}
                  </div>
                )}
              </Section>

              <Section title="Updates">
                <Row
                  label="Automatic updates"
                  desc="Silently downloads SHA-256 verified GitHub Releases and updates Riceland in the background."
                >
                  <Toggle
                    checked={config.auto_update}
                    onChange={(v) => persist({ ...config, auto_update: v })}
                  />
                </Row>
                <div className="flex items-center justify-between pt-1">
                  <div className="text-xs text-zinc-400">
                    {updateMsg ?? "Current version: v0.2.2"}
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
                        updateState === "checking" || updateState === "installing"
                      }
                      className="flex items-center gap-1.5 rounded-md border border-[#323238] bg-[#222226] px-3 py-1 text-xs text-zinc-200 hover:bg-[#2a2a30] disabled:opacity-50"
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
              </Section>
            </div>
          )}

          {tab === "control_center" && (() => {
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
              <div className="max-w-xl space-y-6">
                <Section title="Interactive Panel Grid">
                  <p className="text-[11px] text-zinc-500">
                    Drag blocks between columns to form a 2 × 2 grid (a lone
                    side stretches full height) or drop all blocks into one
                    column for a 1 × 3 stack. Click × to disable any panel.
                  </p>

                  <div className="grid grid-cols-2 gap-2.5 pt-1">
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
                          className={`flex min-h-[188px] flex-col gap-2 rounded-lg border p-2.5 transition ${
                            isOver
                              ? "border-indigo-400/70 bg-indigo-500/10"
                              : blocks.length === 0
                                ? "border-dashed border-[#34343e] bg-[#131317]"
                                : "border-[#2c2c31] bg-[#141416]"
                          }`}
                        >
                          {blocks.length === 0 ? (
                            <div className="flex flex-1 items-center justify-center text-center text-[11px] text-zinc-500">
                              Drop a block here for 2 × 2 layout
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
                                  className={`group flex cursor-grab select-none flex-col justify-between rounded-md border p-3 transition active:cursor-grabbing ${
                                    stretched ? "flex-1 min-h-[156px]" : "min-h-[74px]"
                                  } ${
                                    isDraggingSelf
                                      ? "opacity-45 border-indigo-400/60 bg-[#1e1e28]"
                                      : cardHot
                                        ? "border-indigo-400 bg-[#252532]"
                                        : "border-[#323238] bg-[#1e1e24] hover:border-zinc-500"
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
                                  <div className="pl-5 text-[11px] text-zinc-500">
                                    {stretched
                                      ? "Full height (2× stacked)"
                                      : BLOCK_META[blk].sub}
                                  </div>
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
                    Drag active tiles to reorder, click × to remove, or click +
                    below to add Windows toggles.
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
                              ? "opacity-45 border-indigo-400/60 bg-[#1e1e28]"
                              : tileHot
                                ? "border-indigo-400 bg-[#252532]"
                                : "border-[#323238] bg-[#1e1e24] hover:border-zinc-500"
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
                            if (!suppressClickRef.current) toggleBuiltinTile(t.id);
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
            <div className="max-w-xl space-y-6">
              <Section title="Theme Presets">
                <div className="grid grid-cols-2 gap-2.5 pt-1">
                  {snap.presets.map((p) => {
                    const active = config.appearance.preset === p.id;
                    return (
                      <button
                        key={p.id}
                        onClick={() => applyPreset(p.id)}
                        className={`flex items-center justify-between rounded-md border px-3 py-2.5 text-left text-xs transition ${
                          active
                            ? "border-zinc-300 bg-[#27272a] text-white"
                            : "border-[#2c2c31] bg-[#1c1c20] text-zinc-300 hover:border-zinc-600"
                        }`}
                      >
                        <span className="font-medium">{p.name}</span>
                        <div className="flex items-center gap-1">
                          <span
                            className="h-3.5 w-3.5 rounded-sm border border-white/15"
                            style={{ background: toRgb6(p.background) }}
                          />
                          <span
                            className="h-3.5 w-3.5 rounded-sm border border-white/15"
                            style={{ background: toRgb6(p.surface) }}
                          />
                          <span
                            className="h-3.5 w-3.5 rounded-sm"
                            style={{ background: toRgb6(p.accent) }}
                          />
                        </div>
                      </button>
                    );
                  })}
                </div>
              </Section>

              <Section title="Colors">
                <div className="grid grid-cols-2 gap-3 pt-1">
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

              <Section title="Sizing">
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
              </Section>
            </div>
          )}

          {tab === "displays" && (
            <div className="max-w-xl space-y-6">
              <Section title="Windows Taskbar Sync">
                <Row
                  label="Follow Windows taskbar settings"
                  desc={`Windows currently sets: ${
                    snap.win_settings.mm_taskbar_enabled
                      ? "All displays"
                      : "Primary only"
                  }, ${snap.win_settings.mm_taskbar_mode.replace(/_/g, " ")}, ${
                    snap.win_settings.alignment
                  }.`}
                >
                  <Toggle
                    checked={config.follow_windows_settings}
                    onChange={(v) =>
                      persist({ ...config, follow_windows_settings: v })
                    }
                  />
                </Row>

                <div className="grid grid-cols-2 gap-3 pt-1">
                  <div>
                    <label className="mb-1 block text-xs text-zinc-400">
                      Window filtering
                    </label>
                    <select
                      value={config.multi_monitor.window_filter_mode ?? "auto"}
                      onChange={(e) =>
                        persist({
                          ...config,
                          multi_monitor: {
                            ...config.multi_monitor,
                            window_filter_mode:
                              e.target.value === "auto"
                                ? null
                                : (e.target.value as WindowFilterMode),
                          },
                        })
                      }
                      className="w-full rounded-md border border-[#323238] bg-[#1c1c20] px-2.5 py-1.5 text-xs text-zinc-100 outline-none"
                    >
                      <option value="auto">Follow Windows</option>
                      {(Object.keys(FILTER_LABELS) as WindowFilterMode[]).map(
                        (k) => (
                          <option key={k} value={k}>
                            {FILTER_LABELS[k]}
                          </option>
                        )
                      )}
                    </select>
                  </div>
                  <div>
                    <label className="mb-1 block text-xs text-zinc-400">
                      Alignment
                    </label>
                    <select
                      value={config.layout.alignment ?? "auto"}
                      onChange={(e) =>
                        persist({
                          ...config,
                          layout: {
                            ...config.layout,
                            alignment:
                              e.target.value === "auto"
                                ? null
                                : (e.target.value as Alignment),
                          },
                        })
                      }
                      className="w-full rounded-md border border-[#323238] bg-[#1c1c20] px-2.5 py-1.5 text-xs text-zinc-100 outline-none"
                    >
                      <option value="auto">Follow Windows</option>
                      <option value="center">Center</option>
                      <option value="left">Left</option>
                    </select>
                  </div>
                </div>
              </Section>

              <Section title="Connected Displays">
                {snap.monitors.map((m) => {
                  const enabled =
                    !config.multi_monitor.disabled_monitors.includes(
                      m.device_name
                    );
                  return (
                    <Row
                      key={m.device_name}
                      label={`${m.device_name.replace("\\\\.\\", "")}${
                        m.is_primary ? " (Primary)" : ""
                      }`}
                      desc={`${m.width} × ${m.height} · ${Math.round(
                        (m.dpi / 96) * 100
                      )}% scale`}
                    >
                      <Toggle
                        checked={enabled}
                        onChange={() => toggleMonitor(m.device_name)}
                      />
                    </Row>
                  );
                })}
              </Section>
            </div>
          )}

          {tab === "pinned" && (
            <div className="max-w-xl space-y-6">
              <Section title="Pinned Apps">
                {config.pinned_apps.length === 0 && (
                  <p className="text-xs text-zinc-500">
                    No pinned apps. Right-click any open app on the dock to pin
                    it, or add one below.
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
                        className={`flex cursor-grab select-none items-center justify-between rounded-md border px-3 py-2 transition active:cursor-grabbing ${
                          pinSelf
                            ? "opacity-45 border-indigo-400/60 bg-[#1e1e28]"
                            : pinHot
                              ? "border-indigo-400 bg-[#252532]"
                              : "border-[#2c2c31] bg-[#1c1c20] hover:border-zinc-500"
                        }`}
                      >
                        <div className="flex min-w-0 items-center gap-2 pr-3">
                          <GripVertical className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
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
                      className="rounded-md border border-[#323238] bg-[#1c1c20] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                    />
                    <input
                      value={newArgs}
                      onChange={(e) => setNewArgs(e.target.value)}
                      placeholder="Args (optional)"
                      className="rounded-md border border-[#323238] bg-[#1c1c20] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
                    />
                  </div>
                  <div className="flex gap-2">
                    <input
                      value={newPath}
                      onChange={(e) => setNewPath(e.target.value)}
                      placeholder="Executable path (.exe)"
                      className="flex-1 rounded-md border border-[#323238] bg-[#1c1c20] px-2.5 py-1.5 text-xs text-zinc-100 outline-none focus:border-zinc-500"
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
                  <p className="text-[11px] text-zinc-500">{snap.config_path}</p>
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
                className="flex-1 resize-none rounded-md border border-[#2c2c31] bg-[#111113] p-3 font-mono text-xs leading-relaxed text-zinc-200 outline-none focus:border-zinc-500 select-text"
              />
            </div>
          )}
        </main>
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
      <h2 className="border-b border-[#27272a] pb-1.5 text-xs font-semibold uppercase tracking-wider text-zinc-400">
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
      onClick={() => onChange(!checked)}
      className={`relative h-5 w-9 shrink-0 rounded-full transition ${
        checked ? "bg-zinc-200" : "bg-[#323238]"
      }`}
    >
      <span
        className={`absolute top-0.5 left-0.5 h-4 w-4 rounded-full transition-transform ${
          checked ? "translate-x-4 bg-zinc-900" : "translate-x-0 bg-zinc-400"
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
        <span className="font-mono text-zinc-400">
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
        className="w-full accent-zinc-300"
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
    <label className="flex items-center justify-between rounded-md border border-[#2c2c31] bg-[#1c1c20] px-3 py-2 text-xs">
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

function DockModuleChip({
  icon,
  label,
  surface,
  onRemove,
}: {
  icon: React.ReactNode;
  label: string;
  surface: string;
  onRemove: () => void;
}) {
  return (
    <div
      className="flex items-center gap-1.5 rounded-md border border-white/10 px-2 py-1 text-[11px] text-zinc-200"
      style={{ background: surface }}
    >
      {icon}
      <span>{label}</span>
      <button
        onClick={onRemove}
        className="rounded p-0.5 text-zinc-400 hover:bg-white/15 hover:text-white"
      >
        <X className="h-3 w-3" />
      </button>
    </div>
  );
}
