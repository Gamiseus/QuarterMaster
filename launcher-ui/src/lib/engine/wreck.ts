/**
 * The wreck maker: a burnt wreck drawn from a vehicle's body (and turret) image, at the size
 * of the game's wreck for that vehicle, as a start for an artist. The layout and the soot are
 * plain functions (tested); the drawing is on a canvas.
 */

import { finishPiece, ownFolder, seeded, type Finish, type Pixels } from "./debris";

export interface Size {
  width: number;
  height: number;
}

/** A picture placed on the wreck: its middle, its size and its turn in degrees, clockwise. */
export interface Placed {
  x: number;
  y: number;
  width: number;
  height: number;
  rotate: number;
}

export interface WreckPlan {
  width: number;
  height: number;
  body: Placed;
  turret: Placed | null;
}

/** Where the turret ends up: on the hull, turned; blown off beside it; or gone. */
export type TurretLies = "on" | "off" | "none";

export interface TurretSource {
  size: Size;
  /** The game's turret: drawn at the game's scale times the body's; a mod's at the body's. */
  game: boolean;
}

/**
 * The wreck's layout. The wreck is the game's wreck size times the source body's scale over
 * the game's body (1 without one), so a body drawn twice the game's size makes a wreck twice
 * the game's. The body is drawn in the middle, shrunk to fit if it is larger. The turret sits
 * near the middle turned by `turn` degrees, or lies off the hull to one side.
 */
export function planWreck(
  husk: Size,
  gameBody: Size | null,
  source: Size,
  turret: TurretSource | null,
  lies: TurretLies,
  turn: number,
  seed: number,
): WreckPlan {
  const k =
    gameBody && gameBody.width > 0 && gameBody.height > 0
      ? Math.sqrt((source.width * source.height) / (gameBody.width * gameBody.height))
      : 1;
  const width = Math.max(1, Math.round(husk.width * k));
  const height = Math.max(1, Math.round(husk.height * k));
  const fit = Math.min(1, width / Math.max(1, source.width), height / Math.max(1, source.height));
  const body: Placed = { x: width / 2, y: height / 2, width: source.width * fit, height: source.height * fit, rotate: 0 };
  if (!turret || lies === "none") return { width, height, body, turret: null };
  const rnd = seeded(seed);
  const tk = (turret.game ? k : 1) * fit;
  const tw = turret.size.width * tk;
  const th = turret.size.height * tk;
  let x = width / 2;
  let y = height / 2;
  let rotate = turn;
  if (lies === "on") {
    // Knocked a little off its ring.
    x += (rnd() - 0.5) * body.width * 0.1;
    y += (rnd() - 0.5) * body.height * 0.1;
  } else {
    // Thrown off to one side, half on the ground, kept inside the wreck's box.
    const side = rnd() < 0.5 ? -1 : 1;
    x += side * (body.width / 2 + tw / 4);
    y += (rnd() - 0.5) * body.height * 0.4;
    rotate += side * (20 + rnd() * 40);
    x = Math.max(tw / 2, Math.min(width - tw / 2, x));
    y = Math.max(th / 2, Math.min(height - th / 2, y));
  }
  return { width, height, body, turret: { x, y, width: tw, height: th, rotate } };
}

/** The soot's darkest: a pixel in the middle of a mark keeps this share of its colour. */
export const SOOT_DARKEST = 0.35;

/**
 * Scorch marks: `amount` (0 to 1) times 8 dark round marks at repeatable random spots on the
 * drawn part of the picture, each darkest in its middle and fading to nothing at its edge.
 * See-through pixels stay as they are.
 */
export function sootMarks(p: Pixels, amount: number, seed: number): void {
  const { data, width: w, height: h } = p;
  const n = Math.round(Math.max(0, Math.min(1, amount)) * 8);
  if (n === 0 || w === 0 || h === 0) return;
  const rnd = seeded(seed * 7919 + 13);
  const small = Math.min(w, h);
  for (let m = 0; m < n; m++) {
    let cx = w / 2;
    let cy = h / 2;
    for (let tries = 0; tries < 30; tries++) {
      cx = rnd() * w;
      cy = rnd() * h;
      if (data[(Math.floor(cy) * w + Math.floor(cx)) * 4 + 3] > 32) break;
    }
    const r = small * (0.08 + rnd() * 0.12);
    const x0 = Math.max(0, Math.floor(cx - r));
    const x1 = Math.min(w - 1, Math.ceil(cx + r));
    const y0 = Math.max(0, Math.floor(cy - r));
    const y1 = Math.min(h - 1, Math.ceil(cy + r));
    for (let y = y0; y <= y1; y++) {
      for (let x = x0; x <= x1; x++) {
        const d = Math.hypot(x - cx, y - cy) / r;
        if (d >= 1) continue;
        const i = (y * w + x) * 4;
        if (data[i + 3] === 0) continue;
        const keep = 1 - (1 - SOOT_DARKEST) * (1 - d);
        for (let c = 0; c < 3; c++) data[i + c] = Math.round(data[i + c] * keep);
      }
    }
  }
}

export interface WreckFinish extends Finish {
  /** Scorch marks, 0 to 1. */
  soot: number;
}

function drawPlaced(ctx: CanvasRenderingContext2D, img: CanvasImageSource, p: Placed) {
  ctx.save();
  ctx.translate(p.x, p.y);
  ctx.rotate((p.rotate * Math.PI) / 180);
  ctx.drawImage(img, -p.width / 2, -p.height / 2, p.width, p.height);
  ctx.restore();
}

/** The wreck drawn as planned and finished: scorch marks, then burnt and inked as debris is. */
export function drawWreck(
  body: CanvasImageSource,
  turret: CanvasImageSource | null,
  plan: WreckPlan,
  finish: WreckFinish,
  seed: number,
): string {
  const c = document.createElement("canvas");
  c.width = plan.width;
  c.height = plan.height;
  const ctx = c.getContext("2d");
  if (!ctx) return "";
  drawPlaced(ctx, body, plan.body);
  if (turret && plan.turret) drawPlaced(ctx, turret, plan.turret);
  const px = ctx.getImageData(0, 0, plan.width, plan.height);
  sootMarks(px, finish.soot, seed);
  finishPiece(px, finish);
  ctx.putImageData(px, 0, 0);
  return c.toDataURL("image/png");
}

/**
 * The file the wreck is saved as. A body that replaces the game's image from assets/ (target
 * "qm") gets the game's file for the vehicle's own wreck (`husk`, `sprites/sherman_husk.png`),
 * which replaces it; any other body, or a vehicle that leaves another's wreck (no `husk`), its
 * folder and "wreck.png", as `ownFolder` picks it.
 */
export function defaultWreckPath(path: string | null | undefined, tag: string, target?: string | null, husk?: string | null): string {
  if (target === "qm" && husk) return `assets/${husk}`;
  return `${ownFolder(path, tag)}/wreck.png`;
}
