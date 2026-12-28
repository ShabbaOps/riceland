import type React from "react";
import { RefreshCw, ShieldCheck } from "lucide-react";
import type { RicelandConfig, UpdateCheckResult } from "../types";
import { toRgb6 } from "../lib/studio";
import { GlassPanel, SectionTitle, Toggle } from "./UiPrimitives";

function VisualSettingCard({
  title,
  desc,
  checked,
  accent,
  onToggle,
  graphic,
}: {
  title: string;
  desc: string;
  checked: boolean;
  accent: string;
  onToggle: () => void;
  graphic: React.ReactNode;
}) {
  return (
    <div
      role="button"
      tabIndex={0}
      onClick={onToggle}
      onKeyDown={(e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          onToggle();
        }
      }}
      className={`group flex cursor-pointer flex-col gap-3 rounded-xl border p-3 text-left transition active:scale-[0.99] ${
        checked
          ? "border-[var(--rl-accent-border)] bg-white/[0.09] shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
          : "border-white/[0.08] bg-black/28 hover:border-white/[0.18] hover:bg-white/[0.05]"
      }`}
    >
      <div
        className="relative flex h-20 items-center justify-center overflow-hidden rounded-lg border border-white/[0.07] bg-black/45 p-2"
        style={{
          backgroundImage: checked
            ? `radial-gradient(circle at 50% 100%, ${accent}24, transparent 70%)`
            : undefined,
        }}
      >
        {graphic}
      </div>
      <div className="flex items-start justify-between gap-2.5">
        <div className="min-w-0">
          <div className="text-xs font-medium text-zinc-100">{title}</div>
          <div className="mt-0.5 text-[11px] leading-snug text-zinc-400">
            {desc}
          </div>
        </div>
        <div
          onClick={(e) => e.stopPropagation()}
          className="shrink-0 pt-0.5"
        >
          <Toggle checked={checked} onChange={onToggle} />
        </div>
      </div>
    </div>
  );
}

export function SystemView({
  config,
  persist,
  updateInfo,
  updateState,
  updateMsg,
  onCheckUpdates,
  onInstallUpdate,
}: {
  config: RicelandConfig;
  persist: (next: RicelandConfig) => void;
  updateInfo: UpdateCheckResult | null;
  updateState: "idle" | "checking" | "installing" | "error";
  updateMsg: string | null;
  onCheckUpdates: () => void;
  onInstallUpdate: () => void;
}) {
  const accent = toRgb6(config.appearance.accent_color);

  return (
    <div className="space-y-6">
      <section>
        <SectionTitle title="Behavior & Full-Screen" />
        <div className="grid grid-cols-2 gap-3">
          <VisualSettingCard
            title="Gesture pill auto-collapse"
            desc="Collapses to a slim pill and morphs open on hover."
            checked={config.layout.hover_expand}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hover_expand: !config.layout.hover_expand,
                },
              })
            }
            graphic={
              <div className="flex h-full w-full flex-col items-center justify-end gap-1.5 pb-1">
                <div className="flex items-center gap-1 rounded-md border border-white/15 bg-white/[0.08] px-2.5 py-1 opacity-80">
                  <span className="h-2.5 w-2.5 rounded-xs bg-white/30" />
                  <span
                    className="h-2.5 w-2.5 rounded-xs"
                    style={{ background: accent }}
                  />
                  <span className="h-2.5 w-2.5 rounded-xs bg-white/30" />
                  <span className="h-2.5 w-2.5 rounded-xs bg-white/25" />
                </div>
                <div
                  className="h-1.5 rounded-full transition-all"
                  style={{
                    width: config.layout.hover_expand ? 44 : 84,
                    background: config.layout.hover_expand
                      ? accent
                      : "rgba(255,255,255,0.22)",
                  }}
                />
              </div>
            }
          />

          <VisualSettingCard
            title="Replace Windows Start key"
            desc="Win tap opens Riceland Start; Win+shortcuts stay untouched."
            checked={config.start_menu.replace_win_key}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                start_menu: {
                  ...config.start_menu,
                  replace_win_key: !config.start_menu.replace_win_key,
                },
              })
            }
            graphic={
              <div className="flex items-center gap-3">
                <div
                  className="flex h-9 w-9 items-center justify-center rounded-lg border font-mono text-[11px] font-semibold"
                  style={{
                    borderColor: config.start_menu.replace_win_key
                      ? accent
                      : "rgba(255,255,255,0.18)",
                    background: config.start_menu.replace_win_key
                      ? `${accent}22`
                      : "rgba(255,255,255,0.05)",
                    color: config.start_menu.replace_win_key
                      ? "#fff"
                      : "#a1a1aa",
                  }}
                >
                  Win
                </div>
                <div className="h-px w-4 bg-white/25" />
                <div className="grid grid-cols-3 gap-1 rounded-lg border border-white/15 bg-white/[0.08] p-1.5">
                  {Array.from({ length: 6 }).map((_, idx) => (
                    <span
                      key={idx}
                      className="h-2.5 w-2.5 rounded-xs"
                      style={{
                        background:
                          idx === 1 && config.start_menu.replace_win_key
                            ? accent
                            : "rgba(255,255,255,0.28)",
                      }}
                    />
                  ))}
                </div>
              </div>
            }
          />

          <VisualSettingCard
            title="Hide native Windows taskbar"
            desc="Keeps primary and secondary Windows taskbars hidden."
            checked={config.hide_native_taskbar}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                hide_native_taskbar: !config.hide_native_taskbar,
              })
            }
            graphic={
              <div className="relative flex h-14 w-32 flex-col justify-end overflow-hidden rounded-md border border-white/15 bg-white/[0.04]">
                <div className="mx-auto mb-1.5 flex items-center gap-1 rounded-full border border-white/20 bg-white/[0.1] px-2.5 py-0.5">
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ background: accent }}
                  />
                  <span className="h-1.5 w-4 rounded-full bg-white/35" />
                </div>
                {!config.hide_native_taskbar && (
                  <div className="h-2.5 w-full border-t border-white/15 bg-zinc-500/40" />
                )}
              </div>
            }
          />

          <VisualSettingCard
            title="Full-screen work area"
            desc="Removes the bottom taskbar gap for maximized apps."
            checked={config.layout.fullscreen_work_area}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  fullscreen_work_area: !config.layout.fullscreen_work_area,
                },
              })
            }
            graphic={
              <div className="relative flex h-14 w-32 flex-col overflow-hidden rounded-md border border-white/15 bg-black/40 p-1">
                <div
                  className="w-full rounded-sm border transition-all"
                  style={{
                    height: config.layout.fullscreen_work_area ? "100%" : "72%",
                    borderColor: config.layout.fullscreen_work_area
                      ? `${accent}88`
                      : "rgba(255,255,255,0.2)",
                    background: config.layout.fullscreen_work_area
                      ? `${accent}18`
                      : "rgba(255,255,255,0.06)",
                  }}
                />
              </div>
            }
          />

          <VisualSettingCard
            title="Hide bar in full-screen"
            desc="Auto-hides the bar during full-screen videos and games."
            checked={config.layout.hide_dock_in_fullscreen}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hide_dock_in_fullscreen:
                    !config.layout.hide_dock_in_fullscreen,
                },
              })
            }
            graphic={
              <div className="relative flex h-14 w-32 items-center justify-center overflow-hidden rounded-md border border-white/15 bg-gradient-to-br from-indigo-500/20 to-fuchsia-500/15">
                <div className="h-0 w-0 border-y-[5px] border-l-[9px] border-y-transparent border-l-white/75" />
                <div
                  className="absolute bottom-1 h-1.5 w-12 rounded-full transition-opacity"
                  style={{
                    background: accent,
                    opacity: config.layout.hide_dock_in_fullscreen ? 0.16 : 0.9,
                  }}
                />
              </div>
            }
          />

          <VisualSettingCard
            title="Smooth animations"
            desc="Animates dock morphing, icon hover, and menu pop-ups."
            checked={config.layout.animations ?? true}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  animations: !(config.layout.animations ?? true),
                },
              })
            }
            graphic={
              <div className="flex h-full w-full flex-col items-center justify-end gap-2 pb-1">
                <div
                  className="flex h-8 w-20 items-center justify-center rounded-lg border transition-all"
                  style={{
                    borderColor:
                      config.layout.animations ?? true
                        ? `${accent}88`
                        : "rgba(255,255,255,0.16)",
                    background:
                      config.layout.animations ?? true
                        ? `${accent}1e`
                        : "rgba(255,255,255,0.05)",
                    transform:
                      config.layout.animations ?? true
                        ? "translateY(-2px)"
                        : "translateY(0px)",
                  }}
                >
                  <div className="flex items-end gap-1">
                    {[6, 10, 14].map((h, i) => (
                      <span
                        key={i}
                        className="w-1.5 rounded-full"
                        style={{
                          height: h,
                          background:
                            config.layout.animations ?? true
                              ? accent
                              : "rgba(255,255,255,0.28)",
                          opacity: 0.45 + i * 0.25,
                        }}
                      />
                    ))}
                  </div>
                </div>
                <div
                  className="h-1.5 w-14 rounded-full"
                  style={{
                    background:
                      config.layout.animations ?? true
                        ? accent
                        : "rgba(255,255,255,0.22)",
                  }}
                />
              </div>
            }
          />

          <VisualSettingCard
            title="Hide audio waves in full-screen"
            desc="Hides wave bars on any monitor running full-screen."
            checked={config.layout.hide_visualizer_in_fullscreen}
            accent={accent}
            onToggle={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hide_visualizer_in_fullscreen:
                    !config.layout.hide_visualizer_in_fullscreen,
                },
              })
            }
            graphic={
              <div className="relative flex h-14 w-32 items-end justify-center gap-1 overflow-hidden rounded-md border border-white/15 bg-black/45 px-3 pb-1.5">
                {[30, 62, 84, 52, 92, 68, 40, 72, 48].map((h, i) => (
                  <span
                    key={i}
                    className="w-1.5 rounded-t-xs transition-opacity"
                    style={{
                      height: `${Math.round(h * 0.45)}%`,
                      background: accent,
                      opacity: config.layout.hide_visualizer_in_fullscreen
                        ? 0.2
                        : 0.85,
                    }}
                  />
                ))}
              </div>
            }
          />
        </div>
      </section>

      <section>
        <SectionTitle title="Updates & Hotkey" />
        <GlassPanel className="divide-y divide-white/[0.06]">
          <div
            role="button"
            tabIndex={0}
            onClick={() =>
              persist({ ...config, auto_update: !config.auto_update })
            }
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                persist({ ...config, auto_update: !config.auto_update });
              }
            }}
            className="flex cursor-pointer items-center justify-between gap-3 px-4 py-3 transition hover:bg-white/[0.03]"
          >
            <div className="flex items-center gap-3">
              <div
                className="flex h-8 w-8 items-center justify-center rounded-lg border"
                style={{
                  borderColor: config.auto_update
                    ? `${accent}66`
                    : "rgba(255,255,255,0.1)",
                  background: config.auto_update
                    ? `${accent}18`
                    : "rgba(255,255,255,0.04)",
                  color: config.auto_update ? accent : "#a1a1aa",
                }}
              >
                <ShieldCheck className="h-4 w-4" />
              </div>
              <div>
                <div className="text-xs font-medium text-zinc-100">
                  Automatic updates
                </div>
                <div className="text-[11px] text-zinc-400">
                  Installs verified GitHub Releases in the background.
                </div>
              </div>
            </div>
            <div onClick={(e) => e.stopPropagation()}>
              <Toggle
                checked={config.auto_update}
                onChange={(v) => persist({ ...config, auto_update: v })}
              />
            </div>
          </div>

          <div className="flex items-center justify-between px-4 py-3">
            <div className="flex items-center gap-2 text-xs text-zinc-300">
              <span>{updateMsg ?? "v0.2.7"}</span>
              <span className="text-zinc-600">·</span>
              <span className="flex items-center gap-1">
                {["Ctrl", "Alt", "Shift", "R"].map((k) => (
                  <kbd
                    key={k}
                    className="rounded border border-white/[0.12] bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10px] text-zinc-300"
                  >
                    {k}
                  </kbd>
                ))}
              </span>
            </div>
            <div className="flex items-center gap-2">
              {updateInfo?.update_available && (
                <button
                  onClick={onInstallUpdate}
                  disabled={updateState === "installing"}
                  className="rounded-lg border border-[var(--rl-accent-border)] bg-[var(--rl-accent-soft)] px-3 py-1 text-xs font-medium text-white transition hover:brightness-110 disabled:opacity-50"
                >
                  {updateState === "installing"
                    ? "Updating..."
                    : `Install v${updateInfo.latest_version}`}
                </button>
              )}
              <button
                onClick={onCheckUpdates}
                disabled={
                  updateState === "checking" || updateState === "installing"
                }
                className="flex items-center gap-1.5 rounded-lg border border-white/[0.09] bg-white/[0.05] px-3 py-1 text-xs text-zinc-100 transition hover:bg-white/[0.1] disabled:opacity-50"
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
        </GlassPanel>
      </section>
    </div>
  );
}
