import { describe, expect, it } from "vitest";
import type { MapPreview } from "../../src/lib/bindings";
import { mapWidth, mul, prepare, spanX, type Matrix } from "../../src/lib/engine/mapdraw";

describe("the map preview's drawing", () => {
  it("composes matrices as LOVE does: the right one first", () => {
    const move: Matrix = [1, 0, 0, 1, 10, 0];
    const half: Matrix = [0.5, 0, 0, 0.5, 0, 0];
    // Half size, then moved: a point at 4 lands at 12.
    const m = mul(move, half);
    expect(m[0] * 4 + m[4]).toBe(12);
  });

  it("knows the x range a turned box covers", () => {
    const quarter: Matrix = [0, 1, -1, 0, 100, 0];
    expect(spanX(quarter, 40, 20)).toEqual([80, 100]);
  });

  it("leaves out draws with no picture, and reaches past the battle's end in whole screens", () => {
    const p: MapPreview = {
      end_line: 2000,
      height: 720,
      images: [
        { id: 1, global: "a", picture: { sprite: { source: "game", owner: "", path: "sprites/a.png" }, name: "a", width: 10, height: 10 }, box_width: 10, box_height: 10, place: null, from: "game" },
        { id: 2, global: "b", picture: null, box_width: 10, box_height: 10, place: null, from: "game" },
      ],
      draws: [
        { image: 1, m: [1, 0, 0, 1, 4000, 0], color: [1, 1, 1, 1], add: false, quad: null },
        { image: 2, m: [1, 0, 0, 1, 0, 0], color: [1, 1, 1, 1], add: false, quad: null },
      ],
      shapes: [],
      backdrop: null,
      night: null,
      counts: [],
      warnings: [],
      errors: [],
      map_type: null,
      groups: [],
      areas: [],
    };
    const prep = prepare(p);
    expect(prep.draws).toHaveLength(1);
    expect(prep.draws[0].x0).toBe(4000);
    expect(prep.width).toBe(5120);
    expect(mapWidth(p, prep.images)).toBe(5120);
  });
});
