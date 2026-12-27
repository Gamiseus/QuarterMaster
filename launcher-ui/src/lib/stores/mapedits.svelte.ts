import { call, errorText } from "../api";
import { engine } from "./engine.svelte";
import { commands, type QmEvent } from "../bindings";
import { asOther, withShape, type Shape } from "../engine/maparea";
import {
  History,
  NAME_RE,
  asSlot,
  existingPath,
  freeName,
  getAt,
  groupOfSel,
  groupTree,
  isEntryList,
  kindOf,
  memberOf,
  newEntry,
  pathOfPiece,
  pinPiece,
  priorityOf,
  renameKey,
  renameRefs,
  setAt,
  unsetAt,
  withPiece,
  type EntryList,
  type Json,
  type Obj,
  type Path,
  type PieceRef,
} from "../engine/mapedit";

/** Whether two JSON texts hold the same, whatever the order of their keys. */
function sameJson(a: string, b: string): boolean {
  const sorted = (text: string) =>
    JSON.stringify(JSON.parse(text), (_, v: unknown) => (v && typeof v === "object" && !Array.isArray(v) ? Object.fromEntries(Object.entries(v).sort(([x], [y]) => (x < y ? -1 : 1))) : v));
  return sorted(a) === sorted(b);
}

/** The Maps view's editor: one map type of a workspace mod as JSON, changed in the view and not
 * saved yet, with its undo steps and what the panel shows. Kept while the view is left, so the
 * QM Engine's unsaved-changes dialog can save or drop it. */
class MapEditStore {
  folder = $state<string | null>(null);
  /** The map type's key in [map_types]. */
  key = $state("");
  doc = $state.raw<Obj>({});
  /** The map type as saved, as JSON text: what Discard goes back to. */
  base = $state("{}");
  /** What the panel shows: [] the map type, a group's path, a member's, or ["fixed", i]. */
  sel = $state<Path>([]);
  /** A map type asked for from elsewhere, by its key. */
  request = $state<string | null>(null);
  loading = $state(false);
  saving = $state(false);
  error = $state<string | null>(null);
  /** What the last save said, and its warnings. */
  message = $state<string | null>(null);
  warnings = $state<string[]>([]);
  /** The map's length as last built: what sliders along the map run to. */
  length = $state(12600);
  /** Its height as last built: what sliders down the map run to. */
  height = $state(720);
  /** The map type changed in the file while edits here were not saved: the player is asked. */
  changedOnDisk = $state(false);
  /** Bumped when the mod's qm.toml changed on disk, and when the map type was read again for it. */
  fileRev = $state(0);
  readRev = $state(0);
  /** The map type's height row, locked each time one opens: a taller map needs a mod to show it. */
  heightLocked = $state(true);

  #history = new History();
  /** Bumped when the history changes, so undoSize and redoSize are read again. */
  #rev = $state(0);
  #ask = 0;

  readonly json = $derived(JSON.stringify(this.doc));
  readonly dirty = $derived(this.folder !== null && this.json !== this.base);
  readonly kind = $derived(kindOf(this.sel));
  readonly groupPath = $derived(groupOfSel(this.sel));

  get undoSize(): number {
    void this.#rev;
    return this.#history.undoSize;
  }

  get redoSize(): number {
    void this.#rev;
    return this.#history.redoSize;
  }

  holds(folder: string, key: string): boolean {
    return this.folder === folder && this.key === key;
  }

  /** The map type as the mod has it: from the text of an open file that is not saved yet, else the disk. */
  async #json(folder: string, key: string): Promise<string> {
    for (const f of engine.folder === folder ? engine.unsaved.filter((x) => /^(qm\.toml|quartermaster\.toml|qm\/.*\.toml)$/i.test(x.path)) : []) {
      const v = await call(commands.engineFieldValues(f.text, ["map_types", key]), { expect: ["invalid_input"] }).catch(() => null);
      if (v !== null) return JSON.stringify(v);
    }
    return (await call(commands.engineMapTypeGet(folder, key), { expect: ["not_found", "invalid_input"] })).json;
  }

  /** Reads map type `key` of `folder` from its qm.toml, unless it is the one held with edits. */
  async open(folder: string, key: string): Promise<void> {
    if (this.holds(folder, key) && this.dirty) return;
    const ask = ++this.#ask;
    const same = this.holds(folder, key);
    if (!same) this.heightLocked = true;
    this.folder = folder;
    this.key = key;
    this.loading = true;
    this.error = null;
    try {
      const d = { json: await this.#json(folder, key) };
      if (ask !== this.#ask) return;
      this.doc = JSON.parse(d.json) as Obj;
      this.base = JSON.stringify(this.doc);
      this.changedOnDisk = false;
      this.#history.clear();
      this.#rev++;
      this.sel = same ? existingPath(this.doc, this.sel) : [];
      if (!same) {
        this.message = null;
        this.warnings = [];
      }
    } catch (e) {
      if (ask !== this.#ask) return;
      this.doc = {};
      this.base = "{}";
      this.error = errorText(e);
    } finally {
      if (ask === this.#ask) this.loading = false;
    }
  }

  /** One change, kept for undo; changes to the same `merge` key in a row are one step. */
  change(next: Obj, merge?: string): void {
    this.#history.push(this.doc, merge);
    this.doc = next;
    this.#rev++;
    this.message = null;
  }

  /** `value` at `path` (undefined takes the key away). */
  set(path: Path, value: Json | undefined): void {
    this.change(setAt(this.doc, path, value), path.join("/"));
  }

  /** The key at `path` taken away, and each table that leaves empty, down to depth `keep`. */
  unset(path: Path, keep: number): void {
    this.change(unsetAt(this.doc, path, keep), path.join("/"));
  }

  undo(): void {
    const prev = this.#history.undo(this.doc);
    if (prev) this.#restore(prev);
  }

  redo(): void {
    const next = this.#history.redo(this.doc);
    if (next) this.#restore(next);
  }

  #restore(doc: Obj): void {
    this.doc = doc;
    this.#rev++;
    this.sel = existingPath(doc, this.sel);
  }

  /** The mod's qm.toml changed on disk: the map type is read again when nothing here is unsaved,
   * else the player is asked. */
  handle(e: QmEvent): void {
    if (e.type !== "workspace_changed" || e.folder !== this.folder || !/^(qm|quartermaster)\.toml$|^qm\/.*\.toml$/i.test(e.path) || this.saving) return;
    this.fileRev++;
    void this.#checkDisk();
  }

  /** Whether the file still has the map type as read; when it does not, a clean one is read again. */
  async #checkDisk(): Promise<boolean> {
    const folder = this.folder;
    const key = this.key;
    if (!folder || !key || this.loading) return true;
    let disk: string;
    try {
      disk = await this.#json(folder, key);
    } catch {
      // A file with a mistake: the view keeps what it shows, and Save says what is wrong.
      return true;
    }
    if (!this.holds(folder, key) || sameJson(disk, this.base)) return true;
    if (this.dirty) this.changedOnDisk = true;
    else {
      await this.open(folder, key);
      this.readRev++;
    }
    return false;
  }

  /** Drops the edits for what the file has now. */
  async reload(): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    this.discard();
    await this.open(folder, this.key);
    this.readRev++;
  }

  /** Writes the map type into the mod's qm.toml; one changed there since it was read only with
   * `overwrite`. */
  async save(overwrite = false): Promise<boolean> {
    const folder = this.folder;
    if (!folder || this.saving) return false;
    this.saving = true;
    this.error = null;
    try {
      if (!overwrite && !(await this.#checkDisk())) return false;
      const json = this.json;
      const r = await call(commands.engineMapTypeSave(folder, this.key, json, false), { expect: ["invalid_input", "not_found"] });
      this.base = json;
      this.changedOnDisk = false;
      this.message = r.message;
      this.warnings = r.warnings;
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    } finally {
      this.saving = false;
    }
  }

  /** Takes the map type out of the mod's qm.toml (and [map] types). */
  async remove(): Promise<boolean> {
    const folder = this.folder;
    if (!folder) return false;
    this.error = null;
    try {
      await call(commands.engineMapTypeDelete(folder, this.key), { expect: ["not_found", "invalid_input"] });
      this.reset();
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    }
  }

  discard(): void {
    this.doc = JSON.parse(this.base) as Obj;
    this.#history.clear();
    this.#rev++;
    this.sel = existingPath(this.doc, this.sel);
    this.error = null;
  }

  reset(): void {
    this.#ask++;
    this.folder = null;
    this.key = "";
    this.doc = {};
    this.base = "{}";
    this.sel = [];
    this.changedOnDisk = false;
    this.placeSet = "";
    this.drawing = false;
    this.#history.clear();
    this.#rev++;
    this.loading = false;
    this.error = null;
    this.message = null;
    this.warnings = [];
  }

  // Groups and members ---------------------------------------------------------------------------

  /** A new group: at the top level, or as a child of the group picked. */
  addGroup(child: boolean): void {
    const g = this.groupPath;
    const at: Path = child && g ? [...g, "children"] : ["groups"];
    const taken = Object.keys((getAt(this.doc, at) as Obj | undefined) ?? {});
    const name = freeName(child ? "child" : "group", taken);
    this.change(setAt(this.doc, [...at, name], { members: [], count: 10 }));
    this.sel = [...at, name];
  }

  /** Copies the group picked, with its members and children, beside it, and picks the copy. */
  duplicateGroup(): void {
    const g = this.groupPath;
    const spec = g ? getAt(this.doc, g) : undefined;
    if (!g || this.kind !== "group" || spec === undefined) return;
    const from = String(g[g.length - 1]);
    const to = freeName(from.replace(/_\d+$/, ""), groupTree(this.doc).map((n) => n.name));
    const at = [...g.slice(0, -1), to];
    this.change(setAt(this.doc, at, renameRefs(spec, from, to)));
    this.sel = at;
  }

  /** Renames the group picked, also where a rule or a placement names it; the reason it can't, else null. */
  renameGroup(to: string): "name" | "taken" | null {
    const g = this.groupPath;
    if (!g || this.kind !== "group") return null;
    const from = String(g[g.length - 1]);
    if (to === from) return null;
    if (!NAME_RE.test(to)) return "name";
    const parent = g.slice(0, -1);
    const sibs = (getAt(this.doc, parent) as Obj | undefined) ?? {};
    if (to in sibs) return "taken";
    let doc = setAt(this.doc, parent, renameKey(sibs, from, to));
    // A child's name may be another group's as well: then that one is still there to be named.
    if (g.length === 2 || !groupTree(doc).some((n) => n.name === from)) {
      for (const k of ["groups", "fixed"]) if (doc[k] !== undefined) doc = { ...doc, [k]: renameRefs(doc[k], from, to) };
    }
    this.change(doc);
    this.sel = [...parent, to];
    return null;
  }

  /** Takes away what is picked: a group with its children, a member or a fixed placement. */
  removeSelected(): void {
    if (this.sel.length === 0) return;
    const sel = this.sel;
    const up = this.kind === "member" ? sel.slice(0, -2) : [];
    if ((this.kind === "entry" || this.kind === "area") && Array.isArray(getAt(this.doc, [sel[0]])) && (getAt(this.doc, [sel[0]]) as Json[]).length === 1) {
      // Its list goes with its last entry, as a reset takes an emptied table.
      this.change(setAt(this.doc, [sel[0]], undefined));
      this.sel = [];
      return;
    }
    this.change(setAt(this.doc, sel, undefined));
    this.sel = existingPath(this.doc, up);
  }

  /** The picked group's priority moved by `by`: higher goes down earlier. */
  nudge(by: number): void {
    const g = this.groupPath;
    const spec = g ? getAt(this.doc, g) : undefined;
    if (!g || !spec || typeof spec !== "object" || Array.isArray(spec)) return;
    this.set([...g, "priority"], priorityOf(spec) + by);
  }

  /** A new entry of a list of the map type's own (a road, buildings, objects), picked. */
  addEntry(list: EntryList): void {
    const was = getAt(this.doc, [list]);
    const all = Array.isArray(was) ? was : [];
    this.change(setAt(this.doc, [list], [...all, newEntry(list)]));
    this.sel = [list, all.length];
  }

  /** An area is being drawn: the next drag on the map is it. */
  drawing = $state(false);

  /** A new area of shape `s`, picked. */
  addArea(s: Shape): void {
    const was = getAt(this.doc, ["areas"]);
    const all = Array.isArray(was) ? was : [];
    const taken = all.map((a) => String((a as Obj | null)?.name ?? ""));
    const one = withShape({ name: freeName(`area_${all.length + 1}`, taken) }, s, this.length, this.height);
    this.change(setAt(this.doc, ["areas"], [...all, one]));
    this.sel = ["areas", all.length];
    this.drawing = false;
  }

  /** Area `i` given shape `s`, as dragged on the map. */
  shapeArea(i: number, s: Shape): void {
    const a = getAt(this.doc, ["areas", i]);
    if (!a || typeof a !== "object" || Array.isArray(a)) return;
    this.change(setAt(this.doc, ["areas", i], withShape(a as Obj, s, this.length, this.height)));
    this.sel = ["areas", i];
  }

  /** The area picked made a circle, or a box again, about where it is. */
  turnArea(): void {
    const a = getAt(this.doc, this.sel);
    if (this.kind !== "area" || !a || typeof a !== "object" || Array.isArray(a)) return;
    this.change(setAt(this.doc, this.sel, asOther(a as Obj, this.length, this.height)));
  }

  /** The box group `g` stays inside, as dragged on the map: only the sides that moved. */
  shapeGroup(g: Path, was: Shape, s: Shape): void {
    if (was.kind !== "box" || s.kind !== "box") return;
    let doc = this.doc;
    const sides: [string, number, number][] = [
      ["from", was.x0, s.x0],
      ["to", was.x1, s.x1],
      ["top", was.y0, s.y0],
      ["bottom", was.y1, s.y1],
    ];
    for (const [k, a, b] of sides) if (Math.round(a) !== Math.round(b)) doc = setAt(doc, [...g, "area", k], Math.round(b));
    if (doc !== this.doc) this.change(doc);
  }

  /** The set hand placements go into ("" for none): the editor's, not the file's. */
  placeSet = $state("");

  /** A piece of the catalogue put by hand at x, y, into the set picked. */
  placeAt(kind: string, name: string, x: number, y: number): void {
    this.#place({ ...memberOf(kind, name) }, x, y);
  }

  /** A slot one of a group's members fills, put by hand at x, y. */
  placeGroupAt(group: string, x: number, y: number): void {
    this.#place({ group }, x, y);
  }

  #place(what: Obj, x: number, y: number): void {
    const was = getAt(this.doc, ["fixed"]);
    const all = Array.isArray(was) ? was : [];
    const one: Obj = { ...what, x: Math.round(x), y: Math.round(y) };
    if (this.placeSet) one.set = this.placeSet;
    this.change(setAt(this.doc, ["fixed"], [...all, one]));
    this.sel = ["fixed", all.length];
  }

  /** The placement picked switched to a slot of `group`, or back to a piece of its own. */
  setSlot(group: string | null): void {
    if (this.kind !== "fixed") return;
    const f = getAt(this.doc, this.sel);
    if (!f || typeof f !== "object" || Array.isArray(f)) return;
    this.change(setAt(this.doc, this.sel, asSlot(f as Obj, group)));
  }

  /** A piece of the catalogue as a new member of group `into` (the picked one by default); with
   * an entry of buildings or objects picked, into that entry. */
  addMember(kind: string, name: string, into: Path | null = this.groupPath): void {
    if (this.kind === "entry" && into === null) {
      const list = this.sel[0];
      const e = getAt(this.doc, this.sel);
      if (!isEntryList(list) || !e || typeof e !== "object" || Array.isArray(e)) return;
      const next = withPiece(list, e as Obj, kind, name);
      if (next) this.change(setAt(this.doc, this.sel, next));
      return;
    }
    if (!into) return;
    const list = getAt(this.doc, [...into, "members"]);
    const members = Array.isArray(list) ? list : [];
    this.change(setAt(this.doc, [...into, "members"], [...members, memberOf(kind, name)]));
    this.sel = [...into, "members", members.length];
  }

  /** Shows a piece picked on the preview: its fixed placement, member or group. */
  pick(p: PieceRef): void {
    const path = pathOfPiece(this.doc, p);
    if (path) this.sel = path;
  }

  /** Pins a piece picked on the preview where it fell (see pinPiece). */
  pin(p: PieceRef): void {
    const r = pinPiece(this.doc, p);
    if (!r) return;
    this.change(r.doc);
    this.sel = r.sel;
  }

  /** The placement picked moved a little, one key after another as one step. False when none is picked. */
  nudgePicked(dx: number, dy: number): boolean {
    if (this.kind !== "fixed") return false;
    this.moveFixed(Number(this.sel[1]), dx, dy, "nudge");
    return true;
  }

  /** A fixed placement dragged on the preview by dx, dy. */
  moveFixed(i: number, dx: number, dy: number, merge?: string): void {
    const f = getAt(this.doc, ["fixed", i]) as Obj | undefined;
    if (!f) return;
    const moved = setAt(setAt(this.doc, ["fixed", i, "x"], Math.round(Number(f.x) + dx)), ["fixed", i, "y"], Math.round(Number(f.y) + dy));
    this.change(moved, merge && `${merge}/${i}`);
    this.sel = ["fixed", i];
  }
}

export const mapEdits = new MapEditStore();
