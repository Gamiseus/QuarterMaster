import { describe, expect, it } from "vitest";
import type { MapAreaMark } from "../../src/lib/bindings";
import type { Obj } from "../../src/lib/engine/mapedit";
import { asOther, boxBetween, carriedBy, closedAt, dragged, gripAt, linkLines, reached, shapeOf, withShape } from "../../src/lib/engine/maparea";

const L = 12600;
const H = 720;
const wall = (x0: number, y0: number, x1: number, y1: number, margin = 0, obstacle = true): MapAreaMark => ({ kind: "impassable", circle: false, nums: [x0, y0, x1, y1], obstacle, margin, index: null });

describe("an area's shape", () => {
  it("reads a side left out as the map's edge, and keeps it left out when it did not move", () => {
    const a = { name: "strip", from: 100, to: 500 };
    const s = shapeOf(a, L, H);
    expect(s).toEqual({ kind: "box", x0: 100, y0: 0, x1: 500, y1: 720 });
    expect(withShape(a, dragged(s, "e", 50, 0, L, H), L, H)).toEqual({ name: "strip", from: 100, to: 550 });
    expect(withShape(a, dragged(s, "s", 0, -100, L, H), L, H)).toEqual({ name: "strip", from: 100, to: 500, bottom: 620 });
  });

  it("goes between a box and a circle in place, one shape's keys at a time", () => {
    const c = asOther({ from: 100, to: 300, top: 200, bottom: 400, zone: {} }, L, H);
    expect(c).toEqual({ zone: {}, x: 200, y: 300, radius: 100 });
    expect(asOther(c, L, H)).toEqual({ zone: {}, from: 100, to: 300, top: 200, bottom: 400 });
  });

  it("is drawn from any corner, on the map", () => {
    expect(boxBetween(500, 900, 300, 100, L, H)).toEqual({ kind: "box", x0: 300, y0: 100, x1: 500, y1: 720 });
    expect(boxBetween(300, 300, 301, 300, L, H)).toEqual({ kind: "box", x0: 300, y0: 300, x1: 320, y1: 320 });
    expect(boxBetween(L + 50, 710, L + 90, 800, L, H)).toEqual({ kind: "box", x0: L - 20, y0: 700, x1: L, y1: 720 });
  });

  it("is dragged by its grips, never inside out or off the map", () => {
    const s = shapeOf({ from: 100, to: 300, top: 200, bottom: 400 }, L, H);
    expect(gripAt(s, 102, 199, 8)).toBe("nw");
    expect(gripAt(s, 200, 300, 8)).toBeNull();
    expect(dragged(s, "nw", 500, -500, L, H)).toEqual({ kind: "box", x0: 280, y0: 0, x1: 300, y1: 400 });
    expect(dragged(s, "move", -500, 500, L, H)).toEqual({ kind: "box", x0: 0, y0: 520, x1: 200, y1: 720 });
    const c = shapeOf({ x: 200, y: 300, radius: 50 }, L, H);
    expect(gripAt(c, 250, 300, 8)).toBe("r");
    expect(reached(c, 200, 220)).toEqual({ kind: "circle", x: 200, y: 300, r: 80 });
  });

  it("names what it starts with the battle", () => {
    expect(carriedBy({ spawns: {}, zone: {}, effects: ["a"] })).toEqual(["zone", "spawns"]);
  });
});

describe("links between placements", () => {
  it("run from the one linked to, round all of a prefab's pieces", () => {
    const doc: Obj = { fixed: [{ name: "gate" }, { link: { to: "gate" } }, { link: { to: "gone" } }] };
    const p = (fixed: number | null, bx: number[]) => ({ group: "m:t:fixed", member: "1", fixed, bx });
    const lines = linkLines(doc, [p(0, [0, 0, 10, 10]), p(0, [90, 90, 100, 100]), p(1, [200, 0, 220, 20]), p(2, [0, 0, 1, 1]), p(null, [5, 5, 6, 6])]);
    expect(lines).toEqual([{ from: [50, 50], to: [210, 10], i: 1 }]);
  });
});

describe("obstacles that close the map off", () => {
  it("are found where the way ends", () => {
    expect(closedAt([], L, H)).toBeNull();
    expect(closedAt([wall(5000, 0, 5100, 720)], L, H)).toBe(5000);
    expect(closedAt([wall(5000, 0, 5100, 720, 0, false)], L, H)).toBeNull();
  });

  it("are not where there is a gap a soldier fits, until margins close it", () => {
    const pair = (m: number) => [wall(5000, 0, 5100, 330, m), wall(5000, 390, 5100, 720, m)];
    expect(closedAt(pair(0), L, H)).toBeNull();
    expect(closedAt(pair(30), L, H)).not.toBeNull();
  });

  it("let a way double back", () => {
    expect(closedAt([wall(5000, 0, 5100, 600), wall(5300, 120, 5400, 720), wall(5100, 550, 5200, 600)], L, H)).toBeNull();
  });
});
