import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { RicelandConfig, SystemSnapshot } from "../types";

export function useConfig() {
  const [snap, setSnap] = useState<SystemSnapshot | null>(null);
  const [config, setConfig] = useState<RicelandConfig | null>(null);
  const [error, setError] = useState<string | null>(null);
  const timer = useRef<number | null>(null);
  const pending = useRef<RicelandConfig | null>(null);

  const load = useCallback(async () => {
    try {
      const data = await invoke<SystemSnapshot>("get_snapshot");
      setSnap(data);
      setConfig(data.config);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const flush = useCallback(async () => {
    if (timer.current !== null) window.clearTimeout(timer.current);
    timer.current = null;
    const latest = pending.current;
    pending.current = null;
    if (!latest) return;
    try {
      await invoke("save_config", { config: latest, fromJson: false });
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const persist = useCallback(
    (next: RicelandConfig) => {
      setConfig(next);
      pending.current = next;
      if (timer.current === null) timer.current = window.setTimeout(flush, 40);
    },
    [flush]
  );

  const run = useCallback(
    async (command: string, args?: Record<string, unknown>) => {
      await flush();
      try {
        setConfig(await invoke<RicelandConfig>(command, args));
        setError(null);
      } catch (e) {
        setError(String(e));
      }
    },
    [flush]
  );

  const close = useCallback(async () => {
    await flush();
    await invoke("win_close");
  }, [flush]);

  useEffect(() => {
    load();
    const sync = () => {
      if (document.visibilityState === "visible" && pending.current === null) load();
    };
    window.addEventListener("focus", sync);
    document.addEventListener("visibilitychange", sync);
    return () => {
      window.removeEventListener("focus", sync);
      document.removeEventListener("visibilitychange", sync);
    };
  }, [load]);

  return { snap, config, error, setError, persist, run, load, flush, close };
}
