import { beforeEach, describe, expect, it } from "vitest";
import { screen } from "@testing-library/svelte";
import type { PreviewImpact } from "../../src/lib/bindings";
import { log, state } from "../../src/lib/mock/state";
import { factionChanges } from "../../src/lib/patches/impact";
import FixReviewDialog from "../../src/screens/mods/patches/FixReviewDialog.svelte";
import { fix } from "./fix-fixtures";
import { renderWithTooltips } from "./harness/render";
const NOTHING: PreviewImpact = {
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
};
const RED = { mod_id: "vehicle-pack", faction_id: "red_army", name: "Red Army" };
const BLUE = { mod_id: "ai-tweaks", faction_id: "blue_army", name: "Blue Army" };
const NAMES: Record<string, string> = { "vehicle-pack": "Vehicle Pack", "ai-tweaks": "AI Tweaks" };

beforeEach(() => {
  state.init = {};
  log.fixes.length = 0;
});

describe("faction warning in previews", () => {
  it("says which side plays as which faction", () => {
    const name = (id: string) => NAMES[id] ?? id;
    expect(factionChanges(null, name)).toEqual([]);
    expect(factionChanges({ ...NOTHING, faction_changes: [{ side: "allied", before: RED, after: BLUE }] }, name)).toEqual([
      "The Allies would play as Blue Army (from AI Tweaks) instead of Red Army (from Vehicle Pack)",
    ]);
    expect(factionChanges({ ...NOTHING, faction_changes: [{ side: "axis", before: null, after: RED }] }, name)).toEqual([
      "The Germans would play as Red Army (from Vehicle Pack) instead of the game's own Germans",
    ]);
  });

});

describe("game update review", () => {
  it("the review dialog lists the game files that changed", () => {
    const f = fix({
      status: { state: "needs_review", reasons: ["The game changed since you made this fix"] },
      status_text: "The game changed since you made this fix",
      game_drift: [
        { file: "main.lua", before: "a", after: "b" },
        { file: "scripts/old.lua", before: "c", after: null },
      ],
    });
    renderWithTooltips(FixReviewDialog, { open: true, fix: f, canMutate: true, onundo: () => {} });
    const section = screen.getByRole("region", { name: "Game files that changed" });
    expect(section.textContent).toContain("The game changed since you made this fix");
    expect(section.textContent).toContain("main.lua changed");
    expect(section.textContent).toContain("scripts/old.lua is no longer in the game");
    expect(screen.getByRole("button", { name: "Keep it off" })).toBeTruthy();
  });
});
