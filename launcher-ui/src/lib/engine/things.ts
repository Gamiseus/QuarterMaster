/** The Outline's rows: what the reader finds in a mod's files put together by what it is, with
 * the game's own things of the same kind. Pure functions over the reader's answers. */
import type { EngineDiagnostic, EngineOutline, EngineThing, GameThing, GameThings, SpriteRef, ThingKind } from "../bindings";
import type { Tool } from "../stores/engine.svelte";

/** The Outline's groups in their order: what stands under one name, by its first kind. */
export const GROUPS: ThingKind[][] = [
  ["mod", "faction"],
  ["soldier", "soldier_numbers", "body"],
  ["weapon"],
  ["weapon_kind"],
  ["launcher"],
  ["vehicle", "vehicle_variant"],
  ["ordnance"],
  ["explosion"],
  ["class"],
  ["skill"],
  ["ability"],
  ["perk"],
  ["buff"],
  ["resource"],
  ["pool"],
  ["standard_issue", "weapon_swap"],
  ["condition"],
  ["wave"],
  ["civilians"],
  ["formation"],
  ["map_type"],
  ["structure", "map_objects"],
  ["spawn_zone", "zone"],
  ["campaign"],
  ["game_mode"],
  ["scene"],
  ["hud"],
  ["sprite"],
  ["particle", "decal", "ribbon"],
  ["sound"],
  ["text", "names", "voices", "ranks", "intro", "font"],
  ["patch", "override", "asset_choice"],
  ["option"],
  ["code"],
];

const GROUP_OF = new Map<ThingKind, ThingKind>(GROUPS.flatMap((g) => g.map((k) => [k, g[0]] as const)));
export const groupOf = (k: ThingKind): ThingKind => GROUP_OF.get(k) ?? k;

/** The groups the game has a list for, and the kind that list is of. */
export const GAME_KIND: Partial<Record<ThingKind, ThingKind>> = {
  soldier: "soldier_numbers",
  weapon: "weapon",
  launcher: "launcher",
  vehicle: "vehicle",
  ordnance: "ordnance",
  explosion: "explosion",
  class: "class",
  skill: "skill",
  ability: "ability",
  perk: "perk",
  buff: "buff",
  pool: "pool",
  condition: "condition",
  structure: "map_objects",
  game_mode: "game_mode",
  sound: "sound",
  text: "text",
};

export interface Row {
  /** Unlike any other row's. */
  key: string;
  group: ThingKind;
  id: string;
  label: string;
  /** The mod's tables, files and calls that make it up; none for one the mod leaves alone. */
  things: EngineThing[];
  game: GameThing | null;
  /** The game's thing it changes. */
  replaces: string | null;
  /** The side it is of, where the game has one of that name on each side; null: both of them. */
  side?: string | null;
}

/** Both sides have plain soldiers, under one name. The only name the game's lists have twice. */
const onBothSides = (group: ThingKind, id: string): boolean => group === "soldier" && id === "base";
/** What such a row is kept under. */
const sided = (group: ThingKind, id: string, side: string | null | undefined): string => `${group}:${id}${side && onBothSides(group, id) ? `@${side}` : ""}`;
/** Its key when it is of neither side. */
export const unsided = (key: string): string => key.replace(/@\w+$/, "");

/** An id as words: "half_track" and "halfTrack" both read "Half track". */
export function words(id: string): string {
  const s = id
    .replace(/^.*:(?=\D)/, "")
    .replace(/_/g, " ")
    .replace(/([a-z])([A-Z])/g, "$1 $2")
    .trim();
  if (/^([a-z]{1,2}|smg)$/.test(s)) return s.toUpperCase();
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : id;
}

/** A file that is a thing by itself, not a table or a call in one. */
export const isWhole = (t: EngineThing): boolean => t.key.length === 0 && !t.by_code;

const place = (t: EngineThing) => `${t.file}#${JSON.stringify(t.key)}`;

/** The mod's rows, by group. `game` gives the names and values of the game's things read so far,
 * `of` puts a side after a name. */
export function rowsOf(o: EngineOutline, game: Partial<Record<ThingKind, GameThings>>, label: (t: EngineThing) => string, of: OfSide): Map<ThingKind, Row[]> {
  const out = new Map<ThingKind, Row[]>();
  const seen = new Map<string, Row>();
  for (const t of o.things) {
    const group = groupOf(t.kind);
    const own = t.id === "" || group === "mod" || group === "patch" || group === "option" || group === "text";
    // mod.json and [manifest] are one mod.
    let key = t.kind === "mod" ? `${group}:` : own ? `${group}:${place(t)}` : sided(group, t.id, t.side);
    let old = seen.get(key);
    // Two files of one name in two folders are two things, unless both stand in for one of the game's.
    if (old && isWhole(t) && !t.replaces && old.things.some(isWhole)) {
      key = `${group}:${place(t)}`;
      old = undefined;
    }
    if (old) {
      old.things.push(t);
      old.replaces ??= t.replaces;
      if (t.name && old.things.every((x) => x === t || !x.name)) old.label = t.name;
      continue;
    }
    const side = onBothSides(group, t.id) ? t.side : undefined;
    const theirs = gameThing(game, group, t.replaces ?? t.id, side);
    const name = t.name || (t.id ? (short(theirs?.name) ?? (t.key.length ? words(t.id) : t.id)) : label(t));
    const row: Row = { key, group, id: t.id, label: side ? of(name, side) : name, things: [t], game: theirs, replaces: t.replaces, side };
    seen.set(key, row);
    const list = out.get(group);
    if (list) list.push(row);
    else out.set(group, [row]);
  }
  // Two of one name (a copy, most often) are told apart by their ids.
  for (const list of out.values()) {
    const many = new Map<string, number>();
    for (const r of list) many.set(r.label, (many.get(r.label) ?? 0) + 1);
    for (const r of list) if ((many.get(r.label) ?? 0) > 1 && r.id && r.id !== r.label && !isWhole(r.things[0])) r.label = `${r.label} (${r.id})`;
  }
  return out;
}

/** A name with its side: "Base (Axis)". */
type OfSide = (name: string, side: string) => string;

export function gameThing(game: Partial<Record<ThingKind, GameThings>>, group: ThingKind, id: string | null, side?: string | null): GameThing | null {
  const kind = GAME_KIND[group];
  return kind && id ? oneOf(game[kind], id, side) : null;
}

/** One of the game's list by its id: of a name on both sides the side's own, and with no side what
 * the two have alike. */
export function oneOf(list: GameThings | undefined, id: string | null, side?: string | null): GameThing | null {
  const [a, b] = list?.things.filter((g) => g.id === id) ?? [];
  if (!a || !b) return a ?? null;
  if (side) return a.side === side ? a : b;
  const same = Object.entries(a.values).filter(([k, v]) => JSON.stringify(v) === JSON.stringify(b.values[k]));
  return { ...a, side: null, values: Object.fromEntries(same) };
}

/** Some of the game's names go on with what the thing does: "Sherman: Call a Sherman to ...". */
const short = (name: string | null | undefined): string | undefined => (name && name.length > 40 ? name.split(": ")[0] : (name ?? undefined));

/** The game's things of a group the mod does not touch. */
export function gameRows(group: ThingKind, game: Partial<Record<ThingKind, GameThings>>, mine: Row[], of: OfSide): Row[] {
  const kind = GAME_KIND[group];
  if (!kind) return [];
  const taken = new Set(mine.flatMap((r) => [r.id, r.replaces ?? ""].map((id) => sided(group, id, r.side))));
  return (game[kind]?.things ?? [])
    .map((g): Row => {
      const side = onBothSides(group, g.id) ? g.side : undefined;
      const name = short(g.name) || words(g.id);
      return { key: sided(group, g.id, side), group, id: g.id, label: side ? of(name, side) : name, things: [], game: g, replaces: null, side };
    })
    .filter((r) => !taken.has(r.key) && !taken.has(unsided(r.key)));
}

/** The tool that shows a row, when one does. */
export function toolOf(r: Row): Tool | null {
  const t = r.things[0];
  if (r.group === "patch") return t?.patch ? "studio" : null;
  if (r.group === "vehicle") return "vehicles";
  if (r.group === "structure") return "structures";
  if (r.group === "hud") return "hud";
  if (r.group === "map_type") return t && !t.by_code ? "maps" : null;
  if (r.group === "sprite" || r.group === "soldier") return pictureOf(r) ? "sprites" : null;
  return null;
}

/** A row's first picture in the mod: the one a soldier stands with, else any. */
export function pictureOf(r: Row): string | null {
  const own = r.things.flatMap((t) => (/\.(png|jpe?g|bmp)$/i.test(t.file) ? [t.file] : t.files.filter((f) => /\.(png|jpe?g|bmp)$/i.test(f))));
  return own.find((f) => /(^|[/_])(idle|stand|side|body)[^/]*$/i.test(f)) ?? own[0] ?? null;
}

/** A row's picture to know it by: its own in the mod, else the game's of what it is or starts
 * from. `game` finds one of the game's by name. */
export function portraitOf(r: Row, folder: string | null, game: (name: string) => SpriteRef | undefined): SpriteRef | null {
  const own = pictureOf(r);
  // A vehicle's pictures in a mod are often parts of it: the game's body says more than a hatch.
  const part = r.group === "vehicle" && own !== null && !/body/i.test(own);
  if (own && folder && !part) return { source: "workspace", owner: folder, path: own };
  const from = [r.replaces, r.id, ...r.things.map((t) => t.of)].filter((x): x is string => !!x);
  for (const id of from)
    for (const name of { weapon: [`side_${id}`, `top_${id}`], vehicle: [`${id}Body`], soldier: [`${r.side && id === r.id ? r.side : id}_idle`, id], structure: [id], sprite: [id] }[r.group as string] ?? []) {
      const found = game(name);
      if (found) return found;
    }
  return own && folder ? { source: "workspace", owner: folder, path: own } : null;
}

/** Where a row's lines are. */
export function linesOf(r: Row): { file: string; line: number } | null {
  const t = r.things.find((x) => x.line > 0);
  return t ? { file: t.file, line: t.line } : null;
}

/** The worst problem on a row's own lines. */
export function troubleOf(r: Row, problems: EngineDiagnostic[]): "error" | "warning" | null {
  let worst: "error" | "warning" | null = null;
  for (const p of problems) {
    if (p.severity === "info" || p.path === null) continue;
    const here = r.things.some((t) => t.file === p.path && (t.line === 0 || (p.line !== null && p.line >= t.line && p.line <= t.end_line)));
    if (!here) continue;
    if (p.severity === "error") return "error";
    worst = "warning";
  }
  return worst;
}

/** Whether a row has a table of its own that can be written, copied and taken out. */
export const isTable = (r: Row): boolean => r.things.length > 0 && r.things.every((t) => t.key.length > 0 && t.file.endsWith(".toml"));
/** Whether it is a file and nothing more. */
export const isFile = (r: Row): boolean => r.things.length === 1 && r.things[0].key.length === 0 && !r.things[0].by_code;

/** The rows that name this one. */
export function usersOf(r: Row, all: Iterable<Row>): Row[] {
  if (!r.id) return [];
  const kinds = new Set(r.things.map((t) => t.kind));
  return [...all].filter((x) => x !== r && x.things.some((t) => !(r.side && t.side && t.side !== r.side) && t.uses.some((u) => u.id === r.id && kinds.has(u.kind))));
}
