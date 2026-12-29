import type React from "react";

export interface Point {
  x: number;
  y: number;
}

export function clamp(v: number, lo: number, hi: number): number {
  return Math.max(lo, Math.min(hi, v));
}

export function trackPointer(
  e: React.PointerEvent,
  onMove: (dx: number, dy: number, ev: PointerEvent) => void,
  onEnd: (moved: boolean, ev: PointerEvent) => void,
  threshold = 4
) {
  const { clientX, clientY, pointerId } = e;
  let moved = false;
  const move = (ev: PointerEvent) => {
    if (ev.pointerId !== pointerId) return;
    if (ev.buttons === 0) {
      end(ev);
      return;
    }
    const dx = ev.clientX - clientX;
    const dy = ev.clientY - clientY;
    if (!moved && Math.hypot(dx, dy) < threshold) return;
    moved = true;
    onMove(dx, dy, ev);
  };
  const end = (ev: PointerEvent) => {
    if (ev.pointerId !== pointerId) return;
    window.removeEventListener("pointermove", move);
    window.removeEventListener("pointerup", end);
    window.removeEventListener("pointercancel", end);
    window.removeEventListener("keydown", escape, true);
    onEnd(moved, ev);
  };
  const escape = (ev: KeyboardEvent) => {
    if (ev.key !== "Escape") return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    end(new PointerEvent("pointercancel", { pointerId }));
  };
  window.addEventListener("pointermove", move);
  window.addEventListener("pointerup", end);
  window.addEventListener("pointercancel", end);
  window.addEventListener("keydown", escape, true);
}
