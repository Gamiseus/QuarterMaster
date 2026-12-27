/** The battle's screen as `[hud]` lays it out: where each row puts its buttons. The sums are those
 * of `lay` and `refresh` in hud_runtime.lua. */
import { isObj, type Json, type Obj } from "./mapedit";

export type Align = "left" | "right" | "center";

export interface HudRow {
  id: string;
  x: number;
  y: number;
  width: number;
  align: Align;
  size: [number, number];
  gap: number;
  /** It has a [hud.rows] table; "main" is there without one. */
  own: boolean;
}

export interface HudButton {
  /** Its place in [[hud.buttons]]. */
  at: number;
  id: string;
  row: string;
  menu: string;
  opens: string;
  order: number;
  doc: Obj;
}

export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The game's pieces that can be hidden, and about where each stands (1280 by 720); the rest have no fixed place. */
export const PIECES: { id: string; box?: Box }[] = [
  { id: "faces", box: { x: 38, y: 648, w: 400, h: 44 } },
  { id: "columns", box: { x: 42, y: 217, w: 390, h: 430 } },
  { id: "abilities", box: { x: 1087, y: 667, w: 150, h: 40 } },
  { id: "minimap", box: { x: 430, y: 5, w: 420, h: 20 } },
  { id: "progress" },
  { id: "difficulty" },
  { id: "version" },
  { id: "soldier_card" },
  { id: "vehicle_card" },
];
/** Classic's own buttons, along the bottom. */
export const CLASSIC: Box = { x: 787, y: 667, w: 390, h: 40 };

const num = (v: Json | undefined): number | null => (typeof v === "number" && Number.isFinite(v) ? v : null);

/** A row's place, with the loader's defaults. `bar`: the game's own bar stands at the bottom right. */
export function rowOf(id: string, doc: Json | undefined, bar: boolean): HudRow {
  const d = isObj(doc) ? doc : {};
  const size = d.size;
  const one = num(size);
  const pair = Array.isArray(size) ? size.map((v) => num(v)) : [];
  return {
    id,
    x: num(d.x) ?? 1184,
    y: num(d.y) ?? (bar ? 608 : 664),
    width: num(d.width) ?? 560,
    align: d.align === "left" || d.align === "center" ? d.align : "right",
    size: [one ?? pair[0] ?? 44, one ?? pair[1] ?? 44],
    gap: num(d.gap) ?? 6,
    own: isObj(doc),
  };
}

/** Where a row's `n` buttons stand: they wrap away from the nearer edge of the screen. */
export function lay(r: HudRow, n: number): Box[] {
  const [w, h] = r.size;
  const per = Math.max(1, Math.floor((r.width + r.gap) / (w + r.gap)));
  const up = r.y > 360 ? -1 : 1;
  return Array.from({ length: n }, (_, i) => {
    const line = Math.floor(i / per);
    const k = i % per;
    const y = r.y + up * line * (h + r.gap);
    const x =
      r.align === "right" ? r.x - w - k * (w + r.gap)
      : r.align === "center" ? Math.floor(r.x - (Math.min(per, n - line * per) * (w + r.gap) - r.gap) / 2) + k * (w + r.gap)
      : r.x + k * (w + r.gap);
    return { x, y, w, h };
  });
}

/** The box around all of a row's buttons. */
function around(boxes: Box[]): Box {
  const x = Math.min(...boxes.map((b) => b.x));
  const y = Math.min(...boxes.map((b) => b.y));
  return { x, y, w: Math.max(...boxes.map((b) => b.x + b.w)) - x, h: Math.max(...boxes.map((b) => b.y + b.h)) - y };
}

/** Where a row of `n` buttons dragged to its place goes: an edge onto one of another row's, or its
 * middle onto the screen's, when that is within `reach`; else to the next 4. `on`: the lines it is on. */
export function snapRow(r: HudRow, n: number, others: Box[][], reach: number): { x: number; y: number; on: { x: number | null; y: number | null } } {
  const boxes = lay(r, n);
  const own = boxes.length > 0 ? around(boxes) : { x: r.x, y: r.y, w: 0, h: 0 };
  const theirs = others.filter((b) => b.length > 0).map(around);
  const near = (at: number, from: number, size: number, middle: number, edges: number[]): { at: number; on: number | null } => {
    const ways = [{ line: middle, by: middle - (from + size / 2) }, ...edges.flatMap((line) => [from, from + size].map((e) => ({ line, by: line - e })))];
    const best = ways.reduce((a, b) => (Math.abs(b.by) < Math.abs(a.by) ? b : a));
    return Math.abs(best.by) <= reach ? { at: Math.round(at + best.by), on: best.line } : { at: Math.round(at / 4) * 4, on: null };
  };
  const x = near(r.x, own.x, own.w, 640, theirs.flatMap((b) => [b.x, b.x + b.w]));
  const y = near(r.y, own.y, own.h, 360, theirs.flatMap((b) => [b.y, b.y + b.h]));
  return { x: x.at, y: y.at, on: { x: x.on, y: y.on } };
}

/** A button's size as it is typed: "44", or "60, 20" for its width and height; null for neither. */
export function sizeFrom(text: string): number | [number, number] | null {
  const n = text.trim().split(/[,x\s]+/i).map(Number);
  if (n.length > 2 || n.some((v) => !(v > 0) || v === Infinity)) return null;
  return n.length === 2 ? [n[0], n[1]] : n[0];
}

/** The buttons of [hud], in the order the game shows them. */
export function buttonsOf(hud: Json | undefined): HudButton[] {
  const list = isObj(hud) && Array.isArray(hud.buttons) ? hud.buttons : [];
  const text = (v: Json | undefined) => (typeof v === "string" ? v : "");
  return list
    .map((b, at): HudButton => {
      const doc = isObj(b) ? b : {};
      return { at, id: text(doc.id), row: text(doc.row) || "main", menu: text(doc.menu), opens: text(doc.opens), order: num(doc.order) ?? 0, doc };
    })
    .sort((a, b) => a.order - b.order || a.at - b.at);
}

/** The row a menu opens in: that of the button that opens it, through the menus above it. */
export function rowOfMenu(menu: string, all: HudButton[], depth = 0): string {
  const by = all.find((b) => b.opens === menu);
  return !by || depth > 8 ? "main" : by.menu ? rowOfMenu(by.menu, all, depth + 1) : by.row;
}
