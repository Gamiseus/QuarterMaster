// Vitest globals are off, so @testing-library/svelte cannot auto-register cleanup; do it here.
import { cleanup } from "@testing-library/svelte";
import { afterEach } from "vitest";

afterEach(() => cleanup());

// jsdom has no Web Animations API; Svelte's animate:flip calls getAnimations() when keyed rows leave.
if (typeof Element !== "undefined" && !("getAnimations" in Element.prototype)) {
  Object.defineProperty(Element.prototype, "getAnimations", { value: () => [], configurable: true });
}

// jsdom's window is 1024 px wide, which the Mods screen treats as narrow; tests use the 1280 px
// desktop default unless they set their own width.
if (typeof window !== "undefined") {
  Object.defineProperty(window, "innerWidth", { value: 1280, writable: true, configurable: true });
}

// jsdom has no ResizeObserver; Svelte's bind:clientWidth uses one. Sizes stay 0 under jsdom, which the
// layout code treats as "not measured yet".
if (typeof globalThis.ResizeObserver === "undefined") {
  globalThis.ResizeObserver = class {
    observe() {}
    unobserve() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
}

// jsdom has <dialog> without showModal() or close(); a modal stand-in that keeps the platform's focus return.
if (typeof HTMLDialogElement !== "undefined" && !("showModal" in HTMLDialogElement.prototype)) {
  const returnTo = new WeakMap<HTMLDialogElement, Element | null>();
  Object.assign(HTMLDialogElement.prototype, {
    showModal(this: HTMLDialogElement) {
      returnTo.set(this, document.activeElement);
      this.setAttribute("open", "");
    },
    close(this: HTMLDialogElement) {
      if (!this.hasAttribute("open")) return;
      this.removeAttribute("open");
      (returnTo.get(this) as HTMLElement | null)?.focus?.();
      this.dispatchEvent(new Event("close"));
    },
  });
}
