import type React from "react";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { GripVertical } from "lucide-react";
import type {
  ControlCenterLayoutConfig,
  DockMenuButton,
  DockModule,
  MenuButtonIcon,
  PanelBlock,
  PanelLayoutMode,
  RicelandConfig,
  SystemSnapshot,
  UpdateCheckResult,
  VisualizerDisplayMode,
} from "./types";
import {
  ALL_BLOCKS,
  APPS_HUB_LAYOUT,
  BAR_MODULE_META,
  BUILTIN_TILES,
  hexWithAlpha,
  normalizedOrder,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
  type NavTab,
  type StageMode,
} from "./lib/studio";
import { TitleBar } from "./components/TitleBar";
import { LiveStage } from "./components/LiveStage";
import { AppearanceView } from "./components/AppearanceView";
import { ControlCenterView } from "./components/ControlCenterView";
import { DisplaysView } from "./components/DisplaysView";
import { SystemView } from "./components/SystemView";
import { PinnedView } from "./components/PinnedView";
import { JsonView } from "./components/JsonView";

export default function App() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [config, setConfig] = useState<RicelandConfig | null>(null);
  const [activeTab, setActiveTab] = useState<NavTab>("style");
  const [stageMode, setStageMode] = useState<StageMode>("expanded");
  const [stageHovered, setStageHovered] = useState(false);
  const [previewVol, setPreviewVol] = useState(64);
  const [previewVolVisible, setPreviewVolVisible] = useState(false);
  const volTimerRef = useRef<number | null>(null);
  const saveTimerRef = useRef<number | null>(null);
  const pendingSaveRef = useRef<RicelandConfig | null>(null);
  const [selectedMod, setSelectedMod] = useState<DockModule | null>(null);
  const [selectedMenuId, setSelectedMenuId] = useState<string>("start");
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
    dropBlock: (
      block: PanelBlock,
      side: "left" | "right" | "third",
      before?: PanelBlock
    ) => void;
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
        if (el.closest("[data-drop-stage]")) return "stage-bar";
        return null;
      }
      if (kind === "add_viz") {
        return el.closest("[data-drop-stage]") ? "stage-bar" : null;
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
        return tile?.dataset.dropTile ? `tile-${tile.dataset.dropTile}` : null;
      }
      const pin = el.closest("[data-drop-pin]") as HTMLElement | null;
      return pin?.dataset.dropPin ? `pin-${pin.dataset.dropPin}` : null;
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
        if (el.closest("[data-drop-stage]")) handlers.moveBarMod(cur.payload.id);
      } else if (cur.payload.kind === "add_viz") {
        if (el.closest("[data-drop-stage]")) handlers.enableViz();
      } else if (cur.payload.kind === "block") {
        const card = el.closest("[data-drop-card]") as HTMLElement | null;
        if (card?.dataset.dropCard && card.dataset.dropSide) {
          const target = card.dataset.dropCard as PanelBlock;
          const side = card.dataset.dropSide as "left" | "right" | "third";
          if (target !== cur.payload.id) handlers.dropBlock(cur.payload.id, side, target);
          return;
        }
        const col = el.closest("[data-drop-col]") as HTMLElement | null;
        if (col?.dataset.dropCol) {
          handlers.dropBlock(cur.payload.id, col.dataset.dropCol as "left" | "right" | "third");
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
    const syncExternal = () => {
      if (pendingSaveRef.current === null && saveTimerRef.current === null) {
        loadSnapshot();
      }
    };
    const onVis = () => {
      if (document.visibilityState === "visible") syncExternal();
    };
    window.addEventListener("focus", syncExternal);
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.removeEventListener("focus", syncExternal);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  const flashStatus = (msg: string, ms = 1200) => {
    setStatus(msg);
    setTimeout(() => setStatus(null), ms);
  };

  function persist(next: RicelandConfig, fromJson = false) {
    setConfig(next);
    setJsonText(JSON.stringify(next, null, 2));
    pendingSaveRef.current = next;
    if (saveTimerRef.current === null) {
      saveTimerRef.current = window.setTimeout(async () => {
        saveTimerRef.current = null;
        const latest = pendingSaveRef.current;
        pendingSaveRef.current = null;
        if (latest) {
          await invoke("save_config", { config: latest, fromJson });
          flashStatus("Saved");
        }
      }, 40);
    }
  }

  async function applyPreset(presetId: string) {
    const updated = await invoke<RicelandConfig>("apply_preset", { presetId });
    setConfig(updated);
    setJsonText(JSON.stringify(updated, null, 2));
    flashStatus("Theme applied");
  }

  async function applyBarPreset(presetId: string) {
    const updated = await invoke<RicelandConfig>("apply_bar_preset", { presetId });
    setConfig(updated);
    setJsonText(JSON.stringify(updated, null, 2));
    flashStatus("Bar updated");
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
    flashStatus("Defaults restored", 1500);
  }

  async function restartDock() {
    if (restartState === "restarting") return;
    setRestartState("restarting");
    try {
      await invoke<boolean>("restart_dock");
      await loadSnapshot();
      setRestartState("done");
      setTimeout(() => setRestartState("idle"), 1500);
    } catch {
      setRestartState("idle");
      flashStatus("Restart failed", 1800);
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
    setUpdateMsg(`Downloading v${updateInfo.latest_version}...`);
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
      await persist(parsed, true);
    } catch (e) {
      setJsonErr(String(e));
    }
  }

  if (!snap || !config) {
    return (
      <div className="flex h-screen items-center justify-center bg-[#0c0e15]/80 text-xs text-zinc-400 ring-1 ring-inset ring-white/[0.1]">
        Loading Riceland Studio...
      </div>
    );
  }

  const barOrder = normalizedOrder(config.layout.module_order);
  const setBarModVisible = (m: DockModule, val: boolean) => {
    const key = BAR_MODULE_META[m].toggleKey;
    persist({
      ...config,
      layout: { ...config.layout, module_order: barOrder, [key]: val },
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
      layout: { ...config.layout, module_order: order, [key]: true },
    });
  };

  const toggleMonitor = (deviceName: string) => {
    const disabled = config.multi_monitor.disabled_monitors;
    const nextDisabled = disabled.includes(deviceName)
      ? disabled.filter((d) => d !== deviceName)
      : [...disabled, deviceName];
    persist({
      ...config,
      multi_monitor: { ...config.multi_monitor, disabled_monitors: nextDisabled },
    });
  };

  const setVisualizerDisplayMode = (mode: VisualizerDisplayMode) => {
    const nextDisabled =
      mode === "primary_only"
        ? snap.monitors.filter((m) => !m.is_primary).map((m) => m.device_name)
        : [];
    persist({
      ...config,
      multi_monitor: {
        ...config.multi_monitor,
        visualizer_display_mode: mode,
        visualizer_disabled_monitors: nextDisabled,
      },
    });
  };

  const toggleMonitorVisualizer = (deviceName: string) => {
    const curMode = config.multi_monitor.visualizer_display_mode ?? "audio_display";
    const curDisabled = new Set(config.multi_monitor.visualizer_disabled_monitors ?? []);
    const effectiveOn = new Set(
      snap.monitors
        .filter((m) =>
          curMode === "primary_only"
            ? m.is_primary && !curDisabled.has(m.device_name)
            : !curDisabled.has(m.device_name)
        )
        .map((m) => m.device_name)
    );
    if (effectiveOn.has(deviceName)) effectiveOn.delete(deviceName);
    else effectiveOn.add(deviceName);

    const nextDisabled = snap.monitors
      .filter((m) => !effectiveOn.has(m.device_name))
      .map((m) => m.device_name);

    const primaryName = snap.monitors.find((m) => m.is_primary)?.device_name;
    let nextMode: VisualizerDisplayMode = curMode;
    if (curMode === "primary_only" && effectiveOn.size > 0) {
      const onlyPrimary =
        effectiveOn.size === 1 && primaryName !== undefined && effectiveOn.has(primaryName);
      if (!onlyPrimary) nextMode = "all_displays";
    } else if (
      curMode === "all_displays" &&
      snap.monitors.length > 1 &&
      effectiveOn.size === 1 &&
      primaryName !== undefined &&
      effectiveOn.has(primaryName)
    ) {
      nextMode = "primary_only";
    }

    persist({
      ...config,
      multi_monitor: {
        ...config.multi_monitor,
        visualizer_display_mode: nextMode,
        visualizer_disabled_monitors: nextDisabled,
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

  const dockMenus = config.dock_menus ?? [];
  const activeMenuLayout: ControlCenterLayoutConfig =
    selectedMenuId === "start"
      ? config.start_menu.layout ?? APPS_HUB_LAYOUT
      : selectedMenuId === "clock"
        ? config.control_center.layout
        : dockMenus.find((m) => m.id === selectedMenuId)?.layout ??
          config.control_center.layout;

  const enabledBlocks = activeMenuLayout.enabled_blocks ?? ALL_BLOCKS;

  const getVisualColumns = (): {
    left: PanelBlock[];
    right: PanelBlock[];
    third: PanelBlock[];
  } => {
    const enabledSet = new Set(enabledBlocks);
    if (activeMenuLayout.mode === "stack") {
      const ordered = [
        ...activeMenuLayout.stack_order.filter((b) => enabledSet.has(b)),
        ...enabledBlocks.filter((b) => !activeMenuLayout.stack_order.includes(b)),
      ];
      return { left: ordered, right: [], third: [] };
    }
    const left = activeMenuLayout.grid_left.filter((b) => enabledSet.has(b));
    const right = activeMenuLayout.grid_right.filter(
      (b) => enabledSet.has(b) && !left.includes(b)
    );
    const third = (activeMenuLayout.grid_third ?? []).filter(
      (b) => enabledSet.has(b) && !left.includes(b) && !right.includes(b)
    );
    for (const b of enabledBlocks) {
      if (!left.includes(b) && !right.includes(b) && !third.includes(b)) {
        if (left.length <= right.length) left.push(b);
        else right.push(b);
      }
    }
    return { left, right, third };
  };

  const commitLayoutForSelectedMenu = (nextLayout: ControlCenterLayoutConfig) => {
    if (selectedMenuId === "start") {
      persist({
        ...config,
        start_menu: { ...config.start_menu, layout: nextLayout },
      });
    } else if (selectedMenuId === "clock") {
      persist({
        ...config,
        control_center: { ...config.control_center, layout: nextLayout },
      });
    } else {
      persist({
        ...config,
        dock_menus: dockMenus.map((m) =>
          m.id === selectedMenuId ? { ...m, layout: nextLayout } : m
        ),
      });
    }
  };

  const commitColumns = (
    left: PanelBlock[],
    right: PanelBlock[],
    third: PanelBlock[],
    nextEnabled: PanelBlock[]
  ) => {
    const cleanLeft = left.filter((b) => nextEnabled.includes(b));
    const cleanRight = right.filter(
      (b) => nextEnabled.includes(b) && !cleanLeft.includes(b)
    );
    const cleanThird = third.filter(
      (b) =>
        nextEnabled.includes(b) && !cleanLeft.includes(b) && !cleanRight.includes(b)
    );
    const nonEmptyCount =
      (cleanLeft.length > 0 ? 1 : 0) +
      (cleanRight.length > 0 ? 1 : 0) +
      (cleanThird.length > 0 ? 1 : 0);
    const mode: PanelLayoutMode = nonEmptyCount >= 2 ? "grid2x2" : "stack";
    commitLayoutForSelectedMenu({
      mode,
      enabled_blocks: nextEnabled,
      stack_order: [...cleanLeft, ...cleanRight, ...cleanThird],
      grid_left: cleanLeft,
      grid_right: cleanRight,
      grid_third: cleanThird,
    });
  };

  const addDockMenu = (label: string, icon: MenuButtonIcon) => {
    const id =
      "menu-" +
      label
        .trim()
        .toLowerCase()
        .replace(/[^a-z0-9]+/g, "-") +
      "-" +
      Date.now().toString(36).slice(-4);
    const nextBtn: DockMenuButton = {
      id,
      label,
      icon,
      layout: {
        mode: "stack",
        enabled_blocks: ["usage", "tray"],
        stack_order: ["usage", "tray"],
        grid_left: ["usage"],
        grid_right: ["tray"],
        grid_third: [],
      },
    };
    persist({ ...config, dock_menus: [...dockMenus, nextBtn] });
    setSelectedMenuId(id);
  };

  const removeDockMenu = (id: string) => {
    persist({ ...config, dock_menus: dockMenus.filter((m) => m.id !== id) });
    if (selectedMenuId === id) setSelectedMenuId("start");
  };

  const updateDockMenu = (
    id: string,
    patch: Partial<Pick<DockMenuButton, "label" | "icon">>
  ) => {
    persist({
      ...config,
      dock_menus: dockMenus.map((m) => (m.id === id ? { ...m, ...patch } : m)),
    });
  };

  const applyAppsHubPreset = (hideSeparateIcons: boolean) => {
    persist({
      ...config,
      layout: hideSeparateIcons
        ? {
            ...config.layout,
            show_start: true,
            show_usage: false,
            show_tray_button: false,
          }
        : config.layout,
      start_menu: {
        ...config.start_menu,
        layout: APPS_HUB_LAYOUT,
      },
    });
  };

  const disableBlock = (block: PanelBlock) => {
    const { left, right, third } = getVisualColumns();
    commitColumns(
      left.filter((b) => b !== block),
      right.filter((b) => b !== block),
      third.filter((b) => b !== block),
      enabledBlocks.filter((b) => b !== block)
    );
  };

  const enableBlock = (block: PanelBlock) => {
    if (enabledBlocks.includes(block)) return;
    const { left, right, third } = getVisualColumns();
    const nextEnabled = [...enabledBlocks, block];
    if (left.length === 0) {
      commitColumns([block], right, third, nextEnabled);
    } else if (right.length === 0 || right.length < 3) {
      commitColumns(left, [...right, block], third, nextEnabled);
    } else {
      commitColumns(left, right, [...third, block], nextEnabled);
    }
  };

  const dropBlockIntoColumn = (
    block: PanelBlock,
    side: "left" | "right" | "third",
    beforeBlock?: PanelBlock
  ) => {
    const { left, right, third } = getVisualColumns();
    const nextEnabled = enabledBlocks.includes(block)
      ? enabledBlocks
      : [...enabledBlocks, block];
    const nextLeft = left.filter((b) => b !== block);
    const nextRight = right.filter((b) => b !== block);
    const nextThird = third.filter((b) => b !== block);

    const insertInto = (arr: PanelBlock[]) => {
      if (beforeBlock && arr.includes(beforeBlock)) {
        arr.splice(arr.indexOf(beforeBlock), 0, block);
      } else {
        arr.push(block);
      }
    };

    if (side === "left") insertInto(nextLeft);
    else if (side === "right") insertInto(nextRight);
    else insertInto(nextThird);

    commitColumns(nextLeft, nextRight, nextThird, nextEnabled);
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
        cur.splice(toIdx >= 0 ? toIdx : cur.length, 0, fromId);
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
      persist({ ...config, layout: { ...config.layout, show_visualizer: true } }),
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
        custom_toggles: config.control_center.custom_toggles.filter((t) => t.id !== id),
      },
    });
  };

  const triggerPreviewVolume = (delta: number) => {
    setPreviewVol((v) => Math.max(0, Math.min(100, v + delta)));
    setPreviewVolVisible(true);
    if (volTimerRef.current) window.clearTimeout(volTimerRef.current);
    volTimerRef.current = window.setTimeout(() => setPreviewVolVisible(false), 1400);
  };

  const onClickBarMod = (m: DockModule) => {
    if (suppressClickRef.current) return;
    setSelectedMod(m);
    if (m === "start") {
      setSelectedMenuId("start");
      setActiveTab("control_center");
    } else if (m === "clock") {
      setSelectedMenuId("clock");
      setActiveTab("control_center");
    } else if (m === "pinned_apps") {
      setActiveTab("pinned");
    } else {
      setActiveTab("style");
    }
  };

  const onClickCustomMenu = (id: string) => {
    if (suppressClickRef.current) return;
    setSelectedMenuId(id);
    setActiveTab("control_center");
  };

  const bgHex = toRgb6(config.appearance.background_color);
  const accentHex = toRgb6(config.appearance.accent_color);
  const { left: leftCols, right: rightCols, third: thirdCols } = getVisualColumns();

  return (
    <div
      className={`flex h-screen flex-col overflow-hidden text-zinc-100 ring-1 ring-inset ring-white/[0.11] ${
        activeDrag?.moved ? "cursor-grabbing select-none" : ""
      }`}
      style={
        {
          background: `radial-gradient(880px circle at 50% -18%, ${hexWithAlpha(accentHex, 0.14)}, transparent 58%), ${hexWithAlpha(bgHex, 0.8)}`,
          "--rl-accent": accentHex,
          "--rl-accent-soft": hexWithAlpha(accentHex, 0.18),
          "--rl-accent-border": hexWithAlpha(accentHex, 0.62),
        } as React.CSSProperties
      }
    >
      {activeDrag?.moved && (
        <div
          className="pointer-events-none fixed z-50 flex items-center gap-1.5 rounded-lg border bg-[#0f1118]/95 px-3 py-1.5 text-xs font-medium text-zinc-100 shadow-2xl backdrop-blur-md"
          style={{
            left: activeDrag.x + 12,
            top: activeDrag.y + 12,
            borderColor: hexWithAlpha(accentHex, 0.65),
          }}
        >
          <GripVertical className="h-3.5 w-3.5" style={{ color: accentHex }} />
          <span>{activeDrag.payload.label}</span>
        </div>
      )}

      <TitleBar
        activeTab={activeTab}
        setActiveTab={setActiveTab}
        enabled={config.enabled}
        onToggleEnabled={() => persist({ ...config, enabled: !config.enabled })}
        confirmReset={confirmReset}
        onReset={handleResetDefaults}
        restartState={restartState}
        onRestart={restartDock}
        status={status}
        accentHex={accentHex}
      />

      {activeTab === "pinned" ? (
        <PinnedView
          config={config}
          persist={persist}
          onShowPinnedBlock={() => setBarModVisible("pinned_apps", true)}
          activeDrag={activeDrag}
          dragOverZone={dragOverZone}
          startDrag={startDrag}
          newName={newName}
          setNewName={setNewName}
          newPath={newPath}
          setNewPath={setNewPath}
          newArgs={newArgs}
          setNewArgs={setNewArgs}
          onAddPinned={addPinned}
        />
      ) : activeTab === "json" ? (
        <JsonView
          configPath={snap.config_path}
          jsonText={jsonText}
          setJsonText={setJsonText}
          jsonErr={jsonErr}
          onRevert={() => setJsonText(JSON.stringify(config, null, 2))}
          onApply={applyJson}
        />
      ) : (
        <main className="flex-1 overflow-y-auto px-6 py-5">
          <div className="mx-auto max-w-4xl space-y-6">
            {activeTab === "style" && (
              <>
                <LiveStage
                  config={config}
                  barOrder={barOrder}
                  stageMode={stageMode}
                  setStageMode={setStageMode}
                  stageHovered={stageHovered}
                  setStageHovered={setStageHovered}
                  previewVol={previewVol}
                  previewVolVisible={previewVolVisible}
                  onPreviewVolume={triggerPreviewVolume}
                  selectedMod={selectedMod}
                  onClickBarMod={onClickBarMod}
                  onClickCustomMenu={onClickCustomMenu}
                  activeDrag={activeDrag}
                  dragOverZone={dragOverZone}
                  startDrag={startDrag}
                  suppressClickRef={suppressClickRef}
                  setBarModVisible={setBarModVisible}
                  onToggleVisualizer={(val) =>
                    persist({
                      ...config,
                      layout: { ...config.layout, show_visualizer: val },
                    })
                  }
                />
                <AppearanceView
                  config={config}
                  presets={snap.presets}
                  setStageMode={setStageMode}
                  persist={persist}
                  applyPreset={applyPreset}
                  applyBarPreset={applyBarPreset}
                />
              </>
            )}
            {activeTab === "control_center" && (
              <ControlCenterView
                config={config}
                selectedMenuId={selectedMenuId}
                setSelectedMenuId={setSelectedMenuId}
                onAddDockMenu={addDockMenu}
                onRemoveDockMenu={removeDockMenu}
                onUpdateDockMenu={updateDockMenu}
                onApplyAppsHubPreset={applyAppsHubPreset}
                leftCols={leftCols}
                rightCols={rightCols}
                thirdCols={thirdCols}
                enabledBlocks={enabledBlocks}
                activeDrag={activeDrag}
                dragOverZone={dragOverZone}
                startDrag={startDrag}
                suppressClickRef={suppressClickRef}
                disableBlock={disableBlock}
                enableBlock={enableBlock}
                toggleBuiltinTile={toggleBuiltinTile}
                removeCustomToggle={removeCustomToggle}
                customLabel={customLabel}
                setCustomLabel={setCustomLabel}
                customCmd={customCmd}
                setCustomCmd={setCustomCmd}
                customArgs={customArgs}
                setCustomArgs={setCustomArgs}
                addCustomToggle={addCustomToggle}
              />
            )}
            {activeTab === "displays" && (
              <DisplaysView
                config={config}
                monitors={snap.monitors}
                persist={persist}
                onToggleMonitor={toggleMonitor}
                onToggleMonitorViz={toggleMonitorVisualizer}
                onSetVizMode={setVisualizerDisplayMode}
              />
            )}
            {activeTab === "system" && (
              <SystemView
                config={config}
                persist={persist}
                updateInfo={updateInfo}
                updateState={updateState}
                updateMsg={updateMsg}
                onCheckUpdates={checkUpdates}
                onInstallUpdate={runUpdateInstall}
              />
            )}
          </div>
        </main>
      )}
    </div>
  );
}
