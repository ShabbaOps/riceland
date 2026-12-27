import { AudioLines, Check } from "lucide-react";
import type {
  MonitorSummary,
  RicelandConfig,
  VisualizerDisplayMode,
} from "../types";
import {
  FILTER_OPTIONS,
  toRgb6,
  VIZ_DISPLAY_OPTIONS,
} from "../lib/studio";
import { SectionTitle } from "./UiPrimitives";

export function DisplaysView({
  config,
  monitors,
  persist,
  onToggleMonitor,
  onToggleMonitorViz,
  onSetVizMode,
}: {
  config: RicelandConfig;
  monitors: MonitorSummary[];
  persist: (next: RicelandConfig) => void;
  onToggleMonitor: (deviceName: string) => void;
  onToggleMonitorViz: (deviceName: string) => void;
  onSetVizMode: (mode: VisualizerDisplayMode) => void;
}) {
  const accentHex = toRgb6(config.appearance.accent_color);
  const bgHex = toRgb6(config.appearance.background_color);
  const borderHex = toRgb6(config.appearance.border_color);
  const vizMode = config.multi_monitor.visualizer_display_mode ?? "audio_display";

  return (
    <div className="space-y-6">
      <section>
        <SectionTitle
          title="Displays"
          right={
            <span className="text-[11px] text-zinc-500">
              Click display for bar · Waves pill for audio bars
            </span>
          }
        />
        <MonitorMap
          monitors={monitors}
          disabledMonitors={config.multi_monitor.disabled_monitors}
          vizDisabledMonitors={
            config.multi_monitor.visualizer_disabled_monitors ?? []
          }
          vizMode={vizMode}
          showVisualizer={config.layout.show_visualizer}
          accent={accentHex}
          bg={bgHex}
          border={borderHex}
          onToggle={onToggleMonitor}
          onToggleViz={onToggleMonitorViz}
        />
      </section>

      <section>
        <SectionTitle title="Audio Waves Display Mode" />
        <div className="grid grid-cols-3 gap-2.5">
          {VIZ_DISPLAY_OPTIONS.map((opt) => {
            const active = vizMode === opt.id;
            const leftWaves = opt.id !== "primary_only";
            const rightWaves = true;
            return (
              <button
                key={opt.id}
                onClick={() => onSetVizMode(opt.id)}
                className={`flex flex-col gap-2 rounded-xl border p-3 text-left transition active:scale-[0.98] ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.11] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                    : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                }`}
              >
                <div className="flex h-12 items-center justify-center gap-2 rounded-lg border border-white/[0.06] bg-black/40 px-2">
                  {[
                    { show: leftWaves, main: false },
                    { show: rightWaves, main: true },
                  ].map((scr, idx) => (
                    <div
                      key={idx}
                      className="flex h-8 w-12 flex-col items-center justify-end gap-0.5 rounded border p-1"
                      style={{
                        borderColor:
                          active && scr.show
                            ? `${accentHex}88`
                            : "rgba(255,255,255,0.14)",
                        background: "rgba(255,255,255,0.03)",
                      }}
                    >
                      {scr.show && (
                        <div className="flex items-end gap-0.5">
                          {[4, 8, 6, 9, 5].map((bh, bi) => (
                            <span
                              key={bi}
                              className="w-1 rounded-t-xs"
                              style={{
                                height: bh,
                                background: active ? accentHex : "#71717a",
                              }}
                            />
                          ))}
                        </div>
                      )}
                      <span className="h-0.5 w-6 rounded-full bg-white/25" />
                    </div>
                  ))}
                </div>
                <div>
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-zinc-100">
                      {opt.title}
                    </span>
                    {active && (
                      <Check
                        className="h-3.5 w-3.5"
                        style={{ color: accentHex }}
                      />
                    )}
                  </div>
                  <div className="mt-0.5 text-[11px] leading-snug text-zinc-400">
                    {opt.desc}
                  </div>
                </div>
              </button>
            );
          })}
        </div>
      </section>

      <section>
        <SectionTitle title="Window Filtering" />
        <div className="grid grid-cols-2 gap-2.5">
          {FILTER_OPTIONS.map((opt) => {
            const active =
              (config.multi_monitor.window_filter_mode ?? "auto") === opt.id;
            const leftDots =
              opt.id === "per_display"
                ? [accentHex, "#60a5fa"]
                : [accentHex, "#60a5fa", "#f472b6"];
            const rightDots =
              opt.id === "all_displays" || opt.id === "auto"
                ? [accentHex, "#60a5fa", "#f472b6"]
                : ["#f472b6"];
            return (
              <button
                key={opt.id}
                onClick={() =>
                  persist({
                    ...config,
                    multi_monitor: {
                      ...config.multi_monitor,
                      window_filter_mode: opt.id === "auto" ? null : opt.id,
                    },
                  })
                }
                className={`flex flex-col gap-2 rounded-xl border p-3 text-left transition active:scale-[0.98] ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.11] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                    : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                }`}
              >
                <div className="flex h-12 items-center justify-center gap-3 rounded-lg border border-white/[0.06] bg-black/40 px-3">
                  {[leftDots, rightDots].map((dots, idx) => (
                    <div
                      key={idx}
                      className="flex h-8 w-16 flex-col items-center justify-end rounded border border-white/15 bg-white/[0.03] pb-1"
                    >
                      <div className="flex items-center gap-1 rounded-full bg-white/[0.08] px-1.5 py-0.5">
                        {dots.map((col, di) => (
                          <span
                            key={di}
                            className="h-1.5 w-1.5 rounded-full"
                            style={{ background: col }}
                          />
                        ))}
                      </div>
                    </div>
                  ))}
                </div>
                <div>
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-zinc-100">
                      {opt.title}
                    </span>
                    {active && (
                      <Check
                        className="h-3.5 w-3.5"
                        style={{ color: accentHex }}
                      />
                    )}
                  </div>
                  <div className="mt-0.5 text-[11px] text-zinc-400">
                    {opt.desc}
                  </div>
                </div>
              </button>
            );
          })}
        </div>
      </section>
    </div>
  );
}

function MonitorMap({
  monitors,
  disabledMonitors,
  vizDisabledMonitors,
  vizMode,
  showVisualizer,
  accent,
  bg,
  border,
  onToggle,
  onToggleViz,
}: {
  monitors: MonitorSummary[];
  disabledMonitors: string[];
  vizDisabledMonitors: string[];
  vizMode: VisualizerDisplayMode;
  showVisualizer: boolean;
  accent: string;
  bg: string;
  border: string;
  onToggle: (deviceName: string) => void;
  onToggleViz: (deviceName: string) => void;
}) {
  if (monitors.length === 0) {
    return (
      <div className="rounded-xl border border-white/[0.08] bg-black/25 p-6 text-center text-xs text-zinc-400">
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
  const boxW = 760;
  const boxH = 228;
  const pad = 16;
  const scale = Math.min((boxW - pad * 2) / spanW, (boxH - pad * 2) / spanH);
  const usedW = spanW * scale;
  const usedH = spanH * scale;
  const offX = (boxW - usedW) * 0.5;
  const offY = (boxH - usedH) * 0.5;

  return (
    <div
      className="relative flex w-full items-center justify-center overflow-hidden rounded-xl border border-white/[0.08] bg-black/30"
      style={{
        height: boxH,
        backgroundImage:
          "radial-gradient(rgba(255,255,255,0.05) 1px, transparent 1px)",
        backgroundSize: "14px 14px",
      }}
    >
      <div className="relative h-full max-w-full" style={{ width: boxW }}>
        {monitors.map((m) => {
          const enabled = !disabledMonitors.includes(m.device_name);
          const vizOnScreen =
            !vizDisabledMonitors.includes(m.device_name) &&
            (vizMode !== "primary_only" || m.is_primary);
          const vizLive = showVisualizer && enabled && vizOnScreen;
          const x = offX + (m.left - minX) * scale;
          const y = offY + (m.top - minY) * scale;
          const w = Math.max(24, m.width * scale - 6);
          const h = Math.max(24, m.height * scale - 6);
          const compact = w < 105 || h < 76;
          return (
            <div
              key={m.device_name}
              role="button"
              tabIndex={0}
              onClick={() => onToggle(m.device_name)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onToggle(m.device_name);
                }
              }}
              className={`absolute flex cursor-pointer flex-col items-center justify-between overflow-hidden rounded-lg border p-1.5 transition ${
                enabled
                  ? "border-[var(--rl-accent-border)] bg-white/[0.08] shadow-md hover:bg-white/[0.11]"
                  : "border-dashed border-rose-400/50 bg-rose-500/10 opacity-80 hover:opacity-100"
              }`}
              style={{ left: x + 3, top: y + 3, width: w, height: h }}
            >
              <div className="flex w-full items-center justify-between gap-1 text-[10px]">
                <span className="truncate font-semibold text-zinc-100">
                  {m.device_name.replace("\\\\.\\", "")}
                </span>
                {m.is_primary && (
                  <span className="shrink-0 rounded bg-white/[0.12] px-1 text-[9px] text-zinc-200">
                    Main
                  </span>
                )}
              </div>
              {!compact && (
                <div className="truncate text-[10px] text-zinc-400">
                  {m.width} × {m.height} · {Math.round((m.dpi / 96) * 100)}%
                </div>
              )}
              <div className="flex w-full flex-col items-center gap-1 pb-0.5">
                {enabled ? (
                  <>
                    <button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        onToggleViz(m.device_name);
                      }}
                      className={`flex max-w-full items-center gap-1 rounded-full border px-1.5 py-0.5 text-[9px] font-medium transition ${
                        vizLive
                          ? "border-[var(--rl-accent-border)] bg-[var(--rl-accent-soft)] text-white"
                          : "border-white/[0.09] bg-black/35 text-zinc-400 hover:border-white/25 hover:text-zinc-200"
                      }`}
                    >
                      <AudioLines className="h-2.5 w-2.5 shrink-0" />
                      {w >= 86 && (
                        <span className="truncate">
                          {vizOnScreen
                            ? vizMode === "audio_display"
                              ? "Auto"
                              : "Waves On"
                            : "Waves Off"}
                        </span>
                      )}
                    </button>
                    <div
                      className="h-1.5 w-10 max-w-[75%] rounded-full border"
                      style={{ background: bg, borderColor: border }}
                    >
                      <div
                        className="mx-auto mt-[1px] h-0.5 w-1/2 rounded-full"
                        style={{ background: accent }}
                      />
                    </div>
                  </>
                ) : (
                  <span className="truncate rounded bg-rose-500/20 px-1.5 py-0.5 text-[9px] font-medium text-rose-300">
                    {compact ? "Off" : "Off · Click to Enable"}
                  </span>
                )}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
