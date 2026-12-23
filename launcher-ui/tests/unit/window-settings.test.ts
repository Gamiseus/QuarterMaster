import { describe, expect, it } from "vitest";
import { EMPTY_WINDOW, parseWindowNumber, sameWindow, windowCounts, windowIsEmpty } from "../../src/lib/settings/window";

describe("game window settings", () => {
  it("an untouched form is the game's own values", () => {
    expect(windowIsEmpty(EMPTY_WINDOW)).toBe(true);
    expect(windowIsEmpty({ ...EMPTY_WINDOW, vsync: false })).toBe(false);
  });

  it("size and resizable change the game only with Sharp picture", () => {
    expect(windowCounts({ ...EMPTY_WINDOW, width: 1920, resizable: true })).toBe(false);
    expect(windowCounts({ ...EMPTY_WINDOW, width: 1920, sharp: true })).toBe(true);
    expect(windowCounts({ ...EMPTY_WINDOW, vsync: false })).toBe(true);
    expect(windowCounts({ ...EMPTY_WINDOW, display: 2 })).toBe(true);
  });

  it("values compare by field, whatever order they come in", () => {
    expect(sameWindow({ width: 1920, height: 1080 }, { ...EMPTY_WINDOW, height: 1080, width: 1920 })).toBe(true);
    expect(sameWindow({}, EMPTY_WINDOW)).toBe(true);
    expect(sameWindow({ vsync: false }, EMPTY_WINDOW)).toBe(false);
  });

  it("only whole positive numbers are taken from a field", () => {
    expect(parseWindowNumber("1920")).toBe(1920);
    expect(parseWindowNumber(" 2 ")).toBe(2);
    for (const bad of ["", "  ", "0", "-5", "12.5", "wide"]) expect(parseWindowNumber(bad)).toBeNull();
  });
});
