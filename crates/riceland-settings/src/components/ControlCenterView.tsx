import type React from "react";
import { useState } from "react";
import {
  Activity,
  Bell,
  Calendar,
  ChevronUp,
  Clock,
  GripVertical,
  Layers,
  LayoutGrid,
  Music,
  Plus,
  SlidersHorizontal,
  Sparkles,
  X,
} from "lucide-react";
import type {
  DockMenuButton,
  MenuButtonIcon,
  PanelBlock,
  RicelandConfig,
} from "../types";
import {
  ALL_BLOCKS,
  BLOCK_META,
  BUILTIN_TILES,
  MENU_ICON_OPTIONS,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
} from "../lib/studio";
import { SectionTitle } from "./UiPrimitives";

export function renderMenuButtonIcon(
  icon: MenuButtonIcon,
  className = "h-3.5 w-3.5"
) {
  switch (icon) {
    case "grid":
      return <LayoutGrid className={className} />;
    case "sparkles":
      return <Sparkles className={className} />;
    case "sliders":
      return <SlidersHorizontal className={className} />;
    case "activity":
      return <Activity className={className} />;
    case "tray":
      return <ChevronUp className={className} />;
    case "bell":
      return <Bell className={className} />;
    case "calendar":
      return <Calendar className={className} />;
    case "music":
      return <Music className={className} />;
    case "layers":
      return <Layers className={className} />;
  }
}

export function ControlCenterView({
  config,
  selectedMenuId,
  setSelectedMenuId,
  onAddDockMenu,
  onRemoveDockMenu,
  onUpdateDockMenu,
  onApplyAppsHubPreset,
  leftCols,
  rightCols,
  thirdCols,
  enabledBlocks,
  activeDrag,
  dragOverZone,
  startDrag,
  suppressClickRef,
  disableBlock,
  enableBlock,
  toggleBuiltinTile,
  removeCustomToggle,
  customLabel,
  setCustomLabel,
  customCmd,
  setCustomCmd,
  customArgs,
  setCustomArgs,
  addCustomToggle,
}: {
  config: RicelandConfig;
  selectedMenuId: string;
  setSelectedMenuId: (id: string) => void;
  onAddDockMenu: (label: string, icon: MenuButtonIcon) => void;
  onRemoveDockMenu: (id: string) => void;
  onUpdateDockMenu: (
    id: string,
    patch: Partial<Pick<DockMenuButton, "label" | "icon">>
  ) => void;
  onApplyAppsHubPreset: (hideSeparateIcons: boolean) => void;
  leftCols: PanelBlock[];
  rightCols: PanelBlock[];
  thirdCols: PanelBlock[];
  enabledBlocks: PanelBlock[];
  activeDrag: ActiveDrag | null;
  dragOverZone: string | null;
  startDrag: (e: React.PointerEvent, payload: DragPayload) => void;
  suppressClickRef: React.MutableRefObject<boolean>;
  disableBlock: (b: PanelBlock) => void;
  enableBlock: (b: PanelBlock) => void;
  toggleBuiltinTile: (id: string) => void;
  removeCustomToggle: (id: string) => void;
  customLabel: string;
  setCustomLabel: (v: string) => void;
  customCmd: string;
  setCustomCmd: (v: string) => void;
  customArgs: string;
  setCustomArgs: (v: string) => void;
  addCustomToggle: () => void;
}) {
  const [creating, setCreating] = useState(false);
  const [newMenuLabel, setNewMenuLabel] = useState("");
  const [newMenuIcon, setNewMenuIcon] = useState<MenuButtonIcon>("sparkles");

  const accentHex = toRgb6(config.appearance.accent_color);
  const surfHex = toRgb6(config.appearance.surface_color);
  const dockMenus = config.dock_menus ?? [];
  const selectedCustom = dockMenus.find((m) => m.id === selectedMenuId) ?? null;
  const disabledBlocks = ALL_BLOCKS.filter((b) => !enabledBlocks.includes(b));
  const activeBuiltins = config.control_center.enabled_tiles
    .map((id) => BUILTIN_TILES.find((t) => t.id === id))
    .filter((t): t is (typeof BUILTIN_TILES)[number] => Boolean(t));
  const inactiveBuiltins = BUILTIN_TILES.filter(
    (t) => !config.control_center.enabled_tiles.includes(t.id)
  );

  const renderBlockIcon = (b: PanelBlock) => {
    switch (b) {
      case "apps":
        return <LayoutGrid className="h-3.5 w-3.5 text-zinc-400" />;
      case "controls":
        return <SlidersHorizontal className="h-3.5 w-3.5 text-zinc-400" />;
      case "notifications":
        return <Bell className="h-3.5 w-3.5 text-zinc-400" />;
      case "calendar":
        return <Calendar className="h-3.5 w-3.5 text-zinc-400" />;
      case "usage":
        return <Activity className="h-3.5 w-3.5 text-zinc-400" />;
      case "tray":
        return <ChevronUp className="h-3.5 w-3.5 text-zinc-400" />;
      case "media":
        return <Music className="h-3.5 w-3.5 text-zinc-400" />;
    }
  };

  const handleCreateMenu = () => {
    const label = newMenuLabel.trim() || "Hub";
    onAddDockMenu(label, newMenuIcon);
    setNewMenuLabel("");
    setNewMenuIcon("sparkles");
    setCreating(false);
  };

  const separateIconsVisible =
    config.layout.show_usage || config.layout.show_tray_button;

  return (
    <div className="space-y-6">
      <section className="space-y-3">
        <div className="flex items-center justify-between gap-2">
          <SectionTitle title="Dock Menu Buttons" />
          <button
            onClick={() => setCreating((v) => !v)}
            className="flex items-center gap-1 rounded-lg border border-white/[0.12] bg-white/[0.06] px-2.5 py-1 text-[11px] font-medium text-zinc-100 transition hover:bg-white/[0.12] active:scale-[0.98]"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Menu Button</span>
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            onClick={() => setSelectedMenuId("start")}
            className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium transition ${
              selectedMenuId === "start"
                ? "border-[var(--rl-accent-border)] bg-white/[0.12] text-white"
                : "border-white/[0.08] bg-black/28 text-zinc-300 hover:border-white/[0.18] hover:bg-white/[0.06]"
            }`}
          >
            <LayoutGrid className="h-3.5 w-3.5" />
            <span>Apps / Start</span>
            <span className="rounded border border-white/15 bg-white/[0.07] px-1.5 py-0.5 font-mono text-[9.5px] text-zinc-300">
              Win
            </span>
          </button>

          <button
            onClick={() => setSelectedMenuId("clock")}
            className={`flex items-center gap-2 rounded-xl border px-3 py-2 text-xs font-medium transition ${
              selectedMenuId === "clock"
                ? "border-[var(--rl-accent-border)] bg-white/[0.12] text-white"
                : "border-white/[0.08] bg-black/28 text-zinc-300 hover:border-white/[0.18] hover:bg-white/[0.06]"
            }`}
          >
            <Clock className="h-3.5 w-3.5" />
            <span>Clock</span>
          </button>

          {dockMenus.map((m) => {
            const active = selectedMenuId === m.id;
            return (
              <div
                key={m.id}
                className={`flex items-center gap-1.5 rounded-xl border pl-3 pr-1.5 py-1.5 text-xs font-medium transition ${
                  active
                    ? "border-[var(--rl-accent-border)] bg-white/[0.12] text-white"
                    : "border-white/[0.08] bg-black/28 text-zinc-300 hover:border-white/[0.18] hover:bg-white/[0.06]"
                }`}
              >
                <button
                  onClick={() => setSelectedMenuId(m.id)}
                  className="flex items-center gap-2 py-0.5"
                >
                  {renderMenuButtonIcon(m.icon)}
                  <span>{m.label}</span>
                </button>
                <button
                  onClick={() => onRemoveDockMenu(m.id)}
                  className="rounded-md p-1 text-zinc-400 transition hover:bg-white/10 hover:text-rose-300"
                >
                  <X className="h-3 w-3" />
                </button>
              </div>
            );
          })}
        </div>

        {creating && (
          <div className="space-y-2.5 rounded-xl border border-white/[0.12] bg-black/35 p-3">
            <div className="flex items-center gap-2">
              <input
                value={newMenuLabel}
                onChange={(e) => setNewMenuLabel(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") handleCreateMenu();
                }}
                placeholder="Button name (e.g. Hub, Media, Tools)"
                className="flex-1 rounded-lg border border-white/[0.1] bg-black/40 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-white/25 focus:outline-none"
              />
              <button
                onClick={handleCreateMenu}
                className="rounded-lg bg-white px-3 py-1.5 text-xs font-medium text-zinc-950 transition hover:bg-zinc-200 active:scale-[0.98]"
              >
                Add to Dock
              </button>
              <button
                onClick={() => setCreating(false)}
                className="rounded-lg border border-white/[0.1] px-2.5 py-1.5 text-xs text-zinc-400 hover:text-white"
              >
                Cancel
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-1.5">
              {MENU_ICON_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  onClick={() => setNewMenuIcon(opt.id)}
                  className={`flex items-center gap-1.5 rounded-lg border px-2 py-1 text-[11px] transition ${
                    newMenuIcon === opt.id
                      ? "border-[var(--rl-accent-border)] bg-white/[0.14] text-white"
                      : "border-white/[0.08] bg-white/[0.03] text-zinc-400 hover:text-zinc-100"
                  }`}
                >
                  {renderMenuButtonIcon(opt.id, "h-3 w-3")}
                  <span>{opt.label}</span>
                </button>
              ))}
            </div>
          </div>
        )}

        {selectedCustom && (
          <div className="flex flex-wrap items-center gap-2 rounded-xl border border-white/[0.09] bg-black/25 px-3 py-2">
            <input
              value={selectedCustom.label}
              onChange={(e) =>
                onUpdateDockMenu(selectedCustom.id, { label: e.target.value })
              }
              className="w-40 rounded-lg border border-white/[0.1] bg-black/35 px-2.5 py-1 text-xs text-zinc-100 focus:border-white/25 focus:outline-none"
            />
            <div className="flex flex-wrap items-center gap-1">
              {MENU_ICON_OPTIONS.map((opt) => (
                <button
                  key={opt.id}
                  onClick={() =>
                    onUpdateDockMenu(selectedCustom.id, { icon: opt.id })
                  }
                  className={`flex h-7 w-7 items-center justify-center rounded-lg border transition ${
                    selectedCustom.icon === opt.id
                      ? "border-[var(--rl-accent-border)] bg-white/[0.16] text-white"
                      : "border-white/[0.06] bg-white/[0.03] text-zinc-400 hover:text-zinc-100"
                  }`}
                >
                  {renderMenuButtonIcon(opt.id, "h-3.5 w-3.5")}
                </button>
              ))}
            </div>
          </div>
        )}
      </section>

      <section>
        <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2">
          <SectionTitle
            title={
              selectedMenuId === "start"
                ? "Apps / Start Menu Tiles"
                : selectedMenuId === "clock"
                  ? "Clock Menu Tiles"
                  : `${selectedCustom?.label ?? "Custom"} Menu Tiles`
            }
          />
          {selectedMenuId === "start" && (
            <div className="flex items-center gap-1.5">
              <button
                onClick={() => onApplyAppsHubPreset(false)}
                className="rounded-lg border border-white/[0.1] bg-white/[0.05] px-2.5 py-1 text-[11px] font-medium text-zinc-200 transition hover:bg-white/[0.12]"
              >
                Apps + Usage + Tray + Alerts
              </button>
              {separateIconsVisible && (
                <button
                  onClick={() => onApplyAppsHubPreset(true)}
                  className="rounded-lg border border-[var(--rl-accent-border)] bg-[var(--rl-accent-soft)] px-2.5 py-1 text-[11px] font-medium text-white transition hover:brightness-110"
                >
                  Use Single Apps Button
                </button>
              )}
            </div>
          )}
        </div>

        <div className="grid grid-cols-3 gap-3">
          {(
            [
              ["left", "Column 1", leftCols],
              ["right", "Column 2", rightCols],
              ["third", "Column 3", thirdCols],
            ] as const
          ).map(([side, colLabel, blocks]) => {
            const otherActive =
              (side !== "left" && leftCols.length > 0) ||
              (side !== "right" && rightCols.length > 0) ||
              (side !== "third" && thirdCols.length > 0);
            const stretched = blocks.length === 1 && otherActive;
            const isOver = dragOverZone === `col-${side}`;

            return (
              <div
                key={side}
                data-drop-col={side}
                className={`flex min-h-[212px] flex-col gap-2.5 rounded-xl border p-3 transition ${
                  isOver
                    ? "border-[var(--rl-accent)] bg-white/[0.08]"
                    : blocks.length === 0
                      ? "border-dashed border-white/[0.14] bg-black/20"
                      : "border-white/[0.08] bg-black/28"
                }`}
              >
                <div className="flex items-center justify-between px-0.5 text-[10px] font-medium uppercase tracking-wider text-zinc-500">
                  <span>{colLabel}</span>
                  {blocks.length > 0 && <span>{blocks.length}</span>}
                </div>
                {blocks.length === 0 ? (
                  <div className="flex flex-1 items-center justify-center text-center text-[11px] text-zinc-500">
                    Drop tile here
                  </div>
                ) : (
                  blocks.map((blk) => {
                    const cardHot = dragOverZone === `card-${blk}`;
                    const isDraggingSelf =
                      activeDrag?.moved &&
                      activeDrag.payload.kind === "block" &&
                      activeDrag.payload.id === blk;
                    return (
                      <div
                        key={blk}
                        data-drop-card={blk}
                        data-drop-side={side}
                        onPointerDown={(e) =>
                          startDrag(e, {
                            kind: "block",
                            id: blk,
                            label: BLOCK_META[blk].title,
                          })
                        }
                        className={`group flex cursor-grab select-none flex-col justify-between rounded-lg border p-3 transition active:cursor-grabbing ${
                          stretched ? "min-h-[186px] flex-1" : "min-h-[82px]"
                        } ${
                          isDraggingSelf
                            ? "border-[var(--rl-accent)] bg-white/[0.08] opacity-45"
                            : cardHot
                              ? "border-[var(--rl-accent)] bg-white/[0.12]"
                              : "border-white/[0.09] bg-white/[0.045] hover:border-white/20 hover:bg-white/[0.07]"
                        }`}
                      >
                        <div className="flex items-start justify-between gap-2">
                          <div className="flex items-center gap-2">
                            <GripVertical className="h-3.5 w-3.5 text-zinc-500" />
                            {renderBlockIcon(blk)}
                            <span className="text-xs font-medium text-zinc-100">
                              {BLOCK_META[blk].title}
                            </span>
                          </div>
                          <button
                            data-no-drag="true"
                            onClick={() => disableBlock(blk)}
                            className="rounded p-0.5 text-zinc-500 transition hover:bg-white/10 hover:text-white"
                          >
                            <X className="h-3.5 w-3.5" />
                          </button>
                        </div>

                        <PanelWireframe
                          block={blk}
                          stretched={stretched}
                          accent={accentHex}
                          surface={surfHex}
                        />
                      </div>
                    );
                  })
                )}
              </div>
            );
          })}
        </div>

        {disabledBlocks.length > 0 && (
          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
            {disabledBlocks.map((blk) => (
              <button
                key={blk}
                onPointerDown={(e) =>
                  startDrag(e, {
                    kind: "block",
                    id: blk,
                    label: BLOCK_META[blk].title,
                  })
                }
                onClick={() => {
                  if (!suppressClickRef.current) enableBlock(blk);
                }}
                className="flex cursor-grab select-none items-center gap-1 rounded-full border border-dashed border-white/[0.16] bg-white/[0.04] px-2.5 py-0.5 text-[11px] text-zinc-300 hover:border-white/30 hover:bg-white/[0.09] hover:text-white active:cursor-grabbing"
              >
                <Plus className="h-3 w-3" />
                <span>{BLOCK_META[blk].title}</span>
              </button>
            ))}
          </div>
        )}
      </section>

      <section>
        <SectionTitle title="Controls Quick Toggles" />
        <div className="grid grid-cols-3 gap-2">
          {activeBuiltins.map((t) => {
            const tileHot = dragOverZone === `tile-${t.id}`;
            const tileSelf =
              activeDrag?.moved &&
              activeDrag.payload.kind === "tile" &&
              activeDrag.payload.id === t.id;
            return (
              <div
                key={t.id}
                data-drop-tile={t.id}
                onPointerDown={(e) =>
                  startDrag(e, { kind: "tile", id: t.id, label: t.label })
                }
                className={`flex cursor-grab select-none items-center justify-between rounded-xl border px-3 py-2 transition active:cursor-grabbing ${
                  tileSelf
                    ? "border-[var(--rl-accent)] bg-white/[0.08] opacity-45"
                    : tileHot
                      ? "border-[var(--rl-accent)] bg-white/[0.12]"
                      : "border-white/[0.08] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                }`}
              >
                <div className="flex min-w-0 items-center gap-2">
                  <GripVertical className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                  <div className="min-w-0">
                    <div className="truncate text-xs font-medium text-zinc-100">
                      {t.label}
                    </div>
                    <div className="truncate text-[10px] text-zinc-400">
                      {t.desc}
                    </div>
                  </div>
                </div>
                <button
                  data-no-drag="true"
                  onClick={() => toggleBuiltinTile(t.id)}
                  className="rounded p-0.5 text-zinc-500 hover:bg-white/10 hover:text-white"
                >
                  <X className="h-3.5 w-3.5" />
                </button>
              </div>
            );
          })}
          {config.control_center.custom_toggles.map((ct) => (
            <div
              key={ct.id}
              className="flex items-center justify-between rounded-xl border border-[var(--rl-accent-border)] bg-white/[0.07] px-3 py-2"
            >
              <div className="min-w-0">
                <div className="truncate text-xs font-medium text-zinc-100">
                  {ct.label}
                </div>
                <div className="truncate text-[10px] text-zinc-400">
                  {ct.command} {ct.args}
                </div>
              </div>
              <button
                onClick={() => removeCustomToggle(ct.id)}
                className="rounded p-0.5 text-zinc-400 hover:bg-white/10 hover:text-rose-300"
              >
                <X className="h-3.5 w-3.5" />
              </button>
            </div>
          ))}
        </div>

        {inactiveBuiltins.length > 0 && (
          <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
            {inactiveBuiltins.map((t) => (
              <button
                key={t.id}
                onPointerDown={(e) =>
                  startDrag(e, { kind: "tile", id: t.id, label: t.label })
                }
                onClick={() => {
                  if (!suppressClickRef.current) toggleBuiltinTile(t.id);
                }}
                className="flex cursor-grab select-none items-center gap-1 rounded-full border border-dashed border-white/[0.16] bg-white/[0.04] px-2.5 py-0.5 text-[11px] text-zinc-300 hover:border-white/30 hover:bg-white/[0.09] hover:text-white active:cursor-grabbing"
              >
                <Plus className="h-3 w-3" />
                <span>{t.label}</span>
              </button>
            ))}
          </div>
        )}

        <div className="mt-3 grid grid-cols-3 gap-2">
          <input
            value={customLabel}
            onChange={(e) => setCustomLabel(e.target.value)}
            placeholder="Custom label"
            className="rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-white/25 focus:outline-none"
          />
          <input
            value={customCmd}
            onChange={(e) => setCustomCmd(e.target.value)}
            placeholder="Command, URI, or .exe"
            className="rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-white/25 focus:outline-none"
          />
          <div className="flex gap-1.5">
            <input
              value={customArgs}
              onChange={(e) => setCustomArgs(e.target.value)}
              placeholder="Args"
              className="min-w-0 flex-1 rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-white/25 focus:outline-none"
            />
            <button
              onClick={addCustomToggle}
              className="flex items-center gap-1 rounded-lg bg-white px-3 py-1.5 text-xs font-medium text-zinc-950 transition hover:bg-zinc-200 active:scale-[0.98]"
            >
              <Plus className="h-3.5 w-3.5" />
              <span>Add</span>
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}

function PanelWireframe({
  block,
  stretched,
  accent,
  surface,
}: {
  block: PanelBlock;
  stretched: boolean;
  accent: string;
  surface: string;
}) {
  if (block === "apps") {
    const rows = stretched ? 5 : 2;
    return (
      <div className="mt-2.5 space-y-1.5 pl-5">
        <div className="h-4 rounded-md border border-white/10" style={{ background: surface }} />
        {Array.from({ length: rows }).map((_, i) => (
          <div
            key={i}
            className="flex items-center gap-2 rounded px-1.5 py-1"
            style={{ background: i === 0 ? accent : surface, opacity: i === 0 ? 0.25 : 0.8 }}
          >
            <span className="h-2.5 w-2.5 rounded-sm bg-white/30" />
            <span className="h-1.5 w-20 rounded-full bg-white/25" />
          </div>
        ))}
      </div>
    );
  }
  if (block === "controls") {
    return (
      <div className="mt-2.5 space-y-2 pl-5">
        <div className="grid grid-cols-2 gap-1.5">
          <div className="flex h-4 items-center justify-between rounded px-1.5" style={{ background: accent, opacity: 0.72 }}>
            <span className="h-1 w-8 rounded-full bg-black/40" />
            <span className="text-[8px] font-bold text-black/60">&gt;</span>
          </div>
          <div className="flex h-4 items-center justify-between rounded px-1.5" style={{ background: surface }}>
            <span className="h-1 w-8 rounded-full bg-white/25" />
            <span className="text-[8px] text-white/40">&gt;</span>
          </div>
        </div>
        <div className="flex items-center gap-1.5">
          <div
            className="h-1.5 flex-1 overflow-hidden rounded-full"
            style={{ background: surface }}
          >
            <div className="h-full w-2/3 rounded-full" style={{ background: accent }} />
          </div>
          <div className="h-2.5 w-2.5 rounded-sm" style={{ background: surface }} />
        </div>
      </div>
    );
  }
  if (block === "notifications") {
    const rows = stretched ? 3 : 2;
    return (
      <div className="mt-2.5 space-y-1.5 pl-5">
        {Array.from({ length: rows }).map((_, i) => (
          <div
            key={i}
            className="flex items-center justify-between rounded px-2 py-1"
            style={{ background: surface }}
          >
            <span className="h-1.5 w-20 rounded-full bg-white/25" />
            <span className="h-1.5 w-4 rounded-full bg-white/10" />
          </div>
        ))}
      </div>
    );
  }
  if (block === "usage") {
    return (
      <div className="mt-2.5 grid grid-cols-2 gap-1.5 pl-5">
        {[65, 38].map((pct, i) => (
          <div key={i} className="space-y-1 rounded p-1.5" style={{ background: surface }}>
            <div className="h-1.5 w-10 rounded-full bg-white/25" />
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-white/10">
              <div className="h-full rounded-full" style={{ width: `${pct}%`, background: accent }} />
            </div>
          </div>
        ))}
      </div>
    );
  }
  if (block === "tray") {
    return (
      <div className="mt-2.5 grid grid-cols-5 gap-1.5 pl-5">
        {Array.from({ length: 5 }).map((_, i) => (
          <div key={i} className="h-5 rounded-md" style={{ background: surface }} />
        ))}
      </div>
    );
  }
  if (block === "media") {
    return (
      <div className="mt-2.5 flex items-center gap-2 pl-5">
        <div className="h-7 w-7 rounded-md" style={{ background: accent, opacity: 0.55 }} />
        <div className="flex-1 space-y-1.5">
          <div className="h-1.5 w-24 rounded-full bg-white/25" />
          <div className="h-1 w-full rounded-full" style={{ background: surface }}>
            <div className="h-full w-1/2 rounded-full" style={{ background: accent }} />
          </div>
        </div>
      </div>
    );
  }
  const dots = stretched ? 28 : 14;
  return (
    <div className="mt-2.5 grid grid-cols-7 gap-1 pl-5">
      {Array.from({ length: dots }).map((_, i) => (
        <span
          key={i}
          className="h-2 rounded-sm"
          style={{
            background: i === 9 ? accent : surface,
            opacity: i === 9 ? 1 : 0.85,
          }}
        />
      ))}
    </div>
  );
}
