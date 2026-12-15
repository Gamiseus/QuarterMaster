import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { DetectedConflict, ErrorKind, FixDraft, FixesView, FixView, PatchDetail, PreviewChanges, PreviewImpact, PreviewResult, RegionOptions } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: ErrorKind, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    fileDiffGet: vi.fn(),
    anchorCandidates: vi.fn(),
    regionOptions: vi.fn(),
    simulationPreview: vi.fn(),
    patchOrderSet: vi.fn(() => ok(null)),
    patchOrderReset: vi.fn(() => ok(null)),
    gluePatchCreate: vi.fn(),
    gluePatchRemove: vi.fn(() => ok(null)),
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
import { app } from "../../src/lib/stores/app.svelte";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { resolver } from "../../src/lib/stores/resolver.svelte";
import AnchorPicker from "../../src/screens/mods/patches/AnchorPicker.svelte";
import ConflictResolver from "../../src/screens/mods/patches/ConflictResolver.svelte";
import FixOption from "../../src/screens/mods/patches/FixOption.svelte";
import UndoFixDialog from "../../src/screens/mods/patches/UndoFixDialog.svelte";
import { renderWithTooltips } from "./harness/render";

const CONFLICT: DetectedConflict = {
  id: "broken-anchor:ai.lua:targeting", severity: "error", kind: "broken_anchor_replaced", target_file: "ai.lua",
  mod_a_id: "ai-tweaks", mod_b_id: "gcore", patch_a_id: "targeting", patch_b_id: "picker",
  description: "Targeting broke.", suggestions: [],
};

const NO_IMPACT: PreviewImpact = {
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [],
  placement_new: [], breaks_file: false,
};

function detail(id: string, mod: string, pattern: string): PatchDetail {
  return {
    patch_id: id, name: id === "targeting" ? "Targeting" : "Target picker", mod_id: mod, source_file: "", priority: 50,
    definition: { pattern: { pattern, position: "at", target: "ai.lua", payload: "  pickWeakest(u)", id, name: id, priority: null } },
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [],
    disabled: false, replaces_patch_id: null,
  };
}

const NOT_READY = "The patch simulation is still running. Try again in a moment.";
const LATER = "1 later fix(es) on the same patch would be undone too.";

/** `fix_undo` as the service answers it when a later fix needs a confirm. */
function asksFirst(id: string, confirmed: boolean) {
  if (!confirmed) return err("conflict", `Confirm first: ${LATER}`);
  ledger = ledger.filter((f) => f.id !== id);
  return ok(null);
}

/** A tiny ledger behind the fix commands: what the backend keeps across a restart. */
let ledger: FixView[] = [];
let next = 0;

function fixOf(id: string, label: string, conflictId: string | null, kind = "disable"): FixView {
  return {
    id, label, kind, status: { state: "active" }, status_text: "Working", target_file: "ai.lua", patch: null, related: [],
    source: "resolver", provenance: { created_at: "2026-11-07T10:00:00Z", source: "resolver", conflict_id: conflictId },
    paused: false, fallback_text: null, drift: null, can_export: true, export_blocked_reason: null, legacy: false,
  };
}

function view(): FixesView {
  return {
    profile_id: "default", fixes: ledger, suggestions: [], suggestions_pending: false, suggestions_note: null, stacking: "dependencies", stacking_acknowledged: true, plan_error: null, load_errors: [], plan_note: null,
    unreadable_fixes: 0, journal: [], migrated: true, migration_error: null,
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  resolver.reset();
  fixes.reset();
  ledger = [];
  next = 0;
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view()));
  vi.mocked(commands.fixCreate).mockImplementation((d: FixDraft) => {
    const f = fixOf(`fx_${++next}`, d.label || "Turn off", d.conflict_id ?? null, d.change.kind);
    ledger = [...ledger, f];
    return ok(f);
  });
  vi.mocked(commands.fixCreateMany).mockImplementation((ds: FixDraft[]) => {
    const made = ds.map((d) => fixOf(`fx_${++next}`, d.label || "Turn off", d.conflict_id ?? null, d.change.kind));
    ledger = [...ledger, ...made];
    return ok(made);
  });
  vi.mocked(commands.fixUndoPreview).mockImplementation(() => ok({ impact: NO_IMPACT, also_undoes: [], asks: [] }));
  vi.mocked(commands.fixUndo).mockImplementation((id: string) => {
    if (!ledger.some((f) => f.id === id)) return err("not_found", "That fix is already gone.");
    ledger = ledger.filter((f) => f.id !== id);
    return ok(null);
  });
  app.startupDone = true;
  profiles.list = [{ id: "default", name: "Default", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false } as never];
});

describe("resolver store", () => {
  it("reorder_writes_an_order_fix_with_its_conflict", async () => {
    const rule = { patch: "targeting", before: ["picker"], after: [] };
    await resolver.apply(CONFLICT.id, { type: "order", rule }, "Run Targeting before Target picker", { optionKey: "order:targeting" });
    const draft = vi.mocked(commands.fixCreate).mock.calls[0][0];
    expect(draft).toMatchObject({ change: { kind: "order", rule }, source: "resolver", conflict_id: CONFLICT.id, option_key: "order:targeting" });
    expect(commands.patchOrderSet).not.toHaveBeenCalled();
    expect(resolver.resolvedFor(CONFLICT.id)?.label).toBe("Run Targeting before Target picker");
    await resolver.undo(CONFLICT.id);
    expect(commands.fixUndo).toHaveBeenCalledWith("fx_1", false);
    expect(resolver.resolvedFor(CONFLICT.id)).toBeUndefined();
  });

  it("retarget_passes_the_conflict_and_undo_goes_through_the_ledger", async () => {
    vi.mocked(commands.gluePatchCreate).mockImplementation(() => {
      ledger = [...ledger, fixOf("fx_glue", "Adjusted copy of Targeting", CONFLICT.id, "adjusted_copy")];
      return ok({ id: "glue:targeting", name: "Adjusted copy of Targeting", replaces_patch_id: "targeting", priority: 50, patch: detail("targeting", "ai-tweaks", "x").definition });
    });
    await resolver.apply(CONFLICT.id, { type: "glue", base: "targeting", pattern: "gcore.pickTarget(u)", position: "after" }, "Adjusted copy");
    expect(commands.gluePatchCreate).toHaveBeenCalledWith("targeting", "gcore.pickTarget(u)", "after", CONFLICT.id);
    expect(resolver.resolvedFor(CONFLICT.id)?.label).toBe("Adjusted copy of Targeting");
    await resolver.undo(CONFLICT.id);
    expect(commands.fixUndo).toHaveBeenCalledWith("fx_glue", false);
    expect(commands.gluePatchRemove).not.toHaveBeenCalled();
  });

  it("resolved_state_comes_from_the_ledger_after_a_restart", async () => {
    // A fresh store (a restart) finds the fix by its conflict id; another conflict finds nothing.
    ledger = [fixOf("fx_old", "Keep Minimap", CONFLICT.id)];
    await fixes.load();
    expect(resolver.resolvedFor(CONFLICT.id)).toEqual({ conflictId: CONFLICT.id, label: "Keep Minimap", fixIds: ["fx_old"] });
    expect(resolver.resolvedFor("other")).toBeUndefined();
  });

  it("disable_with_dependents_makes_one_fix_each_and_undoes_them_all", async () => {
    await resolver.apply(CONFLICT.id, { type: "disable", ids: ["targeting", "aim"] }, "Disable Targeting");
    // One write for all of them.
    expect(commands.fixCreate).not.toHaveBeenCalled();
    expect(commands.fixCreateMany).toHaveBeenCalledTimes(1);
    expect(vi.mocked(commands.fixCreateMany).mock.calls[0][0].map((d) => [d.change, d.label])).toEqual([
      [{ kind: "disable", patch_id: "targeting" }, "Disable Targeting"],
      [{ kind: "disable", patch_id: "aim" }, ""],
    ]);
    expect(resolver.resolvedFor(CONFLICT.id)?.fixIds).toEqual(["fx_1", "fx_2"]);
    await resolver.undo(CONFLICT.id);
    expect(vi.mocked(commands.fixUndo).mock.calls.map((c) => c[0])).toEqual(["fx_2", "fx_1"]);
    expect(resolver.resolvedFor(CONFLICT.id)).toBeUndefined();
  });

  it("winner_disables_the_loser_as_a_fix", async () => {
    const suggestion = { tier: "select_winner" as const, patch_a_id: "targeting", mod_a_id: "ai-tweaks", patch_b_id: "picker", mod_b_id: "gcore", explanation: "" };
    await resolver.apply(CONFLICT.id, { type: "winner", suggestion, index: 0 }, "Keep Targeting");
    expect(vi.mocked(commands.fixCreate).mock.calls[0][0]).toMatchObject({ change: { kind: "disable", patch_id: "picker" }, label: "Keep Targeting", conflict_id: CONFLICT.id });
  });

  it("disable_with_dependents_writes_nothing_when_the_write_fails", async () => {
    vi.mocked(commands.fixCreateMany).mockImplementation(() => err("game_running", "Close the game first."));
    await expect(resolver.apply(CONFLICT.id, { type: "disable", ids: ["targeting", "aim"] }, "Disable Targeting")).rejects.toThrow();
    expect(ledger).toEqual([]);
    expect(commands.patchSetEnabledMany).not.toHaveBeenCalled();
  });

  it("an unmigrated profile whose import fails keeps using the legacy commands", async () => {
    vi.mocked(commands.fixCreate).mockImplementation(() => err("invalid_input", "Your existing fixes could not be imported yet: the mods could not be read"));
    vi.mocked(commands.fixCreateMany).mockImplementation(() => err("invalid_input", "Your existing fixes could not be imported yet: the mods could not be read"));
    const rule = { patch: "targeting", before: ["picker"], after: [] };
    await resolver.apply(CONFLICT.id, { type: "order", rule }, "Run Targeting before Target picker");
    expect(commands.patchOrderSet).toHaveBeenCalledWith(rule);
    await resolver.apply(CONFLICT.id, { type: "disable", ids: ["targeting", "aim"] }, "Disable Targeting");
    expect(commands.patchSetEnabledMany).toHaveBeenCalledWith(["targeting", "aim"], false);
    expect(commands.fixCreate).toHaveBeenCalledTimes(1);
    expect(commands.fixCreateMany).toHaveBeenCalledTimes(1);
    // No ledger fix carries the conflict, so the resolver shows no "Resolved by" (as after a restart today).
    expect(resolver.resolvedFor(CONFLICT.id)).toBeUndefined();
    // Any other refusal is an error.
    vi.mocked(commands.fixCreate).mockImplementation(() => err("invalid_input", "Pick a patch to turn off."));
    await expect(resolver.apply(CONFLICT.id, { type: "disable", ids: [""] }, "x")).rejects.toThrow("Pick a patch to turn off.");
  });

  it("undo_check_reports_what_undo_takes_along", async () => {
    await resolver.apply(CONFLICT.id, { type: "disable", ids: ["targeting"] }, "Disable Targeting");
    ledger = [...ledger, fixOf("fx_later", "Run Targeting first", null, "order")];
    await fixes.load();
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => ok({ impact: NO_IMPACT, also_undoes: ["fx_later"], asks: ["Changed in Load order"] }));
    expect(await resolver.undoCheck(CONFLICT.id)).toEqual({ also: ["Run Targeting first"], asks: ["Changed in Load order"] });
    await resolver.undo(CONFLICT.id, true);
    expect(commands.fixUndo).toHaveBeenCalledWith("fx_1", true);
  });

  it("undo_without_a_preview_returns_what_the_service_asks", async () => {
    await resolver.apply(CONFLICT.id, { type: "disable", ids: ["targeting"] }, "Disable Targeting");
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => err("conflict", NOT_READY));
    expect(await resolver.undoCheck(CONFLICT.id)).toBeNull();
    vi.mocked(commands.fixUndo).mockImplementation(asksFirst);
    expect(await resolver.undo(CONFLICT.id)).toEqual({ also: [], asks: [LATER] });
    expect(resolver.resolvedFor(CONFLICT.id)).toBeDefined();
    expect(await resolver.undo(CONFLICT.id, true)).toBeNull();
    expect(resolver.resolvedFor(CONFLICT.id)).toBeUndefined();
  });
});

describe("anchor picker", () => {
  it("picker_disables_ambiguous_lines", async () => {
    const user = userEvent.setup();
    const onpreview = vi.fn(async () => ({ file: null, conflicts: [], resolved: [CONFLICT.id], new_conflicts: [], impact: NO_IMPACT }));
    const onapply = vi.fn();
    render(AnchorPicker, {
      candidates: [
        { line: 4, text: "  scanArea(u)", matches_in_file: 1 },
        { line: 5, text: "  gcore.pickTarget(u)", matches_in_file: 1 },
        { line: 6, text: "  moveTo(u)", matches_in_file: 3 },
      ],
      conflictId: CONFLICT.id, original: [], modNames: {}, canMutate: true, onpreview, onapply,
    });
    const lines = within(screen.getByRole("list", { name: "Lines to anchor on" })).getAllByRole("button");
    expect(lines.map((b) => (b as HTMLButtonElement).disabled)).toEqual([false, false, true]);
    expect(lines[2].textContent).toContain("matches 3 lines");

    await user.click(lines[1]);
    expect(onpreview).toHaveBeenLastCalledWith({ kind: "line", text: "  gcore.pickTarget(u)", position: "after", aSite: null });
    await user.click(screen.getByRole("button", { name: "Before the line" }));
    expect(onpreview).toHaveBeenLastCalledWith({ kind: "line", text: "  gcore.pickTarget(u)", position: "before", aSite: null });
    await screen.findByText("Resolves this conflict");
    await user.click(screen.getByRole("button", { name: "Apply" }));
    expect(onapply).toHaveBeenCalledWith({ kind: "line", text: "  gcore.pickTarget(u)", position: "before", aSite: null });
  });

  it("asks which place moves when the patch has several", async () => {
    const user = userEvent.setup();
    const onpreview = vi.fn(async () => ({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: NO_IMPACT }));
    render(AnchorPicker, {
      candidates: [{ line: 9, text: "  scanArea(u)", matches_in_file: 1 }],
      aSites: [
        { key: { context: "pickNearest(u)", ordinal: 1 }, line: 4, anchor_line: 5, text: "  pickNearest(u)" },
        { key: { context: "pickNearest(u)", ordinal: 2 }, line: 11, anchor_line: 12, text: "  pickNearest(u)" },
      ],
      // The conflict names the line the code hangs on (the last line of an `after` place).
      aSiteLine: 12,
      conflictId: CONFLICT.id, original: [], modNames: {}, canMutate: true, onpreview, onapply: vi.fn(),
    });
    expect(screen.getByRole("radiogroup", { name: "Which place to move" })).toBeTruthy();
    await user.click(screen.getByRole("button", { name: /scanArea/ }));
    expect(onpreview).toHaveBeenLastCalledWith(expect.objectContaining({ aSite: { context: "pickNearest(u)", ordinal: 2 } }));
    await user.click(screen.getByRole("radio", { name: "Line 4: pickNearest(u)" }));
    expect(onpreview).toHaveBeenLastCalledWith(expect.objectContaining({ aSite: { context: "pickNearest(u)", ordinal: 1 } }));
  });
});

describe("conflict resolver", () => {
  it("options_that_do_not_resolve_are_hidden", async () => {
    const user = userEvent.setup();
    loadOrder.simulation = { status: "ready", data: { total_patches: 2, applied_patches: 1, broken_anchors: 1, conflicts: [CONFLICT], files: ["ai.lua"], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };
    const details: Record<string, PatchDetail> = {
      targeting: detail("targeting", "ai-tweaks", "  pickNearest(u)"),
      picker: detail("picker", "gcore", "  pickNearest(u)"),
    };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    vi.mocked(commands.fileDiffGet).mockImplementation(() =>
      ok({ status: "ready" as const, data: { original_lines: ["a"], result: { target_file: "ai.lua", mods_touching: [], records: [], attributed_lines: [], original_line_count: 1, patched_line_count: 1 } } }),
    );
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(atRegion()));
    // Only disabling Targeting resolves the conflict in this preview world. Fixes are previewed as fixes.
    vi.mocked(commands.simulationPreview).mockImplementation((changes: PreviewChanges) =>
      ok({ file: null, conflicts: [], resolved: offIn(changes, "targeting") ? [CONFLICT.id] : [], new_conflicts: [], impact: NO_IMPACT }),
    );
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);

    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await waitFor(() => expect(commands.simulationPreview).toHaveBeenCalledTimes(4));
    await waitFor(() => expect(within(dialog).getByText(/3 options do not resolve this conflict/)).toBeTruthy());
    expect(vi.mocked(commands.simulationPreview).mock.calls.every(([c]) => (c.add_fixes ?? []).length === 1 && !c.disable)).toBe(true);
    // A patch that replaces its line gets no place inside the other change, and the copy says why.
    expect(within(dialog).getByText(/"Targeting" replaces its line, so it cannot go inside gcore.s change/)).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Move to another line..." })).toBeTruthy();
    expect(within(dialog).getByRole("button", { name: "Disable Targeting" })).toBeTruthy();
    expect(within(dialog).queryByRole("button", { name: "Run Target picker before Targeting" })).toBeNull();

    await user.click(within(dialog).getByRole("switch", { name: "Show all options" }));
    expect(within(dialog).getByRole("button", { name: "Run Target picker before Targeting" })).toBeTruthy();
    expect(within(dialog).getAllByText("Does not resolve it")).toHaveLength(3);
  });
});

/** Region options for an `at` patch: none of its own. */
function atRegion(): RegionOptions {
  return {
    target_file: "ai.lua", patch_id: "targeting", a_is_at: true, move_by_copy: true, b_patch_id: "picker", b_mod_id: "gcore", options: [], sites: [], a_sites: [],
    consumer: { patch_id: "picker", mod_id: "gcore", kind: "rewritten_1to1", site_line: 5, old_text: "  pickNearest(u)", new_text: "  gcore.pickTarget(u)" },
  };
}

/** Whether a preview turns `id` off, as a legacy change or a Disable fix. */
function offIn(changes: PreviewChanges, id: string): boolean {
  return Boolean(changes.disable?.includes(id) || changes.add_fixes?.some((d) => d.change.kind === "disable" && d.change.patch_id === id));
}

const SIM_READY = { status: "ready" as const, data: { total_patches: 2, applied_patches: 1, broken_anchors: 1, conflicts: [CONFLICT], files: ["ai.lua"], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };

describe("resolver previews on an unmigrated profile", () => {
  it("falls back to the legacy change set while the earlier fixes cannot be imported", async () => {
    loadOrder.simulation = SIM_READY;
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(detail(id, "ai-tweaks", "  pickNearest(u)")));
    vi.mocked(commands.fileDiffGet).mockImplementation(() => err("not_found", "No such file."));
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(atRegion()));
    vi.mocked(commands.simulationPreview).mockImplementation((c: PreviewChanges) =>
      c.add_fixes
        ? err("invalid_input", "Your existing fixes could not be imported yet: the mods could not be read")
        : ok({ file: null, conflicts: [], resolved: offIn(c, "targeting") ? [CONFLICT.id] : [], new_conflicts: [], impact: NO_IMPACT }),
    );
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await waitFor(() => expect(commands.simulationPreview).toHaveBeenCalledTimes(8));
    await waitFor(() => expect(within(dialog).getByText("Resolves this conflict")).toBeTruthy());
    const legacy = vi.mocked(commands.simulationPreview).mock.calls.filter(([c]) => !c.add_fixes);
    expect(legacy.map(([c]) => c.disable)).toEqual([[], [], ["targeting"], ["picker"]]);
    expect(within(dialog).queryByText(/could not be checked/)).toBeNull();
  });
});

describe("resolver while the simulation reloads", () => {
  it("says it is checking, not that the conflict is gone, until a ready simulation lacks it", async () => {
    loadOrder.simulation = SIM_READY;
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(detail(id, "ai-tweaks", "  pickNearest(u)")));
    vi.mocked(commands.fileDiffGet).mockImplementation(() => err("not_found", "No such file."));
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(atRegion()));
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: NO_IMPACT }));
    await fixes.load();
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    // A write (Apply elsewhere, a profile change) cleared the simulation.
    loadOrder.simulation = { status: "loading" };
    expect(await within(dialog).findByLabelText("Checking the conflict")).toBeTruthy();
    expect(within(dialog).queryByText(/This conflict is gone/)).toBeNull();
    loadOrder.simulation = { ...SIM_READY, data: { ...SIM_READY.data, conflicts: [] } };
    expect(await within(dialog).findByText("This conflict is gone. The simulation no longer reports it.")).toBeTruthy();
  });
});

describe("resolver undo", () => {
  beforeEach(async () => {
    loadOrder.simulation = SIM_READY;
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(detail(id, "ai-tweaks", "  pickNearest(u)")));
    vi.mocked(commands.fileDiffGet).mockImplementation(() => err("not_found", "No such file."));
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(atRegion()));
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: NO_IMPACT }));
    ledger = [fixOf("fx_old", "Disable Targeting", CONFLICT.id)];
    await fixes.load();
  });

  it("undo_while_the_simulation_runs_asks_with_the_service_reason", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => err("conflict", NOT_READY));
    vi.mocked(commands.fixUndo).mockImplementation(asksFirst);
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await within(dialog).findByText(LATER);
    await user.click(within(dialog).getByRole("button", { name: "Undo anyway" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenLastCalledWith("fx_old", true));
    await waitFor(() => expect(within(dialog).queryByText(/Resolved by/)).toBeNull());
  });

  it("undo_with_nothing_to_confirm_runs_without_a_preview", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => err("conflict", NOT_READY));
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenCalledWith("fx_old", false));
    expect(ledger).toEqual([]);
  });

  it("a_new_conflict_drops_the_pending_question", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => ok({ impact: NO_IMPACT, also_undoes: [], asks: ["Changed in Load order"] }));
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await user.click(within(dialog).getByRole("button", { name: "Undo" }));
    await within(dialog).findByText("Changed in Load order");
    resolver.show("other-conflict");
    await waitFor(() => expect(screen.queryByText("Changed in Load order")).toBeNull());
    resolver.show(CONFLICT.id);
    await waitFor(() => expect(screen.getByRole("button", { name: "Undo" })).toBeTruthy());
    expect(screen.queryByRole("button", { name: "Undo anyway" })).toBeNull();
    expect(commands.fixUndo).not.toHaveBeenCalled();
  });
});

describe("undo fix dialog", () => {
  beforeEach(async () => {
    ledger = [fixOf("fx_old", "Disable Targeting", null)];
    await fixes.load();
  });

  it("confirm_waits_for_the_preview", async () => {
    let land: (v: unknown) => void = () => {};
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => new Promise((r) => (land = r)) as never);
    renderWithTooltips(UndoFixDialog, { open: true, fix: ledger[0], modNames: {} });
    const confirm = (await screen.findByRole("button", { name: "Undo fix" })) as HTMLButtonElement;
    expect(confirm.disabled).toBe(true);
    land({ status: "ok", data: { impact: NO_IMPACT, also_undoes: [], asks: [] } });
    await waitFor(() => expect(confirm.disabled).toBe(false));
  });

  it("a_failed_preview_lets_the_service_ask_then_confirms", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => err("conflict", NOT_READY));
    vi.mocked(commands.fixUndo).mockImplementation(asksFirst);
    renderWithTooltips(UndoFixDialog, { open: true, fix: ledger[0], modNames: {} });
    await screen.findByText(/Could not check what undo changes/);
    await user.click(screen.getByRole("button", { name: "Undo fix" }));
    await screen.findByText(`Undo changes more than this fix: ${LATER}`);
    expect(commands.fixUndo).toHaveBeenLastCalledWith("fx_old", false);
    await user.click(screen.getByRole("button", { name: "Undo anyway" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenLastCalledWith("fx_old", true));
    expect(ledger).toEqual([]);
  });
});

describe("fix impact", () => {
  it("a fix that would break a file says so and cannot be applied", async () => {
    const user = userEvent.setup();
    const onapply = vi.fn();
    const option = { key: "disable:x", label: "Disable X", changes: { disable: ["x"], enable: [], order_rules: [], glue_patches: [], focus_file: "main.lua" }, disables: ["x"], action: { type: "disable" as const, ids: ["x"] } };
    const preview: PreviewResult = {
      file: null, conflicts: [], resolved: [], new_conflicts: [],
      impact: { ...NO_IMPACT, breaks_file: true, compile_errors_new: ["main.lua"], files_changed: ["main.lua", "ai.lua"], patch_changes: [{ patch_id: "y", mod_id: "m", target_file: "main.lua", before: "applied", after: "zero_matches", before_matches: 1, after_matches: 0 }] },
    };
    renderWithTooltips(FixOption, { option, conflictId: CONFLICT.id, preview, original: [], modNames: {}, name: (id: string) => id.toUpperCase(), canMutate: true, onapply });
    expect(screen.getByText("Breaks main.lua")).toBeTruthy();
    const apply = screen.getByRole("button", { name: "Apply" }) as HTMLButtonElement;
    expect(apply.disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: "Disable X" }));
    expect(screen.getByText("Also: Y no longer finds its line.")).toBeTruthy();
    expect(screen.getByText("Changes 2 files: main.lua, ai.lua.")).toBeTruthy();
  });
});
