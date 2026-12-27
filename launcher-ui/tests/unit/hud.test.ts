import { expect, it } from "vitest";
import { buttonsOf, lay, rowOf, rowOfMenu } from "../../src/lib/engine/hud";

it("puts a row's buttons where the loader does", () => {
  // From the right, above the game's own bar, a second line going up.
  const main = rowOf("main", { width: 94 }, true);
  expect(lay(main, 3)).toEqual([
    { x: 1140, y: 608, w: 44, h: 44 },
    { x: 1090, y: 608, w: 44, h: 44 },
    { x: 1140, y: 558, w: 44, h: 44 },
  ]);
  const mid = rowOf("top", { x: 640, y: 100, align: "center", size: [60, 20], gap: 10 }, false);
  expect(lay(mid, 2).map((b) => b.x)).toEqual([575, 645]);
});

it("orders buttons as the game does and finds the row a menu opens in", () => {
  const all = buttonsOf({ buttons: [{ id: "a", order: 2 }, { id: "b", opens: "m", row: "top" }, { id: "c", menu: "m", opens: "n" }, { id: "d", menu: "n" }] });
  expect(all.map((b) => b.id)).toEqual(["b", "c", "d", "a"]);
  expect(rowOfMenu("n", all)).toBe("top");
});
