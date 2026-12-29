import { useState } from "react";
import { Pin } from "lucide-react";
import type { AppEntry, PinnedApp } from "../types";
import { pinIcon } from "../lib/apps";
import { Glyph } from "./Glyph";

const isLink = (text: string) => /^(\w{2,}:|\w:[\\/]|\\\\|[\w-]+(\.[\w-]+)+(\/|$))/.test(text);

function nameOf(text: string): string {
  const bare = text.replace(/^\w+:\/\/(www\.)?/, "").replace(/[\\/]+$/, "");
  return /^\w+:\/\//.test(text) ? bare.split("/")[0] : (bare.split(/[\\/]/).pop() ?? bare);
}

export function PinShelf({
  apps,
  icons,
  pins,
  onPin,
  onUnpin,
}: {
  apps: AppEntry[];
  icons: Record<string, string>;
  pins: PinnedApp[];
  onPin: (target: string, name: string) => void;
  onUnpin: (id: string) => void;
}) {
  const [text, setText] = useState("");
  const query = text.trim().toLowerCase();
  const typed = text.trim().replace(/^"|"$/g, "");
  const match = (name: string) => name.toLowerCase().includes(query);
  const pinned = pins.filter((p) => match(p.name));
  const rest = apps.filter((a) => match(a.name) && !pins.some((p) => pinIcon(p) === a.target));
  const own = isLink(typed) ? (/^[\w-]+(\.[\w-]+)+/.test(typed) ? `https://${typed}` : typed) : null;
  const pinOwn = () => {
    if (!own) return;
    onPin(own, nameOf(own));
    setText("");
  };

  return (
    <div className="opener">
      <label className="target">
        <input
          autoFocus
          spellCheck={false}
          aria-label="Find something to pin"
          placeholder="App, link or folder"
          value={text}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || !query) return;
            if (rest[0]) {
              onPin(rest[0].target, rest[0].name);
              setText("");
            } else pinOwn();
          }}
        />
        {own && rest.length === 0 && (
          <button aria-label="Pin this" title="Pin this" onClick={pinOwn}>
            <Pin size={17} />
          </button>
        )}
      </label>
      <div className="app-row" onWheel={(e) => (e.currentTarget.scrollLeft += e.deltaY)}>
        {pinned.map((p) => (
          <button key={p.id} title={`Unpin ${p.name}`} aria-pressed="true" onClick={() => onUnpin(p.id)}>
            {icons[pinIcon(p)] ? <img src={icons[pinIcon(p)]} alt="" draggable={false} /> : <Glyph name="globe" size={30} />}
            <small>{p.name}</small>
          </button>
        ))}
        {rest.map((a) => (
          <button key={a.target} title={`Pin ${a.name}`} aria-pressed="false" onClick={() => onPin(a.target, a.name)}>
            {a.icon && <img src={a.icon} alt="" draggable={false} loading="lazy" />}
            <small>{a.name}</small>
          </button>
        ))}
      </div>
    </div>
  );
}
