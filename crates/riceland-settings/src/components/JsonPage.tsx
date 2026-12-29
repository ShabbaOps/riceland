import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { FolderOpen, RotateCcw } from "lucide-react";
import type { SystemSnapshot } from "../types";

export interface Draft {
  saved: string;
  text: string;
}

const print = (snap: SystemSnapshot) => JSON.stringify(snap.config, null, 2);

export function JsonPage({
  path,
  draft,
  onDraft,
  flush,
  reload,
}: {
  path: string;
  draft: Draft | null;
  onDraft: (draft: Draft | null) => void;
  flush: () => Promise<void>;
  reload: () => Promise<void>;
}) {
  const [error, setError] = useState<string | null>(null);
  const dirty = draft !== null && draft.text !== draft.saved;

  const read = async () => {
    await flush();
    return print(await invoke<SystemSnapshot>("get_snapshot"));
  };
  const load = async () => {
    try {
      const raw = await read();
      onDraft({ saved: raw, text: raw });
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  };
  useEffect(() => {
    if (!dirty) load();
  }, []);
  useEffect(() => {
    const refresh = () => {
      if (!dirty) load();
    };
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [dirty]);

  const apply = async () => {
    if (!draft || !dirty) return;
    try {
      const config = JSON.parse(draft.text);
      if ((await read()) !== draft.saved) {
        setError("Changed elsewhere");
        return;
      }
      await invoke("save_config", { config, fromJson: true });
      await reload();
      await load();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  return (
    <main className="settings json">
      <header title={path}>config.json</header>
      <textarea
        aria-label="config.json"
        spellCheck={false}
        value={draft?.text ?? ""}
        onChange={(e) => onDraft({ saved: draft?.saved ?? "", text: e.target.value })}
        onKeyDown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
            e.preventDefault();
            apply();
          }
        }}
      />
      <footer>
        <button className="btn-round" title="Open folder" aria-label="Open folder" onClick={() => invoke("open_config_folder")}>
          <FolderOpen size={17} />
        </button>
        <button className="btn-round" title="Undo changes" aria-label="Undo changes" onClick={load}>
          <RotateCcw size={16} />
        </button>
        <span role="alert">{error}</span>
        <button className="btn" disabled={!dirty} onClick={apply}>
          Save
        </button>
      </footer>
    </main>
  );
}
