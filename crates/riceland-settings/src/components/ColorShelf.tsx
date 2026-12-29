import type React from "react";
import { useEffect, useRef, useState } from "react";
import type { PresetInfo } from "../types";
import { hexToHsl, hslToHex, rgb6 } from "../lib/color";
import { clamp, trackPointer } from "../lib/pointer";

const GREY = 0.05;

function colorAt(x: number, y: number): string {
  const l = 0.96 - y * 0.91;
  return x < GREY ? hslToHex(0, 0, l) : hslToHex(((x - GREY) / (1 - GREY)) * 359.9, 0.78, l);
}

export function ColorShelf({
  parts,
  part,
  onPart,
  color,
  opacity,
  presets,
  preset,
  face,
  onStart,
  onColor,
  onOpacity,
  onPreset,
}: {
  parts?: { key: string; label: string; color: string }[];
  part?: string;
  onPart?: (key: string) => void;
  color: string;
  opacity: number | null;
  presets: PresetInfo[];
  preset: string;
  face: (p: PresetInfo) => { base: string; mark: string };
  onStart: () => void;
  onColor: (hex: string) => void;
  onOpacity: (v: number) => void;
  onPreset: (id: string) => void;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [hex, setHex] = useState<string | null>(null);

  useEffect(() => {
    const el = canvas.current;
    const ctx = el?.getContext("2d");
    if (!el || !ctx) return;
    for (let x = 0; x < el.width; x++) {
      for (let y = 0; y < el.height; y++) {
        ctx.fillStyle = colorAt(x / (el.width - 1), y / (el.height - 1));
        ctx.fillRect(x, y, 1, 1);
      }
    }
  }, []);

  const { h, s, l } = hexToHsl(color);
  const at = {
    x: s < 0.08 ? GREY / 2 : GREY + (h / 360) * (1 - GREY),
    y: clamp((0.96 - l) / 0.91, 0, 1),
  };
  const drag = (e: React.PointerEvent<HTMLElement>, pick: (x: number, y: number) => void) => {
    if (e.button !== 0) return;
    const box = e.currentTarget.getBoundingClientRect();
    const read = (ev: { clientX: number; clientY: number }) =>
      pick(
        clamp((ev.clientX - box.left) / box.width, 0, 1),
        clamp((ev.clientY - box.top) / box.height, 0, 1)
      );
    onStart();
    read(e);
    trackPointer(e, (_dx, _dy, ev) => read(ev), () => {}, 0);
  };
  const nudge = (dx: number, dy: number) => {
    onStart();
    onColor(colorAt(clamp(at.x + dx, 0, 1), clamp(at.y + dy, 0, 1)));
  };

  return (
    <>
      <div className="themes" role="group" aria-label="Themes">
        {presets.map((p) => {
          const { base, mark } = face(p);
          return (
            <button key={p.id} title={p.name} aria-pressed={p.id === preset} onClick={() => onPreset(p.id)}>
              <span style={{ background: base }}>
                <i style={{ background: mark }} />
              </span>
              <small>{p.name}</small>
            </button>
          );
        })}
      </div>
      {parts && (
        <div className="parts" role="group" aria-label="Part to colour">
          {parts.map((p) => (
            <button
              key={p.key}
              title={p.label}
              aria-label={p.label}
              aria-pressed={p.key === part}
              onClick={() => onPart?.(p.key)}
              style={{ background: p.color }}
            />
          ))}
        </div>
      )}
      <div className="mixer">
      <div
        className="spectrum"
        role="slider"
        tabIndex={0}
        aria-label="Colour"
        aria-valuenow={Math.round(h)}
        aria-valuetext={color}
        onPointerDown={(e) => drag(e, (x, y) => onColor(colorAt(x, y)))}
        onKeyDown={(e) => {
          const step = { ArrowLeft: [-0.01, 0], ArrowRight: [0.01, 0], ArrowUp: [0, -0.03], ArrowDown: [0, 0.03] }[e.key];
          if (!step) return;
          e.preventDefault();
          nudge(step[0], step[1]);
        }}
      >
        <canvas ref={canvas} width={240} height={48} />
        <i style={{ left: `${at.x * 100}%`, top: `${at.y * 100}%`, background: color }} />
      </div>
        <input
          aria-label="Hex colour"
          spellCheck={false}
          maxLength={7}
          value={hex ?? color}
          onFocus={() => {
            onStart();
            setHex(color);
          }}
          onBlur={() => setHex(null)}
          onChange={(e) => {
            setHex(e.target.value);
            if (/^#?[0-9a-f]{6}$/i.test(e.target.value)) onColor(rgb6(e.target.value));
          }}
        />
      </div>
      {opacity !== null && (
        <div
          className="fade"
          role="slider"
          tabIndex={0}
          aria-label="Opacity"
          title="Opacity"
          aria-valuenow={Math.round(opacity * 100)}
          onPointerDown={(e) => drag(e, (_x, y) => onOpacity(1 - y))}
          onKeyDown={(e) => {
            if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return;
            e.preventDefault();
            onStart();
            onOpacity(clamp(opacity + (e.key === "ArrowUp" ? 0.02 : -0.02), 0, 1));
          }}
        >
          <span style={{ background: `linear-gradient(${color}, transparent)` }} />
          <i style={{ top: `${(1 - opacity) * 100}%` }} />
        </div>
      )}
    </>
  );
}
