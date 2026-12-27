import type React from "react";
import { AppWindow, GripVertical, Plus, X } from "lucide-react";
import type { RicelandConfig } from "../types";
import {
  hexWithAlpha,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
} from "../lib/studio";
import { GlassPanel, SectionTitle } from "./UiPrimitives";

export function PinnedView({
  config,
  persist,
  onShowPinnedBlock,
  activeDrag,
  dragOverZone,
  startDrag,
  newName,
  setNewName,
  newPath,
  setNewPath,
  newArgs,
  setNewArgs,
  onAddPinned,
}: {
  config: RicelandConfig;
  persist: (next: RicelandConfig) => void;
  onShowPinnedBlock: () => void;
  activeDrag: ActiveDrag | null;
  dragOverZone: string | null;
  startDrag: (e: React.PointerEvent, payload: DragPayload) => void;
  newName: string;
  setNewName: (v: string) => void;
  newPath: string;
  setNewPath: (v: string) => void;
  newArgs: string;
  setNewArgs: (v: string) => void;
  onAddPinned: () => void;
}) {
  const surfHex = toRgb6(config.appearance.surface_color);
  const borderHex = toRgb6(config.appearance.border_color);
  const accentHex = toRgb6(config.appearance.accent_color);

  return (
    <main className="flex-1 overflow-y-auto px-6 py-6">
      <div className="mx-auto max-w-3xl space-y-6">
        {!config.layout.show_pinned_apps && (
          <div className="flex items-center justify-between rounded-xl border border-amber-400/30 bg-amber-500/10 px-4 py-2.5 text-xs text-amber-100">
            <span>Pinned Apps block is currently hidden on your dock.</span>
            <button
              onClick={onShowPinnedBlock}
              className="rounded-md border border-amber-300/40 bg-amber-400/20 px-2.5 py-1 text-[11px] font-medium hover:bg-amber-400/30"
            >
              Show on Dock
            </button>
          </div>
        )}

        <section>
          <SectionTitle title="Pinned Apps" />
          {config.pinned_apps.length === 0 ? (
            <div className="flex items-center gap-2.5 rounded-xl border border-dashed border-white/[0.12] bg-black/20 p-5 text-xs text-zinc-400">
              <AppWindow className="h-4 w-4 shrink-0" />
              <span>
                Drag any open app into the pinned area on your dock, or add an
                app below.
              </span>
            </div>
          ) : (
            <GlassPanel className="divide-y divide-white/[0.06]">
              {config.pinned_apps.map((app) => {
                const pinHot = dragOverZone === `pin-${app.id}`;
                const pinSelf =
                  activeDrag?.moved &&
                  activeDrag.payload.kind === "pin" &&
                  activeDrag.payload.id === app.id;
                return (
                  <div
                    key={app.id}
                    data-drop-pin={app.id}
                    onPointerDown={(e) =>
                      startDrag(e, { kind: "pin", id: app.id, label: app.name })
                    }
                    className={`flex cursor-grab select-none items-center justify-between px-3.5 py-2.5 transition active:cursor-grabbing ${
                      pinSelf
                        ? "bg-white/[0.08] opacity-45"
                        : pinHot
                          ? "bg-white/[0.12]"
                          : "hover:bg-white/[0.04]"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-3 pr-3">
                      <GripVertical className="h-3.5 w-3.5 shrink-0 text-zinc-500" />
                      <div
                        className="flex h-7 w-7 shrink-0 items-center justify-center rounded-md border font-mono text-[10px] font-semibold"
                        style={{
                          background: hexWithAlpha(surfHex, 0.72),
                          borderColor: hexWithAlpha(borderHex, 0.7),
                          color: accentHex,
                        }}
                      >
                        {app.name.slice(0, 2).toUpperCase()}
                      </div>
                      <div className="min-w-0">
                        <p className="truncate text-xs font-medium text-zinc-100">
                          {app.name}
                        </p>
                        <p className="truncate text-[11px] text-zinc-400">
                          {app.path} {app.args}
                        </p>
                      </div>
                    </div>
                    <button
                      data-no-drag="true"
                      onClick={() =>
                        persist({
                          ...config,
                          pinned_apps: config.pinned_apps.filter(
                            (p) => p.id !== app.id
                          ),
                        })
                      }
                      className="rounded-md p-1 text-zinc-500 transition hover:bg-white/10 hover:text-white"
                    >
                      <X className="h-3.5 w-3.5" />
                    </button>
                  </div>
                );
              })}
            </GlassPanel>
          )}
        </section>

        <section>
          <SectionTitle title="Add App" />
          <GlassPanel className="space-y-2 p-3.5">
            <div className="grid grid-cols-2 gap-2">
              <input
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="Name"
                className="rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 outline-none focus:border-white/25"
              />
              <input
                value={newArgs}
                onChange={(e) => setNewArgs(e.target.value)}
                placeholder="Arguments (optional)"
                className="rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 outline-none focus:border-white/25"
              />
            </div>
            <div className="flex gap-2">
              <input
                value={newPath}
                onChange={(e) => setNewPath(e.target.value)}
                placeholder="Executable path (.exe)"
                className="flex-1 rounded-lg border border-white/[0.09] bg-black/30 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 outline-none focus:border-white/25"
              />
              <button
                onClick={onAddPinned}
                className="flex items-center gap-1 rounded-lg bg-white px-4 py-1.5 text-xs font-medium text-zinc-950 transition hover:bg-zinc-200 active:scale-[0.98]"
              >
                <Plus className="h-3.5 w-3.5" />
                <span>Add</span>
              </button>
            </div>
          </GlassPanel>
        </section>
      </div>
    </main>
  );
}
