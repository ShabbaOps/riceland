import { Check } from "lucide-react";
import type { PresetInfo, RicelandConfig } from "../types";
import { toRgb6, type StageMode } from "../lib/studio";
import {
  GlassPanel,
  SectionTitle,
  SettingRow,
  SliderRow,
  SwatchChip,
  Toggle,
} from "./UiPrimitives";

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
        <SectionTitle
          title="Bar Themes"
          right={
            <span className="text-[11px] text-zinc-500">
              Collapsed gesture pill tint & glow
            </span>
          }
        />
        <div className="grid grid-cols-6 gap-2">
          <button
            onClick={() => {
              setStageMode("pill");
              applyBarPreset("match");
            }}
            className={`group flex flex-col gap-1.5 rounded-xl border p-2 text-left transition active:scale-[0.97] ${
              barPreset === "match"
                ? "border-[var(--rl-accent-border)] bg-white/[0.11] shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
            }`}
          >
            <div className="relative flex h-8 items-end justify-center overflow-hidden rounded-lg border border-white/[0.06] bg-gradient-to-b from-slate-900/90 via-indigo-950/50 to-black/80 pb-1.5">
              <span
                className="h-1.5 w-10 rounded-full"
                style={{
                  background: accentHex,
                  boxShadow: `0 0 10px ${accentHex}aa`,
                }}
              />
            </div>
            <div className="flex items-center justify-between gap-1">
              <span className="truncate text-[11px] font-medium text-zinc-200">
                Match Dock
              </span>
              {barPreset === "match" && (
                <Check
                  className="h-3 w-3 shrink-0"
                  style={{ color: accentHex }}
                />
              )}
            </div>
          </button>
          {presets.map((p) => {
            const active = barPreset === p.id;
            const pAcc = toRgb6(p.accent);
            const pBg = toRgb6(p.background);
            return (
              <button
                key={p.id}
                onClick={() => {
                  setStageMode("pill");
                  applyBarPreset(p.id);
                }}
                className={`group flex flex-col gap-1.5 rounded-xl border p-2 text-left transition active:scale-[0.97] ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.11] shadow-[inset_0_1px_0_rgba(255,255,255,0.14)]"
                    : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                }`}
              >
                <div
                  className="relative flex h-8 items-end justify-center overflow-hidden rounded-lg border border-white/[0.06] pb-1.5"
                  style={{
                    background: `linear-gradient(180deg, ${pBg}aa 0%, #090b10 100%)`,
                  }}
                >
                  <span
                    className="h-1.5 w-10 rounded-full"
                    style={{
                      background: pAcc,
                      boxShadow: `0 0 10px ${pAcc}99`,
                    }}
                  />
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

      <div className="grid grid-cols-2 gap-5">
        <section>
          <SectionTitle title="Dock Geometry & Palette" />
          <GlassPanel className="divide-y divide-white/[0.06]">
            <div className="p-3">
              <div
                className="relative flex h-24 items-end justify-center overflow-hidden rounded-xl border border-white/[0.08]"
                style={{
                  background:
                    "radial-gradient(circle at 20% 20%, rgba(137,180,250,0.22), transparent 55%), radial-gradient(circle at 82% 25%, rgba(203,166,247,0.18), transparent 55%), linear-gradient(180deg, #111522 0%, #090b11 100%)",
                }}
              >
                <div
                  className="flex items-center gap-1.5 border px-2.5 backdrop-blur-md transition-all duration-150"
                  style={{
                    height: `${Math.max(26, Math.min(54, Math.round(config.layout.height * 0.82)))}px`,
                    marginBottom: `${Math.max(4, Math.min(18, Math.round(config.layout.margin_bottom * 0.75)))}px`,
                    borderRadius: `${config.layout.corner_radius}px`,
                    backgroundColor: toRgb6(config.appearance.background_color),
                    opacity: Math.max(0.18, dockOpacity),
                    borderColor: toRgb6(config.appearance.border_color),
                    boxShadow: "0 8px 24px rgba(0,0,0,0.45)",
                  }}
                >
                  {[0, 1, 2, 3, 4].map((idx) => {
                    const sz = Math.max(12, Math.min(30, Math.round(config.layout.icon_size * 0.75)));
                    return (
                      <div
                        key={idx}
                        className="relative flex items-center justify-center rounded-md transition-all duration-150"
                        style={{
                          width: `${sz}px`,
                          height: `${sz}px`,
                          background:
                            idx === 1
                              ? accentHex
                              : toRgb6(config.appearance.surface_color),
                        }}
                      >
                        {idx === 1 && (
                          <span
                            className="absolute -bottom-1 h-0.5 w-2.5 rounded-full"
                            style={{ background: accentHex }}
                          />
                        )}
                      </div>
                    );
                  })}
                </div>
                <span className="absolute right-2 top-1.5 rounded bg-black/45 px-1.5 py-0.5 text-[9px] font-medium text-zinc-300">
                  {config.layout.height}px · r{config.layout.corner_radius} · {Math.round(dockOpacity * 100)}%
                </span>
              </div>
            </div>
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
            <SettingRow
              label="Pinned / open gap"
              desc="Show a divider between pinned and unpinned apps"
              onClick={() => {
                setStageMode("expanded");
                persist({
                  ...config,
                  layout: {
                    ...config.layout,
                    show_pinned_divider: !(config.layout.show_pinned_divider ?? true),
                  },
                });
              }}
            >
              <Toggle
                checked={config.layout.show_pinned_divider ?? true}
                onChange={(v) => {
                  setStageMode("expanded");
                  persist({
                    ...config,
                    layout: { ...config.layout, show_pinned_divider: v },
                  });
                }}
              />
            </SettingRow>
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
            <div className="p-3">
              <div
                className="relative flex h-24 items-end justify-center overflow-hidden rounded-xl border border-white/[0.08]"
                style={{
                  background:
                    "radial-gradient(circle at 25% 25%, rgba(148,226,213,0.16), transparent 55%), radial-gradient(circle at 75% 25%, rgba(137,180,250,0.18), transparent 55%), linear-gradient(180deg, #111522 0%, #090b11 100%)",
                }}
              >
                <div
                  className="pointer-events-none absolute inset-x-0 bottom-0 border-t border-dashed transition-all duration-150"
                  style={{
                    height: `${Math.max(12, Math.min(54, config.layout.hover_threshold + 10))}px`,
                    borderColor: `${accentHex}70`,
                    background: `linear-gradient(180deg, ${accentHex}16 0%, ${accentHex}05 100%)`,
                  }}
                />
                <div
                  className="relative z-10 mb-2 rounded-full transition-all duration-150"
                  style={{
                    width: `${Math.max(36, Math.min(180, Math.round(config.layout.collapsed_width * 0.56)))}px`,
                    height: `${Math.max(4, Math.min(12, config.layout.collapsed_height))}px`,
                    backgroundColor: toRgb6(
                      config.appearance.bar_color ??
                        presets.find((p) => p.id === barPreset)?.accent ??
                        config.appearance.accent_color,
                    ),
                    opacity: Math.max(0.18, barOpacity),
                    boxShadow: `0 0 14px ${toRgb6(
                      config.appearance.bar_color ??
                        presets.find((p) => p.id === barPreset)?.accent ??
                        config.appearance.accent_color,
                    )}88`,
                  }}
                />
                <span className="absolute left-2 top-1.5 rounded bg-black/45 px-1.5 py-0.5 text-[9px] font-medium text-zinc-300">
                  Hover zone {config.layout.hover_threshold}px
                </span>
                <span className="absolute right-2 top-1.5 rounded bg-black/45 px-1.5 py-0.5 text-[9px] font-medium text-zinc-300">
                  {config.layout.collapsed_width}×{config.layout.collapsed_height}px · {Math.round(barOpacity * 100)}%
                </span>
              </div>
            </div>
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
