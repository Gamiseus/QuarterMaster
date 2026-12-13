// The crater maker: a crater in the game's look, made from a few settings and a seed. The
// game's crater (sprites/crater.png) is a dark, half-clear splash thrown out in spikes, a
// lighter floor in the middle with a fine outline, and stones scattered round it; the game
// draws it at size/10 at a random turn, so it is drawn round, with nothing that points a way.

import { seeded, type Point } from "./debris";

export interface CraterSettings {
  /** The picture's size in pixels (twice the game's box, for 2x art). */
  width: number;
  height: number;
  /** How many spikes the splash throws out (4 to 40). */
  spikes: number;
  /** How far they reach, from 0 (a round splash) to 1 (to the picture's edge). */
  reach: number;
  /** The floor's size, a share of the splash's middle (0 to 1). */
  floor: number;
  /** Stones scattered round it (0 to 60). */
  stones: number;
}

export interface Stone {
  x: number;
  y: number;
  r: number;
}

/** The splash's outline, point by point; a tip is drawn sharp, the rest rounded. */
export interface SplashPoint extends Point {
  tip: boolean;
}

export interface CraterPlan {
  width: number;
  height: number;
  /** The middle, and the reach the splash may not pass. */
  cx: number;
  cy: number;
  radius: number;
  splash: SplashPoint[];
  floor: Point[];
  /** Small holes in the floor. */
  holes: Stone[];
  stones: Stone[];
}

export const DEFAULT_CRATER: Omit<CraterSettings, "width" | "height"> = { spikes: 16, reach: 0.9, floor: 0.55, stones: 18 };

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Where everything goes, for a seed: the same seed and settings always give the same crater. */
export function planCrater(s: CraterSettings, seed: number): CraterPlan {
  const rnd = seeded(seed);
  const between = (a: number, b: number) => a + (b - a) * rnd();
  const width = Math.max(8, Math.round(s.width));
  const height = Math.max(8, Math.round(s.height));
  const cx = width / 2;
  const cy = height / 2;
  // The splash keeps inside an ellipse of the picture; its middle body is under half of it.
  const radius = Math.min(width, height) / 2 - 2;
  const sx = width / Math.min(width, height);
  const sy = height / Math.min(width, height);
  const body = radius * 0.45;
  const reach = clamp(s.reach, 0, 1);
  const n = Math.round(clamp(s.spikes, 4, 40));
  const at = (a: number, r: number): Point => ({ x: cx + Math.cos(a) * r * sx, y: cy + Math.sin(a) * r * sy });

  const splash: SplashPoint[] = [];
  const turn = rnd() * Math.PI * 2;
  for (let i = 0; i < n; i++) {
    const a = turn + ((i + between(-0.3, 0.3)) / n) * Math.PI * 2;
    // Long, thin streaks, as the game's: most run well out, some to the edge.
    const half = (Math.PI / n) * between(0.12, 0.26);
    const tip = body + (radius - body) * reach * Math.sqrt(between(0.3, 1));
    splash.push({ ...at(a - half, body * between(0.95, 1.1)), tip: false });
    splash.push({ ...at(a, tip), tip: true });
    splash.push({ ...at(a + half, body * between(0.95, 1.1)), tip: false });
    // Between two spikes the edge dips a little.
    splash.push({ ...at(a + Math.PI / n, body * between(0.8, 0.95)), tip: false });
  }

  const fr = body * clamp(s.floor, 0, 1) * 0.9;
  const floor: Point[] = [];
  const corners = 12;
  for (let i = 0; i < corners; i++) floor.push(at((i / corners) * Math.PI * 2, fr * between(0.85, 1.12)));

  const holes: Stone[] = [];
  const nh = fr > 6 ? 2 + Math.floor(rnd() * 4) : 0;
  for (let i = 0; i < nh; i++) {
    const p = at(rnd() * Math.PI * 2, fr * between(0, 0.55));
    holes.push({ ...p, r: Math.max(1, fr * between(0.04, 0.12)) });
  }

  const stones: Stone[] = [];
  const ns = Math.round(clamp(s.stones, 0, 60));
  for (let i = 0; i < ns; i++) {
    const r = radius * between(0.01, 0.045);
    const p = at(rnd() * Math.PI * 2, between(body * 0.7, radius - r - 1));
    stones.push({ ...p, r: Math.max(1, r) });
  }
  return { width, height, cx, cy, radius, splash, floor, holes, stones };
}

export interface CraterLook {
  /** How dark and solid the splash is, 0 to 1 (the game's is about 0.75). */
  darkness: number;
  /** The outline round the floor, the holes and the stones, in pixels (0 for none). */
  ink: number;
}

// The game's crater: grey-black splash, olive-brown floor, grey stones.
const SPLASH_IN: [number, number, number] = [0x24, 0x24, 0x24];
const SPLASH_OUT: [number, number, number] = [0x3c, 0x3c, 0x3a];
const FLOOR: [number, number, number] = [0x4b, 0x47, 0x33];
const STONE: [number, number, number] = [0x55, 0x54, 0x4c];
const INK = "rgba(26, 25, 20, 0.7)";

const rgba = (c: [number, number, number], a: number) => `rgba(${c[0]}, ${c[1]}, ${c[2]}, ${a})`;

/** A closed outline through `pts`, rounded between points, sharp at the tips. */
function trace(g: CanvasRenderingContext2D, pts: (Point & { tip?: boolean })[]): void {
  const mid = (a: Point, b: Point): Point => ({ x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 });
  const n = pts.length;
  const start = mid(pts[n - 1], pts[0]);
  g.beginPath();
  g.moveTo(start.x, start.y);
  for (let i = 0; i < n; i++) {
    const p = pts[i];
    const next = mid(p, pts[(i + 1) % n]);
    if (p.tip) {
      g.lineTo(p.x, p.y);
      g.lineTo(next.x, next.y);
    } else {
      g.quadraticCurveTo(p.x, p.y, next.x, next.y);
    }
  }
  g.closePath();
}

/** Draws the crater; returns it as a PNG data URL. */
export function drawCrater(plan: CraterPlan, look: CraterLook): string {
  const c = document.createElement("canvas");
  c.width = plan.width;
  c.height = plan.height;
  const g = c.getContext("2d");
  if (!g) return "";
  const a = clamp(look.darkness, 0.1, 1);
  const unit = Math.max(1, plan.width / 201);
  const ink = Math.max(0, look.ink) * unit;

  const fill = g.createRadialGradient(plan.cx, plan.cy, 0, plan.cx, plan.cy, plan.radius);
  fill.addColorStop(0, rgba(SPLASH_IN, Math.min(1, a + 0.1)));
  fill.addColorStop(1, rgba(SPLASH_OUT, a));
  trace(g, plan.splash);
  g.fillStyle = fill;
  g.fill();

  const stone = (s: Stone, color: [number, number, number]) => {
    g.beginPath();
    g.arc(s.x, s.y, s.r, 0, Math.PI * 2);
    g.fillStyle = rgba(color, Math.min(1, a + 0.1));
    g.fill();
    if (ink > 0) {
      g.lineWidth = Math.max(0.75, ink * 0.75);
      g.strokeStyle = INK;
      g.stroke();
    }
  };
  for (const s of plan.stones) stone(s, STONE);

  if (plan.floor.length >= 3) {
    trace(g, plan.floor);
    const f = g.createRadialGradient(plan.cx, plan.cy, 0, plan.cx, plan.cy, plan.radius * 0.4);
    f.addColorStop(0, rgba(FLOOR, Math.min(1, a + 0.15)));
    f.addColorStop(1, rgba([FLOOR[0] - 12, FLOOR[1] - 12, FLOOR[2] - 8], Math.min(1, a + 0.15)));
    g.fillStyle = f;
    g.fill();
    if (ink > 0) {
      g.lineWidth = ink * 0.75;
      g.strokeStyle = INK;
      g.stroke();
    }
  }
  for (const h of plan.holes) stone(h, SPLASH_IN);
  return c.toDataURL("image/png");
}

/** The file a crater replaces the game's image from. */
export function craterPath(global: string): string {
  return `assets/sprites/${global}.png`;
}
