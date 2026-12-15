import { listen } from "@tauri-apps/api/event";
import { call } from "./api";
import { commands, type OpenRequest } from "./bindings";
import { isMock } from "./events";

/** Sent by the launcher when Windows hands it a `qm://` link or a `.qmpack` file. */
const OPEN_EVENT = "qm://open";
/** Mock mode: dispatched on `window` by `__qmMockOpen`. */
export const MOCK_OPEN_EVENT = "qm-mock-open";

declare global {
  interface Window {
    /** Mock mode only: simulates links or modpack files opened from Windows (used by e2e specs). */
    __qmMockOpen?: (requests: OpenRequest[]) => void;
  }
}

/**
 * Calls `handler` with each link or modpack file Windows asked the launcher to open: those that
 * came with its start, then each one as it arrives. Returns the unsubscribe.
 */
export function onOpenRequest(handler: (r: OpenRequest) => void): () => void {
  let disposed = false;
  const take = () =>
    call(commands.openRequestsTake())
      .then((list) => {
        if (!disposed) list.forEach(handler);
      })
      .catch(() => {
        // call() already reported it.
      });
  let unlisten = () => {};
  if (isMock()) {
    const listener = () => void take();
    window.addEventListener(MOCK_OPEN_EVENT, listener);
    unlisten = () => window.removeEventListener(MOCK_OPEN_EVENT, listener);
  } else if (typeof window !== "undefined" && "__TAURI_INTERNALS__" in window) {
    listen(OPEN_EVENT, () => void take())
      .then((fn) => {
        if (disposed) fn();
        else unlisten = fn;
      })
      .catch((e: unknown) => console.error("link listen failed", e));
  } else {
    // Outside the launcher (unit tests) nothing is ever opened.
    return () => {};
  }
  void take();
  return () => {
    disposed = true;
    unlisten();
  };
}
