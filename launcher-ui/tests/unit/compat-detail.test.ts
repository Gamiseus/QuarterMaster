import { beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import type { CompatChangesView, ModPatchStatus, OverrideReport, PatchDetail, PatchExecutionRecord, SimulationOverview } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modPatchesGet: vi.fn(),
    compatChangesGet: vi.fn(),
    patchSetEnabled: vi.fn(() => ok(null)),
    patchDetail: vi.fn(),
    patchSetEnabledMany: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { changedBy, changedMods, ignoredLines, idleLines, namesPatch, tiedTo } from "../../src/lib/patches/compat";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import PatchesTab from "../../src/screens/mods/detail/PatchesTab.svelte";
import PatchInspector from "../../src/screens/mods/patches/PatchInspector.svelte";
import { renderWithTooltips } from "./harness/render";

const applied: OverrideReport = {
  from_mod: "ai-compat", target: "ai-tweaks:ai-init", action: "order", status: "applied", detail: "AI Compat changes ai-tweaks:ai-init: order",
};
const notRequired: OverrideReport = {
  from_mod: "ai-compat", target: "vehicle-pack:vehicle-init", action: "disable", status: "rejected_not_required",
  detail: "AI Compat lists a change to Vehicle Pack's patch but does not require Vehicle Pack; QuarterMaster ignores it",
};
const waiting: OverrideReport = {
  from_mod: "ai-compat", target: "gmenu:menu-entry", action: "priority", status: "waiting",
  detail: "Waiting for GMenu: AI Compat's change to gmenu:menu-entry does nothing while GMenu is off",
};
const skippedRung = {
  patch_id: "threat-legend", rung: 0, reason: "not_required", source: "author",
  detail: "AI Compat places code inside Tactical HUD's change but does not require Tactical HUD; QuarterMaster uses its own line",
};

function simulation(overrides: OverrideReport[]): SimulationOverview {
  return {
    total_patches: 1, applied_patches: 1, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null },
    plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [], overrides,
  };
}

const row = (patch_id: string, name: string): ModPatchStatus => ({ patch_id, name, target_file: "main.lua", state: "applied", conflicts: [] });

beforeEach(() => {
  vi.clearAllMocks();
  patches.reset();
  fixes.reset();
  mods.list = {
    status: "ready",
    data: [mod("ai-compat", { name: "AI Compat" }), mod("ai-tweaks", { name: "AI Tweaks" }), mod("vehicle-pack", { name: "Vehicle Pack" }), mod("gmenu", { name: "GMenu" })],
  };
  loadOrder.simulation = { status: "ready", data: simulation([applied, notRequired]) };
});

async function renderTab(modId: string, rows: ModPatchStatus[], view: CompatChangesView) {
  vi.mocked(commands.modPatchesGet).mockImplementation(() => ok({ status: "ready" as const, data: rows }));
  vi.mocked(commands.compatChangesGet).mockImplementation(() => ok({ status: "ready" as const, data: view }));
  await patches.load(modId);
  render(PatchesTab, { modId, canMutate: true });
}

describe("compat mod detail", () => {
  it("a compat mod lists the mods it changes and warns about ignored changes", async () => {
    await renderTab("ai-compat", [row("threat-legend", "Threat legend")], { applied: [applied], rejected: [notRequired, waiting], rejected_rungs: [skippedRung] });
    expect(commands.compatChangesGet).toHaveBeenCalledWith("ai-compat");
    const ignored = await screen.findByRole("list", { name: "Ignored changes" });
    expect(ignored.textContent).toContain("AI Compat lists a change to Vehicle Pack's patch but does not require Vehicle Pack; QuarterMaster ignores it.");
    expect(ignored.textContent).toContain("AI Compat places code inside Tactical HUD's change but does not require Tactical HUD; QuarterMaster uses its own line.");
    expect(screen.getByText("QuarterMaster ignores some of this mod's changes.")).toBeTruthy();
    const section = screen.getByRole("region", { name: "Changes to other mods" });
    expect(within(section).getByRole("heading", { name: "Changes patches of: AI Tweaks" })).toBeTruthy();
    expect(within(section).getByRole("list", { name: "Changes it makes" }).textContent).toContain("AI Compat changes ai-tweaks:ai-init: order.");
    // Waiting for a mod that is off is not the mod's fault: plain, not in the warning.
    expect(within(section).getByRole("list", { name: "Changes not in use now" }).textContent).toContain("Waiting for GMenu");
    expect(ignored.textContent).not.toContain("Waiting for GMenu");
  });

  it("a changed patch gets a second badge; a mod without overrides shows no compat section", async () => {
    await renderTab("ai-tweaks", [row("ai-init", "AI init"), row("ai-overlay", "AI overlay")], { applied: [], rejected: [], rejected_rungs: [] });
    const items = await screen.findAllByRole("listitem");
    const init = items.find((li) => li.textContent?.includes("AI init"))!;
    const overlay = items.find((li) => li.textContent?.includes("AI overlay"))!;
    expect(within(init).getByText("Changed by AI Compat")).toBeTruthy();
    expect(within(overlay).queryByText(/Changed by/)).toBeNull();
    await waitFor(() => expect(commands.compatChangesGet).toHaveBeenCalledWith("ai-tweaks"));
    expect(screen.queryByRole("region", { name: "Changes to other mods" })).toBeNull();
    expect(screen.queryByRole("list", { name: "Ignored changes" })).toBeNull();
  });

  it("a patch the engine changed through an alias gets the badge from its row", async () => {
    // The override names the patch through a `provides` alias, so the target text does not match.
    loadOrder.simulation = { status: "ready", data: simulation([{ ...applied, target: "AI-Core:ai-overlay" }]) };
    await renderTab("ai-tweaks", [{ ...row("ai-overlay", "AI overlay"), changed_by: ["ai-compat"] }, row("ai-init", "AI init")], { applied: [], rejected: [], rejected_rungs: [] });
    const items = await screen.findAllByRole("listitem");
    const overlay = items.find((li) => li.textContent?.includes("AI overlay"))!;
    const init = items.find((li) => li.textContent?.includes("AI init"))!;
    expect(within(overlay).getByText("Changed by AI Compat")).toBeTruthy();
    expect(within(init).queryByText(/Changed by/)).toBeNull();
  });

  it("an author rung skipped on an ordinary mod shows the same warning", async () => {
    await renderTab("gmenu", [row("menu-entry", "Menu entry")], {
      applied: [], rejected: [],
      rejected_rungs: [{ ...skippedRung, patch_id: "menu-entry", detail: "GMenu places code inside GCore's change but does not require GCore; QuarterMaster uses its own line" }],
    });
    const ignored = await screen.findByRole("list", { name: "Ignored changes" });
    expect(ignored.textContent).toBe("GMenu places code inside GCore's change but does not require GCore; QuarterMaster uses its own line.");
  });
});

describe("compat badges in the inspector", () => {
  const detail: PatchDetail = {
    patch_id: "ai-init", name: "AI init", mod_id: "ai-tweaks", source_file: "AITweaks/qm.toml", priority: 60,
    definition: { pattern: { pattern: "  initGame()", position: "after", target: "main.lua", payload: "  aiTweaks.setup()", times: 1, id: "ai-init", name: "AI init", priority: null } },
    positions: [], declared_before: [], declared_after: [], profile_rules: [], requires: [], required_by: [], disabled: false, replaces_patch_id: null,
  };
  const record: PatchExecutionRecord = {
    patch_id: "ai-init", patch_name: "AI init", mod_id: "ai-tweaks", source_file: "", target_file: "main.lua", patch_type: "pattern", priority: 60,
    matched_count: 1, expected_count: 1, on_failure: "warn", status: "applied", warnings: [], regions: [],
    anchoring: { source: "compat:ai-compat", sites: [{ site: 0, vanilla_line: 121, rung: 0, anchored_on: "gcore:core-init", fallback: null, followed: false, b_drift: false, lost: false }] },
    changed_by: ["ai-compat"],
  };

  it("says which compat mod changed it and which patch it is tied to", () => {
    renderWithTooltips(PatchInspector, { detail, modNames: { "ai-compat": "AI Compat", gcore: "GCore" }, canMutate: true, onselect: () => {}, record });
    expect(screen.getByText("Changed by AI Compat")).toBeTruthy();
    expect(screen.getByText("Tied to GCore")).toBeTruthy();
    expect(screen.getByRole("list", { name: "Changes by compatibility patches" }).textContent).toContain("AI Compat changes ai-tweaks:ai-init: order");
  });

  it("shows no compat badge without a change", () => {
    loadOrder.simulation = { status: "ready", data: simulation([]) };
    renderWithTooltips(PatchInspector, { detail, modNames: {}, canMutate: true, onselect: () => {} });
    expect(screen.queryByText(/Changed by/)).toBeNull();
    expect(screen.queryByText(/Tied to/)).toBeNull();
  });
});

describe("compat helpers", () => {
  it("matches targets by id or mod:id, any case", () => {
    expect(namesPatch("AI-Tweaks:AI-Init", "ai-tweaks", "ai-init")).toBe(true);
    expect(namesPatch("gcore:main_lua:16", "gcore", "gcore:main_lua:16")).toBe(true);
    expect(namesPatch("ai-tweaks:ai-init", "gcore", "ai-init")).toBe(false);
    expect(changedBy([applied, notRequired], "ai-tweaks", "ai-init")).toEqual(["ai-compat"]);
    expect(changedBy([notRequired], "vehicle-pack", "vehicle-init")).toEqual([]);
    expect(tiedTo(null)).toEqual([]);
    const view = { applied: [applied], rejected: [notRequired, waiting], rejected_rungs: [] };
    expect(changedMods(view)).toEqual(["ai-tweaks"]);
    expect(ignoredLines(view)).toHaveLength(1);
    expect(idleLines(view)).toHaveLength(1);
  });
});

describe("mod detail conflicts", () => {
  it("lists a module conflict no patch row has, and info notes apart", async () => {
    const base = { mod_b_id: null, patch_b_id: null, suggestions: [] };
    const note = { ...base, id: "multi", severity: "info", kind: "multi_match", target_file: "main.lua", mod_a_id: "gmenu", patch_a_id: "menu", description: "Menu matches 2 places." };
    const shadow = { ...base, id: "shadowed:includes/ser.lua", severity: "warning", kind: "shadowed_file", target_file: "includes/ser.lua", mod_a_id: "gmenu", patch_a_id: "gmenu:module:ser", description: "" };
    loadOrder.simulation = { status: "ready", data: { ...simulation([]), conflicts: [note, shadow] } };
    await renderTab("gmenu", [{ ...row("menu", "Menu"), conflicts: [note] }], { applied: [], rejected: [], rejected_rungs: [] });
    const mine = await screen.findByTestId("mod-conflict");
    expect(mine.textContent).toContain("GMenu replaces includes/ser.lua with a module of its own");
    expect(within(mine).queryByRole("button")).toBeNull();
    const notes = screen.getByRole("region", { name: "Notes" });
    expect(notes.textContent).toContain("Menu matches 2 places.");
    expect(within(notes).queryByRole("button")).toBeNull();
    expect(screen.queryByRole("button", { name: "Resolve..." })).toBeNull();
  });
});

describe("a patch with several target files", () => {
  it("lists one row per file instead of failing on the repeated patch id", async () => {
    const two: ModPatchStatus[] = [
      { ...row("squad-size", "Squad size"), target_file: "includes/bcChecks.lua" },
      { ...row("squad-size", "Squad size"), target_file: "includes/urb_engine.lua" },
    ];
    await renderTab("gmenu", two, { applied: [], rejected: [], rejected_rungs: [] });
    expect(screen.getAllByText("Squad size")).toHaveLength(2);
    expect(screen.getByText("includes/bcChecks.lua")).toBeTruthy();
    expect(screen.getByText("includes/urb_engine.lua")).toBeTruthy();
  });
});
