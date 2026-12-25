import type { ThingKind } from "../bindings";

const KEY = "qm.engine.layout";

interface Kept {
  left: number;
  right: number;
  bottom: number;
  /** The list beside a plugin's view. */
  side: number;
  showLeft: boolean;
  showRight: boolean;
  /** The sections of the panels at the right that are folded, by their id. */
  folded: Record<string, boolean>;
  /** The kind the table shows, and the columns turned on or off by hand, by kind. */
  table: ThingKind | null;
  columns: Partial<Record<ThingKind, Record<string, boolean>>>;
}

const START: Kept = { left: 280, right: 380, bottom: 180, side: 190, showLeft: true, showRight: true, folded: {}, table: null, columns: {} };

/** QM Engine window's panes: how large they are and which are open; remembered on this computer. */
class LayoutStore {
  left = $state(START.left);
  right = $state(START.right);
  bottom = $state(START.bottom);
  side = $state(START.side);
  showLeft = $state(true);
  showRight = $state(true);
  folded = $state.raw<Record<string, boolean>>({});
  table = $state<ThingKind | null>(null);
  columns = $state.raw<Kept["columns"]>({});
  /** What the left pane shows; "side" is the right pane, where the window has no room for both. */
  tab = $state<"outline" | "files" | "side">("outline");

  constructor() {
    try {
      Object.assign(this, { ...START, ...(JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<Kept>) });
    } catch {
      // Unreadable or blocked: the panes start as they are built.
    }
  }

  keep(): void {
    const { left, right, bottom, side, showLeft, showRight, folded, table, columns } = this;
    try {
      localStorage.setItem(KEY, JSON.stringify({ left, right, bottom, side, showLeft, showRight, folded, table, columns } satisfies Kept));
    } catch {
      // Storage can be blocked; the sizes then last for this session only.
    }
  }

  reset(): void {
    // The table is no pane.
    Object.assign(this, { ...START, table: this.table, columns: this.columns });
  }
}

export const layout = new LayoutStore();
