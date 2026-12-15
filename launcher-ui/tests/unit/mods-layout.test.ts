import { afterEach, describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import {
  clampListWidth,
  defaultListWidth,
  LIST_MAX,
  LIST_MIN,
  loadSplit,
  NARROW_MAX,
  saveSplit,
  widthClass,
} from "../../src/lib/layout/split";
import FilterBar from "../../src/screens/mods/FilterBar.svelte";
import { renderWithTooltips } from "./harness/render";

afterEach(() => {
  localStorage.clear();
  vi.restoreAllMocks();
});

describe("split logic", () => {
  it("split_clamps_to_bounds_and_window", () => {
    // Wide area: the default is half of it, but never past the list maximum.
    expect(defaultListWidth(1000)).toBe(500);
    expect(defaultListWidth(1400)).toBe(700);
    expect(defaultListWidth(2400)).toBe(LIST_MAX);
    // The detail column always keeps its minimum.
    expect(clampListWidth(900, 1000)).toBe(1000 - 420 - 8);
    expect(clampListWidth(100, 1400)).toBe(LIST_MIN);
    expect(clampListWidth(5000, 2400)).toBe(LIST_MAX);
    // A tiny area still gives the list its minimum rather than a negative width.
    expect(clampListWidth(500, 600)).toBe(LIST_MIN);
  });

  it("width classes", () => {
    expect(widthClass(NARROW_MAX - 1)).toBe("narrow");
    expect(widthClass(NARROW_MAX)).toBe("medium");
    expect(widthClass(1599)).toBe("medium");
    expect(widthClass(1600)).toBe("wide");
  });

  it("split_persists_per_width_class", () => {
    expect(loadSplit("medium")).toBeNull();
    saveSplit("medium", 600);
    saveSplit("wide", 700);
    expect(loadSplit("medium")).toBe(600);
    expect(loadSplit("wide")).toBe(700);
    localStorage.setItem("qm.mods.split.medium", "nonsense");
    expect(loadSplit("medium")).toBeNull();
  });

  it("storage failures are harmless", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(loadSplit("wide")).toBeNull();
    expect(() => saveSplit("wide", 600)).not.toThrow();
  });
});

describe("filter bar", () => {
  const props = (compact: boolean) => ({
    text: "",
    chips: new Set(),
    canMutate: true,
    onaddseparator: vi.fn(),
    onaddmod: vi.fn(),
    updateCount: 2,
    updateBlocked: null,
    onupdateall: vi.fn(),
    compact,
  });

  it("shows every action as a button when wide", () => {
    renderWithTooltips(FilterBar, props(false));
    expect(screen.getByRole("button", { name: "Update all (2)" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add separator" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Add mod" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "More actions" })).toBeNull();
  });

  it("filter_actions_collapse_into_more", async () => {
    const p = props(true);
    renderWithTooltips(FilterBar, p);
    // Add mod and Update all stay buttons; Add separator moves into the More menu.
    expect(screen.getByRole("button", { name: "Add mod" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Update all (2)" })).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Add separator" })).toBeNull();
    screen.getByRole("button", { name: "More actions" }).focus();
    await userEvent.keyboard("{Enter}");
    const labels = await vi.waitFor(() => {
      const items = [...document.querySelectorAll('[role^="menuitem"] .qm-menu-label')].map((el) => el.textContent);
      expect(items.length).toBeGreaterThan(0);
      return items;
    });
    expect(labels).toEqual(["Add separator"]);
  });
});
