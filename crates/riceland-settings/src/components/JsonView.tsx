import { invoke } from "@tauri-apps/api/core";
import { FolderOpen } from "lucide-react";

export function JsonView({
  configPath,
  jsonText,
  setJsonText,
  jsonErr,
  onRevert,
  onApply,
}: {
  configPath: string;
  jsonText: string;
  setJsonText: (v: string) => void;
  jsonErr: string | null;
  onRevert: () => void;
  onApply: () => void;
}) {
  return (
    <main className="flex flex-1 flex-col space-y-3 overflow-hidden p-6">
      <div className="flex items-center justify-between">
        <div>
          <h2 className="text-xs font-semibold text-zinc-100">config.json</h2>
          <p className="text-[11px] text-zinc-400">{configPath}</p>
        </div>
        <div className="flex gap-2">
          <button
            onClick={() => invoke("open_config_folder")}
            className="flex items-center gap-1.5 rounded-lg border border-white/[0.09] bg-white/[0.05] px-3 py-1 text-xs text-zinc-200 transition hover:bg-white/[0.1]"
          >
            <FolderOpen className="h-3.5 w-3.5" />
            <span>Open Folder</span>
          </button>
          <button
            onClick={onRevert}
            className="rounded-lg border border-white/[0.09] bg-white/[0.05] px-3 py-1 text-xs text-zinc-200 transition hover:bg-white/[0.1]"
          >
            Revert
          </button>
          <button
            onClick={onApply}
            className="rounded-lg bg-white px-3 py-1 text-xs font-medium text-zinc-950 transition hover:bg-zinc-200 active:scale-[0.98]"
          >
            Apply JSON
          </button>
        </div>
      </div>

      {jsonErr && (
        <div className="rounded-lg border border-red-400/30 bg-red-500/15 px-3 py-2 text-xs text-red-200">
          {jsonErr}
        </div>
      )}

      <textarea
        value={jsonText}
        onChange={(e) => setJsonText(e.target.value)}
        spellCheck={false}
        className="flex-1 resize-none select-text rounded-xl border border-white/[0.08] bg-black/35 p-4 font-mono text-xs leading-relaxed text-zinc-100 outline-none focus:border-white/25"
      />
    </main>
  );
}
