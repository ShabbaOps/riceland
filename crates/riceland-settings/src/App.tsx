import type React from "react";
import { invoke } from "@tauri-apps/api/core";
import { useEffect, useRef, useState } from "react";
import type { RicelandConfig } from "./types";
import { mix, rgb6, studioTones } from "./lib/color";
import { AppsProvider, useAppShelf } from "./lib/apps";
import { hasMenu } from "./lib/dock";
import { useCanvas } from "./lib/useCanvas";
import { useConfig } from "./lib/useConfig";
import { JsonPage, type Draft } from "./components/JsonPage";
import { SettingsPage } from "./components/SettingsPage";
import { Sidebar, type View } from "./components/Sidebar";
import { Stage } from "./components/Stage";

export default function App() {
  const { snap, config, error, persist, run, load, flush, close } = useConfig();
  const canvas = useCanvas();
  const apps = useAppShelf(config?.pinned_apps, canvas.open);
  const [view, setView] = useState<View>("dock");
  const [iconId, setIconId] = useState<string | null>(null);
  const [draft, setDraft] = useState<Draft | null>(null);
  const history = useRef<RicelandConfig[]>([]);
  const latest = useRef(config);
  latest.current = config;

  const save = (next: RicelandConfig) => {
    latest.current = next;
    persist(next);
  };
  const remember = () => {
    const now = latest.current;
    if (now && history.current[history.current.length - 1] !== now)
      history.current = [...history.current.slice(-59), now];
  };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "z") return;
      if ((e.target as HTMLElement).closest?.("input, textarea")) return;
      e.preventDefault();
      let prev = history.current.pop();
      const face = (c: RicelandConfig | null) => c && JSON.stringify([c.layout, c.appearance, c.studio]);
      const now = face(latest.current);
      while (prev && face(prev) === now) prev = history.current.pop();
      if (!prev || !latest.current) return;
      save({ ...latest.current, layout: prev.layout, appearance: prev.appearance, studio: prev.studio });
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  useEffect(() => {
    const onMenu = (e: MouseEvent) => {
      if (!(e.target as HTMLElement).closest?.("input, textarea")) e.preventDefault();
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  const ready = config !== null;
  const shown = ready || error !== null;
  useEffect(() => {
    if (shown) invoke("studio_ready");
  }, [shown]);
  useEffect(() => {
    if (ready) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && invoke("win_close");
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [ready]);
  useEffect(() => {
    if (view !== "settings" && view !== "json") return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && setView("dock");
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [view]);

  if (!snap || !config) return <div className="app app-wait">{error}</div>;

  const { studio } = config;
  const chosen = studio.items.find((it) => it.id === iconId);
  const menuHost =
    (hasMenu(chosen) ? chosen : undefined) ??
    studio.items.find((it) => it.id === studio.win_key && hasMenu(it)) ??
    studio.items.find(hasMenu);
  const host = view === "dock" ? chosen : view === "bar" ? undefined : menuHost;
  const bg = rgb6(config.appearance.background_color);
  const accent = rgb6(config.appearance.accent_color);
  const tones = studioTones(bg);
  const go = (to: View, id: string | null = null) => {
    setIconId(id);
    setView(to);
  };

  const sidebar = (at: "left" | "right", tuck: boolean) => (
    <Sidebar
      view={view}
      at={at}
      tuck={tuck}
      onClose={close}
      onView={(v) => go(v, v === "menu" || v === "theme" ? iconId : null)}
    />
  );

  return (
    <AppsProvider value={apps}>
    <div
      className="app"
      style={
        {
          "--frame": tones.frame,
          "--raise": tones.raise,
          "--field": tones.field,
          "--accent": accent,
          "--on-accent": mix(accent, "#000000", 0.8),
        } as React.CSSProperties
      }
    >
      {view === "settings" ? (
        <>
          {sidebar("left", false)}
          <SettingsPage snap={snap} config={config} persist={persist} run={run} reload={load} />
        </>
      ) : view === "json" ? (
        <>
          {sidebar("left", false)}
          <JsonPage path={snap.config_path} draft={draft} onDraft={setDraft} flush={flush} reload={load} />
        </>
      ) : (
        <Stage
          view={view === "menu" && !menuHost ? "dock" : view}
          host={host}
          onHost={setIconId}
          onView={go}
          config={config}
          presets={snap.presets}
          save={save}
          remember={remember}
          run={run}
          canvas={canvas}
          sidebar={sidebar}
          onClose={close}
        />
      )}
      {error && <div className="oops" role="alert">{error}</div>}
    </div>
    </AppsProvider>
  );
}
