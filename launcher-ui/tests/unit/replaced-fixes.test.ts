import { describe, expect, it } from "vitest";
import type { PreviewImpact } from "../../src/lib/bindings";
import { replacedFixes } from "../../src/lib/patches/impact";

describe("replacedFixes", () => {
  it("lists the fixes a change takes the place of, by label", () => {
    const impact = {
      fix_status_changes: [
        { fix_id: "fx_old", before: { state: "active" }, after: null },
        { fix_id: "fx_new", before: null, after: { state: "active" } },
        { fix_id: "fx_other", before: { state: "active" }, after: { state: "suspended", reason: "x" } },
        { fix_id: "fx_unknown", before: { state: "active" }, after: null },
      ],
    } as unknown as PreviewImpact;
    const labels: Record<string, string> = { fx_old: "Move Halt reset to line 5" };
    expect(replacedFixes(impact, (id) => labels[id] ?? null)).toEqual(["Move Halt reset to line 5"]);
    expect(replacedFixes(null, () => "x")).toEqual([]);
  });
});
