import type { LucideIcon } from "lucide-react";
import { useEffect, useRef } from "react";

export interface MenuEntry {
  label: string;
  icon: LucideIcon;
  run: () => void;
  on?: boolean;
  danger?: boolean;
}

export interface OpenMenu {
  x: number;
  y: number;
  entries: MenuEntry[];
}

export function ContextMenu({ menu, onClose }: { menu: OpenMenu; onClose: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const away = (e: Event) => {
      if (!box.current?.contains(e.target as Node)) onClose();
    };
    const lost = () => onClose();
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("blur", lost);
    return () => {
      window.removeEventListener("pointerdown", away, true);
      window.removeEventListener("blur", lost);
    };
  }, [onClose]);
  useEffect(() => box.current?.querySelector("button")?.focus({ preventScroll: true }), [menu]);
  const low = menu.y > window.innerHeight / 2;
  return (
    <div
      ref={box}
      className="ctx"
      role="menu"
      style={{
        left: Math.min(menu.x, window.innerWidth - 216),
        ...(low ? { bottom: window.innerHeight - menu.y } : { top: menu.y }),
      }}
      onKeyDown={(e) => {
        const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
        if (!step) return;
        e.preventDefault();
        const all = [...e.currentTarget.querySelectorAll("button")];
        all[(all.indexOf(document.activeElement as HTMLButtonElement) + step + all.length) % all.length]?.focus();
      }}
    >
      {menu.entries.map(({ label, icon: Icon, run, on, danger }) => (
        <button
          key={label}
          role="menuitem"
          data-on={on}
          data-danger={danger}
          onClick={() => {
            onClose();
            run();
          }}
        >
          <Icon size={16} />
          {label}
        </button>
      ))}
    </div>
  );
}
