import { call, QmCommandError } from "../api";
import {
  commands,
  type ApiFunction,
  type EngineDiagnostic,
  type EngineOpen,
  type EngineEntry,
  type EngineImport,
  type EngineLibraryMod,
  type EngineLint,
  type EngineProjects,
  type EngineSymbol,
  type EngineTestPlan,
  type EngineText,
  type FieldChange,
  type FieldEdit,
  type KeyStep,
  type QmEvent,
  type TemplateInfo,
} from "../bindings";
import { setAt, unsetAt, type Json, type Obj } from "../engine/mapedit";
import { firstFile, languageOf } from "../engine/text";
import { game } from "./game.svelte";
import { sprites } from "./sprites.svelte";
import { structures } from "./structures.svelte";
import { vehicleEdits } from "./vehicles.svelte";
import { mapEdits } from "./mapedits.svelte";
import { studio } from "./studio.svelte";
import { plugins } from "./plugins.svelte";
import { layout } from "./layout.svelte";
import { live } from "./live.svelte";
import { sessions, type Session } from "./sessions.svelte";
import { toasts } from "./toasts.svelte";
import { t, t as tr } from "../i18n.svelte";

/** How long typing pauses before the fast checks run. */
export const CHECK_DELAY_MS = 300;

/** What the editor shows: a workspace mod (editable) or a library mod (read-only). */
export type EngineTarget = { kind: "workspace"; folder: string } | { kind: "library"; id: string; version: string; name: string };

export interface OpenFile {
  /** The file's path inside its mod, with `/`. */
  path: string;
  text: string;
  /** What is on disk as far as the editor knows. */
  savedText: string;
  hash: string;
  crlf: boolean;
  bom: boolean;
  readOnly: boolean;
  /** Fast-check problems for the current text. */
  problems: EngineDiagnostic[];
  /** All the fast check ever said of the file: it knows best which of it still holds. */
  said?: Set<string>;
  /** False for Lua without the game's compiler. */
  luaChecked: boolean;
  /** The file changed on disk while it had unsaved edits. */
  changedOnDisk: boolean;
  /** What `savedText` was read as, when that is a newer file than the one the edits began on. */
  disk?: { hash: string; crlf: boolean; bom: boolean } | null;
  /** Its text before each step, and after those taken back: one chain for all that edits it. */
  past: string[];
  future: string[];
  /** How many steps were made and not taken back; `past` keeps only the last of them. */
  steps: number;
}

/** What the middle shows. */
type View = "files" | Tool | PluginTab;
/** The tab of a plugin: `plugin:` and the id of its mod. */
export type PluginTab = `plugin:${string}`;
export type Tool = "studio" | "sprites" | "vehicles" | "structures" | "maps" | "table" | "sounds" | "hud" | "release";

/** Typing with shorter pauses than this is one step to take back. */
const STEP_MS = 700;
const MAX_STEPS = 200;

export function isDirty(f: OpenFile): boolean {
  return !f.readOnly && f.text !== f.savedText;
}

/** The plugin a view belongs to. */
export const pluginOf = (view: View): string | null => (view.startsWith("plugin:") ? view.slice(7) : null);

/** A step the inspector or the table made in a file. */
interface FieldStep {
  path: string;
  view: View;
  /** The file in front then, in the files' view. */
  front: string | null;
  /** How many steps the front file or tool had by then. */
  size: number;
  /** How many steps its own file had: with more or fewer now, others came after it. */
  depth: number;
  /** Those of one number are one step for whoever takes it back. */
  batch: number;
}

class EngineStore {
  projects = $state<EngineProjects | null>(null);
  library = $state<EngineLibraryMod[]>([]);
  target = $state.raw<EngineTarget | null>(null);
  tree = $state<EngineEntry[]>([]);
  treeTruncated = $state(false);
  files = $state<OpenFile[]>([]);
  active = $state<string | null>(null);
  /** The last full check of the target, when it is a workspace mod. */
  lint = $state<EngineLint | null>(null);
  linting = $state(false);
  symbols = $state.raw<EngineSymbol[]>([]);
  /** QuarterMaster's own Lua functions. */
  api = $state.raw<ApiFunction[]>([]);
  /** What is in front: the open file, or a tool (workspace mods only). */
  view = $state<View>("files");
  /** The tools with a tab, in the order opened. */
  tools = $state<(Tool | PluginTab)[]>([]);
  /** A test is being ended to start it again. */
  ending = $state(false);
  /** What a test of the open workspace mod would run. */
  testPlan = $state<EngineTestPlan | null>(null);
  /** The run id of the last test: its save backup is the one that can be put back. */
  testRun = $state<string | null>(null);
  /** The file whose earlier versions are shown. */
  history = $state<string | null>(null);
  /** The panel under the views: what it shows, or folded away. */
  panel = $state<"problems" | "search" | "test" | "changes" | null>(null);
  /** The inspector wrote into the mod since its last check: the parts of QuarterMaster it needs are turned on at the next. */
  #wantsFeatures = false;
  #lastEdit = { path: "", at: 0 };
  #editing: Promise<unknown> = Promise.resolve();
  /** The inspector's steps: the file each changed, with which view in front and after how many of its steps. */
  #fieldSteps = $state.raw<FieldStep[]>([]);
  #fieldBack = $state.raw<FieldStep[]>([]);
  #batch = 0;
  #lints = 0;
  /** A request to show a line of a file; the editor pane carries it out. */
  jumpRequest = $state<{ path: string; line: number; column: number | null; focus: boolean; near: boolean; seq: number } | null>(null);
  #jumpSeq = 0;
  /** The mod template catalog, read when first needed. */
  templates = $state<TemplateInfo[]>([]);
  /** The template dialog: a new mod from a template, or an example added to the open mod. */
  templateDialog = $state<"new" | "add" | null>(null);
  /** The template that dialog opens at; none for its first. */
  templateAsked = $state<string | null>(null);
  /** The open mod is all there: what is open from here on is remembered. */
  settled = $state(false);
  /** Set while the unsaved-changes dialog waits for an answer; with a view, it is about that one's work only. */
  pendingLeave = $state<{ resolve: (ok: boolean) => void; of: Tool | PluginTab | null } | null>(null);
  /** A library mod is being copied into the workspace. */
  copying = $state(false);
  /** Saves of one file go one after the other: the second needs what the first left on disk. */
  #saves = new Map<string, Promise<unknown>>();
  #treeTimer: ReturnType<typeof setTimeout> | undefined;
  #sendTimer: ReturnType<typeof setTimeout> | undefined;
  #listTimer: ReturnType<typeof setTimeout> | undefined;
  #treeSeq = 0;
  #checkTimers = new Map<string, ReturnType<typeof setTimeout>>();
  #checkSeq = new Map<string, number>();
  #loadSeq = 0;

  get activeFile(): OpenFile | null {
    return this.files.find((f) => f.path === this.active) ?? null;
  }

  /** Unsaved file edits, a patch in the studio, a sprite's place or a structure not saved yet. */
  get hasUnsaved(): boolean {
    return this.files.some(isDirty) || studio.dirty || sprites.dirty || structures.dirty || vehicleEdits.dirty || mapEdits.dirty || plugins.dirty.length > 0;
  }

  get folder(): string | null {
    return this.target?.kind === "workspace" ? this.target.folder : null;
  }

  async load(): Promise<void> {
    const seq = ++this.#loadSeq;
    const [projects, library] = await Promise.all([call(commands.engineProjects()), call(commands.engineLibraryMods())]);
    if (seq !== this.#loadSeq) return;
    this.projects = projects;
    this.library = library;
    // The target may have been deleted or renamed outside the launcher.
    if (this.target?.kind === "workspace" && !projects.projects.some((p) => p.folder === this.folder)) {
      if (!this.hasUnsaved) this.clear();
    }
    if (this.api.length === 0) {
      call(commands.engineApi())
        .then((a) => (this.api = a))
        .catch(() => {});
    }
    if (this.symbols.length === 0) {
      call(commands.engineSymbols())
        .then((s) => (this.symbols = s))
        .catch(() => {});
    }
  }

  /**
   * Settles unsaved edits before they would be lost (another mod, another screen, closing the
   * window): true at once when there are none, else the answer of the unsaved-changes dialog.
   * With `of`, only that tool's work is asked about, saved or dropped.
   */
  async confirmLeave(of: Tool | PluginTab | null = null): Promise<boolean> {
    // What is still being typed in a field counts too.
    await this.settle();
    if (of ? !this.dirtyIn(of) : !this.hasUnsaved) return true;
    this.pendingLeave?.resolve(false);
    return new Promise((resolve) => {
      this.pendingLeave = {
        of,
        resolve: (ok) => {
          this.pendingLeave = null;
          resolve(ok);
        },
      };
    });
  }

  /** Whether a tool has work that is not saved. */
  dirtyIn(tool: Tool | PluginTab): boolean {
    const plugin = pluginOf(tool);
    if (plugin) return plugins.dirty.includes(plugin);
    return { studio: studio.dirty, sprites: sprites.dirty, vehicles: vehicleEdits.dirty, structures: structures.dirty, maps: mapEdits.dirty, table: false, sounds: false, hud: false, release: false }[tool as Tool];
  }

  /** Saves one tool's work. */
  async saveTool(tool: Tool | PluginTab): Promise<void> {
    const plugin = pluginOf(tool);
    if (plugin) await plugins.save(plugin);
    else await { studio: () => studio.save(), sprites: () => sprites.save(), vehicles: () => vehicleEdits.save(), structures: () => structures.save(), maps: () => mapEdits.save(), table: null, sounds: null, hud: null, release: null }[tool as Tool]?.();
    this.#sayWhy();
  }

  /** Drops one tool's work. */
  discardTool(tool: Tool | PluginTab): void {
    const plugin = pluginOf(tool);
    if (plugin) plugins.drop(plugin);
    else ({ studio: () => studio.closeDraft(), sprites: () => sprites.discard(), vehicles: () => vehicleEdits.discard(), structures: () => structures.discard(), maps: () => mapEdits.discard(), table: null, sounds: null, hud: null, release: null })[tool as Tool]?.();
  }

  /** What a tool could not save it says in its own panel, which may be out of sight. */
  #sayWhy(): void {
    const disk = (path: string) => t("engine.changed_on_disk", { path });
    const why = [
      vehicleEdits.dirty && (vehicleEdits.changedOnDisk ? disk(`${vehicleEdits.tag}`) : vehicleEdits.error),
      structures.dirty && structures.changedOnDisk && disk("structures.toml"),
      mapEdits.dirty && (mapEdits.changedOnDisk ? disk("qm.toml") : mapEdits.error),
    ];
    for (const w of why) if (w) toasts.error(w);
  }

  /** Drops every unsaved edit; the files on disk stay as they are. */
  discardAll(): void {
    studio.closeDraft();
    sprites.discard();
    structures.discard();
    vehicleEdits.discard();
    mapEdits.discard();
    plugins.drop();
    for (const f of this.files) {
      if (!isDirty(f)) continue;
      this.#step(f, f.savedText);
      f.changedOnDisk = false;
      if (f.disk) Object.assign(f, f.disk, { disk: null });
    }
  }

  /** What is open and not saved, as it is remembered. */
  get #session(): Omit<Session, "at" | "picked"> {
    return {
      files: this.files.map((f) => f.path),
      active: this.active,
      view: this.view,
      tools: this.tools,
      unsaved: this.files.filter(isDirty).map((f) => ({ path: f.path, text: f.text, hash: f.hash })),
    };
  }

  /** Remembers how the open mod stands, for the next time it is opened. */
  keep(): void {
    if (this.folder && this.settled) sessions.keep(this.folder, { ...this.#session, picked: sessions.picked });
  }

  clear(): void {
    this.keep();
    this.settled = false;
    studio.reset();
    sprites.reset();
    structures.reset();
    vehicleEdits.reset();
    mapEdits.reset();
    plugins.reset();
    this.view = "files";
    this.tools = [];
    this.testPlan = null;
    this.target = null;
    this.tree = [];
    this.files = [];
    this.#fieldSteps = this.#fieldBack = [];
    toasts.clearErrors();
    // What the next mod needs is its own.
    this.#wantsFeatures = false;
    this.testRun = null;
    this.active = null;
    this.lint = null;
  }

  /**
   * Opens a mod as it was left, or with one file open: `path` when the mod has it, else its
   * first file. Unsaved edits are the caller's to settle first.
   */
  async select(target: EngineTarget, path?: string): Promise<void> {
    this.clear();
    this.target = target;
    plugins.load(this.folder).catch(() => {});
    await this.loadTree();
    if (this.target !== target) return;
    const files = this.tree.filter((e) => !e.folder).map((e) => e.path);
    const kept = this.folder && !path ? sessions.of(this.folder) : null;
    if (kept) await this.#reopen(kept, files);
    const first = path && files.includes(path) ? path : firstFile(files);
    if (first && this.target === target && this.files.length === 0 && this.tools.length === 0) await this.open(first);
    if (this.target !== target) return;
    this.settled = true;
    // What is wrong with the mod is said without being asked, once its views have drawn.
    setTimeout(() => this.target === target && !this.linting && !this.lint && void this.runLint(true), 1200);
  }

  /** The tabs of last time, and the edits that were not saved when the window was lost. */
  async #reopen(kept: Session, files: string[]): Promise<void> {
    const t = this.target;
    for (const p of kept.files) if (files.includes(p)) await this.#load(p).catch(() => {});
    if (this.target !== t) return;
    for (const u of kept.unsaved) {
      const f = this.files.find((x) => x.path === u.path);
      if (f) {
        this.#step(f, u.text);
        f.changedOnDisk = f.hash !== u.hash && isDirty(f);
        // The edits were made on another text: saving asks before it goes over the one there is.
        if (f.changedOnDisk) {
          f.disk = { hash: f.hash, crlf: f.crlf, bom: f.bom };
          f.hash = u.hash;
        }
      } else this.files = [...this.files, { path: u.path, text: u.text, savedText: "", hash: "", crlf: false, bom: false, readOnly: false, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [], steps: 0 }];
    }
    const back = this.files.filter(isDirty).map((f) => f.path);
    if (back.length > 0) toasts.info(tr("engine.put_back", { files: back.join(", ") }));
    // A plugin's tab waits for its program: it is opened from the Outline or the menu.
    this.tools = kept.tools.filter((x): x is Tool => !x.startsWith("plugin:"));
    this.active = this.files.find((f) => f.path === kept.active)?.path ?? this.files[0]?.path ?? null;
    if (this.tools.includes(kept.view as Tool)) this.view = kept.view as Tool;
    else if (this.files.length === 0 && this.tools.length > 0) this.view = this.tools[0];
  }

  async loadTree(): Promise<void> {
    const t = this.target;
    if (!t) return;
    const seq = ++this.#treeSeq;
    if (t.kind === "workspace") {
      const tree = await call(commands.engineTree(t.folder));
      if (this.target !== t || seq !== this.#treeSeq) return;
      this.tree = tree.entries;
      this.treeTruncated = tree.truncated;
    } else {
      const list = await call(commands.modFiles(t.id));
      if (this.target !== t) return;
      const folders = new Set<string>();
      for (const f of list.files) {
        const parts = f.path.split("/");
        for (let i = 1; i < parts.length; i++) folders.add(parts.slice(0, i).join("/"));
      }
      this.tree = [
        ...[...folders].map((p) => ({ path: p, folder: true, size_bytes: 0, kind: "other" as const })),
        ...list.files.map((f) => ({ path: f.path, folder: false, size_bytes: f.size_bytes, kind: kindOf(f.path) })),
      ].sort((a, b) => a.path.toLowerCase().localeCompare(b.path.toLowerCase()));
      this.treeTruncated = list.total_files > list.files.length;
    }
  }

  /** Shows a tool, in its tab. */
  show(tool: Tool | PluginTab): void {
    if (!this.folder) return;
    if (!this.tools.includes(tool)) this.tools = [...this.tools, tool];
    this.view = tool;
  }

  /** Closes a tool's tab once its unsaved edits are settled. */
  async hide(tool: Tool | PluginTab): Promise<void> {
    const plugin = pluginOf(tool);
    if (!(await this.confirmLeave(tool))) return;
    if (plugin) plugins.stop(plugin);
    const i = this.tools.indexOf(tool);
    this.tools = this.tools.filter((x) => x !== tool);
    if (this.view === tool) this.view = this.active ? "files" : (this.tools[Math.max(0, i - 1)] ?? "files");
  }

  /** Opens a file in a tab and shows it. */
  async open(path: string): Promise<void> {
    await this.#load(path);
    if (this.files.some((f) => f.path === path)) {
      this.active = path;
      this.view = "files";
    }
  }

  /** Gives a file a tab, without showing it. */
  async #load(path: string): Promise<void> {
    if (this.files.some((f) => f.path === path)) return;
    const t = this.target;
    if (!t) return;
    let file: OpenFile;
    if (t.kind === "workspace") {
      const f = await call(commands.engineFileRead(t.folder, path));
      file = { ...f, savedText: f.text, readOnly: false, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [], steps: 0 };
    } else {
      const v = await call(commands.fileView(t.id, path));
      if (v.kind !== "text" || v.text === null) {
        toasts.info(tr("engine.not_text", { path }));
        return;
      }
      file = { path, text: v.text, savedText: v.text, hash: "", crlf: false, bom: false, readOnly: true, problems: [], luaChecked: true, changedOnDisk: false, past: [], future: [], steps: 0 };
    }
    if (this.target !== t || this.files.some((f) => f.path === path)) return;
    this.files = [...this.files, file];
    this.active ??= path;
    if (!file.readOnly) this.scheduleCheck(path, 0);
  }

  /** The editor's text changed. */
  edit(path: string, text: string): void {
    const f = this.files.find((x) => x.path === path);
    if (!f || f.readOnly || f.text === text) return;
    const now = Date.now();
    if (this.#lastEdit.path === path && now - this.#lastEdit.at < STEP_MS) {
      f.text = text;
      f.future = [];
      this.scheduleCheck(path, CHECK_DELAY_MS);
    } else this.#step(f, text);
    this.#lastEdit = { path, at: now };
  }

  /** The file's text changed as one step that can be taken back. */
  #step(f: OpenFile, text: string): void {
    if (f.text === text) return;
    f.past = [...f.past.slice(-MAX_STEPS), f.text];
    f.steps++;
    f.future = [];
    f.text = text;
    this.#lastEdit = { path: "", at: 0 };
    this.scheduleCheck(f.path, CHECK_DELAY_MS);
  }

  /** The front tool's own steps, when it keeps any. */
  get #steps(): { undoSize: number; redoSize: number; undo: () => void; redo: () => void } | null {
    const plugin = pluginOf(this.view);
    if (plugin) {
      const s = plugins.live[plugin]?.state;
      return { undoSize: s?.undo ? 1 : 0, redoSize: s?.redo ? 1 : 0, undo: () => plugins.send(plugin, { type: "undo" }), redo: () => plugins.send(plugin, { type: "redo" }) };
    }
    return ({ sprites, structures, vehicles: vehicleEdits, maps: mapEdits } as Partial<Record<View, typeof sprites | typeof structures | typeof vehicleEdits | typeof mapEdits>>)[this.view] ?? null;
  }

  /** The file whose step comes next with Undo: the front one, or the one the inspector changed
   * after the front tool's last step. */
  get #undoFile(): OpenFile | null {
    const front = this.view === "files" ? this.activeFile : null;
    const last = this.#fieldSteps.at(-1);
    if (last?.view !== this.view || (front?.path ?? null) !== last.front || this.#size > last.size) return front;
    return this.files.find((f) => f.path === last.path && f.past.length > 0 && f.steps === last.depth) ?? front;
  }

  get #redoFile(): OpenFile | null {
    const front = this.view === "files" ? this.activeFile : null;
    const next = this.#fieldBack.at(-1);
    if (next?.view !== this.view || (front?.path ?? null) !== next.front || (front ? front.path !== next.path && front.future.length > 0 && !this.#fieldBack.some((s) => s.batch === next.batch && s.path === front.path) : this.#size < next.size)) return front;
    return this.files.find((f) => f.path === next.path && f.future.length > 0 && f.steps === next.depth - 1) ?? front;
  }

  /** How many steps what is in front has to take back. */
  get #size(): number {
    return this.view === "files" ? (this.activeFile?.steps ?? 0) : (this.#steps?.undoSize ?? 0);
  }

  /** The front tool's or file's last step: whether there is one to take back or do again. */
  get canUndo(): boolean {
    return (this.#undoFile?.past.length ?? 0) > 0 || (this.#steps?.undoSize ?? 0) > 0;
  }

  get canRedo(): boolean {
    return (this.#redoFile?.future.length ?? 0) > 0 || (this.#steps?.redoSize ?? 0) > 0;
  }

  undo(): void {
    const f = this.#undoFile;
    if (!f?.past.length) return this.#steps?.undo();
    this.back(f.path);
    const last = this.#fieldSteps.at(-1);
    // What was taken back may have been typed into the file after that change.
    if (last?.path !== f.path || last.view !== this.view || f.steps !== last.depth - 1) return;
    this.#fieldSteps = this.#fieldSteps.slice(0, -1);
    this.#fieldBack = [...this.#fieldBack, last];
    // The others of the same change, while they can be: a file closed or edited since keeps its part.
    const next = this.#fieldSteps.at(-1);
    if (next?.batch !== last.batch) return;
    const its = this.files.find((x) => x.path === next.path);
    if (its && its.steps === next.depth && its.past.length > 0 && this.#undoFile === its) this.undo();
    else this.#fieldSteps = this.#fieldSteps.filter((s) => s.batch !== last.batch);
  }

  redo(): void {
    const f = this.#redoFile;
    if (!f?.future.length) return this.#steps?.redo();
    this.again(f.path);
    const next = this.#fieldBack.at(-1);
    if (next?.path !== f.path || next.view !== this.view || f.steps !== next.depth) return;
    this.#fieldBack = this.#fieldBack.slice(0, -1);
    this.#fieldSteps = [...this.#fieldSteps, next];
    const more = this.#fieldBack.at(-1);
    if (more?.batch !== next.batch) return;
    const its = this.files.find((x) => x.path === more.path);
    if (its && its.steps === more.depth - 1 && its.future.length > 0 && this.#redoFile === its) this.redo();
    else this.#fieldBack = this.#fieldBack.filter((s) => s.batch !== next.batch);
  }

  /** Takes a file's last step back, whichever view made it. */
  back(path: string): void {
    const f = this.files.find((x) => x.path === path);
    const text = f?.past.at(-1);
    if (!f || text === undefined) return;
    f.future = [...f.future, f.text];
    f.past = f.past.slice(0, -1);
    f.steps--;
    f.text = text;
    this.#lastEdit = { path: "", at: 0 };
    this.scheduleCheck(path, CHECK_DELAY_MS);
  }

  again(path: string): void {
    const f = this.files.find((x) => x.path === path);
    const text = f?.future.at(-1);
    if (!f || text === undefined) return;
    f.past = [...f.past, f.text];
    f.steps++;
    f.future = f.future.slice(0, -1);
    f.text = text;
    this.#lastEdit = { path: "", at: 0 };
    this.scheduleCheck(path, CHECK_DELAY_MS);
  }

  /** The open files whose text is not on disk yet, for what reads the mod as it stands. */
  get unsaved(): EngineText[] {
    return this.files.filter(isDirty).map((f) => ({ path: f.path, text: f.text }));
  }

  /** A text of the mod as it stands; none when it has no such file. */
  async textOf(path: string): Promise<string | null> {
    if (!this.tree.some((e) => e.path === path) && !this.files.some((f) => f.path === path)) return null;
    await this.#load(path);
    return this.files.find((f) => f.path === path)?.text ?? null;
  }

  /** The same, only to look at: the file gets no tab. */
  async peek(path: string): Promise<string | null> {
    const open = this.files.find((f) => f.path === path);
    if (open) return open.text;
    if (!this.folder || !this.tree.some((e) => e.path === path)) return null;
    return (await call(commands.engineFileRead(this.folder, path))).text;
  }

  /** Puts new texts into the mod's files, not saved yet: one step to take back. */
  async put(texts: EngineText[]): Promise<void> {
    const batch = ++this.#batch;
    for (const t of texts) {
      await this.#load(t.path);
      const f = this.files.find((x) => x.path === t.path);
      if (!f || f.text === t.text) continue;
      this.#step(f, t.text);
      this.#noted(t.path, batch);
    }
  }

  /**
   * Changes keys of one thing in a file, made when the mod has none. `thing` gets the text as it
   * is by then and gives the thing's place and what a new one needs, so edits that follow one
   * another all find it.
   */
  async setFields(path: string, thing: (text: string) => Promise<{ key: KeyStep[]; first: FieldEdit[] }>, edits: FieldEdit[]): Promise<void> {
    if (path === "mod.json") {
      const run = this.#editing.then(() => this.#manifest(edits));
      this.#editing = run.catch(() => {});
      return run;
    }
    return this.change([
      {
        path,
        changes: async (text) => {
          const at = await thing(text);
          // Nothing is made only to take something out of it. Without edits, `first` is the whole thing.
          return [{ thing: at.key, edits: edits.length === 0 || edits.some((e) => e.value !== null) ? [...at.first, ...edits] : edits }];
        },
      },
    ]);
  }

  async #manifest(edits: FieldEdit[]): Promise<void> {
    const path = "mod.json";
    await this.#load(path);
    const f = this.files.find((x) => x.path === path);
    if (!f) return;
    let next: string;
    try {
      next = withJson(f.text, edits);
    } catch (e) {
      toasts.error(t("engine.json_mistake", { error: e instanceof Error ? e.message : String(e) }));
      throw e;
    }
    this.#step(f, next);
    this.#noted(path, ++this.#batch);
  }

  /** Changes several things at once, in one file or more: one step to take back. */
  change(files: { path: string; changes: (text: string) => Promise<FieldChange[]> }[]): Promise<void> {
    const batch = ++this.#batch;
    const run = files.reduce<Promise<unknown>>((after, f) => after.then(() => this.#change(f.path, f.changes, batch)), this.#editing).then(() => {});
    this.#editing = run.catch(() => {});
    return run;
  }

  /** The mod's own name for its patch file: the loader reads only one of the two. */
  #named(path: string): string {
    const has = (p: string) => this.tree.some((e) => e.path === p) || this.files.some((f) => f.path === p);
    return path === "qm.toml" && !has(path) && has("quartermaster.toml") ? "quartermaster.toml" : path;
  }

  async #change(asked: string, changes: (text: string) => Promise<FieldChange[]>, batch: number): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const path = this.#named(asked);
    if ((await this.textOf(path)) === null) {
      await call(commands.engineFileCreate(folder, path, false));
      await this.loadTree();
      await this.#load(path);
    }
    let f: OpenFile | undefined;
    let next = "";
    // What is typed into the file meanwhile stays: then the change is made again, on the new text.
    for (let from: string | null = null; from === null || f?.text !== from; ) {
      f = this.folder === folder ? this.files.find((x) => x.path === path) : undefined;
      if (!f) return;
      from = f.text;
      next = await call(commands.engineFieldEdits(from.trim() === "" ? await this.#head(path) : from, await changes(from)));
    }
    if (!f || f.text === next) return;
    this.#wantsFeatures = true;
    this.#step(f, next);
    this.#noted(path, batch);
  }

  /** What a file starts with that is made on the way. The game leaves out a mod whose qm.toml
   * states no version, so it gets mod.json's. */
  async #head(path: string): Promise<string> {
    if (path !== "qm.toml" && !/^qm\/.*\.toml$/.test(path)) return HEADS[path] ?? "";
    let version: unknown;
    try {
      version = (JSON.parse((await this.peek("mod.json")) ?? "{}") as { version?: unknown }).version;
    } catch {
      // A mod.json in the middle of being typed.
    }
    return `${HEADS["qm.toml"]}\n[manifest]\nversion = ${JSON.stringify(typeof version === "string" && version ? version : "1.0.0")}\n`;
  }

  /** A step made from outside the text, for Undo to find. */
  #noted(path: string, batch: number): void {
    this.#fieldSteps = [...this.#fieldSteps.slice(-MAX_STEPS), { path, view: this.view, front: this.view === "files" ? this.active : null, size: this.#size, depth: this.files.find((f) => f.path === path)?.steps ?? 0, batch }];
    this.#fieldBack = [];
  }

  scheduleCheck(path: string, delay: number): void {
    const folder = this.folder;
    if (!folder) return;
    clearTimeout(this.#checkTimers.get(path));
    this.#checkTimers.set(
      path,
      setTimeout(() => void this.#check(folder, path), delay),
    );
  }

  async #check(folder: string, path: string): Promise<void> {
    const f = this.files.find((x) => x.path === path);
    if (!f || this.folder !== folder) return;
    const seq = (this.#checkSeq.get(path) ?? 0) + 1;
    this.#checkSeq.set(path, seq);
    try {
      const result = await call(commands.engineCheck(folder, path, f.text), { expect: ["invalid_input", "not_found"] });
      // An answer for older text is dropped; a newer check is on its way.
      if (this.#checkSeq.get(path) !== seq || this.folder !== folder) return;
      const now = this.files.find((x) => x.path === path);
      if (!now) return;
      now.problems = result.diagnostics;
      now.said = new Set([...(now.said ?? []), ...result.diagnostics.map((d) => d.message)]);
      now.luaChecked = result.lua_checked;
    } catch {
      // A file that cannot be checked keeps its last problems.
    }
  }

  /** Saves one file. Returns false when it was not saved (changed on disk, or an error). */
  save(path: string, overwrite = false): Promise<boolean> {
    const mine = (this.#saves.get(path) ?? Promise.resolve()).then(() => this.#write(path, overwrite));
    this.#saves.set(path, mine);
    return mine;
  }

  async #write(path: string, overwrite: boolean): Promise<boolean> {
    const folder = this.folder;
    const f = this.files.find((x) => x.path === path);
    if (!folder || !f || f.readOnly) return false;
    try {
      const saved = await call(
        commands.engineFileWrite(folder, {
          path,
          text: f.text,
          expected_hash: overwrite ? null : f.hash,
          crlf: f.crlf,
          bom: f.bom,
        }),
        { expect: ["conflict"] },
      );
      const now = this.files.find((x) => x.path === path);
      if (now) {
        now.savedText = saved.text === now.text ? now.text : saved.text;
        now.hash = saved.hash;
        now.changedOnDisk = false;
        now.disk = null;
      }
      return true;
    } catch (e) {
      if (e instanceof QmCommandError && e.kind === "conflict") {
        const now = this.files.find((x) => x.path === path);
        if (now) now.changedOnDisk = true;
        toasts.error(t("engine.changed_on_disk", { path }));
      }
      return false;
    }
  }

  /** Before the game or a release takes the mod from the disk: saves what is not saved, and asks
   * only about what can't be. */
  async onDisk(): Promise<boolean> {
    await this.saveAll(false);
    return !this.hasUnsaved || this.confirmLeave();
  }

  /** Ends what is being typed in a field, and waits until it is in its file: a field writes when it
   * is left, and a save by key or F5 does not leave it. */
  async settle(): Promise<void> {
    const at = document.activeElement;
    if ((at instanceof HTMLInputElement || at instanceof HTMLTextAreaElement) && !at.closest("[data-plugin-panel]")) {
      at.blur();
      at.focus();
    }
    // The writing starts a moment later, and one may follow another.
    await Promise.resolve();
    for (let was: Promise<unknown> | null = null; was !== this.#editing; ) await (was = this.#editing);
  }

  /** Saves every file with unsaved edits, then runs the mod's full check once. */
  async saveAll(check = true): Promise<void> {
    const typing = plugins.finish();
    await this.settle();
    const dirty = this.files.filter(isDirty).map((f) => f.path);
    let any = false;
    for (const p of dirty) any = (await this.save(p)) || any;
    if (studio.dirty) any = (await studio.save()) || any;
    if (sprites.dirty) any = (await sprites.save()) || any;
    if (structures.dirty) any = (await structures.save()) || any;
    if (vehicleEdits.dirty) any = (await vehicleEdits.save()) || any;
    if (mapEdits.dirty) any = (await mapEdits.save()) || any;
    for (const p of new Set([...(typing ? [typing] : []), ...plugins.dirty])) any = (await plugins.save(p)) || any;
    this.#sayWhy();
    if (any && check) await this.runLint();
  }

  /** Saves the file and runs the full check. */
  async saveAndCheck(path: string): Promise<void> {
    await this.settle();
    // The fast checks catch up at once instead of after the typing pause.
    this.scheduleCheck(path, 0);
    if (await this.save(path)) await this.runLint();
  }

  /** Reads the file from disk again, dropping unsaved edits. */
  async reload(path: string): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    try {
      const f = await call(commands.engineFileRead(folder, path), { expect: ["not_found"] });
      const now = this.files.find((x) => x.path === path);
      if (!now) return;
      this.#step(now, f.text);
      Object.assign(now, { savedText: f.text, hash: f.hash, crlf: f.crlf, bom: f.bom, changedOnDisk: false, disk: null });
      this.scheduleCheck(path, 0);
    } catch {
      // Deleted on disk: the tab stays with its text, marked unsaved.
      const now = this.files.find((x) => x.path === path);
      if (now) {
        now.savedText = "";
        now.hash = "";
      }
    }
  }

  close(path: string): void {
    clearTimeout(this.#checkTimers.get(path));
    const i = this.files.findIndex((f) => f.path === path);
    if (i < 0) return;
    this.files = this.files.filter((f) => f.path !== path);
    if (this.active === path) this.active = this.files[Math.max(0, i - 1)]?.path ?? null;
  }

  /** The check somebody asked for: what it found is in front. */
  async check(): Promise<void> {
    if (!this.folder) return;
    this.panel = "problems";
    await this.runLint();
  }

  /** The full check; `quiet` leaves the panes as they are. */
  async runLint(quiet = false): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    // The check may add to mod.json on disk: what is typed there goes first, or it would be in the way.
    if (this.files.some((f) => f.path === "mod.json" && isDirty(f)) && (quiet || !(await this.save("mod.json")))) return;
    const n = ++this.#lints;
    this.linting = true;
    plugins.check();
    try {
      const result = await call(commands.engineLint(folder));
      // A check asked for since then knows more.
      if (n !== this.#lints) return;
      if (this.folder === folder) this.lint = result;
      if (result.diagnostics.some((d) => d.severity === "error") && !quiet) this.panel ??= "problems";
      const wanted = [...new Set(result.diagnostics.flatMap((d) => (d.feature ? [d.feature] : [])))];
      if (this.#wantsFeatures && this.folder === folder) {
        this.#wantsFeatures = false;
        if (wanted.length > 0) await this.addFeatures(wanted);
      }
      call(commands.engineProjects())
        .then((p) => (this.projects = p))
        .catch(() => {});
    } catch {
      // call() reported it.
    } finally {
      if (n === this.#lints) this.linting = false;
    }
  }

  /** Turns on parts of QuarterMaster in the mod's mod.json, then checks the mod again. */
  async addFeatures(names: string[]): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    if (this.files.some((f) => f.path === "mod.json" && isDirty(f)) && !(await this.save("mod.json"))) return;
    if (!(await call(commands.engineAddFeatures(folder, names)))) return;
    await this.reload("mod.json");
    const result = await call(commands.engineLint(folder));
    if (this.folder === folder) this.lint = result;
  }

  async create(path: string, folder: boolean): Promise<void> {
    const mod = this.folder;
    if (!mod) return;
    await call(commands.engineFileCreate(mod, path, folder));
    await this.loadTree();
    if (!folder) await this.open(path);
  }

  /** Copies a file beside itself, as it is in its tab. */
  async duplicate(path: string): Promise<void> {
    const mod = this.folder;
    if (!mod) return;
    const made = await call(commands.engineFileDuplicate(mod, path));
    await this.loadTree();
    const from = this.files.find((f) => f.path === path);
    if (from && isDirty(from)) await this.put([{ path: made, text: from.text }]);
    if (/\.(png|jpe?g|bmp)$/i.test(made)) this.openSprite(made);
    else if (!/\.(ogg|wav|mp3|flac|ttf|otf)$/i.test(made)) await this.open(made);
  }

  /** Brings files from outside into a folder of the mod; gives their paths there. */
  async importFiles(into: string, files: EngineImport[]): Promise<string[]> {
    const mod = this.folder;
    if (!mod || files.length === 0) return [];
    const made = await call(commands.engineFilesImport(mod, into, files));
    await this.loadTree();
    return made;
  }

  /** Brings files in where a mod keeps their kind: the folder its others are in, else the usual one. */
  async bring(files: EngineImport[]): Promise<string[]> {
    const into = new Map<string, EngineImport[]>();
    for (const f of files) {
      const kind = /\.(png|jpe?g|bmp)$/i.test(f.name) ? /\.(png|jpe?g|bmp)$/i : /\.(ogg|wav|mp3|flac)$/i.test(f.name) ? /\.(ogg|wav|mp3|flac)$/i : null;
      const folder = !kind ? "" : (this.#usual(kind) ?? (/\.(png|jpe?g|bmp)$/i.test(f.name) ? "images" : "sounds"));
      into.set(folder, [...(into.get(folder) ?? []), f]);
    }
    const made: string[] = [];
    for (const [folder, some] of into) made.push(...(await this.importFiles(folder, some)));
    if (made.length > 0) toasts.info(tr("engine.brought", { files: made.join(", ") }));
    return made;
  }

  /** The folder most of the mod's files of a kind are in. */
  #usual(kind: RegExp): string | null {
    const count = new Map<string, number>();
    for (const e of this.tree) if (!e.folder && kind.test(e.path) && e.path.includes("/")) count.set(e.path.slice(0, e.path.lastIndexOf("/")), (count.get(e.path.slice(0, e.path.lastIndexOf("/"))) ?? 0) + 1);
    return [...count].sort((a, b) => b[1] - a[1])[0]?.[0] ?? null;
  }

  async rename(from: string, to: string): Promise<void> {
    const mod = this.folder;
    if (!mod) return;
    const named = await call(commands.engineRenamePath(mod, this.unsaved, from, to));
    await call(commands.engineFileRename(mod, from, to));
    // Open tabs under the old name follow it.
    for (const f of this.files) {
      if (f.path === from || f.path.startsWith(`${from}/`)) {
        const next = to + f.path.slice(from.length);
        if (this.active === f.path) this.active = next;
        f.path = next;
      }
    }
    await this.loadTree();
    if (named.length === 0) return;
    await this.put(named.map((t) => ({ ...t, path: t.path === from || t.path.startsWith(`${from}/`) ? to + t.path.slice(from.length) : t.path })));
    toasts.info(tr("engine.path_changed", { files: named.map((t) => t.path).join(", ") }));
  }

  async remove(path: string): Promise<void> {
    const mod = this.folder;
    if (!mod) return;
    await call(commands.engineFileDelete(mod, path));
    for (const f of [...this.files]) if (f.path === path || f.path.startsWith(`${path}/`)) this.close(f.path);
    await this.loadTree();
  }

  /** Copies a library mod into the workspace and opens the copy. */
  async copyToWorkspace(mod: Pick<EngineLibraryMod, "id" | "version" | "name">): Promise<void> {
    if (this.copying) return;
    this.copying = true;
    try {
      const folder = await call(commands.engineCopyToWorkspace(mod.id, mod.version));
      toasts.info(t("engine.copied", { name: mod.name, folder }));
      await this.load();
      await this.select({ kind: "workspace", folder });
    } finally {
      this.copying = false;
    }
  }

  /**
   * Opens the template dialog once unsaved edits are settled: a new mod would close the open
   * one, and an example may add to its open files.
   */
  async openTemplates(mode: "new" | "add", at: string | null = null): Promise<void> {
    if (!(await this.confirmLeave())) return;
    this.templateAsked = at;
    this.templateDialog = mode;
  }

  async loadTemplates(): Promise<void> {
    if (this.templates.length === 0) this.templates = await call(commands.templatesList());
  }

  /**
   * Makes a workspace mod from a template and opens it at the template's first file. Unsaved
   * edits are settled first; false when the user kept them. Name and id problems are thrown
   * for the dialog to show.
   */
  async createFromTemplate(t: TemplateInfo, name: string, modId: string): Promise<boolean> {
    if (!(await this.confirmLeave())) return false;
    const folder = await call(commands.templateCreate(t.id, name, modId), { expect: ["conflict", "invalid_input"] });
    await this.load();
    this.view = "files";
    await this.select({ kind: "workspace", folder }, t.open);
    toasts.info(tr("engine.made", { name, template: t.name, folder }));
    return true;
  }

  /**
   * Adds a template's example to the open workspace mod, then shows its first file and checks
   * the mod. Unsaved edits are settled first; false when the user kept them.
   */
  async addExample(t: TemplateInfo): Promise<boolean> {
    const folder = this.folder;
    if (!folder) return false;
    if (!(await this.confirmLeave())) return false;
    const changed = await call(commands.templateAdd(folder, t.id), { expect: ["conflict"] });
    if (this.folder !== folder) return true;
    await this.loadTree();
    // Tabs of the changed files show what is on disk now.
    for (const p of changed) if (this.files.some((f) => f.path === p)) await this.reload(p);
    const first = changed.includes(t.open) ? t.open : changed.find((p) => p !== "mod.json");
    if (first && this.tree.some((e) => e.path === first)) await this.open(first);
    this.view = "files";
    toasts.info(tr("engine.added_example", { name: t.name, count: changed.length }));
    void this.runLint();
    return true;
  }

  /**
   * Shows a mod in QM Engine: a workspace mod's folder to edit, else the library copy
   * read-only. Unsaved edits are settled first.
   */
  async openMod(mod: { id: string; name: string; version: string }, workspace: boolean): Promise<void> {
    const open = this.folder && this.projects?.projects.find((x) => x.folder === this.folder)?.id;
    if (!(workspace && open === mod.id) && !(await this.confirmLeave())) return;
    if (workspace) {
      if (!this.projects) await this.load();
      const p = this.projects?.projects.find((x) => x.id === mod.id);
      if (p) {
        if (this.folder !== p.folder) await this.select({ kind: "workspace", folder: p.folder });
        return;
      }
    }
    await this.select({ kind: "library", id: mod.id, version: mod.version, name: mod.name });
  }

  /** What the launcher asked for: a mod, and a patch of it in the Patch Studio. */
  async openAsked(what: EngineOpen): Promise<void> {
    await this.openMod(what, what.workspace);
    if (what.patch) await this.openPatch(what, what.patch);
  }

  async openPatch(mod: { id: string }, patchId: string): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    this.show("studio");
    if (studio.dirty && !(await this.confirmLeave())) return;
    await studio.load(folder);
    const bare = (id: string) => (id.startsWith(`${mod.id}:`) ? id.slice(mod.id.length + 1) : id);
    const p = studio.patches?.patches.find((x) => x.draft.id === patchId || bare(x.draft.id) === bare(patchId));
    if (p?.editable) await studio.edit(p);
    else if (p) toasts.info(t("engine.not_in_qm", { name: p.draft.name || p.draft.id, file: p.at.file }));
  }

  /** Shows an image of the open workspace mod in the sprite line-up. */
  openSprite(path: string): void {
    if (!this.folder) return;
    this.show("sprites");
    sprites.request = path;
  }

  /** Shows `line` of `path` in the editor (the file opens when it is not). */
  jumpTo(path: string, line: number, column: number | null = null, focus = true, near = false): void {
    this.jumpRequest = { path, line, column, focus, near, seq: ++this.#jumpSeq };
  }

  async loadTestPlan(): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    const plan = await call(commands.engineTestPlan(folder));
    if (this.folder === folder) this.testPlan = plan;
  }

  /** Test in game: what stands in its way is said in the panel. A test that runs is ended first, so
   * that the next one has what was changed. */
  async test(): Promise<void> {
    if (live.ready && !this.ending) {
      this.ending = true;
      try {
        if (!(await this.onDisk()) || !(await live.end())) return;
      } finally {
        this.ending = false;
      }
    } else if (game.isBusy) return;
    if (this.testPlan?.blocked) {
      this.panel = "test";
      return;
    }
    await this.startTest();
  }

  /** Hands the running test what changed in the mod's tables, without starting it again. */
  async send(): Promise<void> {
    if (this.folder && live.ready && !this.ending && (await this.onDisk()) && this.folder) await live.send(this.folder, false);
  }

  /** Runs the test once unsaved edits are settled, so the game runs what the editor shows. */
  async startTest(): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    if (!(await this.onDisk())) return;
    this.testRun = null;
    const status = await call(commands.engineTestLaunch(folder, { start: layout.testStart, own_career: layout.testCareer }));
    game.started(status);
    live.first = layout.testFirst[folder] ?? "";
    live.look();
    this.panel = "test";
    const runs = status.profile_id ? await call(commands.runsList(status.profile_id)).catch(() => []) : [];
    this.testRun = runs[0]?.run_id ?? null;
  }

  async reveal(): Promise<void> {
    const mod = this.folder;
    if (mod) await call(commands.engineReveal(mod));
  }

  handle(e: QmEvent): void {
    // Nothing to keep current until QM Engine has been opened.
    if (this.projects === null) return;
    if (e.type === "invalidated" && (e.scope === "settings" || e.scope === "mods")) this.load().catch(() => {});
    if (e.type !== "workspace_changed") return;
    sprites.handle(e);
    structures.handle(e);
    mapEdits.handle(e);
    vehicleEdits.handle(e);
    // A change of many files says so for each of them: one reading does for all.
    if (this.folder !== e.folder) {
      // Another mod changed: only the list may differ (a new mod.json, a new folder).
      clearTimeout(this.#listTimer);
      this.#listTimer = setTimeout(() => void this.load().catch(() => {}), 150);
      return;
    }
    clearTimeout(this.#treeTimer);
    this.#treeTimer = setTimeout(() => void this.loadTree().catch(() => {}), 60);
    if (layout.testSend && live.ready && /\.toml$/i.test(e.path)) {
      clearTimeout(this.#sendTimer);
      this.#sendTimer = setTimeout(() => void (live.ready && this.folder && live.send(this.folder, true).catch(() => {})), 300);
    }
    const f = this.files.find((x) => x.path === e.path);
    if (!f) return;
    void this.#onDiskChange(f.path);
  }

  /** A file open in a tab changed on disk: a clean tab reloads or closes with its file, an edited one
   * is marked. */
  async #onDiskChange(path: string, again = false): Promise<void> {
    const folder = this.folder;
    if (!folder) return;
    let disk;
    try {
      disk = await call(commands.engineFileRead(folder, path), { expect: ["not_found", "invalid_input"] });
    } catch (e) {
      if (!(e instanceof QmCommandError && e.kind === "not_found")) return;
      // Some programs save by taking the old file away first: a moment later it is there again.
      if (!again) return void setTimeout(() => void this.#onDiskChange(path, true), 700);
      const gone = this.files.find((x) => x.path === path);
      if (!gone || this.folder !== folder) return;
      if (isDirty(gone)) Object.assign(gone, { savedText: "", hash: "" });
      else {
        this.close(path);
        toasts.info(t("engine.gone_from_disk", { path }));
      }
      return;
    }
    const f = this.files.find((x) => x.path === path);
    // Our own save, or nothing new.
    if (!f || disk.hash === f.hash) return;
    if (isDirty(f)) {
      // What differs from the file as it is now is what the marks and the list of changes show, and
      // each place can be put back to it. Its old hash stays: saving over it is asked about.
      f.savedText = disk.text;
      const read = { hash: disk.hash, crlf: disk.crlf, bom: disk.bom };
      if (isDirty(f)) Object.assign(f, { changedOnDisk: true, disk: read });
      else Object.assign(f, read, { changedOnDisk: false, disk: null });
    } else {
      this.#step(f, disk.text);
      Object.assign(f, { savedText: disk.text, hash: disk.hash, crlf: disk.crlf, bom: disk.bom });
      this.scheduleCheck(path, 0);
    }
  }
}

/** A JSON file's text with keys set or taken out; its other keys keep their order. */
function withJson(text: string, edits: FieldEdit[]): string {
  let doc = JSON.parse(text) as Obj;
  for (const e of edits) doc = e.value === null ? unsetAt(doc, e.key, 0) : setAt(doc, e.key, e.value as Json);
  return `${JSON.stringify(doc, null, 2)}\n`;
}

/** What a file the inspector makes starts with, so other editors know its keys. */
const HEADS: Record<string, string> = {
  "qm.toml": "#:schema https://gamiseus.github.io/schemas/qm.schema.json\n",
  "structures.toml": "#:schema https://gamiseus.github.io/schemas/structures.schema.json\n",
};

function kindOf(path: string): EngineEntry["kind"] {
  const l = languageOf(path);
  if (l !== "text") return l;
  const ext = path.toLowerCase().split(".").pop() ?? "";
  if (["png", "jpg", "jpeg", "bmp", "gif", "webp", "tga"].includes(ext)) return "image";
  if (["ogg", "wav", "mp3", "flac"].includes(ext)) return "audio";
  if (["txt", "cfg", "ini", "csv", "glsl"].includes(ext)) return "text";
  return "other";
}

export const engine = new EngineStore();
