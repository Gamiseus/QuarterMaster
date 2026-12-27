/** What the New dialog can make, and how: as a table in a file, from an example, or in Lua. */
import type { KeyStep, ThingKind } from "../bindings";
import { fieldsAt, homeOf } from "./inspect";
import type { Field, Obj } from "./mapedit";

interface Table {
  /** The table it goes in; a list takes its id as a key, others are named by it. */
  table: string;
  list?: boolean;
  /** That key, when it isn't `id`. */
  id?: string;
  /** Only a faction's file takes it. */
  faction?: boolean;
  file?: string;
  /** The keys asked for beside the id. */
  ask?: string[];
  /** Those of them it can't do without, beside what the schema requires. */
  need?: string[];
  /** What it needs besides, so it does something and passes the check. */
  seed?: Obj;
  /** Nothing names it: no id is asked. */
  nameless?: boolean;
}

const TABLES: Partial<Record<ThingKind, Table>> = {
  weapon: { table: "weapons", list: true, id: "tag", ask: ["name", "based_on"], need: ["based_on"], seed: { based_on: "m1" } },
  weapon_kind: { table: "weapon_kinds", ask: ["counts_as", "ammo"], seed: { counts_as: "rifle" } },
  launcher: { table: "launchers", faction: true, ask: ["image"], need: ["image"] },
  vehicle: { table: "vehicle_variants", list: true, ask: ["of", "name"], need: ["of", "name"], seed: { weight: 1 } },
  ordnance: { table: "ordnance", list: true, ask: ["kind", "name", "explosion"], seed: { kind: "thrown" } },
  explosion: { table: "explosions", list: true, ask: ["based_on"], seed: { based_on: "frag" } },
  ability: { table: "abilities", ask: ["name", "text", "ordnance"] },
  perk: { table: "perks", ask: ["name", "text", "icon", "buff"] },
  buff: { table: "buffs", ask: ["name", "like", "time"] },
  resource: { table: "resources", ask: ["label", "max"], seed: { max: 100 } },
  pool: { table: "pools", ask: ["add"] },
  condition: { table: "conditions", ask: ["title", "text", "icon"] },
  wave: { table: "waves", list: true, nameless: true, seed: { units: [{ unit: "base", count: [2, 4] }] } },
  formation: { table: "formations", ask: ["shape", "spacing"], seed: { shape: "wedge", spacing: 45 } },
  map_type: { table: "map_types", ask: ["name", "length"], seed: { length: 6000 } },
  spawn_zone: { table: "spawn_zones", list: true, ask: ["side", "every"], seed: { side: "axis", units: [{ unit: "base", count: 2 }] } },
  game_mode: { table: "game_modes", list: true, ask: ["name", "text", "length"] },
  scene: { table: "scenes", ask: ["title", "floor"] },
  sound: { table: "sound_lines", ask: ["replaces", "files"], need: ["files"] },
  text: { table: "strings", ask: ["to"], need: ["to"] },
  option: { table: "options", list: true, file: "config.toml", ask: ["label", "type", "description"], seed: { type: "checkbox", default: false } },
};

/** The examples (mod templates) of each kind; the first is the one to start from. */
export const EXAMPLES: Partial<Record<ThingKind, string[]>> = {
  soldier: ["faction-art", "faction-classes", "wounds"],
  weapon: ["weapon-behaviour", "faction-weapons", "faction-era-weapons"],
  weapon_kind: ["weapon-behaviour", "faction-weapon-kinds"],
  launcher: ["faction-weapon-kinds"],
  vehicle: ["vehicle-turrets", "vehicle-overlays", "vehicle-guns", "events", "faction-art"],
  ordnance: ["ordnance-tables", "drones", "aircraft", "custom-grenade", "fire-support", "faction-grenades", "faction-fire-support"],
  explosion: ["ordnance-tables", "custom-grenade", "faction-grenades"],
  class: ["faction-classes"],
  skill: ["class-skills", "faction-classes"],
  ability: ["ordnance-tables", "fire-support", "resources"],
  perk: ["class-skills", "faction-classes"],
  buff: ["class-skills", "object-auras", "resources"],
  resource: ["resources", "battle-screen"],
  pool: ["faction-weapons"],
  condition: ["objectives", "ordnance-tables", "placed-objects", "events"],
  wave: ["waves", "game-modes"],
  civilians: ["civilians"],
  formation: ["ai-hook"],
  map_type: ["map-types", "map-groups", "map-prefabs", "zones"],
  structure: ["structures", "placed-objects", "object-auras"],
  spawn_zone: ["zones"],
  campaign: ["campaign-maps"],
  game_mode: ["own-game-mode", "game-modes"],
  scene: ["scenes"],
  hud: ["battle-screen"],
  sprite: ["replace-images", "placed-objects"],
  particle: ["draw-layers"],
  sound: ["sound-lines", "replace-sounds"],
  text: ["replace-text", "faction-names-text"],
  patch: ["first-patch", "pattern-patches", "regex-patch", "other-mods"],
  option: ["options", "keybind", "mod-operations", "menu-pages", "debug-page"],
  code: ["module", "code-recipes", "events", "ai-hook", "mod-save", "draw-layers"],
};

export interface Route {
  file: string;
  /** Where it goes. */
  at: (id: string, count: number) => KeyStep[];
  list: KeyStep[] | null;
  /** The list's key that takes the id; none when nothing names it. */
  idKey: string | null;
  asksId: boolean;
  fields: Field[];
  need: string[];
  seed: Obj;
}

/** How a new one is written as data; none where only Lua or an example can make it. */
export function routeOf(kind: ThingKind, faction: KeyStep[] | null): Route | null {
  const w = TABLES[kind];
  if (!w || (w.faction && !faction)) return null;
  const home = w.file ? null : homeOf(faction, w.table, w.list ? 0 : "x");
  const file = w.file ?? home?.file ?? "qm.toml";
  const base: KeyStep[] = home?.at ?? [w.table];
  const shape = fieldsAt(file, [...base, w.list ? 0 : "x"]);
  return {
    file,
    at: (id, count) => [...base, w.list ? count : id],
    list: w.list ? base : null,
    idKey: w.list && !w.nameless ? (w.id ?? "id") : null,
    asksId: !w.nameless,
    fields: (w.ask ?? []).flatMap((k) => shape.find((f) => f.key === k) ?? []),
    need: w.need ?? [],
    seed: w.seed ?? {},
  };
}

/** A first piece of Lua for each kind, by the calls the wiki gives. `ID` and `MOD` are filled in. */
const LUA: Partial<Record<ThingKind, string>> = {
  vehicle: `-- Every Tiger comes with this much health, rolled for each one.
QM.Vehicles.set("tiger", { stats = { health = { 400, 500 } } })

QM.Events.on("vehicle_spawned", function(vehicle)
end, "MOD")
`,
  condition: `QM.Conditions.define("MOD:ID", { title = "ID", text = "",
  on_start = function()
  end })

QM.Events.on("condition_start", function(id)
  if id == "MOD:ID" then
  end
end, "MOD")
`,
  buff: `QM.Buffs.define("MOD:ID", { name = "ID", time = 20, damage_resist = 10 })
`,
  perk: `QM.Perks.define("MOD:ID", { name = "ID", text = "" })

QM.Events.on("perk_gained", function(soldier, id)
  if id == "MOD:ID" then
  end
end, "MOD")
`,
  ability: `QM.Abilities.define("MOD:ID", { name = "ID", cooldown = 300,
  use = function(slot, rarity)
    return true -- false: not used, no cooldown
  end })
`,
  explosion: `QM.Explosions.register({ id = "MOD:ID", based_on = "rifle_grenade", fragRadius = 140 })
`,
  map_type: `QM.Maps.define("MOD:ID", { length = 8000 })

QM.Events.on("map_type_built", function(id, seed)
end, "MOD")
`,
  formation: `QM.Formations.define("ID", { shape = "wedge", spacing = 45 })
`,
};

const ANY = `QM.Events.on("battle_start", function()
end, "MOD")

QM.Events.on("battle_end", function()
end, "MOD")
`;

export const starterFor = (kind: ThingKind, id: string, mod: string): string => (LUA[kind] ?? ANY).replaceAll("MOD", mod).replaceAll("ID", id);

/** The two patches that load a Lua file of the mod. */
export function loaderFor(file: string, name: string, mod: string): Obj[] {
  const module = `includes/${mod}_${name}`;
  return [
    { module: { id: `${mod}:${name}_module`, source: file, name: module, before: "main.lua" } },
    { pattern: { id: `${mod}:${name}_require`, target: "main.lua", pattern: 'require "includes/directives"', position: "after", payload: `require "${module}"` } },
  ];
}

/** An id from what was typed: lower case, words joined by _. */
export const idFrom = (text: string): string =>
  text
    .normalize("NFD")
    .replace(/\p{M}+/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");
