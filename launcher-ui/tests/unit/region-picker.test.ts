import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type {
  AnchorCandidate, DetectedConflict, FixDraft, FixesView, FixView, PatchDetail, PreviewChanges, PreviewImpact, PreviewResult, RegionOptions, RegionSite, Rung,
} from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    fileDiffGet: vi.fn(),
    anchorCandidates: vi.fn(),
    regionOptions: vi.fn(),
    simulationPreview: vi.fn(),
    fixCreate: vi.fn(),
    fixCreateMany: vi.fn(),
    fixesList: vi.fn(),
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
import { renderWithTooltips } from "./harness/render";

const FILE = "scripts/orders.lua";
const NO_IMPACT: PreviewImpact = {
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
};

const CONFLICT: DetectedConflict = {
  id: "broken-anchor:orders:halt", severity: "error", kind: "broken_anchor_replaced", target_file: FILE, mod_a_id: "ai-tweaks", mod_b_id: "gcore",
  patch_a_id: "ai-halt", patch_b_id: "core-halt", description: "Halt reset broke.", suggestions: [],
  consumer: { patch_id: "core-halt", mod_id: "gcore", kind: "replaced_by_block", site_line: 5, old_text: "  if u.target then", new_text: "  if u.spamTimer <= 0 then\n    u.path = nil" },
};

const line = (n: number, text: string, inB: number | null, origin: AnchorCandidate["origin"] = null): AnchorCandidate => ({
  line: n, text, raw_text: text, matches_in_file: 1, matches_in_region: inB, origin,
});

const GCORE = { kind: "inserted", patch_id: "core-halt", mod_id: "gcore" };

function site(over: Partial<RegionSite> = {}): RegionSite {
  return {
    site: 0, first_line: 5, last_line: 8, function: "orders.halt",
    lines: [
      line(5, "  if u.spamTimer <= 0 then", 1, GCORE),
      line(6, "    u.path = nil", 2, GCORE),
      line(7, "    u.aimTimer = 0", null, { kind: "inserted", patch_id: "ai-aim", mod_id: "ai-tweaks" }),
      line(8, "    u.path = nil", 2, { kind: "kept", patch_id: "core-halt", mod_id: "gcore" }),
    ],
    edge_start: { allowed: false, reason: "GCore does not close every block it opens, so its edges cannot be used" },
    edge_end: { allowed: false, reason: "would run only when u.spamTimer <= 0" },
    ...over,
  };
}

const anchorDraft = (anchors: Rung[], key: string): FixDraft => ({
  change: { kind: "anchor", patch_id: "ai-halt", anchors, sites: [{ context: "if u.target then", ordinal: 1 }] },
  label: "", source: "resolver", conflict_id: CONFLICT.id, option_key: key,
});

function regionOptions(): RegionOptions {
  return {
    target_file: FILE, patch_id: "ai-halt", consumer: CONFLICT.consumer!, a_is_at: false, move_by_copy: false, b_patch_id: "core-halt", b_mod_id: "gcore",
    options: [
      { key: "region:end", label: "Put it after GCore's change", kind: "replaced_by_block", draft: anchorDraft([{ within: "core-halt", edge: "end", b_site: 0, check: "abc" }], "region:end"), placement_ok: false, placement_reason: "would run only when u.spamTimer <= 0", suggested: false, note: null, old_text: null, new_text: null },
      { key: "region:start", label: "Put it before GCore's change", kind: "replaced_by_block", draft: anchorDraft([{ within: "core-halt", edge: "start", b_site: 0 }], "region:start"), placement_ok: true, placement_reason: null, suggested: false, note: null, old_text: null, new_text: null },
      { key: "region:pick", label: "Pick a line inside GCore's change...", kind: "replaced_by_block", draft: null, placement_ok: true, placement_reason: null, suggested: false, note: null, old_text: null, new_text: null },
    ],
    sites: [site()],
    a_sites: [{ key: { context: "if u.target then", ordinal: 1 }, line: 5, anchor_line: 5, text: "  if u.target then" }],
  };
}

function detail(id: string, mod: string, position: "after" | "at"): PatchDetail {
  return {
    patch_id: id, name: id === "ai-halt" ? "Halt reset" : "Clear pathfinding on Halt", mod_id: mod, source_file: "", priority: 50,
    definition: { pattern: { pattern: "  if u.target then", position, target: FILE, payload: "    u.aimTimer = 0", id, name: id, priority: null } },
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [], disabled: false, replaces_patch_id: null,
  };
}

let ledger: FixView[] = [];
const view = (): FixesView => ({
  profile_id: "default", fixes: ledger, suggestions: [], suggestions_pending: false, suggestions_note: null, stacking: "dependencies", stacking_acknowledged: true, plan_error: null, load_errors: [], plan_note: null, unreadable_fixes: 0,
  journal: [], migrated: true, migration_error: null,
});

beforeEach(() => {
  vi.clearAllMocks();
  resolver.reset();
  fixes.reset();
  ledger = [];
  app.startupDone = true;
  profiles.list = [{ id: "default", name: "Default", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false } as never];
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view()));
  vi.mocked(commands.fixCreate).mockImplementation((d: FixDraft) => {
    const f = { id: "fx_1", label: d.label ?? "", kind: d.change.kind, provenance: { created_at: "", source: "resolver", conflict_id: d.conflict_id ?? null } } as unknown as FixView;
    ledger = [f];
    return ok(f);
  });
});

describe("anchor picker region mode", () => {
  it("lists the other change's lines with who wrote them and greys edges that cannot be used", async () => {
    const user = userEvent.setup();
    const onpreview = vi.fn(async () => ({ file: null, conflicts: [], resolved: [CONFLICT.id], new_conflicts: [], impact: NO_IMPACT }));
    const onapply = vi.fn();
    render(AnchorPicker, {
      candidates: [], conflictId: CONFLICT.id, original: [], modNames: { "ai-tweaks": "AI Tweaks", gcore: "GCore" }, canMutate: true, onpreview, onapply,
      region: { patchId: "core-halt", modName: "GCore", patchName: "Clear pathfinding on Halt", sites: [site()] },
    });
    expect(screen.getByText("GCore › Clear pathfinding on Halt, lines 5-8 in orders.halt")).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Lines to anchor on" })).toBeNull();
    const rows = within(screen.getByRole("list", { name: "Lines in GCore's change" })).getAllByRole("button");
    expect(rows.map((b) => (b as HTMLButtonElement).disabled)).toEqual([true, false, false, true, false, true]);
    expect(rows[0].textContent).toContain("Start of GCore's change");
    expect(rows[0].textContent).toContain("GCore does not close every block it opens");
    expect(rows[5].textContent).toContain("End of GCore's change");
    expect(rows[5].textContent).toContain("would run only when u.spamTimer <= 0");
    expect(rows[1].textContent).toContain("written by GCore");
    expect(rows[3].textContent).toContain("written by AI Tweaks");
    expect(rows[4].textContent).toContain("GCore kept this line");
    expect(rows[4].textContent).toContain("2 lines here read the same");

    // Uniqueness counts lines inside the change: the second "u.path = nil" is the 2nd of 2.
    await user.click(rows[4]);
    expect(onpreview).toHaveBeenLastCalledWith({ kind: "region", site: 0, text: "    u.path = nil", nth: 2, position: "after", aSite: null });
    await user.click(rows[1]);
    expect(onpreview).toHaveBeenLastCalledWith({ kind: "region", site: 0, text: "  if u.spamTimer <= 0 then", nth: null, position: "after", aSite: null });
    await screen.findByText("Resolves this conflict");
    await user.click(screen.getByRole("button", { name: "Apply" }));
    expect(onapply).toHaveBeenCalledWith(expect.objectContaining({ kind: "region", text: "  if u.spamTimer <= 0 then" }));
  });

  it("says when a preview could not run, and checks again", async () => {
    const user = userEvent.setup();
    const onpreview = vi
      .fn<(pick: unknown) => Promise<PreviewResult | null>>()
      .mockRejectedValueOnce(new Error("A newer preview replaced this one."))
      .mockResolvedValue({ file: null, conflicts: [], resolved: [CONFLICT.id], new_conflicts: [], impact: NO_IMPACT });
    render(AnchorPicker, {
      candidates: [], conflictId: CONFLICT.id, original: [], modNames: {}, canMutate: true, onpreview, onapply: vi.fn(),
      region: { patchId: "core-halt", modName: "GCore", patchName: "Clear pathfinding on Halt", sites: [site()] },
    });
    const rows = within(screen.getByRole("list", { name: "Lines in GCore's change" })).getAllByRole("button");
    await user.click(rows[1]);
    expect((await screen.findByRole("alert")).textContent).toContain("Could not check this fix: A newer preview replaced this one. Try again.");
    expect(screen.getByRole("button", { name: "Apply" })).toHaveProperty("disabled", true);
    await user.click(screen.getByRole("button", { name: "Check again" }));
    await screen.findByText("Resolves this conflict");
    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: "Apply" })).toHaveProperty("disabled", false);
  });

  it("picks an edge that can be used", async () => {
    const user = userEvent.setup();
    const onpreview = vi.fn(async () => ({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: NO_IMPACT }));
    const open = { allowed: true, reason: null };
    render(AnchorPicker, {
      candidates: [], conflictId: CONFLICT.id, original: [], modNames: {}, canMutate: true, onpreview, onapply: vi.fn(),
      region: { patchId: "core-halt", modName: "GCore", patchName: "Clear pathfinding on Halt", sites: [site({ edge_start: open, edge_end: open })] },
    });
    await user.click(screen.getByRole("button", { name: /End of GCore's change/ }));
    expect(onpreview).toHaveBeenLastCalledWith({ kind: "edge", site: 0, edge: "end", boundary: "    u.path = nil", aSite: null });
    // An edge has no before or after.
    expect(screen.queryByRole("group", { name: "Where the code goes" })).toBeNull();
  });
});

describe("resolver region options", () => {
  function setUp() {
    loadOrder.simulation = { status: "ready", data: { total_patches: 2, applied_patches: 1, broken_anchors: 1, conflicts: [CONFLICT], files: [FILE], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };
    const details: Record<string, PatchDetail> = { "ai-halt": detail("ai-halt", "ai-tweaks", "after"), "core-halt": detail("core-halt", "gcore", "at") };
    vi.mocked(commands.patchDetail).mockImplementation((id: string) => ok(details[id]));
    vi.mocked(commands.fileDiffGet).mockImplementation(() => ok({ status: "ready" as const, data: { original_lines: [], result: { target_file: FILE, mods_touching: [], records: [], attributed_lines: [], original_line_count: 0, patched_line_count: 0 } } }));
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([]));
    vi.mocked(commands.regionOptions).mockImplementation(() => ok(regionOptions()));
    // A rung inside GCore's change resolves the conflict; nothing else does.
    vi.mocked(commands.simulationPreview).mockImplementation((c: PreviewChanges) =>
      ok({ file: null, conflicts: [], new_conflicts: [], impact: NO_IMPACT, resolved: c.add_fixes?.some((d) => d.change.kind === "anchor" && d.change.anchors[0]?.within) ? [CONFLICT.id] : [] }),
    );
  }

  it("lists region options first, greys the ones that cannot be used and opens the picker", async () => {
    const user = userEvent.setup();
    setUp();
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await waitFor(() => expect(within(dialog).getAllByText("Resolves this conflict").length).toBeGreaterThan(0));
    expect(commands.regionOptions).toHaveBeenCalledWith(FILE, "ai-halt", CONFLICT.id);
    const labels = within(dialog).getAllByRole("button", { expanded: false }).map((b) => b.textContent?.trim());
    expect(labels.slice(0, 2)).toEqual(["Put it after GCore's change", "Put it before GCore's change"]);
    // The greyed option is shown with its reason, is not previewed and cannot be applied.
    const greyed = within(dialog).getByText("Put it after GCore's change").closest(".fix") as HTMLElement;
    expect(within(greyed).getByText("Cannot be used: would run only when u.spamTimer <= 0.")).toBeTruthy();
    expect((within(greyed).getByRole("button", { name: "Apply" }) as HTMLButtonElement).disabled).toBe(true);
    const keys = vi.mocked(commands.simulationPreview).mock.calls.map(([c]) => c.add_fixes?.[0]?.change);
    expect(keys.some((c) => c?.kind === "anchor" && c.anchors[0]?.edge === "end")).toBe(false);
    expect(keys.some((c) => c?.kind === "anchor" && c.anchors[0]?.edge === "start")).toBe(true);
    const usable = within(dialog).getByText("Put it before GCore's change").closest(".fix") as HTMLElement;
    expect(within(usable).getByText("Uses its own line if gcore is off.")).toBeTruthy();

    await user.click(within(dialog).getByRole("button", { name: "Pick a line inside GCore's change..." }));
    const list = within(dialog).getByRole("list", { name: "Lines in gcore's change" });
    await user.click(within(list).getByRole("button", { name: /u\.spamTimer <= 0 then/ }));
    await waitFor(() =>
      expect(vi.mocked(commands.simulationPreview).mock.calls.at(-1)?.[0].add_fixes?.[0].change).toEqual({
        kind: "anchor", patch_id: "ai-halt",
        anchors: [{ within: "core-halt", pattern: "if u.spamTimer <= 0 then", exact: true, nth: null, position: "after", b_site: 0 }],
        sites: [{ context: "if u.target then", ordinal: 1 }],
      }),
    );
    const picker = dialog.querySelector(".picker") as HTMLElement;
    await within(picker).findByText("Resolves this conflict");
    await user.click(within(picker).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalled());
    expect(vi.mocked(commands.fixCreate).mock.calls[0][0]).toMatchObject({
      change: { kind: "anchor", patch_id: "ai-halt", anchors: [{ within: "core-halt", pattern: "if u.spamTimer <= 0 then" }] },
      source: "resolver", conflict_id: CONFLICT.id, label: "Put Halt reset inside gcore's change",
    });
  });

  it("moves a live patch to another line with a fix, not a copy", async () => {
    const user = userEvent.setup();
    setUp();
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([line(4, "  u.moving = false", null)]));
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await user.click(await within(dialog).findByRole("button", { name: "Move to another line..." }));
    await user.click(within(within(dialog).getByRole("list", { name: "Lines to anchor on" })).getByRole("button", { name: /u\.moving = false/ }));
    await waitFor(() =>
      expect(vi.mocked(commands.simulationPreview).mock.calls.at(-1)?.[0]).toEqual({
        add_fixes: [{
          change: { kind: "anchor", patch_id: "ai-halt", anchors: [{ pattern: "u.moving = false", exact: true, position: "after" }], sites: [{ context: "if u.target then", ordinal: 1 }] },
          label: "", source: "resolver", conflict_id: CONFLICT.id,
        }],
        focus_file: FILE,
      }),
    );
  });

  it("a picker preview that a newer one replaced shows no warning", async () => {
    const user = userEvent.setup();
    setUp();
    vi.mocked(commands.anchorCandidates).mockImplementation(() => ok([line(4, "  u.moving = false", null)]));
    renderWithTooltips(ConflictResolver);
    resolver.show(CONFLICT.id);
    const dialog = await screen.findByRole("dialog", { name: "Resolve conflict" });
    await waitFor(() => expect(within(dialog).getAllByText("Resolves this conflict").length).toBeGreaterThan(0));
    const calls = vi.mocked(commands.simulationPreview).mock.calls.length;
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      Promise.resolve({ status: "error" as const, error: { kind: "cancelled" as const, message: "A newer preview replaced this one.", details: null } }),
    );
    await user.click(within(dialog).getByRole("button", { name: "Move to another line..." }));
    await user.click(within(within(dialog).getByRole("list", { name: "Lines to anchor on" })).getByRole("button", { name: /u\.moving = false/ }));
    await waitFor(() => expect(vi.mocked(commands.simulationPreview).mock.calls.length).toBeGreaterThan(calls));
    await new Promise((r) => setTimeout(r, 0));
    expect(within(dialog).queryByText(/could not be checked/)).toBeNull();
  });
});
