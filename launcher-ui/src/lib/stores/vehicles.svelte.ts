import { call } from "../api";
import { commands, type OverlayEdit, type TurretEdit, type VehicleEdits, type VehicleView } from "../bindings";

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
  saving = $state(false);
  /** What the last save said. */
  saved = $state<{ message: string; warnings: string[] } | null>(null);
  error = $state<string | null>(null);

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

  async save(): Promise<boolean> {
    const edits = this.edits;
    const folder = this.folder;
    if (!edits || !folder) return false;
    this.saving = true;
    this.error = null;
    try {
      const r = await call(commands.engineVehicleSave(folder, this.tag, this.variant, edits), { expect: ["invalid_input", "not_found"] });
      this.saved = r;
      // Read again from the files by the view; until then, what was saved is the base.
      this.baseTurrets = this.turrets.map((t, i) => ({ was: i, def: t.def }));
      this.baseOverlays = this.overlays.map((o, i) => ({ was: i, def: o.def }));
      this.turrets = structuredClone($state.snapshot(this.baseTurrets));
      this.overlays = structuredClone($state.snapshot(this.baseOverlays));
      return true;
    } catch (e) {
      this.error = e instanceof Error ? e.message : String(e);
      return false;
    } finally {
      this.saving = false;
    }
  }

  discard(): void {
    this.turrets = structuredClone($state.snapshot(this.baseTurrets));
    this.overlays = structuredClone($state.snapshot(this.baseOverlays));
    this.error = null;
  }

  reset(): void {
    this.folder = null;
    this.tag = "";
    this.variant = null;
    this.baseTurrets = [];
    this.baseOverlays = [];
    this.turrets = [];
    this.overlays = [];
    this.saved = null;
    this.error = null;
  }
}

export const vehicleEdits = new VehicleEditStore();
