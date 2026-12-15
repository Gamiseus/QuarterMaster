import { describe, expect, it } from "vitest";
import type { VehicleTurret } from "../../src/lib/bindings";
import { arcPath, cleanDef, degreesFrom, facing, into, numOf, pairOf, poseTurrets, rad, shows, turn, withinArc } from "../../src/lib/engine/vehicle";

function turret(id: string, parent: string, more: Partial<VehicleTurret> = {}): VehicleTurret {
  return {
    id,
    parent,
    image: null,
    size: null,
    offset: [0, 0],
    pivot: [0, 0],
    facing: 0,
    aims: "parent",
    arc: null,
    turn_rate: 120,
    range: 600,
    targets: "any",
    layer: "above_turret",
    when: "always",
    gun: null,
    ...more,
  };
}

// The wiki's Sherman: a cupola on the game's turret that aims within 120 degrees either side,
// a machine gun on the cupola, and a bow gun facing back on the body. The same numbers are
// checked against vehicles_runtime.lua (runtime_tests.rs, turret_poses_match_the_launcher).
const SHERMAN = [
  turret("cupola", "turret", { offset: [15, -20], aims: "target", arc: [-120, 120] }),
  turret("mg", "cupola", { offset: [0, 10] }),
  turret("bow", "body", { offset: [20, 58], facing: 180, layer: "above_body" }),
];

describe("turret poses", () => {
  it("sit at their offset from the parent's pivot, turned with it", () => {
    const p = poseTurrets(SHERMAN, { body: 0, turret: rad(90), turned: { cupola: rad(30) } });
    expect(p.cupola.x).toBeCloseTo(20);
    expect(p.cupola.y).toBeCloseTo(15);
    expect(p.cupola.rest).toBeCloseTo(rad(90));
    expect(p.cupola.a).toBeCloseTo(rad(120));
    // The gun rides on the cupola, turned with it.
    expect(p.mg.x).toBeCloseTo(20 - 10 * Math.sin(rad(120)));
    expect(p.mg.y).toBeCloseTo(15 + 10 * Math.cos(rad(120)));
    expect(p.mg.a).toBeCloseTo(rad(120));
    // The bow gun turns with the body, facing back.
    expect([p.bow.x, p.bow.y]).toEqual([20, 58]);
    expect(p.bow.a).toBeCloseTo(Math.PI);
  });

  it("keep an aiming turret inside its arc; one that points with its parent never turns", () => {
    expect(withinArc(SHERMAN[0], rad(150))).toBeCloseTo(rad(120));
    expect(withinArc(SHERMAN[0], rad(-150))).toBeCloseTo(rad(-120));
    expect(withinArc(SHERMAN[1], rad(40))).toBe(0);
    expect(withinArc(turret("free", "body", { aims: "target" }), rad(200))).toBeCloseTo(rad(200));
  });

  it("face down the screen at 0, as the game's images do", () => {
    expect(facing(0).y).toBeCloseTo(1);
    expect(facing(rad(90)).x).toBeCloseTo(-1);
  });

  it("draw an arc as a wedge from rest, a full circle without one", () => {
    expect(arcPath(0, 0, 0, [-90, 90], 10)).toBe("M 0 0 L 10 0 A 10 10 0 0 1 -10 0 Z");
    expect(arcPath(0, 0, 0, null, 10)).toContain("a 10 10 0 1 0 20 0");
  });

  it("show crew and overlays as the vehicle is set", () => {
    const crew = { driver: true, gunner: false, passengers: false, moving: true, firing: false };
    expect(shows("driver", crew)).toBe(true);
    expect(shows("manned", crew)).toBe(false);
    expect(shows("unmanned", crew)).toBe(true);
    expect(shows("stopped", crew)).toBe(false);
    expect(shows("always", crew)).toBe(true);
  });
});

describe("the editor's numbers", () => {
  it("takes a point on the drawing back into a turret's frame, as turn puts it there", () => {
    const a = rad(-90);
    const p = turn(10, 5, a, 27, -14);
    expect(into(10, 5, a, p.x, p.y)).toEqual([27, -14]);
  });

  it("measures an arc's end from where the turret rests, clockwise", () => {
    // Resting facing down the screen (0): a point to its right is a quarter turn counterclockwise.
    expect(degreesFrom(0, 0, 0, 0, 100)).toBe(0);
    expect(degreesFrom(0, 0, 0, -100, 0)).toBe(90);
    expect(degreesFrom(0, 0, 0, 100, 0)).toBe(-90);
    expect(degreesFrom(0, 0, rad(90), -100, 0)).toBe(0);
  });

  it("unsets a pair once both halves are empty or 0", () => {
    expect(pairOf("5", undefined, 0)).toEqual([5, 0]);
    expect(pairOf("", [5, 3], 0)).toEqual([0, 3]);
    expect(pairOf("", [5, 0], 0)).toBeNull();
    expect(pairOf("", undefined, 1)).toBeNull();
  });

  it("writes only the keys that are set", () => {
    expect(cleanDef({ id: "a", range: null, gun: { cone: null } })).toEqual({ id: "a", gun: {} });
    expect(numOf(" 12 ")).toBe(12);
    expect(numOf("x")).toBeNull();
  });
});
