import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowDown,
  ArrowLeftRight,
  ArrowUp,
  Check,
  Plus,
  RefreshCw,
  Trash2,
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

const BLOCK_META: Record<PanelBlock, { title: string; sub: string }> = {
  controls: { title: "Controls", sub: "Volume, audio output, quick toggles" },
  notifications: { title: "Notifications", sub: "Live alerts, dismiss & clear all" },
  calendar: { title: "Calendar", sub: "Month grid & quick navigation" },
};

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

  const setPanelMode = (mode: PanelLayoutMode) => {
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        layout: { ...config.control_center.layout, mode },
      },
    });
  };

  const moveStackBlock = (idx: number, delta: -1 | 1) => {
    const order = [...config.control_center.layout.stack_order];
    const target = idx + delta;
    if (target < 0 || target >= order.length) return;
    [order[idx], order[target]] = [order[target], order[idx]];
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        layout: { ...config.control_center.layout, stack_order: order },
      },
    });
  };

  const swapGridColumn = (block: PanelBlock) => {
    const left = [...config.control_center.layout.grid_left];
    const right = [...config.control_center.layout.grid_right];
    const inLeft = left.includes(block);
    if (inLeft) {
      if (left.length <= 1) return;
      const nextLeft = left.filter((b) => b !== block);
      const nextRight = [...right, block];
      persist({
        ...config,
        control_center: {
          ...config.control_center,
          layout: {
            ...config.control_center.layout,
            grid_left: nextLeft,
            grid_right: nextRight,
          },
        },
      });
    } else {
      if (right.length <= 1) return;
      const nextRight = right.filter((b) => b !== block);
      const nextLeft = [...left, block];
      persist({
        ...config,
        control_center: {
          ...config.control_center,
          layout: {
            ...config.control_center.layout,
            grid_left: nextLeft,
            grid_right: nextRight,
          },
        },
      });
    }
  };

  const flipGridOrder = (side: "left" | "right") => {
    const col =
      side === "left"
        ? [...config.control_center.layout.grid_left]
        : [...config.control_center.layout.grid_right];
    if (col.length < 2) return;
    col.reverse();
    persist({
      ...config,
      control_center: {
        ...config.control_center,
        layout: {
          ...config.control_center.layout,
          ...(side === "left" ? { grid_left: col } : { grid_right: col }),
        },
      },
    });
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

  const moveBuiltinTile = (id: string, delta: -1 | 1) => {
    const cur = [...config.control_center.enabled_tiles];
    const idx = cur.indexOf(id);
    const target = idx + delta;
    if (idx < 0 || target < 0 || target >= cur.length) return;
    [cur[idx], cur[target]] = [cur[target], cur[idx]];
    persist({
      ...config,
      control_center: { ...config.control_center, enabled_tiles: cur },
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
    <div className="flex h-screen flex-col bg-[#18181b] text-[#e4e4e7]">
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

              <Section title="Bar Modules">
                <Row
                  label="Music widget in dock"
                  desc="Cover-backed inline playback controls (right-click pill for full Music Card)."
                >
                  <Toggle
                    checked={config.layout.show_media}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, show_media: v },
                      })
                    }
                  />
                </Row>
                <Row
                  label="Audio wave bars"
                  desc="Live sound wave equalizer bars above the dock reacting to system audio."
                >
                  <Toggle
                    checked={config.layout.show_visualizer}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, show_visualizer: v },
                      })
                    }
                  />
                </Row>
                <Row
                  label="AI usage limits (5h / 7d)"
                  desc="Shows 5-hour and weekly usage for running Claude, Antigravity, or Codex."
                >
                  <Toggle
                    checked={config.layout.show_usage}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, show_usage: v },
                      })
                    }
                  />
                </Row>
                <Row
                  label="System tray button (⌃)"
                  desc="Opens your Windows system tray icons on click."
                >
                  <Toggle
                    checked={config.layout.show_tray_button}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, show_tray_button: v },
                      })
                    }
                  />
                </Row>
                <Row label="Clock" desc="Shows current time on the right side of the bar.">
                  <Toggle
                    checked={config.layout.show_clock}
                    onChange={(v) =>
                      persist({
                        ...config,
                        layout: { ...config.layout, show_clock: v },
                      })
                    }
                  />
                </Row>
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
                    {updateMsg ?? "Current version: v0.2.0"}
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

          {tab === "control_center" && (
            <div className="max-w-xl space-y-6">
              <Section title="Panel Block Layout">
                <div className="flex gap-2">
                  {(
                    [
                      ["grid2x2", "2 × 2 Grid (Stretched Side)"],
                      ["stack", "1 × 3 Vertical Stack"],
                    ] as [PanelLayoutMode, string][]
                  ).map(([mode, label]) => (
                    <button
                      key={mode}
                      onClick={() => setPanelMode(mode)}
                      className={`flex-1 rounded-md border px-3 py-2 text-xs font-medium transition ${
                        config.control_center.layout.mode === mode
                          ? "border-zinc-300 bg-[#27272a] text-white"
                          : "border-[#2c2c31] bg-[#1c1c20] text-zinc-400 hover:text-zinc-200"
                      }`}
                    >
                      {label}
                    </button>
                  ))}
                </div>

                {config.control_center.layout.mode === "stack" ? (
                  <div className="space-y-2 pt-1">
                    {config.control_center.layout.stack_order.map((blk, i) => (
                      <div
                        key={blk}
                        className="flex items-center justify-between rounded-md border border-[#2c2c31] bg-[#1c1c20] px-3 py-2.5"
                      >
                        <div>
                          <div className="text-xs font-medium text-zinc-100">
                            {BLOCK_META[blk].title}
                          </div>
                          <div className="text-[11px] text-zinc-500">
                            {BLOCK_META[blk].sub}
                          </div>
                        </div>
                        <div className="flex items-center gap-1">
                          <button
                            onClick={() => moveStackBlock(i, -1)}
                            disabled={i === 0}
                            className="rounded border border-[#323238] bg-[#222226] p-1 text-zinc-300 disabled:opacity-30 hover:bg-[#2a2a30]"
                          >
                            <ArrowUp className="h-3.5 w-3.5" />
                          </button>
                          <button
                            onClick={() => moveStackBlock(i, 1)}
                            disabled={
                              i ===
                              config.control_center.layout.stack_order.length - 1
                            }
                            className="rounded border border-[#323238] bg-[#222226] p-1 text-zinc-300 disabled:opacity-30 hover:bg-[#2a2a30]"
                          >
                            <ArrowDown className="h-3.5 w-3.5" />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                ) : (
                  <div className="space-y-2 pt-1">
                    <div className="flex justify-end">
                      <button
                        onClick={() =>
                          persist({
                            ...config,
                            control_center: {
                              ...config.control_center,
                              layout: {
                                ...config.control_center.layout,
                                grid_left: config.control_center.layout.grid_right,
                                grid_right: config.control_center.layout.grid_left,
                              },
                            },
                          })
                        }
                        className="flex items-center gap-1 rounded border border-[#323238] bg-[#222226] px-2.5 py-1 text-[11px] text-zinc-300 hover:bg-[#2a2a30]"
                      >
                        <ArrowLeftRight className="h-3 w-3" />
                        Swap left / right columns
                      </button>
                    </div>
                    <div className="grid grid-cols-2 gap-2.5">
                    {(["left", "right"] as const).map((side) => {
                      const blocks =
                        side === "left"
                          ? config.control_center.layout.grid_left
                          : config.control_center.layout.grid_right;
                      const stretched = blocks.length === 1;
                      return (
                        <div
                          key={side}
                          className="flex flex-col gap-2 rounded-lg border border-[#2c2c31] bg-[#141416] p-2.5"
                        >
                          <div className="flex items-center justify-between px-0.5">
                            <span className="text-[11px] font-medium uppercase tracking-wide text-zinc-500">
                              {side === "left" ? "Left Column" : "Right Column"}
                            </span>
                            {blocks.length === 2 && (
                              <button
                                onClick={() => flipGridOrder(side)}
                                className="text-[11px] text-zinc-400 hover:text-zinc-200"
                              >
                                Flip top/bottom
                              </button>
                            )}
                          </div>
                          {blocks.map((blk) => (
                            <div
                              key={blk}
                              className={`flex flex-col justify-between rounded-md border border-[#323238] bg-[#1e1e24] p-3 ${
                                stretched ? "min-h-[144px]" : "min-h-[68px]"
                              }`}
                            >
                              <div className="flex items-start justify-between gap-2">
                                <div>
                                  <div className="text-xs font-medium text-zinc-100">
                                    {BLOCK_META[blk].title}
                                  </div>
                                  <div className="text-[11px] text-zinc-500">
                                    {stretched
                                      ? "Full height (2× stacked)"
                                      : BLOCK_META[blk].sub}
                                  </div>
                                </div>
                                {!stretched && (
                                  <button
                                    onClick={() => swapGridColumn(blk)}
                                    title="Move to other column"
                                    className="rounded border border-[#3a3a42] bg-[#25252b] p-1 text-zinc-300 hover:bg-[#303038]"
                                  >
                                    <ArrowLeftRight className="h-3.5 w-3.5" />
                                  </button>
                                )}
                              </div>
                            </div>
                          ))}
                        </div>
                      );
                    })}
                    </div>
                  </div>
                )}
              </Section>

              <Section title="Quick Toggles">
                <div className="space-y-1.5">
                  {BUILTIN_TILES.map((t) => {
                    const enabled = config.control_center.enabled_tiles.includes(
                      t.id
                    );
                    const idx = config.control_center.enabled_tiles.indexOf(t.id);
                    return (
                      <div
                        key={t.id}
                        className="flex items-center justify-between rounded-md border border-[#2c2c31] bg-[#1c1c20] px-3 py-2"
                      >
                        <div>
                          <div className="text-xs font-medium text-zinc-100">
                            {t.label}
                          </div>
                          <div className="text-[11px] text-zinc-500">
                            {t.desc}
                          </div>
                        </div>
                        <div className="flex items-center gap-2">
                          {enabled && (
                            <div className="flex items-center gap-1">
                              <button
                                onClick={() => moveBuiltinTile(t.id, -1)}
                                disabled={idx <= 0}
                                className="rounded border border-[#323238] bg-[#222226] p-1 text-zinc-300 disabled:opacity-30 hover:bg-[#2a2a30]"
                              >
                                <ArrowUp className="h-3 w-3" />
                              </button>
                              <button
                                onClick={() => moveBuiltinTile(t.id, 1)}
                                disabled={
                                  idx ===
                                  config.control_center.enabled_tiles.length - 1
                                }
                                className="rounded border border-[#323238] bg-[#222226] p-1 text-zinc-300 disabled:opacity-30 hover:bg-[#2a2a30]"
                              >
                                <ArrowDown className="h-3 w-3" />
                              </button>
                            </div>
                          )}
                          <Toggle
                            checked={enabled}
                            onChange={() => toggleBuiltinTile(t.id)}
                          />
                        </div>
                      </div>
                    );
                  })}
                </div>
              </Section>

              <Section title="Custom Quick Toggles">
                {config.control_center.custom_toggles.length > 0 && (
                  <div className="space-y-1.5">
                    {config.control_center.custom_toggles.map((ct) => (
                      <div
                        key={ct.id}
                        className="flex items-center justify-between rounded-md border border-[#2c2c31] bg-[#1c1c20] px-3 py-2"
                      >
                        <div className="min-w-0">
                          <div className="text-xs font-medium text-zinc-100">
                            {ct.label}
                          </div>
                          <div className="truncate text-[11px] text-zinc-500">
                            {ct.command} {ct.args}
                          </div>
                        </div>
                        <button
                          onClick={() => removeCustomToggle(ct.id)}
                          className="rounded border border-[#323238] bg-[#222226] p-1.5 text-zinc-400 hover:text-rose-400"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                        </button>
                      </div>
                    ))}
                  </div>
                )}

                <div className="grid grid-cols-3 gap-2 pt-1">
                  <input
                    value={customLabel}
                    onChange={(e) => setCustomLabel(e.target.value)}
                    placeholder="Label (e.g. VPN)"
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
          )}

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
                  {config.pinned_apps.map((app) => (
                    <div
                      key={app.id}
                      className="flex items-center justify-between rounded-md border border-[#2c2c31] bg-[#1c1c20] px-3 py-2"
                    >
                      <div className="min-w-0 pr-3">
                        <p className="truncate text-xs font-medium text-zinc-100">
                          {app.name}
                        </p>
                        <p className="truncate text-[11px] text-zinc-500">
                          {app.path} {app.args}
                        </p>
                      </div>
                      <button
                        onClick={() =>
                          persist({
                            ...config,
                            pinned_apps: config.pinned_apps.filter(
                              (p) => p.id !== app.id
                            ),
                          })
                        }
                        className="rounded border border-[#323238] px-2 py-1 text-[11px] text-zinc-400 hover:text-zinc-100"
                      >
                        Remove
                      </button>
                    </div>
                  ))}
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
