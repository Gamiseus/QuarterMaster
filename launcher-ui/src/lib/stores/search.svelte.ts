import { call, errorText } from "../api";
import { commands, type EngineHit, type EngineHits } from "../bindings";
import { engine } from "./engine.svelte";
import { studio } from "./studio.svelte";
import { toasts } from "./toasts.svelte";
import { t } from "../i18n.svelte";

/** The search through all files of the open mod, or the game's own. What was found stays until
 * something else is looked for. */
class SearchStore {
  text = $state("");
  caps = $state(false);
  word = $state(false);
  game = $state(false);
  pattern = $state(false);
  /** Why the pattern can't be read. */
  wrong = $state("");
  found = $state.raw<EngineHits | null>(null);
  /** What replaces it, while that is asked for. */
  into = $state("");
  busy = $state(false);
  replacing = $state(false);
  /** Bumped to bring the keys to the field. */
  asked = $state(0);
  #seq = 0;
  #folder: string | null = null;

  get #ask() {
    return { text: this.text, case: this.caps, word: this.word, game: this.game, pattern: this.pattern };
  }

  async run(): Promise<void> {
    const folder = engine.folder;
    const seq = ++this.#seq;
    if (folder !== this.#folder) this.found = null;
    this.#folder = folder;
    if (!folder || this.text === "") {
      this.wrong = "";
      this.found = null;
      return;
    }
    this.busy = true;
    try {
      const got = await call(commands.engineSearch(folder, engine.unsaved, this.#ask), { expect: ["invalid_input"] });
      if (seq !== this.#seq) return;
      this.found = got;
      this.wrong = "";
    } catch (e) {
      if (seq !== this.#seq) return;
      this.found = null;
      this.wrong = errorText(e);
    } finally {
      if (seq === this.#seq) this.busy = false;
    }
  }

  /** Puts `into` in the place of all that is found in the mod, or in one line, not saved yet. */
  async replace(only: Pick<EngineHit, "path" | "line"> | null = null): Promise<void> {
    const folder = engine.folder;
    if (!folder || this.game || this.text === "" || this.replacing) return;
    this.replacing = true;
    try {
      const texts = await call(commands.engineReplace(folder, engine.unsaved, this.#ask, this.into, only && { path: only.path, line: only.line }));
      if (engine.folder !== folder) return;
      await engine.put(texts);
      // The list is of the new text before its lines can be pressed again.
      await this.run();
      if (!only) toasts.info(t("modengine.search.replaced", { count: texts.length }));
    } finally {
      this.replacing = false;
    }
  }

  /** Opens the panel; `text` is looked for at once. */
  open(text = "", game: boolean | null = null): void {
    engine.panel = "search";
    if (game !== null) this.game = game;
    if (text !== "") this.text = text;
    this.asked++;
  }

  async show(h: Pick<EngineHit, "path" | "line" | "column">, game: boolean, focus = true): Promise<void> {
    if (!game) {
      await engine.open(h.path);
      engine.jumpTo(h.path, h.line, h.column, focus);
      return;
    }
    const folder = engine.folder;
    if (!folder) return;
    engine.show("studio");
    await studio.showLine(folder, h.path, h.line, focus);
  }
}

export const search = new SearchStore();
