import { SvelteMap } from "svelte/reactivity";
import { call } from "../api";
import { commands, type SpriteItem, type SpriteRef } from "../bindings";

/** The picture without the empty edge around it: the game's weapons lie small in large frames. */
async function trimmed(url: string): Promise<string> {
  const img = new Image();
  img.src = url;
  await img.decode();
  const { naturalWidth: w, naturalHeight: h } = img;
  if (w === 0 || h === 0 || w * h > 4_000_000) return url;
  const canvas = Object.assign(document.createElement("canvas"), { width: w, height: h });
  const g = canvas.getContext("2d", { willReadFrequently: true });
  if (!g) return url;
  g.drawImage(img, 0, 0);
  const { data } = g.getImageData(0, 0, w, h);
  let [x0, y0, x1, y1] = [w, h, -1, -1];
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++)
      if (data[(y * w + x) * 4 + 3] > 8) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        y1 = y;
      }
  if (x1 < 0 || (x1 - x0 + 1) * (y1 - y0 + 1) > w * h * 0.9) return url;
  const out = Object.assign(document.createElement("canvas"), { width: x1 - x0 + 1, height: y1 - y0 + 1 });
  out.getContext("2d")?.drawImage(canvas, -x0, -y0);
  return out.toDataURL();
}

const keyOf = (r: SpriteRef) => `${r.source}:${r.owner}:${r.path}`;

/** The game's and the mod's pictures to know things by, each read when it is first shown. */
class PictureStore {
  /** The game's pictures by name; empty until read. */
  game = $state.raw<ReadonlyMap<string, SpriteItem>>(new Map());
  #urls = new SvelteMap<string, string>();
  #asked = new Set<string>();
  #reading = false;

  /** Reads the names of the game's pictures, once. */
  readGame(): void {
    if (this.#reading) return;
    this.#reading = true;
    call(commands.engineSpriteCatalog("game", ""), { expect: ["not_found", "invalid_input"] })
      .then((c) => {
        const all = new Map<string, SpriteItem>();
        for (const i of c.items) if (!all.has(i.name.toLowerCase())) all.set(i.name.toLowerCase(), i);
        this.game = all;
      })
      .catch(() => (this.#reading = false));
  }

  /** A picture as an address for `<img>`; none until it is read, or when there is no such file. */
  url(r: SpriteRef): string | undefined {
    return this.#urls.get(keyOf(r));
  }

  read(r: SpriteRef): void {
    const key = keyOf(r);
    if (this.#asked.has(key)) return;
    this.#asked.add(key);
    call(commands.engineSpriteImage(r), { expect: ["not_found", "invalid_input", "io"] })
      .then((url) => trimmed(url).catch(() => url))
      .then((url) => this.#urls.set(key, url))
      .catch(() => {});
  }

  /** The mod's files changed on disk: its pictures are read again. */
  forget(): void {
    for (const k of [...this.#asked]) if (!k.startsWith("game:")) this.#asked.delete(k);
    for (const k of [...this.#urls.keys()]) if (!k.startsWith("game:")) this.#urls.delete(k);
  }
}

export const pictures = new PictureStore();
