import { call, errorText } from "../api";
import { commands, type OverlayEdit, type QmEvent, type TurretEdit, type VehicleEdits, type VehicleView } from "../bindings";

/** The Vehicles view's edits: a vehicle's turrets and overlays as the mod writes them, changed
 * in the view and not saved yet. Each list is saved where it came from (the view says where). */
class VehicleEditStore {
  folder = $state<string | null>(null);
  tag = $state("");
  variant = $state<string | null>(null);
  /** As read from the files; what Discard goes back to. */
  baseTurrets = $state<TurretEdit[]>([]);
  baseOverlays = $state<OverlayEdit[]>([]);
  turrets = $state<TurretEdit[]>([]);
  overlays = $state<OverlayEdit[]>([]);
  /** A vehicle asked for from elsewhere; the view shows it once its list is in. */
  request = $state<{ tag: string; variant: string } | null>(null);
  saving = $state(false);
  /** What the last save said. */
  saved = $state<{ message: string; warnings: string[] } | null>(null);
  error = $state<string | null>(null);
  /** The lists changed in the file while edits here were not saved. */
  changedOnDisk = $state(false);
  /** Bumped when the mod's tables or pictures changed on disk: the view reads the vehicle again. */
  fileRev = $state(0);
  #readTimer: ReturnType<typeof setTimeout> | undefined;

  /** The lists before each change, and after those taken back. */
  #past = $state.raw<string[]>([]);
  #future = $state.raw<string[]>([]);
  #at = 0;
  #merge = "";

  get undoSize(): number {
    return this.#past.length;
  }

  get redoSize(): number {
    return this.#future.length;
  }

  #lists(): string {
    return JSON.stringify([this.turrets, this.overlays]);
  }

  /** The lists are about to change: one step to take back. Typing in one thing (`merge`) without a
   * pause is one step, and so is a drag, however long it is held. */
  step(merge = "", held = false): void {
    const now = Date.now();
    if (merge === "" || merge !== this.#merge || (!held && now - this.#at > 600)) this.#past = [...this.#past.slice(-99), this.#lists()];
    this.#at = now;
    this.#merge = merge;
    this.#future = [];
  }

  #back(from: string[]): string[] {
    const text = from.at(-1);
    if (text !== undefined) [this.turrets, this.overlays] = JSON.parse(text) as [TurretEdit[], OverlayEdit[]];
    return from.slice(0, -1);
  }

  undo(): void {
    if (this.#past.length === 0) return;
    const now = this.#lists();
    this.#merge = "";
    this.#past = this.#back(this.#past);
    this.#future = [...this.#future, now];
  }

  redo(): void {
    if (this.#future.length === 0) return;
    const now = this.#lists();
    this.#future = this.#back(this.#future);
    this.#past = [...this.#past, now];
  }

  handle(e: QmEvent): void {
    if (e.type !== "workspace_changed" || e.folder !== this.folder || !/\.(toml|png|jpe?g|bmp)$/i.test(e.path)) return;
    // A change of many files says so for each of them.
    clearTimeout(this.#readTimer);
    this.#readTimer = setTimeout(() => this.fileRev++, 60);
  }

  get turretsDirty(): boolean {
    return JSON.stringify(this.turrets) !== JSON.stringify(this.baseTurrets);
  }

  get overlaysDirty(): boolean {
    return JSON.stringify(this.overlays) !== JSON.stringify(this.baseOverlays);
  }

  get dirty(): boolean {
    return this.folder !== null && (this.turretsDirty || this.overlaysDirty);
  }

  /** The edits to show or save: only the lists that changed. */
  get edits(): VehicleEdits | null {
    if (!this.dirty) return null;
    return { turrets: this.turretsDirty ? this.turrets : null, overlays: this.overlaysDirty ? this.overlays : null };
  }

  /** The lists of a vehicle as its files have them, when nothing is edited or it is another. */
  take(folder: string, tag: string, variant: string | null, view: VehicleView): void {
    const same = this.folder === folder && this.tag === tag && this.variant === variant;
    if (same && this.dirty) return;
    const defs = (list: { def: unknown }[]) => JSON.stringify(list.map((e) => e.def));
    // Steps back to lists the file no longer has would write over what is there now.
    if (!same || defs(this.baseTurrets) !== JSON.stringify(view.turret_defs) || defs(this.baseOverlays) !== JSON.stringify(view.overlay_defs)) this.#past = this.#future = [];
    this.changedOnDisk = false;
    this.folder = folder;
    this.tag = tag;
    this.variant = variant;
    this.baseTurrets = view.turret_defs.map((def, i) => ({ was: i, def }));
    this.baseOverlays = view.overlay_defs.map((def, i) => ({ was: i, def }));
    this.turrets = structuredClone($state.snapshot(this.baseTurrets));
    this.overlays = structuredClone($state.snapshot(this.baseOverlays));
    if (!same) this.saved = null;
    this.error = null;
  }

  /** The files' hash while they still have the lists as they were read; null when not. */
  async #asRead(folder: string): Promise<string | null> {
    const v = await call(commands.engineVehicleView(folder, this.tag, this.variant, null), { expect: ["not_found", "invalid_input"] });
    const text = (defs: unknown[]) => JSON.stringify(defs);
    const same = (!this.turretsDirty || text(v.turret_defs) === text(this.baseTurrets.map((e) => e.def))) && (!this.overlaysDirty || text(v.overlay_defs) === text(this.baseOverlays.map((e) => e.def)));
    return same ? v.hash : null;
  }

  /** Drops the edits for what the file has now; the view reads it. */
  reload(): void {
    const { folder, tag, variant } = this;
    this.reset();
    this.request = folder ? { tag, variant: variant ?? "" } : null;
  }

  /** Writes the lists; ones changed in the file since they were read only with `overwrite`. */
  async save(overwrite = false): Promise<boolean> {
    const folder = this.folder;
    // As they are now: what changes while it saves is not saved yet.
    const edits = $state.snapshot(this.edits) as VehicleEdits | null;
    if (!edits || !folder || this.saving) return false;
    const [turrets, overlays] = [$state.snapshot(this.turrets) as TurretEdit[], $state.snapshot(this.overlays) as OverlayEdit[]];
    const sent = this.#lists();
    this.saving = true;
    this.error = null;
    try {
      const hash = overwrite ? undefined : await this.#asRead(folder);
      if (hash === null) {
        this.changedOnDisk = true;
        return false;
      }
      const r = await call(commands.engineVehicleSave(folder, this.tag, this.variant, edits, hash ?? null), { expect: ["invalid_input", "not_found"] });
      this.changedOnDisk = false;
      this.#past = this.#future = [];
      const later = this.#lists() !== sent;
      const now = [this.turrets, this.overlays] as const;
      // Read again from the files by the view; until then, what was saved is the base.
      this.baseTurrets = turrets.map((t, i) => ({ was: i, def: t.def }));
      this.baseOverlays = overlays.map((o, i) => ({ was: i, def: o.def }));
      // Each entry keeps its place in the file, also one changed meanwhile.
      this.turrets = later ? now[0].map((t, i) => ({ was: i < turrets.length ? i : null, def: t.def })) : structuredClone($state.snapshot(this.baseTurrets));
      this.overlays = later ? now[1].map((o, i) => ({ was: i < overlays.length ? i : null, def: o.def })) : structuredClone($state.snapshot(this.baseOverlays));
      this.saved = r;
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** Back to what the files have, as a step that can be taken back. */
  revert(): void {
    this.step();
    this.discard();
  }

  discard(): void {
    this.changedOnDisk = false;
    this.turrets = structuredClone($state.snapshot(this.baseTurrets));
    this.overlays = structuredClone($state.snapshot(this.baseOverlays));
    this.error = null;
  }

  reset(): void {
    this.#past = this.#future = [];
    this.folder = null;
    this.tag = "";
    this.variant = null;
    this.baseTurrets = [];
    this.baseOverlays = [];
    this.turrets = [];
    this.overlays = [];
    this.saved = null;
    this.error = null;
    this.changedOnDisk = false;
  }
}

export const vehicleEdits = new VehicleEditStore();
