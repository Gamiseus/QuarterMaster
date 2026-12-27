/** Trying the mod's things in a test that runs: the Lua that brings one in. The names it uses are the
 * console's own (`live_runtime.lua`). */
import type { ThingKind } from "../bindings";
import type { Row } from "./things";

/** The enemy's units the game has a maker for (`QM.Waves.UNITS`). */
const ENEMIES = new Set(["base", "officer", "volks", "ss", "fj", "feld", "luft", "jager", "vg", "crew", "frie"]);

const SIMPLE: Partial<Record<ThingKind, string>> = {
  weapon: "give",
  explosion: "explode",
  ordnance: "fire",
  buff: "buff",
  perk: "perk",
  ability: "ability",
  condition: "condition",
};

/** What brings a thing into the battle; null for one that can't be. */
export function tryCode(r: Row): string | null {
  // Waves have no names: the loader counts them.
  const nth = r.group === "wave" && r.things[0]?.file === "qm.toml" ? r.things[0].key.at(-1) : null;
  if (typeof nth === "number") return `wave(${nth + 1})`;
  const id = r.replaces ?? r.id;
  if (!id) return null;
  const s = JSON.stringify(id);
  // The game's own abilities are cards of the commander's: only a mod's runs by itself.
  if (r.group === "ability" && (r.replaces || r.things.length === 0)) return null;
  const call = SIMPLE[r.group];
  if (call) return `${call}(${s})`;
  if (r.group === "sound") return r.things.length === 0 || r.replaces ? `QM.Sounds.play(${s})` : null;
  if (r.group === "scene") return `QM.Scenes.start(${s})`;
  if (r.group === "vehicle") {
    const variant = r.things.find((x) => x.kind === "vehicle_variant");
    return variant?.of ? `vehicle(${JSON.stringify(variant.of)}, nil, nil, { variant = ${JSON.stringify(variant.id)} })` : `vehicle(${s})`;
  }
  if (r.group === "soldier") {
    const side = r.side ?? r.game?.side ?? null;
    if (side === "allied") return `ally(${s})`;
    return ENEMIES.has(id) ? `enemy(${s})` : null;
  }
  return null;
}
