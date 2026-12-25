import { call } from "../api";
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
  found = $state.raw<EngineHits | null>(null);
  /** What replaces it, while that is asked for. */
  into = $state("");
  busy = $state(false);
  /** Bumped to bring the keys to the field. */
  asked = $state(0);
  #seq = 0;
  #folder: string | null = null;

  async run(): Promise<void> {
    const folder = engine.folder;
    const seq = ++this.#seq;
    if (folder !== this.#folder) this.found = null;
    this.#folder = folder;
    if (!folder || this.text === "") {
      this.found = null;
      return;
    }
    this.busy = true;
    try {
      const got = await call(commands.engineSearch(folder, engine.unsaved, { text: this.text, case: this.caps, word: this.word, game: this.game }));
      if (seq === this.#seq) this.found = got;
    } finally {
      if (seq === this.#seq) this.busy = false;
    }
  }

  /** Puts `into` in the place of all that is found in the mod, not saved yet. */
  async replaceAll(): Promise<void> {
    const folder = engine.folder;
    if (!folder || this.game || this.text === "") return;
    const texts = await call(commands.engineReplace(folder, engine.unsaved, { text: this.text, case: this.caps, word: this.word, game: false }, this.into));
    await engine.put(texts);
    toasts.info(t("modengine.search.replaced", { count: texts.length }));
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
