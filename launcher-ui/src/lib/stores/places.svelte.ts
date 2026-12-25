import { toolOf } from "../engine/things";
import { engine, type PluginTab, type Tool } from "./engine.svelte";
import { outline } from "./outline.svelte";

/** Somewhere in the mod one has been: what was in front, and what was picked. */
export interface Place {
  view: "files" | Tool | PluginTab;
  file: string | null;
  picked: string | null;
}

const MAX = 60;
const same = (a: Place, b: Place) => a.view === b.view && a.file === b.file && a.picked === b.picked;

/** The places of the open mod in the order they were visited, to go back to and forward again. */
class PlaceStore {
  #folder: string | null = null;
  #all = $state.raw<Place[]>([]);
  #at = $state(-1);

  readonly canBack = $derived(this.#at > 0);
  readonly canForward = $derived(this.#at < this.#all.length - 1);

  /** The last places, latest first, each once and without the one that is shown. */
  readonly recent = $derived.by(() => {
    const now = this.#all[this.#at];
    const out: Place[] = [];
    for (const p of [...this.#all].reverse()) if (!(now && same(p, now)) && !out.some((x) => same(x, p))) out.push(p);
    return out;
  });

  /** What is shown now; called once it has settled. */
  note(): void {
    if (engine.folder !== this.#folder) {
      this.#folder = engine.folder;
      this.#all = [];
      this.#at = -1;
    }
    if (!engine.folder || !engine.settled) return;
    const p: Place = { view: engine.view, file: engine.view === "files" ? engine.active : null, picked: outline.picked };
    if (this.#at >= 0 && same(this.#all[this.#at], p)) return;
    this.#all = [...this.#all.slice(0, this.#at + 1), p].slice(-MAX);
    this.#at = this.#all.length - 1;
  }

  /** One place back (-1) or forward (1). */
  async step(by: 1 | -1): Promise<void> {
    const p = this.#all[this.#at + by];
    if (!p) return;
    this.#at += by;
    await this.go(p);
  }

  async go(p: Place): Promise<void> {
    outline.picked = p.picked;
    const r = p.picked ? outline.row : null;
    if (p.view === "files") {
      if (p.file && engine.tree.some((e) => e.path === p.file)) await engine.open(p.file);
      else engine.view = "files";
      // The same file holds many things: the picked one's lines come into view.
      if (r?.things.some((t) => t.file === p.file && t.line > 0)) await outline.lines(r);
    } else if (r && toolOf(r) === p.view) await outline.view(r);
    else engine.show(p.view);
  }
}

export const places = new PlaceStore();
