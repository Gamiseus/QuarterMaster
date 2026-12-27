import { call, errorText } from "../api";
import { commands, type QmEvent, type SpriteRef, type StructureOpened, type StructureProfile, type StructureSaved, type StructuresList } from "../bindings";
import { clone, emptyProfile, sameProfile, type Pt, type State } from "../engine/structures";
import { sprites, type Ground } from "./sprites.svelte";
import { engine } from "./engine.svelte";

/** How many undo steps are kept. */
const UNDO = 100;

export type Tool = "select" | "line" | "box" | "circle" | "poly" | "test";

/** QM Engine's Structures view: a profile of the mod's structures.toml drawn over its
 * picture, edited zone by zone, and saved back. */
/** The file as it is typed, while that is not saved. */
const typedText = () => engine.unsaved.find((f) => f.path === "structures.toml")?.text ?? null;

class StructureStore {
  folder = $state<string | null>(null);
  list = $state<StructuresList | null>(null);
  /** The structure open, as read. */
  opened = $state<StructureOpened | null>(null);
  /** The profile being edited, and as saved. */
  profile = $state<StructureProfile | null>(null);
  saved = $state<StructureProfile | null>(null);
  /** The zone selected, by its place in the profile. */
  selected = $state<number | null>(null);
  /** `data:` URLs of the pictures: the structure, fortified and destroyed. */
  urls = $state<{ image: string | null; fortified: string | null; destroyed: string | null }>({ image: null, fortified: null, destroyed: null });
  /** The drawn part of the picture, in the frame, for snapping. */
  drawn = $state<{ minx: number; miny: number; maxx: number; maxy: number } | null>(null);
  state = $state<State>("standing");
  /** The preview's turn in degrees and size (10 is the game's own). */
  turn = $state(0);
  size = $state(10);
  showFloors = $state(true);
  showImage = $state(true);
  ground = $state<Ground>("checker");
  tool = $state<Tool>("select");
  /** The test: shooter and soldier in the world (the preview's frame), and penetration. */
  shooter = $state<Pt | null>(null);
  soldier = $state<Pt | null>(null);
  penetration = $state(0);
  saving = $state(false);
  loading = $state(false);
  lastSaved = $state<StructureSaved | null>(null);
  /** A key to open next; the view picks it up. */
  request = $state<string | null>(null);
  error = $state<string | null>(null);
  /** The profile changed in the file while edits here were not saved. */
  changedOnDisk = $state(false);
  undoSize = $state(0);
  redoSize = $state(0);
  #undo: StructureProfile[] = [];
  #redo: StructureProfile[] = [];
  #seq = 0;

  get dirty(): boolean {
    return this.profile !== null && !sameProfile(this.profile, this.saved);
  }

  get zone() {
    return this.selected === null ? null : (this.profile?.zones[this.selected] ?? null);
  }

  /** A building, whose floors and floor cover count. */
  get building(): boolean {
    return this.opened?.what === "building";
  }

  #counts(): void {
    this.undoSize = this.#undo.length;
    this.redoSize = this.#redo.length;
  }

  reset(): void {
    this.#seq++;
    this.folder = null;
    this.list = null;
    this.#close();
    this.request = null;
  }

  #close(): void {
    this.opened = null;
    this.profile = null;
    this.saved = null;
    this.selected = null;
    this.urls = { image: null, fortified: null, destroyed: null };
    this.drawn = null;
    this.state = "standing";
    this.turn = 0;
    this.size = 10;
    this.shooter = null;
    this.soldier = null;
    this.lastSaved = null;
    this.error = null;
    this.changedOnDisk = false;
    this.tool = "select";
    this.#undo = [];
    this.#redo = [];
    this.#counts();
  }

  async load(folder: string): Promise<void> {
    if (this.folder !== folder) {
      const asked = this.request;
      this.reset();
      this.folder = folder;
      this.request = asked;
    }
    await this.refreshList();
    // The picker's shelves, shared with the Sprites view.
    if (sprites.folder !== folder || sprites.shelves.length === 0) await sprites.load(folder).catch(() => {});
  }

  async refreshList(): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const list = await call(commands.engineStructures(folder));
    if (this.folder === folder) this.list = list;
  }

  /** Opens the structure drawn with `key`: its saved profile, or a new one. */
  async open(key: string): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const seq = ++this.#seq;
    this.loading = true;
    try {
      const o = await call(commands.engineStructureOpen(folder, key, typedText()), { expect: ["not_found", "invalid_input"] });
      if (seq !== this.#seq) return;
      this.#close();
      this.opened = o;
      const p = o.profile.key ? o.profile : emptyProfile(key);
      this.profile = clone(p);
      this.saved = clone(p);
      const read = async (r: SpriteRef | null) => (r ? await sprites.image(r).catch(() => null) : null);
      const [image, fortified, destroyed] = await Promise.all([read(o.image), read(o.fortified_image), read(o.destroyed_image)]);
      if (seq !== this.#seq) return;
      this.urls = { image, fortified, destroyed };
      if (image) {
        const d = await drawnOf(image);
        if (seq === this.#seq && d) this.drawn = d;
      }
    } catch (e) {
      if (seq === this.#seq) this.error = errorText(e);
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  /** Opens the structure an image is drawn with. */
  async openImage(r: SpriteRef): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const key = await call(commands.engineStructureKey(folder, r), { expect: ["invalid_input", "not_found"] });
    await this.open(key);
  }

  /** Sets the profile; `record` keeps an undo step (a drag records once at its start). */
  set(p: StructureProfile, record = true): void {
    if (!this.profile) return;
    if (record) {
      this.#undo.push(clone(this.profile));
      if (this.#undo.length > UNDO) this.#undo.shift();
      this.#redo = [];
    }
    this.profile = p;
    this.lastSaved = null;
    this.#counts();
  }

  /** Keeps an undo step for a change made in many small steps (a drag). */
  beginChange(): void {
    if (!this.profile) return;
    this.#undo.push(clone(this.profile));
    if (this.#undo.length > UNDO) this.#undo.shift();
    this.#redo = [];
    this.#counts();
  }

  undo(): void {
    const p = this.#undo.pop();
    if (!p || !this.profile) return;
    this.#redo.push(clone(this.profile));
    this.profile = p;
    if (this.selected !== null && this.selected >= p.zones.length) this.selected = null;
    this.lastSaved = null;
    this.#counts();
  }

  redo(): void {
    const p = this.#redo.pop();
    if (!p || !this.profile) return;
    this.#undo.push(clone(this.profile));
    this.profile = p;
    if (this.selected !== null && this.selected >= p.zones.length) this.selected = null;
    this.lastSaved = null;
    this.#counts();
  }

  discard(): void {
    if (this.saved) this.set(clone(this.saved));
  }

  /** The file's hash while it still has the profile as it was read, whatever else changed in it;
   * null when it has another. */
  async #asRead(folder: string, key: string): Promise<string | null> {
    const o = await call(commands.engineStructureOpen(folder, key, typedText()), { expect: ["not_found", "invalid_input"] });
    return sameProfile(o.profile.key ? o.profile : emptyProfile(key), this.saved) ? o.hash : null;
  }

  /** Drops the edits for what the file has now. */
  async reload(): Promise<void> {
    const key = this.opened?.key;
    if (key) await this.open(key);
  }

  /** Writes the profile into the mod; one changed in the file since it was read only with
   * `overwrite`. False when it could not be saved. */
  async save(overwrite = false): Promise<boolean> {
    const folder = this.folder;
    const p = this.profile;
    if (!folder || !p || this.saving) return false;
    this.saving = true;
    try {
      // A file with a mistake is read by the save, which says what is wrong.
      const hash = overwrite ? undefined : await this.#asRead(folder, p.key).catch(() => undefined);
      if (hash === null) {
        this.changedOnDisk = true;
        return false;
      }
      const saved = await call(commands.engineStructureSave(folder, { key: p.key, profile: p }, hash ?? null));
      const back = saved.profile ?? p;
      // The zones carry their new places in the file; the edit stays as it was otherwise.
      if (this.profile === p) this.profile = clone(back);
      this.saved = clone(back);
      this.changedOnDisk = false;
      // The steps before hold the zones' old places in the file.
      this.#undo = [];
      this.#redo = [];
      this.#counts();
      if (this.opened) this.opened = { ...this.opened, saved: true, problem: null };
      this.lastSaved = saved;
      await this.refreshList().catch(() => {});
      return true;
    } catch {
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** Takes the profile out of the mod's file. */
  async remove(): Promise<boolean> {
    const folder = this.folder;
    const key = this.profile?.key;
    if (!folder || !key) return false;
    this.saving = true;
    try {
      const saved = await call(commands.engineStructureSave(folder, { key, profile: null }, null));
      const empty = emptyProfile(key);
      this.profile = clone(empty);
      this.saved = clone(empty);
      this.selected = null;
      if (this.opened) this.opened = { ...this.opened, saved: false, problem: null };
      this.lastSaved = saved;
      await this.refreshList().catch(() => {});
      return true;
    } catch {
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** The mod's files changed on disk: the list follows, and the open profile is read again
   * when nothing here is unsaved. */
  handle(e: QmEvent): void {
    if (e.type !== "workspace_changed" || e.folder !== this.folder) return;
    const lower = e.path.toLowerCase();
    if (lower !== "structures.toml" || this.saving) return;
    void this.refreshList().catch(() => {});
    const key = this.opened?.key;
    if (key && !this.dirty) void this.#reread(key);
  }

  async #reread(key: string): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    try {
      const o = await call(commands.engineStructureOpen(folder, key, typedText()), { expect: ["not_found", "invalid_input"] });
      if (this.folder !== folder || this.opened?.key !== key || this.dirty) return;
      this.opened = { ...o };
      const p = o.profile.key ? o.profile : emptyProfile(key);
      this.profile = clone(p);
      this.saved = clone(p);
      if (this.selected !== null && this.selected >= p.zones.length) this.selected = null;
    } catch {
      // A file with a mistake: the view keeps what it shows.
    }
  }
}

/** The drawn part of a picture in the frame (its middle at 0, 0), from its pixels. */
async function drawnOf(url: string): Promise<{ minx: number; miny: number; maxx: number; maxy: number } | null> {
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
    let minx = w;
    let miny = h;
    let maxx = -1;
    let maxy = -1;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        if (data[(y * w + x) * 4 + 3] > 16) {
          if (x < minx) minx = x;
          if (x > maxx) maxx = x;
          if (y < miny) miny = y;
          if (y > maxy) maxy = y;
        }
      }
    }
    if (maxx < 0) return null;
    return { minx: minx - w / 2, miny: miny - h / 2, maxx: maxx + 1 - w / 2, maxy: maxy + 1 - h / 2 };
  } catch {
    return null;
  }
}

export const structures = new StructureStore();
