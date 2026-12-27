import type React from "react";
import {
  Activity,
  AudioLines,
  ChevronUp,
  LayoutGrid,
  Play,
  Plus,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";
import type { DockModule, RicelandConfig } from "../types";
import {
  ALL_BAR_MODULES,
  BAR_MODULE_META,
  hexWithAlpha,
  moduleGroup,
  SAMPLE_WAVE_HEIGHTS,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
  type StageMode,
} from "../lib/studio";

import { renderMenuButtonIcon } from "./ControlCenterView";

export function LiveStage({
  config,
  barOrder,
  stageMode,
  setStageMode,
  stageHovered,
  setStageHovered,
  previewVol,
  previewVolVisible,
  onPreviewVolume,
  selectedMod,
  onClickBarMod,
  onClickCustomMenu,
  activeDrag,
  dragOverZone,
  startDrag,
  suppressClickRef,
  setBarModVisible,
  onToggleVisualizer,
}: {
  config: RicelandConfig;
  barOrder: DockModule[];
  stageMode: StageMode;
  setStageMode: (m: StageMode) => void;
  stageHovered: boolean;
  setStageHovered: (h: boolean) => void;
  previewVol: number;
  previewVolVisible: boolean;
  onPreviewVolume: (delta: number) => void;
  selectedMod: DockModule | null;
  onClickBarMod: (m: DockModule) => void;
  onClickCustomMenu: (id: string) => void;
  activeDrag: ActiveDrag | null;
  dragOverZone: string | null;
  startDrag: (e: React.PointerEvent, payload: DragPayload) => void;
  suppressClickRef: React.MutableRefObject<boolean>;
  setBarModVisible: (m: DockModule, val: boolean) => void;
  onToggleVisualizer: (val: boolean) => void;
}) {
  const bgHex = toRgb6(config.appearance.background_color);
  const surfHex = toRgb6(config.appearance.surface_color);
  const borderHex = toRgb6(config.appearance.border_color);
  const accentHex = toRgb6(config.appearance.accent_color);
  const textHex = toRgb6(config.appearance.text_color);
  const hoverHex = toRgb6(config.appearance.hover_pill_color);
  const dockOpacity = Math.max(0, Math.min(1, config.appearance.dock_opacity ?? 0.94));
  const barOpacity = Math.max(0, Math.min(1, config.appearance.bar_opacity ?? 0.86));
  const barColorHex = config.appearance.bar_color
    ? toRgb6(config.appearance.bar_color)
    : accentHex;
  const effBorderAlpha = dockOpacity <= 0.03 ? 0 : Math.min(1, dockOpacity / 0.35);

  const isModVisible = (m: DockModule) =>
    m === "pinned_apps"
      ? config.pinned_apps.length > 0
      : Boolean(config.layout[BAR_MODULE_META[m].toggleKey]);
  const visibleBarMods = barOrder.filter(isModVisible);
  const hiddenBarMods = ALL_BAR_MODULES.filter(
    (m) => m !== "pinned_apps" && !isModVisible(m)
  );
  const stageExpanded =
    stageMode === "expanded" ||
    (stageMode === "hover" && (stageHovered || dragOverZone === "stage-bar"));

  const renderBarModPreview = (m: DockModule) => {
    switch (m) {
      case "start":
        return <LayoutGrid className="h-3.5 w-3.5" />;
      case "media":
        return (
          <div
            className="flex items-center gap-1.5 rounded-md border px-2 py-1"
            style={{ background: surfHex, borderColor: borderHex }}
          >
            <SkipBack className="h-3 w-3 opacity-80" />
            <Play className="h-3 w-3" />
            <SkipForward className="h-3 w-3 opacity-80" />
          </div>
        );
      case "pinned_apps": {
        const pins = config.pinned_apps.slice(0, 3);
        return (
          <div className="flex items-center gap-1">
            {pins.map((a) => (
              <div
                key={a.id}
                className="relative flex items-center justify-center rounded-md border border-white/10 font-mono text-[9px] font-semibold"
                style={{
                  width: Math.min(30, Math.max(20, config.layout.icon_size)),
                  height: Math.min(30, Math.max(20, config.layout.icon_size)),
                  background: surfHex,
                }}
              >
                {a.name.slice(0, 2).toUpperCase()}
              </div>
            ))}
          </div>
        );
      }
      case "open_apps":
        return (
          <div className="flex items-center gap-1">
            {["VS", "DC"].map((lbl, idx) => (
              <div
                key={lbl}
                className="relative flex items-center justify-center rounded-md border border-white/10 font-mono text-[9px] font-semibold"
                style={{
                  width: Math.min(30, Math.max(20, config.layout.icon_size)),
                  height: Math.min(30, Math.max(20, config.layout.icon_size)),
                  background: idx === 0 ? hoverHex : surfHex,
                }}
              >
                {lbl}
                <span
                  className="absolute -bottom-1 h-0.5 rounded-full"
                  style={{ width: idx === 0 ? 10 : 5, background: accentHex }}
                />
              </div>
            ))}
          </div>
        );
      case "usage":
        return <Activity className="h-3.5 w-3.5" style={{ color: accentHex }} />;
      case "tray":
        return <ChevronUp className="h-3.5 w-3.5" />;
      case "clock":
        return <span className="px-1 text-[11px] font-semibold">1:42 PM</span>;
    }
  };

  return (
    <div className="space-y-2.5">
      <div
        data-drop-stage="true"
        onMouseEnter={() => setStageHovered(true)}
        onMouseLeave={() => setStageHovered(false)}
        onWheel={(e) => {
          if (stageExpanded) {
            e.preventDefault();
            onPreviewVolume(e.deltaY < 0 ? 6 : -6);
          }
        }}
        className={`relative flex h-36 flex-col items-center justify-end overflow-hidden rounded-2xl border px-4 shadow-[inset_0_1px_0_rgba(255,255,255,0.06)] transition ${
          dragOverZone === "stage-bar"
            ? "border-[var(--rl-accent)]"
            : "border-white/[0.09]"
        }`}
        style={{
          backgroundImage: `radial-gradient(500px circle at 50% 118%, ${hexWithAlpha(accentHex, 0.2)}, transparent 64%), radial-gradient(rgba(255, 255, 255, 0.045) 1px, transparent 1px)`,
          backgroundSize: "100% 100%, 16px 16px",
          backgroundColor: "rgba(4, 6, 11, 0.48)",
        }}
      >
        <div className="absolute right-2.5 top-2.5 flex items-center rounded-lg border border-white/[0.09] bg-black/45 p-0.5 text-[10.5px] backdrop-blur-md">
          {(
            [
              ["expanded", "Dock"],
              ["hover", "Live"],
              ["pill", "Bar"],
            ] as [StageMode, string][]
          ).map(([m, label]) => (
            <button
              key={m}
              onClick={() => setStageMode(m)}
              className={`rounded-md px-2 py-0.5 font-medium transition ${
                stageMode === m
                  ? "bg-white/[0.16] text-white"
                  : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              {label}
            </button>
          ))}
        </div>

        {stageMode === "pill" && (
          <div
            className="pointer-events-none absolute inset-x-0 bottom-0 border-t border-dashed"
            style={{
              height: Math.max(12, config.layout.hover_threshold),
              borderColor: hexWithAlpha(accentHex, 0.5),
              background: hexWithAlpha(accentHex, 0.08),
            }}
          >
            <span className="absolute right-2.5 top-0.5 font-mono text-[9px] text-zinc-300/80">
              {config.layout.hover_threshold}px
            </span>
          </div>
        )}

        <div
          className="flex w-full flex-col items-center"
          style={{
            paddingBottom: stageExpanded
              ? Math.min(18, Math.max(6, config.layout.margin_bottom))
              : 7,
          }}
        >
          {previewVolVisible && stageExpanded ? (
            <div
              className="mb-2 flex items-center gap-2.5 rounded-full border px-3 py-1.5 shadow-lg transition-all"
              style={{
                background: bgHex,
                borderColor: borderHex,
                color: textHex,
                width: 214,
              }}
            >
              {previewVol === 0 ? (
                <VolumeX className="h-3.5 w-3.5 shrink-0 opacity-60" />
              ) : (
                <Volume2 className="h-3.5 w-3.5 shrink-0" />
              )}
              <div
                className="h-1.5 flex-1 overflow-hidden rounded-full"
                style={{ background: surfHex }}
              >
                <div
                  className="h-full rounded-full transition-all duration-150"
                  style={{ width: `${previewVol}%`, background: accentHex }}
                />
              </div>
              <span className="w-8 text-right font-mono text-[10px]">
                {previewVol}%
              </span>
            </div>
          ) : (
            config.layout.show_visualizer && (
              <div className="group relative mb-1.5 flex h-5 items-end gap-1 px-2">
                {SAMPLE_WAVE_HEIGHTS.map((pct, i) => (
                  <span
                    key={i}
                    className="w-1 rounded-t-full transition-all duration-300"
                    style={{
                      height: `${Math.max(
                        18,
                        stageExpanded ? pct : pct * 0.55
                      )}%`,
                      background: accentHex,
                      opacity: 0.72,
                    }}
                  />
                ))}
                <button
                  onClick={() => onToggleVisualizer(false)}
                  className="absolute -right-4 -top-1 hidden rounded-full border border-white/25 bg-[#12141c] p-0.5 text-zinc-300 hover:text-white group-hover:flex"
                >
                  <X className="h-2.5 w-2.5" />
                </button>
              </div>
            )
          )}

          {!stageExpanded ? (
            <div
              className="border border-white/20 transition-all duration-200"
              style={{
                width: config.layout.collapsed_width,
                height: Math.max(4, config.layout.collapsed_height),
                borderRadius: 999,
                background: hexWithAlpha(barColorHex, barOpacity),
              }}
            />
          ) : (
            <div
              className="flex items-center gap-1 border px-2.5 shadow-[0_8px_28px_rgba(0,0,0,0.45),inset_0_1px_0_rgba(255,255,255,0.1)] transition-all duration-200"
              style={{
                height: Math.min(58, Math.max(36, config.layout.height)),
                borderRadius: config.layout.corner_radius,
                background: hexWithAlpha(bgHex, dockOpacity),
                borderColor: hexWithAlpha(borderHex, effBorderAlpha),
                color: textHex,
              }}
            >
              {!visibleBarMods.includes("start") &&
                (config.dock_menus ?? []).map((cm) => (
                  <button
                    key={cm.id}
                    onClick={() => onClickCustomMenu(cm.id)}
                    className="flex items-center rounded-md px-1.5 py-1 transition hover:bg-white/[0.08]"
                    title={cm.label}
                  >
                    {renderMenuButtonIcon(cm.icon)}
                  </button>
                ))}
              {visibleBarMods.map((m, idx) => {
                const prevMod = idx > 0 ? visibleBarMods[idx - 1] : null;
                const showPinnedDiv = config.layout.show_pinned_divider ?? true;
                const showDiv =
                  prevMod !== null &&
                  moduleGroup(prevMod, showPinnedDiv) !==
                    moduleGroup(m, showPinnedDiv);
                const isHot = dragOverZone === `mod-${m}`;
                const isDraggingSelf =
                  activeDrag?.moved &&
                  activeDrag.payload.kind === "bar_mod" &&
                  activeDrag.payload.id === m;
                return (
                  <div key={m} className="flex items-center gap-1">
                    {showDiv && (
                      <span
                        className="mx-1 h-4 w-px"
                        style={{
                          background: hexWithAlpha(
                            borderHex,
                            0.35 + 0.65 * dockOpacity
                          ),
                        }}
                      />
                    )}
                    <div
                      data-drop-mod={m}
                      onPointerDown={(e) =>
                        startDrag(e, {
                          kind: "bar_mod",
                          id: m,
                          label: BAR_MODULE_META[m].label,
                        })
                      }
                      onClick={() => onClickBarMod(m)}
                      className={`group relative flex cursor-grab select-none items-center rounded-md px-1.5 py-1 transition active:cursor-grabbing ${
                        isDraggingSelf
                          ? "opacity-40 ring-1 ring-[var(--rl-accent)]"
                          : isHot
                            ? "bg-white/15 ring-1 ring-[var(--rl-accent)]"
                            : selectedMod === m
                              ? "ring-1 ring-white/25"
                              : "hover:bg-white/[0.06]"
                      }`}
                    >
                      {renderBarModPreview(m)}
                      {m !== "pinned_apps" && (
                        <button
                          data-no-drag="true"
                          onClick={(e) => {
                            e.stopPropagation();
                            setBarModVisible(m, false);
                          }}
                          className="absolute -right-1.5 -top-1.5 hidden rounded-full border border-white/25 bg-[#12141c] p-0.5 text-zinc-300 hover:text-white group-hover:flex"
                        >
                          <X className="h-2.5 w-2.5" />
                        </button>
                      )}
                    </div>
                    {m === "start" &&
                      (config.dock_menus ?? []).map((cm) => (
                        <button
                          key={cm.id}
                          onClick={() => onClickCustomMenu(cm.id)}
                          className="flex items-center rounded-md px-1.5 py-1 transition hover:bg-white/[0.08]"
                          title={cm.label}
                        >
                          {renderMenuButtonIcon(cm.icon)}
                        </button>
                      ))}
                  </div>
                );
              })}
              {visibleBarMods.length === 0 && (
                <span className="px-3 text-[11px] opacity-60">
                  Drop modules here
                </span>
              )}
            </div>
          )}
        </div>
      </div>

      {(hiddenBarMods.length > 0 || !config.layout.show_visualizer) && (
        <div className="flex flex-wrap items-center gap-1.5">
          {!config.layout.show_visualizer && (
            <button
              onPointerDown={(e) =>
                startDrag(e, { kind: "add_viz", label: "Audio Waves" })
              }
              onClick={() => {
                if (!suppressClickRef.current) onToggleVisualizer(true);
              }}
              className="flex cursor-grab select-none items-center gap-1 rounded-full border border-dashed border-white/[0.16] bg-white/[0.04] px-2.5 py-0.5 text-[11px] text-zinc-300 transition hover:border-white/30 hover:bg-white/[0.09] hover:text-white active:cursor-grabbing"
            >
              <Plus className="h-3 w-3" />
              <AudioLines className="h-3 w-3" />
              <span>Audio Waves</span>
            </button>
          )}
          {hiddenBarMods.map((m) => (
            <button
              key={m}
              onPointerDown={(e) =>
                startDrag(e, {
                  kind: "bar_mod",
                  id: m,
                  label: BAR_MODULE_META[m].label,
                })
              }
              onClick={() => {
                if (!suppressClickRef.current) setBarModVisible(m, true);
              }}
              className="flex cursor-grab select-none items-center gap-1 rounded-full border border-dashed border-white/[0.16] bg-white/[0.04] px-2.5 py-0.5 text-[11px] text-zinc-300 transition hover:border-white/30 hover:bg-white/[0.09] hover:text-white active:cursor-grabbing"
            >
              <Plus className="h-3 w-3" />
              <span>{BAR_MODULE_META[m].label}</span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
