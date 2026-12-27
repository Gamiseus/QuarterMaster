/** What the inspector shows for a thing: its tables, one part each, with every key the schema
 * gives them. A part the mod does not have yet says where it would go. */
import factionSchema from "../../../../schemas/faction.schema.json";
import modSchema from "../../../../schemas/mod.schema.json";
import qmSchema from "../../../../schemas/qm.schema.json";
import structuresSchema from "../../../../schemas/structures.schema.json";
import type { EngineOutline, EngineThing, FieldEdit, GameThing, GameThings, GameValue, KeyStep, ThingKind } from "../bindings";
import { fieldsOf, isObj, ROOT, type Field, type Json, type Obj } from "./mapedit";
import { GAME_KIND, gameThing, oneOf, type Row } from "./things";

type Schema = { [k: string]: unknown };

export interface Part {
  key: string;
  /** The table's name in the file: "soldiers", "units". */
  table: string;
  file: string;
  /** Its place; none while the mod has no such table. */
  at: KeyStep[] | null;
  /** Where it goes when a key of it is first set. */
  make: { table: KeyStep[]; id: string; same?: Obj } | { list: KeyStep[]; same: Obj } | null;
  fields: Field[];
  /** The game's values, by dotted key. */
  game: Partial<Record<string, GameValue>>;
  /** Whose values those are, when the thing is new and starts from one of the game's. */
  from: string | null;
  /** The file has the table already, for the other side or for both: it can't hold a second one. */
  taken?: "allied" | "axis" | "both";
}

/** The keys of an option in config.toml. */
const OPTIONS: Schema = {
  properties: {
    options: {
      items: {
        type: "object",
        required: ["id", "label"],
        properties: {
          id: { type: "string" },
          label: { type: "string" },
          type: { type: "string", enum: ["checkbox", "cycle", "slider", "text", "button", "separator", "submenu"] },
          default: {},
          description: { type: "string" },
          options: {},
          labels: { type: "array", items: { type: "string" } },
          min: { type: "number" },
          max: { type: "number" },
          step: { type: "number" },
          submenu: { type: "string" },
          button_text: { type: "string" },
          on_click: { type: "string" },
          show_if: {},
          locked_if: {},
          max_length: { type: "integer" },
          placeholder: { type: "string" },
          locked: { type: "boolean" },
        },
      },
    },
  },
};

const isSchema = (v: unknown): v is Schema => v !== null && typeof v === "object" && !Array.isArray(v);

function rootOf(file: string): Schema | null {
  const f = file.toLowerCase();
  if (f === "mod.json") return modSchema as Schema;
  if (f === "faction.toml") return factionSchema as Schema;
  if (f === "structures.toml") return structuresSchema as Schema;
  if (f === "config.toml") return OPTIONS;
  if (f === "qm.toml" || f === "quartermaster.toml" || (f.startsWith("qm/") && f.endsWith(".toml"))) return qmSchema as Schema;
  return null;
}

function resolved(s: unknown, defs: Schema): Schema | null {
  let at = s;
  for (let i = 0; isSchema(at) && i < 8; i++) {
    const ref = at.$ref;
    if (typeof ref === "string" && ref.startsWith("#/definitions/")) at = defs[ref.slice("#/definitions/".length)];
    else if (typeof ref === "string" && ref.startsWith("#/properties/")) at = (defs[ROOT] as Schema)?.[ref.slice("#/properties/".length)];
    else if (Array.isArray(at.allOf) && at.allOf.length === 1) at = at.allOf[0];
    else return at;
  }
  return isSchema(at) ? at : null;
}

/** A schema node's table form: a key that also takes a plain value has more than one. */
function tableForm(s: Schema, defs: Schema): Schema {
  const alts = (s.anyOf ?? s.oneOf) as unknown[] | undefined;
  if (!Array.isArray(alts)) return s;
  return alts.map((a) => resolved(a, defs)).find((a) => a && (a.properties || a.items || a.additionalProperties)) ?? s;
}

/** The keys a table at this place takes. */
export function fieldsAt(file: string, key: KeyStep[]): Field[] {
  const root = rootOf(file);
  if (!root) return [];
  const defs = { ...(root.definitions as Schema | undefined), [ROOT]: root.properties } as Schema;
  let at: Schema | null = root;
  for (const step of key) {
    if (!at) return [];
    const t = tableForm(at, defs);
    const props = t.properties as Schema | undefined;
    at = resolved(typeof step === "number" ? t.items : (props?.[step] ?? t.additionalProperties), defs);
  }
  if (!at) return [];
  const known = KNOWN.get(at);
  if (known) return known;
  const fields = fieldsOf(tableForm(at, defs), defs);
  KNOWN.set(at, fields);
  return fields;
}

/** The keys of the tables looked at before: a mod has many of one kind. */
const KNOWN = new WeakMap<Schema, Field[]>();

/** Fields without some keys: the same list each time for the same ones, so what is worked out from
 * it is kept. */
const LESS = new WeakMap<Field[], Map<string, Field[]>>();
function without(fields: Field[], own: Set<string>): Field[] {
  const by = LESS.get(fields) ?? new Map<string, Field[]>();
  LESS.set(fields, by);
  const key = [...own].join();
  const less = by.get(key) ?? fields.filter((f) => !own.has(f.key));
  by.set(key, less);
  return less;
}

/** Where a table of the game's thing goes, by its group: the table, how its entry names the thing. */
const LISTS: Partial<Record<ThingKind, [table: string, by: string]>> = {
  weapon: ["weapons", "reskin"],
  ordnance: ["ordnance", "replaces"],
  explosion: ["explosions", "replaces"],
};
const NAMED: Partial<Record<ThingKind, string>> = {
  class: "classes",
  launcher: "launchers",
  ability: "abilities",
  perk: "perks",
  buff: "buffs",
  pool: "pools",
  condition: "conditions",
};

export interface Mod {
  outline: EngineOutline;
  game: Partial<Record<ThingKind, GameThings>>;
}

/** The mod's faction file, when it is a faction: where a table for this side goes in it. */
export function factionPlace(o: EngineOutline, side: string | null): KeyStep[] | null {
  const mine = o.things.filter((t) => t.kind === "faction");
  if (mine.length === 0) return null;
  const f = side ? mine.find((t) => t.replaces === side || t.side === side) : mine[0];
  return f ? f.key : null;
}

/** Where the mod writes a table: its side of the faction file, else that file's top, else qm.toml,
 * whichever takes the table first. */
export function homeOf(faction: KeyStep[] | null, table: string, entry: KeyStep): { file: string; at: KeyStep[] } | null {
  const places = [...(faction ? [{ file: "faction.toml", at: [...faction, table] }, { file: "faction.toml", at: [table] }] : []), { file: "qm.toml", at: [table] }];
  return places.find((p) => fieldsAt(p.file, [...p.at, entry]).length > 0) ?? null;
}

export function partsOf(r: Row, m: Mod): Part[] {
  const out: Part[] = [];
  const valuesOf = (id: string | null, kind?: ThingKind): GameThing | null => (kind ? oneOf(m.game[kind], id, r.side) : gameThing(m.game, r.group, id, r.side));
  const add = (t: Omit<Part, "key" | "fields" | "table">, shape: KeyStep[]) => {
    // What the thing is called or stands in for is changed with Rename, not here.
    const own = new Set([...(r.replaces || r.things.length === 0 ? ["reskin", "replaces", "tag", "based_on"] : []), ...(r.id && r.things.length > 0 ? ["id", "tag"] : [])]);
    const fields = without(fieldsAt(t.file, shape), own);
    if (fields.length > 0) out.push({ ...t, key: `${t.file}#${JSON.stringify(shape)}`, table: String([...shape].reverse().find((k) => typeof k === "string" && k !== r.id) ?? ""), fields });
  };
  for (const t of r.things) {
    if (t.by_code || rootOf(t.file) === null) continue;
    const g = gameFor(t, r, valuesOf);
    add({ file: t.file, at: t.key, make: null, game: g?.values ?? {}, from: g && !t.replaces ? g.id : null }, t.key);
  }
  const id = r.things.length === 0 ? r.id : (r.replaces ?? "");
  if (!id) return out;
  const side = r.game?.side ?? null;
  const faction = factionPlace(m.outline, side);
  const has = (kind: ThingKind) => r.things.some((t) => t.kind === kind && t.key.length > 0);
  const make = (file: string, table: KeyStep[], game: GameThing | null) =>
    add({ file, at: null, make: { table, id }, game: game?.values ?? {}, from: null }, [...table, id]);
  if (r.group === "soldier") {
    // Outside a faction of its side the table says which side it is for.
    const mine = (kind: ThingKind, table: string) => {
      const home = homeOf(faction, table, id);
      if (has(kind) || !home) return;
      const at = [...home.at, id];
      const implied = home.file === "faction.toml" && (faction?.length === 0 || home.at.length > 1);
      const there = r.side ? m.outline.things.find((t) => t.kind === kind && t.file === home.file && JSON.stringify(t.key) === JSON.stringify(at)) : undefined;
      const taken = there && ((there.side ?? "both") as Part["taken"]);
      add({ file: home.file, at: null, make: { table: home.at, id, same: r.side && !implied ? { side: r.side } : undefined }, game: valuesOf(id, kind)?.values ?? {}, from: null, taken }, at);
    };
    mine("soldier_numbers", "soldiers");
    if (!has("soldier") && faction) make("faction.toml", [...faction, "units"], valuesOf(id, "soldier"));
    mine("body", "bodies");
    const order = ["soldiers", "units", "bodies"];
    out.sort((a, b) => order.indexOf(a.table) - order.indexOf(b.table));
  } else if (r.group === "vehicle" && !has("vehicle")) {
    if (faction) add({ file: "faction.toml", at: null, make: { list: [...faction, "vehicles"], same: { reskin: id } }, game: r.game?.values ?? {}, from: null }, [...faction, "vehicles", 0]);
    else make("qm.toml", ["vehicles"], r.game);
  } else if (r.things.length === 0) {
    const list = LISTS[r.group];
    const named = NAMED[r.group];
    const place = homeOf(faction, list?.[0] ?? named ?? "", list ? 0 : id);
    if (list && place) {
      add({ file: place.file, at: null, make: { list: place.at, same: { [list[1]]: id } }, game: r.game?.values ?? {}, from: null }, [...place.at, 0]);
    } else if (r.group === "skill" && faction) {
      const [cls, slot] = id.split(":");
      add({ file: "faction.toml", at: null, make: { list: [...faction, "skills"], same: { class: cls, slot: Number(slot) } }, game: r.game?.values ?? {}, from: null }, [...faction, "skills", 0]);
    } else if (named && place) make(place.file, place.at, r.game);
    else if (r.group === "text") {
      const file = "qm.toml";
      const f = { key: id, kind: "string", help: "" } as Field;
      out.push({ key: `${file}#strings`, table: "strings", file, at: ["strings"], make: null, fields: [f], game: { [id]: r.game?.values[""] ?? { value: null, note: null } }, from: null });
    }
  }
  return out;
}

/** The game's thing whose values a table changes or starts from. */
function gameFor(t: EngineThing, r: Row, valuesOf: (id: string | null, kind?: ThingKind) => GameThing | null): GameThing | null {
  if (r.group === "soldier") return valuesOf(t.id, t.kind);
  if (t.kind === "ranks") return valuesOf("", "ranks");
  return valuesOf(t.replaces ?? t.of);
}

/** The kinds of the game's things a row's values come from, to be read before it is shown. */
export function gameKindsOf(group: ThingKind): ThingKind[] {
  if (group === "soldier") return ["soldier_numbers", "soldier", "body"];
  if (group === "text") return ["text", "ranks"];
  const k = GAME_KIND[group];
  return k ? [k] : [];
}

/** A part's place in the text as it is now, and what its entry needs to be the thing's when it is made. */
export async function placeOf(p: Part, values: (key: KeyStep[]) => Promise<Json>): Promise<{ key: KeyStep[]; first: FieldEdit[] }> {
  if (p.at) return { key: p.at, first: [] };
  const m = p.make;
  if (!m) return { key: [], first: [] };
  if ("table" in m) {
    const key = [...m.table, m.id];
    return { key, first: m.same && (await values(key)) === null ? Object.entries(m.same).map(([k, value]) => ({ key: [k], value })) : [] };
  }
  const list = await values(m.list);
  const all = Array.isArray(list) ? list : [];
  const i = all.findIndex((e) => e !== null && typeof e === "object" && !Array.isArray(e) && Object.entries(m.same).every(([k, v]) => e[k] === v));
  if (i >= 0) return { key: [...m.list, i], first: [] };
  return { key: [...m.list, all.length], first: Object.entries(m.same).map(([k, value]) => ({ key: [k], value })) };
}

/** A number the loader takes as a value, added to the game's or times it: one row for all three. */
export interface NumberRow {
  key: string;
  field: Field;
  set: boolean;
  add: boolean;
  scale: boolean;
}

/** The tables whose keys are the same numbers, written in different ways. */
const WAYS = ["stats", "scale", "add"] as const;

/** A part's numbers as rows of their own, and its other keys. */
export function split(fields: Field[]): { numbers: NumberRow[]; rest: Field[] } {
  const inWay = (w: string): Field[] => {
    const f = fields.find((x) => x.key === w);
    if (f?.kind === "object") return f.fields ?? [];
    // A table of names to numbers: a row for each name the schema has.
    return f?.kind === "map" && f.item ? (f.keyOptions ?? []).map((key) => ({ ...(f.item as Field), key, help: f.help })) : [];
  };
  const ways = Object.fromEntries(WAYS.map((w) => [w, inWay(w)]));
  if (ways.stats.length === 0) return { numbers: [], rest: fields };
  const names = [...new Set(WAYS.flatMap((w) => ways[w].map((f) => f.key)))];
  const has = (w: (typeof WAYS)[number], k: string) => ways[w].some((f) => f.key === k);
  return {
    numbers: names.map((key) => ({
      key,
      field: WAYS.flatMap((w) => ways[w]).find((f) => f.key === key) as Field,
      set: has("stats", key),
      add: has("add", key),
      scale: has("scale", key),
    })),
    rest: fields.filter((f) => !(WAYS as readonly string[]).includes(f.key) || inWay(f.key).length === 0),
  };
}

const isPair = (v: Json | undefined): v is [number, number] => Array.isArray(v) && v.length === 2 && v.every((x) => typeof x === "number");

/** Enough decimals for a number worked out from another. */
const tidy = (n: number) => (Math.abs(n) >= 100 ? Math.round(n) : Number(n.toPrecision(3)));

/** A number's row as text: "150", "300 - 400", "x1.2", "+25"; none when it is set to something longer. */
export function numberText(doc: Obj, key: string): string | null {
  for (const w of WAYS) {
    const t = doc[w];
    const v = isObj(t) ? t[key] : undefined;
    if (v === undefined) continue;
    if (w === "stats" && isPair(v)) return `${v[0]} - ${v[1]}`;
    if (typeof v === "object") return null;
    if (w === "scale") return `x${v}`;
    if (w === "add") return Number(v) < 0 ? String(v) : `+${v}`;
    return String(v);
  }
  return "";
}

/** "+10%" and "-10%" change what stands there now: the mod's own value, else the game's. Any other
 * text comes back as it is. */
export function percentOf(text: string, mine: string, game: Json | undefined, f: Field): string {
  const m = /^([+-])\s*(\d*[.,]?\d+)\s*%$/.exec(text.trim());
  if (!m) return text;
  const by = 1 + (Number(m[2].replace(",", ".")) / 100) * (m[1] === "-" ? -1 : 1);
  const times = (v: number) => (f.kind === "integer" || /ammo$/i.test(f.key) ? Math.round(v * by) : tidy(v * by));
  if (mine.startsWith("x")) return `x${tidy(Number(mine.slice(1)) * by)}`;
  const base = mine === "" ? "" : mine.startsWith("+") || mine.startsWith("-") ? (typeof game === "number" ? String(game + Number(mine)) : "") : mine;
  if (base !== "") return base.split(" - ").map((v) => times(Number(v))).join(" - ");
  return typeof game === "number" && f.kind !== "variants" ? String(times(game)) : `x${tidy(by)}`;
}

/** Numbers the loader makes follow another one of the same thing, when only that one is set. */
const FOLLOWS: Partial<Record<string, Record<string, string>>> = { weapons: { ammo: "maxAmmo" }, vehicles: { max_health: "health" } };

/** One step up or down from a number as it is written, from the game's where the mod has none. A
 * number taken off ("-5") stays one put on or off, past zero too. */
export function nudged(text: string, by: 1 | -1 | 10 | -10, game: Json | undefined, adds: boolean): string | null {
  const start = Array.isArray(game) ? game[0] : game;
  const now = text.trim() || (typeof start === "number" ? String(start) : "0");
  const m = /^([x+]?)(-?\d*\.?\d+)$/.exec(now);
  if (!m) return null;
  const n = Number((Number(m[2]) + (m[1] === "x" || m[2].includes(".") ? 0.1 : 1) * by).toFixed(3));
  const way = m[1] === "x" ? "x" : (m[1] === "+" || (adds && m[2].startsWith("-") && text.trim() !== "")) && n >= 0 ? "+" : "";
  return `${way}${n}`;
}

/** What a number is when the mod leaves it alone: the game's, or what comes of the number it
 * follows, with that one's key. */
export function left(p: Part, doc: Obj, key: string): { value: GameValue | undefined; with: string | null } {
  const games = (k: string) => p.game[`stats.${k}`] ?? p.game[k];
  const other = FOLLOWS[p.table]?.[key];
  const text = other ? numberText(doc, other) : "";
  if (!other || !text) return { value: games(key), with: null };
  const m = /^([x+]?)(-?[\d.]+)(?: - ([\d.]+))?$/.exec(text);
  if (!m) return { value: undefined, with: other };
  const base = games(other)?.value as Json | undefined;
  const n = Number(m[2]);
  const by = (v: number) => (m[1] === "x" ? Math.round(v * n) : v + n);
  const value = m[1] === "" ? (m[3] ? [n, Number(m[3])] : n) : typeof base === "number" ? by(base) : isPair(base) ? base.map(by) : null;
  return { value: { value, note: null }, with: other };
}

/** What a text in a number's row writes; null for one it can't read. Where the loader takes no
 * "x1.2" or "+25" for the key, it is worked out from the game's number and written as that. */
export function numberEdits(row: NumberRow, text: string, game?: Json): FieldEdit[] | null {
  const clear = WAYS.map((w) => ({ key: [w, row.key] as KeyStep[], value: null }));
  const s = text.trim().replace(",", ".");
  if (s === "") return clear;
  const pair = /^\[?\s*(\d*\.?\d+)\s*(?:-|to|,)\s*(\d*\.?\d+)\s*\]?$/i.exec(text.trim());
  if (pair && row.field.kind === "variants") return [...clear.filter((c) => c.key[0] !== "stats"), { key: ["stats", row.key], value: [Number(pair[1]), Number(pair[2])] }];
  const m = /^([x*×+-]?)\s*(-?\d*\.?\d+)$/i.exec(s);
  const plain = row.field.kind === "string" || row.field.kind === "enum";
  if (!m) return plain ? [...clear, { key: ["stats", row.key], value: s }] : null;
  const n = Number(m[2]);
  if (!Number.isFinite(n)) return null;
  // Less than none can't be meant for a number that starts at none: it is taken off the game's.
  if (m[1] === "-" && !row.add && !((row.field.min ?? 0) < 0) && typeof game === "number") return [...clear.filter((c) => c.key[0] !== "stats"), { key: ["stats", row.key], value: tidy(Math.max(0, game - n)) }];
  const way = m[1] === "" ? "stats" : m[1] === "+" ? "add" : m[1] === "-" ? (row.add ? "add" : "stats") : "scale";
  if (!{ stats: row.set, add: row.add, scale: row.scale }[way]) {
    const of = (v: number) => tidy(way === "scale" ? v * n : v + n);
    const value = !row.set ? null : typeof game === "number" ? of(game) : isPair(game) && row.field.kind === "variants" ? game.map(of) : null;
    return value === null ? null : [...clear.filter((c) => c.key[0] !== "stats"), { key: ["stats", row.key], value }];
  }
  return [...clear.filter((c) => c.key[0] !== way), { key: [way, row.key], value: m[1] === "-" ? -n : n }];
}

/** A list's texts with commas between; one that has a comma of its own stands in quotes. */
export const listText = (v: string[]): string => v.map((x) => (/[,"]/.test(x) ? JSON.stringify(x) : x)).join(", ");

export function listOf(text: string): string[] {
  const parts = text.match(/\s*"(?:[^"\\]|\\.)*"\s*(?=,|$)|[^,]+/g) ?? [];
  return parts.map((p) => p.trim()).filter(Boolean).map((p) => {
    try {
      return p.startsWith('"') ? String(JSON.parse(p)) : p;
    } catch {
      return p;
    }
  });
}

/** What a text typed for a plain key writes; null for a number it can't read. "x1.2" and "+25" are
 * worked out from the game's number. */
export function fieldEdits(f: Field, path: KeyStep[], text: string, game?: Json): FieldEdit[] | null {
  const s = text.trim();
  if (s === "") return [{ key: path, value: null }];
  if (f.kind === "strings" || f.kind === "kinds") return [{ key: path, value: listOf(s) }];
  if (f.kind === "bool") {
    const said = /^(?:(yes|true|1)|no|false|0)$/i.exec(s);
    return said ? [{ key: path, value: said[1] !== undefined }] : null;
  }
  if (f.kind !== "number" && f.kind !== "integer") return [{ key: path, value: text }];
  const by = typeof game === "number" ? /^([x*×+])\s*(\d*[.,]?\d+)$/i.exec(s) : null;
  const m = by ? Number(by[2].replace(",", ".")) : 0;
  const worked = by && typeof game === "number" ? tidy(by[1] === "+" ? game + m : game * m) : Number(s.replace(",", "."));
  const n = by && f.kind === "integer" ? Math.round(worked) : worked;
  return !Number.isFinite(n) || (f.kind === "integer" && !Number.isInteger(n)) ? null : [{ key: path, value: n }];
}

/** The kinds a plain field holds: one line, no tables. */
const SIMPLE = new Set<Field["kind"]>(["number", "integer", "enum", "bool", "string", "strings", "kinds"]);
export const isSimple = (f: Field): boolean => SIMPLE.has(f.kind);

/** The keys whose value names another thing: what its field offers. */
const NAMES: Record<string, ThingKind> = {
  buff: "buff",
  buffs: "buff",
  explosion: "explosion",
  fires: "ordnance",
  ordnance: "ordnance",
  drops: "ordnance",
  kind: "weapon_kind",
  weapon: "weapon",
  start_weapon: "weapon",
  unlocks: "weapon",
  based_on: "weapon",
  unit: "soldier",
  copy_from: "soldier",
  class: "class",
  vehicle: "vehicle",
  of: "vehicle",
  reskin: "vehicle",
  formation: "formation",
  resource: "resource",
  hold: "launcher",
  condition: "condition",
  map_type: "map_type",
  scene: "scene",
};

export function namedKind(field: Field, table: string): ThingKind | null {
  if (field.key === "based_on" && table === "explosions") return "explosion";
  if (field.key === "reskin" && table !== "vehicles") return table === "weapons" ? "weapon" : null;
  if (field.key === "replaces" && table === "sound_lines") return "sound";
  if (field.key === "kind" && table !== "weapons") return null;
  return NAMES[field.key] ?? null;
}

/** The mod's files a key takes: pictures, sounds or neither, by what its help says. */
export function filesFor(field: Field): RegExp | null {
  if (/image|picture|\.png/i.test(field.help)) return /\.(png|jpe?g|bmp)$/i;
  if (/sound|\.ogg|\.wav/i.test(field.help)) return /\.(ogg|wav|mp3|flac)$/i;
  return null;
}

export function show(v: Json | undefined): string {
  if (v === undefined || v === null) return "";
  if (typeof v === "number") return String(Math.round(v * 1000) / 1000);
  if (Array.isArray(v)) return v.every((x) => typeof x !== "object") ? listText(v.map(String)) : String(v.length);
  return typeof v === "object" ? "" : String(v);
}
