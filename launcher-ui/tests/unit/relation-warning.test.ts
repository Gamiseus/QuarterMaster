import { describe, expect, it, vi } from "vitest";
import { screen } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { PreviewImpact, PreviewResult } from "../../src/lib/bindings";
import type { FixOption as Fix } from "../../src/lib/patches/fixes";
import FixOption from "../../src/screens/mods/patches/FixOption.svelte";
import { renderWithTooltips } from "./harness/render";

const CONFLICT = "broken-anchor:main.lua:to-halt";
const NO_IMPACT: PreviewImpact = {
  files_changed: ["main.lua"], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
};
const WARNING = {
  rule: "to-halt", mod_id: "tactical-overhaul", depends_on: "gcore",
  text: "Tactical Overhaul requires GCore; this runs Tactical Overhaul's patch before GCore's",
};

const order: Fix = {
  key: "order:to-halt", label: "Run Tactical Overhaul's patch first", changes: null, disables: [],
  action: { type: "order", rule: { patch: "to-halt", before: ["gcore-halt"], after: [] } },
};

const result = (impact: Partial<PreviewImpact>): PreviewResult => ({
  file: null, conflicts: [], resolved: [CONFLICT], new_conflicts: [], impact: { ...NO_IMPACT, ...impact },
});

function show(option: Fix, preview: PreviewResult, onapply = vi.fn()) {
  renderWithTooltips(FixOption, { option, conflictId: CONFLICT, preview, original: [], modNames: {}, name: (id: string) => id, canMutate: true, onapply });
  return onapply;
}

describe("relation warnings", () => {
  it("an order card without warnings applies at once", () => {
    show(order, result({ relation_warnings: [] }));
    expect(screen.queryByRole("checkbox", { name: "I understand" })).toBeNull();
    expect((screen.getByRole("button", { name: "Apply" }) as HTMLButtonElement).disabled).toBe(false);
  });

  it("other cards never ask", () => {
    const disable: Fix = { key: "disable:to-halt", label: "Disable to-halt", changes: null, disables: ["to-halt"], action: { type: "disable", ids: ["to-halt"] } };
    show(disable, result({ relation_warnings: [WARNING] }));
    expect(screen.queryByText("This order may break a mod.")).toBeNull();
    expect((screen.getByRole("button", { name: "Apply" }) as HTMLButtonElement).disabled).toBe(false);
  });
});

describe("fix card badges", () => {
  it("shows moved shared-line blocks, own-line fallbacks and the fallback line", async () => {
    const user = userEvent.setup();
    const anchor: Fix = {
      key: "region:within", label: "Keep it next to GCore's copy of that line", changes: null, disables: [], nextTo: "GCore",
      action: { type: "anchor", change: { kind: "anchor", patch_id: "to-halt", anchors: [{ within: "gcore-halt", pattern: "spamTimer = 0", exact: true }] } },
    };
    const block = (patch_id: string) => ({ patch_id, patch_name: patch_id, mod_id: "m", first_line: 1, last_line: 1 });
    show(anchor, result({
      stack_changes: [{ file: "main.lua", line: 16, side: "after", anchor_text: "x", before: [block("a"), block("b"), block("c")], after: [block("b"), block("a"), block("c")] }],
      fallbacks_new: [{ file: "main.lua", patch_id: "gdumper-hook", site_line: 40, reason: "GDumper's change is gone" }],
      fallbacks_fixed: [{ file: "main.lua", patch_id: "to-halt", site_line: 8520, reason: "GCore is off" }],
    }));
    expect(screen.getByText("Moves 2 shared-line blocks")).toBeTruthy();
    expect(screen.getByText("Uses its own line elsewhere")).toBeTruthy();
    expect(screen.getByText("Uses its own line if GCore is off.")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Keep it next to GCore's copy of that line" }));
    expect(screen.getByText("gdumper-hook would use its own line in main.lua: GDumper's change is gone.")).toBeTruthy();
    expect(screen.getByText("to-halt goes back to the line its fix puts it on in main.lua.")).toBeTruthy();
  });
});
