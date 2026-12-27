import { Check } from "lucide-react";
import type { PresetInfo, RicelandConfig } from "../types";
import { toRgb6, type StageMode } from "../lib/studio";
import { GlassPanel, SectionTitle, SliderRow, SwatchChip } from "./UiPrimitives";

export function AppearanceView({
  config,
  presets,
  setStageMode,
  persist,
  applyPreset,
  applyBarPreset,
}: {
  config: RicelandConfig;
  presets: PresetInfo[];
  setStageMode: (m: StageMode) => void;
  persist: (next: RicelandConfig) => void;
  applyPreset: (id: string) => void;
  applyBarPreset: (id: string) => void;
}) {
  const accentHex = toRgb6(config.appearance.accent_color);
  const dockOpacity = Math.max(0, Math.min(1, config.appearance.dock_opacity ?? 0.94));
  const barOpacity = Math.max(0, Math.min(1, config.appearance.bar_opacity ?? 0.86));
  const barPreset = config.appearance.bar_preset ?? "match";

  return (
    <div className="space-y-6">
      <section>
        <SectionTitle title="Dock Themes" />
        <div className="grid grid-cols-6 gap-2">
          {presets.map((p) => {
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
                className={`group flex flex-col gap-1.5 rounded-xl border p-2 text-left transition active:scale-[0.97] ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.11] shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                    : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                }`}
              >
                <div className="flex h-8 items-center justify-center rounded-lg border border-white/[0.06] bg-black/40">
                  <div
                    className="flex items-center gap-0.5 rounded border px-1.5 py-1"
                    style={{ background: pBg, borderColor: pBorder }}
                  >
                    <span className="h-2 w-2 rounded-xs" style={{ background: pSurf }} />
                    <span className="h-2 w-2 rounded-xs" style={{ background: pAcc }} />
                    <span className="h-2 w-3 rounded-xs" style={{ background: pSurf }} />
                  </div>
                </div>
                <div className="flex items-center justify-between gap-1">
                  <span className="truncate text-[11px] font-medium text-zinc-200">
                    {p.name}
                  </span>
                  {active && (
                    <Check
                      className="h-3 w-3 shrink-0"
                      style={{ color: accentHex }}
                    />
                  )}
                </div>
              </button>
            );
          })}
        </div>
      </section>

      <section>
        <SectionTitle title="Bar Themes" />
        <div className="flex flex-wrap gap-1.5">
          <button
            onClick={() => {
              setStageMode("pill");
              applyBarPreset("match");
            }}
            className={`flex items-center gap-2 rounded-full border px-3 py-1 text-[11px] font-medium transition active:scale-[0.97] ${
              barPreset === "match"
                ? "border-[var(--rl-accent-border)] bg-white/[0.12] text-white"
                : "border-white/[0.08] bg-black/25 text-zinc-300 hover:border-white/20 hover:bg-white/[0.06]"
            }`}
          >
            <span
              className="h-2 w-5 rounded-full"
              style={{ background: accentHex }}
            />
            <span>Match Dock</span>
          </button>
          {presets.map((p) => {
            const active = barPreset === p.id;
            return (
              <button
                key={p.id}
                onClick={() => {
                  setStageMode("pill");
                  applyBarPreset(p.id);
                }}
                className={`flex items-center gap-2 rounded-full border px-3 py-1 text-[11px] font-medium transition active:scale-[0.97] ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.12] text-white"
                    : "border-white/[0.08] bg-black/25 text-zinc-300 hover:border-white/20 hover:bg-white/[0.06]"
                }`}
              >
                <span
                  className="h-2 w-5 rounded-full"
                  style={{ background: toRgb6(p.accent) }}
                />
                <span>{p.name}</span>
              </button>
            );
          })}
        </div>
      </section>

      <div className="grid grid-cols-2 gap-5">
        <section>
          <SectionTitle title="Dock Geometry & Palette" />
          <GlassPanel className="divide-y divide-white/[0.06]">
            <SliderRow
              label="Dock opacity"
              value={Math.round(dockOpacity * 100)}
              min={0}
              max={100}
              step={2}
              suffix="%"
              onChange={(v) => {
                setStageMode("expanded");
                persist({
                  ...config,
                  appearance: { ...config.appearance, dock_opacity: v / 100 },
                });
              }}
            />
            <SliderRow
              label="Dock height"
              value={config.layout.height}
              min={36}
              max={64}
              step={2}
              suffix="px"
              onChange={(v) => {
                setStageMode("expanded");
                persist({ ...config, layout: { ...config.layout, height: v } });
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
            <div className="grid grid-cols-3 gap-1.5 p-3">
              <SwatchChip
                label="Bg"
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
              <SwatchChip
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
              <SwatchChip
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
              <SwatchChip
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
              <SwatchChip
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
              <SwatchChip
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
          </GlassPanel>
        </section>

        <section>
          <SectionTitle title="Bar Geometry & Tint" />
          <GlassPanel className="divide-y divide-white/[0.06]">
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
                  appearance: { ...config.appearance, bar_opacity: v / 100 },
                });
              }}
            />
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
            <div className="flex items-center justify-between gap-2 p-3">
              <div className="flex-1">
                <SwatchChip
                  label="Custom Bar Color"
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
                  className="rounded-lg border border-white/[0.1] bg-white/[0.06] px-2.5 py-1.5 text-[11px] font-medium text-zinc-200 transition hover:bg-white/[0.12]"
                >
                  Match Dock
                </button>
              )}
            </div>
          </GlassPanel>
        </section>
      </div>
    </div>
  );
}
