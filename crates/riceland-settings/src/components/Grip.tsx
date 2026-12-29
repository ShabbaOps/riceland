import type React from "react";
import { clamp, trackPointer } from "../lib/pointer";

export function Grip({
  label,
  value,
  limits,
  initial,
  cursor,
  shape,
  style,
  read,
  onStart,
  onChange,
  onStop,
}: {
  label: string;
  value: number;
  limits: readonly [number, number];
  initial?: number;
  cursor: string;
  shape: "x" | "y" | "dot" | "corner-left" | "corner-right";
  style: React.CSSProperties;
  read: (dx: number, dy: number) => number;
  onStart: () => void;
  onChange: (v: number) => void;
  onStop: (cancelled?: boolean) => void;
}) {
  const set = (v: number) => onChange(clamp(Math.round(v), limits[0], limits[1]));
  const once = (v: number) => {
    onStart();
    set(v);
    onStop();
  };
  return (
    <div
      role="slider"
      tabIndex={0}
      aria-label={label}
      aria-valuenow={value}
      aria-valuemin={limits[0]}
      aria-valuemax={limits[1]}
      className={`grip grip-${shape}`}
      style={{ ...style, cursor }}
      onClick={(e) => e.stopPropagation()}
      onPointerDown={(e) => {
        if (e.button !== 0) return;
        e.stopPropagation();
        const el = e.currentTarget;
        el.dataset.active = "true";
        onStart();
        trackPointer(
          e,
          (dx, dy) => set(value + read(dx, dy)),
          (_moved, ev) => {
            delete el.dataset.active;
            onStop(ev.type === "pointercancel");
          },
          2
        );
      }}
      onDoubleClick={() => initial !== undefined && once(initial)}
      onKeyDown={(e) => {
        const up = e.key === "ArrowUp" || e.key === "ArrowRight";
        if (!up && e.key !== "ArrowDown" && e.key !== "ArrowLeft") return;
        e.preventDefault();
        e.stopPropagation();
        once(value + (up ? 1 : -1));
      }}
    >
      <span />
      <em className="grip-tip">
        {label}
        <b>{value}</b>
      </em>
    </div>
  );
}
