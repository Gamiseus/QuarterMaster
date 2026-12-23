import { describe, expect, it } from "vitest";
import type { StructureFloor, StructureProfile, StructureZone } from "../../src/lib/bindings";
import {
  colourOf,
  coverAt,
  coverBeside,
  facingNormal,
  floorCover,
  holds,
  KINDS,
  movedZone,
  newZone,
  passes,
  placed,
  reshaped,
  reshapedAs,
  rollChance,
  sight,
  snapped,
  tidied,
  unplaced,
  withCorner,
  withoutCorner,
  type Pt,
} from "../../src/lib/engine/structures";

const zone = (part: Partial<StructureZone> & Pick<StructureZone, "shape" | "points">): StructureZone => ({
  name: null,
  kind: null,
  radius: null,
  thickness: null,
  sight: null,
  move: null,
  cover: null,
  facing: null,
  resist: null,
  when: [],
  origin: null,
  ...part,
});

const profile = (zones: StructureZone[], part: Partial<StructureProfile> = {}): StructureProfile => ({ key: "hut", floor_standing: null, floor_fortified: null, zones, ...part });

const wall = zone({ kind: "wall", shape: "line", points: [[-100, -60], [100, -60]] });
const box = zone({ shape: "box", points: [[-20, -20], [20, 20]], cover: 40 });

describe("sight", () => {
  it("is blocked by a wall across it and passes a window", () => {
    const window_ = { ...wall, kind: "window" };
    expect(sight([wall], "standing", [0, -200], [0, 0]).blockedBy).toBe(0);
    expect(sight([window_], "standing", [0, -200], [0, 0]).blockedBy).toBeNull();
    // Where it meets the wall's near side (the line is 8 wide).
    expect(sight([wall], "standing", [0, -200], [0, 0]).at?.[1]).toBeCloseTo(-64);
  });

  it("leaves out a zone holding either end, and zones of another state", () => {
    const solid = zone({ kind: "wall", shape: "box", points: [[-10, -10], [10, 10]] });
    expect(sight([solid], "standing", [0, 0], [0, 100]).blockedBy).toBeNull();
    const wreck = { ...wall, when: ["destroyed"] };
    expect(sight([wreck], "standing", [0, -200], [0, 0]).blockedBy).toBeNull();
    expect(sight([wreck], "destroyed", [0, -200], [0, 0]).blockedBy).toBe(0);
  });

  it("passes a window or door drawn over a wall, and not the wall beside it", () => {
    const full = zone({ kind: "wall", shape: "line", points: [[-100, 0], [100, 0]], thickness: 10 });
    const win = zone({ kind: "window", shape: "line", points: [[-20, 0], [20, 0]], thickness: 12 });
    expect(sight([full, win], "standing", [0, -100], [0, 100]).blockedBy).toBeNull();
    expect(sight([full, win], "standing", [60, -100], [60, 100]).blockedBy).toBe(0);
    expect(sight([full, win], "standing", [0, -100], [50, 100]).blockedBy).toBe(0);
    // A cover zone over the wall makes no gap.
    const rubble = zone({ shape: "circle", points: [[0, 0]], radius: 30, cover: 20 });
    expect(sight([full, rubble], "standing", [0, -100], [0, 100]).blockedBy).toBe(0);
  });

  it("is blocked by a door with sight switched off", () => {
    const closed = zone({ kind: "door", shape: "line", points: [[-10, 0], [10, 0]], sight: false });
    expect(sight([closed], "standing", [0, -50], [0, 50]).blockedBy).toBe(0);
    expect(colourOf(closed)).toBe(KINDS[3].colour);
  });
});

describe("the save roll", () => {
  it("counts the game's randNbr(100) < cover - penetration", () => {
    expect(rollChance(40, 0)).toBe(0.39);
    expect(rollChance(40, 15)).toBe(0.24);
    expect(rollChance(10, 30)).toBe(0);
    expect(rollChance(100, 0)).toBe(0.99);
    expect(rollChance(40.5, 0)).toBe(0.4);
  });

  it("takes resist off penetration, never below none", () => {
    const tough = { ...box, resist: 20 };
    const r = coverAt(profile([tough]), [], "standing", [0, 0], [0, -200], 15);
    expect(r.zone).toBe(0);
    expect(r.penetration).toBe(0);
    expect(r.chance).toBe(0.39);
    const r2 = coverAt(profile([tough]), [], "standing", [0, 0], [0, -200], 50);
    expect(r2.penetration).toBe(30);
  });
});

describe("cover", () => {
  const floors: StructureFloor[] = [{ name: "wood", x: -100, y: -100, width: 200, length: 200, radius: 0, cover: 50 }];

  it("comes from the first zone that holds the soldier, then the floor", () => {
    const outer = zone({ shape: "box", points: [[-50, -50], [50, 50]], cover: 70 });
    expect(coverAt(profile([box, outer]), floors, "standing", [0, 0], [0, -200], 0).zone).toBe(0);
    expect(coverAt(profile([box, outer]), floors, "standing", [30, 30], [0, -200], 0).zone).toBe(1);
    const f = coverAt(profile([box]), floors, "standing", [80, 80], [0, -200], 0);
    expect(f.floor).toBe(0);
    expect(f.cover).toBe(50);
    // A destroyed building has no floors.
    expect(coverAt(profile([]), floors, "destroyed", [80, 80], [0, -200], 0).cover).toBe(0);
  });

  it("uses the zone's true shape, as QuarterMaster checks the roll", () => {
    const strip = zone({ shape: "line", points: [[-30, 0], [30, 0]], thickness: 10, cover: 60 });
    expect(coverAt(profile([strip]), [], "standing", [0, 3], [0, -200], 0).zone).toBe(0);
    expect(coverAt(profile([strip]), [], "standing", [0, 6], [0, -200], 0).zone).toBeNull();
    // A slanted strip: inside its upright box but off the strip gives nothing.
    const slant = zone({ shape: "line", points: [[-100, -100], [100, 100]], thickness: 20, cover: 60 });
    expect(coverAt(profile([slant]), [], "standing", [50, 50], [0, -200], 0).zone).toBe(0);
    expect(coverAt(profile([slant]), [], "standing", [80, -80], [0, -200], 0).zone).toBeNull();
  });

  it("is only where a soldier can stand", () => {
    const pew = zone({ kind: "obstacle", shape: "box", points: [[-20, -5], [20, 5]], cover: 55 });
    expect(coverAt(profile([pew]), [], "standing", [0, 0], [0, -200], 0).zone).toBeNull();
    // A cover zone ignores sight and movement switches.
    const odd = zone({ shape: "box", points: [[-20, -5], [20, 5]], cover: 55, move: false, sight: false });
    expect(passes(odd)).toEqual({ sight: true, move: true });
    expect(tidied(odd)).toMatchObject({ sight: null, move: null, cover: 55 });
    expect(tidied({ ...pew, facing: "out", resist: 10 })).toMatchObject({ cover: null, resist: null, facing: null });
    expect(colourOf(pew)).toBe(KINDS.find((k) => k.value === "obstacle")?.colour);
  });

  it("holds against one side when it faces", () => {
    const left = zone({ shape: "line", points: [[-30, 0], [30, 0]], cover: 60, facing: "left" });
    // A line from west to east: its left is north (negative y).
    expect(facingNormal(left)).toEqual([0, -1]);
    expect(coverAt(profile([left]), [], "standing", [0, 1], [0, -200], 0).zone).toBe(0);
    const behind = coverAt(profile([left]), [], "standing", [0, 1], [0, 200], 0);
    expect(behind.zone).toBeNull();
    expect(behind.facingAway).toEqual([0]);
    const out = zone({ shape: "box", points: [[90, -10], [110, 10]], cover: 30, facing: "out" });
    expect(facingNormal(out)).toEqual([1, 0]);
    // A line's out is across it, away from the object's middle, as in the game.
    const slanted = zone({ shape: "line", points: [[-100, -60], [100, -40]], cover: 30, facing: "out" });
    const n = facingNormal(slanted) as Pt;
    expect(n[1]).toBeLessThan(0);
    expect(n[0] * 200 + n[1] * 20).toBeCloseTo(0);
  });

  it("gives at least 75 once fortified, unless the profile has a value for it", () => {
    const f = floors[0];
    expect(floorCover(profile([], { floor_standing: 20 }), f, "fortified")).toBe(75);
    expect(floorCover(profile([], { floor_standing: 90 }), f, "fortified")).toBe(90);
    const cover = (z: StructureZone) => coverAt(profile([z]), [], "fortified", [0, 0], [0, -200], 0).cover;
    expect(cover(box)).toBe(75);
    expect(cover({ ...box, cover: 85 })).toBe(85);
    expect(cover({ ...box, when: ["fortified"] })).toBe(40);
    expect(coverAt(profile([box]), [], "standing", [0, 0], [0, -200], 0).cover).toBe(40);
  });

  it("has a profile's floor cover over the game's, and 75 fortified", () => {
    const f = floors[0];
    expect(floorCover(profile([]), f, "standing")).toBe(50);
    expect(floorCover(profile([]), f, "fortified")).toBe(75);
    expect(floorCover(profile([], { floor_standing: 20, floor_fortified: 90 }), f, "standing")).toBe(20);
    expect(floorCover(profile([], { floor_standing: 20, floor_fortified: 90 }), f, "fortified")).toBe(90);
  });
});

describe("editing", () => {
  it("moves, reshapes and changes shape", () => {
    expect(movedZone(box, 5, -5).points).toEqual([[-15, -25], [25, 15]]);
    // A box corner dragged: the opposite corner stays.
    expect(reshaped(box, 0, [-30, -30]).points).toEqual([[20, 20], [-30, -30]]);
    const c = newZone("circle", [[0, 0]], 10);
    expect(reshaped(c, 1, [25, 0]).radius).toBe(25);
    expect(reshapedAs(box, "circle")).toMatchObject({ shape: "circle", points: [[0, 0]], radius: 20 });
    expect(reshapedAs(wall, "box").points).toEqual([[-100, -64], [100, -56]]);
  });

  it("adds and removes polygon corners, keeping three", () => {
    const tri = zone({ shape: "poly", points: [[0, 0], [10, 0], [0, 10]] });
    expect(withCorner(tri, 0).points).toEqual([[0, 0], [5, 0], [10, 0], [0, 10]]);
    expect(withoutCorner(tri, 0)).toBe(tri);
    expect(holds(tri, 2, 2)).toBe(true);
    expect(holds(tri, 9, 9)).toBe(false);
  });

  it("snaps to the nearest line within reach, axis by axis", () => {
    expect(snapped([12, 40], [10, 15], [0], 3)).toEqual([10, 40]);
    expect(snapped([13, 1], [10, 15], [0], 3)).toEqual([15, 0]);
  });

  it("lays cover beside an object, facing it", () => {
    // A pew drawn as cover over itself, east to west along y = 0, 10 deep.
    const pew = zone({ name: "pew", shape: "box", points: [[-40, -5], [40, 5]], cover: 55, when: ["standing"] });
    const [object, north, south] = coverBeside(pew, 20);
    expect(object).toMatchObject({ kind: "obstacle", cover: null, name: "pew" });
    expect(north).toMatchObject({ shape: "line", kind: null, thickness: 20, cover: 55, when: ["standing"], name: "pew, cover left" });
    // The strips sit against the pew's long sides, one each side.
    const ys = [north, south].map((z) => (z.points[0][1] + z.points[1][1]) / 2).sort((a, b) => a - b);
    expect(ys).toEqual([-15, 15]);
    // Each holds against a shooter across the pew, not one on its own side.
    for (const strip of [north, south]) {
      const y = (strip.points[0][1] + strip.points[1][1]) / 2;
      const r = coverAt(profile([object, strip]), [], "standing", [0, y], [0, -Math.sign(y) * 200], 0);
      expect(r.zone).toBe(1);
      expect(coverAt(profile([object, strip]), [], "standing", [0, y], [0, Math.sign(y) * 200], 0).zone).toBeNull();
    }
    // A slanted line keeps its slant; a wall keeps its kind and gets 50.
    const slanted = coverBeside(zone({ kind: "wall", shape: "line", points: [[0, 0], [30, 40]], thickness: 10 }), 10);
    expect(slanted[0].kind).toBe("wall");
    expect(slanted[1].cover).toBe(50);
    const [a, b] = slanted[1].points;
    expect((b[1] - a[1]) / (b[0] - a[0])).toBeCloseTo(40 / 30);
    expect(Math.hypot(a[0], a[1])).toBeCloseTo(10, 0);
  });

  it("turns and scales the preview and back", () => {
    const p: Pt = [10, 0];
    const q = placed(p, 90, 20);
    expect(q[0]).toBeCloseTo(0);
    expect(q[1]).toBeCloseTo(20);
    const back = unplaced(q, 90, 20);
    expect(back[0]).toBeCloseTo(10);
    expect(back[1]).toBeCloseTo(0);
  });
});
