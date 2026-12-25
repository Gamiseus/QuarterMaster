import { call, errorText } from "../api";
import { commands, type Loadable, type ModPatchStatus, type QmEvent } from "../bindings";

/** A failed load is kept so the UI can offer Retry instead of loading forever. */
export type PatchesEntry = Loadable<ModPatchStatus[]> | { status: "error"; message: string };

const LOADING: PatchesEntry = { status: "loading" };

/** Per-mod patch status, refetched when the load order or the mod set changes. */
class PatchesStore {
  #cache = $state.raw<Record<string, PatchesEntry>>({});
  /** Bumped on every invalidation so responses started before it are dropped. */
  #generation = 0;
  #seqs = new Map<string, number>();
  /** Shared across mods so a sequence is never reused after `retain` forgets a mod. */
  #lastSeq = 0;
  /** Every mod loaded so far; all of them are refetched on invalidation. */
  #loaded = new Set<string>();
  /** Mods with a current request in flight. */
  #pending = new Set<string>();

  get(modId: string): PatchesEntry {
    return this.#cache[modId] ?? LOADING;
  }

  #put(entries: Record<string, PatchesEntry>): void {
    this.#cache = { ...this.#cache, ...entries };
  }

  /** What stays on screen while the check of a change runs: the last answer. */
  #keep(modId: string, next: PatchesEntry): PatchesEntry {
    return next.status === "loading" && this.#cache[modId]?.status === "ready" ? this.#cache[modId] : next;
  }

  async load(modId: string): Promise<void> {
    this.#loaded.add(modId);
    this.#pending.add(modId);
    const generation = this.#generation;
    const seq = ++this.#lastSeq;
    this.#seqs.set(modId, seq);
    const current = () => generation === this.#generation && seq === this.#seqs.get(modId);
    if (this.#cache[modId]?.status === "error") this.#put({ [modId]: LOADING });
    let status: Loadable<ModPatchStatus[]>;
    try {
      // A mod uninstalled while its refetch was queued answers not_found: keep it inline, not as a toast.
      status = await call(commands.modPatchesGet(modId), { expect: ["not_found"] });
    } catch (e) {
      if (current()) {
        this.#pending.delete(modId);
        this.#put({ [modId]: { status: "error", message: errorText(e) } });
      }
      throw e;
    }
    if (current()) {
      this.#pending.delete(modId);
      this.#put({ [modId]: this.#keep(modId, status) });
    }
  }

  /** Loads every mod that has no entry and no request in flight (for the list's row status). */
  loadAll(ids: string[]): void {
    const missing = ids.filter((id) => !(id in this.#cache) && !this.#pending.has(id));
    if (missing.length > 0) void this.#loadMany(missing);
  }

  /** One request for all of `ids`: a long mod list must not make hundreds. */
  async #loadMany(ids: string[]): Promise<void> {
    const generation = this.#generation;
    const seq = ++this.#lastSeq;
    for (const id of ids) {
      this.#loaded.add(id);
      this.#pending.add(id);
      this.#seqs.set(id, seq);
    }
    let answer: (id: string) => PatchesEntry | undefined;
    try {
      const found = await call(commands.modsPatchesGet(ids));
      answer = (id) => (found.status === "loading" ? LOADING : found.data[id] && { status: "ready", data: found.data[id] });
    } catch (e) {
      const message = errorText(e);
      answer = () => ({ status: "error", message });
    }
    if (generation !== this.#generation) return;
    const next: Record<string, PatchesEntry> = {};
    for (const id of ids) {
      if (this.#seqs.get(id) !== seq) continue;
      this.#pending.delete(id);
      const entry = answer(id);
      if (entry) next[id] = this.#keep(id, entry);
    }
    this.#put(next);
  }

  /**
   * Patch status depends on the order and mod set: refetch every loaded mod. Old entries stay
   * visible until their replacement lands, so row badges do not flicker.
   */
  #invalidate(): void {
    this.#generation++;
    this.#pending.clear();
    if (this.#loaded.size > 0) void this.#loadMany([...this.#loaded]);
  }

  /** Forgets every mod not in `ids` (the installed mods): its entry, request sequence and refetch. */
  retain(ids: string[]): void {
    const keep = new Set(ids);
    if (Object.keys(this.#cache).some((id) => !keep.has(id))) this.#cache = Object.fromEntries(Object.entries(this.#cache).filter(([id]) => keep.has(id)));
    for (const id of [...this.#seqs.keys()]) if (!keep.has(id)) this.#seqs.delete(id);
    for (const id of [...this.#loaded]) if (!keep.has(id)) this.#loaded.delete(id);
    for (const id of [...this.#pending]) if (!keep.has(id)) this.#pending.delete(id);
  }

  /** Test-only: forget cache, in-flight tracking and loaded mods. */
  reset(): void {
    this.#generation++;
    this.#cache = {};
    this.#seqs.clear();
    this.#loaded.clear();
    this.#pending.clear();
  }

  handle(e: QmEvent): void {
    if (e.type === "invalidated" && (e.scope === "load_order" || e.scope === "mods")) this.#invalidate();
  }
}

export const patches = new PatchesStore();
