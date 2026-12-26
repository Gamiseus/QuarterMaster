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
import type { EngineSymbol } from "../bindings";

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

/** QuarterMaster's Lua API, as the modding wiki documents it. */
const QM_API: { label: string; info: string }[] = [
  { label: "QM.settings", info: "Each mod's options by mod id: QM.settings.<mod_id>.<option_id>." },
  { label: "QM.Menu", info: "Operations cards, mod pages, and options built at run time." },
  { label: "QM.Page", info: "QuarterMaster's page in the game's menus: open it on a tab." },
  { label: "QM.UI", info: "The game's menu pages, shared by mods: QM.UI.replace(mod, page, function(below, ...) end, { press, release, wheel, key }), over(mod, page | \"*\", draw), part(mod, name, draw), draw_part(name, ...), theme(mod, { colors, panel, button, link, frame, tip, dress, pages }), screen(), drawn_by(page). Helpers: frame, panel, button, link, text, paragraph, row, bar, picture, tip, ask, behind, hit. Needs ui in qm_features." },
  { label: "QM.Input", info: "Keybind actions: register, read and rebind." },
  { label: "QM.Sprites", info: "The size an image is shown at." },
  { label: "QM.Sounds", info: "Sound lines (qm.toml, sounds.toml and a faction's [sound_lines] and [voices]): QM.Sounds.line(id, { files = { { path, weight } }, replaces = { \"contact\", \"rainSound\" }, except = { \"contact3\" } }), replace(name, id) (another game sound plays line id), play(line id or game sound, volume) (returns the copy playing), find(name) ({ set, count, slot }), catalogue() (the game's sounds as loaded), lines (by id). A mod's lines are \"<mod id>:<key>\"." },
  { label: "QM.Obstacles", info: "Boxes and circles the game's infantry steering walks round (empty until a mod or map adds to it): QM.Obstacles.add({ x, y, r } | { x, y, w, h } | { box = { x0, y0, x1, y1 }, margin, side, tag }, owner), remove(entry), move(entry, x, y), changed(), clear(owner), list(tag), at(x, y), crossing(x1, y1, x2, y2, soldier), ignore(soldier, true | owner | false), configure({ lookahead (pixels or { share, min, max }), chain, player_soldiers }), config(). Needs obstacles in qm_features." },
  { label: "QM.AI", info: "Orders for soldiers and vehicles: QM.AI.move(who, x, y, force), hold(who, seconds), target(who, enemy), state(soldier, pose, seconds), clear(who), on({ side, unit, class }, fn, rate), vehicle({ side, tag }, fn, rate). Needs ai_hook. One after another: plan(who, { { move = { x, y } }, { hold = s }, { event = name } }, opts), patrol(who | list, { { x, y } }, opts), follow(who, leader), noise(x, y, side, reach), mood(who), stop(who); opts { loop, pause, contact, calm, hear, retreat, morale, sight, track }. sight(who | { side, unit, class }, { angle, near, alert, hear } | false), sees(who, target), sight_of(who), tracks({ side, unit, class }, { every, life, image, size } | false), tracks_at(x, y, reach, side). Needs ai_orders." },
  { label: "QM.Damage", info: "Every wound before it lands: QM.Damage.on(function(soldier, amount, source) return amount end, owner), off(owner), deal(soldier, amount, source), kill(soldier, source) (true when he dies of it). source { kind, by, weapon, explosion, lethal, buff }. Needs damage_hook in qm_features. on_vehicle(function(vehicle, amount, source) return amount end, owner) does the same for vehicles (false refuses the hit; source also has side, x, y, direct, crew) and needs vehicle_hits; deal and kill take vehicles too." },
  { label: "QM.Fire", info: "Fires on the map and flame: QM.Fire.start(x, y, { size, time = seconds | \"lasting\", spreads }), out(x, y, radius), light(soldier, by), spray({ x, y, rotation, faction, by }, { range, cone, width, chance, friendly, flash }), flash(x, y, rotation, seconds). The map object is \"fire\". Needs fire in qm_features." },
  { label: "QM.Formations", info: "Soldiers in a pattern they keep: QM.Formations.form(men, name, { x, y, facing, spacing, now, contact, fire }), places(name, who, x, y, facing), of(soldier), leave(soldier), player(name | nil), define(name, { slots | shape, roles, spacing, overflow, obstruction }). Needs formations and ai_orders in qm_features." },
  { label: "QM.Bodies", info: "A soldier's size in play: QM.Bodies.set(soldier | { side, unit, class }, { hit_chance, cover_scale, radius, click, ring, obstruction }), get(soldier), clear(soldier | filter), shape(function(soldier, x, y) return px, py, distance | false | nil end, owner), distance(soldier, x, y). Needs bodies in qm_features." },
  { label: "QM.Soldiers", info: "What a unit's soldiers are made with, from now on: QM.Soldiers.set({ side, unit, class }, { stats, scale, add = { health, skill, speed, morale, detect_range, mine_detect_range, hth_damage }, weapon }), clear(filter). Needs soldiers in qm_features." },
  { label: "QM.Scenes", info: "Places between battles, or over one ([scenes]): QM.Scenes.define(\"mod:key\", { layers | map | floor, you, people, spots, talks, panels, fights, enter, leave, update, draw, input }), start(id, given), open(id, given), go(id, given), back(given), leave(), close(), current() ({ id, data, given }), stack(), on_map(), flag(mod_id, name, value), act(action), holds(condition), talk(t), panel(t), hush(), say(who, text, seconds), look(x, y, zoom, seconds), zoom_to(spot, seconds), you(), person(id), people(), add_person(t), remove_person(id), walk(who, x, y), put(place), fight(t), calm(), restock(id, panel, item), battle(spec), battle_over(result), career(). Needs scenes in qm_features." },
  { label: "QM.Files", info: "The mods in the game and their files, zipped or not: QM.Files.mods() ({ { id, name, version, needs } } in load order), list(mod_id, folder) (names, folders with / at the end), path(mod_id, path) (the full path on disk), read(mod_id, path) (its bytes as text), image(mod_id, path), image_data(mod_id, path). nil for what isn't there. Needs mod_files in qm_features." },
  { label: "QM.Camera", info: "The battle's camera, and an interface that keeps its place whatever it does: QM.Camera.configure({ zoom = { min, max, step, start, wheel, beyond } | false, scroll }), zoom(), set_zoom(z, sx, sy), look(x, y), at(), view(), height(), to_map(sx, sy), to_screen(mx, my), mouse() (sx, sy, mx, my), on_screen(fn(1280, 720), owner), on_map(fn(x0, y0, x1, y1), owner), draw(\"screen\" | \"map\", fn, ...), button({ id, x, y, w, h, tip, on_click, when, map }, owner), remove_button(id), off(owner). Needs camera in qm_features." },
  { label: "QM.Zones", info: "Ground a side holds: QM.Zones.define(id, { area = { from, to, top, bottom } | { x, y, radius }, name, owner = \"axis\" | \"allied\", take, need, show, taken_text, lost_text, retake, where }), get(id), list(), at(x, y), owner(id), set(id, side), remove(id). Event zone_taken(id, side, was). Needs zones in qm_features." },
  { label: "QM.Spawns", info: "Where enemy groups come from while a battle goes on: QM.Spawns.add(id, { area, units = { { unit, count, class, weapon } }, vehicles = { { tag, count } }, every, first, max_alive, total, chance, clear, unseen, off_screen, orders = \"hold\" | \"attack\" | \"patrol\" | { patrol, ... }, side, zone, where }), run(id), list(), remove(id). Event zone_spawned(id, soldiers, vehicles). Needs spawn_zones in qm_features." },
  { label: "QM.Particles", info: "A mod's particle types on QuarterMaster's lists: QM.Particles.register(typez, { setup, update, draw, on_death, top, live, broom }), spawn(typez, x, y, rotation, top), list(top), isRegistered(typez), live(typez), isLive(p). Needs particles in qm_features." },
  { label: "QM.Decals", info: "A mod's decal types on QuarterMaster's list: QM.Decals.register(name, { image, draw, live, broom }), add(name, x, y, rotation, size, fields), remove(d), list(), live(name), isLive(d), image(d), changed()." },
  { label: "QM.Draw", info: "The game's drawing loops, handed over: QM.Draw.take(layer, function(list, draw, layer, pass) ... pass(sub_list) end, owner, { whole }), release(layer, owner), taken(layer, owner), hooked(layer), reach(layer, px), pad, version. Layers: decals, particles, top_particles, mod_decals, mod_particles, mod_top_particles; soldiers, animals, vehicles, planes with draw_layers in qm_features. run(\"soldiers\" | \"animals\" | \"vehicles\" | \"planes\", list) (that loop once more in the same frame), at(\"sky\" | \"lights\", fn, owner) (over the roofs, over the night), off(owner). Needs draw_layers in qm_features." },
  { label: "QM.Structures", info: "Structure profiles (walls, windows, doors, cover zones; structures.toml): QM.Structures.define(key, { floor_cover, zones = { { kind, line, thickness, box, circle, poly, sight, move, cover, facing, resist, when } } } | nil), profile(key), keys(owner) (the profiles in force, or one mod's), zones({ near = { x, y, r }, blocks = \"sight\" | \"move\", cover = true, key }), crosses(x1, y1, x2, y2, \"sight\" | \"move\") (the zone and the point), at(x, y), changed() (a count), rebuild(). Event structures_changed(count)." },
  { label: "QM.Ordnance", info: "Ordnance (grenades, rifle grenades, mortars, artillery, air strikes, drops): QM.Ordnance.register{ id, kind (\"thrown\", \"rifle\", \"mortar\", \"artillery\", \"airstrike\", \"drop\"), sprite, explosion, range, cooldown, shots, spread, delay, interval, plane, contents, on_open, skill, replaces (a game ordnance name, a list, or { name = side }: \"frag\", \"contact_frag\", \"molotov\", \"smoke\", \"rifle_grenade\", \"mortar\", \"bombing\", \"supply_drop\", ...), sides (\"allied\", \"axis\", \"both\"), speed, wall_immune, wall_pass, wall_pass_range = { near, far }, scatter (a share, or { with no experience, with 100 }) }; callIn, giveSkill, replace(name, side, ordnance), REPLACES (the names)." },
  { label: "QM.Weapons", info: "Weapon behaviour (what the game decides by a weapon's class or tag): QM.Weapons.set(tag, { kind, like = \"<game weapon>\", ammo (\"magazine\", \"charges\"), when_empty (\"reload\", \"switch_back\"), casing, pellets, close_range, tracer, miss_morale, breaks_trees, heavy_hits, vehicle_burst, gibs, armor_hit, suppressed, reveal_chance, counts_as (\"smg\", \"lmg\", \"rifle\"), night_sight, fires = \"<ordnance id>\", fires_chance (percent of shots), fires_ammo (its own rounds), prone (lies down to fire), melee_damage (a number or { min, max }), melee_skill, melee_defense, pose = { name, attack1 = { view, angle, forward, side, scale } }, vehicle_damage = { armor_1 = { min, max }, <vehicle tag> = ... } }); kind(name, keys), get(tag), clear(tag), game(tag), roll(dice)." },
  { label: "QM.Strings", info: "Text the game draws, replaced where it is drawn: QM.Strings.set(from, to, { whole = true }), remove(from), apply(text)." },
  { label: "QM.Vehicles", info: "Vehicles: QM.Vehicles.set(tag | \"all\" | \"allied\" | \"axis\", { stats = { health = 220, reload_time = { 6, 8 } }, scale = { speed = 1.2 }, deflect, deflect_behind, damage_from = { front, side, rear }, swap, call_signs, fixed_gun, dismounts }), swap(tag, \"kubel\" | \"none\" | { kubel = 2, none = 1 }), spawn(tag, x, y), get(tag), deflect(vehicle), roll(value), variant(tag, id, { weight, name, images = { Body, Turret, _husk, ... }, debris, stats, scale, deflect, deflect_behind, call_signs }), base(tag, weight), label(vehicle)." },
  { label: "QM.Perks", info: "Perks: QM.Perks.define(id, { name, text, icon, buff, weight, classes, on_gain }), change(\"avenger\" | 5, { name, text, icon, buff, weight, classes, remove = true }), has(soldier, perk), give(soldier, perk), take(soldier, perk), number(perk), GAME." },
  { label: "QM.Abilities", info: "Commander abilities: QM.Abilities.define(id, { name, text, icon, weight, cooldown, ordnance | vehicle, minutes | buff, time, sound, announce, per_rarity = { shots, minutes, cooldown, time, reveal, heal, soldiers }, use = function(slot, rarity) }), change(\"mortars\" | 5, { ..., remove = true }), number(ability), GAME." },
  { label: "QM.Conditions", info: "Battle conditions: QM.Conditions.define(id, { title, text, icon, weight, like = { \"rainy_day\" }, buffs = { allied | axis | both = buff }, vehicle_swap = { tag = to }, loot = { { item, count, at } }, ordnance = { { id, count, at } }, on_start }), change(\"rainy_day\" | 4, { ..., remove = true }), drawn(), holds(condition), GAME. at: start, front, enemy, anywhere." },
  { label: "QM.Buffs", info: "Buffs: QM.Buffs.define(name, { like, name, time = 30 | \"lasting\", stack, pin_resist, damage_resist, penetration, skill_bonus, move_bonus, morale_per_second, ... }), give(soldier, name, { time }), remove, has, near(soldier, name, radius, \"allies\" | \"enemies\" | \"all\"), class(class, name, side), get(name)." },
  { label: "QM.Pools", info: "Random pools: QM.Pools.edit(name, { add, remove, weights = { entry = n }, only }) for weapon pools (allied, allied_sniper, grunt, para, resistance, smg, axis, axis_crew) and item pools (loot, ammo_loot, supply); get(name), draw(name), clear(name)." },
  { label: "QM.Skills", info: "Class skills: QM.Skills.set{ class, slot, name, description, icon, backdrop, sprite_icon, cooldown, unlock, use = function(soldier) | ordnance | game = \"light:3\" | remove = true }; add{...} (the next new slot), remove(class, slot), get(class, slot), onButton(image) (the image on the blank skill button)." },
  { label: "QM.Explosions", info: "Explosions: QM.Explosions.register{ id, based_on, ... }; based_on is frag, contact, at_grenade, rifle_grenade, mortar, faust, artillery, heavy_mortar, bomb, strafe, or the game's tag, such as tigerExplosion." },
  { label: "QM.Events", info: "Game events: QM.Events.on(name, fn, owner), off(id), emit(name, ...). battle_start, battle_end, wave_start, game_saved, game_loaded, vehicle_spawned(vehicle), perk_gained(soldier, id, number), condition_start(id, number)." },
  { label: "modSettings", info: "Every mod's options in one table; a checkbox is 1 or 0." },
];

/** Lua names starting with `prefix`: QuarterMaster's API, the game's globals and keywords. */
export function luaNames(symbols: EngineSymbol[], prefix: string): Suggestion[] {
  const p = prefix.toLowerCase();
  const out: Suggestion[] = [];
  for (const a of QM_API) {
    if (a.label.toLowerCase().startsWith(p)) out.push({ label: a.label, detail: "QuarterMaster", info: a.info, kind: "namespace" });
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
