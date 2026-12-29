export function rgb6(hex: string | null | undefined): string {
  const clean = (hex ?? "").replace("#", "");
  return "#" + (clean.length >= 6 ? clean.slice(0, 6) : "141519").toLowerCase();
}

export function hex8(hex: string): string {
  return rgb6(hex).toUpperCase() + "FF";
}

function channels(hex: string): [number, number, number] {
  const n = parseInt(rgb6(hex).slice(1), 16) || 0;
  return [n >> 16, (n >> 8) & 255, n & 255];
}

export function alpha(hex: string, a: number): string {
  return `rgba(${channels(hex).join(", ")}, ${Math.max(0, Math.min(1, a))})`;
}

export function mix(a: string, b: string, t: number): string {
  const from = channels(a);
  const to = channels(b);
  return (
    "#" +
    from
      .map((v, i) => Math.round(v * (1 - t) + to[i] * t).toString(16).padStart(2, "0"))
      .join("")
  );
}

export function hslToHex(h: number, s: number, l: number): string {
  const a = s * Math.min(l, 1 - l);
  const f = (n: number) => {
    const k = (n + h / 30) % 12;
    const v = l - a * Math.max(-1, Math.min(k - 3, 9 - k, 1));
    return Math.round(v * 255).toString(16).padStart(2, "0");
  };
  return `#${f(0)}${f(8)}${f(4)}`;
}

export function hexToHsl(hex: string): { h: number; s: number; l: number } {
  const [r, g, b] = channels(hex).map((v) => v / 255);
  const max = Math.max(r, g, b);
  const min = Math.min(r, g, b);
  const d = max - min;
  const l = (max + min) / 2;
  if (d === 0) return { h: 0, s: 0, l };
  const s = d / (1 - Math.abs(2 * l - 1));
  const h = max === r ? ((g - b) / d + 6) % 6 : max === g ? (b - r) / d + 2 : (r - g) / d + 4;
  return { h: h * 60, s, l };
}

export function luminance(hex: string): number {
  const [r, g, b] = channels(hex);
  return (r * 0.299 + g * 0.587 + b * 0.114) / 255;
}

export function studioTones(bg: string) {
  const base = luminance(bg) > 0.3 ? mix(bg, "#000000", 0.7) : rgb6(bg);
  const lift = (t: number) => mix(base, "#e8eef6", t);
  return { frame: lift(0.1), raise: lift(0.2), field: lift(0.12) };
}
