import type React from "react";
import {
  AppWindow,
  FolderOpen,
  GripVertical,
  Monitor,
  PackageMinus,
  Plus,
  Settings,
  Terminal,
  X,
} from "lucide-react";
import type { RicelandConfig } from "../types";
import {
  hexWithAlpha,
  toRgb6,
  type ActiveDrag,
  type DragPayload,
} from "../lib/studio";
import { GlassPanel, SectionTitle } from "./UiPrimitives";

const QUICK_PIN_PRESETS = [
  {
    id: "explorer",
    name: "File Explorer",
    path: "explorer.exe",
    args: "",
    icon: FolderOpen,
  },
  {
    id: "terminal",
    name: "Terminal",
    path: "wt.exe",
    args: "",
    icon: Terminal,
  },
  {
    id: "display-settings",
    name: "Display",
    path: "ms-settings:display",
    args: "",
    icon: Monitor,
  },
  {
    id: "apps-features",
    name: "Apps & Features",
    path: "ms-settings:appsfeatures",
    args: "",
    icon: PackageMinus,
  },
  {
    id: "win-settings",
    name: "Settings",
    path: "ms-settings:",
    args: "",
    icon: Settings,
  },
];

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

  const quickPin = (preset: (typeof QUICK_PIN_PRESETS)[number]) => {
    if (
      config.pinned_apps.some(
        (p) => p.path.toLowerCase() === preset.path.toLowerCase()
      )
    ) {
      return;
    }
    persist({
      ...config,
      pinned_apps: [
        ...config.pinned_apps,
        {
          id: `${preset.id}-${Date.now()}`,
          name: preset.name,
          path: preset.path,
          args: preset.args,
        },
      ],
    });
  };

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
          <SectionTitle
            title="Pinned Apps"
            right={
              <span className="text-[11px] text-zinc-500">
                Drag tiles to reorder
              </span>
            }
          />
          {config.pinned_apps.length === 0 ? (
            <div className="flex items-center gap-2.5 rounded-xl border border-dashed border-white/[0.12] bg-black/20 p-5 text-xs text-zinc-400">
              <AppWindow className="h-4 w-4 shrink-0" />
              <span>
                Drag any open app into the pinned area on your dock, or pick a
                quick tile below.
              </span>
            </div>
          ) : (
            <div className="grid grid-cols-4 gap-2.5">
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
                    className={`group relative flex cursor-grab select-none flex-col items-center gap-2 rounded-xl border p-3 text-center transition active:cursor-grabbing ${
                      pinSelf
                        ? "border-white/25 bg-white/[0.08] opacity-45"
                        : pinHot
                          ? "border-[var(--rl-accent-border)] bg-white/[0.14]"
                          : "border-white/[0.09] bg-black/28 hover:border-white/[0.2] hover:bg-white/[0.06]"
                    }`}
                  >
                    <GripVertical className="absolute left-2 top-2 h-3 w-3 text-zinc-600 opacity-0 transition group-hover:opacity-100" />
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
                      className="absolute right-1.5 top-1.5 rounded-md p-1 text-zinc-500 opacity-0 transition hover:bg-white/10 hover:text-white group-hover:opacity-100"
                    >
                      <X className="h-3 w-3" />
                    </button>
                    <div
                      className="flex h-11 w-11 items-center justify-center rounded-xl border font-mono text-xs font-bold shadow-sm"
                      style={{
                        background: hexWithAlpha(surfHex, 0.85),
                        borderColor: hexWithAlpha(borderHex, 0.8),
                        color: accentHex,
                      }}
                    >
                      {app.name.slice(0, 2).toUpperCase()}
                    </div>
                    <div className="w-full min-w-0">
                      <p className="truncate text-xs font-medium text-zinc-100">
                        {app.name}
                      </p>
                      <p className="truncate text-[10px] text-zinc-500">
                        {app.path.split("\\").pop()}
                      </p>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>

        <section>
          <SectionTitle title="Quick Pin Windows Tools" />
          <div className="grid grid-cols-5 gap-2">
            {QUICK_PIN_PRESETS.map((preset) => {
              const Icon = preset.icon;
              const already = config.pinned_apps.some(
                (p) => p.path.toLowerCase() === preset.path.toLowerCase()
              );
              return (
                <button
                  key={preset.id}
                  disabled={already}
                  onClick={() => quickPin(preset)}
                  className={`flex flex-col items-center gap-1.5 rounded-xl border p-2.5 text-center transition ${
                    already
                      ? "cursor-default border-white/[0.06] bg-white/[0.03] opacity-45"
                      : "border-white/[0.09] bg-black/28 hover:border-[var(--rl-accent-border)] hover:bg-white/[0.07] active:scale-[0.97]"
                  }`}
                >
                  <div
                    className="flex h-8 w-8 items-center justify-center rounded-lg border border-white/[0.08] bg-white/[0.05]"
                    style={{ color: accentHex }}
                  >
                    <Icon className="h-4 w-4" />
                  </div>
                  <span className="truncate text-[11px] font-medium text-zinc-200">
                    {preset.name}
                  </span>
                </button>
              );
            })}
          </div>
        </section>

        <section>
          <SectionTitle title="Add Custom App" />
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
                placeholder="Executable path (.exe) or ms-settings: URI"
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
