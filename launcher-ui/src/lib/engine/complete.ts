/**
 * What QM Engine's editor offers while typing: the keys a TOML table or `mod.json` takes
 * (from the editor schemas QuarterMaster publishes), and Lua names (the game's own globals and
 * QuarterMaster's Lua API). Pure functions; the CodeMirror glue is in CodeEditor.svelte.
 */
import factionSchema from "../../../../schemas/faction.schema.json";
import modSchema from "../../../../schemas/mod.schema.json";
import qmSchema from "../../../../schemas/qm.schema.json";
import soundsSchema from "../../../../schemas/sounds.schema.json";
import structuresSchema from "../../../../schemas/structures.schema.json";
import type { ApiFunction, EngineSymbol } from "../bindings";

export interface Suggestion {
  label: string;
  /** Shown beside the label: the value's type, or a function's arguments. */
  detail: string;
  /** The longer description, when the schema has one. */
  info: string;
  kind: "property" | "function" | "variable" | "keyword" | "namespace";
}

type Schema = {
  properties?: Record<string, Schema>;
  items?: Schema;
  description?: string;
  type?: string | string[];
  $ref?: string;
  oneOf?: Schema[];
  anyOf?: Schema[];
  allOf?: Schema[];
  enum?: unknown[];
  additionalProperties?: Schema | boolean;
};

/** The table a TOML cursor is in: `["patches", "pattern"]`, or nothing at the top. A quoted name (`["art/hut.png"]`) is one part, dots and all. */
export function tomlPathAt(text: string, offset: number): string[] {
  const before = text.slice(0, offset);
  const lines = before.split("\n");
  // The current line is still being typed; a header is only a whole line above it.
  lines.pop();
  for (let i = lines.length - 1; i >= 0; i--) {
    const m = /^\s*\[\[?\s*((?:"[^"]*"|'[^']*'|[A-Za-z0-9_.\-\s])+?)\s*\]\]?\s*(#.*)?$/.exec(lines[i]);
    if (m) return [...m[1].matchAll(/"([^"]*)"|'([^']*)'|([A-Za-z0-9_-]+)/g)].map((p) => p[1] ?? p[2] ?? p[3]);
  }
  return [];
}

/** `s` and every schema it stands for: what its $ref names, and each of its alternatives. */
function forms(root: Schema, s: Schema | undefined, depth = 0): Schema[] {
  if (!s || depth > 8) return [];
  let named: unknown;
  if (s.$ref?.startsWith("#/")) {
    named = root;
    for (const part of s.$ref.slice(2).split("/")) named = (named as Record<string, unknown> | undefined)?.[part];
  }
  const more = [named as Schema | undefined, ...(s.oneOf ?? []), ...(s.anyOf ?? []), ...(s.allOf ?? [])];
  return [s, ...more.flatMap((x) => forms(root, x, depth + 1))];
}

function typeText(root: Schema, s: Schema | undefined): string {
  const all = forms(root, s).flatMap((f) => (f.enum ? f.enum.map((v) => JSON.stringify(v)) : (f.type ?? [])));
  return [...new Set(all)].join(" | ");
}

/** The keys of the tables `at`, each once. */
function propsOf(root: Schema, at: Schema[]): Suggestion[] {
  const seen = new Map<string, Suggestion>();
  for (const [label, s] of at.flatMap((f) => Object.entries(f.properties ?? {}))) {
    if (seen.has(label)) continue;
    const info = forms(root, s).find((f) => f.description)?.description ?? "";
    seen.set(label, { label, detail: typeText(root, s), info, kind: "property" });
  }
  return [...seen.values()];
}

/** The keys of the table at `path` in `root`: each part is a property, or a name of the mod's own
 * in a table of named entries (`[abilities.fire_by_rank]`); a list's entries are its items. */
function keysAt(root: Schema, path: string[]): Suggestion[] {
  let at = forms(root, root);
  for (const part of path) {
    at = at
      .flatMap((s) => forms(root, s.properties?.[part] ?? (typeof s.additionalProperties === "object" ? s.additionalProperties : undefined)))
      .flatMap((s) => (s.items ? forms(root, s.items) : [s]));
  }
  return propsOf(root, at);
}

const pathOf = (table: string | string[]): string[] => (typeof table === "string" ? table.split(".").filter(Boolean) : table);

/** The keys of the TOML table at `table` in a patch file (`qm.toml`, `qm/*.toml`). */
export function patchFileKeys(table: string | string[]): Suggestion[] {
  // `[[patches]]` alone takes the type tables; `[patches.pattern]` takes that type's keys.
  return keysAt(qmSchema as unknown as Schema, pathOf(table));
}

/** The keys of the TOML table at `table` in `faction.toml`. */
export function factionKeys(table: string | string[]): Suggestion[] {
  return keysAt(factionSchema as unknown as Schema, pathOf(table));
}

/** The keys of the TOML table at `table` in `structures.toml`: a profile (`[church]`) or its
 * zones (`[[church.zones]]`). Top-level keys are the images, so there is nothing to offer. */
export function structureKeys(table: string | string[]): Suggestion[] {
  const parts = pathOf(table);
  return parts.length === 0 ? [] : keysAt(structuresSchema as unknown as Schema, parts);
}

/** The keys of the TOML table at `table` in `sounds.toml`: `sound_lines` at the top, a line's
 * keys in `[sound_lines.<id>]`. The ids are the mod's own, so there is nothing to offer in
 * `[sound_lines]` itself. */
export function soundKeys(table: string | string[]): Suggestion[] {
  return keysAt(soundsSchema as unknown as Schema, pathOf(table));
}

/** The keys a top-level `mod.json` object takes. */
export function manifestKeys(): Suggestion[] {
  return keysAt(modSchema as unknown as Schema, []);
}

const LUA_KEYWORDS = [
  "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in",
  "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/** What QuarterMaster has in tables, not functions, and the two whose functions few mods call. */
const QM_API: { label: string; info: string }[] = [
  { label: "QM.settings", info: "Each mod's options by mod id: QM.settings.<mod_id>.<option_id>." },
  { label: "QM.Menu", info: "Operations cards, mod pages, and options built at run time." },
  { label: "QM.Input", info: "Keybind actions: register, read and rebind." },
  { label: "modSettings", info: "Every mod's options in one table; a checkbox is 1 or 0." },
];

/** Lua names starting with `prefix`: QuarterMaster's functions, the game's globals and keywords.
 * Before a table of QuarterMaster's is typed whole, only the tables are offered. */
export function luaNames(symbols: EngineSymbol[], api: ApiFunction[], prefix: string): Suggestion[] {
  const p = prefix.toLowerCase();
  const out: Suggestion[] = [];
  const add = (s: Suggestion) => s.label.toLowerCase().startsWith(p) && out.push(s);
  for (const a of QM_API) add({ label: a.label, detail: "QuarterMaster", info: a.info, kind: "namespace" });
  if (p.split(".").length > 2) {
    for (const f of api) add({ label: f.name, detail: f.args, info: f.about, kind: "function" });
  } else {
    const tables = new Map<string, string[]>();
    for (const f of api) {
      const table = f.name.slice(0, f.name.lastIndexOf("."));
      tables.set(table, [...(tables.get(table) ?? []), f.name.slice(table.length + 1)]);
    }
    for (const [label, names] of tables) add({ label, detail: "QuarterMaster", info: names.join(", "), kind: "namespace" });
  }
  for (const s of symbols) {
    if (!s.name.toLowerCase().startsWith(p)) continue;
    out.push({
      label: s.name,
      detail: s.kind === "function" ? s.signature.replace(/^function/, "") : "table",
      info: `The game's own, in ${s.file} line ${s.line}.`,
      kind: s.kind === "function" ? "function" : "variable",
    });
    if (out.length > 200) break;
  }
  for (const k of LUA_KEYWORDS) if (k.startsWith(p)) out.push({ label: k, detail: "", info: "", kind: "keyword" });
  return out;
}

/** Which key list a TOML file uses. */
export function tomlKeysFor(path: string, text: string, offset: number): Suggestion[] {
  const lower = path.toLowerCase();
  const table = tomlPathAt(text, offset);
  if (lower === "qm.toml" || lower === "quartermaster.toml" || (lower.startsWith("qm/") && lower.endsWith(".toml"))) {
    return patchFileKeys(table);
  }
  if (lower === "faction.toml") return factionKeys(table);
  if (lower === "structures.toml") return structureKeys(table);
  if (lower === "sounds.toml") return soundKeys(table);
  return [];
}
