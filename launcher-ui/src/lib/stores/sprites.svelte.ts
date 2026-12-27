import { call, errorText } from "../api";
import {
  commands,
  type QmEvent,
  type SpriteCatalog,
  type SpriteItem,
  type SpritePlace,
  type SpriteRef,
  type SpriteSaved,
  type SpriteShelf,
  type SpriteSource,
  type SpriteUse,
  type SpriteUses,
} from "../bindings";
import { t } from "../i18n.svelte";
import { comparisonRect, drawnBounds, guessFileScale, matchDrawn, numbered, placeIn, samePlace, setOf, wholeBox, type Drawn, type Size } from "../engine/sprites";

export type Ground = "checker" | "dark" | "light";

/** One of the two images on the canvas. */
export interface Layer {
  item: SpriteItem;
  /** `data:` URL, null while it loads or when it could not be read. */
  url: string | null;
  /** The size the image loaded at (the catalog's when it had none). */
  size: Size | null;
  /** 0 to 100. */
  opacity: number;
  visible: boolean;
  /** Why the image could not be shown. */
  error: string | null;
}

export function refKey(r: SpriteRef): string {
  return `${r.source}:${r.owner}:${r.path}`;
}

export function shelfKey(source: SpriteSource, owner: string): string {
  return `${source}:${owner}`;
}

/** Another picture of the numbered set, given a place from here; `use` has the place its file has. */
interface Other {
  use: SpriteUse;
  place: SpritePlace;
}

/** What an undo step takes back. */
interface Step {
  place: SpritePlace;
  others: Other[];
}

/** How many undo steps are kept. */
const UNDO = 100;

/** QM Engine's sprite line-up: your image over another, and its place in the game's box. */
class SpriteStore {
  folder = $state<string | null>(null);
  shelves = $state<SpriteShelf[]>([]);
  /** Catalogs by shelf key, read when first shown. */
  catalogs = $state<Record<string, SpriteCatalog>>({});
  /** The image being lined up: a file of the mod. */
  mine = $state<Layer | null>(null);
  /** Where the game shows it, read for `mine`. */
  uses = $state<SpriteUses | null>(null);
  useIndex = $state(0);
  /** The image it is compared with. */
  other = $state<Layer | null>(null);
  otherOnTop = $state(true);
  /** Your image's place now, and as saved. */
  place = $state<SpritePlace | null>(null);
  saved = $state<SpritePlace | null>(null);
  /** The rest of its numbered set, once they were given its place. */
  others = $state.raw<Other[]>([]);
  /** Corners keep the shape. */
  keepShape = $state(true);
  ground = $state<Ground>("checker");
  /** Shows one layer then the other, to spot what differs. */
  blinking = $state(false);
  saving = $state(false);
  /** What the last save wrote, until the place changes again. */
  lastSaved = $state<SpriteSaved | null>(null);
  /** An image of the mod to show next (from the Files view); the view picks it up. */
  request = $state<string | null>(null);
  /** Undo and redo steps kept, for the buttons. */
  undoSize = $state(0);
  redoSize = $state(0);
  /** How many times the game's resolution your file is drawn at (1 to 4), for Actual size. */
  fileScale = $state(1);
  #undo: Step[] = [];
  #redo: Step[] = [];
  #images = new Map<string, string>();
  /** The drawn part of each image, by its key (`refKey`); dropped when the file changes. */
  #drawn = new Map<string, Drawn | null>();
  #seq = 0;
  /** The comparison was put there for the use (the game's image), not picked. */
  #otherAuto = false;

  get use() {
    return this.uses?.uses[this.useIndex] ?? null;
  }

  /** The box the game's code sees; your image's own size when the game does not load it. */
  get box(): Size | null {
    const u = this.use;
    if (u) return { w: u.box_width, h: u.box_height };
    return this.mine?.size ?? null;
  }

  get dirty(): boolean {
    return this.use !== null && this.place !== null && (!samePlace(this.place, this.saved) || this.unsavedOthers.length > 0);
  }

  /** Those of the set whose place is not in the file yet. */
  readonly unsavedOthers = $derived(this.others.filter((o) => !samePlace(o.place, o.use.place)));

  #counts(): void {
    this.undoSize = this.#undo.length;
    this.redoSize = this.#redo.length;
  }

  /** The comparison's rectangle in the box, centred on the box's middle. */
  get otherRect() {
    const box = this.box;
    const size = this.other?.size;
    if (!box || !size) return null;
    return comparisonRect(box, size);
  }

  /** Clears everything for another mod. */
  reset(): void {
    this.#seq++;
    this.folder = null;
    this.shelves = [];
    this.catalogs = {};
    this.mine = null;
    this.uses = null;
    this.useIndex = 0;
    this.other = null;
    this.place = null;
    this.saved = null;
    this.others = [];
    this.lastSaved = null;
    this.blinking = false;
    this.request = null;
    this.fileScale = 1;
    this.#otherAuto = false;
    this.#drawn.clear();
    this.#undo = [];
    this.#redo = [];
    this.#counts();
    // Game images stay cached; a mod's are read again.
    for (const k of [...this.#images.keys()]) if (!k.startsWith("game:")) this.#images.delete(k);
  }

  async load(folder: string): Promise<void> {
    if (this.folder !== folder) {
      // An image asked for from the Files view is kept for the view to show.
      const asked = this.request;
      this.reset();
      this.folder = folder;
      this.request = asked;
    }
    const shelves = await call(commands.engineSpriteShelves(folder));
    if (this.folder === folder) this.shelves = shelves;
  }

  async catalog(source: SpriteSource, owner: string, fresh = false): Promise<SpriteCatalog> {
    const key = shelfKey(source, owner);
    const have = this.catalogs[key];
    if (have && !fresh) return have;
    const c = await call(commands.engineSpriteCatalog(source, owner));
    this.catalogs = { ...this.catalogs, [key]: c };
    return c;
  }

  /** The image's `data:` URL; the game's are kept, a mod's read again with `fresh`. */
  async image(r: SpriteRef, fresh = false): Promise<string> {
    const key = refKey(r);
    const have = this.#images.get(key);
    if (have && !fresh) return have;
    const url = await call(commands.engineSpriteImage(r), { expect: ["not_found", "invalid_input"] });
    this.#images.set(key, url);
    return url;
  }

  async #layer(item: SpriteItem, opacity: number): Promise<Layer> {
    const layer: Layer = {
      item,
      url: null,
      size: item.width > 0 && item.height > 0 ? { w: item.width, h: item.height } : null,
      opacity,
      visible: true,
      error: null,
    };
    try {
      layer.url = await this.image(item.sprite);
      const natural = await naturalSize(layer.url);
      if (natural) layer.size = natural;
    } catch (e) {
      layer.error = errorText(e);
    }
    return layer;
  }

  /** Picks the mod's image to line up, finds where the game shows it, and puts the game's
   * image there under it. Unsaved changes are the caller's to settle first. */
  async pickMine(path: string): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const seq = ++this.#seq;
    const item: SpriteItem = {
      sprite: { source: "workspace", owner: folder, path },
      name: path.split("/").pop()?.replace(/\.[^.]+$/, "") ?? path,
      width: 0,
      height: 0,
    };
    const [layer, uses] = await Promise.all([
      this.#layer(item, this.mine?.opacity ?? 100),
      call(commands.engineSpriteUses(folder, path)),
    ]);
    if (seq !== this.#seq || this.folder !== folder) return;
    if (uses.file.width > 0) layer.item = uses.file;
    this.mine = layer;
    this.uses = uses;
    this.useIndex = 0;
    this.lastSaved = null;
    this.#undo = [];
    this.#redo = [];
    this.#counts();
    // A file drawn at twice (or three or four times) the game's image is taken as such.
    const original = uses.uses[0]?.original;
    this.fileScale =
      layer.size && original && original.width > 0 ? guessFileScale(layer.size, { w: original.width, h: original.height }) : 1;
    await this.#applyUse(seq);
  }

  /** Shows use `i` of your image: its saved place, and the game's image there to compare. */
  async chooseUse(i: number): Promise<void> {
    if (!this.uses || i < 0 || i >= this.uses.uses.length) return;
    this.useIndex = i;
    this.lastSaved = null;
    this.#undo = [];
    this.#redo = [];
    this.#counts();
    await this.#applyUse(++this.#seq);
  }

  async #applyUse(seq: number): Promise<void> {
    const u = this.use;
    const box = this.box;
    this.others = [];
    this.saved = u ? { ...u.place } : null;
    this.place = u ? { ...u.place } : box ? wholeBox(box) : null;
    if (u?.original) {
      const keep = this.other;
      const layer = await this.#layer(u.original, keep?.opacity ?? 50);
      if (seq !== this.#seq) return;
      this.other = layer;
      this.#otherAuto = true;
    } else if (this.#otherAuto) {
      // The game's image of the last sprite means nothing for a new image.
      this.other = null;
      this.#otherAuto = false;
    }
  }

  async pickOther(item: SpriteItem): Promise<void> {
    const seq = this.#seq;
    const layer = await this.#layer(item, this.other?.opacity ?? 50);
    if (seq !== this.#seq) return;
    layer.visible = true;
    this.other = layer;
    this.#otherAuto = false;
  }

  /** The comparison is the game's image the use replaces again. */
  async compareWithGame(): Promise<void> {
    const original = this.use?.original;
    if (!original) return;
    await this.pickOther(original);
    this.#otherAuto = true;
  }

  /** The drawn part of a layer's image: the pixels that are not see-through. */
  async drawn(layer: Layer): Promise<Drawn | null> {
    const key = refKey(layer.item.sprite);
    if (this.#drawn.has(key)) return this.#drawn.get(key) ?? null;
    if (!layer.url) return null;
    const found = await drawnOf(layer.url);
    this.#drawn.set(key, found);
    return found;
  }

  /**
   * Sizes and moves your image so its drawn part covers the comparison's. Returns why it could
   * not, in words, or null when it did.
   */
  async matchDrawn(): Promise<string | null> {
    const mine = this.mine;
    const other = this.other;
    const rect = this.otherRect;
    const place = this.place;
    if (!mine || !other || !rect || !place) return t("sprites.compare_first");
    const [a, b] = await Promise.all([this.drawn(mine), this.drawn(other)]);
    if (!a) return t("sprites.mine_empty");
    if (!b) return t("sprites.other_empty");
    if (this.mine !== mine || this.other !== other || !this.place) return null;
    const next = matchDrawn(this.place, a, b, rect, this.keepShape);
    if (samePlace(next, this.place)) return t("sprites.lined_up");
    this.setPlace(next);
    return null;
  }

  /** The numbered set the layer's image belongs to, from its shelf's catalog. */
  async setFor(layer: Layer | null): Promise<SpriteItem[]> {
    if (!layer) return [];
    const s = layer.item.sprite;
    try {
      const c = await this.catalog(s.source, s.owner);
      return setOf(layer.item, c.items);
    } catch {
      return [layer.item];
    }
  }

  /** Gives the place to the rest of the numbered set `items`. False when none of them can take it. */
  async copyToSet(items: SpriteItem[]): Promise<boolean> {
    const { folder, mine, use, place, box } = this;
    if (!folder || !mine || !use || !place || !box) return false;
    const base = numbered(use.global).base;
    const files = items.filter((i) => i.sprite.path !== mine.item.sprite.path);
    const all = await Promise.all(files.map((i) => call(commands.engineSpriteUses(folder, i.sprite.path))));
    if (this.mine !== mine || this.use !== use || !this.place) return true;
    const uses = all.flatMap((a) => a.uses.filter((u) => u.global !== use.global && numbered(u.global).n !== null && numbered(u.global).base === base));
    if (uses.length === 0) return false;
    const now = uses.map((u) => ({ use: u, place: this.others.find((o) => o.use.global === u.global)?.place ?? u.place }));
    const next = uses.map((u) => ({ use: u, place: placeIn(place, box, { w: u.box_width, h: u.box_height }) }));
    if (next.every((o, i) => samePlace(o.place, now[i].place))) return true;
    this.others = now;
    this.beginChange();
    this.others = next;
    return true;
  }

  /** Changes the place; `record` keeps the old one for Undo (once per drag, not per move). */
  setPlace(p: SpritePlace, record = true): void {
    if (this.place && record && !samePlace(this.place, p)) this.beginChange();
    this.place = p;
    this.lastSaved = null;
  }

  /** Keeps what is there before a change, for Undo. */
  beginChange(): void {
    if (!this.place) return;
    this.#undo.push({ place: { ...this.place }, others: this.others });
    if (this.#undo.length > UNDO) this.#undo.shift();
    this.#redo = [];
    this.#counts();
    this.lastSaved = null;
  }

  #swap(from: Step[], to: Step[]): void {
    const s = from.pop();
    if (!s || !this.place) return;
    to.push({ place: { ...this.place }, others: this.others });
    this.place = s.place;
    // Their places from the step; what the file has is known better now.
    this.others = this.others.map((o) => ({ ...o, place: s.others.find((x) => x.use.global === o.use.global)?.place ?? o.use.place }));
    this.lastSaved = null;
    this.#counts();
  }

  undo(): void {
    this.#swap(this.#undo, this.#redo);
  }

  redo(): void {
    this.#swap(this.#redo, this.#undo);
  }

  /** Back to the saved place. */
  discard(): void {
    if (this.saved && this.place) this.place = { ...this.saved };
    this.others = this.others.map((o) => ({ ...o, place: o.use.place }));
  }

  /** The same, as a step that can be taken back. */
  revert(): void {
    this.beginChange();
    this.discard();
  }

  /** Writes the place into the mod. False when it could not be saved. */
  async save(): Promise<boolean> {
    const folder = this.folder;
    const u = this.use;
    const p = this.place;
    if (!folder || !u || !p) return false;
    this.saving = true;
    try {
      const saved = await call(
        commands.engineSpriteSave(folder, { global: u.global, target: u.target, place: p, box_width: u.box_width, box_height: u.box_height }),
      );
      this.saved = { ...p };
      this.lastSaved = saved;
      // The use now carries the saved place.
      const uses = this.uses;
      if (uses) {
        const now = uses.uses[this.useIndex];
        if (now) {
          now.place = { ...p };
          now.placed = !samePlace(p, wholeBox({ w: now.box_width, h: now.box_height }));
        }
      }
      for (const { use: o, place } of this.unsavedOthers) {
        await call(commands.engineSpriteSave(folder, { global: o.global, target: o.target, place, box_width: o.box_width, box_height: o.box_height }));
        this.others = this.others.map((x) => (x.use.global === o.global ? { ...x, use: { ...x.use, place } } : x));
      }
      return true;
    } catch {
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** A file of the open mod changed on disk: your image or the comparison shows it, and a
   * place written by hand is read in when nothing here is unsaved. */
  handle(e: QmEvent): void {
    if (e.type !== "workspace_changed" || e.folder !== this.folder) return;
    const path = e.path;
    // One that is not on the canvas now is read anew when it is.
    const old = `workspace:${e.folder}:${path}`;
    this.#images.delete(old);
    this.#drawn.delete(old);
    for (const which of ["mine", "other"] as const) {
      const layer = this[which];
      const s = layer?.item.sprite;
      if (!layer || !s || s.source !== "workspace" || s.owner !== e.folder || s.path !== path) continue;
      void this.image(s, true)
        .then(async (url) => {
          const natural = await naturalSize(url);
          const now = this[which];
          if (now && refKey(now.item.sprite) === refKey(s)) {
            this.#drawn.delete(refKey(s));
            now.url = url;
            if (natural) now.size = natural;
            now.error = null;
          }
        })
        .catch(() => {});
    }
    // A new image in the mod shows in the picker.
    const key = shelfKey("workspace", e.folder);
    if (this.catalogs[key] && /\.(png|jpe?g|bmp)$/i.test(path)) {
      void this.catalog("workspace", e.folder, true).catch(() => {});
    }
    const lower = path.toLowerCase();
    if (/^(qm|quartermaster|faction)\.toml$|^qm\/.*\.toml$/.test(lower) && this.mine && !this.dirty && !this.saving) {
      void this.#reread();
    }
  }

  async #reread(): Promise<void> {
    const folder = this.folder;
    const mine = this.mine;
    if (!folder || !mine) return;
    try {
      const uses = await call(commands.engineSpriteUses(folder, mine.item.sprite.path), { expect: ["not_found", "invalid_input"] });
      if (this.folder !== folder || this.mine !== mine || this.dirty) return;
      const global = this.use?.global;
      this.uses = uses;
      const i = uses.uses.findIndex((u) => u.global === global);
      this.useIndex = Math.max(0, i);
      const u = this.use;
      if (u) {
        this.saved = { ...u.place };
        this.place = { ...u.place };
      }
    } catch {
      // The file was removed; the view keeps what it shows.
    }
  }
}

/** The drawn part of an image, read from its pixels; null when it cannot be read. */
async function drawnOf(url: string): Promise<Drawn | null> {
  if (typeof document === "undefined" || typeof Image === "undefined") return null;
  const img = new Image();
  const loaded = await new Promise<boolean>((resolve) => {
    img.onload = () => resolve(true);
    img.onerror = () => resolve(false);
    img.src = url;
  });
  const w = img.naturalWidth;
  const h = img.naturalHeight;
  if (!loaded || w === 0 || h === 0) return null;
  const canvas = document.createElement("canvas");
  canvas.width = w;
  canvas.height = h;
  const ctx = canvas.getContext("2d", { willReadFrequently: true });
  if (!ctx) return null;
  try {
    ctx.drawImage(img, 0, 0);
    const data = ctx.getImageData(0, 0, w, h).data;
    const alpha = new Uint8Array(w * h);
    for (let i = 0; i < w * h; i++) alpha[i] = data[i * 4 + 3];
    return drawnBounds(alpha, w, h);
  } catch {
    // Pixels the page may not read.
    return null;
  }
}

/** The pixel size an image loads at. */
export function naturalSize(url: string): Promise<Size | null> {
  if (typeof Image === "undefined") return Promise.resolve(null);
  return new Promise((resolve) => {
    const img = new Image();
    img.onload = () => resolve(img.naturalWidth > 0 ? { w: img.naturalWidth, h: img.naturalHeight } : null);
    img.onerror = () => resolve(null);
    img.src = url;
  });
}

export const sprites = new SpriteStore();
