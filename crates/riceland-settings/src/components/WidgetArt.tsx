import type React from "react";
import {
  Activity, Bell, Bluetooth, CalendarDays, ChevronLeft, ChevronRight, ChevronUp, Clock, LayoutGrid, ListEnd,
  MonitorSmartphone, Moon, Music, Pause, Power, Scissors, Settings2, SkipBack, SkipForward, SlidersHorizontal, Sun, Sunset, Volume2, Wifi, X, type LucideIcon,
} from "lucide-react";
import type { AppEntry, WidgetId } from "../types";
import { familiar, useApps } from "../lib/apps";
import { mix } from "../lib/color";
import { panelCells, panelItems, WIDGETS } from "../lib/grid";
import { clamp } from "../lib/pointer";
import type { Palette } from "./DockArt";
import { Glyph } from "./Glyph";

export const WIDGET_ICONS: Record<WidgetId, LucideIcon> = {
  apps: LayoutGrid,
  calendar: CalendarDays,
  notifications: Bell,
  media: Music,
  clock: Clock,
  usage: Activity,
  tray: ChevronUp,
  volume: Volume2,
  brightness: Sun,
  wifi: Wifi,
  bluetooth: Bluetooth,
  focus: Moon,
  night_light: Sunset,
  snip: Scissors,
  project: MonitorSmartphone,
  controls: SlidersHorizontal,
};

const USAGE = [
  { name: "Claude", short: 42, week: 61 },
  { name: "Codex", short: 12, week: 30 },
];
const NOTES = [
  ["Mail · Lunch", "Are we still on for one?"],
  ["Calendar · Design review", "Starts in 10 minutes"],
  ["Messages · Sam", "Sent you the photos"],
];
const SPARE = ["folder", "globe", "terminal", "code", "music", "mail", "message", "image", "camera", "gamepad", "book", "settings"];

const at = (left: number, top: number, width: number, height: number): React.CSSProperties => ({
  position: "absolute",
  left,
  top,
  width: Math.max(0, width),
  height: Math.max(0, height),
});

const TRAY_GAP = 6;
const TRAY_LEAST = 26;

function trayShape(count: number, width: number, height: number) {
  const each = (room: number, n: number) => (room + TRAY_GAP) / n - TRAY_GAP;
  const shapes = Array.from({ length: Math.max(1, count) }, (_, i) => {
    const rows = Math.ceil(Math.max(1, count) / (i + 1));
    return { cols: i + 1, rows, w: each(width, i + 1), h: each(height, rows) };
  });
  const best = shapes.reduce((a, b) => (Math.min(b.w, b.h) >= Math.min(a.w, a.h) ? b : a));
  if (Math.min(best.w, best.h) >= TRAY_LEAST) return best;
  const most = (room: number) => Math.max(1, Math.floor((room + TRAY_GAP) / (TRAY_LEAST + 4 + TRAY_GAP)));
  const cols = most(width - 8);
  const rows = most(height);
  return { cols, rows, w: each(width - 8, cols), h: each(height, rows) };
}

function Month({ w, h, palette }: { w: number; h: number; palette: Palette }) {
  const now = new Date();
  const first = new Date(now.getFullYear(), now.getMonth(), 1).getDay();
  const days = new Date(now.getFullYear(), now.getMonth() + 1, 0).getDate();
  const col = Math.max(140, w - 24) / 7;
  const room = Math.max(72, h - 66);
  const step = clamp(room / 6, 14, 60);
  const tall = clamp(step - 2, 12, 32);
  const inset = clamp((col - 26) / 2, 3, 10);
  const top = 56 + Math.max(0, (room - step * 6) / 2);
  return (
    <>
      <b style={at(12, 10, w - 78, 20)}>{now.toLocaleDateString("en", { month: "long", year: "numeric" })}</b>
      <span className="wgt-chip" style={at(w - 60, 10, 22, 20)}>
        <ChevronLeft size={14} />
      </span>
      <span className="wgt-chip" style={at(w - 34, 10, 22, 20)}>
        <ChevronRight size={14} />
      </span>
      {["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"].map((d, i) => (
        <small key={d} className="wgt-mid" style={at(12 + i * col, 38, col, 16)}>
          {d}
        </small>
      ))}
      {Array.from({ length: days }, (_, i) => {
        const slot = first + i;
        return (
          <span
            key={i}
            className="wgt-mid"
            style={{
              ...at(12 + (slot % 7) * col + inset, top + Math.floor(slot / 7) * step, col - inset * 2, tall),
              ...(i + 1 === now.getDate() ? { background: palette.accent, color: palette.bg } : {}),
            }}
          >
            {i + 1}
          </span>
        );
      })}
    </>
  );
}

function sortApps(list: AppEntry[], pins: string[]): [AppEntry[], AppEntry[]] {
  const keys = new Set(pins.map((p) => (p.split(/[\\/]/).pop() ?? p).replace(/\.lnk$/i, "").toLowerCase()));
  const pinned = list.filter((a) => keys.has(a.name.toLowerCase()));
  return [pinned, list.filter((a) => !pinned.includes(a))];
}

function AppsArt({ w, h, list, pins }: { w: number; h: number; list: AppEntry[]; pins: string[] }) {
  const [pinned, rest] = sortApps(list, pins);
  const split = pinned.length > 0 && rest.length > 0;
  const room = h - 96 - (split ? 10 : 0);
  const wide = Math.max(120, w - 30);
  const cols = clamp(Math.floor((wide + 6) / 82), 2, 10);
  const across = (wide - 6 * (cols - 1)) / cols;
  const fitted = (n: number) => (room + 6) / n - 6;
  const least = Math.max(1, Math.floor((room + 6) / 80));
  const rows = fitted(least) > 104 && fitted(least + 1) >= 60 ? least + 1 : least;
  const tall = clamp(fitted(rows), 8, 104);
  const pinnedRows = Math.ceil(pinned.length / cols);
  const shown = [
    ...pinned.slice(0, rows * cols).map((app, i) => ({ app, row: Math.floor(i / cols), col: i % cols })),
    ...rest
      .slice(0, Math.max(0, rows - pinnedRows) * cols)
      .map((app, i) => ({ app, row: pinnedRows + Math.floor(i / cols), col: i % cols })),
  ];
  const line = split && pinnedRows < rows;
  return (
    <>
      <span className="wgt-field" style={at(12, 10, w - 24, 32)}>
        Type to search apps…
      </span>
      {line && <i className="wgt-line" style={at(16, 53 + pinnedRows * (tall + 6), w - 32, 1)} />}
      {shown.map(({ app, row, col }) => (
        <span
          key={app.target}
          className="wgt-app"
          style={at(12 + col * (across + 6), 50 + row * (tall + 6) + (line && row >= pinnedRows ? 10 : 0), across, tall)}
        >
          {app.icon ? <img src={app.icon} alt="" draggable={false} /> : <Glyph name="layers" size={28} />}
          <small>{app.name}</small>
        </span>
      ))}
      <span className="wgt-chip wgt-foot" style={at(12, h - 38, Math.min(92, w - 64), 28)}>
        <Settings2 size={14} />
        {Math.min(92, w - 64) > 80 && "Settings"}
      </span>
      <span className="wgt-chip" style={at(w - 44, h - 38, 32, 28)}>
        <Power size={14} />
      </span>
    </>
  );
}

const STATES: Partial<Record<WidgetId, string>> = {
  wifi: "Home",
  bluetooth: "Off",
  focus: "Off",
  night_light: "On",
  snip: "Capture",
  project: "Displays",
};
const LABELS: Partial<Record<WidgetId, string>> = { night_light: "Night Light", snip: "Screen Snip" };

export function WidgetArt({
  widget,
  w,
  h,
  palette,
  tray,
  pins,
  off,
  onCross,
}: {
  widget: WidgetId;
  w: number;
  h: number;
  palette: Palette;
  tray: number | null;
  pins: string[];
  off?: WidgetId[];
  onCross?: (id: WidgetId) => void;
}) {
  const { list } = useApps();
  const { bg, surface, border, text, muted, accent } = palette;
  const Icon = WIDGET_ICONS[widget];
  const look = {
    color: text,
    "--card": mix(bg, surface, 0.34),
    "--line": border,
    "--chip": surface,
    "--soft": muted,
    "--lit": accent,
    "--glow": mix(bg, accent, 0.22),
  } as React.CSSProperties;
  const meter = (v: number, box: React.CSSProperties) => (
    <i className="wgt-meter" style={box}>
      <i style={{ width: `${v}%` }} />
    </i>
  );
  const card = (children: React.ReactNode) => (
    <div className="wgt wgt-card" style={look}>
      {children}
    </div>
  );
  const mid = h / 2;

  switch (widget) {
    case "controls": {
      const { titled, cells } = panelCells(w, h, panelItems(off));
      return card(
        <div className="wgt-panel" data-edit={onCross !== undefined}>
          {titled && <b className="wgt-title" style={at(12, 8, w - 24, 20)}>Control Panel</b>}
          {cells.map((c) => (
            <div key={c.id} className="wgt-part" style={{ left: c.x, top: c.y, width: c.w, height: c.h }}>
              <WidgetArt widget={c.id} w={c.w} h={c.h} palette={palette} tray={tray} pins={pins} />
              {onCross && (
                <button
                  className="wgt-cross"
                  aria-label={`Remove ${WIDGETS[c.id].name}`}
                  title={`Remove ${WIDGETS[c.id].name}`}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={() => onCross(c.id)}
                >
                  <X size={10} strokeWidth={3} />
                </button>
              )}
            </div>
          ))}
        </div>
      );
    }
    case "volume":
    case "brightness": {
      const level = widget === "volume" ? 62 : 78;
      if (w <= 100)
        return (
          <div className="wgt wgt-button" style={look}>
            <Icon size={18} />
            <small>{level}%</small>
            <i className="wgt-level">
              <i style={{ width: `${level}%` }} />
            </i>
          </div>
        );
      const track = w - 46 - (w > 180 ? 78 : 48);
      return card(
        <>
          <span className="wgt-chip" style={at(12, mid - 13, 26, 26)}>
            <Icon size={15} />
          </span>
          {meter(level, at(46, mid - 2.6, track, 5.2))}
          <b className="wgt-knob" style={{ left: 46 + (track * level) / 100, top: mid }} />
          {w > 180 && (
            <em className="wgt-end" style={at(w - 76, mid - 12, 32, 24)}>
              {level}%
            </em>
          )}
          <span className="wgt-chip" style={at(w - 40, mid - 13, 28, 26)}>
            {widget === "volume" ? <ListEnd size={14} /> : <ChevronRight size={15} />}
          </span>
        </>
      );
    }
    case "apps":
      return card(<AppsArt w={w} h={h} list={list} pins={pins} />);
    case "tray": {
      const tall = h > 90;
      const count = tray ?? SPARE.length;
      const top = tall ? 34 : 12;
      const shape = trayShape(count, w - 24, h - 10 - top);
      const shown = Math.min(count, shape.cols * shape.rows);
      const icon = clamp(Math.min(shape.w, shape.h) * 0.56, 14, 36);
      return card(
        <>
          {tall && <b style={at(12, 8, w - 56, 20)}>System Tray</b>}
          {tall && (
            <small className="wgt-end" style={at(w - 42, 8, 30, 20)}>
              {count}
            </small>
          )}
          {Array.from({ length: shown }, (_, i) => (
            <span
              key={i}
              className="wgt-chip wgt-cell"
              style={at(
                12 + (i % shape.cols) * (shape.w + TRAY_GAP),
                top + Math.floor(i / shape.cols) * (shape.h + TRAY_GAP),
                shape.w,
                shape.h
              )}
            >
              <Glyph name={SPARE[i % SPARE.length]} size={icon} />
            </span>
          ))}
        </>
      );
    }
    case "calendar":
      return card(<Month w={w} h={h} palette={palette} />);
    case "notifications": {
      const room = Math.max(52, h - 48);
      const fit = Math.max(1, Math.floor((room + 6) / 58));
      const step = (room + 6) / fit;
      return card(
        <>
          <b style={at(12, 9, w - 126, 22)}>Notifications ({NOTES.length})</b>
          <span className="wgt-chip" style={at(w - 102, 9, 60, 22)}>
            Clear all
          </span>
          <span className="wgt-chip" style={at(w - 36, 9, 24, 22)}>
            <Glyph name="bell" size={18} />
          </span>
          {NOTES.slice(0, fit).map(([title, body], i) => (
            <div key={title} className="wgt-note" style={at(12, 38 + i * step, w - 24, step - 6)}>
              <span>{title}</span>
              <X size={13} />
              <small>{body}</small>
            </div>
          ))}
        </>
      );
    }
    case "media": {
      const tall = h > 110;
      const art = Math.min(44, h - 20);
      const after = w >= 186 ? 22 + art : 12;
      const room = w - after - 120;
      const left = tall
        ? (w - 108) / 2
        : room > 56
          ? w - 120
          : ((w >= 186 ? 12 + art : 0) + w - 108) / 2;
      const keys = tall ? h - 36 : mid - 13;
      const words = tall ? at(after, 14, w - after - 12, art - 8) : at(after, mid - 18, left - 8 - after, 36);
      return card(
        <>
          {w >= 186 && (
            <span className="wgt-chip" style={at(12, 10, art, art)}>
              <Music size={18} color={muted} />
            </span>
          )}
          {(tall || room > 56) && (
            <span className="wgt-song" style={words}>
              <b>Midnight City</b>
              <small>M83</small>
            </span>
          )}
          {tall && meter(34, at(12, h - 47, w - 24, 4))}
          {[SkipBack, Pause, SkipForward].map((Key, i) => (
            <span key={i} className={`wgt-chip ${i === 1 ? "wgt-on" : ""}`} style={at(left + i * 38, keys, 32, 26)}>
              <Key size={13} fill="currentColor" />
            </span>
          ))}
        </>
      );
    }
    case "clock": {
      const now = new Date();
      const wide = w >= 160;
      const lift = h > 100 ? 30 : wide ? 18 : 0;
      const name = wide ? "long" : "short";
      return card(
        <>
          <b className="wgt-time" style={at(0, 0, w, h - lift)}>
            {now.toLocaleTimeString("en", { hour: "numeric", minute: "2-digit" }).replace(/ .*/, "")}
          </b>
          {lift > 0 && (
            <small className="wgt-mid wgt-date" style={at(0, mid + 6, w, 20)}>
              {now.toLocaleDateString("en-GB", { weekday: name, day: "numeric", month: name }).replace(",", "")}
            </small>
          )}
        </>
      );
    }
    case "usage": {
      if (!(w > 190 && h > 120)) {
        const step = (h - 16) / USAGE.length;
        return card(
          USAGE.map((u, i) => (
            <span key={u.name}>
              <small className="wgt-name" style={at(12, 8 + step * (i + 0.5) - 8, 48, 16)}>
                {u.name}
              </small>
              {meter(u.short, at(64, 8 + step * (i + 0.5) - 2.6, w - 76, 5.2))}
            </span>
          ))
        );
      }
      const wide = (w - 24 - 10 * (USAGE.length - 1)) / USAGE.length;
      const step = clamp(Math.max(46, h - 58) / 2, 23, 56);
      const drop = clamp(step - 8, 14, 17);
      return card(
        <>
          <b style={at(12, 8, w - 24, 18)}>AI Usage</b>
          {USAGE.map((u, i) => {
            const x = 12 + i * (wide + 10);
            return (
              <span key={u.name}>
                <small className="wgt-name" style={at(x, 30, wide, 16)}>
                  {u.name}
                </small>
                {([["5h", u.short], ["7d", u.week]] as const).map(([label, v], row) => (
                  <span key={label}>
                    <small style={at(x, 48 + row * step, 26, 13)}>{label}</small>
                    <em className="wgt-end" style={at(x + 24, 48 + row * step, wide - 24, 13)}>
                      {v}%
                    </em>
                    {meter(v, at(x, 48 + row * step + drop, wide, 5))}
                  </span>
                ))}
              </span>
            );
          })}
        </>
      );
    }
    default: {
      const on = widget === "wifi" || widget === "night_light";
      const more = widget === "wifi" || widget === "bluetooth";
      const wide = w > 100;
      const size = wide ? (h > 100 ? "wgt-big" : "wgt-wide") : "wgt-button";
      return (
        <div className={`wgt ${size} ${on ? "wgt-on" : ""}`} style={look}>
          {size !== "wgt-wide" && <Icon size={wide ? 26 : 19} />}
          <span className="wgt-words" style={{ maxWidth: wide ? w - 12 - (more ? 37 : 20) : w - 4 }}>
            <b>{wide ? (LABELS[widget] ?? WIDGETS[widget].name) : WIDGETS[widget].name}</b>
            {wide && <small>{STATES[widget]}</small>}
          </span>
          {more ? (
            <i className="wgt-more">
              <ChevronRight size={wide ? 15 : 12} />
            </i>
          ) : (
            on && <i className="wgt-dot" />
          )}
        </div>
      );
    }
  }
}
