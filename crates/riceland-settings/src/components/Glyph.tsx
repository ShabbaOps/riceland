import type { ReactNode } from "react";
import {
  Activity, Bell, BookOpen, Bot, Calendar, Camera, ChevronUp, CloudSun, CodeXml, Folder, Gamepad2, Globe,
  Heart, House, Image, Layers, LayoutGrid, Mail, MessageCircle, Music, Power, Search, Settings, SlidersHorizontal,
  Sparkles, Star, SquareTerminal, Zap, type LucideIcon,
} from "lucide-react";

export const GLYPHS: Record<string, LucideIcon> = {
  grid: LayoutGrid,
  sparkles: Sparkles,
  star: Star,
  heart: Heart,
  zap: Zap,
  house: House,
  search: Search,
  folder: Folder,
  globe: Globe,
  terminal: SquareTerminal,
  code: CodeXml,
  bot: Bot,
  mail: Mail,
  message: MessageCircle,
  music: Music,
  image: Image,
  camera: Camera,
  gamepad: Gamepad2,
  book: BookOpen,
  calendar: Calendar,
  weather: CloudSun,
  bell: Bell,
  activity: Activity,
  sliders: SlidersHorizontal,
  layers: Layers,
  tray: ChevronUp,
  settings: Settings,
  power: Power,
};

const ORIGINAL: Record<string, ReactNode> = {
  grid: [-5.5, 0.9].flatMap((x) =>
    [-5.5, 0.9].map((y) => <rect key={`${x}${y}`} x={x} y={y} width={4.6} height={4.6} rx={1.2} fill="currentColor" stroke="none" />)
  ),
  activity: (
    <g fill="currentColor" stroke="none">
      <rect x={-5.2} y={-0.5} width={2.4} height={5.5} rx={1} />
      <rect x={-1.2} y={-5} width={2.4} height={10} rx={1} />
      <rect x={2.8} y={-2.5} width={2.4} height={7.5} rx={1} />
    </g>
  ),
  tray: <path d="M-4.2 2 0-2.2 4.2 2" strokeWidth={1.7} />,
  sparkles: <path d="M0-5.8V5.8M-5.8 0H5.8M-3.6-3.6 3.6 3.6M3.6-3.6-3.6 3.6" />,
  sliders: (
    <>
      <path d="M-5.5-3.6H5.5M-5.5 0H5.5M-5.5 3.6H5.5" strokeWidth={1.3} />
      <g fill="currentColor" stroke="none">
        <circle cx={-2.2} cy={-3.6} r={1.8} />
        <circle cx={2.4} cy={0} r={1.8} />
        <circle cx={-0.8} cy={3.6} r={1.8} />
      </g>
    </>
  ),
  bell: (
    <>
      <rect x={-4} y={-4.5} width={8} height={7} rx={3.5} />
      <path d="M-5.2 2.5H5.2" />
      <circle cx={0} cy={4.7} r={1.4} fill="currentColor" stroke="none" />
    </>
  ),
  calendar: (
    <>
      <rect x={-5.2} y={-4.2} width={10.4} height={9.4} rx={2} />
      <path d="M-5-1.2H5M-2.4-5.8V-3.4M2.4-5.8V-3.4" />
    </>
  ),
  layers: <path d="M-5.4-3.4 0-1.6 5.4-3.4M-5.4.2 0 2 5.4.2M-5.4 3.8 0 5.6 5.4 3.8" />,
};

export const inkSize = (name: string, ink: number) => (ORIGINAL[name] ? (ink * 18) / 11 : ink * 1.2);

export function Glyph({ name, size, weight = 1.4 }: { name: string; size: number; weight?: number }) {
  const own = ORIGINAL[name];
  if (own)
    return (
      <svg
        width={size}
        height={size}
        viewBox="-9 -9 18 18"
        fill="none"
        stroke="currentColor"
        strokeWidth={weight}
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        {own}
      </svg>
    );
  const Icon = GLYPHS[name] ?? Star;
  return <Icon size={size} strokeWidth={2} aria-hidden="true" />;
}
