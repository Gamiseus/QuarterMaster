// Edits mode, per-edit choices and order reports in the UI.
import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type {
  DetectedConflict, FixDraft, FixesView, FixView, PatchDetail, PatchExecutionRecord, PreviewChanges, PreviewImpact, RegionOptions, SimulationOverview,
} from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    fileDiffGet: vi.fn(),
    anchorCandidates: vi.fn(),
    regionOptions: vi.fn(),
    simulationPreview: vi.fn(),
    patchSetEnabledMany: vi.fn(() => ok(null)),
    conflictResolve: vi.fn(() => ok(null)),
    fixCreate: vi.fn(),
    fixCreateMany: vi.fn(),
    fixesList: vi.fn(),
    fixUndoPreview: vi.fn(),
    fixUndo: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import { distinctOptions, fixOptions, fixPreview, regionFixOptions } from "../../src/lib/patches/fixes";
import { badgeOf } from "../../src/lib/patches/fixlist";
import { explainConflict, orderNotes, recordNotes, runsAsValue, versionText } from "../../src/lib/patches/explain";
import { app } from "../../src/lib/stores/app.svelte";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { resolver } from "../../src/lib/stores/resolver.svelte";
import ConflictResolver from "../../src/screens/mods/patches/ConflictResolver.svelte";
import PatchInspector from "../../src/screens/mods/patches/PatchInspector.svelte";
import SameLineCompare from "../../src/screens/mods/patches/SameLineCompare.svelte";
import { renderWithTooltips } from "./harness/render";
import { fix } from "./fix-fixtures";

const NO_IMPACT: PreviewImpact = {
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
};

const SPLIT: DetectedConflict = {
  id: "broken-anchor:orders.lua:halt", severity: "error", kind: "broken_anchor_order", target_file: "orders.lua",
  mod_a_id: "gcore", mod_b_id: "to", patch_a_id: "halt", patch_b_id: "reset", description: "Halt broke.",
  suggestions: [{ tier: "apply_as", patch_id: "halt", mod_id: "gcore", explanation: "Run 'Halt' as separate edits instead of one replacement." }],
  consumer: { patch_id: "reset", mod_id: "to", kind: "split", site_line: 3, old_text: "  u.ty = u.y", new_text: "  u.timer = 0" },
};

const SAME_LINE: DetectedConflict = {
  id: "same_line:stats.lua:armor:range:3", severity: "warning", kind: "same_line_edit", target_file: "stats.lua",
  mod_a_id: "amod", mod_b_id: "bmod", patch_a_id: "armor", patch_b_id: "range", description: "Both change line 3.",
  suggestions: [
    { tier: "skip_hunk", patch_id: "range", mod_id: "bmod", ordinal: 0, keep_patch_id: "armor", keep_mod_id: "amod", explanation: "" },
    { tier: "skip_hunk", patch_id: "armor", mod_id: "amod", ordinal: 0, keep_patch_id: "range", keep_mod_id: "bmod", explanation: "" },
  ],
  same_line: { line: 3, vanilla: "u.armor = 2", a_text: "u.armor = 4", b_text: "u.armor = 3" },
};

function detail(id: string, mod: string, over: Partial<PatchDetail> = {}): PatchDetail {
  const names: Record<string, string> = { halt: "Clear path on Halt", reset: "Halt reset", armor: "Armor tweak", range: "Range tweak" };
  return {
    patch_id: id, name: names[id] ?? id, mod_id: mod, source_file: "", priority: 50,
    definition: { pattern: { pattern: "  u.tx = u.x\n  u.ty = u.y", position: "at", target: "orders.lua", payload: "  u.tx = u.x\n  u.path = nil\n  u.ty = u.y", id, name: id, priority: null } },
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [], disabled: false, replaces_patch_id: null, ...over,
  };
}

function overview(conflicts: DetectedConflict[], over: Partial<SimulationOverview> = {}): SimulationOverview {
  return {
    total_patches: 2, applied_patches: 1, broken_anchors: 1, conflicts, files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null },
    plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [], ...over,
  };
}

const name = (id: string) => detail(id, "").name ?? id;

/** The fix commands' ledger. */
let ledger: FixView[] = [];

function view(): FixesView {
  return {
    profile_id: "default", fixes: ledger, suggestions: [], suggestions_pending: false, suggestions_note: null, stacking: "dependencies", stacking_acknowledged: true,
    plan_error: null, load_errors: [], plan_note: null, unreadable_fixes: 0, journal: [], migrated: true, migration_error: null,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  resolver.reset();
  fixes.reset();
  ledger = [];
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view()));
  vi.mocked(commands.fixCreate).mockImplementation((d: FixDraft) => {
    const f = fix({ id: `fx_${ledger.length + 1}`, label: d.label, kind: d.change.kind, provenance: { created_at: "", source: "resolver", conflict_id: d.conflict_id ?? null } });
    ledger = [...ledger, f];
    return ok(f);
  });
  vi.mocked(commands.fileDiffGet).mockImplementation(() => ok({ status: "loading" as const }));
  vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
  app.startupDone = true;
  profiles.list = [{ id: "default", name: "Default", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false } as never];
});

describe("resolver options for separate edits and per-edit choices", () => {
  it("offers the conflict's ApplyAs as a fix draft, previewed as a fix", () => {
    const opts = fixOptions(SPLIT, { aDependents: [], bDependents: [], retargets: [], name });
    const edits = opts.find((o) => o.key === "edits:halt")!;
    expect(edits.label).toBe("Run Clear path on Halt as separate edits");
    expect(edits.action).toEqual({ type: "fix", change: { kind: "apply_as", patch_id: "halt", mode: "edits" } });
    expect(fixPreview(edits, SPLIT.id, "orders.lua")).toEqual({
      add_fixes: [{ change: { kind: "apply_as", patch_id: "halt", mode: "edits" }, label: "", source: "resolver", conflict_id: SPLIT.id }],
      focus_file: "orders.lua",
    });
  });

  it("shows the region's ApplyAs option once, with its card text and no fallback line", () => {
    const region: RegionOptions = {
      target_file: "orders.lua", patch_id: "halt", a_is_at: true, move_by_copy: true, b_patch_id: "reset", b_mod_id: "to", sites: [], a_sites: [], consumer: SPLIT.consumer!,
      options: [{
        key: "region:split:reset:edits:-", label: "Run Clear path on Halt as separate edits", kind: "split", placement_ok: true, placement_reason: null, suggested: true,
        note: "GCore's 1 new line goes in after \"u.tx = u.x\"; Tactical Overhaul's lines next to it stay", old_text: null, new_text: null,
        draft: { change: { kind: "apply_as", patch_id: "halt", mode: "edits" }, label: "", source: "resolver", conflict_id: SPLIT.id, option_key: "region:split:reset:edits:-", approved: null },
      }],
    };
    const fromRegion = regionFixOptions(region, (m) => (m === "to" ? "Tactical Overhaul" : m));
    expect(fromRegion).toHaveLength(1);
    expect(fromRegion[0]).toMatchObject({ action: { type: "fix" }, nextTo: null, note: region.options[0].note });
    const all = distinctOptions([...fromRegion, ...fixOptions(SPLIT, { aDependents: [], bDependents: [], retargets: [], name })]);
    expect(all.filter((o) => o.label === "Run Clear path on Halt as separate edits")).toHaveLength(1);
    expect(all[0].key).toBe("region:split:reset:edits:-");
  });

  it("offers Keep A and Keep B as SkipHunk drafts", () => {
    const opts = fixOptions(SAME_LINE, { aDependents: [], bDependents: [], retargets: [], name });
    const keep = opts.filter((o) => o.action.type === "fix");
    expect(keep.map((o) => o.label)).toEqual(["Keep Armor tweak's change to this line", "Keep Range tweak's change to this line"]);
    expect(keep.map((o) => o.action)).toEqual([
      { type: "fix", change: { kind: "skip_hunk", patch_id: "range", ordinal: 0, keep_patch_id: "armor" } },
      { type: "fix", change: { kind: "skip_hunk", patch_id: "armor", ordinal: 0, keep_patch_id: "range" } },
    ]);
    expect(keep[0].note).toBe("Range tweak skips its own change there and still runs its other changes");
  });

  it("the dialog previews Run as separate edits and applies the ApplyAs draft with its conflict", async () => {
    const user = userEvent.setup();
    loadOrder.simulation = { status: "ready", data: overview([SPLIT]) };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(detail(id, id === "halt" ? "gcore" : "to")));
    vi.mocked(commands.regionOptions).mockImplementation(() =>
      ok({ target_file: "orders.lua", patch_id: "halt", a_is_at: true, move_by_copy: true, b_patch_id: "reset", b_mod_id: "to", sites: [], a_sites: [], consumer: SPLIT.consumer!, options: [] }),
    );
    // Only separate edits resolve the split.
    vi.mocked(commands.simulationPreview).mockImplementation((c: PreviewChanges) =>
      ok({ file: null, conflicts: [], resolved: c.add_fixes?.some((d) => d.change.kind === "apply_as") ? [SPLIT.id] : [], new_conflicts: [], impact: NO_IMPACT }),
    );
    renderWithTooltips(ConflictResolver);
    resolver.show(SPLIT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    const label = "Run Clear path on Halt as separate edits";
    await waitFor(() => expect(within(dialog).getByRole("button", { name: label })).toBeTruthy());
    const card = within(dialog).getByRole("button", { name: label }).closest(".fix") as HTMLElement;
    await waitFor(() => expect(within(card).getByText("Resolves this conflict")).toBeTruthy());
    await user.click(within(card).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledTimes(1));
    expect(vi.mocked(commands.fixCreate).mock.calls[0][0]).toMatchObject({
      change: { kind: "apply_as", patch_id: "halt", mode: "edits" }, label, source: "resolver", conflict_id: SPLIT.id, option_key: "edits:halt",
    });
    expect(commands.conflictResolve).not.toHaveBeenCalled();
    loadOrder.simulation = { status: "loading" };
  });

  it("a same-line conflict shows the line side by side, and Keep A goes through the preview", async () => {
    const user = userEvent.setup();
    loadOrder.simulation = { status: "ready", data: overview([SAME_LINE]) };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(detail(id, id === "armor" ? "amod" : "bmod")));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(null as never));
    vi.mocked(commands.simulationPreview).mockImplementation((c: PreviewChanges) =>
      ok({ file: null, conflicts: [], resolved: c.add_fixes?.some((d) => d.change.kind === "skip_hunk") ? [SAME_LINE.id] : [], new_conflicts: [], impact: NO_IMPACT }),
    );
    renderWithTooltips(ConflictResolver);
    resolver.show(SAME_LINE.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    const compare = await within(dialog).findByLabelText("Line 3, as the game and each mod have it");
    expect(compare.textContent).toContain("In the game");
    expect(compare.textContent).toContain("u.armor = 2");
    expect(compare.textContent).toContain("amod's version");
    expect(compare.textContent).toContain("u.armor = 4");
    expect(compare.textContent).toContain("u.armor = 3");
    const keepA = "Keep Armor tweak's change to this line";
    await waitFor(() => expect(within(dialog).getByRole("button", { name: keepA })).toBeTruthy());
    expect(within(dialog).getByRole("button", { name: "Keep Range tweak's change to this line" })).toBeTruthy();
    const card = within(dialog).getByRole("button", { name: keepA }).closest(".fix") as HTMLElement;
    await waitFor(() => expect(within(card).getByText("Resolves this conflict")).toBeTruthy());
    await user.click(within(card).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledTimes(1));
    expect(vi.mocked(commands.fixCreate).mock.calls[0][0]).toMatchObject({
      change: { kind: "skip_hunk", patch_id: "range", ordinal: 0, keep_patch_id: "armor" }, conflict_id: SAME_LINE.id,
    });
    loadOrder.simulation = { status: "loading" };
  });

  it("SameLineCompare says what a mod does when it has no one line for it", () => {
    render(SameLineCompare, { detail: { line: 7, vanilla: "x = 1", a_text: "", b_text: null }, modA: "AMod", modB: "BMod" });
    const list = screen.getByLabelText("Line 7, as the game and each mod have it");
    expect(list.textContent).toContain("Removes the line");
    expect(list.textContent).toContain("Replaces its lines as one block");
    expect(versionText("y = 2")).toEqual({ text: "y = 2", code: true });
  });

  it("explains a same-line conflict in a sentence", () => {
    expect(explainConflict(SAME_LINE, { records: [], modName: (m) => m.toUpperCase() })).toBe(
      "AMOD and BMOD both change line 3 of stats.lua. Only one change can stay; the other patch can skip its change there and keep the rest.",
    );
  });
});

describe("the inspector's Runs as line and run notes", () => {
  const verdict = { patch_id: "halt", mod_id: "gcore", asks: "literal" as const, runs_as: "literal" as const, edits: { kept: 2, inserted: 1, changed: 0, removed: 0 }, text: "Runs as one replacement" };

  it("says how an `at` patch runs, and nothing for one that keeps no line", () => {
    expect(runsAsValue(detail("halt", "gcore", { runs_as: verdict }))).toBe("one replacement");
    expect(runsAsValue(detail("halt", "gcore", { runs_as: { ...verdict, asks: "edits", runs_as: "edits", text: "Runs as 3 insertions" } }))).toBe("3 insertions");
    expect(runsAsValue(detail("halt", "gcore", { runs_as: { ...verdict, asks: "edits", refused: "ambiguous", text: "Runs as one replacement (the lines are ambiguous)" } }))).toBe(
      "one replacement (the lines are ambiguous)",
    );
    expect(runsAsValue(detail("halt", "gcore", { runs_as: { ...verdict, edits: { kept: 0, inserted: 0, changed: 1, removed: 0 } } }))).toBeNull();
    expect(runsAsValue(detail("halt", "gcore"))).toBeNull();
  });

  it("labels a patch's needs and skipped edits in plain words", () => {
    const rec = {
      warnings: [
        "needs_patch:menu-entry: needs 'gmenu:menu-entry', which did not apply",
        "edits_refused:ambiguous: runs as one replacement: the lines are ambiguous",
        "hunk_skipped:0: the change to 'u.armor = 2' is skipped; armor's change stays",
        "Pattern not found: x",
      ],
    } as PatchExecutionRecord;
    expect(recordNotes(rec)).toEqual([
      "Needs 'gmenu:menu-entry', which did not apply.",
      "Runs as one replacement: the lines are ambiguous.",
      "The change to 'u.armor = 2' is skipped; armor's change stays.",
    ]);
    expect(recordNotes(null)).toEqual([]);
  });

  it("shows the Runs as fact and the notes of the shown file", () => {
    loadOrder.simulation = { status: "loading" };
    const rec = { patch_id: "halt", warnings: ["needs_patch:x: needs 'x', which matches no loaded patch"] } as PatchExecutionRecord;
    renderWithTooltips(PatchInspector, {
      detail: detail("halt", "gcore", { runs_as: { ...verdict, asks: "edits", runs_as: "edits", text: "Runs as 1 insertion" } }),
      modNames: {}, canMutate: true, onselect: () => {}, record: rec,
    });
    const facts = screen.getByRole("list", { name: "Patch facts" });
    expect(facts.textContent).toContain("Runs as");
    expect(facts.textContent).toContain("1 insertion");
    expect(screen.getByRole("list", { name: "How it ran in this file" }).textContent).toContain("Needs 'x', which matches no loaded patch.");
  });
});

describe("order reports", () => {
  it("lists rules and places the engine does not use, each with why", () => {
    const o = overview([], {
      overridden_rules: ["profile rule a before b ignored: a requires b"],
      unknown_ids: ["gmenu:old"],
      suspended_rungs: [{ patch_id: "Minimap", rung: 0, reason: "Minimap and Compass would each have to run first, so Minimap uses its own line", source: "author" }],
      invalid_rungs: [{ patch_id: "ai-overlay", rung: 1, reason: "not_required", detail: "it does not require Tactical HUD", source: "author" }],
    });
    expect(orderNotes(o, (id) => (id === "ai-overlay" ? "AI overlay" : id))).toEqual([
      "Order rule not used: profile rule a before b ignored: a requires b.",
      'An order rule names "gmenu:old", which matches no loaded patch.',
      "Minimap and Compass would each have to run first, so Minimap uses its own line.",
      "AI overlay: place 2 is never used: it does not require Tactical HUD.",
    ]);
    expect(orderNotes(overview([]))).toEqual([]);
  });
});

describe("fix list badges for separate edits", () => {
  it("an ApplyAs or SkipHunk fix that fell back runs as one replacement", () => {
    const fell = { state: "fell_back" as const, sites: 1, reason: "Runs as one replacement: the lines are ambiguous" };
    expect(badgeOf(fix({ kind: "apply_as", status: fell }))).toEqual({ tone: "warn", text: "Runs as one replacement" });
    expect(badgeOf(fix({ kind: "skip_hunk", status: fell }))).toEqual({ tone: "warn", text: "Runs as one replacement" });
    expect(badgeOf(fix({ kind: "anchor", status: fell }))).toEqual({ tone: "warn", text: "Uses its own line" });
  });
});
