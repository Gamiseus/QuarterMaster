import { describe, expect, it } from "vitest";
import {
  BURNT_DARKEN,
  INK,
  SCORCH,
  SCORCH_STRENGTH,
  defaultPrefix,
  finishPiece,
  jaggedOutline,
  pieceSizes,
  planPieces,
  seeded,
  vehicleOf,
} from "../../src/lib/engine/debris";

/** A width x height image, all one colour, with a see-through border `pad` pixels wide. */
function solidBlock(width: number, height: number, pad: number, rgb: [number, number, number]) {
  const data = new Uint8ClampedArray(width * height * 4);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const i = (y * width + x) * 4;
      const inside = x >= pad && y >= pad && x < width - pad && y < height - pad;
      data[i] = rgb[0];
      data[i + 1] = rgb[1];
      data[i + 2] = rgb[2];
      data[i + 3] = inside ? 255 : 0;
    }
  }
  return { data, width, height };
}

const px = (p: { data: Uint8ClampedArray; width: number }, x: number, y: number) => {
  const i = (y * p.width + x) * 4;
  return [p.data[i], p.data[i + 1], p.data[i + 2], p.data[i + 3]];
};

describe("debris finish", () => {
  it("burns: darker everywhere, scorched toward the middle", () => {
    const p = solidBlock(21, 21, 0, [200, 200, 200]);
    finishPiece(p, { burnt: true, ink: 0 });
    // The middle: darkened, then the full scorch.
    const mid = px(p, 10, 10);
    const t = SCORCH_STRENGTH;
    expect(mid.slice(0, 3)).toEqual([0, 1, 2].map((c) => Math.round(200 * BURNT_DARKEN * (1 - t) + SCORCH[c] * t)));
    // A corner: darkened only.
    expect(px(p, 0, 0).slice(0, 3)).toEqual([120, 120, 120]);
    // Redder in the middle than at the edge, and never lighter than the corner's darkening.
    expect(mid[0] - mid[2]).toBeGreaterThan(0);
    expect(px(p, 10, 0)[0]).toBeLessThanOrEqual(200);
    expect(mid[3]).toBe(255);
  });

  it("inks the edge 1 to 3 pixels wide, inside the piece", () => {
    for (const ink of [1, 2, 3]) {
      const p = solidBlock(20, 20, 4, [200, 180, 160]);
      finishPiece(p, { burnt: false, ink });
      // The edge row of the piece and `ink` rows in are ink; the next one is not.
      for (let k = 0; k < ink; k++) expect(px(p, 10, 4 + k)).toEqual([...INK, 255]);
      expect(px(p, 10, 4 + ink)).toEqual([200, 180, 160, 255]);
      // Outside stays see-through.
      expect(px(p, 10, 2)[3]).toBe(0);
    }
  });

  it("inks a piece that fills its image at the image's edge", () => {
    const p = solidBlock(6, 6, 0, [50, 60, 70]);
    finishPiece(p, { burnt: false, ink: 1 });
    expect(px(p, 0, 3)).toEqual([...INK, 255]);
    expect(px(p, 3, 3)).toEqual([50, 60, 70, 255]);
  });

  it("leaves a piece as cut with neither", () => {
    const p = solidBlock(8, 8, 2, [10, 20, 30]);
    const before = Array.from(p.data);
    finishPiece(p, { burnt: false, ink: 0 });
    expect(Array.from(p.data)).toEqual(before);
  });
});

describe("debris maker", () => {
  it("sizes pieces as the game's, scaled to the source", () => {
    const game = [
      { width: 77, height: 64 },
      { width: 10, height: 2 },
    ];
    // A source twice the game's body each way: twice the size, at least 4 a side.
    const sizes = pieceSizes(game, { width: 100, height: 200 }, { width: 200, height: 400 }, 3);
    expect(sizes).toEqual([
      { width: 154, height: 128 },
      { width: 20, height: 4 },
      { width: 154, height: 128 },
    ]);
    expect(pieceSizes([], null, { width: 10, height: 10 }, 3)).toEqual([]);
    // Never bigger than the source.
    expect(pieceSizes([{ width: 500, height: 500 }], null, { width: 40, height: 30 }, 1)).toEqual([{ width: 40, height: 30 }]);
  });

  it("keeps an outline inside its box", () => {
    const pts = jaggedOutline(50, 20, 1, seeded(3));
    expect(pts.length).toBeGreaterThanOrEqual(10);
    for (const p of pts) {
      expect(p.x).toBeGreaterThanOrEqual(0);
      expect(p.x).toBeLessThanOrEqual(50);
      expect(p.y).toBeGreaterThanOrEqual(0);
      expect(p.y).toBeLessThanOrEqual(20);
    }
  });

  it("cuts from drawn pixels", () => {
    // Only the right half is drawn.
    const plans = planPieces([{ width: 10, height: 10 }], { width: 100, height: 100 }, 0.5, 1, (x) => x >= 50);
    expect(plans[0].x).toBeGreaterThanOrEqual(50);
  });

  it("names the files and finds the vehicle", () => {
    expect(defaultPrefix("vehicles/t34/body.png", "sherman")).toBe("vehicles/t34/debris");
    expect(defaultPrefix(null, "sherman")).toBe("vehicles/sherman/debris");
    // A body in place of the game's under assets/: the game's file names, which replace its pieces.
    expect(defaultPrefix("assets/sprites/shermanBody.png", "sherman", "qm")).toBe("assets/sprites/sherman_debris");
    expect(defaultPrefix("assets/sprites/m5Body.png", "m5", "qm", "sprites/m5_debris_")).toBe("assets/sprites/m5_debris_");
    // Anything else under assets/ would be loaded as new images: a folder of the vehicle's own.
    expect(defaultPrefix("assets/sprites/shermanBody.png", "sherman", "faction")).toBe("vehicles/sherman/debris");
    const vehicles = ["sherman", "sdkfz2", "sdkfz222", "m10"];
    expect(vehicleOf("shermanBody", vehicles)).toBe("sherman");
    expect(vehicleOf("sherman_husk", vehicles)).toBe("sherman");
    expect(vehicleOf("sdkfz222Body", vehicles)).toBe("sdkfz222");
    expect(vehicleOf("sdkfz2Turret", vehicles)).toBe("sdkfz2");
    expect(vehicleOf("allied_idle", vehicles)).toBe(null);
  });
});
