import { RefreshCw } from "lucide-react";
import type { RicelandConfig, UpdateCheckResult } from "../types";
import { GlassPanel, SectionTitle, SettingRow, Toggle } from "./UiPrimitives";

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
  return (
    <div className="space-y-6">
      <section>
        <SectionTitle title="Behavior & Full-Screen" />
        <GlassPanel className="divide-y divide-white/[0.06]">
          <SettingRow
            label="Gesture pill auto-collapse"
            desc="Collapses to a slim bottom bar and morphs open on hover."
            onClick={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hover_expand: !config.layout.hover_expand,
                },
              })
            }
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
          </SettingRow>

          <SettingRow
            label="Replace Windows Start key"
            desc="Win tap opens Riceland Start; Win+shortcuts stay untouched."
            onClick={() =>
              persist({
                ...config,
                start_menu: {
                  ...config.start_menu,
                  replace_win_key: !config.start_menu.replace_win_key,
                },
              })
            }
          >
            <Toggle
              checked={config.start_menu.replace_win_key}
              onChange={(v) =>
                persist({
                  ...config,
                  start_menu: { ...config.start_menu, replace_win_key: v },
                })
              }
            />
          </SettingRow>

          <SettingRow
            label="Hide native Windows taskbar"
            desc="Keeps primary and secondary native taskbars hidden."
            onClick={() =>
              persist({
                ...config,
                hide_native_taskbar: !config.hide_native_taskbar,
              })
            }
          >
            <Toggle
              checked={config.hide_native_taskbar}
              onChange={(v) => persist({ ...config, hide_native_taskbar: v })}
            />
          </SettingRow>

          <SettingRow
            label="Full-screen work area"
            desc="Removes the bottom taskbar gap for maximized apps."
            onClick={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  fullscreen_work_area: !config.layout.fullscreen_work_area,
                },
              })
            }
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
          </SettingRow>

          <SettingRow
            label="Hide bar in full-screen"
            desc="Hides the bar during full-screen videos and games."
            onClick={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hide_dock_in_fullscreen:
                    !config.layout.hide_dock_in_fullscreen,
                },
              })
            }
          >
            <Toggle
              checked={config.layout.hide_dock_in_fullscreen}
              onChange={(v) =>
                persist({
                  ...config,
                  layout: { ...config.layout, hide_dock_in_fullscreen: v },
                })
              }
            />
          </SettingRow>

          <SettingRow
            label="Hide audio waves in full-screen"
            desc="Hides wave bars on any screen running a full-screen app."
            onClick={() =>
              persist({
                ...config,
                layout: {
                  ...config.layout,
                  hide_visualizer_in_fullscreen:
                    !config.layout.hide_visualizer_in_fullscreen,
                },
              })
            }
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
          </SettingRow>
        </GlassPanel>
      </section>

      <section>
        <SectionTitle title="Updates & Hotkey" />
        <GlassPanel className="divide-y divide-white/[0.06]">
          <SettingRow
            label="Automatic updates"
            desc="Installs verified GitHub Releases in the background."
            onClick={() =>
              persist({ ...config, auto_update: !config.auto_update })
            }
          >
            <Toggle
              checked={config.auto_update}
              onChange={(v) => persist({ ...config, auto_update: v })}
            />
          </SettingRow>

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
