import { Braces, Palette, Settings2, X } from "lucide-react";
import icon from "../assets/riceland-icon.png";

export type View = "bar" | "dock" | "menu" | "theme" | "settings" | "json";

const STATES = [
  ["bar", "Bar"],
  ["dock", "Dock"],
  ["menu", "Menu"],
] as const;

export function Sidebar({
  view,
  at,
  tuck,
  onView,
  onClose,
}: {
  view: View;
  at: "left" | "right";
  tuck: boolean;
  onView: (v: View) => void;
  onClose: () => void;
}) {
  return (
    <nav className="side" data-at={at} data-tuck={tuck}>
      <img src={icon} alt="Riceland" draggable={false} />
      <div className="side-states">
        {STATES.map(([id, label]) => (
          <button
            key={id}
            title={label}
            aria-label={label}
            aria-current={view === id ? "page" : undefined}
            onClick={() => onView(id)}
            className={`side-state side-${id}`}
          >
            <i />
          </button>
        ))}
      </div>
      <div className="side-extra">
        <button
          title="Theme"
          aria-label="Theme"
          aria-current={view === "theme" ? "page" : undefined}
          onClick={() => onView("theme")}
        >
          <Palette size={20} />
        </button>
        <button
          title="Settings"
          aria-label="Settings"
          aria-current={view === "settings" ? "page" : undefined}
          onClick={() => onView("settings")}
        >
          <Settings2 size={19} />
        </button>
        <button
          title="config.json"
          aria-label="config.json"
          aria-current={view === "json" ? "page" : undefined}
          onClick={() => onView("json")}
        >
          <Braces size={19} />
        </button>
        <button title="Close" aria-label="Close" onClick={onClose}>
          <X size={20} />
        </button>
      </div>
    </nav>
  );
}
