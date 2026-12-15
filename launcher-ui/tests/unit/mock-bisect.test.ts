import { describe, expect, it } from "vitest";
import type { ProfileFix, RunEntry } from "../../src/lib/bindings";
import { candidatesFor } from "../../src/lib/mock/bisect";

const NONE = { pause_fixes: [], disable_patches: [], disable_mods: [] };

// Mirrors qm-service/src/bisect_tests.rs.
describe("mock bisect", () => {
  it("orders the candidates like the service", () => {
    const made = (id: string, at: string, history: { at: string; what: string }[] = []) =>
      ({
        id,
        label: id,
        paused: false,
        change: { kind: "disable", patch: { id: id, mod_id: "m", fp: null } },
        provenance: { created_at: at, source: "patch_toggle", history: history.map((h) => ({ ...h, detail: "" })) },
      }) as unknown as ProfileFix;
    const clean = { started_at: "2026-11-05T10:00:00Z", active_fixes: ["old", "resumed"], outcome: "clean", trial: null } as unknown as RunEntry;
    const fixes = [
      made("old", "2026-11-01T10:00:00Z"),
      made("resumed", "2026-11-01T10:00:00Z", [{ at: "2026-11-06T10:00:00Z", what: "resumed" }]),
      made("new", "2026-11-07T10:00:00Z"),
    ];
    const suspect = { kind: "patch" as const, id: "p1", label: "P1", name: "P1", changes: { ...NONE, disable_patches: ["p1"] } };
    const files = ["p3", "p1", "p2"].map((id) => ({ kind: "patch" as const, id, label: id, name: id, changes: { ...NONE, disable_patches: [id] } }));
    const got = candidatesFor({ suspect, fixes, lastClean: clean, filePatches: files, cleared: NONE });
    expect(got.map((c) => [c.source, c.suspect.id])).toEqual([
      ["suspect", "p1"],
      ["recent_fix", "new"],
      ["recent_fix", "resumed"],
      ["crash_file", "p3"],
      ["crash_file", "p2"],
    ]);
    const cleared = candidatesFor({ suspect, fixes, lastClean: clean, filePatches: files, cleared: { ...NONE, disable_patches: ["p1"] } });
    expect(cleared.map((c) => c.suspect.id)).toEqual(["new", "resumed", "p3", "p2"]);
    // No clean run: every running fix is recent.
    expect(candidatesFor({ suspect: null, fixes, lastClean: null, filePatches: [], cleared: NONE })).toHaveLength(3);
  });
});
