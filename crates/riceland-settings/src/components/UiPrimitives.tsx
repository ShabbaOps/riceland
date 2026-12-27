import type React from "react";
import { toHex8, toRgb6 } from "../lib/studio";

export function SectionTitle({
  title,
  right,
}: {
  title: string;
  right?: React.ReactNode;
}) {
  return (
    <div className="mb-2.5 flex items-center justify-between">
      <h2 className="text-[11px] font-medium tracking-wide text-zinc-400">
        {title}
      </h2>
      {right}
    </div>
  );
}

export function GlassPanel({
  children,
  className = "",
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      className={`rounded-xl border border-white/[0.08] bg-black/28 shadow-[inset_0_1px_0_rgba(255,255,255,0.05)] ${className}`}
    >
      {children}
    </div>
  );
}

export function SettingRow({
  label,
  desc,
  children,
  onClick,
}: {
  label: string;
  desc?: string;
  children: React.ReactNode;
  onClick?: () => void;
}) {
  return (
    <div
      onClick={onClick}
      className={`flex items-center justify-between gap-4 px-4 py-3 ${
        onClick ? "cursor-pointer transition hover:bg-white/[0.03]" : ""
      }`}
    >
      <div className="min-w-0">
        <div className="text-[12.5px] font-medium text-zinc-100">{label}</div>
        {desc && (
          <div className="mt-0.5 text-[11px] leading-snug text-zinc-400">
            {desc}
          </div>
        )}
      </div>
      {children}
    </div>
  );
}

export function Toggle({
  checked,
  onChange,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
}) {
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className="relative h-5 w-9 shrink-0 rounded-full transition-colors duration-150"
      style={{
        background: checked
          ? "var(--rl-accent, #818cf8)"
          : "rgba(255, 255, 255, 0.14)",
      }}
    >
      <span
        className={`absolute left-0.5 top-0.5 h-4 w-4 rounded-full shadow-sm transition-transform duration-150 ${
          checked ? "translate-x-4 bg-zinc-950" : "translate-x-0 bg-zinc-200"
        }`}
      />
    </button>
  );
}

export function SliderRow({
  label,
  value,
  min,
  max,
  step,
  suffix,
  onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  suffix: string;
  onChange: (v: number) => void;
}) {
  const pct = Math.max(
    0,
    Math.min(100, ((value - min) / Math.max(1, max - min)) * 100)
  );
  return (
    <div className="space-y-1.5 px-4 py-2.5">
      <div className="flex items-center justify-between text-xs">
        <span className="font-medium text-zinc-200">{label}</span>
        <span className="font-mono text-[11px] tabular-nums text-zinc-400">
          {value}
          {suffix}
        </span>
      </div>
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        onChange={(e) => onChange(parseFloat(e.target.value))}
        className="rl-slider"
        style={{ "--rl-pct": `${pct}%` } as React.CSSProperties}
      />
    </div>
  );
}

export function SwatchChip({
  label,
  value,
  onChange,
}: {
  label: string;
  value: string;
  onChange: (v: string) => void;
}) {
  const rgb = toRgb6(value);
  return (
    <label className="group flex cursor-pointer items-center gap-2 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2.5 py-1.5 transition hover:border-white/20 hover:bg-white/[0.06]">
      <span
        className="relative h-4 w-4 shrink-0 overflow-hidden rounded-full ring-1 ring-white/25"
        style={{ background: rgb }}
      >
        <input
          type="color"
          value={rgb}
          onChange={(e) => onChange(toHex8(e.target.value))}
          className="absolute inset-0 h-full w-full cursor-pointer opacity-0"
        />
      </span>
      <span className="truncate text-[11px] font-medium text-zinc-200">
        {label}
      </span>
    </label>
  );
}
