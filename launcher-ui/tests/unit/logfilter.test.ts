import { describe, expect, it } from "vitest";
import { lineMatches, splitMatches } from "../../src/lib/diagnostics/logfilter";

describe("log filter", () => {
  it("matches case-insensitively and treats the filter as plain text", () => {
    expect(lineMatches("Patched hud.lua", "HUD")).toBe(true);
    expect(lineMatches("Patched hud.lua", "h.d")).toBe(false);
    expect(lineMatches("a (b) [c]", "(b) [")).toBe(true);
    expect(lineMatches("anything", "  ")).toBe(true);
  });

  it("splits a line into plain and matching runs", () => {
    expect(splitMatches("Mod loaded, mod ok", "mod")).toEqual([
      { text: "Mod", match: true },
      { text: " loaded, ", match: false },
      { text: "mod", match: true },
      { text: " ok", match: false },
    ]);
    expect(splitMatches("no filter", "")).toEqual([{ text: "no filter", match: false }]);
    expect(splitMatches("x*y", "*")).toEqual([
      { text: "x", match: false },
      { text: "*", match: true },
      { text: "y", match: false },
    ]);
  });
});
