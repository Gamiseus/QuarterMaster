import { describe, expect, it } from "vitest";
import type { SpriteItem, SpritePlace } from "../../src/lib/bindings";
import { bounds, centredOn, comparisonRect, corners, drawnBounds, guessFileScale, matchDrawn, moved, normalTurn, numbered, resized, samePlace, setOf, sizedAround, turned, wholeBox, zoomStep } from "../../src/lib/engine/sprites";

const place = (p: Partial<SpritePlace> = {}): SpritePlace => ({ x: 0, y: 0, width: 60, height: 30, rotate: 0, flip_x: false, flip_y: false, ...p });

describe("sprite line-up geometry", () => {
  it("the whole box is no place, and a turn of 360 is none", () => {
    expect(samePlace(wholeBox({ w: 60, h: 30 }), place({ rotate: 360 }))).toBe(true);
    expect(samePlace(place(), place({ flip_x: true }))).toBe(false);
    expect(normalTurn(190)).toBe(-170);
    expect(normalTurn(-180)).toBe(180);
  });

  it("a comparison is centred on the box", () => {
    expect(comparisonRect({ w: 60, h: 30 }, { w: 40, h: 12 })).toEqual({ x: 10, y: 9, w: 40, h: 12 });
  });

  it("moves in whole pixels, or tenths", () => {
    expect(moved(place(), { x: 2.4, y: -1.6 })).toMatchObject({ x: 2, y: -2 });
    expect(moved(place(), { x: 2.44, y: 0 }, true)).toMatchObject({ x: 2.4 });
  });

  it("a corner drag keeps the opposite corner where it is", () => {
    // Bottom-right dragged out: the top-left stays at 0, 0.
    const free = resized(place(), 2, { x: 70, y: 50 }, false);
    expect(free).toMatchObject({ x: 0, y: 0, width: 70, height: 50 });
    // Keeping the shape: 2 to 1.
    const kept = resized(place(), 2, { x: 90, y: 40 }, true);
    expect(kept.width / kept.height).toBeCloseTo(2, 1);
    expect(kept).toMatchObject({ x: 0, y: 0 });
    // Top-left dragged: the bottom-right corner stays at 60, 30.
    const tl = resized(place(), 0, { x: -10, y: -10 }, false);
    expect(tl.x + tl.width).toBeCloseTo(60);
    expect(tl.y + tl.height).toBeCloseTo(30);
  });

  it("a turned image keeps its opposite corner too", () => {
    const start = place({ rotate: 90 });
    const fixed = corners(start)[0];
    const next = resized(start, 2, { x: fixed.x - 40, y: fixed.y + 80 }, false);
    const after = corners(next)[0];
    expect(after.x).toBeCloseTo(fixed.x, 0);
    expect(after.y).toBeCloseTo(fixed.y, 0);
  });

  it("turns toward the pointer, in steps with Shift", () => {
    // Middle at 30, 15; right of it is a quarter turn.
    expect(turned(place(), { x: 100, y: 15 }).rotate).toBe(90);
    expect(turned(place(), { x: 100, y: 18 }, 15).rotate).toBe(90);
    expect(turned(place(), { x: 100, y: 25 }, 15).rotate).toBe(105);
    expect(turned(place(), { x: 30, y: 100 }).rotate).toBe(180);
  });

  it("sizes around the middle and centres on a point", () => {
    expect(sizedAround(place(), { w: 64, h: 40 })).toMatchObject({ x: -2, y: -5, width: 64, height: 40 });
    expect(centredOn(place({ width: 20, height: 10 }), { x: 30, y: 15 })).toMatchObject({ x: 20, y: 10 });
  });

  it("the view takes in the box, the comparison and a turned image", () => {
    const b = bounds({ w: 60, h: 30 }, [{ x: -5, y: 0, w: 10, h: 10 }], place({ rotate: 90 }));
    expect(b.x).toBeCloseTo(-5);
    expect(b.y).toBeCloseTo(-15);
    expect(b.h).toBeCloseTo(60);
  });

  it("zooms in steps", () => {
    expect(zoomStep(1, 1)).toBe(2);
    expect(zoomStep(5, -1)).toBe(4);
    expect(zoomStep(16, 1)).toBe(16);
  });

  it("finds an image's numbered set in its folder", () => {
    const item = (path: string): SpriteItem => ({ sprite: { source: "game", owner: "", path }, name: path.split("/").pop()!.replace(".png", ""), width: 1, height: 1 });
    const all = ["sprites/walk10.png", "sprites/walk2.png", "sprites/walk1.png", "ui/walk3.png", "sprites/walker.png"].map(item);
    expect(numbered("walk10")).toEqual({ base: "walk", n: 10 });
    expect(setOf(all[1], all).map((i) => i.name)).toEqual(["walk1", "walk2", "walk10"]);
    expect(setOf(all[4], all)).toEqual([all[4]]);
  });

  it("finds the drawn part of an image", () => {
    // 6 x 4 with pixels drawn at (1,1) to (3,2).
    const a = new Uint8Array(24);
    for (const [x, y] of [[1, 1], [3, 1], [2, 2]]) a[y * 6 + x] = 255;
    a[0] = 10; // nearly see-through: not drawn
    expect(drawnBounds(a, 6, 4)).toEqual({ x: 1, y: 1, w: 3, h: 2, fileW: 6, fileH: 4 });
    expect(drawnBounds(new Uint8Array(24), 6, 4)).toBeNull();
  });

  it("matches the drawn parts", () => {
    // The game's 100x100 image, drawn part 40x60 in the middle, shown in the 100x100 box.
    const game = { x: 30, y: 20, w: 40, h: 60, fileW: 100, fileH: 100 };
    // Your 240x240 file at twice the resolution: drawn part 80x120, off to the right and down.
    const mine = { x: 112, y: 104, w: 80, h: 120, fileW: 240, fileH: 240 };
    const p = matchDrawn(place({ width: 100, height: 100, rotate: 30 }), mine, game, { x: 0, y: 0, w: 100, h: 100 }, true);
    expect(p).toMatchObject({ width: 120, height: 120, rotate: 0 });
    // The drawn parts line up: yours starts at x + 112 / 2 = 30, y + 104 / 2 = 20.
    expect(p.x + 56).toBe(30);
    expect(p.y + 52).toBe(20);
    // Mirrored, the drawn part is on the other side of the picture.
    const m = matchDrawn(place({ flip_x: true }), mine, game, { x: 0, y: 0, w: 100, h: 100 }, true);
    expect(m.x + (240 - 112 - 80) / 2).toBe(30);
    // Without keeping the shape each side is fitted on its own.
    const wide = { ...mine, w: 160 };
    const free = matchDrawn(place(), wide, game, { x: 0, y: 0, w: 100, h: 100 }, false);
    expect(free).toMatchObject({ width: 60, height: 120 });
  });

  it("guesses a file drawn at a whole multiple of the game's size", () => {
    expect(guessFileScale({ w: 200, h: 200 }, { w: 100, h: 100 })).toBe(2);
    expect(guessFileScale({ w: 120, h: 91 }, { w: 40, h: 30 })).toBe(3);
    expect(guessFileScale({ w: 240, h: 240 }, { w: 100, h: 100 })).toBe(1);
    expect(guessFileScale({ w: 64, h: 40 }, { w: 60, h: 30 })).toBe(1);
  });
});
