import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { LineRulesDiff, ModProfile } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    simulationPreview: vi.fn(),
    stackingSet: vi.fn(() => ok(null)),
    noticeDismiss: vi.fn(() => ok(null)),
    lineRulesSet: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { lineRules } from "../../src/lib/stores/linerules.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { stacking } from "../../src/lib/stores/stacking.svelte";
import LineRulesNotice from "../../src/screens/mods/patches/LineRulesNotice.svelte";
import GateHarness from "./harness/GateHarness.svelte";
import { renderWithTooltips } from "./harness/render";

const diff: LineRulesDiff = {
  files: ["main.lua"],
  stacks: ['main.lua line 9740 after "targety = y" (in love.keypressed): (none) -> gcore:main_lua:16, tactical_overhaul:main_lua:6'],
  rungs: [],
};

function setProfile(over: Partial<ModProfile> = {}, builtin = false) {
  profiles.list = [{ id: "p1", name: "Main", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s1", updated_at: "", is_builtin: builtin }];
  profiles.active = {
    id: "p1", name: "Main", created_at: "", updated_at: "", enabled_mods: ["gcore"], separators: [], mod_priorities: {},
    stacking: "dependencies", notices_seen: ["stacking_v1"], ...over,
  };
}

function setSimulation(change: LineRulesDiff | null) {
  loadOrder.simulation = {
    status: "ready",
    data: {
      total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts: [], files: [], file_stats: [],
      compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [],
      ...(change ? { line_rules_change: change } : {}),
    },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  stacking.reset();
  app.startupDone = true;
  prelaunch.open = false;
  prelaunch.notice = false;
  loadOrder.resolution = { status: "ready", data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" } };
  setProfile();
  setSimulation(diff);
});

afterEach(() => vi.restoreAllMocks());

describe("line rules notice", () => {
  it("shows only while the profile has no answer and the newer rules change something", () => {
    expect(lineRules.showNotice).toBe(true);
    expect(lineRules.countText).toBe("1 place");
    setProfile({ line_rules_v2: true });
    expect(lineRules.showNotice).toBe(false);
    setProfile({ line_rules_v2: false });
    expect(lineRules.showNotice).toBe(false);
    setProfile({}, true);
    expect(lineRules.showNotice).toBe(false);
    setProfile();
    setSimulation(null);
    expect(lineRules.showNotice).toBe(false);
    setSimulation({ files: [], stacks: [], rungs: [] });
    expect(lineRules.showNotice).toBe(false);
    setSimulation({ files: [], stacks: diff.stacks, rungs: ["main.lua p: place 1 by rung 1 -> place 1 on its own line"] });
    expect(lineRules.showNotice).toBe(false);
    setSimulation({ files: ["a.lua", "b.lua"], stacks: [], rungs: [] });
    expect(lineRules.countText).toBe("2 files");
    loadOrder.simulation = { status: "loading" };
    expect(lineRules.showNotice).toBe(false);
  });

  it("writes the answer and hides itself", async () => {
    const user = userEvent.setup();
    renderWithTooltips(LineRulesNotice, { canMutate: true });
    expect(screen.getByText(/This changes 1 place in this profile\./)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Review" }));
    expect(screen.getByRole("list", { name: "What changes" }).textContent).toContain("main.lua line 9740");
    await user.click(screen.getByRole("button", { name: "Use the new order" }));
    expect(commands.lineRulesSet).toHaveBeenCalledWith(true);
    expect(profiles.active?.line_rules_v2).toBe(true);
    expect(profiles.active?.notices_seen).toContain("stacking_v2");
    expect(lineRules.showNotice).toBe(false);
  });

  it("keeps the older order on request", async () => {
    const user = userEvent.setup();
    renderWithTooltips(LineRulesNotice, { canMutate: true });
    await user.click(screen.getByRole("button", { name: "Keep the older order" }));
    expect(commands.lineRulesSet).toHaveBeenCalledWith(false);
    expect(profiles.active?.line_rules_v2).toBe(false);
  });

  it("asks before the next launch, and launching without an answer writes nothing", async () => {
    vi.spyOn(game, "launch").mockResolvedValue(undefined);
    const user = userEvent.setup();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(within(dialog).getByRole("button", { name: "Use the new order" })).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Launch" }));
    await waitFor(() => expect(game.launch).toHaveBeenCalledWith("p1"));
    expect(commands.lineRulesSet).not.toHaveBeenCalled();
    expect(commands.noticeDismiss).not.toHaveBeenCalled();
  });

  it("does not stop a launch when the rules change nothing", async () => {
    vi.spyOn(game, "launch").mockResolvedValue(undefined);
    setSimulation(null);
    await prelaunch.request();
    expect(prelaunch.open).toBe(false);
    expect(game.launch).toHaveBeenCalledWith("p1");
  });
});
