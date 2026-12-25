import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type {
  Alignment,
  RicelandConfig,
  SystemSnapshot,
  WindowFilterMode,
} from "./types";

type Tab = "general" | "theme" | "displays" | "pinned" | "json";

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

  const [newName, setNewName] = useState("");
  const [newPath, setNewPath] = useState("");
  const [newArgs, setNewArgs] = useState("");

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
    await invoke("restart_dock");
    setStatus("Restarted");
    setTimeout(() => {
      setStatus(null);
      loadSnapshot();
    }, 600);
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

  return (
    <div className="flex h-screen flex-col bg-[#18181b] text-[#e4e4e7]">
      {/* Plain Header */}
      <header className="flex items-center justify-between border-b border-[#27272a] bg-[#141416] px-5 py-3">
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
            className="rounded-md border border-[#323238] bg-[#222226] px-3 py-1 text-xs text-zinc-200 hover:bg-[#2a2a30]"
          >
            Restart
          </button>
        </div>
      </header>

      <div className="flex flex-1 overflow-hidden">
        {/* Plain Sidebar */}
        <aside className="flex w-44 flex-col justify-between border-r border-[#27272a] bg-[#141416] p-2.5">
          <nav className="space-y-0.5">
            {(
              [
                ["general", "General"],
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

        {/* Content */}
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

              <Section title="Bar Modules">
                <Row
                  label="Music widget in dock"
                  desc="Cover-backed inline playback controls (click ⌃ for full Music Card)."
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
                  label="PSP audio wave bars"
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
