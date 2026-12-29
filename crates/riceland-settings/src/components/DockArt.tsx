import { Pin, Play, SkipBack, SkipForward } from "lucide-react";
import type { DockItem, PinnedApp } from "../types";
import { pinIcon, useApps } from "../lib/apps";
import type { DockGeometry } from "../lib/dock";
import { Glyph, inkSize } from "./Glyph";

export interface Palette {
  bg: string;
  surface: string;
  border: string;
  accent: string;
  text: string;
  muted: string;
  hover: string;
}

export function DockArt({
  item,
  geo,
  palette,
  pins = [],
  open = [],
}: {
  item: DockItem;
  geo: DockGeometry;
  palette: Palette;
  pins?: PinnedApp[];
  open?: string[];
}) {
  const { icons } = useApps();
  const glyph = 17 * geo.text;
  const tile = (src: string | null | undefined, name: string, key?: string) =>
    src ? (
      <img key={key} className="dock-app" src={src} alt="" draggable={false} style={{ width: geo.icon, height: geo.icon }} />
    ) : (
      <span
        key={key}
        className="dock-tile"
        style={{
          width: geo.icon,
          height: geo.icon,
          borderRadius: geo.icon * 0.26,
          background: palette.surface,
          color: palette.text,
        }}
      >
        <Glyph name={name} size={geo.icon * 0.58} />
      </span>
    );
  switch (item.type) {
    case "divider":
      return <i style={{ width: 1, height: geo.height * 0.46, background: palette.border }} />;
    case "clock":
      return <b className="dock-clock" style={{ color: palette.text, fontSize: 12.5 * geo.text }}>1:42 PM</b>;
    case "media":
      return (
        <span className="dock-media" style={{ color: palette.text, background: palette.surface, height: geo.cell, minWidth: 84 * geo.text, borderRadius: geo.radius }}>
          <SkipBack size={glyph * 0.8} />
          <Play size={glyph * 0.85} fill="currentColor" />
          <SkipForward size={glyph * 0.8} />
        </span>
      );
    case "pins":
      return pins.length === 0 ? (
        <span style={{ color: palette.text, display: "flex", opacity: 0.45 }}>
          <Pin size={geo.icon * 0.7} />
        </span>
      ) : (
        <span style={{ display: "flex", alignItems: "center", gap: geo.spacing }}>
          {pins.map((p) => (
            <span key={p.id} className="dock-window" data-pin={p.id} title={p.name} style={{ width: geo.slot, height: geo.slot }}>
              {tile(icons[pinIcon(p)], /^\w+:\/\//.test(p.path) ? "globe" : "folder")}
            </span>
          ))}
        </span>
      );
    case "windows":
      return (
        <span style={{ display: "flex", alignItems: "center", gap: geo.spacing }}>
          {Array.from({ length: geo.windows }, (_, i) => (
            <span key={i} className="dock-window" style={{ width: geo.slot, height: geo.slot }}>
              {i === 0 && <i className="dock-active" style={{ background: palette.hover, borderRadius: geo.radius }} />}
              {tile(icons[open[i]], i === 0 ? "folder" : "globe")}
              <i className="dock-running" style={{ width: i === 0 ? 14 : 5, height: Math.min(2.5, geo.margin * 0.6), bottom: geo.margin * 0.2, background: palette.accent }} />
            </span>
          ))}
        </span>
      );
    case "icon":
      return (
        <span style={{ color: palette.text, display: "flex" }}>
          <Glyph name={item.glyph} size={inkSize(item.glyph, geo.icon * 0.68)} weight={1} />
        </span>
      );
  }
}
