import { call, QmCommandError } from "../../lib/api";
import {
  commands,
  type LoadOrderResolution,
  type LoadOrderUpdate,
  type ModProfile,
  type ModSummary,
  type ProfileSeparator,
} from "../../lib/bindings";
import { buildOrder, moveRows, rowKey, toLoadOrderUpdate, type OrderRow } from "../../lib/modlist/order";
import { UndoStack } from "../../lib/modlist/undo";
import { app } from "../../lib/stores/app.svelte";
import { game } from "../../lib/stores/game.svelte";
import { loadOrder } from "../../lib/stores/loadorder.svelte";
import { mods as modsStore } from "../../lib/stores/mods.svelte";
import { profiles } from "../../lib/stores/profiles.svelte";
import { toasts } from "../../lib/stores/toasts.svelte";
import { t } from "../../lib/i18n.svelte";

/** Everything undo/redo covers: order (with separators), locks, enabled flags. */
export interface ListState {
  rows: OrderRow[];
  locked: string[];
  enabled: Record<string, boolean>;
}

export type SeparatorPatch = Partial<Pick<ProfileSeparator, "title" | "color" | "collapsed">>;

function sameRows(a: OrderRow[], b: OrderRow[]): boolean {
  if (a.length !== b.length) return false;
  return a.every((r, i) => {
    const o = b[i];
    if (rowKey(r) !== rowKey(o)) return false;
    if (r.kind === "mod" || o.kind === "mod") return true;
    return r.sep.title === o.sep.title && r.sep.color === o.sep.color && !!r.sep.collapsed === !!o.sep.collapsed;
  });
}

function sameOrder(a: ListState, b: ListState): boolean {
  return sameRows(a.rows, b.rows) && a.locked.join("\n") === b.locked.join("\n");
}

function sameState(a: ListState, b: ListState): boolean {
  const ids = new Set([...Object.keys(a.enabled), ...Object.keys(b.enabled)]);
  return sameOrder(a, b) && [...ids].every((id) => a.enabled[id] === b.enabled[id]);
}

/** `target` with each separator's collapsed flag taken from `current` (collapse is not history). */
function keepCollapse(target: ListState, current: ListState): ListState {
  const flags = new Map(current.rows.flatMap((r) => (r.kind === "separator" ? [[r.sep.id, r.sep.collapsed]] : [])));
  const rows = target.rows.map((r): OrderRow =>
    r.kind === "separator" && flags.has(r.sep.id)
      ? { kind: "separator", sep: { ...r.sep, collapsed: flags.get(r.sep.id) } }
      : r,
  );
  return { ...target, rows };
}

function newSeparatorId(): string {
  const uuid = globalThis.crypto?.randomUUID?.();
  return `sep-${uuid ?? `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`}`;
}

/**
 * Mod list state with optimistic writes. Each change applies at once, then persists through
 * `load_order_set` / `mods_set_enabled` (queued, one at a time). Only a successful write records
 * an undo step (collapse/expand persists but is not an undo step); a failure rolls back to the last
 * saved state and drops the queued changes made on top of it. Undo/redo pressed during a write waits
 * for the queue to drain. Mutations are ignored until startup is done.
 */
export class ModListController {
  rows = $state<OrderRow[]>([]);
  locked = $state<Set<string>>(new Set());
  enabled = $state<Record<string, boolean>>({});
  #pending = $state(0);
  #historyVersion = $state(0);
  #history = new UndoStack<ListState>(50);
  #profile: ModProfile | null = null;
  #saved: ListState = { rows: [], locked: [], enabled: {} };
  #tail: Promise<void> = Promise.resolve();
  /** Bumped on every rollback; queued writes from an older generation are dropped. */
  #generation = 0;

  get busy(): boolean {
    return this.#pending > 0;
  }

  /** Why the active profile cannot be changed right now, or null when it can: the service refuses it then. */
  get blocked(): string | null {
    if (!app.startupDone) return t("common.after_startup");
    if (game.isBusy) return t("mods.mod_list.close_game");
    if (profiles.activeSummary?.is_builtin) return t("mods.mod_list.vanilla");
    return null;
  }

  /** The change Undo takes back, by name; null when there is none. */
  get undoName(): string | null {
    void this.#historyVersion;
    return this.#history.undoName;
  }

  get redoName(): string | null {
    void this.#historyVersion;
    return this.#history.redoName;
  }

  /** Replace the state from store data; a different profile starts a fresh history. */
  load(mods: ModSummary[], profile: ModProfile): void {
    if (this.#profile?.id !== profile.id) {
      this.#history.clear();
      this.#historyVersion++;
    }
    this.#profile = profile;
    const next: ListState = {
      rows: buildOrder(mods, profile),
      locked: [...(profile.locked_mods ?? [])],
      enabled: Object.fromEntries(mods.map((m) => [m.id, m.enabled])),
    };
    this.#saved = next;
    const current = this.#snapshot();
    if (!sameOrder(current, next) || JSON.stringify(current.enabled) !== JSON.stringify(next.enabled)) {
      this.#apply(next);
    }
  }

  /** Like load, but skipped while writes are in flight (the stores lag the optimistic state). */
  sync(mods: ModSummary[], profile: ModProfile): void {
    if (this.busy) return;
    this.load(mods, profile);
  }

  /** Test helper: forget everything. */
  reset(): void {
    this.#history.clear();
    this.#historyVersion++;
    this.#profile = null;
    this.#generation++;
    this.#saved = { rows: [], locked: [], enabled: {} };
    this.#apply(this.#saved);
  }

  move(selectedIds: string[], toIndex: number): Promise<void> {
    const cur = this.#snapshot();
    const rows = moveRows(cur.rows, selectedIds, toIndex, this.locked);
    return this.#change({ ...cur, rows }, t("mods.undo.moved", { name: this.#names(selectedIds) }));
  }

  setEnabled(ids: string[], enabled: boolean): Promise<void> {
    const cur = this.#snapshot();
    const next = { ...cur.enabled };
    for (const id of ids) if (id in next) next[id] = enabled;
    const name = this.#names(ids);
    return this.#change({ ...cur, enabled: next }, enabled ? t("mods.undo.enabled", { name }) : t("mods.undo.disabled", { name }));
  }

  /** `beforeId` is a row key (mod id or `sep:<id>`); null appends at the end. */
  addSeparator(title: string, color: string, beforeId: string | null): Promise<void> {
    const cur = this.#snapshot();
    const row: OrderRow = {
      kind: "separator",
      sep: { id: newSeparatorId(), title, color, insert_before_mod_id: null, collapsed: false },
    };
    const at = beforeId === null ? -1 : cur.rows.findIndex((r) => rowKey(r) === beforeId);
    const rows = [...cur.rows];
    rows.splice(at < 0 ? rows.length : at, 0, row);
    return this.#change({ ...cur, rows }, t("mods.undo.added", { name: title }));
  }

  updateSeparator(id: string, patch: SeparatorPatch): Promise<void> {
    const cur = this.#snapshot();
    const rows = cur.rows.map((r): OrderRow =>
      r.kind === "separator" && r.sep.id === id ? { kind: "separator", sep: { ...r.sep, ...patch } } : r,
    );
    const collapseOnly = Object.keys(patch).every((k) => k === "collapsed");
    return this.#change({ ...cur, rows }, collapseOnly ? null : t("mods.undo.edited", { name: this.#names([`sep:${id}`]) }));
  }

  /** Folds or opens every separator's section. */
  collapseAll(collapsed: boolean): Promise<void> {
    const cur = this.#snapshot();
    const rows = cur.rows.map((r): OrderRow => (r.kind === "separator" ? { kind: "separator", sep: { ...r.sep, collapsed } } : r));
    return this.#change({ ...cur, rows }, null);
  }

  removeSeparator(id: string): Promise<void> {
    const cur = this.#snapshot();
    const rows = cur.rows.filter((r) => !(r.kind === "separator" && r.sep.id === id));
    return this.#change({ ...cur, rows }, t("mods.undo.removed", { name: this.#names([`sep:${id}`]) }));
  }

  /** Picks which installed version of a mod this profile uses. Not part of undo: it is not an order change. */
  async setVersion(id: string, version: string): Promise<void> {
    try {
      const m = await call(commands.modVersionSet(id, version));
      toasts.info(t("mods.mod_list.version_set", { name: m.name, version: m.version }));
      await modsStore.load();
    } catch {
      // call() showed the error.
    }
  }

  toggleLock(id: string): Promise<void> {
    const cur = this.#snapshot();
    const was = cur.locked.includes(id);
    const locked = was ? cur.locked.filter((x) => x !== id) : [...cur.locked, id];
    const name = this.#names([id]);
    return this.#change({ ...cur, locked }, was ? t("mods.undo.unlocked", { name }) : t("mods.undo.locked", { name }));
  }

  undo(): Promise<void> {
    return this.#whenIdle(() => this.#travel("undo"));
  }

  redo(): Promise<void> {
    return this.#whenIdle(() => this.#travel("redo"));
  }

  /** Runs `fn` now, or once the write queue drains (so history matches the saved state). */
  #whenIdle(fn: () => Promise<void>): Promise<void> {
    if (!this.busy) return fn();
    return this.#tail.catch(() => {}).then(() => this.#whenIdle(fn));
  }

  #travel(dir: "undo" | "redo"): Promise<void> {
    if (!this.#canMutate()) return Promise.resolve();
    const cur = this.#snapshot();
    const target = dir === "undo" ? this.#history.undo(cur) : this.#history.redo(cur);
    if (!target) return Promise.resolve();
    this.#historyVersion++;
    const restore = () => (dir === "undo" ? this.#history.redo(target) : this.#history.undo(target));
    return this.#commit(cur, keepCollapse(target, cur), null, restore);
  }

  #canMutate(): boolean {
    return app.startupDone && this.#profile !== null;
  }

  #snapshot(): ListState {
    return { rows: [...this.rows], locked: [...this.locked], enabled: { ...this.enabled } };
  }

  #apply(state: ListState): void {
    this.rows = state.rows;
    this.locked = new Set(state.locked);
    this.enabled = state.enabled;
  }

  /** The names of rows for the Undo button: one by name, more as a count. */
  #names(keys: string[]): string {
    if (keys.length !== 1) return t("mods.undo.many", { count: keys.length });
    const key = keys[0];
    const list = modsStore.list;
    const row = this.rows.find((r) => rowKey(r) === key);
    if (row?.kind === "separator") return row.sep.title;
    return (list.status === "ready" ? list.data.find((m) => m.id === key)?.name : null) ?? key;
  }

  /** `name`: what the undo step is called; null leaves no step. */
  #change(next: ListState, name: string | null): Promise<void> {
    if (!this.#canMutate()) return Promise.resolve();
    const cur = this.#snapshot();
    if (sameState(cur, next)) return Promise.resolve();
    return this.#commit(cur, next, name);
  }

  /** Apply `after` now; persist it after earlier writes; on failure roll back and run `onFail`. */
  #commit(before: ListState, after: ListState, name: string | null, onFail?: () => void): Promise<void> {
    this.#apply(after);
    const generation = this.#generation;
    this.#pending++;
    const run = async () => {
      if (generation !== this.#generation) {
        onFail?.();
        return;
      }
      try {
        await this.#persist(before, after);
        this.#saved = after;
        if (name !== null) this.#history.push(before, name);
      } catch (e) {
        // call() already showed command errors (toast or game-running banner).
        if (!(e instanceof QmCommandError)) {
          console.error(e);
          toasts.error(t("mods.mod_list.save_failed"), String(e));
        }
        // Part of a multi-step write may have been saved; keep that part undoable.
        if (name !== null && !sameState(this.#saved, before)) this.#history.push(before, name);
        this.#generation++;
        onFail?.();
        this.#apply(this.#saved);
      } finally {
        this.#historyVersion++;
      }
    };
    const task = this.#tail.then(run).finally(() => this.#pending--);
    this.#tail = task;
    return task;
  }

  async #persist(before: ListState, after: ListState): Promise<void> {
    const profile = this.#profile as ModProfile;
    if (!sameOrder(before, after)) {
      const update = toLoadOrderUpdate(after.rows, { ...profile, locked_mods: after.locked });
      const resolution = await call(commands.loadOrderSet(update));
      this.#saved = { ...this.#saved, rows: after.rows, locked: after.locked };
      this.#orderSaved(update, resolution);
    }
    for (const value of [false, true]) {
      const ids = Object.keys(after.enabled).filter((id) => after.enabled[id] === value && before.enabled[id] !== value);
      if (ids.length === 0) continue;
      await loadOrder.whileChanging(() => call(commands.modsSetEnabled(ids, value)));
      this.#saved = { ...this.#saved, enabled: { ...this.#saved.enabled, ...Object.fromEntries(ids.map((id) => [id, value])) } };
      this.#enabledSaved(new Set(ids), value);
    }
  }

  /** Mirror a saved order into the stores so a later sync agrees with it. */
  #orderSaved(update: LoadOrderUpdate, resolution: LoadOrderResolution): void {
    const patch = { mod_priorities: update.mod_priorities, separators: update.separators, locked_mods: update.locked_mods };
    this.#profile = { ...(this.#profile as ModProfile), ...patch };
    if (profiles.active?.id === this.#profile.id) profiles.active = { ...profiles.active, ...patch };
    loadOrder.resolution = { status: "ready", data: resolution };
  }

  #enabledSaved(ids: Set<string>, enabled: boolean): void {
    const toggle = (list: string[]) => (enabled ? [...new Set([...list, ...ids])] : list.filter((x) => !ids.has(x)));
    this.#profile = { ...(this.#profile as ModProfile), enabled_mods: toggle(this.#profile?.enabled_mods ?? []) };
    if (profiles.active?.id === this.#profile.id) {
      profiles.active = { ...profiles.active, enabled_mods: toggle(profiles.active.enabled_mods) };
    }
    const list = modsStore.list;
    if (list.status === "ready") {
      modsStore.list = { status: "ready", data: list.data.map((m) => (ids.has(m.id) ? { ...m, enabled } : m)) };
    }
  }
}

/** The app's mod list; a singleton so undo history survives leaving the Mods screen. */
export const modList = new ModListController();
