// The Maps view's editor: a map type as JSON, edited by path, kept step by step for undo; its
// groups as a tree in the order the generator puts them down; the fields of a schema object;
// and the weights' curve, worked out as the generator works it (mapgroups_runtime.lua).

export type Json = null | boolean | number | string | Json[] | { [k: string]: Json };
export type Obj = { [k: string]: Json };
export type Path = (string | number)[];

export const isObj = (v: Json | undefined): v is Obj => typeof v === "object" && v !== null && !Array.isArray(v);

/** What sits at `path` in `root`. */
export function getAt(root: Json | undefined, path: Path): Json | undefined {
  let at: Json | undefined = root;
  for (const k of path) {
    if (at === null || at === undefined) return undefined;
    if (typeof k === "number") at = Array.isArray(at) ? at[k] : undefined;
    else at = isObj(at) ? at[k] : undefined;
  }
  return at;
}

/** `root` with `value` at `path` (undefined takes the key away), copied along the path. */
export function setAt(root: Obj, path: Path, value: Json | undefined): Obj {
  const put = (node: Json | undefined, i: number): Json | undefined => {
    if (i === path.length) return value;
    const k = path[i];
    if (typeof k === "number") {
      const arr = Array.isArray(node) ? [...node] : [];
      const v = put(arr[k], i + 1);
      if (v === undefined) arr.splice(k, 1);
      else arr[k] = v;
      return arr;
    }
    const obj: Obj = isObj(node) ? { ...node } : {};
    const v = put(obj[k], i + 1);
    if (v === undefined) delete obj[k];
    else obj[k] = v;
    return obj;
  };
  return (put(root, 0) as Obj) ?? {};
}

/** `root` with the key at `path` taken away, and each table it leaves empty above it too, down
 * to depth `keep`: a reset sub-key never leaves `clumps = {}` behind (an empty table still
 * turns the key on, with its defaults, or fails the check). */
export function unsetAt(root: Obj, path: Path, keep: number): Obj {
  let next = setAt(root, path, undefined);
  for (let n = path.length - 1; n > keep; n--) {
    const up = path.slice(0, n);
    const v = getAt(next, up);
    if (!isObj(v) || Object.keys(v).length > 0) break;
    next = setAt(next, up, undefined);
  }
  return next;
}

/** Each step of an edit, for undo and redo: the whole map type as JSON text. */
export class History {
  private past: string[] = [];
  private future: string[] = [];
  private last: { key: string; at: number } | null = null;
  constructor(private limit = 200) {}
  /** The state before a change. Changes to the same `key` less than a second apart (a slider
   * dragged, a number typed) are one step. */
  push(before: Obj, key?: string, now = Date.now()) {
    const same = key !== undefined && this.last?.key === key && now - this.last.at < 1000;
    this.last = key === undefined ? null : { key, at: now };
    this.future = [];
    if (same && this.past.length > 0) return;
    this.past.push(JSON.stringify(before));
    if (this.past.length > this.limit) this.past.shift();
  }
  undo(now: Obj): Obj | null {
    this.last = null;
    const prev = this.past.pop();
    if (prev === undefined) return null;
    this.future.push(JSON.stringify(now));
    return JSON.parse(prev) as Obj;
  }
  redo(now: Obj): Obj | null {
    this.last = null;
    const next = this.future.pop();
    if (next === undefined) return null;
    this.past.push(JSON.stringify(now));
    return JSON.parse(next) as Obj;
  }
  get undoSize() {
    return this.past.length;
  }
  get redoSize() {
    return this.future.length;
  }
  clear() {
    this.past = [];
    this.future = [];
    this.last = null;
  }
}

/** A group in the tree: its name, where it is in the map type, how deep, its table. */
export interface GroupNode {
  name: string;
  path: Path;
  depth: number;
  spec: Obj;
}

/** A group's priority as the generator reads it: its own, else 90 for a path, 10 for shelling, 50. */
export const priorityOf = (s: Obj) => (typeof s.priority === "number" ? s.priority : s.span ? 90 : isObj(s.shelling) ? 10 : 50);

/** The map type's groups in the order the generator puts them down: top-level ones by priority
 * (higher first), a group another names (near, along, line, span_start, span_end, rubble)
 * before it, ties by name; each group's children after it, depth first. */
export function groupTree(mt: Obj): GroupNode[] {
  const groups = isObj(mt.groups) ? mt.groups : {};
  const names = Object.keys(groups).sort();
  const top = [...names].sort((a, b) => {
    const pa = priorityOf(groups[a] as Obj);
    const pb = priorityOf(groups[b] as Obj);
    return pa !== pb ? pb - pa : a < b ? -1 : a > b ? 1 : 0;
  });
  const named = (s: Obj): string[] => {
    const out: string[] = [];
    for (const n of Array.isArray(s.near) ? s.near : []) if (isObj(n) && typeof n.group === "string") out.push(n.group);
    if (isObj(s.along) && typeof s.along.group === "string") out.push(s.along.group);
    if (isObj(s.line) && typeof s.line.around === "string") out.push(s.line.around);
    for (const k of ["span_start", "span_end"]) if (typeof s[k] === "string") out.push(s[k] as string);
    return out;
  };
  const out: GroupNode[] = [];
  const done = new Set<string>();
  const visiting = new Set<string>();
  const kids = (spec: Obj, path: Path, depth: number) => {
    const ch = isObj(spec.children) ? spec.children : {};
    for (const c of Object.keys(ch).sort()) {
      const cs = ch[c];
      if (!isObj(cs)) continue;
      const p = [...path, "children", c];
      out.push({ name: c, path: p, depth, spec: cs });
      kids(cs, p, depth + 1);
    }
  };
  const add = (name: string) => {
    if (done.has(name) || visiting.has(name) || !isObj(groups[name])) return;
    visiting.add(name);
    const spec = groups[name] as Obj;
    for (const n of named(spec)) if (n !== name) add(n);
    for (const o of names) {
      const os = groups[o];
      if (o !== name && isObj(os) && isObj(os.state) && isObj(os.state.rubble) && os.state.rubble.group === name) add(o);
    }
    visiting.delete(name);
    done.add(name);
    out.push({ name, path: ["groups", name], depth: 0, spec });
    kids(spec, ["groups", name], 1);
  };
  for (const n of top) add(n);
  return out;
}

/** A field of a schema object, as a panel shows it. */
export interface Field {
  key: string;
  /** variants: a key written more than one way (a number or a table, yes or a kind...); kinds:
   * a list of some of `options`. */
  kind: "number" | "integer" | "enum" | "bool" | "string" | "object" | "strings" | "kinds" | "variants" | "list" | "map" | "numbers" | "points" | "free" | "other";
  help: string;
  min?: number;
  max?: number;
  options?: string[];
  /** An object's own fields, one level down. */
  fields?: Field[];
  /** variants: the ways to write it that need a control (a number, a table, a name). */
  variants?: Field[];
  /** variants: single values offered as they are (true, false, "random", "cobble"). */
  choices?: Json[];
  /** Its object can't be read without it. */
  required?: boolean;
  /** other: what it looks like as JSON, from the schema. */
  example?: string;
  /** A number's default, as its help gives it: "(600)". */
  def?: number;
  /** A list's default, as its help names it: "smooth (..., the default)". */
  defWord?: string;
  /** list: each item (a table); map: each value. */
  item?: Field;
  /** numbers: how many it holds, when the schema fixes it ([dx, dy]: 2). */
  size?: number;
  /** map: the names its keys may take, when the schema lists them. */
  keyOptions?: string[];
}

/** The value a key's help names as its default, "smooth (eased, the default)" or "(near, the
 * default)", when it is one of the key's values. */
export function defaultWordOf(help: string, values: string[]): string | undefined {
  const inside = /\((\w+), the default\)/.exec(help)?.[1];
  if (inside && values.includes(inside)) return inside;
  const before = /(\w+) \((?:[^()]*?, )?the default\)/.exec(help)?.[1];
  return before && values.includes(before) ? before : undefined;
}

/** The default a key's help gives first in brackets, "(600)" or "(50; ...)", or undefined. */
export function defaultOf(help: string): number | undefined {
  const m = /\((-?\d+(?:\.\d+)?)[),;]/.exec(help);
  return m ? Number(m[1]) : undefined;
}

/** A table whose kind picks its keys (a shape): the keys each kind takes, by the table's key. */
export const KIND_KEYS: Record<string, Record<string, string[]>> = {
  shape: {
    rect: ["x0", "y0", "x1", "y1"],
    ellipse: ["x", "y", "rx", "ry"],
    polygon: ["points"],
    blob: ["x", "y", "radius", "roughness"],
    band: ["group", "width"],
  },
};

/** The fields a table shows: with a kind that picks its keys, the kind and those keys only. */
export function shownFields(f: Field, v: Json | undefined): Field[] {
  const kinds = KIND_KEYS[f.key];
  const all = f.fields ?? [];
  if (!kinds) return all;
  const kind = isObj(v) && typeof v.kind === "string" ? v.kind : "";
  const keys = kinds[kind];
  return all.filter((x) => x.key === "kind" || (keys ? keys.includes(x.key) : false) || (isObj(v) && v[x.key] !== undefined));
}

/** A key's name as the panel shows it: `edge_weight` as "Edge weight". */
export function labelOf(key: string): string {
  const s = key.replace(/_/g, " ").replace(/([a-z])([A-Z])/g, (_, a: string, b: string) => `${a} ${b.toLowerCase()}`);
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** Keys measured on the map, by `parent.key` or `key`: their sliders run over the map's
 * length or height (half of it for a distance from the nearer edge or end). */
export const AXES: Record<string, "length" | "height" | "half_length" | "half_height"> = {
  "area.from": "length",
  "area.to": "length",
  "area.top": "height",
  "area.bottom": "height",
  "edge_distance.min": "half_height",
  "edge_distance.max": "half_height",
  "end_distance.min": "half_length",
  "end_distance.max": "half_length",
  keep_start_clear: "length",
  x: "length",
  y: "height",
  from: "length",
  to: "length",
  top: "height",
  bottom: "height",
  "shape.x0": "length",
  "shape.x1": "length",
  "shape.x": "length",
  "shape.y0": "height",
  "shape.y1": "height",
  "shape.y": "height",
};

/** The slider's range of a key measured on the map, or null. */
export function axisRange(parent: string, key: string, length: number, height = 720): [number, number] | null {
  const a = AXES[parent ? `${parent}.${key}` : key];
  if (!a || length === 0) return null;
  const top = a === "length" ? length : a === "height" ? height : a === "half_length" ? length / 2 : height / 2;
  return [0, Math.round(top)];
}

/** Keys of one table that are the two ends of one span, low then high: shown as one row. */
export const PAIRS: [string, string][] = [
  ["from", "to"],
  ["top", "bottom"],
  ["x0", "x1"],
  ["y0", "y1"],
  ["min", "max"],
];

/** A span's two ends among a table's fields, numbers both. */
export interface Pair {
  lo: Field;
  hi: Field;
}

/** The pairs among `fields`, in the order of the first of each. */
export function pairsOf(fields: Field[]): Pair[] {
  const num = (f: Field | undefined) => f !== undefined && (f.kind === "number" || f.kind === "integer");
  const out: Pair[] = [];
  for (const [l, h] of PAIRS) {
    const lo = fields.find((f) => f.key === l);
    const hi = fields.find((f) => f.key === h);
    if (num(lo) && num(hi)) out.push({ lo: lo as Field, hi: hi as Field });
  }
  return out.sort((x, y) => fields.indexOf(x.lo) - fields.indexOf(y.lo));
}

/** A key the generator leaves unused while another of the same table is set: density gives
 * way to count. */
export const GIVES_WAY: Record<string, string> = { density: "count" };

/** Each member's share of the picks, in percent, by its weight (1 unless set; 0 or less never). */
export function sharesOf(members: Json | undefined): number[] {
  const list = Array.isArray(members) ? members : [];
  const w = list.map((m) => (isObj(m) && typeof m.weight === "number" ? Math.max(0, m.weight) : 1));
  const total = w.reduce((a, b) => a + b, 0);
  return w.map((x) => (total > 0 ? (100 * x) / total : 0));
}

/** Keys a card's title shows by value alone: "cobble", not "kind cobble". */
const SUMMARY_PLAIN = new Set(["object", "kind", "image", "group", "id", "name", "title", "label", "text", "tree", "rock"]);

const CALLED = ["name", "title", "id", "label", "text"];

/** A table in a few words, for a card's title: its first plain values ("cobble, count 2, from 5000"). */
export function summaryOf(v: Json | undefined): string {
  if (!isObj(v)) return v === undefined || v === null ? "" : JSON.stringify(v);
  const parts: string[] = [];
  // What it is called says most.
  const at = (k: string) => (CALLED.includes(k) ? CALLED.indexOf(k) : CALLED.length);
  for (const [k, x] of Object.entries(v).sort((a, b) => at(a[0]) - at(b[0]))) {
    if (parts.length >= 4) break;
    if (typeof x === "string") parts.push(SUMMARY_PLAIN.has(k) ? x : `${k} ${x}`);
    else if (typeof x === "number") parts.push(SUMMARY_PLAIN.has(k) ? `${k} ${x}` : `${k} ${x}`);
    else if (typeof x === "boolean") parts.push(x ? k : `no ${k}`);
    else if (Array.isArray(x) && x.length > 0 && x.every((y) => typeof y !== "object")) parts.push(SUMMARY_PLAIN.has(k) ? x.join(", ") : `${k} ${x.join(", ")}`);
  }
  return parts.join(", ").replace(/_/g, " ");
}

/** Keys that name another group of the map type: picked from its groups. */
export const GROUP_REFS = new Set(["group", "face", "around", "near.group", "along.group", "rubble.group", "shape.group", "span_start", "span_end", "spawn"]);

type Schema = { [k: string]: unknown };

/** Where a schema's own keys stand among its definitions, for the references to them. */
export const ROOT = "#/properties";

function resolve(s: Schema | undefined, defs: Schema): Schema | undefined {
  if (!s) return s;
  const ref = s.$ref;
  if (typeof ref === "string" && ref.startsWith("#/definitions/")) return defs[ref.slice("#/definitions/".length)] as Schema | undefined;
  if (typeof ref === "string" && ref.startsWith("#/properties/")) return (defs[ROOT] as Schema | undefined)?.[ref.slice("#/properties/".length)] as Schema | undefined;
  return s;
}

/** What a value of schema `s` looks like as JSON: a short example for the JSON box. */
export function exampleOf(s: Schema | undefined, defs: Schema, depth = 0): Json | undefined {
  const r = resolve(s, defs);
  if (!r || depth > 3) return undefined;
  if ("const" in r) return r.const as Json;
  if (Array.isArray(r.enum)) return r.enum[0] as Json;
  const alts = (r.oneOf ?? r.anyOf) as Schema[] | undefined;
  if (Array.isArray(alts)) {
    // The richest way to write it shows the most.
    const rich = alts.find((a) => resolve(a, defs)?.type === "object") ?? alts[0];
    return exampleOf(rich, defs, depth);
  }
  switch (r.type) {
    case "number":
    case "integer":
      return typeof r.minimum === "number" && r.minimum > 0 ? r.minimum : 1;
    case "string":
      return "name";
    case "boolean":
      return true;
    case "array": {
      const one = exampleOf(r.items as Schema | undefined, defs, depth + 1);
      return one === undefined ? [] : [one];
    }
    case "object": {
      const props = (r.properties ?? {}) as { [k: string]: Schema };
      const need = new Set(Array.isArray(r.required) ? (r.required as string[]) : []);
      // What it needs, then what a reader writes first, then plain values; tables last.
      const plain = (k: string) => ["string", "number", "integer", "boolean"].includes(String(resolve(props[k], defs)?.type)) || Array.isArray(resolve(props[k], defs)?.enum);
      const rank = (k: string) => (need.has(k) ? 0 : EXAMPLE_FIRST.includes(k) ? 1 + EXAMPLE_FIRST.indexOf(k) / 100 : plain(k) ? 2 : 3);
      const keys = Object.keys(props)
        .sort((x, y) => rank(x) - rank(y))
        .slice(0, 3);
      const out: Obj = {};
      for (const k of keys) {
        const v = exampleOf(props[k], defs, depth + 1);
        if (v !== undefined) out[k] = v;
      }
      return out;
    }
  }
  return undefined;
}

/** Keys an example shows first, before others of their table. */
const EXAMPLE_FIRST = ["object", "kind", "group", "type", "x", "y", "dx", "dy", "count", "weight", "from", "to"];

/** How deep tables open in the panel: past it, a table is edited as a free value. */
const MAX_DEPTH = 4;

/** One schema node as a field. */
function fieldOf(key: string, raw: Schema, defs: Schema, depth: number, required: boolean): Field {
  const s = resolve(raw, defs) ?? {};
  const help = typeof raw.description === "string" ? raw.description : typeof s.description === "string" ? s.description : "";
  const f: Field = { key, kind: "other", help };
  if (required) f.required = true;
  const ty = s.type;
  const alts = (s.oneOf ?? s.anyOf) as Schema[] | undefined;
  if (Array.isArray(alts)) {
    // Single values are offered as they are; the rest each need a control of their own.
    const choices: Json[] = [];
    const variants: Field[] = [];
    for (const a of alts) {
      const r = resolve(a, defs) ?? {};
      if ("const" in r) choices.push(r.const as Json);
      else if (Array.isArray(r.enum) && r.type !== "array") choices.push(...(r.enum as Json[]));
      else if (r.type === "boolean") choices.push(true, false);
      else variants.push(fieldOf(key, { ...r, description: "" }, defs, depth, false));
    }
    // A table's keys in the order they are read, as one a level down.
    for (const v of variants) v.fields?.sort((x, y) => orderOf(x) - orderOf(y));
    f.kind = "variants";
    f.choices = choices;
    f.variants = variants;
    f.defWord = defaultWordOf(help, choices.filter((c): c is string => typeof c === "string"));
  } else if (Array.isArray(s.enum)) {
    f.kind = "enum";
    f.options = (s.enum as unknown[]).map(String);
    f.defWord = defaultWordOf(help, f.options);
  } else if (ty === "number" || ty === "integer") {
    f.kind = ty;
    f.def = defaultOf(help);
    if (typeof s.minimum === "number") f.min = s.minimum;
    if (typeof s.exclusiveMinimum === "number") f.min = s.exclusiveMinimum;
    if (typeof s.maximum === "number") f.max = s.maximum;
  } else if (ty === "boolean") f.kind = "bool";
  else if (ty === "string") f.kind = "string";
  else if (ty === "array") {
    const items = resolve(s.items as Schema | undefined, defs);
    const inner = items?.type === "array" ? resolve(items.items as Schema | undefined, defs) : undefined;
    if (items?.type === "string" && !Array.isArray(items.enum)) f.kind = "strings";
    else if (Array.isArray(items?.enum)) {
      f.kind = "kinds";
      f.options = (items.enum as unknown[]).map(String);
    } else if (items?.type === "object" && items.properties && depth < MAX_DEPTH) {
      // Each item a card of its own fields.
      f.kind = "list";
      f.item = { key: "item", kind: "object", help: "", fields: fieldsOf(items, defs, depth + 1) };
    } else if (items?.type === "number" || items?.type === "integer") {
      f.kind = "numbers";
      if (typeof s.minItems === "number" && s.minItems === s.maxItems) f.size = s.minItems;
    } else if (inner?.type === "number" || inner?.type === "integer") f.kind = "points";
    else f.kind = "free";
  } else if (ty === "object" && s.properties && depth < MAX_DEPTH) {
    f.kind = "object";
    f.fields = fieldsOf(s, defs, depth + 1);
  } else if (ty === "object" && isObj(s.additionalProperties as Json) && depth < MAX_DEPTH) {
    // Names to values: each row a name and its value's control.
    f.kind = "map";
    f.item = fieldOf("value", s.additionalProperties as Schema, defs, depth + 1, false);
    const names = resolve(s.propertyNames as Schema | undefined, defs);
    if (Array.isArray(names?.enum)) f.keyOptions = (names.enum as unknown[]).map(String);
  } else if (ty === undefined || ty === "object" || Array.isArray(ty)) f.kind = "free";
  if (f.kind === "other") {
    const ex = exampleOf(s, defs);
    if (ex !== undefined && !(isObj(ex) && Object.keys(ex).length === 0)) f.example = JSON.stringify(ex);
  }
  return f;
}

/** The fields of a schema object, in the schema's order: each key's kind, range, choices and
 * its line of help. */
export function fieldsOf(obj: Schema | undefined, defs: Schema, depth = 0): Field[] {
  const o = resolve(obj, defs);
  const props = (o?.properties ?? {}) as { [k: string]: Schema };
  const need = new Set(Array.isArray(o?.required) ? (o.required as string[]) : []);
  const out = Object.entries(props).map(([key, raw]) => fieldOf(key, raw, defs, depth, need.has(key)));
  // A table's keys in the order they are read (from before to, min before max), not by name.
  if (depth > 0) out.sort((a, b) => orderOf(a) - orderOf(b));
  return out;
}

/** The order a table's keys are shown in: what it needs first, then as they are read. */
const SUB_ORDER = ["kind", "group", "face", "around", "from", "to", "top", "bottom", "min", "average", "max", "count", "x", "y", "x0", "y0", "x1", "y1", "rx", "ry", "radius", "width", "height", "size"];
function orderOf(f: Field): number {
  const i = SUB_ORDER.indexOf(f.key);
  return (f.required ? -100 : 0) + (i < 0 ? SUB_ORDER.length : i);
}

/** Which of a variants field's ways `v` is written in: a choice ("c:<index>"), a variant
 * ("v:<index>"), or "" when unset or none fits. */
export function variantOf(f: Field, v: Json | undefined): string {
  if (v === undefined) return "";
  const ci = (f.choices ?? []).findIndex((c) => c === v);
  if (ci >= 0) return `c:${ci}`;
  const vi = (f.variants ?? []).findIndex((x) => fits(x, v));
  return vi >= 0 ? `v:${vi}` : "";
}

/** Whether `v` is written the way field `f` takes. */
function fits(f: Field, v: Json): boolean {
  switch (f.kind) {
    case "number":
      return typeof v === "number";
    case "integer":
      return typeof v === "number" && Number.isInteger(v);
    case "string":
    case "enum":
      return typeof v === "string";
    case "bool":
      return typeof v === "boolean";
    case "object":
      return isObj(v);
    case "strings":
    case "kinds":
    case "list":
    case "points":
      return Array.isArray(v);
    case "numbers":
      return Array.isArray(v) && v.every((x) => typeof x === "number");
    case "map":
      return isObj(v);
    case "free":
      return true;
    default:
      return Array.isArray(v) ? f.example?.startsWith("[") === true : isObj(v) ? f.example?.startsWith("{") === true : false;
  }
}

/** A value to start a variant with, from what was there: a number's range around it, a range's
 * average as a number, a name kept as a name. */
export function startOf(f: Field, from: Json | undefined): Json {
  const n = typeof from === "number" ? from : isObj(from) && typeof from.average === "number" ? from.average : isObj(from) && typeof from.min === "number" ? from.min : undefined;
  switch (f.kind) {
    case "number":
    case "integer":
      return n ?? (f.min !== undefined && f.min > 0 ? f.min : 1);
    case "string":
      return typeof from === "string" ? from : "";
    case "object": {
      const keys = (f.fields ?? []).map((x) => x.key);
      const base = n ?? 1;
      if (keys.includes("average")) return { average: base, min: round2(base * 0.8), max: round2(base * 1.4) };
      if (keys.includes("min") && keys.includes("max")) return { min: base, max: base };
      // One that needs nothing starts empty: a value made up for a key may be a mistake there.
      const need = (f.fields ?? []).find((x) => x.required);
      return need ? { [need.key]: need.kind === "number" || need.kind === "integer" ? base : (need.options?.[0] ?? "") } : {};
    }
    case "strings":
    case "kinds":
    case "list":
    case "points":
      return [];
    case "numbers":
      return f.size ? Array.from({ length: f.size }, () => n ?? 1) : [];
    case "map":
      return {};
    case "variants":
      return f.variants?.[0] ? startOf(f.variants[0], from) : (f.choices?.[0] ?? null);
    case "enum":
      return f.options?.[0] ?? "";
    case "bool":
      return true;
    default:
      return f.example ? (JSON.parse(f.example) as Json) : null;
  }
}
const round2 = (n: number) => Math.round(n * 100) / 100;

/** The required keys an object at `v` is missing, by the field's own fields. */
export function missingOf(f: Field, v: Json | undefined): string[] {
  if (!isObj(v)) return [];
  return (f.fields ?? []).filter((x) => x.required && v[x.key] === undefined).map((x) => x.key);
}

// The weights, as mapgroups_runtime.lua weighs a spot.
function factor(w: number, s: number): number {
  w = Math.max(-10, Math.min(10, w));
  return w >= 0 ? 1 + 0.9 * w * s : Math.max(0, 1 + 0.1 * w * s);
}
function falloff(t: number, kind: Json | undefined): number {
  t = Math.max(0, Math.min(1, t));
  return kind === "linear" ? t : t * t * (3 - 2 * t);
}
const num = (v: Json | undefined) => (typeof v === "number" ? v : undefined);

/** How likely a spot is across the map's height (top to bottom, `n` steps), by the group's
 * edge and centre weights, falloff and edge distances: 0 where it can't go. */
export function acrossCurve(spec: Obj, height = 720, n = 48): number[] {
  const ed = isObj(spec.edge_distance) ? spec.edge_distance : {};
  const area = isObj(spec.area) ? spec.area : {};
  const out: number[] = [];
  for (let i = 0; i <= n; i++) {
    const y = (height * i) / n;
    const de = Math.min(y, height - y);
    if (de < (num(ed.min) ?? 0) || (num(ed.max) !== undefined && de > (num(ed.max) as number))) {
      out.push(0);
      continue;
    }
    if (y < (num(area.top) ?? 0) || y > (num(area.bottom) ?? height)) {
      out.push(0);
      continue;
    }
    const t = falloff(de / (height / 2), spec.falloff);
    let f = 1;
    if (num(spec.edge_weight) !== undefined) f *= factor(num(spec.edge_weight) as number, 1 - t);
    if (num(spec.centre_weight) !== undefined) f *= factor(num(spec.centre_weight) as number, t);
    out.push(f);
  }
  return out;
}

/** How likely a spot is along the map's length (start to end, `n` steps), by the start, end and
 * middle weights, falloff, end distances and area. */
export function alongCurve(spec: Obj, length = 12600, n = 64): number[] {
  const nd = isObj(spec.end_distance) ? spec.end_distance : {};
  const area = isObj(spec.area) ? spec.area : {};
  const out: number[] = [];
  for (let i = 0; i <= n; i++) {
    const x = (length * i) / n;
    const dn = Math.min(x, length - x);
    if (dn < (num(nd.min) ?? 0) || (num(nd.max) !== undefined && dn > (num(nd.max) as number))) {
      out.push(0);
      continue;
    }
    if (x < (num(area.from) ?? 0) || x > (num(area.to) ?? length)) {
      out.push(0);
      continue;
    }
    const u = Math.max(0, Math.min(1, x / length));
    let f = 1;
    if (num(spec.start_weight) !== undefined) f *= factor(num(spec.start_weight) as number, falloff(1 - 2 * u, spec.falloff));
    if (num(spec.end_weight) !== undefined) f *= factor(num(spec.end_weight) as number, falloff(2 * u - 1, spec.falloff));
    if (num(spec.middle_weight) !== undefined) f *= factor(num(spec.middle_weight) as number, falloff(1 - Math.abs(2 * u - 1), spec.falloff));
    out.push(f);
  }
  return out;
}

/** A group's colour in the preview's footprints, by its name. */
export function groupColour(name: string): string {
  let h = 0;
  for (const c of name) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  return `hsl(${h % 360} 75% 55%)`;
}

/** A member made from a piece of the picker: what a group's member names it by. */
export function memberOf(kind: string, name: string): Obj {
  if (kind === "tree") return { tree: Number(name) };
  if (kind === "rock") return { rock: Number(name) };
  if (kind === "image") return { image: name, as: "decal" };
  return { object: name };
}

/** A name not taken among `taken`: `base`, or `base_2`, `base_3`... */
export function freeName(base: string, taken: Iterable<string>): string {
  const set = new Set(taken);
  if (!set.has(base)) return base;
  for (let i = 2; ; i++) if (!set.has(`${base}_${i}`)) return `${base}_${i}`;
}

/** A group's or a library entry's name: letters, digits and _. */
export const NAME_RE = /^[A-Za-z0-9_]+$/;

/** `obj` with key `from` named `to`, in the same place among its keys. */
export function renameKey(obj: Obj, from: string, to: string): Obj {
  const out: Obj = {};
  for (const [k, v] of Object.entries(obj)) out[k === from ? to : k] = v;
  return out;
}

/** Keys whose text, or list of texts, is the name of another group of the map type. */
const NAMES_GROUP = new Set(["group", "face", "around", "joins", "span_start", "span_end", "spawn"]);

/** `v` with group `from` called `to` wherever a rule or a placement in it names it. */
export function renameRefs<T extends Json>(v: T, from: string, to: string): T {
  const walk = (x: Json, names: boolean): Json => {
    if (typeof x === "string") return names && x === from ? to : x;
    if (Array.isArray(x)) return x.map((y) => walk(y, names));
    return isObj(x) ? Object.fromEntries(Object.entries(x).map(([k, y]) => [k, walk(y, NAMES_GROUP.has(k))])) : x;
  };
  return walk(v, false) as T;
}

/** What the outline calls a member: its id, else the piece it puts down. */
export function memberLabel(m: Json | undefined, i: number): string {
  if (!isObj(m)) return String(i + 1);
  if (typeof m.id === "string") return m.id;
  if (typeof m.object === "string") return m.object;
  if (m.tree !== undefined) return `tree ${String(m.tree)}`;
  if (m.rock !== undefined) return `rock ${String(m.rock)}`;
  if (typeof m.image === "string") return m.image;
  if (Array.isArray(m.prefab)) return `prefab (${m.prefab.length})`;
  return String(i + 1);
}

/** A piece on the preview, as the editor finds it in the map type. */
export interface PieceRef {
  /** The group's full name: mod:type:group:child... ("fixed" for a fixed placement). */
  group: string;
  /** The member's id, or its place in the group's members from 1. */
  member: string;
  /** A fixed placement's index, or null. */
  fixed: number | null;
  /** Its box on the map: x0, y0, x1, y1. */
  bx: number[];
  /** The map type's own entry that put it down, when it is no group's. */
  entry?: { list: string; index: number } | null;
}

/** The path of a preview piece's group in the map type, when the map type still has it. */
export function groupPathOf(doc: Obj, full: string): Path | null {
  const parts = full.split(":").slice(2);
  if (parts.length === 0 || parts[0] === "fixed") return null;
  const p: Path = ["groups", parts[0]];
  for (const c of parts.slice(1)) p.push("children", c);
  return isObj(getAt(doc, p)) ? p : null;
}

/** The index of a group's member by its id, or by its place from 1; -1 when it has none such. */
export function memberIndexOf(doc: Obj, group: Path, id: string): number {
  const list = getAt(doc, [...group, "members"]);
  if (!Array.isArray(list)) return -1;
  const byId = list.findIndex((m) => isObj(m) && m.id === id);
  if (byId >= 0) return byId;
  const n = Number(id);
  return Number.isInteger(n) && n >= 1 && n <= list.length ? n - 1 : -1;
}

/** Where a picked piece is edited: its fixed placement, else its member, else its group. */
export function pathOfPiece(doc: Obj, p: PieceRef): Path | null {
  if (p.entry) return isObj(getAt(doc, [p.entry.list, p.entry.index])) ? [p.entry.list, p.entry.index] : null;
  if (p.fixed !== null) return isObj(getAt(doc, ["fixed", p.fixed])) ? ["fixed", p.fixed] : null;
  const g = groupPathOf(doc, p.group);
  if (!g) return null;
  const i = memberIndexOf(doc, g, p.member);
  return i >= 0 ? [...g, "members", i] : g;
}

/** A piece pinned where it fell: its member as a fixed placement at the piece's middle, and its
 * group one fewer (when it has a count). Null for a fixed piece or one whose group is gone. */
export function pinPiece(doc: Obj, p: PieceRef): { doc: Obj; sel: Path } | null {
  if (p.fixed !== null || p.entry) return null;
  const g = groupPathOf(doc, p.group);
  if (!g) return null;
  const i = memberIndexOf(doc, g, p.member);
  const member = i >= 0 ? getAt(doc, [...g, "members", i]) : undefined;
  const fixed = Array.isArray(doc.fixed) ? doc.fixed : [];
  const at = { x: Math.round((p.bx[0] + p.bx[2]) / 2), y: Math.round((p.bx[1] + p.bx[3]) / 2) };
  let next = setAt(doc, ["fixed"], [...fixed, { ...(isObj(member) ? member : {}), ...at }]);
  const count = getAt(next, [...g, "count"]);
  if (typeof count === "number" && count > 0) next = setAt(next, [...g, "count"], count - 1);
  return { doc: next, sel: ["fixed", fixed.length] };
}

/** The deepest part of `path` that `doc` still has ([] at worst): where a selection goes when
 * an undo or a removal takes what it pointed at. */
export function existingPath(doc: Obj, path: Path): Path {
  // Lists ("members", "children") and the bare "groups" or "fixed" are not things to show.
  for (let n = path.length; n > 1; n--) {
    const p = path.slice(0, n);
    const last = p[n - 1];
    if (last === "members" || last === "children") continue;
    if (getAt(doc, p) !== undefined) return p;
  }
  return [];
}

/** What a selection is: the map type, a group, one of its members, or a fixed placement. */
/** The map type's own lists the outline shows as entries, as groups: roads, buildings, objects. */
export const ENTRY_LISTS = ["roads", "buildings", "objects"] as const;
export type EntryList = (typeof ENTRY_LISTS)[number];
export const isEntryList = (k: Json | undefined): k is EntryList => typeof k === "string" && (ENTRY_LISTS as readonly string[]).includes(k);

/** A new entry of one of those lists: what each needs to do something. */
export function newEntry(list: EntryList): Obj {
  if (list === "roads") return { kind: "dirt", count: 1 };
  if (list === "buildings") return { object: "smallHouse", count: 2 };
  return { object: "crate", count: 4 };
}

/** A piece from the catalogue put into an entry: a building joins a buildings entry's list (one
 * is picked for each place), an object becomes an objects entry's object. */
export function withPiece(list: EntryList, entry: Obj, kind: string, name: string): Obj | null {
  if (kind !== "object" || list === "roads") return null;
  if (list === "objects") return { ...entry, object: name };
  const was = entry.object;
  const all = Array.isArray(was) ? was : typeof was === "string" ? [was] : [];
  return { ...entry, object: all.length === 0 ? name : [...all, name] };
}

/** What a hand placement holds: a piece of its own, or a slot one of a group's members fills. */
export const slotKind = (f: Json | undefined): "piece" | "group" => (isObj(f) && typeof f.group === "string" ? "group" : "piece");

/** A placement switched to a slot of group `group`, or back to a piece of its own (`piece`):
 * the other way's keys go, the place, chance, link and the rest stay. */
export function asSlot(f: Obj, group: string | null, piece: Obj = { object: "crate" }): Obj {
  const out: Obj = {};
  for (const [k, v] of Object.entries(f)) if (!PIECE_KEYS.includes(k) && k !== "group") out[k] = v;
  return group ? { ...out, group } : { ...piece, ...out };
}
const PIECE_KEYS = ["object", "tree", "rock", "image", "prefab", "as"];

/** The sets the hand placements are filed under, in the order first used. */
export function setsOf(doc: Obj): string[] {
  const out: string[] = [];
  for (const f of Array.isArray(doc.fixed) ? doc.fixed : []) {
    if (isObj(f) && typeof f.set === "string" && f.set !== "" && !out.includes(f.set)) out.push(f.set);
  }
  return out;
}

export function kindOf(sel: Path): "type" | "group" | "member" | "fixed" | "entry" | "area" {
  if (sel.length === 0) return "type";
  if (sel[0] === "areas") return "area";
  if (sel[0] === "fixed") return "fixed";
  if (isEntryList(sel[0])) return "entry";
  return sel[sel.length - 2] === "members" ? "member" : "group";
}

/** The group a selection is in (itself when it is one), or null. */
export function groupOfSel(sel: Path): Path | null {
  const k = kindOf(sel);
  return k === "group" ? sel : k === "member" ? sel.slice(0, -2) : null;
}

/** Fields shown together under a heading. */
export interface FieldSection {
  id: string;
  fields: Field[];
}

/** The panels' headings and the keys under each; a key under none goes under "more". */
export const TYPE_SECTIONS: [string, string[]][] = [
  ["map", ["name", "length", "height", "start", "background", "snow"]],
  ["game_pieces", ["roads", "buildings", "objects", "trees", "rocks", "hedges", "rooftops", "ground"]],
  ["images", ["sprites"]],
];
export const GROUP_SECTIONS: [string, string[]][] = [
  ["placing", ["count", "density", "chance", "vacant", "spacing", "scale", "rotation", "rotation_jitter", "clumps", "pad", "overlap", "keep_start_clear", "priority"]],
  ["where", ["area", "shape", "pattern", "mask", "edge_distance", "end_distance", "noise", "where"]],
  ["weights", ["edge_weight", "centre_weight", "start_weight", "end_weight", "middle_weight", "falloff"]],
  ["parent", ["by_parent", "on_parent", "parent_distance", "per_parent"]],
  ["paths", ["span", "span_from", "span_start", "span_end", "span_by", "span_bounds", "span_fit", "curve", "road", "width", "pieces", "junction", "junction_spacing", "junction_clear", "river", "bridge", "ford_chance", "along", "line"]],
  ["battle", ["rooftops", "state", "shelling", "hill", "buffs", "mark"]],
];
/** A hand placement: where, then what makes it vary by seed and what it is linked to. */
export const FIXED_SECTIONS: [string, string[]][] = [
  ["placed", ["x", "y", "rotation", "scale"]],
  ["hand", ["chance", "spread", "rotation_jitter", "name", "link", "set"]],
];
/** An area drawn on the map: where, what it is, then what it starts with the battle. */
export const AREA_SECTIONS: [string, string[]][] = [
  ["placed", ["name", "from", "to", "top", "bottom", "x", "y", "radius"]],
  ["area", ["kind", "obstacle", "margin", "effects"]],
  ["battle", ["zone", "objective", "garrison", "spawns"]],
  ["where", ["chance", "where"]],
];
export const MEMBER_SECTIONS: [string, string[]][] = [
  ["placed", ["x", "y"]],
  ["piece", ["object", "tree", "rock", "image", "prefab", "as", "id", "weight"]],
  ["look", ["size", "scale", "rotation", "layer", "looks", "tile", "blend", "radius", "cover"]],
  ["battle", ["zone", "objective", "garrison", "spawns", "buffs", "light", "on_destroyed", "destroyed", "state", "side"]],
  ["where", ["where", "parents"]],
];

/** `fields` under the headings of `layout`, in its order; the rest under "more" by name; empty
 * headings left out. */
export function sectionsOf(fields: Field[], layout: [string, string[]][]): FieldSection[] {
  const by = new Map(fields.map((f) => [f.key, f]));
  const out: FieldSection[] = [];
  for (const [id, keys] of layout) {
    const fs = keys.flatMap((k) => {
      const f = by.get(k);
      by.delete(k);
      return f ? [f] : [];
    });
    if (fs.length > 0) out.push({ id, fields: fs });
  }
  const rest = [...by.values()].sort((a, b) => (a.key < b.key ? -1 : a.key > b.key ? 1 : 0));
  if (rest.length > 0) out.push({ id: "more", fields: rest });
  return out;
}

/** Whether a field matches what was typed in the panel's search: its key or its help. */
export function fieldMatches(f: Field, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return f.key.toLowerCase().includes(q) || labelOf(f.key).toLowerCase().includes(q) || f.help.toLowerCase().includes(q) || (f.fields ?? []).some((s) => fieldMatches(s, q));
}

/** How many of `fields` the object at `path` sets. */
export function setCount(doc: Obj, path: Path, fields: Field[]): number {
  return fields.filter((f) => getAt(doc, [...path, f.key]) !== undefined).length;
}

/** Where a group may go on the map by its hard limits, as mapgroups_runtime.lua holds it: its
 * area, the start kept clear (600, or 0 for a child), the least distance from the edges and
 * the ends. [x0, y0, x1, y1]. */
export function allowedBox(spec: Obj, child: boolean, length: number, height = 720): [number, number, number, number] {
  const area = isObj(spec.area) ? spec.area : {};
  const ed = isObj(spec.edge_distance) ? spec.edge_distance : {};
  const nd = isObj(spec.end_distance) ? spec.end_distance : {};
  const clear = num(spec.keep_start_clear) ?? (child ? 0 : 600);
  const x0 = Math.max(num(area.from) ?? 0, clear, num(nd.min) ?? 0);
  const x1 = Math.min(num(area.to) ?? length, length - (num(nd.min) ?? 0));
  const y0 = Math.max(num(area.top) ?? 0, num(ed.min) ?? 0);
  const y1 = Math.min(num(area.bottom) ?? height, height - (num(ed.min) ?? 0));
  return [x0, y0, Math.max(x0, x1), Math.max(y0, y1)];
}

/** A group's name as the preview's pieces and report end their full name: "trees", or
 * "trees:saplings" for a child. */
export function groupKeyOf(path: Path): string {
  return path.filter((_, i) => i % 2 === 1).join(":");
}
