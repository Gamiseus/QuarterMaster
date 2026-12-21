// The map preview's drawing: the game's own draws (MapPreview, recorded from its drawState0)
// replayed on a canvas. Each draw is an image's box under a matrix, as LOVE draws it: the
// picture fills the box (a mod's picture at its place in the game's box), tinted by the colour
// the game set, added when it drew with the "add" blend.

import type { MapDraw, MapImage, MapPreview, MapShape } from "../bindings";

/** The game's screen: the backdrop is drawn under each one. */
export const SCREEN_W = 1280;
export const SCREEN_H = 720;

export type Matrix = [number, number, number, number, number, number];

/** p then q: a point goes through q first. */
export function mul(p: Matrix, q: Matrix): Matrix {
  return [
    p[0] * q[0] + p[2] * q[1],
    p[1] * q[0] + p[3] * q[1],
    p[0] * q[2] + p[2] * q[3],
    p[1] * q[2] + p[3] * q[3],
    p[0] * q[4] + p[2] * q[5] + p[4],
    p[1] * q[4] + p[3] * q[5] + p[5],
  ];
}

/** The x range a box (0..w, 0..h) covers under `m`: what the canvas checks before drawing it. */
export function spanX(m: Matrix, w: number, h: number): [number, number] {
  const xs = [m[4], m[0] * w + m[4], m[2] * h + m[4], m[0] * w + m[2] * h + m[4]];
  return [Math.min(...xs), Math.max(...xs)];
}

/** The y range a draw of a w by h box covers under the matrix m. */
export function spanY(m: Matrix, w: number, h: number): [number, number] {
  const ys = [m[5], m[1] * w + m[5], m[3] * h + m[5], m[1] * w + m[3] * h + m[5]];
  return [Math.min(...ys), Math.max(...ys)];
}

/** The map's height: the game's 720, or a map type's own. */
export const heightOf = (p: MapPreview) => (p.height > 0 ? p.height : SCREEN_H);

/** How far the map reaches: past the battle's end and every draw. */
export function mapWidth(p: MapPreview, images: Map<number, MapImage>): number {
  let w = p.end_line + SCREEN_W;
  for (const d of p.draws) {
    const i = images.get(d.image);
    if (i) w = Math.max(w, spanX(d.m as Matrix, i.box_width, i.box_height)[1]);
  }
  return Math.ceil(w / SCREEN_W) * SCREEN_W;
}

export interface Prepared {
  draw: MapDraw;
  image: MapImage;
  x0: number;
  x1: number;
  y0: number;
  y1: number;
}

/** The draws with their images and x ranges, those with no picture left out. */
export function prepare(p: MapPreview): { draws: Prepared[]; images: Map<number, MapImage>; width: number } {
  const images = new Map(p.images.map((i) => [i.id, i]));
  const draws: Prepared[] = [];
  for (const d of p.draws) {
    const image = images.get(d.image);
    if (!image?.picture) continue;
    const w = d.quad ? d.quad[2] : image.box_width;
    const h = d.quad ? d.quad[3] : image.box_height;
    const [x0, x1] = spanX(d.m as Matrix, w, h);
    const [y0, y1] = spanY(d.m as Matrix, w, h);
    draws.push({ draw: d, image, x0, x1, y0, y1 });
  }
  return { draws, images, width: mapWidth(p, images) };
}

const tinted = new Map<string, HTMLCanvasElement>();

/** A picture multiplied by a colour (its alpha kept), made once. */
function tint(key: string, img: CanvasImageSource & { width: number; height: number }, r: number, g: number, b: number): CanvasImageSource {
  const k = `${key}|${r.toFixed(2)},${g.toFixed(2)},${b.toFixed(2)}`;
  let c = tinted.get(k);
  if (!c) {
    c = document.createElement("canvas");
    c.width = Math.max(1, img.width);
    c.height = Math.max(1, img.height);
    const x = c.getContext("2d");
    if (x) {
      x.drawImage(img, 0, 0);
      x.globalCompositeOperation = "multiply";
      x.fillStyle = `rgb(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)})`;
      x.fillRect(0, 0, c.width, c.height);
      x.globalCompositeOperation = "destination-in";
      x.drawImage(img, 0, 0);
    }
    tinted.set(k, c);
  }
  return c;
}

/** Draws a picture in its image's box (0..box) as the game shows it: at its place, turned and
 * mirrored; a quad's part of it at the origin. */
function picture(ctx: CanvasRenderingContext2D, src: CanvasImageSource, nw: number, nh: number, image: MapImage, quad: number[] | null) {
  if (quad) {
    const sx = nw / Math.max(1, image.box_width);
    const sy = nh / Math.max(1, image.box_height);
    ctx.drawImage(src, quad[0] * sx, quad[1] * sy, quad[2] * sx, quad[3] * sy, 0, 0, quad[2], quad[3]);
    return;
  }
  const pl = image.place;
  if (!pl) {
    ctx.drawImage(src, 0, 0, image.box_width, image.box_height);
    return;
  }
  ctx.translate(pl.x + pl.width / 2, pl.y + pl.height / 2);
  if (pl.rotate) ctx.rotate((pl.rotate * Math.PI) / 180);
  if (pl.flip_x || pl.flip_y) ctx.scale(pl.flip_x ? -1 : 1, pl.flip_y ? -1 : 1);
  ctx.drawImage(src, -pl.width / 2, -pl.height / 2, pl.width, pl.height);
}

function shape(ctx: CanvasRenderingContext2D, s: MapShape) {
  const [r, g, b, a] = s.color;
  const css = `rgba(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)}, ${a})`;
  const n = s.nums;
  ctx.beginPath();
  if (s.kind === "rectangle") ctx.rect(n[0], n[1], n[2], n[3]);
  else if (s.kind === "circle") ctx.arc(n[0], n[1], Math.abs(n[2]), 0, Math.PI * 2);
  else if (s.kind === "ellipse") ctx.ellipse(n[0], n[1], Math.abs(n[2]), Math.abs(n[3]), 0, 0, Math.PI * 2);
  else {
    for (let i = 0; i + 1 < n.length; i += 2) {
      if (i === 0) ctx.moveTo(n[i], n[i + 1]);
      else ctx.lineTo(n[i], n[i + 1]);
    }
    if (s.kind === "polygon") ctx.closePath();
  }
  if (s.fill && s.kind !== "line") {
    ctx.fillStyle = css;
    ctx.fill();
  } else {
    ctx.strokeStyle = css;
    ctx.lineWidth = 1;
    ctx.stroke();
  }
}

export interface Loaded {
  img: HTMLImageElement;
  key: string;
}

/** Draws the part of the map from world x `left` and y `top` on, `view` world pixels wide, at
 * `scale` screen pixels per game pixel (`dpr` device pixels each). */
export function render(
  ctx: CanvasRenderingContext2D,
  p: MapPreview,
  prep: { draws: Prepared[] },
  pictures: Map<number, Loaded>,
  left: number,
  top: number,
  view: number,
  scale: number,
  dpr: number,
  screens: boolean,
  night = true,
  /** An image's alpha over its own (the Maps view fades roofs so): 1 unless given. */
  fade?: (img: MapImage) => number,
) {
  const base: Matrix = [scale * dpr, 0, 0, scale * dpr, -left * scale * dpr, -top * scale * dpr];
  ctx.setTransform(1, 0, 0, 1, 0, 0);
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = "source-over";
  ctx.fillStyle = "#000";
  ctx.fillRect(0, 0, ctx.canvas.width, ctx.canvas.height);
  const right = left + view;
  // A map taller than the game's is screens in rows: those the view shows.
  const H = heightOf(p);
  const bottom = Math.min(H, top + ctx.canvas.height / (scale * dpr));
  const rows: number[] = [];
  for (let y = Math.floor(Math.max(0, top) / SCREEN_H) * SCREEN_H; y < bottom; y += SCREEN_H) rows.push(y);
  // The backdrop under each screen, cut to the screen.
  const bd = p.backdrop !== null ? pictures.get(p.backdrop) : undefined;
  const bdImage = p.backdrop !== null ? p.images.find((i) => i.id === p.backdrop) : undefined;
  if (bd && bdImage) {
    const sx = bd.img.naturalWidth / Math.max(1, bdImage.box_width);
    const sy = bd.img.naturalHeight / Math.max(1, bdImage.box_height);
    for (let x = Math.floor(left / SCREEN_W) * SCREEN_W; x < right; x += SCREEN_W) {
      for (const y of rows) {
        ctx.setTransform(...mul(base, [1, 0, 0, 1, x, y]));
        ctx.drawImage(bd.img, 0, 0, SCREEN_W * sx, SCREEN_H * sy, 0, 0, SCREEN_W, SCREEN_H);
      }
    }
  }
  for (const d of prep.draws) {
    if (d.x1 < left || d.x0 > right || d.y1 < top || d.y0 > bottom) continue;
    const pic = pictures.get(d.image.id);
    if (!pic) continue;
    const [r, g, b, a] = d.draw.color;
    if (a <= 0) continue;
    ctx.setTransform(...mul(base, d.draw.m as Matrix));
    ctx.globalAlpha = fade ? a * fade(d.image) : a;
    ctx.globalCompositeOperation = d.draw.add ? "lighter" : "source-over";
    const white = r > 0.995 && g > 0.995 && b > 0.995;
    const src = white ? pic.img : tint(pic.key, pic.img, r, g, b);
    picture(ctx, src, pic.img.naturalWidth, pic.img.naturalHeight, d.image, d.draw.quad);
  }
  ctx.globalAlpha = 1;
  ctx.globalCompositeOperation = "source-over";
  // The night over each screen, as the game lays it over the screen it shows.
  const nt = night && p.night ? pictures.get(p.night.image) : undefined;
  if (nt && p.night) {
    ctx.globalAlpha = p.night.alpha;
    for (let x = Math.floor(left / SCREEN_W) * SCREEN_W; x < right; x += SCREEN_W) {
      for (const y of rows) {
        ctx.setTransform(...mul(base, [1, 0, 0, 1, x, y]));
        ctx.drawImage(nt.img, 0, 0, SCREEN_W, SCREEN_H);
      }
    }
    ctx.globalAlpha = 1;
  }
  // shortcut: shapes go over the images, not in the game's order among them; none of the game's
  // maps draws any. Keep the order (one list of draws and shapes) if one shows.
  for (const s of p.shapes) {
    ctx.setTransform(...mul(base, s.m as Matrix));
    shape(ctx, s);
  }
  if (screens) {
    ctx.setTransform(...base);
    ctx.strokeStyle = "rgba(255, 255, 255, 0.7)";
    ctx.fillStyle = "rgba(255, 255, 255, 0.9)";
    ctx.lineWidth = 1 / scale;
    ctx.font = `${12 / scale}px sans-serif`;
    for (let x = Math.floor(left / SCREEN_W) * SCREEN_W; x < right; x += SCREEN_W) {
      ctx.beginPath();
      ctx.moveTo(x, 0);
      ctx.lineTo(x, H);
      ctx.stroke();
      for (const y of rows) ctx.fillText(H > SCREEN_H ? `${x / SCREEN_W + 1}.${y / SCREEN_H + 1}` : `${x / SCREEN_W + 1}`, x + 6 / scale, y + 16 / scale);
    }
    // A taller map's rows of screens.
    for (const y of rows) {
      if (y === 0) continue;
      ctx.beginPath();
      ctx.moveTo(left, y);
      ctx.lineTo(right, y);
      ctx.stroke();
    }
    ctx.strokeStyle = "rgba(232, 176, 74, 0.95)";
    ctx.lineWidth = 2 / scale;
    ctx.beginPath();
    ctx.moveTo(p.end_line, 0);
    ctx.lineTo(p.end_line, H);
    ctx.stroke();
  }
}
