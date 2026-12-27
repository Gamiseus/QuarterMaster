import type { EngineOutline, EngineText, EngineThing, FieldChange, GameThings, KeyStep, ThingKind } from "../../bindings";
import { fail, type Handlers } from "../state";
import { mockWorkspace } from "./engine";

// A stand-in for the backend's reader: tables with plain `key = value` lines, which is what the
// mock's mods hold. Lists of tables count from 0.

interface Block {
  key: KeyStep[];
  from: number;
  to: number;
  values: Record<string, unknown>;
}

function blocks(text: string): Block[] {
  const out: Block[] = [{ key: [], from: 1, to: 0, values: {} }];
  const seen = new Map<string, number>();
  text.split("\n").forEach((line, i) => {
    const h = /^\[(\[?)([\w.]+)\]\]?/.exec(line);
    const at = out[out.length - 1];
    if (h) {
      const parts = h[2].split(".");
      let key: KeyStep[] = parts;
      if (h[1]) {
        const n = (seen.get(h[2]) ?? -1) + 1;
        seen.set(h[2], n);
        key = [...parts, n];
      } else if (seen.has(parts[0])) key = [parts[0], seen.get(parts[0]) ?? 0, ...parts.slice(1)];
      out.push({ key, from: i + 1, to: i + 1, values: {} });
      return;
    }
    const kv = /^(\w+) = (.+)$/.exec(line);
    if (kv) {
      try {
        at.values[kv[1]] = JSON.parse(kv[2]);
      } catch {
        at.values[kv[1]] = kv[2];
      }
    }
    if (line.trim()) at.to = i + 1;
  });
  return out;
}

const KINDS: Record<string, ThingKind> = { map_types: "map_type", vehicles: "vehicle", soldiers: "soldier_numbers", units: "soldier", conditions: "condition", options: "option" };

function thing(kind: ThingKind, id: string, file: string, b: Block, more: Partial<EngineThing> = {}): EngineThing {
  return { kind, id, name: (b.values.name as string) ?? null, file, key: b.key, line: b.from, end_line: b.to, replaces: null, of: null, side: null, count: null, patch: null, by_code: false, uses: [], files: [], ...more };
}

function outline(folder: string, unsaved: EngineText[]): EngineOutline {
  const files = mockWorkspace().get(folder) ?? fail("not_found", folder);
  const things: EngineThing[] = [];
  for (const [file, disk] of files) {
    if (disk === null) continue;
    const text = unsaved.find((u) => u.path === file)?.text ?? disk;
    const whole: Block = { key: [], from: 1, to: text.split("\n").length, values: {} };
    if (file === "mod.json") things.push(thing("mod", "", file, whole, { name: (JSON.parse(text) as { name?: string }).name ?? null }));
    else if (file.endsWith(".lua")) things.push(thing("code", file, file, whole));
    else if (/\.(png|jpg)$/.test(file)) things.push(thing("sprite", file.replace(/^.*\/|\.\w+$/g, ""), file, { ...whole, from: 0, to: 0 }));
    else if (file.endsWith(".toml")) {
      let n = 0;
      if (file === "faction.toml") things.push(thing("faction", "", file, blocks(text)[0], { replaces: "allied" }));
      for (const b of blocks(text)) {
        const [a, id] = b.key;
        if (b.key.length === 3 && a === "patches") {
          things.push(thing("patch", String(b.values.id ?? ""), file, { ...b, key: ["patches", id] }, { of: (b.values.target as string) ?? null, patch: { file, form: "long", kind: b.key[2] as "pattern", index: n++ } }));
        } else if (b.key.length === 2 && typeof a === "string" && KINDS[a]) {
          const game = a !== "map_types" && a !== "options";
          things.push(thing(KINDS[a], String(a === "options" ? (b.values.id ?? "") : id), file, b, { replaces: game ? String(id) : null }));
        }
      }
    }
  }
  return { things, code: [], unread: [] };
}

const v = (value: unknown) => ({ value: value as never, note: null });
const UNITS = ["base", "ss", "fj", "volks", "jager"];
const GAME: Partial<Record<ThingKind, GameThings["things"]>> = {
  soldier: UNITS.map((id) => ({ id, name: null, about: null, side: "axis", values: {} })),
  soldier_numbers: UNITS.map((id, i) => ({
    id,
    name: null,
    about: null,
    side: "axis",
    values: { "stats.health": v(100 + i * 10), "stats.speed": v(1.2), "stats.morale": v(60 + i * 5), weapon: v("k98") },
  })),
  vehicle: [
    { id: "sherman", name: "M4 Sherman", about: null, side: "allied", values: { "stats.health": { value: [300, 400], note: "rolled" }, "stats.speed": v(0.6) } },
    { id: "tiger", name: "Tiger I", about: null, side: "axis", values: { "stats.health": { value: [500, 700], note: "rolled" }, "stats.speed": v(0.35) } },
  ],
};

export const handlers: Handlers = {
  engine_plugins: () => [],
  painters: () => ({ picture: { found: [], picked: null, unasked: true }, drawing: { found: [], picked: null, unasked: true } }),
  engine_outline: (args) => outline(String(args.folder), args.unsaved as EngineText[]),
  engine_game_things: (args): GameThings => ({ things: GAME[args.kind as ThingKind] ?? [], game_read: true }),
  engine_field_values: (args) => {
    const key = JSON.stringify(args.key);
    const all = blocks(String(args.text));
    const b = all.find((x) => JSON.stringify(x.key) === key);
    if (!b) return null;
    const out: Record<string, unknown> = { ...b.values };
    for (const x of all) if (x.key.length === b.key.length + 1 && JSON.stringify(x.key.slice(0, -1)) === key) out[String(x.key.at(-1))] = x.values;
    return out;
  },
  engine_field_edits: (args) => {
    let text = String(args.text);
    for (const { thing: thingKey, e } of (args.changes as FieldChange[]).flatMap((c) => c.edits.map((e) => ({ thing: c.thing, e })))) {
      const table = [...thingKey, ...e.key.slice(0, -1)];
      const name = String(e.key.at(-1) ?? "");
      const lines = text.split("\n");
      const b = blocks(text).find((x) => JSON.stringify(x.key) === JSON.stringify(table));
      const line = b ? lines.findIndex((l, i) => i >= b.from - 1 && i < b.to && l.startsWith(`${name} = `)) : -1;
      const next = `${name} = ${JSON.stringify(e.value)}`;
      if (line >= 0) lines.splice(line, 1, ...(e.value === null ? [] : [next]));
      else if (e.value !== null && b) lines.splice(Math.max(b.to, b.from), 0, next);
      else if (e.value !== null) lines.push(`[${table.filter((k) => typeof k === "string").join(".")}]`, next, "");
      text = lines.join("\n");
    }
    return text;
  },
  engine_rename_thing: () => ({ texts: [], code: [] }),
  engine_rename_path: () => [],
  engine_add_features: () => true,
};
