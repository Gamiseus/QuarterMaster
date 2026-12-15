import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import LayoutHarness from "./harness/LayoutHarness.svelte";

const writeText = vi.fn(() => Promise.resolve());

beforeEach(() => {
  toasts.items = [];
  vi.stubGlobal("navigator", { ...navigator, clipboard: { writeText } });
});

afterEach(() => {
  vi.unstubAllGlobals();
  writeText.mockClear();
});

const split = () => Number(screen.getByTestId("split").textContent);

describe("layout kit", () => {
  it("a section is a region named by its title", () => {
    render(LayoutHarness);
    expect(screen.getByRole("region", { name: "First" })).toBeTruthy();
    expect(screen.getByRole("region", { name: "Second" })).toBeTruthy();
  });

  it("key_value_list_pairs_and_copy", async () => {
    render(LayoutHarness);
    const list = screen.getByRole("list", { name: "Facts" });
    const items = within(list).getAllByRole("listitem");
    expect(items).toHaveLength(2);
    expect(within(items[0]).getByText("Version")).toBeTruthy();
    expect(within(items[0]).getByText("1.0.0")).toBeTruthy();
    // Only copyable values are buttons.
    expect(within(items[0]).queryByRole("button")).toBeNull();
    await userEvent.click(within(items[1]).getByRole("button", { name: "Copy Data folder" }));
    expect(writeText).toHaveBeenCalledWith("C:\\QuarterMaster");
    expect(toasts.items.at(-1)).toMatchObject({ tone: "info", message: "Copied." });
  });

  it("field_row_labels_its_control_and_help", () => {
    render(LayoutHarness);
    const row = screen.getByRole("group", { name: "Theme" });
    expect(within(row).getByText("How the launcher looks.")).toBeTruthy();
    expect(within(row).getByRole("combobox", { name: "Theme" })).toBeTruthy();
    expect(row.getAttribute("aria-describedby")).toBeTruthy();
    expect(document.getElementById(row.getAttribute("aria-describedby")!)?.textContent).toBe("How the launcher looks.");
  });

  it("scroll_region_with_label_is_focusable", () => {
    render(LayoutHarness);
    const region = screen.getByRole("region", { name: "Log lines" });
    expect(region.getAttribute("tabindex")).toBe("0");
    expect(region.classList.contains("qm-scroll")).toBe(true);
  });

  it("splitter_keyboard_and_bounds", async () => {
    const onreset = vi.fn();
    render(LayoutHarness, { onreset });
    const sep = screen.getByRole("separator", { name: "Resize the columns" });
    expect(sep.getAttribute("aria-valuenow")).toBe("400");
    expect(sep.getAttribute("aria-valuemin")).toBe("300");
    expect(sep.getAttribute("aria-valuemax")).toBe("700");
    sep.focus();
    await userEvent.keyboard("{ArrowRight}");
    expect(split()).toBe(416);
    await userEvent.keyboard("{ArrowLeft}{ArrowLeft}");
    expect(split()).toBe(384);
    await userEvent.keyboard("{End}");
    expect(split()).toBe(700);
    await userEvent.keyboard("{ArrowRight}");
    expect(split()).toBe(700);
    await userEvent.keyboard("{Home}");
    expect(split()).toBe(300);
    await fireEvent.dblClick(sep);
    expect(onreset).toHaveBeenCalledTimes(1);
  });

  it("splitter_drag_clamps", async () => {
    render(LayoutHarness);
    const sep = screen.getByRole("separator", { name: "Resize the columns" });
    await fireEvent.pointerDown(sep, { clientX: 100, pointerId: 1, button: 0 });
    await fireEvent.pointerMove(sep, { clientX: 150, pointerId: 1 });
    expect(split()).toBe(450);
    await fireEvent.pointerMove(sep, { clientX: 2000, pointerId: 1 });
    expect(split()).toBe(700);
    await fireEvent.pointerUp(sep, { clientX: 2000, pointerId: 1 });
    await fireEvent.pointerMove(sep, { clientX: 100, pointerId: 1 });
    expect(split()).toBe(700);
  });
});
