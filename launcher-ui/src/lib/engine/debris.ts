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

/** Each planned piece cut out of the image, as a PNG data URL. A piece turns at random, as debris lies. */
export function cutPieces(img: CanvasImageSource, plans: PiecePlan[]): string[] {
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
    return c.toDataURL("image/png");
  });
}

/** The image's folder and "debris", the file name the pieces get before their number. */
export function defaultPrefix(path: string | null | undefined, tag: string): string {
  const slash = path ? path.replace(/\\/g, "/").lastIndexOf("/") : -1;
  const dir = path && slash >= 0 ? path.replace(/\\/g, "/").slice(0, slash) : `vehicles/${tag}`;
  return `${dir}/debris`;
}

/** The vehicle an image's game name is of: `shermanBody` and `sherman_husk` are the sherman's. */
export function vehicleOf(global: string | null | undefined, vehicles: string[]): string | null {
  if (!global) return null;
  const sorted = [...vehicles].sort((a, b) => b.length - a.length);
  return sorted.find((t) => global === t || global.startsWith(t + "_") || /^[A-Z]/.test(global.slice(t.length)) && global.startsWith(t)) ?? null;
}
