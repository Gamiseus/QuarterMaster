/** The keys of a thing as the inspector shows them: their names in plain words, what they do where
 * the schema doesn't say, and which come first. */
import { t } from "../i18n.svelte";
import type { GameValue } from "../bindings";
import { show } from "./inspect";
import type { Field, Json } from "./mapedit";
import { labelOf } from "./mapedit";

/** Keys whose own name says little, by the text that names them. */
const NAMED: Record<string, () => string> = {
  of: () => t("modengine.key.of"),
  based_on: () => t("modengine.key.based_on"),
  ammo: () => t("modengine.key.ammo"),
  maxAmmo: () => t("modengine.key.max_ammo"),
  rof: () => t("modengine.key.rof"),
  rofTime: () => t("modengine.key.rof_time"),
  jam: () => t("modengine.key.jam"),
  rgCapable: () => t("modengine.key.rg_capable"),
  hth_damage: () => t("modengine.key.hth_damage"),
  detect_range: () => t("modengine.key.detect_range"),
  mine_detect_range: () => t("modengine.key.mine_detect_range"),
  at_dam: () => t("modengine.key.at_dam"),
  cannon_ammo: () => t("modengine.key.cannon_ammo"),
  coax_max_burst: () => t("modengine.key.coax_max_burst"),
  coax_max_burst_timer: () => t("modengine.key.coax_max_burst_timer"),
  coax_current_ammo: () => t("modengine.key.coax_current_ammo"),
  operational_timer: () => t("modengine.key.operational_timer"),
  no_fire_timer: () => t("modengine.key.no_fire_timer"),
  small_arms_kill: () => t("modengine.key.small_arms_kill"),
  crew_hit: () => t("modengine.key.crew_hit"),
  turret_fov: () => t("modengine.key.turret_fov"),
  vehicle_fov: () => t("modengine.key.vehicle_fov"),
};

/** What a number does, in the words of the wiki. */
const ABOUT: Record<string, Record<string, () => string>> = {
  weapons: {
    damage: () => t("modengine.about.weapon_damage"),
    range: () => t("modengine.about.weapon_range"),
    action: () => t("modengine.about.weapon_action"),
    class: () => t("modengine.about.weapon_class"),
    ammo: () => t("modengine.about.weapon_ammo"),
    maxAmmo: () => t("modengine.about.weapon_max_ammo"),
    rof: () => t("modengine.about.weapon_rof"),
    rofTime: () => t("modengine.about.weapon_rof_time"),
    jam: () => t("modengine.about.weapon_jam"),
    rgCapable: () => t("modengine.about.weapon_rg_capable"),
  },
  soldiers: {
    health: () => t("modengine.about.soldier_health"),
    skill: () => t("modengine.about.soldier_skill"),
    speed: () => t("modengine.about.soldier_speed"),
    morale: () => t("modengine.about.soldier_morale"),
    detect_range: () => t("modengine.about.soldier_detect_range"),
    mine_detect_range: () => t("modengine.about.soldier_mine_detect_range"),
    hth_damage: () => t("modengine.about.soldier_hth_damage"),
  },
  vehicles: {
    health: () => t("modengine.about.vehicle_health"),
    max_health: () => t("modengine.about.vehicle_max_health"),
    armor: () => t("modengine.about.vehicle_armor"),
    speed: () => t("modengine.about.vehicle_speed"),
    pivot_speed: () => t("modengine.about.vehicle_pivot_speed"),
    turret_speed: () => t("modengine.about.vehicle_turret_speed"),
    turret_fov: () => t("modengine.about.vehicle_turret_fov"),
    vehicle_fov: () => t("modengine.about.vehicle_vehicle_fov"),
    detect_range: () => t("modengine.about.vehicle_detect_range"),
    skill: () => t("modengine.about.vehicle_skill"),
    reload_time: () => t("modengine.about.vehicle_reload_time"),
    at_dam: () => t("modengine.about.vehicle_at_dam"),
    cannon_ammo: () => t("modengine.about.vehicle_cannon_ammo"),
    coax_max_burst: () => t("modengine.about.vehicle_coax_max_burst"),
    coax_max_burst_timer: () => t("modengine.about.vehicle_coax_max_burst_timer"),
    coax_current_ammo: () => t("modengine.about.vehicle_coax_current_ammo"),
    operational_timer: () => t("modengine.about.vehicle_operational_timer"),
    no_fire_timer: () => t("modengine.about.vehicle_no_fire_timer"),
    smoke: () => t("modengine.about.vehicle_smoke"),
    small_arms_kill: () => t("modengine.about.vehicle_small_arms_kill"),
    crew_hit: () => t("modengine.about.vehicle_crew_hit"),
  },
};

/** Vehicle numbers the game sets but never uses. */
const IDLE = new Set(["morale", "max_morale", "coax_damage", "coax_max_ammo", "second_turret_damage", "second_turret_max_burst", "max_passengers", "extinguisher"]);

/** The numbers changed most, first to last; the others follow as the schema has them. */
const NUMBERS: Record<string, string[]> = {
  weapons: ["damage", "range", "action", "maxAmmo", "ammo", "rof", "rofTime", "recoil", "jam", "bulk", "class", "rgCapable"],
  soldiers: ["health", "speed", "skill", "morale", "detect_range", "mine_detect_range", "hth_damage"],
  vehicles: ["health", "max_health", "armor", "speed", "at_dam", "reload_time", "skill", "cannon_ammo", "detect_range"],
};

/** What says what a thing is comes before its numbers. */
const FIRST = ["name", "label", "title", "text", "description", "kind"];
/** What it looks and sounds like, then what it does, before the rest. */
const NEXT = ["side_sprite", "top_sprite", "sprite", "icon", "image", "sound", "weapon", "side", "ammo", "explosion", "ordnance", "buff", "cost", "cooldown", "uses", "shots", "range", "radius", "blast_damage", "blast_radius", "frag_damage", "frag_radius", "at_damage", "at_radius"];

export const nameOf = (key: string, stat = true): string => (key === "ammo" && !stat ? t("modengine.key.ammunition") : (NAMED[key]?.() ?? labelOf(key)));

export function aboutOf(table: string, key: string, help: string): string {
  if (table === "vehicles" && IDLE.has(key)) return t("modengine.about.no_effect");
  return ABOUT[table]?.[key]?.() ?? help;
}

const byList = (list: string[]) => (a: { key: string }, b: { key: string }) => {
  const at = (k: string) => (list.includes(k) ? list.indexOf(k) : list.length);
  return at(a.key) - at(b.key);
};

export function sortNumbers<T extends { key: string }>(table: string, rows: T[]): T[] {
  const sorted = [...rows].sort(byList(NUMBERS[table] ?? []));
  return table === "vehicles" ? [...sorted.filter((r) => !IDLE.has(r.key)), ...sorted.filter((r) => IDLE.has(r.key))] : sorted;
}

/** The numbers a table of the thing starts with. */
export const mainNumbers = (table: string): string[] => NUMBERS[table] ?? [];

/** One of the game's values as text; `typed`: as a field takes it. */
export function gameText(v: GameValue | undefined, typed = false): string {
  if (!v) return "";
  if (v.note === "rolled" && Array.isArray(v.value)) return v.value.map((x) => show(x as Json)).join(" - ");
  const s = v.value === true ? t("modengine.maps_editor.yes") : v.value === false ? t("modengine.maps_editor.no") : show(v.value as Json);
  return v.note === "grows" && !typed ? `${s}+` : s;
}

/** The other keys, as those that go before the numbers and those after. */
export function sortRest(fields: Field[]): { first: Field[]; rest: Field[] } {
  return {
    first: fields.filter((f) => FIRST.includes(f.key)).sort(byList(FIRST)),
    rest: fields.filter((f) => !FIRST.includes(f.key)).sort(byList(NEXT)),
  };
}

/** A key that takes a picture, and whether one of the game's goes in by its name. */
export function pictureKey(f: Field): { game: boolean } | null {
  if (f.kind !== "string" || !/(^|_)(sprite|icon|image|wreck|picture)$/.test(f.key)) return null;
  return { game: !/relative to the mod/i.test(f.help) && /^(icon|image|mag_sprite)$/.test(f.key) };
}

export const soundKey = (f: Field): boolean => (f.kind === "string" || f.kind === "variants") && /(^|_)sound$/.test(f.key);
