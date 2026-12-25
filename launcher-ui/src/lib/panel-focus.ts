import type { Attachment } from "svelte/attachments";

/** For a panel that opens over a page: the keyboard goes into it, and back to where it was when it closes. */
export const panelFocus: Attachment<HTMLElement> = (el) => {
  const before = document.activeElement;
  el.tabIndex = -1;
  el.style.outline = "none";
  el.focus({ preventScroll: true });
  return () => {
    const now = document.activeElement;
    if (now && now !== document.body && !el.contains(now)) return;
    if (before instanceof HTMLElement && before.isConnected) before.focus({ preventScroll: true });
  };
};
