import { describe, expect, it } from "vitest";
import type { EngineOutline, EngineThing, GameThing } from "../../src/lib/bindings";
import { left, partsOf, placeOf, type Part } from "../../src/lib/engine/inspect";
import { gameRows, rowsOf } from "../../src/lib/engine/things";

const soldier = (id: string, side: string, health: number): GameThing => ({ id, name: null, about: null, side, values: { "stats.health": { value: health, note: null } } });
const game = { soldier_numbers: { things: [soldier("base", "allied", 100), soldier("sarge", "allied", 125), soldier("base", "axis", 75)], game_read: true } };
const table = (side: string | null): EngineThing => ({ kind: "soldier_numbers", id: "base", name: null, file: "qm.toml", key: ["soldiers", "base"], line: 1, end_line: 2, replaces: "base", of: null, side, by_code: false, files: [], uses: [], count: null, patch: null }) as unknown as EngineThing;
const of = (name: string, side: string) => `${name} (${side})`;

function rows(...things: EngineThing[]) {
  const outline = { things, unread: [], code: [] } as unknown as EngineOutline;
  const mine = rowsOf(outline, game, () => "", of).get("soldier") ?? [];
  return { mine, games: gameRows("soldier", game, mine, of), outline };
}

describe("the plain soldiers both sides have under one name", () => {
  it("each side has a row and values of its own", () => {
    const { games } = rows();
    expect(games.map((r) => r.key)).toEqual(["soldier:base@allied", "soldier:sarge", "soldier:base@axis"]);
    expect(games.map((r) => r.game?.values["stats.health"]?.value)).toEqual([100, 125, 75]);
    expect(games[2].label).toBe("Base (axis)");
  });

  it("a new table says its side, and one side's is not written over", async () => {
    const none = rows();
    const part = partsOf(none.games[2], { outline: none.outline, game }).find((p) => p.table === "soldiers") as Part;
    expect(await placeOf(part, async () => null)).toEqual({ key: ["soldiers", "base"], first: [{ key: ["side"], value: "axis" }] });

    const allied = rows(table("allied"));
    expect(allied.mine[0].game?.values["stats.health"]?.value).toBe(100);
    const other = allied.games.find((r) => r.id === "base");
    expect(other?.side).toBe("axis");
    expect(other && partsOf(other, { outline: allied.outline, game }).find((p) => p.table === "soldiers")?.taken).toBe("allied");

    const both = rows(table(null));
    expect(both.games.map((r) => r.id)).toEqual(["sarge"]);
    expect(both.mine[0].game?.values["stats.health"]).toBeUndefined();
  });
});

it("rounds loaded go with the magazine until they are set", () => {
  const smg = { table: "weapons", game: { "stats.ammo": { value: 30, note: null }, "stats.maxAmmo": { value: 30, note: null } } } as unknown as Part;
  expect(left(smg, { stats: { maxAmmo: 35 } }, "ammo").value?.value).toBe(35);
  expect(left(smg, {}, "ammo").value?.value).toBe(30);
});
