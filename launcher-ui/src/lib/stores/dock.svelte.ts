import type { Snippet } from "svelte";
import { layout } from "./layout.svelte";

/** A panel of the tool in front, shown in the frame's right pane beside the inspector. */
export interface DockTab {
  id: string;
  label: string;
  content: Snippet;
}

/** What the tool in front puts into the right pane, and which of its tabs was left in front. */
class DockStore {
  tabs = $state.raw<DockTab[]>([]);
  /** The tab picked by hand, by what was shown with it. */
  front = $state<Record<string, string>>({});

  /** Brings a panel of `view` to the front. */
  bring(view: string, id: string): void {
    this.front[`${view}:`] = id;
    layout.showRight = true;
  }
}

export const dock = new DockStore();
