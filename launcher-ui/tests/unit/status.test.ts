import { describe, expect, it } from "vitest";
import type {
  DetectedConflict,
  ModPatchStatus,
  ModUpdateInfo,
  SimulationOverview,
  UpdatesReport,
} from "../../src/lib/bindings";
import { mod as baseMod } from "./helpers";
import { assembleStatus, maxRowBadges, rowBadges, type ModStatus } from "../../src/lib/modlist/status";

const mod = (id: string, patch_count = 0) => baseMod(id, { patch_count });

function conflict(a: string, b: string | null): DetectedConflict {
  return {
    id: `${a}-${b}`,
    severity: "warning",
    kind: "x",
    target_file: "f.lua",
    mod_a_id: a,
    mod_b_id: b,
    patch_a_id: "pa",
    patch_b_id: null,
    description: "",
    suggestions: [],
  };
}

function sim(conflicts: DetectedConflict[]): SimulationOverview {
  return { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts, files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] };
}

function updates(mods: Array<Partial<ModUpdateInfo> & { mod_id: string }>): UpdatesReport {
  return { mods } as unknown as UpdatesReport;
}

function patch(state: ModPatchStatus["state"]): ModPatchStatus {
  return { patch_id: state, name: null, target_file: "f", state, conflicts: [] };
}

describe("assembleStatus", () => {
  it("counts a conflict for both mods", () => {
    const st = assembleStatus([mod("a"), mod("b"), mod("c")], sim([conflict("a", "b")]), null);
    expect(st.get("a")?.conflicts).toBe(1);
    expect(st.get("b")?.conflicts).toBe(1);
    expect(st.get("c")?.conflicts).toBe(0);
  });

  it("does not count info notes as conflicts", () => {
    const st = assembleStatus([mod("a"), mod("b")], sim([{ ...conflict("a", "b"), severity: "info", kind: "multi_match" }]), null);
    expect(st.get("a")?.conflicts).toBe(0);
    expect(st.get("b")?.conflicts).toBe(0);
  });

  it("handles a conflict with no second mod and null sim", () => {
    const st = assembleStatus([mod("a")], sim([conflict("a", null)]), null);
    expect(st.get("a")?.conflicts).toBe(1);
    expect(assembleStatus([mod("a")], null, null).get("a")?.conflicts).toBe(0);
  });

  it("flags updates and carries patch counts", () => {
    const st = assembleStatus(
      [mod("a", 3), mod("b")],
      null,
      updates([
        { mod_id: "a", update_available: true },
        { mod_id: "b", update_available: false },
      ]),
    );
    // No patch states loaded for "a": broken is unknown, not zero.
    expect(st.get("a")).toEqual({ patches: 3, broken: null, conflicts: 0, updateAvailable: true });
    expect(st.get("b")?.updateAvailable).toBe(false);
  });

  it("counts broken patches only when states are known", () => {
    const states = new Map([["a", [patch("broken"), patch("applied"), patch("broken")]]]);
    const st = assembleStatus([mod("a"), mod("b")], null, null, states);
    expect(st.get("a")?.broken).toBe(2);
    expect(st.get("b")?.broken).toBe(0);
  });

  it("unknown_patch_state_is_null", () => {
    // "a" has patches but no loaded states (not fetched yet, or the fetch failed); "b" has no patches at all.
    const st = assembleStatus([mod("a", 2), mod("b", 0)], null, null, new Map());
    expect(st.get("a")?.broken).toBeNull();
    expect(st.get("b")?.broken).toBe(0);
  });
});

describe("rowBadges", () => {
  const st = (o: Partial<ModStatus>): ModStatus => ({ patches: 2, broken: 0, conflicts: 0, updateAvailable: false, ...o });

  it("orders by importance and folds after two", () => {
    expect(rowBadges(st({ broken: 1, conflicts: 2, updateAvailable: true }), true).map((b) => b.text)).toEqual([
      "1 broken",
      "2 conflicts",
      "Update",
    ]);
    expect(rowBadges(st({}), true)).toEqual([{ tone: "ok", text: "2 patches" }]);
    expect(rowBadges(st({ broken: null }), true)).toEqual([{ tone: "neutral", text: "2 patches" }]);
    expect(rowBadges(st({ broken: 3 }), false)).toEqual([{ tone: "neutral", text: "2 patches" }]);
    const red = { id: "red_army", name: "Red Army", replaces: "allied" as const, other: null };
    expect(rowBadges(st({ patches: 0 }), true, "faction", red)).toEqual([{ tone: "ok", text: "Replaces the Allies" }]);
    expect(rowBadges(st({ patches: 0 }), false, "faction", { ...red, replaces: "axis" })).toEqual([
      { tone: "neutral", text: "Replaces the Germans" },
    ]);
    expect(rowBadges(st({ patches: 0 }), true, "faction", { ...red, other: "axis" })).toEqual([
      { tone: "ok", text: "Replaces the Allies and the Germans" },
    ]);
    expect(rowBadges(st({}), true, "managed", red)).toEqual([{ tone: "ok", text: "2 patches" }]);
    expect(maxRowBadges(1.25)).toBe(2);
    expect(maxRowBadges(1.375)).toBe(1);
  });
});
