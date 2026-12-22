// The Maps view's area tool: a map type's areas (boxes by their sides, circles) as shapes on the
// map, their handles and what dragging one does; the lines between linked placements; and
// whether the obstacles close the map off.

import type { MapAreaMark } from "../bindings";
import type { Json, Obj, PieceRef } from "./mapedit";

/** An area on the map: a circle, or a box by its sides. */
export type Shape = { kind: "circle"; x: number; y: number; r: number } | { kind: "box"; x0: number; y0: number; x1: number; y1: number };

/** What of a shape is dragged: a box's side or corner by compass, a circle's edge, or all of it. */
export type Grip = "move" | "n" | "s" | "w" | "e" | "nw" | "ne" | "sw" | "se" | "r";

const num = (v: Json | undefined): number | undefined => (typeof v === "number" && Number.isFinite(v) ? v : undefined);
const isObj = (v: Json | undefined): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** The keys that place an area: a box's, and a circle's. */
export const BOX_KEYS = ["from", "to", "top", "bottom"];
export const CIRCLE_KEYS = ["x", "y", "radius"];

export const isCircle = (a: Obj): boolean => CIRCLE_KEYS.some((k) => a[k] !== undefined);

/** An area's shape, as the game reads it: a side left out is the map's own edge. */
export function shapeOf(a: Obj, length: number, height: number): Shape {
  if (isCircle(a)) return { kind: "circle", x: num(a.x) ?? 0, y: num(a.y) ?? 0, r: num(a.radius) ?? 0 };
  return { kind: "box", x0: num(a.from) ?? 0, y0: num(a.top) ?? 0, x1: num(a.to) ?? length, y1: num(a.bottom) ?? height };
}

/** `a` with the keys of `s`. A box's side that did not move keeps how it was written (left out
 * stays left out). */
export function withShape(a: Obj, s: Shape, length: number, height: number): Obj {
  const out: Obj = {};
  const drop = s.kind === "circle" ? BOX_KEYS : CIRCLE_KEYS;
  for (const [k, v] of Object.entries(a)) if (!drop.includes(k)) out[k] = v;
  if (s.kind === "circle") return { ...out, x: Math.round(s.x), y: Math.round(s.y), radius: Math.max(1, Math.round(s.r)) };
  const was = isCircle(a) ? null : (shapeOf(a, length, height) as Extract<Shape, { kind: "box" }>);
  const sides: [string, number, number | undefined][] = [
    ["from", s.x0, was?.x0],
    ["to", s.x1, was?.x1],
    ["top", s.y0, was?.y0],
    ["bottom", s.y1, was?.y1],
  ];
  for (const [k, v, old] of sides) if (old === undefined || Math.round(v) !== Math.round(old)) out[k] = Math.round(v);
  return out;
}

/** The other way to shape an area, about the same place and size. */
export function asOther(a: Obj, length: number, height: number): Obj {
  const s = shapeOf(a, length, height);
  if (s.kind === "circle") {
    const r = Math.max(10, s.r);
    return withShape(a, { kind: "box", x0: Math.max(0, s.x - r), y0: Math.max(0, s.y - r), x1: Math.min(length, s.x + r), y1: Math.min(height, s.y + r) }, length, height);
  }
  return withShape(a, { kind: "circle", x: (s.x0 + s.x1) / 2, y: (s.y0 + s.y1) / 2, r: Math.max(10, Math.min(s.x1 - s.x0, s.y1 - s.y0) / 2) }, length, height);
}

/** A box between two points dragged on the map, on the map and at least 20 each way. */
export function boxBetween(ax: number, ay: number, bx: number, by: number, length: number, height: number): Shape {
  const clampX = (v: number) => Math.max(0, Math.min(length, v));
  const clampY = (v: number) => Math.max(0, Math.min(height, v));
  const x0 = Math.min(clampX(Math.min(ax, bx)), length - 20);
  const y0 = Math.min(clampY(Math.min(ay, by)), height - 20);
  return { kind: "box", x0, y0, x1: Math.max(x0 + 20, clampX(Math.max(ax, bx))), y1: Math.max(y0 + 20, clampY(Math.max(ay, by))) };
}

/** The grips of a shape and where each is. */
export function gripsOf(s: Shape): { grip: Grip; x: number; y: number }[] {
  if (s.kind === "circle") return [0, 1, 2, 3].map((i) => ({ grip: "r" as Grip, x: s.x + Math.round(Math.cos((i * Math.PI) / 2)) * s.r, y: s.y + Math.round(Math.sin((i * Math.PI) / 2)) * s.r }));
  const mx = (s.x0 + s.x1) / 2;
  const my = (s.y0 + s.y1) / 2;
  return [
    { grip: "nw", x: s.x0, y: s.y0 },
    { grip: "n", x: mx, y: s.y0 },
    { grip: "ne", x: s.x1, y: s.y0 },
    { grip: "e", x: s.x1, y: my },
    { grip: "se", x: s.x1, y: s.y1 },
    { grip: "s", x: mx, y: s.y1 },
    { grip: "sw", x: s.x0, y: s.y1 },
    { grip: "w", x: s.x0, y: my },
  ];
}

/** The grip within `reach` of a point, the nearest. */
export function gripAt(s: Shape, x: number, y: number, reach: number): Grip | null {
  let best: Grip | null = null;
  let near = reach;
  for (const g of gripsOf(s)) {
    const d = Math.hypot(g.x - x, g.y - y);
    if (d <= near) {
      near = d;
      best = g.grip;
    }
  }
  return best;
}

export const inShape = (s: Shape, x: number, y: number): boolean =>
  s.kind === "circle" ? Math.hypot(x - s.x, y - s.y) <= s.r : x >= s.x0 && x <= s.x1 && y >= s.y0 && y <= s.y1;

export const sizeOf = (s: Shape): number => (s.kind === "circle" ? Math.PI * s.r * s.r : (s.x1 - s.x0) * (s.y1 - s.y0));

/** A shape with one of its grips dragged by dx, dy, kept on the map and not turned inside out. */
export function dragged(s: Shape, grip: Grip, dx: number, dy: number, length: number, height: number): Shape {
  const cx = (v: number) => Math.max(0, Math.min(length, v));
  const cy = (v: number) => Math.max(0, Math.min(height, v));
  if (s.kind === "circle") {
    if (grip === "move") return { ...s, x: cx(s.x + dx), y: cy(s.y + dy) };
    // Whichever grip: the way the pointer went from the middle's side it was on.
    return { ...s, r: Math.max(10, s.r + (Math.abs(dx) > Math.abs(dy) ? dx : dy)) };
  }
  if (grip === "move") {
    const mx = Math.max(-s.x0, Math.min(length - s.x1, dx));
    const my = Math.max(-s.y0, Math.min(height - s.y1, dy));
    return { ...s, x0: s.x0 + mx, x1: s.x1 + mx, y0: s.y0 + my, y1: s.y1 + my };
  }
  const o = { ...s };
  if (grip.includes("w")) o.x0 = Math.min(cx(s.x0 + dx), s.x1 - 20);
  if (grip.includes("e")) o.x1 = Math.max(cx(s.x1 + dx), s.x0 + 20);
  if (grip.includes("n")) o.y0 = Math.min(cy(s.y0 + dy), s.y1 - 20);
  if (grip.includes("s")) o.y1 = Math.max(cy(s.y1 + dy), s.y0 + 20);
  return o;
}

/** A circle's edge grip dragged from (gx, gy) to (x, y): its radius reaches the pointer. */
export function reached(s: Shape, x: number, y: number): Shape {
  return s.kind === "circle" ? { ...s, r: Math.max(10, Math.hypot(x - s.x, y - s.y)) } : s;
}

export const shapeFromMark = (a: MapAreaMark): Shape =>
  a.circle ? { kind: "circle", x: a.nums[0], y: a.nums[1], r: a.nums[2] } : { kind: "box", x0: a.nums[0], y0: a.nums[1], x1: a.nums[2], y1: a.nums[3] };

/** What an area carries that starts with the battle, for its label. */
export const CARRIED = ["zone", "objective", "garrison", "spawns"];
export const carriedBy = (a: Obj): string[] => CARRIED.filter((k) => isObj(a[k]));

/** The lines between linked hand placements, middle to middle: from the one linked to. */
export function linkLines(doc: Obj, pieces: PieceRef[]): { from: [number, number]; to: [number, number]; i: number }[] {
  const fixed = Array.isArray(doc.fixed) ? doc.fixed : [];
  // A placement's box: round all its pieces (a prefab's are several).
  const box = new Map<number, number[]>();
  for (const p of pieces) {
    if (p.fixed === null) continue;
    const b = box.get(p.fixed);
    box.set(p.fixed, b ? [Math.min(b[0], p.bx[0]), Math.min(b[1], p.bx[1]), Math.max(b[2], p.bx[2]), Math.max(b[3], p.bx[3])] : [...p.bx]);
  }
  const mid = (b: number[]): [number, number] => [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
  const out: { from: [number, number]; to: [number, number]; i: number }[] = [];
  fixed.forEach((f, i) => {
    if (!isObj(f) || !isObj(f.link) || typeof f.link.to !== "string") return;
    const name = f.link.to;
    const a = box.get(fixed.findIndex((x) => isObj(x) && x.name === name));
    const b = box.get(i);
    if (a && b) out.push({ from: mid(a), to: mid(b), i });
  });
  return out;
}

/** Where the obstacles leave no way from the map's start to its end: how far along a soldier
 * gets, or null when he can get through. Worked out on squares of 20 pixels (wider on a very
 * large map), his spot kept 20 off the top and bottom edges as the game keeps him. */
export function closedAt(areas: MapAreaMark[], length: number, height: number): number | null {
  const obstacles = areas.filter((a) => a.obstacle);
  if (obstacles.length === 0) return null;
  const cell = Math.max(20, Math.sqrt((length * height) / 200_000));
  const cols = Math.ceil(length / cell);
  const rows = Math.max(1, Math.floor((height - 40) / cell) + 1);
  const y = (j: number) => (rows === 1 ? height / 2 : 20 + (j * (height - 40)) / (rows - 1));
  const shut = new Uint8Array(cols * rows);
  for (const a of obstacles) {
    const s = shapeFromMark(a);
    const m = a.margin;
    const [bx0, bx1] = s.kind === "circle" ? [s.x - s.r - m, s.x + s.r + m] : [s.x0 - m, s.x1 + m];
    for (let i = Math.max(0, Math.floor(bx0 / cell)); i <= Math.min(cols - 1, Math.ceil(bx1 / cell)); i++) {
      const x = (i + 0.5) * cell;
      for (let j = 0; j < rows; j++) {
        const hit = s.kind === "circle" ? Math.hypot(x - s.x, y(j) - s.y) <= s.r + m : x >= s.x0 - m && x <= s.x1 + m && y(j) >= s.y0 - m && y(j) <= s.y1 + m;
        if (hit) shut[i * rows + j] = 1;
      }
    }
  }
  // From every open square of the first column.
  const todo: number[] = [];
  for (let j = 0; j < rows; j++) if (!shut[j]) todo.push(j);
  for (const k of todo) shut[k] = 1;
  let far = 0;
  while (todo.length > 0) {
    const k = todo.pop() as number;
    const i = Math.floor(k / rows);
    const j = k % rows;
    if (i === cols - 1) return null;
    far = Math.max(far, i);
    for (const [a, b] of [
      [i + 1, j],
      [i - 1, j],
      [i, j + 1],
      [i, j - 1],
    ]) {
      const n = a * rows + b;
      if (a < 0 || a >= cols || b < 0 || b >= rows || shut[n]) continue;
      shut[n] = 1;
      todo.push(n);
    }
  }
  return Math.round((far + 1) * cell);
}
