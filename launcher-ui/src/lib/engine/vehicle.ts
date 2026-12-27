// The Vehicles view's geometry: where each of a vehicle's images and turrets sits and how it
// turns, as the game and QuarterMaster draw them. The game draws every image at the vehicle's
// middle, turned by the body's or the turret's angle (drawFiles.lua). A QuarterMaster turret
// sits at its offset from its parent's pivot, turned with its parent, and rests at its
// `facing`; one that aims turns from there within its arc (vehicles_runtime.lua,
// V.pose_turrets). Angles are radians, clockwise, 0 facing down the screen (+Y), as the game's.

import type { OverlayDef, VehicleOverlay, VehiclePart, VehicleTurret } from "../bindings";

export interface Pose {
  x: number;
  y: number;
  /** The angle it is drawn at. */
  a: number;
  /** The angle it rests at (its parent's, plus its facing). */
  rest: number;
}

export interface VehiclePose {
  /** The body's angle, and the game turret's (the body's on a vehicle without one). */
  body: number;
  turret: number;
  /** Each aiming turret's turn from where it rests, radians, by id. */
  turned: Record<string, number>;
}

export const rad = (deg: number) => (deg * Math.PI) / 180;
export const deg = (r: number) => (r * 180) / Math.PI;

/** The way something at angle `a` faces: its image's bottom edge. */
export function facing(a: number): { x: number; y: number } {
  return { x: -Math.sin(a), y: Math.cos(a) };
}

/** A point `[ox, oy]` in a frame at (x, y) turned by `a`, as the runtime turns an offset. */
export function turn(x: number, y: number, a: number, ox: number, oy: number): { x: number; y: number } {
  const c = Math.cos(a);
  const s = Math.sin(a);
  return { x: x + ox * c - oy * s, y: y + ox * s + oy * c };
}

/** A turn kept inside a turret's arc (degrees either side of rest), as the runtime clamps it. */
export function withinArc(t: Pick<VehicleTurret, "arc" | "aims">, turned: number): number {
  if (t.aims !== "target") return 0;
  if (!t.arc) return turned;
  return Math.min(rad(t.arc[1]), Math.max(rad(t.arc[0]), turned));
}

/** Each turret's place and angle, parents first, as V.pose_turrets works them out. */
export function poseTurrets(turrets: VehicleTurret[], pose: VehiclePose): Record<string, Pose> {
  const out: Record<string, Pose> = {};
  for (const t of turrets) {
    let parent: { x: number; y: number; a: number };
    if (t.parent === "body") parent = { x: 0, y: 0, a: pose.body };
    else if (t.parent === "turret") parent = { x: 0, y: 0, a: pose.turret };
    else {
      const p = out[t.parent];
      if (!p) continue;
      parent = p;
    }
    const at = turn(parent.x, parent.y, parent.a, t.offset[0], t.offset[1]);
    const rest = parent.a + rad(t.facing);
    out[t.id] = { ...at, rest, a: rest + withinArc(t, pose.turned[t.id] ?? 0) };
  }
  return out;
}

/** An overlay's place and angle: it turns with what it follows; one that follows a target
 * turns from the body by `aim`. */
export function poseOverlay(o: VehicleOverlay, pose: VehiclePose, aim = 0): Pose {
  const mount = o.follows === "turret" ? pose.turret : pose.body;
  const at = turn(0, 0, mount, o.offset[0], o.offset[1]);
  const a = o.follows === "target" ? pose.body + aim : mount;
  return { ...at, a, rest: mount };
}

/** What is shown of each overlay of the list as written: those with a mistake are left out of
 * `shown`, the others are in it in the same order. */
export function shownOverlays(defs: OverlayDef[], shown: VehicleOverlay[]): (VehicleOverlay | undefined)[] {
  if (defs.length === shown.length) return shown;
  const same = (a: [number, number] | null | undefined, b: [number, number] | null, unset: [number, number] | null) => String(a ?? unset) === String(b);
  let next = 0;
  return defs.map((d) => {
    const o = shown[next];
    const its = o && d.file === o.file && (d.follows ?? "body") === o.follows && (d.layer ?? "above_body") === o.layer && (d.when ?? "always") === o.when && same(d.size, o.size, null) && same(d.offset, o.offset, [0, 0]) && same(d.pivot, o.pivot, [0, 0]);
    if (!its) return undefined;
    next++;
    return o;
  });
}

/** The angle a game image turns by. */
export function partAngle(p: VehiclePart, pose: VehiclePose): number {
  return p.turns === "turret" ? pose.turret : pose.body;
}

/** An SVG path for a turret's arc: a wedge of radius `r` from its rest, `from` to `to`
 * degrees; a full circle with no arc. */
export function arcPath(x: number, y: number, rest: number, arc: [number, number] | null, r: number): string {
  if (!arc || arc[1] - arc[0] >= 360) {
    return `M ${x - r} ${y} a ${r} ${r} 0 1 0 ${2 * r} 0 a ${r} ${r} 0 1 0 ${-2 * r} 0 Z`;
  }
  const a0 = rest + rad(arc[0]);
  const a1 = rest + rad(arc[1]);
  const p0 = facing(a0);
  const p1 = facing(a1);
  const large = arc[1] - arc[0] > 180 ? 1 : 0;
  const f = (n: number) => Math.round(n * 100) / 100;
  return `M ${f(x)} ${f(y)} L ${f(x + p0.x * r)} ${f(y + p0.y * r)} A ${r} ${r} 0 ${large} 1 ${f(x + p1.x * r)} ${f(y + p1.y * r)} Z`;
}

/** Whether something drawn `when` shows, with the crew and the vehicle as set. */
export function shows(when: string, crew: { driver: boolean; gunner: boolean; passengers: boolean; moving: boolean; firing: boolean }): boolean {
  switch (when) {
    case "driver":
      return crew.driver;
    case "gunner":
    case "manned":
      return crew.gunner;
    case "unmanned":
      return !crew.gunner;
    case "passengers":
      return crew.passengers;
    case "moving":
      return crew.moving;
    case "stopped":
      return !crew.moving;
    case "firing":
      return crew.firing;
    default:
      return true;
  }
}

/** The view's half-size: what reaches farthest from the middle, with room round it. */
export function reach(parts: VehiclePart[], turrets: VehicleTurret[], overlays: VehicleOverlay[], ranges: boolean): number {
  let r = 100;
  for (const p of parts) r = Math.max(r, Math.hypot(p.shown.box_width, p.shown.box_height) / 2);
  for (const t of turrets) {
    const size = t.size ?? (t.image ? [t.image.width, t.image.height] : [0, 0]);
    r = Math.max(r, Math.hypot(t.offset[0], t.offset[1]) + Math.hypot(size[0], size[1]) / 2);
    if (ranges) r = Math.max(r, t.range);
  }
  for (const o of overlays) {
    const size = o.size ?? (o.image ? [o.image.width, o.image.height] : [0, 0]);
    r = Math.max(r, Math.hypot(o.offset[0], o.offset[1]) + Math.hypot(size[0], size[1]) / 2);
  }
  return Math.ceil(r + 24);
}

// ---- The editor's numbers ----

/** A turret's or overlay's keys as the file writes them: the unset ones (null) taken out. */
export function cleanDef<T extends object>(d: T): T {
  return JSON.parse(JSON.stringify(d, (_k, v) => (v === null ? undefined : v))) as T;
}

/** A number field's value: none when empty or not a number. */
export function numOf(s: string): number | null {
  const t = s.trim();
  if (t === "") return null;
  const n = Number(t);
  return Number.isFinite(n) ? n : null;
}

/** A pair with one half typed: emptying a half sets it to 0, unless the other is empty or 0 too,
 * when the pair is unset. */
export function pairOf(s: string, was: [number, number] | null | undefined, i: 0 | 1): [number, number] | null {
  const n = numOf(s);
  const out: [number, number] = [was?.[0] ?? 0, was?.[1] ?? 0];
  if (n === null) {
    if (!was || out[1 - i] === 0) return null;
    out[i] = 0;
    return out;
  }
  out[i] = n;
  return out;
}

/** A number as a field shows it. */
export function show(v: number | null | undefined): string {
  return v === null || v === undefined ? "" : String(Math.round(v * 1000) / 1000);
}

/** A point given in the drawing as it sits in a frame at (x, y) turned by `a`: the inverse of
 * `turn`, rounded to whole game pixels as a mod writes them. */
export function into(x: number, y: number, a: number, px: number, py: number): [number, number] {
  const dx = px - x;
  const dy = py - y;
  const c = Math.cos(a);
  const s = Math.sin(a);
  return [Math.round(dx * c + dy * s), Math.round(-dx * s + dy * c)];
}

/** Degrees from `rest` (radians) to the point (px, py) seen from (x, y), clockwise, in -180..180. */
export function degreesFrom(x: number, y: number, rest: number, px: number, py: number): number {
  const a = Math.atan2(y - py, x - px) + Math.PI / 2 - rest;
  return Math.round(deg(Math.atan2(Math.sin(a), Math.cos(a))));
}
