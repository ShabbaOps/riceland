import type React from "react";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AudioLines, RefreshCw, RotateCcw } from "lucide-react";
import type { RicelandConfig, SystemSnapshot, UpdateCheckResult, VisualizerDisplayMode, WindowFilterMode } from "../types";

function Choice<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: [T, string][];
  onChange: (v: T) => void;
}) {
  return (
    <div className="set-row" role="radiogroup" aria-label={label}>
      <span>{label}</span>
      <div className="choice">
        {options.map(([id, name]) => (
          <button key={id} role="radio" aria-checked={value === id} onClick={() => onChange(id)}>
            {name}
          </button>
        ))}
      </div>
    </div>
  );
}

function Switch({ label, on, onChange }: { label: string; on: boolean; onChange: (v: boolean) => void }) {
  return (
    <button className="set-row" role="switch" aria-checked={on} onClick={() => onChange(!on)}>
      <span>{label}</span>
      <i className="switch" />
    </button>
  );
}

export function SettingsPage({
  snap,
  config,
  persist,
  run,
  reload,
}: {
  snap: SystemSnapshot;
  config: RicelandConfig;
  persist: (next: RicelandConfig) => void;
  run: (command: string) => Promise<void>;
  reload: () => Promise<void>;
}) {
  const { layout, multi_monitor: mm } = config;
  const [update, setUpdate] = useState<UpdateCheckResult | null>(null);
  const [note, setNote] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [armed, setArmed] = useState(false);

  useEffect(() => {
    if (!armed) return;
    const t = window.setTimeout(() => setArmed(false), 3000);
    return () => window.clearTimeout(t);
  }, [armed]);

  const setLayout = (patch: Partial<RicelandConfig["layout"]>) =>
    persist({ ...config, layout: { ...layout, ...patch } });
  const setMonitors = (patch: Partial<RicelandConfig["multi_monitor"]>) =>
    persist({ ...config, multi_monitor: { ...mm, ...patch } });
  const flip = (list: string[], name: string) =>
    list.includes(name) ? list.filter((n) => n !== name) : [...list, name];
  const task = async (name: string, work: () => Promise<void>) => {
    setBusy(name);
    setNote("");
    try {
      await work();
    } catch (e) {
      setNote(e instanceof Error ? e.message : String(e));
    } finally {
      setBusy(null);
    }
  };

  const minX = Math.min(...snap.monitors.map((m) => m.left));
  const minY = Math.min(...snap.monitors.map((m) => m.top));
  const spanX = Math.max(1, ...snap.monitors.map((m) => m.left + m.width - minX));
  const spanY = Math.max(1, ...snap.monitors.map((m) => m.top + m.height - minY));
  const scale = Math.min(620 / spanX, 210 / spanY);
  const pct = (v: number, of: number): string => `${(v / of) * 100}%`;
  const wavesOn = (name: string, primary: boolean) =>
    layout.show_visualizer &&
    !mm.visualizer_disabled_monitors.includes(name) &&
    (mm.visualizer_display_mode !== "primary_only" || primary);

  const toggleWaves = (name: string) => {
    const on = new Set(snap.monitors.filter((m) => wavesOn(m.device_name, m.is_primary)).map((m) => m.device_name));
    if (on.has(name)) on.delete(name);
    else on.add(name);
    persist({
      ...config,
      layout: { ...layout, show_visualizer: true },
      multi_monitor: {
        ...mm,
        visualizer_display_mode:
          mm.visualizer_display_mode === "primary_only" ? "all_displays" : mm.visualizer_display_mode,
        visualizer_disabled_monitors: snap.monitors.map((m) => m.device_name).filter((n) => !on.has(n)),
      },
    });
  };

  return (
    <main className="settings">
      <div className="screens" style={{ width: spanX * scale, height: spanY * scale } as React.CSSProperties}>
        {snap.monitors.map((m) => {
          const on = !mm.disabled_monitors.includes(m.device_name);
          const waves = on && wavesOn(m.device_name, m.is_primary);
          const name = m.device_name.replace("\\\\.\\", "");
          return (
            <div
              key={m.device_name}
              className="screen"
              data-on={on}
              style={{
                left: pct(m.left - minX, spanX),
                top: pct(m.top - minY, spanY),
                width: pct(m.width, spanX),
                height: pct(m.height, spanY),
              }}
            >
              <button
                aria-pressed={on}
                aria-label={`Dock on ${name}`}
                title={`${name}, ${m.width} × ${m.height}`}
                onClick={() => setMonitors({ disabled_monitors: flip(mm.disabled_monitors, m.device_name) })}
              >
                <b>{name.replace(/\D/g, "") || name}</b>
                <i />
              </button>
              {on && (
                <button
                  className="screen-waves"
                  aria-pressed={waves}
                  aria-label={`Audio waves on ${name}`}
                  title="Audio waves"
                  onClick={() => toggleWaves(m.device_name)}
                >
                  <AudioLines size={17} />
                </button>
              )}
            </div>
          );
        })}
      </div>

      <section>
        <Choice<WindowFilterMode | "auto">
          label="Show windows on"
          value={mm.window_filter_mode ?? "auto"}
          options={[
            ["auto", "Like Windows"],
            ["all_displays", "Every screen"],
            ["primary_all_secondary_local", "Main and own"],
            ["per_display", "Own screen"],
          ]}
          onChange={(v) => setMonitors({ window_filter_mode: v === "auto" ? null : v })}
        />
        <Choice<VisualizerDisplayMode>
          label="Audio waves"
          value={mm.visualizer_display_mode}
          options={[
            ["audio_display", "Where it plays"],
            ["all_displays", "Every screen"],
            ["primary_only", "Main screen"],
          ]}
          onChange={(v) => setMonitors({ visualizer_display_mode: v, visualizer_disabled_monitors: [] })}
        />
        <Choice<"accent" | "dock">
          label="Audio wave colour"
          value={layout.waves_match_dock ? "dock" : "accent"}
          options={[
            ["accent", "Accent"],
            ["dock", "Dock"],
          ]}
          onChange={(v) => setLayout({ waves_match_dock: v === "dock" })}
        />
      </section>

      <section>
        <Choice<"dock" | "icon">
          label="Centre menus on"
          value={layout.center_menus_on_icon ? "icon" : "dock"}
          options={[
            ["dock", "Dock"],
            ["icon", "Their icon"],
          ]}
          onChange={(v) => setLayout({ center_menus_on_icon: v === "icon" })}
        />
        <Switch label="Hide in full screen" on={layout.hide_dock_in_fullscreen} onChange={(v) => setLayout({ hide_dock_in_fullscreen: v })} />
        <Switch label="Hide waves in full screen" on={layout.hide_visualizer_in_fullscreen} onChange={(v) => setLayout({ hide_visualizer_in_fullscreen: v })} />
        <Switch label="Update automatically" on={config.auto_update} onChange={(v) => persist({ ...config, auto_update: v })} />
      </section>

      <footer>
        {update?.update_available ? (
          <button
            className="btn"
            disabled={busy !== null}
            onClick={() =>
              task("install", async () => {
                await invoke("install_update", {
                  setupName: update.setup_name,
                  setupUrl: update.setup_url,
                  sumsUrl: update.sums_url,
                });
              })
            }
          >
            Install {update.latest_version}
          </button>
        ) : (
          <button
            className="btn"
            disabled={busy !== null}
            onClick={() =>
              task("check", async () => {
                const res = await invoke<UpdateCheckResult>("check_for_updates");
                setUpdate(res);
                if (!res.update_available) setNote(`${res.current_version} is the latest`);
              })
            }
          >
            Check for updates
          </button>
        )}
        <button
          className="btn"
          disabled={busy !== null}
          onClick={() =>
            task("restart", async () => {
              await invoke("restart_dock");
              await reload();
            })
          }
        >
          <RefreshCw size={15} className={busy === "restart" ? "spin" : ""} /> Restart dock
        </button>
        <button className="btn" data-armed={armed} onClick={() => (armed ? (setArmed(false), run("reset_defaults")) : setArmed(true))}>
          <RotateCcw size={15} /> {armed ? "Reset everything?" : "Reset"}
        </button>
        <span role="status">{note}</span>
      </footer>
    </main>
  );
}
