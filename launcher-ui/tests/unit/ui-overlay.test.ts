import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { IconLock } from "../../src/components/icons";
import { IconButton } from "../../src/components/ui";
import { renderWithTooltips } from "./harness/render";
import Toasts from "../../src/components/Toasts.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import OverlayHarness from "./harness/OverlayHarness.svelte";
import NestedDialogHarness from "./harness/NestedDialogHarness.svelte";

describe("Dialog", () => {
  it("opens, traps focus, and closes on Escape returning focus to the trigger", async () => {
    render(OverlayHarness);
    const trigger = screen.getByRole("button", { name: "Open dialog" });
    await userEvent.click(trigger);

    const dialog = await screen.findByRole("dialog", { name: "Rename profile" });
    expect(dialog.getAttribute("aria-describedby")).toBeTruthy();
    expect(screen.getByText("Pick a new name.")).toBeTruthy();

    // Open focus lands on the first control in the body, not on Close (whose tooltip would pop up).
    expect((dialog as HTMLDialogElement).open).toBe(true);
    await waitFor(() => expect(document.activeElement).toBe(screen.getByLabelText("Profile name")));
    expect(screen.queryByRole("tooltip")).toBeNull();
    // Tab walks the remaining controls. Wrap-around of the focus trap is not asserted here (jsdom has
    // no layout, so the trap's tabbable detection is unreliable); the e2e suite checks it in Chromium.
    const reached: string[] = [];
    for (let i = 0; i < 2; i++) {
      await userEvent.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
      reached.push(document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent ?? "");
    }
    expect(reached).toEqual(["Save", "Cancel"]);

    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(document.activeElement).toBe(trigger);
  });

  it("hands Escape and focus to the dialog below as soon as the top one closes", async () => {
    // A browser fires a dialog's close event a task after close(); hold it back until the end.
    const proto = HTMLDialogElement.prototype;
    const { showModal, close } = proto;
    const held: (() => void)[] = [];
    const returnTo = new WeakMap<HTMLDialogElement, Element | null>();
    proto.showModal = function (this: HTMLDialogElement) {
      returnTo.set(this, document.activeElement);
      this.setAttribute("open", "");
    };
    proto.close = function (this: HTMLDialogElement) {
      if (!this.hasAttribute("open")) return;
      this.removeAttribute("open");
      (returnTo.get(this) as HTMLElement | null)?.focus?.();
      held.push(() => this.dispatchEvent(new Event("close")));
    };
    try {
      render(NestedDialogHarness);
      await userEvent.click(screen.getByRole("button", { name: "Open outer" }));
      const outer = await screen.findByRole("dialog", { name: "Outer" });
      await userEvent.click(screen.getByRole("button", { name: "Open inner" }));
      await screen.findByRole("dialog", { name: "Inner" });
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog", { name: "Inner" })).toBeNull());
      // The opener is disabled, so focus can't go back to it: it goes to the dialog below, not the page.
      expect(outer.contains(document.activeElement)).toBe(true);
      await userEvent.keyboard("{Escape}");
      await waitFor(() => expect(screen.queryByRole("dialog", { name: "Outer" })).toBeNull());
    } finally {
      proto.showModal = showModal;
      proto.close = close;
      held.forEach((fire) => fire());
    }
  });
});

// Floating UI never positions the popper in jsdom, so the menu stays hidden and role names are empty.
async function menuItem(label: string): Promise<HTMLElement> {
  return waitFor(() => {
    const item = screen
      .getAllByRole("menuitem", { hidden: true })
      .find((el) => el.querySelector(".qm-menu-label")?.textContent === label);
    expect(item).toBeTruthy();
    return item as HTMLElement;
  });
}

async function openMenu() {
  screen.getByRole("button", { name: "Actions" }).focus();
  await userEvent.keyboard("{Enter}");
  await screen.findByRole("menu", { hidden: true });
}

describe("Menu", () => {
  it("opens on Enter, moves with ArrowDown and selects with Enter", async () => {
    const onselect = vi.fn();
    render(OverlayHarness, { onselect });
    await openMenu();
    // Keyboard open focuses the first item; ArrowDown skips the disabled one.
    const rename = await menuItem("Rename");
    await waitFor(() => expect(document.activeElement).toBe(rename));
    await userEvent.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(await menuItem("Delete"));
    await userEvent.keyboard("{Enter}");
    expect(onselect).toHaveBeenCalledExactlyOnceWith("delete");
    await waitFor(() => expect(screen.queryByRole("menu", { hidden: true })).toBeNull());
  });

  it("does not select disabled items and shows disabledReason as visible text", async () => {
    const onselect = vi.fn();
    render(OverlayHarness, { onselect });
    await openMenu();
    const duplicate = await menuItem("Duplicate");
    expect(duplicate.getAttribute("aria-disabled")).toBe("true");
    expect(duplicate.getAttribute("aria-description")).toBe("Not available yet");
    expect(duplicate.querySelector(".qm-menu-reason")?.textContent).toBe("Not available yet");

    await userEvent.click(duplicate);
    expect(onselect).not.toHaveBeenCalled();
  });

  it("returns focus to an IconButton trigger on Escape", async () => {
    render(OverlayHarness);
    const trigger = screen.getByRole("button", { name: "More actions" });
    trigger.focus();
    await userEvent.keyboard("{Enter}");
    await screen.findByRole("menu", { hidden: true });
    await userEvent.keyboard("{Escape}");
    await waitFor(() => expect(screen.queryByRole("menu", { hidden: true })).toBeNull());
    await waitFor(() => expect(document.activeElement).toBe(trigger));
  });

  it("shows check marks, descriptions and separators for checkable items", async () => {
    const onselect = vi.fn();
    render(OverlayHarness, { onselect });
    screen.getByRole("button", { name: "Choices" }).focus();
    await userEvent.keyboard("{Enter}");
    const items = await waitFor(() => {
      const found = screen.getAllByRole("menuitemcheckbox", { hidden: true });
      expect(found).toHaveLength(2);
      return found;
    });
    expect(items[0].getAttribute("aria-checked")).toBe("true");
    expect(items[1].getAttribute("aria-checked")).toBe("false");
    await userEvent.click(items[1]);
    expect(onselect).toHaveBeenCalledExactlyOnceWith("beta");
  });
});

describe("Tabs", () => {
  it("switches with ArrowRight and shows the matching panel", async () => {
    render(OverlayHarness);
    const first = screen.getByRole("tab", { name: "First" });
    expect(first.getAttribute("aria-selected")).toBe("true");
    expect(screen.getByText("Panel one")).toBeTruthy();
    first.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(screen.getByRole("tab", { name: "Second" }).getAttribute("aria-selected")).toBe("true");
    expect(screen.getByTestId("tab").textContent).toBe("two");
    expect(screen.getByText("Panel two")).toBeTruthy();
    expect(screen.queryByText("Panel one")).toBeNull();
  });

  it("wraps the arrow keys, takes Home and End, and keeps one tab in the Tab order", async () => {
    render(OverlayHarness);
    const first = screen.getByRole("tab", { name: "First" });
    const second = screen.getByRole("tab", { name: "Second" });
    first.focus();
    await userEvent.keyboard("{ArrowLeft}");
    expect(document.activeElement).toBe(second);
    expect(screen.getByTestId("tab").textContent).toBe("two");
    expect([first.tabIndex, second.tabIndex]).toEqual([-1, 0]);
    await userEvent.keyboard("{ArrowRight}");
    expect(document.activeElement).toBe(first);
    await userEvent.keyboard("{End}");
    expect(document.activeElement).toBe(second);
    await userEvent.keyboard("{Home}");
    expect(document.activeElement).toBe(first);
    expect(screen.getByTestId("tab").textContent).toBe("one");
    expect(screen.getByRole("tabpanel", { name: "First" }).textContent).toContain("Panel one");
  });
});

describe("Tooltip", () => {
  it("shows its text when the trigger receives keyboard focus", async () => {
    render(OverlayHarness);
    expect(screen.queryByText("Helpful hint")).toBeNull();
    const target = screen.getByRole("button", { name: "Hover target" });
    target.focus();
    const tip = await screen.findByRole("tooltip");
    expect(tip.textContent).toContain("Helpful hint");
    expect(target.getAttribute("aria-describedby")).toBe(tip.id);
  });

  it("IconButton keeps its aria-label and shows the label as a tooltip on focus", async () => {
    renderWithTooltips(IconButton, { icon: IconLock, label: "Lock mod" });
    const button = screen.getByRole("button", { name: "Lock mod" });
    expect(button.getAttribute("aria-label")).toBe("Lock mod");
    expect(button.hasAttribute("title")).toBe(false);
    button.focus();
    expect((await screen.findByRole("tooltip")).textContent).toContain("Lock mod");
  });

  it("IconButton registers its element as the tooltip anchor", async () => {
    // Regression: dropping bits-ui symbol-keyed ref attachments left the tooltip without an anchor,
    // so floating-ui never measured the trigger and the tooltip rendered offscreen.
    const measured = new Set<Element>();
    const original = Element.prototype.getBoundingClientRect;
    const spy = vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(function (this: Element) {
      measured.add(this);
      return original.call(this);
    });
    try {
      renderWithTooltips(IconButton, { icon: IconLock, label: "Lock mod" });
      const button = screen.getByRole("button", { name: "Lock mod" });
      button.focus();
      await screen.findByRole("tooltip");
      await waitFor(() => expect(measured.has(button)).toBe(true));
    } finally {
      spy.mockRestore();
    }
  });

  it("the dialog close button is an IconButton with a tooltip", async () => {
    render(OverlayHarness);
    await userEvent.click(screen.getByRole("button", { name: "Open dialog" }));
    const close = await screen.findByRole("button", { name: "Close" });
    close.focus();
    expect((await screen.findByRole("tooltip", { name: "Close" })).textContent).toBe("Close");
  });
});

describe("Toasts", () => {
  beforeEach(() => {
    toasts.items = [];
  });

  it("shows the message, runs Retry and dismisses", async () => {
    const run = vi.fn();
    renderWithTooltips(Toasts);
    toasts.error("Network down.", "ECONNRESET", { label: "Retry", run });
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toContain("Network down.");
    expect(alert.textContent).toContain("ECONNRESET");
    await userEvent.click(screen.getByRole("button", { name: "Retry" }));
    expect(run).toHaveBeenCalledOnce();
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  });

  it("dismisses an info toast with the dismiss button", async () => {
    renderWithTooltips(Toasts);
    toasts.info("Saved.");
    const status = await screen.findByRole("status");
    expect(status.textContent).toContain("Saved.");
    await userEvent.click(screen.getByRole("button", { name: "Dismiss" }));
    await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
  });
});
