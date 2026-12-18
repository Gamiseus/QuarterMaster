/**
 * The debris maker's cutting: jagged pieces taken out of a vehicle's body or wreck image,
 * sized like the game's debris for that vehicle, as a start for an artist. The geometry is
 * plain functions (tested); the cutting draws on canvases.
 */

export interface PieceSize {
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

/** A piece to cut: where its middle sits in the source image, its size and its outline. */
export interface PiecePlan {
  x: number;
  y: number;
  width: number;
  height: number;
  /** Its outline, around (0, 0) to (width, height). */
  outline: Point[];
}

/** A repeatable random number from 0 to 1 (mulberry32), so a seed always cuts the same pieces. */
export function seeded(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/**
 * The pieces' sizes for a source image: the game's pieces, scaled as the source is to the
 * game's body (1 without one), `count` of them (the game's sizes again from the first when
 * more), at least 4 pixels a side and no bigger than the source.
 */
export function pieceSizes(game: PieceSize[], body: PieceSize | null, source: PieceSize, count: number): PieceSize[] {
  if (game.length === 0 || count <= 0) return [];
  const k = body && body.width > 0 && body.height > 0 ? Math.sqrt((source.width * source.height) / (body.width * body.height)) : 1;
  const out: PieceSize[] = [];
  for (let i = 0; i < count; i++) {
    const g = game[i % game.length];
    out.push({
      width: Math.max(4, Math.min(source.width, Math.round(g.width * k))),
      height: Math.max(4, Math.min(source.height, Math.round(g.height * k))),
    });
  }
  return out;
}

/**
 * A jagged outline inside a width x height box: points around an ellipse, each pushed in by
 * up to `roughness` (0 to 1) of the way to the middle, with a few deep notches as torn metal has.
 */
export function jaggedOutline(width: number, height: number, roughness: number, rnd: () => number): Point[] {
  const r = Math.max(0, Math.min(1, roughness));
  const points = 10 + Math.round(rnd() * 8);
  const cx = width / 2;
  const cy = height / 2;
  const out: Point[] = [];
  for (let i = 0; i < points; i++) {
    const a = (i / points) * Math.PI * 2 + (rnd() - 0.5) * (Math.PI / points);
    let reach = 1 - r * rnd() * 0.6;
    if (rnd() < r * 0.25) reach *= 0.45;
    // A square-ish shape: corners reach the box, the sides bulge.
    const c = Math.cos(a);
    const s = Math.sin(a);
    const m = Math.max(Math.abs(c), Math.abs(s)) || 1;
    out.push({ x: cx + ((c / m) * reach * width) / 2, y: cy + ((s / m) * reach * height) / 2 });
  }
  return out.map((p) => ({ x: Math.max(0, Math.min(width, p.x)), y: Math.max(0, Math.min(height, p.y)) }));
}

/**
 * Where each piece is cut from: a random spot whose middle is drawn (`solid(x, y)` says
 * whether a pixel is not see-through), inside the image, tried a few times before any spot.
 */
export function planPieces(
  sizes: PieceSize[],
  source: PieceSize,
  roughness: number,
  seed: number,
  solid: (x: number, y: number) => boolean,
): PiecePlan[] {
  const rnd = seeded(seed);
  return sizes.map((s) => {
    let x = source.width / 2;
    let y = source.height / 2;
    for (let tries = 0; tries < 30; tries++) {
      const px = s.width / 2 + rnd() * Math.max(0, source.width - s.width);
      const py = s.height / 2 + rnd() * Math.max(0, source.height - s.height);
      x = px;
      y = py;
      if (solid(Math.floor(px), Math.floor(py))) break;
    }
    return { x, y, width: s.width, height: s.height, outline: jaggedOutline(s.width, s.height, roughness, rnd) };
  });
}

/** The image's pixels' see-through-ness, for planPieces: a pixel is solid above alpha 32. */
export function solidOf(img: CanvasImageSource, width: number, height: number): (x: number, y: number) => boolean {
  const c = document.createElement("canvas");
  c.width = width;
  c.height = height;
  const ctx = c.getContext("2d");
  if (!ctx) return () => true;
  ctx.drawImage(img, 0, 0);
  const data = ctx.getImageData(0, 0, width, height).data;
  return (x, y) => x >= 0 && y >= 0 && x < width && y < height && data[(y * width + x) * 4 + 3] > 32;
}

/** How a piece is finished to look like the game's debris. */
export interface Finish {
  /** Darker, with a brown scorch toward the middle. */
  burnt: boolean;
  /** A dark outline this many pixels wide (0 to 3; 0 for none), inside the piece's edge. */
  ink: number;
}

/** RGBA pixels, as an ImageData has them. */
export interface Pixels {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

/** The game's debris: near-black ink and a burnt brown, as its pieces are drawn. */
export const INK: [number, number, number] = [0x11, 0x10, 0x0e];
export const SCORCH: [number, number, number] = [0x5e, 0x30, 0x16];
/** A burnt piece keeps this share of its colour, before the scorch. */
export const BURNT_DARKEN = 0.6;
/** The scorch's strength in the middle of a piece, fading to none at its edge. */
export const SCORCH_STRENGTH = 0.4;

/** A pixel counts as part of the piece above alpha 32, as solidOf has it. */
const SOLID = 32;

/**
 * A cut piece finished in place: burnt (each colour darkened, then tinted toward the scorch
 * brown by up to SCORCH_STRENGTH in the middle, fading out toward the edge), then inked (each
 * pixel of the piece within `ink` pixels of a see-through one or the image's edge turns the ink
 * colour, fully opaque). See-through pixels stay as they are.
 */
export function finishPiece(p: Pixels, finish: Finish): void {
  const { data, width: w, height: h } = p;
  const solid = (x: number, y: number) => x >= 0 && y >= 0 && x < w && y < h && data[(y * w + x) * 4 + 3] > SOLID;
  if (finish.burnt) {
    const cx = (w - 1) / 2;
    const cy = (h - 1) / 2;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const i = (y * w + x) * 4;
        if (data[i + 3] === 0) continue;
        const dx = cx > 0 ? (x - cx) / (cx + 0.5) : 0;
        const dy = cy > 0 ? (y - cy) / (cy + 0.5) : 0;
        const t = SCORCH_STRENGTH * Math.max(0, 1 - Math.sqrt(dx * dx + dy * dy));
        for (let c = 0; c < 3; c++) {
          data[i + c] = Math.round(data[i + c] * BURNT_DARKEN * (1 - t) + SCORCH[c] * t);
        }
      }
    }
  }
  const r = Math.max(0, Math.min(3, Math.round(finish.ink)));
  if (r > 0) {
    // Which pixels are edge, all decided before any is inked.
    const edge: number[] = [];
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        if (!solid(x, y)) continue;
        let near = false;
        for (let oy = -r; oy <= r && !near; oy++) {
          for (let ox = -r; ox <= r && !near; ox++) {
            if (ox * ox + oy * oy > r * r) continue;
            if (!solid(x + ox, y + oy)) near = true;
          }
        }
        if (near) edge.push(y * w + x);
      }
    }
    for (const k of edge) {
      const i = k * 4;
      data[i] = INK[0];
      data[i + 1] = INK[1];
      data[i + 2] = INK[2];
      data[i + 3] = 255;
    }
  }
}

/**
 * Each planned piece cut out of the image, as a PNG data URL, finished as `finish` says (cut
 * clean without it). A piece turns at random, as debris lies.
 */
export function cutPieces(img: CanvasImageSource, plans: PiecePlan[], finish?: Finish): string[] {
  return plans.map((p) => {
    const c = document.createElement("canvas");
    c.width = p.width;
    c.height = p.height;
    const ctx = c.getContext("2d");
    if (!ctx) return "";
    ctx.beginPath();
    p.outline.forEach((pt, i) => (i === 0 ? ctx.moveTo(pt.x, pt.y) : ctx.lineTo(pt.x, pt.y)));
    ctx.closePath();
    ctx.clip();
    ctx.drawImage(img, -(p.x - p.width / 2), -(p.y - p.height / 2));
    if (finish && (finish.burnt || finish.ink > 0)) {
      const px = ctx.getImageData(0, 0, p.width, p.height);
      finishPiece(px, finish);
      ctx.putImageData(px, 0, 0);
    }
    return c.toDataURL("image/png");
  });
}

/**
 * The file name the pieces get before their number. A body that replaces the game's image from
 * assets/ (target "qm") gets the game's file names (`files`, `sprites/sherman_debris`), which
 * replace its pieces; any other body its folder and "debris", in a folder of the vehicle's own
 * when the body is under assets/ (where every image is also loaded by its own name).
 */
export function defaultPrefix(path: string | null | undefined, tag: string, target?: string | null, files = `sprites/${tag}_debris`): string {
  if (target === "qm") return `assets/${files}`;
  return `${ownFolder(path, tag)}/debris`;
}

/** The image's folder, or `vehicles/<tag>` when it has none or is under assets/. */
export function ownFolder(path: string | null | undefined, tag: string): string {
  const p = path ? path.replace(/\\/g, "/") : "";
  const slash = p.lastIndexOf("/");
  return slash >= 0 && !/^assets\//i.test(p) ? p.slice(0, slash) : `vehicles/${tag}`;
}

/** The vehicle an image's game name is of: `shermanBody` and `sherman_husk` are the sherman's. */
export function vehicleOf(global: string | null | undefined, vehicles: string[]): string | null {
  if (!global) return null;
  const sorted = [...vehicles].sort((a, b) => b.length - a.length);
  return sorted.find((t) => global === t || global.startsWith(t + "_") || /^[A-Z]/.test(global.slice(t.length)) && global.startsWith(t)) ?? null;
}
