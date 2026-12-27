import type React from "react";
import {
  Bell,
  Calendar,
  GripVertical,
  Plus,
  SlidersHorizontal,
  X,
} from "lucide-react";
import type { PanelBlock, RicelandConfig } from "../types";
import {
  ALL_BLOCKS,
  BLOCK_META,
  BUILTIN_TILES,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
} from "../lib/studio";
import { SectionTitle } from "./UiPrimitives";

export function ControlCenterView({
  config,
  leftCols,
  rightCols,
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
  leftCols: PanelBlock[];
  rightCols: PanelBlock[];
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
  const accentHex = toRgb6(config.appearance.accent_color);
  const surfHex = toRgb6(config.appearance.surface_color);
  const disabledBlocks = ALL_BLOCKS.filter((b) => !enabledBlocks.includes(b));
  const activeBuiltins = config.control_center.enabled_tiles
    .map((id) => BUILTIN_TILES.find((t) => t.id === id))
    .filter((t): t is (typeof BUILTIN_TILES)[number] => Boolean(t));
  const inactiveBuiltins = BUILTIN_TILES.filter(
    (t) => !config.control_center.enabled_tiles.includes(t.id)
  );

  const renderBlockIcon = (b: PanelBlock) => {
    if (b === "controls")
      return <SlidersHorizontal className="h-3.5 w-3.5 text-zinc-400" />;
    if (b === "notifications")
      return <Bell className="h-3.5 w-3.5 text-zinc-400" />;
    return <Calendar className="h-3.5 w-3.5 text-zinc-400" />;
  };

  return (
    <div className="space-y-6">
      <section>
        <SectionTitle title="Panel Grid" />
        <div className="grid grid-cols-2 gap-3">
          {(["left", "right"] as const).map((side) => {
            const blocks = side === "left" ? leftCols : rightCols;
            const otherCount =
              side === "left" ? rightCols.length : leftCols.length;
            const stretched = blocks.length === 1 && otherCount > 0;
            const isOver = dragOverZone === `col-${side}`;

            return (
              <div
                key={side}
                data-drop-col={side}
                className={`flex min-h-[208px] flex-col gap-2.5 rounded-xl border p-3 transition ${
                  isOver
                    ? "border-[var(--rl-accent)] bg-white/[0.08]"
                    : blocks.length === 0
                      ? "border-dashed border-white/[0.14] bg-black/20"
                      : "border-white/[0.08] bg-black/28"
                }`}
              >
                {blocks.length === 0 ? (
                  <div className="flex flex-1 items-center justify-center text-center text-[11px] text-zinc-500">
                    Drop panel here for 2 × 2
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
                          stretched ? "min-h-[182px] flex-1" : "min-h-[86px]"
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
        <SectionTitle title="Quick Toggles" />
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
  if (block === "controls") {
    return (
      <div className="mt-2.5 space-y-2 pl-5">
        <div className="grid grid-cols-3 gap-1.5">
          <div className="h-3.5 rounded" style={{ background: accent, opacity: 0.72 }} />
          <div className="h-3.5 rounded" style={{ background: surface }} />
          <div className="h-3.5 rounded" style={{ background: surface }} />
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
