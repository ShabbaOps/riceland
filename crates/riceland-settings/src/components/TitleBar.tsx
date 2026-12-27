import { invoke } from "@tauri-apps/api/core";
import {
  Check,
  Code2,
  Minus,
  Monitor,
  Palette,
  Pin,
  RefreshCw,
  RotateCcw,
  Settings2,
  SlidersHorizontal,
  Square,
  X,
} from "lucide-react";
import ricelandIcon from "../assets/riceland-icon.png";
import type { NavTab } from "../lib/studio";

const NAV_ITEMS: [NavTab, string, typeof Palette][] = [
  ["style", "Style", Palette],
  ["control_center", "Panels", SlidersHorizontal],
  ["displays", "Displays", Monitor],
  ["pinned", "Pinned", Pin],
  ["system", "System", Settings2],
  ["json", "JSON", Code2],
];

export function TitleBar({
  activeTab,
  setActiveTab,
  enabled,
  onToggleEnabled,
  confirmReset,
  onReset,
  restartState,
  onRestart,
  status,
  accentHex,
}: {
  activeTab: NavTab;
  setActiveTab: (v: NavTab) => void;
  enabled: boolean;
  onToggleEnabled: () => void;
  confirmReset: boolean;
  onReset: () => void;
  restartState: "idle" | "restarting" | "done";
  onRestart: () => void;
  status: string | null;
  accentHex: string;
}) {
  return (
    <header
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        if (
          (e.target as HTMLElement).closest(
            "button, input, a, [data-no-win-drag]"
          )
        ) {
          return;
        }
        invoke("win_start_drag");
      }}
      onDoubleClick={(e) => {
        if (
          (e.target as HTMLElement).closest(
            "button, input, a, [data-no-win-drag]"
          )
        ) {
          return;
        }
        invoke("win_toggle_maximize");
      }}
      className="relative flex h-11 shrink-0 select-none items-center justify-between gap-2 border-b border-white/[0.08] bg-black/30 pl-3.5 pr-0"
    >
      <div className="flex min-w-0 items-center gap-2">
        <img
          src={ricelandIcon}
          alt="Riceland Studio"
          draggable={false}
          className="h-5 w-5 shrink-0 rounded-[5px] shadow-sm"
        />
        <span className="truncate text-[13px] font-semibold tracking-tight text-white">
          Riceland Studio
        </span>

        <button
          data-no-win-drag="true"
          onClick={onToggleEnabled}
          className={`flex shrink-0 items-center gap-1.5 rounded-full border px-2 py-0.5 text-[10.5px] font-medium transition active:scale-[0.97] ${
            enabled
              ? "border-emerald-400/25 bg-emerald-500/12 text-emerald-300 hover:bg-emerald-500/20"
              : "border-white/[0.1] bg-white/[0.05] text-zinc-400 hover:bg-white/[0.1] hover:text-zinc-200"
          }`}
        >
          <span
            className={`h-1.5 w-1.5 rounded-full ${
              enabled ? "bg-emerald-400" : "bg-zinc-500"
            }`}
          />
          <span>{enabled ? "Active" : "Paused"}</span>
        </button>

        {status && (
          <span className="truncate text-[11px] font-medium text-zinc-400">
            {status}
          </span>
        )}
      </div>

      <div className="flex h-full shrink-0 items-center" data-no-win-drag="true">
        <nav className="flex items-center gap-0.5 rounded-lg border border-white/[0.08] bg-black/35 p-0.5 text-[11px]">
          {NAV_ITEMS.map(([id, label, Icon]) => (
            <button
              key={id}
              onClick={() => setActiveTab(id)}
              className={`flex items-center gap-1 rounded-md px-2 py-1 font-medium transition active:scale-[0.98] ${
                activeTab === id
                  ? "bg-white/[0.15] text-white shadow-[inset_0_1px_0_rgba(255,255,255,0.12)]"
                  : "text-zinc-400 hover:text-zinc-100"
              }`}
            >
              <Icon className="h-3 w-3" />
              <span>{label}</span>
            </button>
          ))}
        </nav>

        <span className="mx-2 h-4 w-px bg-white/[0.09]" />

        <div className="flex items-center gap-1 pr-2">
          <button
            onClick={onReset}
            className={`flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium transition active:scale-[0.98] ${
              confirmReset
                ? "border-amber-400/60 bg-amber-500/20 text-amber-100"
                : "border-transparent text-zinc-400 hover:border-white/[0.08] hover:bg-white/[0.06] hover:text-zinc-100"
            }`}
          >
            <RotateCcw className="h-3 w-3" />
            {confirmReset && <span>Confirm?</span>}
          </button>

          <button
            onClick={onRestart}
            disabled={restartState === "restarting"}
            className={`flex items-center gap-1 rounded-md border px-2 py-1 text-[11px] font-medium transition active:scale-[0.98] ${
              restartState === "done"
                ? "border-emerald-400/35 bg-emerald-500/15 text-emerald-200"
                : restartState === "restarting"
                  ? "cursor-wait border-white/20 bg-white/[0.1] text-white"
                  : "border-white/[0.09] bg-white/[0.05] text-zinc-200 hover:bg-white/[0.1]"
            }`}
          >
            {restartState === "done" ? (
              <Check className="h-3 w-3" />
            ) : (
              <RefreshCw
                className={`h-3 w-3 ${
                  restartState === "restarting" ? "animate-spin" : ""
                }`}
              />
            )}
          </button>
        </div>

        <span className="h-4 w-px bg-white/[0.09]" />

        <div className="flex h-full items-stretch">
          <button
            type="button"
            aria-label="Minimize"
            onClick={() => invoke("win_minimize")}
            className="flex w-10 items-center justify-center text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
          >
            <Minus className="h-3.5 w-3.5" />
          </button>
          <button
            type="button"
            aria-label="Maximize"
            onClick={() => invoke("win_toggle_maximize")}
            className="flex w-10 items-center justify-center text-zinc-400 transition hover:bg-white/[0.08] hover:text-white"
          >
            <Square className="h-3 w-3" />
          </button>
          <button
            type="button"
            aria-label="Close"
            onClick={() => invoke("win_close")}
            className="flex w-10 items-center justify-center text-zinc-400 transition hover:bg-[#e81123] hover:text-white"
          >
            <X className="h-4 w-4" />
          </button>
        </div>
      </div>

      {restartState === "restarting" && (
        <div className="absolute inset-x-0 bottom-0 h-0.5 overflow-hidden bg-white/10">
          <div
            className="h-full w-1/2 animate-pulse"
            style={{ background: accentHex }}
          />
        </div>
      )}
    </header>
  );
}
