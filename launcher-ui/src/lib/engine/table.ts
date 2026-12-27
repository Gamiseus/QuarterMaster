/** Things of one kind as a table: a row for each, a column for each plain key. */
import type { FieldChange, FieldEdit, KeyStep, ThingKind } from "../bindings";
import { fieldEdits, isSimple, left, numberEdits, numberText, partsOf, percentOf, placeOf, show, split, type Mod, type NumberRow, type Part } from "./inspect";
import { gameText, mainNumbers, nameOf, pictureKey, sortNumbers, sortRest, soundKey } from "./keys";
import { getAt, setAt, type Field, type Json, type Obj } from "./mapedit";
import type { Row } from "./things";

/** The kinds whose things have plain values worth comparing. */
export const TABLE_KINDS: ThingKind[] = ["soldier", "weapon", "weapon_kind", "launcher", "vehicle", "ordnance", "explosion", "class", "skill", "ability", "perk", "buff", "resource", "condition", "civilians", "formation", "option"];

/** The table of a thing that has several, by its group. */
const MAIN: Partial<Record<ThingKind, string>> = { soldier: "soldiers", weapon: "weapons", vehicle: "vehicles" };

export interface Column {
  /** Its own: a weapon's "ammo" is a number and, beside it, a kind of ammunition. */
  id: string;
  key: string;
  label: string;
  field: Field;
  /** Set for a number that also takes "x1.2" and "+25". */
  number: NumberRow | null;
}

export interface Line {
  row: Row;
  part: Part;
  /** What the mod sets. */
  doc: Obj;
  /** Its keys: some of the kind's columns are not among them. */
  has: Map<string, NumberRow | Field>;
}

const LONG = new Set(["description", "text"]);
/** Said by the row's own name. */
const NAMES = new Set(["name", "label", "title"]);

const SHAPES = new WeakMap<Field[], { columns: Column[]; has: Map<string, NumberRow | Field> }>();

function shapeOf(p: Part) {
  const known = SHAPES.get(p.fields);
  if (known) return known;
  const s = split(p.fields);
  const { first, rest } = sortRest(s.rest);
  const plain = (all: Field[]) => all.filter(isSimple).map((f) => ({ id: f.key, key: f.key, label: nameOf(f.key, false), field: f, number: null }));
  // A text of some length goes last: the values are what one compares.
  const long = first.filter((f) => LONG.has(f.key));
  const named = first.filter((f) => NAMES.has(f.key));
  const said = first.filter((f) => !NAMES.has(f.key) && !LONG.has(f.key));
  const columns: Column[] = [...plain(named), ...sortNumbers(p.table, s.numbers).map((n) => ({ id: `stats.${n.key}`, key: n.key, label: nameOf(n.key), field: n.field, number: n })), ...plain(said), ...plain(rest), ...plain(long)];
  const has = new Map<string, NumberRow | Field>(columns.map((c) => [c.id, c.number ?? c.field]));
  const made = { columns, has };
  SHAPES.set(p.fields, made);
  return made;
}

/** A row whose table another one has in the file: nothing can be typed there. */
const NONE: Line["has"] = new Map();

/** The rows that have a table, each with what the mod sets in it; `texts` holds the files' values. */
export function linesFor(rows: Row[], mod: Mod, texts: Record<string, Json | undefined>): Line[] {
  return rows.flatMap((row) => {
    const parts = partsOf(row, mod);
    const part = parts.find((p) => p.table === MAIN[row.group]) ?? parts[0];
    if (!part) return [];
    const doc = part.at ? getAt(texts[part.file], part.at) : undefined;
    return [{ row, part, doc: doc !== null && typeof doc === "object" && !Array.isArray(doc) ? doc : {}, has: part.taken ? NONE : shapeOf(part).has }];
  });
}

/** Every column the lines have, in the inspector's order. */
export function columnsOf(lines: Line[]): Column[] {
  const out = new Map<string, Column>();
  for (const fields of new Set(lines.map((l) => l.part.fields))) for (const c of SHAPES.get(fields)?.columns ?? []) if (!out.has(c.id)) out.set(c.id, c);
  return [...out.values()];
}

/** The columns a table starts with: what is changed most, and what the mod sets. */
export function startColumns(all: Column[], lines: Line[]): Set<string> {
  const main = new Set(lines.flatMap((l) => mainNumbers(l.part.table)));
  const used = all.filter((c) => !NAMES.has(c.key) && !LONG.has(c.key) && !pictureKey(c.field) && !soundKey(c.field) && (main.has(c.key) || lines.some((l) => mineText(l, c) !== "")));
  return new Set((used.length > 0 ? used : all.slice(0, 8)).map((c) => c.id));
}

export const gameOf = (l: Line, c: Column) => (c.number ? left(l.part, l.doc, c.key).value : l.part.game[c.key]);

/** What the mod sets, as text; empty when it leaves the game's. */
export function mineText(l: Line, c: Column): string {
  const own = l.has.get(c.id);
  if (!own) return "";
  return "field" in own ? (numberText(l.doc, c.key) ?? "...") : show(l.doc[c.key]);
}

export const gamesText = (l: Line, c: Column, typed = false): string => gameText(gameOf(l, c), typed);

/** The number a cell comes to, for sorting: "x1.2" of the game's 100 is 120. */
export function numberOf(l: Line, c: Column): number | null {
  const mine = mineText(l, c);
  const g = gameOf(l, c)?.value;
  const base = typeof g === "number" ? g : Array.isArray(g) && typeof g[0] === "number" ? g[0] : null;
  if (mine === "") return base;
  const n = Number.parseFloat(mine.replace(/^x/, ""));
  if (Number.isNaN(n)) return null;
  if (mine.startsWith("x")) return base === null ? null : base * n;
  return mine.startsWith("+") && base !== null ? base + n : n;
}

/** Rows in the order of a column, the ones without a value last. */
export function sorted(lines: Line[], c: Column, down: boolean): Line[] {
  const way = down ? -1 : 1;
  const text = (l: Line) => mineText(l, c) || gamesText(l, c);
  return lines
    .map((l) => ({ l, n: numberOf(l, c), s: text(l) }))
    .sort((a, b) => {
      if ((a.s === "") !== (b.s === "")) return a.s === "" ? 1 : -1;
      return a.n !== null && b.n !== null ? way * (a.n - b.n) : way * a.s.localeCompare(b.s);
    })
    .map((x) => x.l);
}

export interface CellEdit {
  line: Line;
  column: Column;
  text: string;
}

/** What a text typed in a cell writes; null for one it can't read, or a key the thing has not. */
export function editsFor(e: CellEdit): FieldEdit[] | null {
  const own = e.line.has.get(e.column.id);
  if (!own) return null;
  const game = gameOf(e.line, e.column)?.value as Json | undefined;
  const text = percentOf(e.text, mineText(e.line, e.column), game, "field" in own ? own.field : own);
  return "field" in own ? numberEdits(own, text, game) : fieldEdits(own, [own.key], text, game);
}

/** The changes of many parts in one file, each at its place as the file stands. Things made on
 * the way are counted, so that two new entries of a list do not become one. */
export async function changesIn(values: Json, wanted: { part: Part; edits: FieldEdit[] }[]): Promise<FieldChange[]> {
  let all = values !== null && typeof values === "object" && !Array.isArray(values) ? values : {};
  const out: FieldChange[] = [];
  for (const w of wanted) {
    const at = await placeOf(w.part, async (key: KeyStep[]) => getAt(all, key) ?? null);
    // Nothing is made only to take something out of it.
    const edits = w.edits.some((e) => e.value !== null) ? [...at.first, ...w.edits] : w.edits;
    out.push({ thing: at.key, edits });
    for (const e of edits) if (e.value !== null) all = setAt(all, [...at.key, ...e.key], e.value as Json);
  }
  return out;
}
