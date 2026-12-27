import { listen } from "@tauri-apps/api/event";
import { call } from "../api";
import { commands, type EngineDiagnostic, type ErrorKind, type PaintKind, type Painters, type PluginInfo, type PluginPlace } from "../bindings";
import { themeColours, thingsOf, type PanelRow, type PluginState } from "../engine/plugins";
import { isMock } from "../events";
import { i18n } from "../i18n.svelte";
import { app } from "./app.svelte";
import { engine } from "./engine.svelte";
import { toasts } from "./toasts.svelte";

const EVENT = "qm://plugin";
/** How long a plugin may take to save before QM Engine goes on without its answer. */
const SAVE_MS = 15_000;

/** Lines kept of what a plugin prints. */
const LINES = 300;

/** What a file is for the choice of its program; null for one that has its own, or none. */
const kindOf = (path: string): PaintKind | null => (/\.svg$/i.test(path) ? "drawing" : /\.(png|jpe?g|bmp|ora|psd)$/i.test(path) ? "picture" : null);

/** What is said in the view itself. */
const QUIET: ErrorKind[] = ["internal", "invalid_input", "not_found"];

/** A plugin that was started. */
interface Live {
  run: number;
  ready: boolean;
  panels: Record<string, PanelRow[]>;
  state: PluginState;
  problems: EngineDiagnostic[];
  /** Why it stopped; null while it runs. */
  died: string | null;
  /** Its files changed while it has something unsaved: it starts again after that. */
  stale: boolean;
}

interface Said {
  id: string;
  run: number;
  line: string | null;
}

const fresh = (): Live => ({ run: 0, ready: false, panels: {}, state: {}, problems: [], died: null, stale: false });

/** QM Engine's plugins: which this mod uses, and what those that run show and say. */
class PluginStore {
  list = $state<PluginInfo[]>([]);
  live = $state<Record<string, Live>>({});
  /** What each printed since the mod was opened, its errors included. */
  printed = $state<Record<string, string[]>>({});
  /** The programs for pictures and for drawings, once they were looked for. */
  painters = $state<Painters | null>(null);
  /** The question which of them to use is open; with a path, that picture opens after it. */
  picking = $state<{ kind: PaintKind; path?: string } | null>(null);
  #folder: string | null = null;
  #turn = 0;
  /** Lines for a plugin that is still starting. */
  #waiting = new Map<string, object[]>();
  #answers = new Map<number, (ok: boolean) => void>();
  /** Where each window goes that is being moved now. */
  #places = new Map<string, PluginPlace | null>();
  #listening = false;
  /** Starts and stops go one after the other, so a restart never ends the new one. */
  #queue: Promise<unknown> = Promise.resolve();
  #sent: Promise<unknown> = Promise.resolve();
  /** The newest start that answered: until the next one does, only later ones count. */
  #last = 0;

  get on(): PluginInfo[] {
    return this.list.filter((p) => p.on && !p.problem);
  }

  get problems(): EngineDiagnostic[] {
    return Object.values(this.live).flatMap((l) => l.problems);
  }

  get dirty(): string[] {
    return Object.entries(this.live).flatMap(([id, l]) => (l.state.dirty ? [id] : []));
  }

  info(id: string): PluginInfo | null {
    return this.list.find((p) => p.id === id) ?? null;
  }

  async load(folder: string | null): Promise<void> {
    if (folder !== this.#folder) this.reset();
    this.#folder = folder;
    if (!folder) return;
    const list = await call(commands.enginePlugins(folder));
    if (this.#folder === folder) this.list = list;
    this.painters ??= await call(commands.painters());
    this.greet();
  }

  /** Picks the program that is asked for; null for the one Windows has. */
  async pick(path: string | null): Promise<void> {
    this.painters = await call(commands.painterSet(this.picking?.kind ?? "picture", path));
    this.greet();
    const after = this.picking?.path;
    this.picking = null;
    if (after) this.#outside(after);
  }

  /** The first picture and the first drawing ask for the program: Windows often has only a viewer. */
  #outside(path: string): void {
    const kind = kindOf(path);
    if (kind && this.painters?.[kind].unasked) this.picking = { kind, path };
    else this.#ask(commands.enginePluginFile(this.#folder ?? "", path));
  }

  async set(id: string, on: boolean, everywhere = false): Promise<void> {
    if (!this.#folder) return;
    if (!on) this.stop(id);
    this.list = await call(commands.enginePluginSet(this.#folder, id, on, everywhere));
  }

  /** Adds the plugin in a folder or a zip. Returns its id. */
  async add(path: string): Promise<string | null> {
    if (!this.#folder) return null;
    const id = await call(commands.enginePluginAdd(this.#folder, path));
    await this.load(this.#folder);
    return id;
  }

  /** Makes one to start from, and turns it on: its code is QuarterMaster's own so far. */
  async make(name: string, inMod: boolean): Promise<string | null> {
    if (!this.#folder) return null;
    const id = await call(commands.enginePluginNew(this.#folder, name, inMod));
    await this.set(id, true);
    return id;
  }

  async remove(id: string): Promise<void> {
    if (!this.#folder) return;
    this.stop(id);
    this.list = await call(commands.enginePluginRemove(this.#folder, id));
  }

  /** Shows its folder in Explorer; without one, the folder plugins are kept in. */
  async reveal(id: string | null): Promise<void> {
    if (this.#folder) await call(commands.enginePluginReveal(this.#folder, id));
  }

  #print(id: string, text: string): void {
    this.printed[id] = [...(this.printed[id] ?? []), text].slice(-LINES);
  }

  reset(): void {
    for (const id of Object.keys(this.live)) this.stop(id);
    this.list = [];
    this.printed = {};
    this.#folder = null;
  }

  #hello(): object {
    const s = app.settings;
    return { type: "hello", theme: themeColours(), scale: (s?.text_scale ?? 1) * window.devicePixelRatio, language: i18n.locale, painter: this.painters?.picture.picked?.name, drawer: this.painters?.drawing.picked?.name };
  }

  /** The theme or the text size changed. */
  greet(): void {
    for (const id of Object.keys(this.live)) if (this.live[id].ready) this.send(id, this.#hello());
  }

  /** Starts it unless it runs. */
  async start(id: string): Promise<void> {
    if (!this.#folder || (this.live[id] && this.live[id].died === null)) return;
    this.#listen();
    this.live[id] = fresh();
    const folder = this.#folder;
    const mine = this.live[id];
    const started = this.#queue.then(async () => {
      if (this.live[id] !== mine) return;
      try {
        const run = await call(commands.pluginStart(folder, id, JSON.stringify(this.#hello())), { expect: QUIET });
        this.#last = Math.max(this.#last, run);
        mine.run = run;
      } catch (e) {
        mine.died = e instanceof Error ? e.message : String(e);
      }
    });
    this.#queue = started;
    await started;
  }

  stop(id: string): void {
    if (!this.live[id]) return;
    delete this.live[id];
    this.#waiting.delete(id);
    this.#queue = this.#queue.then(() => call(commands.pluginStop(id)).catch(() => {}));
  }

  async restart(id: string): Promise<void> {
    const open = this.live[id]?.state.open;
    this.stop(id);
    const kind = this.info(id)?.kinds.find((k) => k.id === open?.kind);
    const thing = kind && thingsOf(kind, engine.tree).find((x) => x.id === open?.id);
    if (thing) this.#waiting.set(id, [{ type: "open", ...open, path: thing.path }]);
    await this.start(id);
  }

  send(id: string, message: object): void {
    const l = this.live[id];
    if (!l?.ready) {
      this.#waiting.set(id, [...(this.#waiting.get(id) ?? []), message]);
      return;
    }
    const line = JSON.stringify(message);
    // One after the other: a value has to be there before the save that follows it.
    if (l.died === null) this.#sent = this.#sent.then(() => call(commands.pluginSend(id, line), { expect: QUIET }).catch(() => {}));
  }

  /** Ends what is being typed in a plugin's panel, so that a save has it too. Returns that plugin:
   * its word that it has something unsaved comes later. */
  finish(): string | null {
    const at = document.activeElement;
    const panel = at instanceof HTMLInputElement ? at.closest<HTMLElement>("[data-plugin-panel]") : null;
    if (!panel) return null;
    (at as HTMLInputElement).blur();
    return panel.dataset.pluginPanel ?? null;
  }

  /** Shows one of its things, or its form for a new one. */
  show(id: string, message?: { type: "open"; kind: string; id: string; path: string } | { type: "new"; kind: string }): void {
    engine.show(`plugin:${id}`);
    if (message) this.send(id, message);
    void this.start(id);
  }

  /** Puts its window somewhere, or away. One at a time and the newest last: calls that overlap can
   * end in any order, which left the window over a question that had opened. */
  place(id: string, place: PluginPlace | null): void {
    const moving = this.#places.has(id);
    this.#places.set(id, place);
    if (!moving) void this.#move(id);
  }

  async #move(id: string): Promise<void> {
    for (let sent: PluginPlace | null | undefined; sent !== this.#places.get(id); ) {
      sent = this.#places.get(id) ?? null;
      await call(commands.pluginPlace(id, sent)).catch(() => {});
    }
    this.#places.delete(id);
  }

  save(id: string): Promise<boolean> {
    // One that has stopped can't answer.
    if (!this.live[id] || this.live[id].died !== null) return Promise.resolve(false);
    const turn = ++this.#turn;
    return new Promise((resolve) => {
      const done = (ok: boolean) => {
        clearTimeout(timer);
        this.#answers.delete(turn);
        resolve(ok);
      };
      const timer = setTimeout(() => done(false), SAVE_MS);
      this.#answers.set(turn, done);
      this.send(id, { type: "save", turn });
    });
  }

  check(): void {
    for (const id of Object.keys(this.live)) this.send(id, { type: "check", turn: 0 });
  }

  /** Drops what is unsaved, in one plugin or in all. */
  drop(only?: string): void {
    for (const id of this.dirty.filter((x) => only === undefined || x === only)) {
      this.send(id, { type: "drop" });
      this.live[id].state.dirty = false;
    }
  }

  #listen(): void {
    if (this.#listening) return;
    this.#listening = true;
    if (isMock()) window.addEventListener(EVENT, (e) => this.#said((e as CustomEvent<Said>).detail));
    else listen<Said>(EVENT, (e) => this.#said(e.payload)).catch((e: unknown) => console.error("plugin listen failed", e));
  }

  #said({ id, run, line }: Said): void {
    const l = this.live[id];
    // Before the start's answer the run is not known yet: the first line tells it, unless it
    // is a late one of the start before.
    if (!l || (l.run === 0 ? run <= this.#last : run !== l.run)) return;
    l.run = run;
    if (line === null) {
      l.ready = false;
      l.panels = {};
      l.died ??= "";
      return;
    }
    let m: Record<string, unknown>;
    try {
      m = JSON.parse(line) as Record<string, unknown>;
    } catch {
      this.#print(id, line);
      return;
    }
    if (m.type === "ready") {
      l.ready = true;
      for (const w of this.#waiting.get(id) ?? []) this.send(id, w);
      this.#waiting.delete(id);
    } else if (m.type === "panel") l.panels[String(m.name)] = m.rows as PanelRow[];
    else if (m.type === "state") {
      l.state = m.state as PluginState;
      if (l.stale && !l.state.dirty) void this.restart(id);
    } else if (m.type === "changed") {
      l.stale = true;
      if (!l.state.dirty) void this.restart(id);
    }
    else if (m.type === "problems") l.problems = (m.list as { severity?: string; text: string; path?: string; line?: number }[]).map((p) => ({
      path: p.path ?? null,
      key: [],
      line: p.line ?? null,
      column: null,
      end_line: null,
      end_column: null,
      severity: p.severity === "error" ? "error" : "warning",
      message: p.text,
      feature: null, fixes: [],
      source: id,
    }));
    else if (m.type === "say") toasts.info(String(m.text));
    else if (m.type === "outside") this.#outside(String(m.path));
    else if (m.type === "painter") this.picking = { kind: kindOf(String(m.path ?? "")) ?? "picture" };
    else if (m.type === "need") this.#ask(commands.enginePluginRequire(this.#folder ?? "", String(m.id), String(m.range)));
    else if (m.type === "feature") engine.addFeatures([String(m.name)]).catch(() => {});
    else if (m.type === "show") void engine.open(String(m.path)).then(() => typeof m.line === "number" && engine.jumpTo(String(m.path), m.line)).catch(() => {});
    else if (m.type === "saved") {
      this.#answers.get(Number(m.turn))?.(m.ok === true);
      if (m.ok !== true && m.why) toasts.info(String(m.why));
    } else if (m.type === "touched") {
      // The view was clicked: the keys go there now, not to a field.
      const view = document.querySelector<HTMLElement>("[data-plugin-view]");
      if (view && document.activeElement !== view) view.focus({ preventScroll: true });
    } else if (m.type === "died") {
      l.died = String(m.text);
      this.#print(id, String(m.trace));
    } else if (m.type === "log") this.#print(id, String(m.text));
  }

  #ask(what: Parameters<typeof call>[0]): void {
    call(what).catch(() => {});
  }
}

export const plugins = new PluginStore();
