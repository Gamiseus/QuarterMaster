import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { FixSuggestion, FixView, PreviewImpact } from "../../src/lib/bindings";
import { fix, view } from "./fix-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    fixesList: vi.fn(),
    fixesImport: vi.fn(),
    fixUndo: vi.fn(() => ok(null)),
    fixUndoPreview: vi.fn(),
    fixSetPaused: vi.fn(() => ok(null)),
    fixAccept: vi.fn(() => ok(null)),
    fixRebind: vi.fn(() => ok(null)),
    regionOptions: vi.fn(),
    anchorCandidates: vi.fn(),
    fixCreate: vi.fn(),
    fixSuggestionApply: vi.fn(() => ok([])),
    noticeDismiss: vi.fn(() => ok(null)),
    simulationPreview: vi.fn(),
    patchDetail: vi.fn(() => new Promise(() => {})),
    fileDiffGet: vi.fn(() => new Promise(() => {})),
    gluePatchRemove: vi.fn(() => ok(null)),
    patchSetEnabled: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import HealthSummary from "../../src/components/HealthSummary.svelte";
import { app } from "../../src/lib/stores/app.svelte";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { patchView } from "../../src/lib/stores/patchview.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { stacking } from "../../src/lib/stores/stacking.svelte";
import { modsView } from "../../src/screens/mods/mods-view.svelte";
import FixesView from "../../src/screens/mods/patches/FixesView.svelte";
import GateHarness from "./harness/GateHarness.svelte";
import { renderWithTooltips } from "./harness/render";

const NO_IMPACT: PreviewImpact = {
  files_changed: [], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: false,
};

/** GMenu changed Hotkeys after the user turned it off. */
const drifted = fix({
  status: { state: "needs_review", reasons: ["GMenu changed this patch since you made this fix"] },
  status_text: "GMenu changed this patch since you made this fix",
  drift: [
    {
      patch_id: "menu-hotkeys", role: "fix",
      before: { kind: "pattern", pattern: 'keys.menu = "m"', payload: 'keys.mods = "m"', position: "after", times: 1, mod_version: "1.2.0", taken_at: "" },
      after: { kind: "pattern", pattern: 'keys.menu = "m"', payload: 'keys.mods = "o"', position: "after", times: 1, mod_version: "1.2.1", taken_at: "" },
    },
  ],
});

const order = fix({
  id: "fx_2", label: "Run Targeting before Target picker", kind: "order", target_file: "scripts/ai.lua",
  patch: { patch_id: "ai-targeting", mod_id: "ai-tweaks", name: "Targeting", mod_name: "AI Tweaks" },
  provenance: { created_at: "2026-11-07T10:30:00Z", source: "resolver", conflict_id: "broken-anchor:scripts/ai.lua:ai-targeting" },
});

function show(list: FixView[], over: Parameters<typeof view>[1] = {}) {
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view(list, over)));
}

function setProfile(notices: string[] = ["stacking_v1", "fixes_import_v1"]) {
  profiles.list = [{ id: "p1", name: "Main", description: "", enabled_count: 5, is_active: true, linked_save_profile_id: "s1", updated_at: "", is_builtin: false }];
  profiles.active = { id: "p1", name: "Main", created_at: "", updated_at: "", enabled_mods: ["gcore"], separators: [], mod_priorities: {}, stacking: "dependencies", notices_seen: notices };
}

beforeEach(async () => {
  vi.clearAllMocks();
  fixes.reset();
  stacking.reset();
  patchView.reset();
  app.startupDone = true;
  prelaunch.open = false;
  prelaunch.notice = false;
  setProfile();
  loadOrder.resolution = { status: "ready", data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" } };
  loadOrder.simulation = {
    status: "ready",
    data: { total_patches: 4, applied_patches: 4, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] },
  };
  vi.mocked(commands.fixUndoPreview).mockImplementation(() => ok({ impact: { ...NO_IMPACT, files_changed: ["scripts/ui/keys.lua"] }, also_undoes: [], asks: [] }));
});

afterEach(() => vi.restoreAllMocks());

async function renderView(list: FixView[], over: Parameters<typeof view>[1] = {}) {
  show(list, over);
  await fixes.load();
  return renderWithTooltips(FixesView, { modNames: { gmenu: "GMenu" }, canMutate: true });
}

describe("fixes view", () => {
  it("lists fixes that need attention first, then the working ones", async () => {
    await renderView([order, drifted]);
    const attention = screen.getByRole("list", { name: "Fixes that need your attention" });
    const row = within(attention).getByRole("article", { name: "Turn off Hotkeys" });
    expect(within(row).getByText("Needs review")).toBeTruthy();
    expect(row.textContent).toContain("scripts/ui/keys.lua · Hotkeys (GMenu)");
    expect(row.textContent).toContain("Made when you turned a patch off, 7 Nov");
    expect(row.textContent).toContain("GMenu changed this patch since you made this fix");
    const working = within(screen.getByRole("list", { name: "Working fixes" })).getByRole("article", { name: "Run Targeting before Target picker" });
    expect(within(working).getByText("Working")).toBeTruthy();
    expect(working.textContent).toContain("From the conflict in scripts/ai.lua, 7 Nov");
    expect(within(working).queryByRole("button", { name: "Review..." })).toBeNull();
  });

  it("says while the suggestions are still being made", async () => {
    await renderView([order], { suggestions_pending: true });
    expect(screen.getByRole("status").textContent).toBe("Checking for suggested fixes...");
    expect(screen.getByRole("article", { name: "Run Targeting before Target picker" })).toBeTruthy();
  });

  it("says once why there are no suggestions", async () => {
    const why = "No suggested fixes: the game files could not be read. Check the game folder in Settings.";
    await renderView([order], { suggestions_note: why });
    expect(screen.getAllByText(why)).toHaveLength(1);
    expect(screen.queryByText("Checking for suggested fixes...")).toBeNull();
    expect(screen.getByRole("article", { name: "Run Targeting before Target picker" })).toBeTruthy();
  });

  it("is busy while a reload runs", async () => {
    const { container } = await renderView([order]);
    const root = container.querySelector(".fixes-view")!;
    expect(root.getAttribute("aria-busy")).toBe("false");
    let answer: (v: { status: "ok"; data: ReturnType<typeof view> }) => void = () => {};
    vi.mocked(commands.fixesList).mockImplementation(() => new Promise((r) => (answer = r)));
    const reload = fixes.load();
    await waitFor(() => expect(root.getAttribute("aria-busy")).toBe("true"));
    answer({ status: "ok", data: view([order]) });
    await reload;
    await waitFor(() => expect(root.getAttribute("aria-busy")).toBe("false"));
  });

  it("Undo... previews, then undoes", async () => {
    const user = userEvent.setup();
    await renderView([order]);
    await user.click(screen.getByRole("button", { name: "Undo..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Undo "Run Targeting before Target picker"?' });
    await waitFor(() => expect(dialog.textContent).toContain("Changes 1 file: scripts/ui/keys.lua."));
    expect(commands.fixUndoPreview).toHaveBeenCalledWith("fx_2");
    await user.click(within(dialog).getByRole("button", { name: "Undo fix" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenCalledWith("fx_2", false));
  });

  it("Undo... names the later fixes it takes along and confirms them", async () => {
    const user = userEvent.setup();
    const later = fix({ id: "fx_3", label: "Run Hotkeys first", kind: "order" });
    vi.mocked(commands.fixUndoPreview).mockImplementation(() => ok({ impact: NO_IMPACT, also_undoes: ["fx_3"], asks: [] }));
    await renderView([fix(), later]);
    await user.click(within(screen.getByRole("article", { name: "Turn off Hotkeys" })).getByRole("button", { name: "Undo..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Undo "Turn off Hotkeys"?' });
    const also = await within(dialog).findByRole("list", { name: "Also undone" });
    expect(also.textContent).toContain("Run Hotkeys first");
    await user.click(within(dialog).getByRole("button", { name: "Undo fix" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenCalledWith("fx_1", true));
  });

  it("Review... of a drifted Disable shows the change; Keep it off accepts it", async () => {
    const user = userEvent.setup();
    await renderView([drifted]);
    await user.click(screen.getByRole("button", { name: "Review..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Review "Turn off Hotkeys"' });
    const code = within(dialog).getByRole("list", { name: "The code it adds" });
    expect(code.textContent).toMatch(/Was:\s+keys\.mods = "m"/);
    expect(code.textContent).toMatch(/Now:\s+keys\.mods = "o"/);
    expect(dialog.textContent).toContain("(version 1.2.0)");
    await user.click(within(dialog).getByRole("button", { name: "Keep it off" }));
    await waitFor(() => expect(commands.fixAccept).toHaveBeenCalledWith("fx_1"));
  });

  it("Review... of a fix several patches could be asks which one, then rebinds", async () => {
    const user = userEvent.setup();
    const ambiguous = fix({
      status: { state: "needs_review", reasons: ["2 patches could be gmenu:keys; nothing is applied until you pick one"] },
      status_text: "2 patches could be gmenu:keys; nothing is applied until you pick one",
      candidates: [
        { patch_id: "menu-entry", mod_id: "gmenu", name: "Menu entry", mod_name: "GMenu" },
        { patch_id: "menu-hotkeys", mod_id: "gmenu", name: "Hotkeys", mod_name: "GMenu" },
      ],
    });
    await renderView([ambiguous]);
    await user.click(screen.getByRole("button", { name: "Review..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Review "Turn off Hotkeys"' });
    const use = within(dialog).getByRole("button", { name: "Use this patch" });
    expect(use).toHaveProperty("disabled", true);
    expect(within(dialog).queryByRole("button", { name: "Keep it off" })).toBeNull();
    const group = within(dialog).getByRole("radiogroup", { name: "Which patch is this fix for?" });
    await user.click(within(group).getByRole("radio", { name: /Hotkeys \(GMenu\)/ }));
    expect(use).toHaveProperty("disabled", false);
    await user.click(use);
    await waitFor(() => expect(commands.fixRebind).toHaveBeenCalledWith("fx_1", "menu-hotkeys"));
    expect(commands.fixAccept).not.toHaveBeenCalled();
  });

  it("Review... of an Anchor fix on its own line picks a new line and replaces the fix", async () => {
    const user = userEvent.setup();
    const fell = fix({
      id: "fx_9", label: "Keep Halt reset next to Clear pathfinding on Halt", kind: "anchor", target_file: "scripts/orders.lua",
      status: { state: "fell_back", sites: 1, reason: "Uses its own line: GCore's change is gone" }, status_text: "Uses its own line: GCore's change is gone",
      patch: { patch_id: "ai-halt", mod_id: "ai-tweaks", name: "Halt reset", mod_name: "AI Tweaks" }, source: "resolver",
      provenance: { created_at: "2026-11-07T10:30:00Z", source: "resolver", conflict_id: "c1" },
    });
    vi.mocked(commands.fileDiffGet).mockImplementation(() =>
      ok({ status: "ready", data: { original_lines: ["a", "  if u.target then", "b"], result: { target_file: "scripts/orders.lua", final_lines: [], records: [] } } }) as never,
    );
    vi.mocked(commands.regionOptions).mockImplementation(() =>
      ok({ target_file: "scripts/orders.lua", patch_id: "ai-halt", consumer: null, a_is_at: false, move_by_copy: false, b_patch_id: null, b_mod_id: null, options: [], sites: [], a_sites: [] }),
    );
    vi.mocked(commands.anchorCandidates).mockImplementation(() =>
      ok([{ line: 2, text: "  if u.target then", raw_text: "  if u.target then", matches_in_file: 1 }] as never),
    );
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: NO_IMPACT }));
    await renderView([fell]);
    await user.click(screen.getByRole("button", { name: "Review..." }));
    const review = await screen.findByRole("dialog", { name: 'Review "Keep Halt reset next to Clear pathfinding on Halt"' });
    expect(within(review).queryByRole("button", { name: "Keep this fix" })).toBeNull();
    await user.click(within(review).getByRole("button", { name: "Pick a new line..." }));
    const pick = await screen.findByRole("dialog", { name: 'Pick a new line for "Keep Halt reset next to Clear pathfinding on Halt"' });
    const lines = await within(pick).findByRole("list", { name: "Lines to anchor on" });
    expect(commands.anchorCandidates).toHaveBeenCalledWith("scripts/orders.lua", 1, 8, null);
    await user.click(within(lines).getByRole("button", { name: /if u\.target then/ }));
    const draft = {
      change: { kind: "anchor", patch_id: "ai-halt", anchors: [{ pattern: "if u.target then", exact: true, position: "after" }], sites: [] },
      label: "Keep Halt reset next to Clear pathfinding on Halt", source: "resolver", conflict_id: "c1", option_key: null, approved: null,
    };
    await waitFor(() => expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: [draft], remove_fixes: ["fx_9"], focus_file: "scripts/orders.lua" }));
    expect(within(pick).queryByText("Does not resolve it")).toBeNull();
    const apply = within(pick).getByRole("button", { name: "Apply" });
    await waitFor(() => expect(apply).toHaveProperty("disabled", false));
    await user.click(apply);
    await waitFor(() => expect(commands.fixSuggestionApply).toHaveBeenCalledWith([draft], ["fx_9"]));
    expect(commands.fixAccept).not.toHaveBeenCalled();
  });

  it("Review... Turn it back on goes through the undo preview", async () => {
    const user = userEvent.setup();
    await renderView([drifted]);
    await user.click(screen.getByRole("button", { name: "Review..." }));
    const review = await screen.findByRole("dialog", { name: 'Review "Turn off Hotkeys"' });
    await user.click(within(review).getByRole("button", { name: "Turn it back on..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Undo "Turn off Hotkeys"?' });
    await user.click(within(dialog).getByRole("button", { name: "Undo fix" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenCalledWith("fx_1", false));
    expect(commands.fixAccept).not.toHaveBeenCalled();
  });

  it("pauses a fix and shows it in its file", async () => {
    const user = userEvent.setup();
    await renderView([fix()]);
    await user.click(screen.getByRole("switch", { name: "Pause" }));
    await waitFor(() => expect(commands.fixSetPaused).toHaveBeenCalledWith("fx_1", true));
    patchView.view = "fixes";
    await user.click(screen.getByRole("button", { name: "Show in file" }));
    expect(patchView.view).toBe("changes");
    expect(patchView.patch).toBe("menu-hotkeys");
  });

  it("the import notice shows once", async () => {
    const user = userEvent.setup();
    setProfile(["stacking_v1"]);
    await renderView([fix({ source: "migrated", provenance: { created_at: "", source: "migrated" } })], {
      journal: [{ index: 0, at: "", op: "migrated", label: "Imported", removed: 0, added: 1 }],
    });
    expect(screen.getByText(/QuarterMaster now keeps a list of your fixes\. 1 earlier change was imported\./)).toBeTruthy();
    expect(screen.getByText("Carried over from an earlier version")).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Got it" }));
    expect(commands.noticeDismiss).toHaveBeenCalledWith("fixes_import_v1");
    await waitFor(() => expect(screen.queryByText(/now keeps a list of your fixes/)).toBeNull());
  });

  it("an unmigrated profile shows read-only rows and Retry import", async () => {
    const user = userEvent.setup();
    const row = fix({ id: "legacy:disabled_patches:0", legacy: true, source: "migrated", provenance: { created_at: "", source: "migrated" } });
    await renderView([row], { migrated: false, migration_error: "the profile's mods could not be read" });
    expect(screen.getByText("Your earlier fixes could not be imported yet.")).toBeTruthy();
    expect(screen.getByText(/the profile's mods could not be read/)).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Undo..." })).toBeNull();
    expect(screen.queryByRole("switch", { name: "Pause" })).toBeNull();
    // A legacy row is still taken out with the command that made it.
    await user.click(screen.getByRole("button", { name: "Turn back on" }));
    expect(commands.patchSetEnabled).toHaveBeenCalledWith("menu-hotkeys", true);
    vi.mocked(commands.fixesImport).mockImplementation(() => ok(view([fix()])));
    await user.click(screen.getByRole("button", { name: "Retry import" }));
    await waitFor(() => expect(screen.getByRole("button", { name: "Undo..." })).toBeTruthy());
  });
});

describe("legacy rows and row names", () => {
  it("a legacy adjusted copy can be removed", async () => {
    const user = userEvent.setup();
    const copy = fix({
      id: "legacy:glue_patches:0", kind: "adjusted_copy", label: "Halt reset copy", legacy: true, source: "migrated", glue_id: "glue_halt",
      provenance: { created_at: "", source: "migrated" }, can_export: false,
    });
    await renderView([copy], { migrated: false, migration_error: "stopped" });
    expect(screen.getByText(/Remove them here, or change them where you made them\./)).toBeTruthy();
    show([], { migrated: false, migration_error: "stopped" });
    await user.click(screen.getByRole("button", { name: "Remove" }));
    expect(commands.gluePatchRemove).toHaveBeenCalledWith("glue_halt");
    await waitFor(() => expect(screen.queryByRole("article", { name: "Halt reset copy" })).toBeNull());
  });

  it("each row's controls say which fix they are for", async () => {
    await renderView([fix(), order]);
    const described = (el: HTMLElement) => document.getElementById(el.getAttribute("aria-describedby") ?? "")?.textContent;
    const pauses = screen.getAllByRole("switch", { name: "Pause" });
    expect(pauses.map(described)).toEqual(["Turn off Hotkeys", "Run Targeting before Target picker"]);
    expect(screen.getAllByRole("button", { name: "Undo..." }).map(described)).toEqual(["Turn off Hotkeys", "Run Targeting before Target picker"]);
    expect(screen.getAllByRole("button", { name: "Show in file" }).map(described)).toEqual(["Turn off Hotkeys", "Run Targeting before Target picker"]);
  });
});

describe("older adjusted copies", () => {
  const copy = fix({
    id: "fx_9", kind: "adjusted_copy", label: "Adjusted copy of Vehicle init", target_file: "main.lua", glue_id: "glue:vehicle-init",
    patch: { patch_id: "vehicle-init", mod_id: "vehicle-pack", name: "Vehicle init", mod_name: "Vehicle Pack" },
    source: "resolver", provenance: { created_at: "2026-10-12T09:00:00Z", source: "resolver" }, can_export: false, run_like_mod: "vehicle-pack",
  });
  const runLike = { kind: "adjusted_copy_run_as", glue_id: "glue:vehicle-init", run_as: "base" };

  it("Run it like <mod> previews the change, then applies it", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: { ...NO_IMPACT, files_changed: ["main.lua"] } }),
    );
    vi.mocked(commands.fixCreate).mockImplementation(() => ok({ ...copy, run_like_mod: null }));
    show([copy]);
    await fixes.load();
    renderWithTooltips(FixesView, { modNames: { "vehicle-pack": "Vehicle Pack" }, canMutate: true });
    await user.click(screen.getByRole("button", { name: "Run it like Vehicle Pack..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Run "Adjusted copy of Vehicle init" like Vehicle Pack?' });
    expect(dialog.textContent).toContain("The copy runs as Vehicle Pack, in the place of Vehicle init (Vehicle Pack), instead of after every mod's patches.");
    await waitFor(() => expect(dialog.textContent).toContain("Changes 1 file: main.lua."));
    expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: [expect.objectContaining({ change: runLike })], focus_file: "main.lua" });
    await user.click(within(dialog).getByRole("button", { name: "Run it like Vehicle Pack" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledWith(expect.objectContaining({ change: runLike, source: "resolver" })));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("Apply waits for the preview and is refused when a file would break", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: { ...NO_IMPACT, compile_errors_new: ["main.lua"], breaks_file: true } }),
    );
    await renderView([copy]);
    await user.click(screen.getByRole("button", { name: "Run it like vehicle-pack..." }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(dialog.textContent).toContain("would not compile"));
    expect((within(dialog).getByRole("button", { name: "Run it like vehicle-pack" }) as HTMLButtonElement).disabled).toBe(true);
    expect(commands.fixCreate).not.toHaveBeenCalled();
  });

  it("Run it last again previews the change on a switched copy, then applies it", async () => {
    const user = userEvent.setup();
    const switched = { ...copy, run_like_mod: null, can_run_last: true };
    const runLast = { ...runLike, run_as: "legacy" };
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: { ...NO_IMPACT, files_changed: ["main.lua"] } }),
    );
    vi.mocked(commands.fixCreate).mockImplementation(() => ok({ ...copy }));
    show([switched]);
    await fixes.load();
    renderWithTooltips(FixesView, { modNames: { "vehicle-pack": "Vehicle Pack" }, canMutate: true });
    expect(screen.queryByRole("button", { name: /^Run it like/ })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Run it last again..." }));
    const dialog = await screen.findByRole("dialog", { name: 'Run "Adjusted copy of Vehicle init" last again?' });
    expect(dialog.textContent).toContain("The copy runs after every mod's patches again, instead of in the place of Vehicle init (Vehicle Pack).");
    await waitFor(() => expect(dialog.textContent).toContain("Changes 1 file: main.lua."));
    expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: [expect.objectContaining({ change: runLast })], focus_file: "main.lua" });
    await user.click(within(dialog).getByRole("button", { name: "Run it last again" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledWith(expect.objectContaining({ change: runLast })));
  });

  it("is not offered on a copy that runs like its mod, a paused copy or a legacy row", async () => {
    await renderView([
      fix({ ...copy, id: "fx_a", label: "New copy", run_like_mod: null }),
      fix({ ...copy, id: "fx_b", label: "Paused copy", paused: true, status: { state: "paused" }, status_text: "Paused" }),
    ]);
    expect(screen.queryByRole("button", { name: /^Run it like/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Run it last/ })).toBeNull();
    await renderView([fix({ ...copy, id: "legacy:glue_patches:0", legacy: true, source: "migrated", can_run_last: true })], { migrated: false, migration_error: "stopped" });
    expect(screen.queryByRole("button", { name: /^Run it like/ })).toBeNull();
    expect(screen.queryByRole("button", { name: /^Run it last/ })).toBeNull();
  });
});

describe("suggested fixes", () => {
  const combined: FixSuggestion = {
    key: "combined:fx_1:to-6",
    kind: "combined",
    label: "Turn GCore › Clear pathfinding on Halt back on, and keep Tactical Overhaul's Halt reset next to GCore's copy of its line",
    drafts: [
      {
        change: { kind: "anchor", patch_id: "to-6", anchors: [{ within: "gcore-16", pattern: "targety = y", exact: true }], sites: [] },
        label: "Keep Tactical Overhaul's Halt reset next to GCore's copy of its line",
        source: "suggestion",
        conflict_id: null,
        option_key: "combined:fx_1:to-6",
        approved: null,
      },
    ],
    removes: ["fx_1"],
    safe: true,
    fix_id: "fx_1",
  };

  it("previews a suggestion, then applies its drafts and removes", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: { ...NO_IMPACT, files_changed: ["main.lua"] } }),
    );
    vi.mocked(commands.fixCreate).mockImplementation(() => ok(fix()));
    await renderView([fix()], { suggestions: [combined] });
    const card = within(screen.getByRole("list", { name: "Suggested fixes" })).getByRole("article", { name: combined.label });
    expect(within(card).getByRole("button", { name: "Apply" }).hasAttribute("disabled")).toBe(true);
    await user.click(within(card).getByRole("button", { name: "Preview" }));
    expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: combined.drafts, remove_fixes: ["fx_1"] });
    await waitFor(() => expect(within(card).getByRole("button", { name: "Apply" }).hasAttribute("disabled")).toBe(false));
    await user.click(within(card).getByRole("button", { name: "Apply" }));
    // One write, with the same adds and removes the preview checked; later fixes are not undone.
    await waitFor(() => expect(commands.fixSuggestionApply).toHaveBeenCalledWith(combined.drafts, ["fx_1"]));
    expect(commands.fixUndo).not.toHaveBeenCalled();
    expect(commands.fixCreate).not.toHaveBeenCalled();
  });

  it("says when a preview could not run, and Preview tries again", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementationOnce(() =>
      Promise.resolve({ status: "error" as const, error: { kind: "cancelled" as const, message: "A newer preview replaced this one.", details: null } }),
    );
    await renderView([fix()], { suggestions: [combined] });
    const card = within(screen.getByRole("list", { name: "Suggested fixes" })).getByRole("article", { name: combined.label });
    const previewButton = within(card).getByRole("button", { name: "Preview" });
    expect(document.getElementById(previewButton.getAttribute("aria-describedby") ?? "")?.textContent).toBe(combined.label);
    await user.click(previewButton);
    expect((await within(card).findByRole("alert")).textContent).toBe("Could not check this fix: A newer preview replaced this one. Try again.");
    expect(within(card).getByRole("button", { name: "Apply" }).hasAttribute("disabled")).toBe(true);
    vi.mocked(commands.simulationPreview).mockImplementation(() =>
      ok({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: { ...NO_IMPACT, files_changed: ["main.lua"] } }),
    );
    await user.click(within(card).getByRole("button", { name: "Preview" }));
    await waitFor(() => expect(within(card).getByRole("button", { name: "Apply" }).hasAttribute("disabled")).toBe(false));
    expect(within(card).queryByRole("alert")).toBeNull();
  });

  it("Not now survives the view being shown again", async () => {
    const user = userEvent.setup();
    const { unmount } = await renderView([fix()], { suggestions: [combined] });
    await user.click(screen.getByRole("button", { name: "Not now" }));
    expect(screen.queryByRole("list", { name: "Suggested fixes" })).toBeNull();
    unmount();
    renderWithTooltips(FixesView, { modNames: {}, canMutate: true });
    expect(screen.getByRole("article", { name: "Turn off Hotkeys" })).toBeTruthy();
    expect(screen.queryByRole("list", { name: "Suggested fixes" })).toBeNull();
  });

  it("a moved fix is reviewed, not applied", async () => {
    const user = userEvent.setup();
    const rebind: FixSuggestion = { key: "rebind:fx_1", kind: "rebind", label: 'Pick which patch "Turn off Hotkeys" is for', drafts: [], removes: [], safe: false, fix_id: "fx_1" };
    await renderView([fix()], { suggestions: [rebind] });
    const card = within(screen.getByRole("list", { name: "Suggested fixes" })).getByRole("article", { name: rebind.label });
    expect(within(card).queryByRole("button", { name: "Apply" })).toBeNull();
    expect(within(card).queryByRole("button", { name: "Preview" })).toBeNull();
    await user.click(within(card).getByRole("button", { name: "Review..." }));
    expect(await screen.findByRole("dialog", { name: 'Review "Turn off Hotkeys"' })).toBeTruthy();
  });
});

describe("fix warnings elsewhere", () => {
  beforeEach(() => vi.spyOn(game, "launch").mockResolvedValue(undefined));

  it("the pre-launch dialog counts them and still launches", async () => {
    const user = userEvent.setup();
    show([drifted, order, fix({ id: "fx_9", status: { state: "suspended", reason: "x" } })]);
    await fixes.load();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("Some of your fixes need a look. You can still launch.");
    const list = within(dialog).getByRole("list", { name: "Fixes to review" });
    expect(within(list).getAllByRole("listitem").map((li) => li.textContent)).toEqual(["1 fix needs review", "1 fix is suspended"]);
    expect(within(dialog).getAllByRole("button", { name: "Cancel" })).toHaveLength(1);
    await user.click(within(dialog).getByRole("button", { name: "Launch" }));
    await waitFor(() => expect(game.launch).toHaveBeenCalledWith("p1"));
  });

  it("Review fixes opens the Fixes view", async () => {
    const user = userEvent.setup();
    show([drifted]);
    await fixes.load();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    await user.click(within(dialog).getByRole("button", { name: "Review fixes" }));
    expect(modsView.tab).toBe("patches");
    expect(patchView.view).toBe("fixes");
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("no warnings: Launch goes straight through", async () => {
    show([order]);
    await fixes.load();
    await prelaunch.request();
    expect(game.launch).toHaveBeenCalledWith("p1");
    expect(prelaunch.open).toBe(false);
  });

  it("the title bar shows how many fixes to review", async () => {
    show([drifted]);
    await fixes.load();
    render(HealthSummary);
    expect(screen.getByTestId("fix-summary").textContent).toContain("1 fix to review");
    show([order]);
    await fixes.load();
    await waitFor(() => expect(screen.queryByTestId("fix-summary")).toBeNull());
  });
});
