import { describe, expect, it } from "vitest";
import { SOOT_DARKEST, defaultWreckPath, planWreck, sootMarks } from "../../src/lib/engine/wreck";

function block(width: number, height: number, alpha: number) {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) {
    data[i * 4] = 200;
    data[i * 4 + 1] = 180;
    data[i * 4 + 2] = 160;
    data[i * 4 + 3] = alpha;
  }
  return { data, width, height };
}

describe("wreck layout", () => {
  it("is the game's wreck size at the body's scale, the body in the middle", () => {
    // The body drawn twice the game's: the wreck twice the game's wreck.
    const p = planWreck({ width: 80, height: 150 }, { width: 70, height: 140 }, { width: 140, height: 280 }, null, "on", 0, 1);
    expect([p.width, p.height]).toEqual([160, 300]);
    expect(p.body).toEqual({ x: 80, y: 150, width: 140, height: 280, rotate: 0 });
    expect(p.turret).toBeNull();
  });

  it("shrinks a body larger than the wreck to fit, keeping its shape", () => {
    const p = planWreck({ width: 50, height: 100 }, null, { width: 100, height: 100 }, null, "on", 0, 1);
    expect([p.width, p.height]).toEqual([50, 100]);
    expect([p.body.width, p.body.height]).toEqual([50, 50]);
  });

  it("puts the game's turret at the game's scale, a mod's at the body's", () => {
    const husk = { width: 80, height: 150 };
    const body = { width: 70, height: 140 };
    const src = { width: 140, height: 280 };
    const game = planWreck(husk, body, src, { size: { width: 40, height: 60 }, game: true }, "on", 15, 3);
    expect([game.turret?.width, game.turret?.height]).toEqual([80, 120]);
    expect(game.turret?.rotate).toBe(15);
    // On the hull: within a tenth of the body of the middle.
    expect(Math.abs((game.turret?.x ?? 0) - 80)).toBeLessThanOrEqual(7);
    const mine = planWreck(husk, body, src, { size: { width: 40, height: 60 }, game: false }, "on", 15, 3);
    expect([mine.turret?.width, mine.turret?.height]).toEqual([40, 60]);
  });

  it("throws the turret off to one side, inside the box, or leaves it out", () => {
    const t = { size: { width: 30, height: 30 }, game: false };
    for (let seed = 1; seed < 20; seed++) {
      const p = planWreck({ width: 100, height: 100 }, null, { width: 60, height: 60 }, t, "off", 0, seed);
      const tr = p.turret!;
      expect(Math.abs(tr.x - 50)).toBeGreaterThan(20);
      expect(tr.x - tr.width / 2).toBeGreaterThanOrEqual(0);
      expect(tr.x + tr.width / 2).toBeLessThanOrEqual(100);
      expect(Math.abs(tr.rotate)).toBeGreaterThanOrEqual(20);
    }
    expect(planWreck({ width: 100, height: 100 }, null, { width: 60, height: 60 }, t, "none", 0, 1).turret).toBeNull();
  });

  it("the same seed lays it out the same", () => {
    const t = { size: { width: 30, height: 30 }, game: false };
    const a = planWreck({ width: 100, height: 100 }, null, { width: 60, height: 60 }, t, "off", 5, 9);
    const b = planWreck({ width: 100, height: 100 }, null, { width: 60, height: 60 }, t, "off", 5, 9);
    expect(a).toEqual(b);
  });
});

describe("soot marks", () => {
  it("darkens round marks, darkest in the middle, never lighter", () => {
    const p = block(60, 60, 255);
    sootMarks(p, 1, 4);
    let darker = 0;
    let darkest = 255;
    for (let i = 0; i < 60 * 60; i++) {
      const r = p.data[i * 4];
      expect(r).toBeLessThanOrEqual(200);
      if (r < 200) darker++;
      darkest = Math.min(darkest, r);
      expect(p.data[i * 4 + 3]).toBe(255);
    }
    expect(darker).toBeGreaterThan(50);
    expect(darkest).toBeGreaterThanOrEqual(Math.floor(200 * SOOT_DARKEST));
    expect(darkest).toBeLessThan(140);
  });

  it("leaves see-through pixels and a zero amount alone", () => {
    const clear = block(30, 30, 0);
    sootMarks(clear, 1, 2);
    expect(clear.data[0]).toBe(200);
    const none = block(30, 30, 255);
    sootMarks(none, 0, 2);
    expect(Array.from(none.data.slice(0, 4))).toEqual([200, 180, 160, 255]);
  });
});

describe("wreck file", () => {
  it("goes beside the body, or in vehicles/<tag>", () => {
    expect(defaultWreckPath("vehicles/t34/body.png", "sherman")).toBe("vehicles/t34/wreck.png");
    expect(defaultWreckPath("vehicles\\t34\\body.png", "sherman")).toBe("vehicles/t34/wreck.png");
    expect(defaultWreckPath(null, "m20")).toBe("vehicles/m20/wreck.png");
    expect(defaultWreckPath("assets/sprites/shermanBody.png", "sherman", "qm", "sprites/sherman_husk.png")).toBe("assets/sprites/sherman_husk.png");
    // The m20 leaves the greyHound's wreck: no own husk to replace.
    expect(defaultWreckPath("assets/sprites/m20Body.png", "m20", "qm", null)).toBe("vehicles/m20/wreck.png");
    expect(defaultWreckPath("assets/sprites/shermanBody.png", "sherman", "faction", "sprites/sherman_husk.png")).toBe("vehicles/sherman/wreck.png");
  });
});
