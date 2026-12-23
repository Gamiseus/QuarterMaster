/**
 * The Structures view's logic: zone kinds and colours, shapes, hit tests, edits, and the sight
 * and cover test by the rules QuarterMaster applies in game (structures_runtime.lua).
 *
 * Points are in the picture's frame: game pixels at size 10, (0, 0) the image's middle.
 */
import type { StructureFloor, StructureProfile, StructureZone } from "../bindings";
import { t } from "../i18n.svelte";

export type Pt = [number, number];
export type Shape = "line" | "box" | "circle" | "poly";
export type State = "standing" | "fortified" | "destroyed";

export const DEFAULT_THICKNESS = 8;
export const STATES: State[] = ["standing", "fortified", "destroyed"];
export const FACINGS = ["all", "out", "in", "left", "right"] as const;

export interface KindInfo {
  value: string;
  label: string;
  sight: boolean;
  move: boolean;
  colour: string;
  text: string;
}

/** The kind presets, as qm-schema's ZONE_KINDS. */
export const KINDS: KindInfo[] = [
  { value: "wall", sight: false, move: false, colour: "#e5534b" , get label() { return t("structures.kind_wall"); }, get text() { return t("structures.kind_wall_text"); } },
  { value: "window", sight: true, move: false, colour: "#4aa3ff" , get label() { return t("structures.kind_window"); }, get text() { return t("structures.kind_window_text"); } },
  { value: "door", sight: true, move: true, colour: "#57c26b" , get label() { return t("structures.kind_door"); }, get text() { return t("structures.kind_door_text"); } },
  { value: "closed_door", sight: false, move: true, colour: "#e8913a" , get label() { return t("structures.kind_closed_door"); }, get text() { return t("structures.kind_closed_door_text"); } },
  { value: "opening", sight: true, move: true, colour: "#a7d86b" , get label() { return t("structures.kind_opening"); }, get text() { return t("structures.kind_opening_text"); } },
  { value: "obstacle", sight: true, move: false, colour: "#b48ade" , get label() { return t("structures.kind_obstacle"); }, get text() { return t("structures.kind_obstacle_text"); } },
  { value: "cover", sight: true, move: true, colour: "#e8c25a" , get label() { return t("structures.kind_cover"); }, get text() { return t("structures.kind_cover_text"); } },
];

const kindColour = (value: string) => (KINDS.find((k) => k.value === value) as KindInfo).colour;

export function kindOf(z: StructureZone): KindInfo {
  return KINDS.find((k) => k.value === (z.kind ?? "cover")) ?? KINDS[KINDS.length - 1];
}

const isCover = (z: StructureZone) => (z.kind ?? "cover") === "cover";

/** What passes, the kind's unless the switches say; a cover zone always passes both. */
export function passes(z: StructureZone): { sight: boolean; move: boolean } {
  const k = kindOf(z);
  if (isCover(z)) return { sight: true, move: true };
  return { sight: z.sight ?? k.sight, move: z.move ?? k.move };
}

/** Whether a soldier can stand in the zone, and so take cover or resist from it. */
export function standable(z: StructureZone): boolean {
  return passes(z).move;
}

/** The zone kept to the rules QuarterMaster checks: a cover zone has no sight or movement
 * switches, and a zone soldiers can't stand in has no cover, resist or facing. */
export function tidied(z: StructureZone): StructureZone {
  let out = z;
  if (isCover(out) && (out.sight !== null || out.move !== null)) out = { ...out, sight: null, move: null };
  if (!standable(out) && (out.cover !== null || out.resist !== null || out.facing !== null)) out = { ...out, cover: null, resist: null, facing: null };
  return out;
}

/** The colour of what a zone does, which may differ from its kind's when switched. */
export function colourOf(z: StructureZone): string {
  const p = passes(z);
  if (!p.sight && !p.move) return kindColour("wall");
  if (p.sight && !p.move) return kindColour(z.kind === "obstacle" ? "obstacle" : "window");
  if (!p.sight && p.move) return kindColour("closed_door");
  if (isCover(z)) return kindColour("cover");
  return kindColour(z.kind === "opening" ? "opening" : "door");
}

/** The legend: one row per colour. */
export const LEGEND = [
  { colour: kindColour("wall"), get label() { return t("structures.legend_wall"); } },
  { colour: kindColour("window"), get label() { return t("structures.legend_window"); } },
  { colour: kindColour("obstacle"), get label() { return t("structures.legend_obstacle"); } },
  { colour: kindColour("closed_door"), get label() { return t("structures.legend_closed_door"); } },
  { colour: kindColour("door"), get label() { return t("structures.legend_door"); } },
  { colour: kindColour("cover"), get label() { return t("structures.legend_cover"); } },
];

export function statesOf(z: StructureZone): State[] {
  return z.when.length ? (z.when.filter((s) => (STATES as string[]).includes(s)) as State[]) : ["standing", "fortified"];
}

export function holdsIn(z: StructureZone, state: State): boolean {
  return statesOf(z).includes(state);
}

/** A short name for the list. */
export function zoneLabel(z: StructureZone, i: number): string {
  const name = z.name?.trim();
  const what = t("structures.zone_what", { kind: kindOf(z).label, shape: z.shape === "poly" ? t("structures.polygon") : z.shape });
  return name ? t("fixes.patch_of", { name, mod: what }) : `${i + 1}. ${what}`;
}

export function newZone(shape: Shape, points: Pt[], radius: number | null = null): StructureZone {
  return {
    name: null,
    kind: shape === "line" ? "wall" : "cover",
    shape,
    points: points.map((p) => [round(p[0]), round(p[1])]),
    radius: radius === null ? null : round(radius),
    thickness: null,
    sight: null,
    move: null,
    cover: shape === "line" ? null : 40,
    facing: null,
    resist: null,
    when: [],
    origin: null,
  };
}

export function emptyProfile(key: string): StructureProfile {
  return { key, floor_standing: null, floor_fortified: null, zones: [] };
}

export function round(v: number): number {
  return Math.round(v * 100) / 100;
}

export function sameProfile(a: StructureProfile | null, b: StructureProfile | null): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

export function clone<T>(v: T): T {
  return JSON.parse(JSON.stringify(v)) as T;
}

// ---- Shapes ----

/** A line's outline: four corners, `thickness` wide. */
function lineOutline(a: Pt, b: Pt, thickness: number): Pt[] {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  const l = Math.hypot(dx, dy) || 1;
  const nx = (-dy / l) * (thickness / 2);
  const ny = (dx / l) * (thickness / 2);
  return [
    [a[0] + nx, a[1] + ny],
    [b[0] + nx, b[1] + ny],
    [b[0] - nx, b[1] - ny],
    [a[0] - nx, a[1] - ny],
  ];
}

/** The zone's outline as a polygon; a circle has none (use its middle and radius). */
export function outline(z: StructureZone): Pt[] {
  const p = z.points as Pt[];
  if (z.shape === "line" && p.length >= 2) return lineOutline(p[0], p[1], z.thickness ?? DEFAULT_THICKNESS);
  if (z.shape === "box" && p.length >= 2) {
    const [x1, y1, x2, y2] = [Math.min(p[0][0], p[1][0]), Math.min(p[0][1], p[1][1]), Math.max(p[0][0], p[1][0]), Math.max(p[0][1], p[1][1])];
    return [
      [x1, y1],
      [x2, y1],
      [x2, y2],
      [x1, y2],
    ];
  }
  if (z.shape === "poly") return p;
  return [];
}

export function centreOf(z: StructureZone): Pt {
  if (z.shape === "circle") return (z.points[0] as Pt) ?? [0, 0];
  const o = outline(z);
  if (!o.length) return [0, 0];
  const b = boundsOf([z]);
  return [(b.minx + b.maxx) / 2, (b.miny + b.maxy) / 2];
}

export function boundsOf(zones: StructureZone[]): { minx: number; miny: number; maxx: number; maxy: number } {
  let minx = Infinity;
  let miny = Infinity;
  let maxx = -Infinity;
  let maxy = -Infinity;
  for (const z of zones) {
    if (z.shape === "circle") {
      const c = z.points[0];
      const r = z.radius ?? 0;
      if (!c) continue;
      minx = Math.min(minx, c[0] - r);
      maxx = Math.max(maxx, c[0] + r);
      miny = Math.min(miny, c[1] - r);
      maxy = Math.max(maxy, c[1] + r);
    } else {
      for (const [x, y] of outline(z)) {
        minx = Math.min(minx, x);
        maxx = Math.max(maxx, x);
        miny = Math.min(miny, y);
        maxy = Math.max(maxy, y);
      }
    }
  }
  return { minx, miny, maxx, maxy };
}

export function inPoly(pts: Pt[], x: number, y: number): boolean {
  let inside = false;
  for (let i = 0, j = pts.length - 1; i < pts.length; j = i++) {
    const [xi, yi] = pts[i];
    const [xj, yj] = pts[j];
    if (yi > y !== yj > y && x < ((xj - xi) * (y - yi)) / (yj - yi) + xi) inside = !inside;
  }
  return inside;
}

/** Whether the zone's shape holds a point. */
export function holds(z: StructureZone, x: number, y: number): boolean {
  if (z.shape === "circle") {
    const c = z.points[0];
    return !!c && Math.hypot(x - c[0], y - c[1]) < (z.radius ?? 0);
  }
  const o = outline(z);
  return o.length >= 3 && inPoly(o, x, y);
}

/** Where segment a-b first meets segment c-d, as a share of a-b; null when it doesn't. */
function segHit(a: Pt, b: Pt, c: Pt, d: Pt): number | null {
  const rx = b[0] - a[0];
  const ry = b[1] - a[1];
  const sx = d[0] - c[0];
  const sy = d[1] - c[1];
  const den = rx * sy - ry * sx;
  if (Math.abs(den) < 1e-12) return null;
  const t = ((c[0] - a[0]) * sy - (c[1] - a[1]) * sx) / den;
  const u = ((c[0] - a[0]) * ry - (c[1] - a[1]) * rx) / den;
  return t >= 0 && t <= 1 && u >= 0 && u <= 1 ? t : null;
}

/** Where segment a-b first meets the zone, as a share of a-b; null when it doesn't. */
export function meets(z: StructureZone, a: Pt, b: Pt): number | null {
  if (holds(z, a[0], a[1])) return 0;
  if (z.shape === "circle") {
    const c = z.points[0];
    const r = z.radius ?? 0;
    if (!c) return null;
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const fx = a[0] - c[0];
    const fy = a[1] - c[1];
    const A = dx * dx + dy * dy;
    const B = 2 * (fx * dx + fy * dy);
    const C = fx * fx + fy * fy - r * r;
    const disc = B * B - 4 * A * C;
    if (A === 0 || disc < 0) return null;
    const t = (-B - Math.sqrt(disc)) / (2 * A);
    return t >= 0 && t <= 1 ? t : null;
  }
  const o = outline(z);
  let best: number | null = null;
  for (let i = 0; i < o.length; i++) {
    const t = segHit(a, b, o[i], o[(i + 1) % o.length]);
    if (t !== null && (best === null || t < best)) best = t;
  }
  return best;
}

/** The stretches of segment a-b inside the zone, as [from, to] shares of a-b. */
export function passages(z: StructureZone, a: Pt, b: Pt): [number, number][] {
  const ts: number[] = holds(z, a[0], a[1]) ? [0] : [];
  if (z.shape === "circle") {
    const c = z.points[0];
    const r = z.radius ?? 0;
    if (!c) return [];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const fx = a[0] - c[0];
    const fy = a[1] - c[1];
    const A = dx * dx + dy * dy;
    const B = 2 * (fx * dx + fy * dy);
    const C = fx * fx + fy * fy - r * r;
    const disc = B * B - 4 * A * C;
    if (A === 0 || disc <= 0) return [];
    for (const t of [(-B - Math.sqrt(disc)) / (2 * A), (-B + Math.sqrt(disc)) / (2 * A)]) if (t > 0 && t < 1) ts.push(t);
  } else {
    const o = outline(z);
    for (let i = 0; i < o.length; i++) {
      const t = segHit(a, b, o[i], o[(i + 1) % o.length]);
      if (t !== null && t > 0 && t < 1) ts.push(t);
    }
  }
  ts.sort((x, y) => x - y);
  // A line through a corner meets two edges at the same place.
  const out: number[] = [];
  for (const t of ts) if (out.length === 0 || t - out[out.length - 1] > 1e-9) out.push(t);
  if (out.length % 2 === 1) out.push(1);
  const list: [number, number][] = [];
  for (let i = 0; i + 1 < out.length; i += 2) list.push([out[i], out[i + 1]]);
  return list;
}

/** The kinds that make a gap in the walls they lie over, for what they let through. */
export const GAP_KINDS = ["window", "door", "opening", "closed_door"];

// ---- The test: sight and the save chance, as the game rolls them ----

export interface SightResult {
  /** The zone that blocks it, by its place in the profile; null when sight passes. */
  blockedBy: number | null;
  at: Pt | null;
}

/** Whether sight from `a` to `b` passes the profile's zones in `state`, as the game decides
 * it. Zones holding either end are left out (a soldier at a wall sees past it), and a window,
 * door or opening over a wall is a gap in it. */
export function sight(zones: StructureZone[], state: State, a: Pt, b: Pt): SightResult {
  const gaps = zones.filter((z) => holdsIn(z, state) && GAP_KINDS.includes(z.kind ?? "cover") && passes(z).sight);
  let best: { i: number; t: number } | null = null;
  zones.forEach((z, i) => {
    if (!holdsIn(z, state) || passes(z).sight) return;
    if (holds(z, a[0], a[1]) || holds(z, b[0], b[1])) return;
    for (const [from, to] of passages(z, a, b)) {
      const m = (from + to) / 2;
      const x = a[0] + (b[0] - a[0]) * m;
      const y = a[1] + (b[1] - a[1]) * m;
      if (gaps.some((g) => g !== z && holds(g, x, y))) continue;
      if (best === null || from < best.t) best = { i, t: from };
      break;
    }
  });
  if (!best) return { blockedBy: null, at: null };
  const { i, t } = best as { i: number; t: number };
  return { blockedBy: i, at: [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t] };
}


/** The side a zone's cover holds against: a normal from its middle, or null for all round. */
export function facingNormal(z: StructureZone): Pt | null {
  const f = z.facing ?? "all";
  if (f === "all") return null;
  if (f === "left" || f === "right") {
    if (z.shape !== "line" || z.points.length < 2) return null;
    const [a, b] = z.points as Pt[];
    const dx = b[0] - a[0];
    const dy = b[1] - a[1];
    const l = Math.hypot(dx, dy) || 1;
    const left: Pt = [dy / l, -dx / l];
    return f === "left" ? left : [-left[0], -left[1]];
  }
  const c = centreOf(z);
  let out: Pt;
  if (z.shape === "line" && z.points.length >= 2) {
    // Across the line, on the side away from the object's middle.
    const [a, b] = z.points as Pt[];
    const lx = b[0] - a[0];
    const ly = b[1] - a[1];
    const l = Math.hypot(lx, ly);
    if (l < 1e-9) return null;
    out = [-ly / l, lx / l];
    if (out[0] * c[0] + out[1] * c[1] < 0) out = [-out[0], -out[1]];
  } else {
    const l = Math.hypot(c[0], c[1]);
    if (l < 1e-9) return null;
    out = [c[0] / l, c[1] / l];
  }
  return f === "out" ? out : [-out[0], -out[1]];
}

export interface CoverResult {
  /** The zone that decides, by its place; null when a floor or nothing does. */
  zone: number | null;
  /** The floor that decides, by its place; null when a zone or nothing does. */
  floor: number | null;
  cover: number;
  resist: number;
  /** The penetration the roll uses. */
  penetration: number;
  /** The share of shots the cover stops, 0 to 1. */
  chance: number;
  /** Zones that hold the soldier but face away from this shooter. */
  facingAway: number[];
}

/** The game's roll: saved when a number from 1 to 100 is below cover less penetration. */
export function rollChance(cover: number, penetration: number): number {
  const v = cover - penetration;
  return Math.min(100, Math.max(0, Math.ceil(v) - 1)) / 100;
}

/** What the game raises a building's cover to as it is fortified. */
const FORTIFIED = 75;

/** The floors' cover once fortified, when the profile gives none for it. */
export const fortifiedFloor = (p: StructureProfile): number => Math.max(FORTIFIED, p.floor_standing ?? 0);

/** The floor cover a profile gives a building in `state`, or the game's. */
export function floorCover(p: StructureProfile, f: StructureFloor, state: State): number {
  if (state === "standing" && p.floor_standing !== null) return p.floor_standing;
  if (state === "fortified") return p.floor_fortified ?? fortifiedFloor(p);
  return f.cover;
}

/** A zone's cover in `state`: one that holds while standing too gives at least the game's 75 once
 * fortified; one for fortified alone, what it says. */
export function zoneCover(z: StructureZone, state: State): number {
  const c = z.cover ?? 0;
  return c > 0 && state === "fortified" && holdsIn(z, "standing") ? Math.max(c, FORTIFIED) : c;
}

/** The cover a soldier at `at` gets against a shooter at `from`, as the game picks it: the
 * first zone with cover whose shape holds him (in order, only zones he can stand in), a zone
 * facing away left out; then the building's floors. Destroyed buildings have no floors. */
export function coverAt(p: StructureProfile, floors: StructureFloor[], state: State, at: Pt, from: Pt, penetration: number): CoverResult {
  const facingAway: number[] = [];
  for (let i = 0; i < p.zones.length; i++) {
    const z = p.zones[i];
    if (!holdsIn(z, state) || !((z.cover ?? 0) > 0) || !standable(z)) continue;
    if (!holds(z, at[0], at[1])) continue;
    const n = facingNormal(z);
    if (n) {
      const c = centreOf(z);
      if ((from[0] - c[0]) * n[0] + (from[1] - c[1]) * n[1] <= 0) {
        facingAway.push(i);
        continue;
      }
    }
    const resist = z.resist ?? 0;
    const pen = resist > 0 ? Math.max(Math.min(penetration, 0), penetration - resist) : penetration;
    const cover = zoneCover(z, state);
    return { zone: i, floor: null, cover, resist, penetration: pen, chance: rollChance(cover, pen), facingAway };
  }
  if (state !== "destroyed") {
    for (let i = 0; i < floors.length; i++) {
      const f = floors[i];
      const cover = floorCover(p, f, state);
      if (!(cover > 0)) continue;
      const inside = f.radius > 0 ? Math.hypot(at[0] - f.x, at[1] - f.y) < f.radius : at[0] > f.x && at[0] < f.x + f.width && at[1] > f.y && at[1] < f.y + f.length;
      if (inside) return { zone: null, floor: i, cover, resist: 0, penetration, chance: rollChance(cover, penetration), facingAway };
    }
  }
  return { zone: null, floor: null, cover: 0, resist: 0, penetration, chance: 0, facingAway };
}

// ---- Editing ----

export function movedZone(z: StructureZone, dx: number, dy: number): StructureZone {
  return { ...z, points: z.points.map(([x, y]) => [round(x + dx), round(y + dy)]) };
}

/** The handles of a zone: a line's ends, a box's four corners, a circle's middle and its
 * edge, a polygon's corners. */
export function handles(z: StructureZone): Pt[] {
  const p = z.points as Pt[];
  if (z.shape === "box") return outline(z);
  if (z.shape === "circle" && p[0]) return [p[0], [p[0][0] + (z.radius ?? 0), p[0][1]]];
  return p;
}

/** The zone with handle `i` at `to`. */
export function reshaped(z: StructureZone, i: number, to: Pt): StructureZone {
  const t: Pt = [round(to[0]), round(to[1])];
  if (z.shape === "box") {
    const o = outline(z);
    // The opposite corner stays.
    const opp = o[(i + 2) % 4];
    return { ...z, points: [opp, t] };
  }
  if (z.shape === "circle") {
    const c = z.points[0] as Pt;
    if (i === 0) return { ...z, points: [t] };
    return { ...z, radius: round(Math.max(1, Math.hypot(t[0] - c[0], t[1] - c[1]))) };
  }
  const points = z.points.map((q, n) => (n === i ? t : q));
  return { ...z, points };
}

/** A polygon with a corner added after `i`, halfway to the next. */
export function withCorner(z: StructureZone, i: number): StructureZone {
  if (z.shape !== "poly") return z;
  const p = z.points as Pt[];
  const a = p[i];
  const b = p[(i + 1) % p.length];
  const points = [...p.slice(0, i + 1), [round((a[0] + b[0]) / 2), round((a[1] + b[1]) / 2)] as Pt, ...p.slice(i + 1)];
  return { ...z, points };
}

export function withoutCorner(z: StructureZone, i: number): StructureZone {
  if (z.shape !== "poly" || z.points.length <= 3) return z;
  return { ...z, points: z.points.filter((_, n) => n !== i) };
}

/** A zone of another shape, over the same place: its outline's box, a circle round it, or
 * a line across its middle. */
export function reshapedAs(z: StructureZone, shape: Shape): StructureZone {
  if (shape === z.shape) return z;
  const b = boundsOf([z]);
  const cx = round((b.minx + b.maxx) / 2);
  const cy = round((b.miny + b.maxy) / 2);
  const w = b.maxx - b.minx;
  const h = b.maxy - b.miny;
  const base = { ...z, shape, radius: null as number | null, thickness: shape === "line" ? z.thickness : null };
  if (shape === "box") return { ...base, points: [[round(b.minx), round(b.miny)], [round(b.maxx), round(b.maxy)]] };
  if (shape === "circle") return { ...base, points: [[cx, cy]], radius: round(Math.max(1, Math.max(w, h) / 2)) };
  if (shape === "line") {
    return { ...base, points: w >= h ? [[round(b.minx), cy], [round(b.maxx), cy]] : [[cx, round(b.miny)], [cx, round(b.maxy)]] };
  }
  const o = z.shape === "circle" ? [[b.minx, b.miny], [b.maxx, b.miny], [b.maxx, b.maxy], [b.minx, b.maxy]] : outline(z);
  return { ...base, points: o.map(([x, y]) => [round(x), round(y)]) };
}

/** How deep a strip of cover beside an object is unless set, in the game's pixels. */
export const COVER_DEPTH = 30;

/** Cover beside an object, as the game lays it beside a dragon's tooth: a strip along each long
 * side, `depth` deep, facing the object so it holds against shooters beyond it. Each strip is a
 * line zone (drag its ends for its length, set its width for its depth). The object keeps its
 * place; a cover zone becomes an obstacle, and its cover, resist and states go to the strips.
 * Returns the object and the two strips, in that order. */
export function coverBeside(z: StructureZone, depth = COVER_DEPTH): StructureZone[] {
  // The object's long axis (u) and its width across it (n), from its outline.
  let pts: Pt[];
  let u: Pt = [1, 0];
  if (z.shape === "circle") {
    const b = boundsOf([z]);
    pts = [[b.minx, b.miny], [b.maxx, b.miny], [b.maxx, b.maxy], [b.minx, b.maxy]];
  } else {
    pts = outline(z);
    if (z.shape === "line") {
      const [a, b] = z.points as Pt[];
      u = [b[0] - a[0], b[1] - a[1]];
    } else {
      // The longest edge gives the axis; for a box, its longer side.
      let best = -1;
      for (let i = 0; i < pts.length; i++) {
        const p = pts[i];
        const q = pts[(i + 1) % pts.length];
        const l = Math.hypot(q[0] - p[0], q[1] - p[1]);
        if (l > best + 1e-9) {
          best = l;
          u = [q[0] - p[0], q[1] - p[1]];
        }
      }
    }
  }
  const ul = Math.hypot(u[0], u[1]) || 1;
  u = [u[0] / ul, u[1] / ul];
  // Left of u, as QuarterMaster takes a line's left (y down).
  const n: Pt = [u[1], -u[0]];
  const along = pts.map((p) => p[0] * u[0] + p[1] * u[1]);
  const across = pts.map((p) => p[0] * n[0] + p[1] * n[1]);
  const [u1, u2] = [Math.min(...along), Math.max(...along)];
  const [n1, n2] = [Math.min(...across), Math.max(...across)];
  const at = (s: number, t: number): Pt => [round(u[0] * s + n[0] * t), round(u[1] * s + n[1] * t)];
  const standing = standable(z);
  const cover = standing && (z.cover ?? 0) > 0 ? z.cover : 50;
  const resist = standing ? z.resist : null;
  const base = z.name?.trim() || kindOf(z).label.toLowerCase();
  const strip = (d: number, facing: string, side: string): StructureZone => ({
    ...newZone("line", [at(u1, d), at(u2, d)]),
    kind: null,
    name: t("structures.cover_side", { base, side }),
    thickness: round(depth),
    cover,
    resist,
    facing,
    when: [...z.when],
  });
  // A strip on the object's left has the object on its right, and the other way round.
  const left = strip(n2 + depth / 2, "right", "left");
  const right = strip(n1 - depth / 2, "left", "right");
  const object = tidied(isCover(z) ? { ...z, kind: "obstacle", cover: null, resist: null, facing: null } : z);
  return [object, left, right];
}

/** `p` pulled to the nearest of `targets` within `reach`, axis by axis. */
export function snapped(p: Pt, xs: number[], ys: number[], reach: number): Pt {
  const near = (v: number, list: number[]) => {
    let best = v;
    let d = reach;
    for (const t of list) {
      const e = Math.abs(t - v);
      if (e <= d) {
        d = e;
        best = t;
      }
    }
    return best;
  };
  return [near(p[0], xs), near(p[1], ys)];
}

/** The lines things snap to: the drawn part's edges and middle, and every zone's corners. */
export function snapLines(drawn: { minx: number; miny: number; maxx: number; maxy: number } | null, zones: StructureZone[], skip: number | null): { xs: number[]; ys: number[] } {
  const xs: number[] = [0];
  const ys: number[] = [0];
  if (drawn) {
    xs.push(drawn.minx, drawn.maxx);
    ys.push(drawn.miny, drawn.maxy);
  }
  zones.forEach((z, i) => {
    if (i === skip) return;
    for (const [x, y] of handles(z)) {
      xs.push(x);
      ys.push(y);
    }
  });
  return { xs, ys };
}

/** A point of the frame turned by `deg` and scaled by `size / 10`, as the game draws the
 * object on the map. */
export function placed(p: Pt, deg: number, size: number): Pt {
  const r = (deg * Math.PI) / 180;
  const k = size / 10;
  const x = p[0] * k;
  const y = p[1] * k;
  return [x * Math.cos(r) - y * Math.sin(r), x * Math.sin(r) + y * Math.cos(r)];
}

/** A zone as it lands on the map with the object turned and sized: a box becomes the
 * polygon it turns into; the game lays its cover as the box round that. */
export function placedZone(z: StructureZone, deg: number, size: number): StructureZone {
  if (deg === 0 && size === 10) return z;
  const k = size / 10;
  if (z.shape === "circle") {
    const c = (z.points[0] as Pt) ?? [0, 0];
    return { ...z, points: [placed(c, deg, size)], radius: (z.radius ?? 0) * k };
  }
  if (z.shape === "box") return { ...z, shape: "poly", points: outline(z).map((p) => placed(p, deg, size)) };
  return { ...z, points: (z.points as Pt[]).map((p) => placed(p, deg, size)), thickness: z.shape === "line" ? (z.thickness ?? DEFAULT_THICKNESS) * k : z.thickness };
}

/** And back. */
export function unplaced(p: Pt, deg: number, size: number): Pt {
  const r = (-deg * Math.PI) / 180;
  const k = size / 10 || 1;
  const x = p[0] * Math.cos(r) - p[1] * Math.sin(r);
  const y = p[0] * Math.sin(r) + p[1] * Math.cos(r);
  return [x / k, y / k];
}

export function fmt(v: number): string {
  return String(round(v));
}
