/** Pieces and groups pulled out of their lists with the pointer. The window's own drag and drop is
 * for files from outside: while it is on, a page's never starts on Windows. */

export interface Pulled {
  what: { piece: string } | { group: string };
  label: string;
  picture?: string;
}

/** Sent to what is under the pointer when it is let go. */
export interface Dropped {
  what: Pulled["what"];
  clientX: number;
  clientY: number;
}
export const DROP = "mapdrop";

class PullStore {
  /** What is on its way, where the pointer is, and what it is over. */
  now = $state.raw<(Pulled & { x: number; y: number; over: Element | null }) | null>(null);
}
export const pull = new PullStore();

/** Lets `node` be pulled; `of` says what it stands for. A press without a move stays a click. */
export function pullable(node: HTMLElement, of: () => Pulled) {
  let from: { x: number; y: number } | null = null;
  let moved = false;

  function end() {
    from = null;
    pull.now = null;
    removeEventListener("keydown", key, true);
  }
  function key(e: KeyboardEvent) {
    if (e.key !== "Escape" || !pull.now) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    end();
  }
  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    from = { x: e.clientX, y: e.clientY };
    moved = false;
    node.setPointerCapture(e.pointerId);
  }
  function move(e: PointerEvent) {
    if (!from) return;
    const [x, y] = [e.clientX, e.clientY];
    if (!moved) {
      if (Math.hypot(x - from.x, y - from.y) < 5) return;
      moved = true;
      addEventListener("keydown", key, true);
    }
    pull.now = { ...of(), x, y, over: document.elementFromPoint(x, y) };
  }
  function up(e: PointerEvent) {
    const what = pull.now?.what;
    end();
    if (what) document.elementFromPoint(e.clientX, e.clientY)?.dispatchEvent(new CustomEvent<Dropped>(DROP, { bubbles: true, detail: { what, clientX: e.clientX, clientY: e.clientY } }));
  }
  /** Letting go of what was pulled is no click on it. */
  function click(e: MouseEvent) {
    if (!moved || e.detail === 0) return;
    moved = false;
    e.preventDefault();
    e.stopImmediatePropagation();
  }

  node.addEventListener("pointerdown", down);
  node.addEventListener("pointermove", move);
  node.addEventListener("pointerup", up);
  node.addEventListener("pointercancel", end);
  node.addEventListener("click", click, true);
  return { destroy: end };
}
