import { describe, expect, it } from "vitest";
import { DEFAULT_CRATER, planCrater } from "../../src/lib/engine/crater";

const at2x = { width: 402, height: 384, ...DEFAULT_CRATER };
const dist = (p: { x: number; y: number }, cx: number, cy: number) => Math.hypot(p.x - cx, p.y - cy);

describe("crater plan", () => {
  it("is the same for the same seed, and another for another", () => {
    expect(planCrater(at2x, 3)).toEqual(planCrater(at2x, 3));
    expect(planCrater(at2x, 3)).not.toEqual(planCrater(at2x, 4));
  });

  it("keeps everything inside the picture", () => {
    for (const seed of [1, 2, 3, 4, 5]) {
      const p = planCrater({ ...at2x, reach: 1, stones: 60 }, seed);
      const inside = (q: { x: number; y: number }, r = 0) =>
        q.x - r >= 0 && q.y - r >= 0 && q.x + r <= p.width && q.y + r <= p.height;
      expect(p.splash.every((q) => inside(q))).toBe(true);
      expect(p.stones.every((s) => inside(s, s.r))).toBe(true);
    }
  });

  it("throws out as many spikes as asked, reaching further with more reach", () => {
    const p = planCrater({ ...at2x, spikes: 10 }, 1);
    expect(p.splash.filter((q) => q.tip)).toHaveLength(10);
    const far = (reach: number) => {
      const q = planCrater({ ...at2x, reach }, 1);
      return Math.max(...q.splash.filter((t) => t.tip).map((t) => dist(t, q.cx, q.cy)));
    };
    expect(far(1)).toBeGreaterThan(far(0.3));
    // No reach: a round splash, tips at the body's edge.
    expect(far(0)).toBeLessThan(planCrater(at2x, 1).radius * 0.5);
  });

  it("puts the floor inside the splash's middle, and the stones asked for", () => {
    const p = planCrater({ ...at2x, stones: 7 }, 2);
    expect(Math.max(...p.floor.map((q) => dist(q, p.cx, p.cy)))).toBeLessThan(p.radius * 0.45);
    expect(p.stones).toHaveLength(7);
    expect(planCrater({ ...at2x, floor: 0 }, 2).holes).toHaveLength(0);
  });
});
