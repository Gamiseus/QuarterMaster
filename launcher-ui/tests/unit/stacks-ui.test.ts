import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ModProfile, PreviewResult, SharedStack, StackBlock, StackChange, StackReason } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    stacksGet: vi.fn(),
    simulationPreview: vi.fn(),
    stackingSet: vi.fn(() => ok(null)),
    noticeDismiss: vi.fn(() => ok(null)),
    fixCreate: vi.fn(),
    fixesList: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import { stackSentences } from "../../src/lib/patches/explain";
import { blockLabel, moveChoices, moveToStackRule, reasonLabel, stackHeading, wasText } from "../../src/lib/patches/stacks";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { stacking } from "../../src/lib/stores/stacking.svelte";
import StackModeDialog from "../../src/screens/mods/patches/StackModeDialog.svelte";
import StackView from "../../src/screens/mods/patches/StackView.svelte";
import StackingNotice from "../../src/screens/mods/patches/StackingNotice.svelte";
import GateHarness from "./harness/GateHarness.svelte";
import { renderWithTooltips } from "./harness/render";

const NAMES: Record<string, string> = { gcore: "GCore", gmenu: "GMenu", to: "Tactical Overhaul", gdumper: "GDumper", gse: "GSE" };
const modName = (id: string) => NAMES[id] ?? id;

const block = (patch_id: string, mod_id: string, first: number, reason?: StackReason): StackBlock => ({
  patch_id, patch_name: `${patch_id} name`, mod_id, first_line: first, last_line: first + 1, ...(reason ? { reason } : {}),
});

/** The main.lua:16 stack in dependency order. */
const directives: SharedStack = {
  target_file: "main.lua", file_line: 16, anchor_text: 'require "includes/directives"', side: "after", site_label: "outside any function",
  mode: "dependencies",
  blocks: [
    block("gcore-11", "gcore", 17),
    block("gmenu-3", "gmenu", 19, { kind: "below_dependency", of: "gcore" }),
    block("gdumper-2", "gdumper", 21, { kind: "below_dependency", of: "gmenu" }),
    block("to-2", "to", 23, { kind: "below_dependency", of: "gmenu" }),
    block("gse-6", "gse", 25, { kind: "below_dependency", of: "gmenu" }),
  ],
  legacy: ["gdumper-2", "to-2", "gse-6", "gmenu-3", "gcore-11"],
  site: { context: "directives", ordinal: 1 },
  stack_key: "main.lua#16#after",
  moved: true,
};

const change: StackChange = {
  file: "main.lua", line: 16, side: "after", anchor_text: directives.anchor_text,
  before: directives.legacy.map((id) => directives.blocks.find((b) => b.patch_id === id)!),
  after: directives.blocks,
};

const preview = (changes: StackChange[], breaks = false): PreviewResult => ({
  file: null, conflicts: [], resolved: [], new_conflicts: [],
  impact: {
    files_changed: changes.length > 0 ? ["main.lua"] : [], patch_changes: [], compile_errors_new: breaks ? ["main.lua"] : [],
    compile_errors_existing: [], compile_errors_fixed: [], placement_new: [], breaks_file: breaks, stack_changes: changes,
  },
});

function setProfile(over: Partial<ModProfile> = {}) {
  profiles.list = [{ id: "p1", name: "Main", description: "", enabled_count: 5, is_active: true, linked_save_profile_id: "s1", updated_at: "", is_builtin: false }];
  profiles.active = {
    id: "p1", name: "Main", created_at: "", updated_at: "", enabled_mods: ["gcore"], separators: [], mod_priorities: {},
    stacking: null, notices_seen: [], ...over,
  };
}

function setSimulation() {
  loadOrder.simulation = {
    status: "ready",
    data: { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] },
  };
}

beforeEach(() => {
  vi.clearAllMocks();
  stacking.reset();
  app.startupDone = true;
  prelaunch.open = false;
  prelaunch.notice = false;
  loadOrder.resolution = { status: "ready", data: { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" } };
  setSimulation();
  setProfile();
  vi.mocked(commands.stacksGet).mockImplementation(() => ok([directives]));
  vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([change])));
});

afterEach(() => vi.restoreAllMocks());

describe("stack words", () => {
  it("headings, labels, reasons and the older order", () => {
    expect(stackHeading(16, 'require "includes/directives"', "after", directives.blocks)).toBe('Line 16: require "includes/directives" (5 mods add code after it)');
    const same = [block("a", "gcore", 1), block("b", "gcore", 3)];
    expect(stackHeading(9, "x", "before", same)).toBe("Line 9: x (2 patches add code before it)");
    expect(blockLabel(same[0], same, modName)).toBe("GCore (a name)");
    expect(wasText(directives.legacy, directives.blocks, modName)).toBe("Was: GDumper, Tactical Overhaul, GSE, GMenu, GCore");
    expect(reasonLabel({ kind: "below_dependency", of: "gmenu" }, "to", modName)).toBe("Below GMenu: Tactical Overhaul loads after GMenu");
    expect(reasonLabel({ kind: "above_dependent", of: "to" }, "gcore", modName)).toBe("Above Tactical Overhaul: Tactical Overhaul loads after GCore");
    expect(reasonLabel({ kind: "guard_clamped" }, "to", modName)).toBe("Kept in place: next site");
    expect(reasonLabel({ kind: "load_order" }, "to", modName)).toBe("Load order");
    expect(reasonLabel({ kind: "unsatisfiable", below: "gcore", above: "to" }, "gmenu", modName)).toBe("Below GCore: no place is also above Tactical Overhaul");
    expect(reasonLabel(null, "to", modName)).toBe("Older order");
    expect(reasonLabel({ kind: "author_hint", hint: "first", of: "to" }, "to", modName)).toBe("Tactical Overhaul asks to run first");
    expect(reasonLabel({ kind: "author_hint", hint: "last", of: "gcore" }, "to", modName)).toBe("Above GCore: it asks to run last");
    expect(reasonLabel({ kind: "author_hint", hint: "first", of: "gcore" }, "to", modName)).toBe("Below GCore: it asks to run first");
  });

  it("explains why a patch's code moved", () => {
    const stack: SharedStack = { ...directives, blocks: [block("gcore-11", "gcore", 17), block("to-2", "to", 19, { kind: "below_dependency", of: "gcore" })] };
    expect(stackSentences("to-2", [stack], modName)).toEqual(["Tactical Overhaul loads after GCore, so its code goes below GCore's at line 16."]);
    expect(stackSentences("gcore-11", [stack], modName)).toEqual([]);
    const guarded: SharedStack = { ...stack, blocks: [block("to-2", "to", 19, { kind: "guard_clamped" })] };
    expect(stackSentences("to-2", [guarded], modName)).toEqual(["Tactical Overhaul's code stays in the older place at line 16, so it does not cross its next match."]);
    const hinted: SharedStack = { ...stack, blocks: [block("to-2", "to", 19, { kind: "author_hint", hint: "last", of: "to" }), block("gcore-11", "gcore", 21, { kind: "author_hint", hint: "last", of: "to" })] };
    expect(stackSentences("to-2", [hinted], modName)).toEqual(["Tactical Overhaul asks to run last at line 16, so its code goes at the bottom."]);
    expect(stackSentences("gcore-11", [hinted], modName)).toEqual(["Tactical Overhaul asks to run last at line 16, so GCore's code goes above it."]);
  });
});

describe("stack view", () => {
  it("lists each shared line in the order the game runs it, with reasons", async () => {
    render(StackView, { modNames: NAMES, canMutate: true });
    const article = await screen.findByRole("article", { name: 'Line 16: require "includes/directives" (5 mods add code after it)' });
    expect(commands.stacksGet).toHaveBeenCalledWith(null);
    const rows = within(within(article).getByRole("list", { name: "Code after line 16" })).getAllByRole("listitem");
    expect(rows.map((r) => r.querySelector(".name")?.textContent)).toEqual(["gcore-11 name", "gmenu-3 name", "gdumper-2 name", "to-2 name", "gse-6 name"]);
    // GCore has no reason but moved from last to first: no "Older order" badge.
    expect(rows[0].textContent).not.toContain("Older order");
    expect(rows[3].textContent).toContain("Below GMenu: Tactical Overhaul loads after GMenu");
    expect(rows[0].textContent).toContain("lines 17-18");
    expect(article.textContent).toContain("Was: GDumper, Tactical Overhaul, GSE, GMenu, GCore");
    expect(screen.getByRole("region", { name: "Shared lines in main.lua" })).toBeTruthy();
  });

  it("says Older order only for a block that kept its older place", async () => {
    const mixed: SharedStack = {
      ...directives,
      blocks: [block("gmenu-3", "gmenu", 17), block("gcore-11", "gcore", 19), block("to-2", "to", 21, { kind: "below_dependency", of: "gcore" })],
      legacy: ["gmenu-3", "to-2", "gcore-11"],
    };
    vi.mocked(commands.stacksGet).mockImplementation(() => ok([mixed]));
    render(StackView, { modNames: NAMES, canMutate: true });
    const article = await screen.findByRole("article");
    const rows = within(article).getAllByRole("listitem");
    expect(rows[0].textContent).toContain("Older order");
    expect(rows[1].textContent).not.toContain("Older order");
    expect(rows[2].textContent).toContain("Below GCore");
  });

  it("shows no badges and no Was line in the older order", async () => {
    const legacy: SharedStack = { ...directives, mode: "legacy", blocks: change.before, moved: false };
    vi.mocked(commands.stacksGet).mockImplementation(() => ok([legacy]));
    render(StackView, { modNames: NAMES, canMutate: true });
    const article = await screen.findByRole("article");
    expect(article.textContent).not.toContain("Older order");
    expect(article.textContent).not.toContain("Was:");
  });

  it("says when there are no shared lines", async () => {
    vi.mocked(commands.stacksGet).mockImplementation(() => ok([]));
    render(StackView, { modNames: NAMES, canMutate: true });
    expect(await screen.findByText("No shared lines")).toBeTruthy();
  });
});

describe("stack moves", () => {
  const ruleOf = (patch_id: string, place: { below?: string; above?: string }) => ({
    change: {
      kind: "stack_rule", patch_id, site: directives.site, side: "after",
      below_patch_id: place.below ?? null, above_patch_id: place.above ?? null,
    },
    label: "",
    source: "order_view",
  });

  /** A menu item of the open row menu, by its label (the menu stays hidden in jsdom). */
  async function menuItem(label: string): Promise<HTMLElement> {
    await screen.findByRole("menu", { hidden: true });
    return waitFor(() => {
      const item = Array.from(document.querySelectorAll<HTMLElement>('[role^="menuitem"]')).find(
        (el) => el.querySelector(".qm-menu-label")?.textContent === label,
      );
      expect(item).toBeTruthy();
      return item as HTMLElement;
    });
  }

  async function rowsOf() {
    const article = await screen.findByRole("article", { name: /Line 16/ });
    return within(within(article).getByRole("list", { name: "Code after line 16" })).getAllByRole("listitem");
  }

  beforeEach(() => {
    vi.mocked(commands.fixCreate).mockImplementation(() => ok({} as never));
    vi.mocked(commands.fixesList).mockImplementation(() => ok({} as never));
  });

  it("moveToStackRule: below the block now there when moving down, above it when moving up", () => {
    expect(moveToStackRule(directives, 2, 3)).toEqual(ruleOf("gdumper-2", { below: "to-2" }));
    expect(moveToStackRule(directives, 2, 4)).toEqual(ruleOf("gdumper-2", { below: "gse-6" }));
    expect(moveToStackRule(directives, 2, 0)).toEqual(ruleOf("gdumper-2", { above: "gcore-11" }));
    expect(moveToStackRule(directives, 2, 2)).toBeNull();
    expect(moveToStackRule(directives, 2, 5)).toBeNull();
    // A locked block, or a line that is another patch's code, never moves.
    const locked = { ...directives, blocks: directives.blocks.map((b, i) => (i === 2 ? { ...b, locked_reason: "It stays here" } : b)) };
    expect(moveToStackRule(locked, 2, 3)).toBeNull();
    expect(moveToStackRule({ ...directives, site: { context: "", ordinal: null } }, 2, 3)).toBeNull();
  });

  it("moveChoices: below each other block, the one above it disabled, and to the top", () => {
    const c = moveChoices(directives, 2, modName);
    expect(c.map((x) => [x.label, x.disabled])).toEqual([
      ["Move above GCore's block", false],
      ["Move below GCore's block", false],
      ["Move below GMenu's block", true],
      ["Move below Tactical Overhaul's block", false],
      ["Move below GSE's block", false],
    ]);
    expect(c[3].draft).toEqual(ruleOf("gdumper-2", { below: "to-2" }));
    // Below a block above it: a rule only bounds the place, so it names the block under GCore.
    expect(c[1].draft).toEqual(ruleOf("gdumper-2", { above: "gmenu-3" }));
    expect(moveChoices(directives, 4, modName)[3].draft).toEqual(ruleOf("gse-6", { above: "to-2" }));
    // The top block has no "above" choice.
    expect(moveChoices(directives, 0, modName).map((x) => x.label)).not.toContain("Move above GCore's block");
  });

  it("names user, compat and author moves", () => {
    expect(reasonLabel({ kind: "user_rule", fix_id: "fx_1" }, "gdumper", modName)).toBe("Moved by you");
    expect(reasonLabel({ kind: "compat_rule", mod_id: "gse" }, "gdumper", modName)).toBe("Moved by GSE");
    expect(reasonLabel({ kind: "author_hint", hint: "last", of: "gdumper" }, "gdumper", modName)).toBe("GDumper asks to run last");
    const moved: SharedStack = { ...directives, blocks: [block("gcore-11", "gcore", 17), block("to-2", "to", 19, { kind: "user_rule", fix_id: "fx_1" })] };
    expect(stackSentences("to-2", [moved], modName)).toEqual(["You moved Tactical Overhaul's code at line 16."]);
    const compat: SharedStack = { ...directives, blocks: [block("gcore-11", "gcore", 17), block("to-2", "to", 19, { kind: "compat_rule", mod_id: "gse" })] };
    expect(stackSentences("to-2", [compat], modName)).toEqual(["GSE moves Tactical Overhaul's code at line 16."]);
  });

  it("Alt+Down previews a StackRule and Move it creates one fix", async () => {
    const user = userEvent.setup();
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: true });
    const rows = await rowsOf();
    expect(rows[2].querySelector(".handle")).toBeTruthy();
    rows[2].focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Move GDumper's block?" });
    expect(dialog.textContent).toContain("GDumper's code goes below Tactical Overhaul's after line 16 of main.lua, in every stacking mode.");
    expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: [ruleOf("gdumper-2", { below: "to-2" })], focus_file: "main.lua" });
    const changes = await within(dialog).findByRole("list", { name: "Shared lines that change" });
    expect(within(changes).getByRole("list", { name: "After the change" })).toBeTruthy();
    expect(commands.fixCreate).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Move it" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledWith(ruleOf("gdumper-2", { below: "to-2" })));
    expect(commands.fixCreate).toHaveBeenCalledTimes(1);
    await waitFor(() => expect(commands.fixesList).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("Alt+Up on the top block does nothing", async () => {
    const user = userEvent.setup();
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: true });
    const rows = await rowsOf();
    rows[0].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(commands.simulationPreview).not.toHaveBeenCalled();
  });

  it("the row action moves a block below another through the same preview", async () => {
    const user = userEvent.setup();
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: true });
    const rows = await rowsOf();
    within(rows[0]).getByRole("button", { name: "Move..." }).focus();
    await user.keyboard("{Enter}");
    await user.click(await menuItem("Move below GSE's block"));
    const dialog = await screen.findByRole("dialog", { name: "Move GCore's block?" });
    expect(commands.simulationPreview).toHaveBeenCalledWith({ add_fixes: [ruleOf("gcore-11", { below: "gse-6" })], focus_file: "main.lua" });
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Move it" })).toHaveProperty("disabled", false));
    await user.click(within(dialog).getByRole("button", { name: "Move it" }));
    await waitFor(() => expect(commands.fixCreate).toHaveBeenCalledWith(ruleOf("gcore-11", { below: "gse-6" })));
  });

  it("a move that would break a file cannot be applied", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([change], true)));
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: true });
    const rows = await rowsOf();
    rows[1].focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    const dialog = await screen.findByRole("dialog", { name: "Move GMenu's block?" });
    await within(dialog).findByText("This change would stop a game file from compiling.");
    expect(within(dialog).getByRole("button", { name: "Move it" })).toHaveProperty("disabled", true);
    await user.click(within(dialog).getByRole("button", { name: "Cancel" }));
    expect(commands.fixCreate).not.toHaveBeenCalled();
  });

  it("a locked block has no grip and no Move..., and says why; it cannot be moved by keyboard", async () => {
    const user = userEvent.setup();
    const locked: SharedStack = {
      ...directives,
      blocks: directives.blocks.map((b, i) => (i === 3 ? { ...b, locked_reason: "It stays here so its code keeps its order in this function" } : b)),
    };
    vi.mocked(commands.stacksGet).mockImplementation(() => ok([locked]));
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: true });
    const rows = await rowsOf();
    expect(rows[3].querySelector(".handle")).toBeNull();
    expect(within(rows[3]).queryByRole("button", { name: "Move..." })).toBeNull();
    expect(rows[3].textContent).toContain("It stays here so its code keeps its order in this function");
    rows[3].focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("nothing moves while the profile cannot change", async () => {
    const user = userEvent.setup();
    renderWithTooltips(StackView, { modNames: NAMES, canMutate: false });
    const rows = await rowsOf();
    expect(within(rows[2]).getByRole("button", { name: "Move..." })).toHaveProperty("disabled", true);
    rows[2].focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("mode dialog", () => {
  it("previews the change and applies it", async () => {
    const user = userEvent.setup();
    renderWithTooltips(StackModeDialog, { open: true, mode: "legacy", modNames: NAMES, canMutate: true });
    const dialog = await screen.findByRole("dialog", { name: "Use the older order?" });
    expect(commands.simulationPreview).toHaveBeenCalledWith({ stacking: "legacy" });
    const list = await within(dialog).findByRole("list", { name: "Shared lines that change" });
    expect(list.textContent).toContain('Line 16: require "includes/directives" (5 mods add code after it)');
    expect(within(list).getByRole("list", { name: "Now" }).textContent).toBe("GDumperTactical OverhaulGSEGMenuGCore");
    await user.click(within(dialog).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(commands.stackingSet).toHaveBeenCalledWith("legacy"));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(profiles.active?.notices_seen).toContain("stacking_v1");
  });

  it("does not offer Apply when a file would break", async () => {
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([change], true)));
    renderWithTooltips(StackModeDialog, { open: true, mode: "load_order", modNames: NAMES, canMutate: true });
    const dialog = await screen.findByRole("dialog", { name: "Use load order?" });
    await within(dialog).findByText("This change would stop a game file from compiling.");
    expect(within(dialog).getByRole("button", { name: "Apply" })).toHaveProperty("disabled", true);
  });

  it("says when nothing changes", async () => {
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([])));
    renderWithTooltips(StackModeDialog, { open: true, mode: "dependencies", modNames: NAMES, canMutate: true });
    expect(await screen.findByText("No shared line changes order in this profile.")).toBeTruthy();
  });
});

describe("stacking notice", () => {
  it("counts the places dependency order changes and sets the choice", async () => {
    const user = userEvent.setup();
    await stacking.ensure();
    expect(commands.simulationPreview).toHaveBeenCalledWith({ stacking: "dependencies" });
    expect(stacking.showNotice).toBe(true);
    render(StackingNotice, { modNames: NAMES, canMutate: true });
    const note = screen.getByRole("note");
    expect(note.textContent).toContain("QuarterMaster can put code from mods that depend on other mods below theirs at shared lines. This changes 1 place in this profile.");
    await user.click(within(note).getByRole("button", { name: "Review" }));
    expect(within(note).getByRole("list", { name: "Shared lines that change" })).toBeTruthy();
    await user.click(within(note).getByRole("button", { name: "Keep the older order" }));
    expect(commands.stackingSet).toHaveBeenCalledWith("legacy");
    await waitFor(() => expect(stacking.showNotice).toBe(false));
  });

  it("never answers for the profile before a switch, even while the new simulation runs", async () => {
    // p1 has nothing to change: a launch would skip the notice.
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([])));
    await stacking.ensure();
    expect(stacking.noticeBeforeLaunch).toBe(false);
    // Switched to p2, also unseen; its simulation has not landed yet.
    profiles.list = [{ ...profiles.list[0], id: "p2", name: "Other" }];
    profiles.active = { ...profiles.active!, id: "p2", name: "Other" };
    expect(stacking.changes).toBeNull();
    loadOrder.simulation = { status: "loading" };
    await stacking.ensure();
    expect(stacking.changes).toBeNull();
    expect(stacking.noticeBeforeLaunch).toBe(true);
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([change])));
    setSimulation();
    await stacking.ensure();
    expect(stacking.count).toBe(1);
  });

  it("is hidden once seen, when nothing changes, and on the Vanilla profile", async () => {
    setProfile({ stacking: "dependencies", notices_seen: ["stacking_v1"] });
    await stacking.ensure();
    expect(commands.simulationPreview).not.toHaveBeenCalled();
    expect(stacking.showNotice).toBe(false);
    expect(stacking.noticeBeforeLaunch).toBe(false);

    setProfile();
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([])));
    await stacking.ensure();
    expect(stacking.showNotice).toBe(false);
    expect(stacking.noticeBeforeLaunch).toBe(false);

    stacking.reset();
    setProfile();
    profiles.list = profiles.list.map((p) => ({ ...p, is_builtin: true }));
    expect(stacking.unseen).toBe(false);
  });
});

describe("stacking notice before launch", () => {
  beforeEach(() => vi.spyOn(game, "launch").mockResolvedValue(undefined));

  it("shows once before the first launch; the choice then allows Launch", async () => {
    const user = userEvent.setup();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("This changes 1 place in this profile.");
    await user.click(within(dialog).getByRole("button", { name: "Use dependency order" }));
    expect(commands.stackingSet).toHaveBeenCalledWith("dependencies");
    await waitFor(() => expect(dialog.textContent).toContain("Code at shared lines: dependencies first."));
    await user.click(within(dialog).getByRole("button", { name: "Launch" }));
    await waitFor(() => expect(game.launch).toHaveBeenCalledWith("p1"));
    expect(commands.noticeDismiss).not.toHaveBeenCalled();

    // Seen now: the next launch goes straight through.
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await prelaunch.request();
    expect(game.launch).toHaveBeenCalledTimes(2);
    expect(prelaunch.open).toBe(false);
  });

  it("launching without a choice keeps the older order and marks the notice seen", async () => {
    const user = userEvent.setup();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    await user.click(within(dialog).getByRole("button", { name: "Launch" }));
    await waitFor(() => expect(game.launch).toHaveBeenCalledWith("p1"));
    expect(commands.noticeDismiss).toHaveBeenCalledWith("stacking_v1");
    expect(commands.stackingSet).not.toHaveBeenCalled();
  });

  it("joins the blocking dialog when something else blocks too", async () => {
    const user = userEvent.setup();
    loadOrder.resolution = {
      status: "ready",
      data: { ordered_mods: [], diagnostics: [{ severity: "error", mod_id: "m", kind: "k", message: "Missing GCore", related_mod_id: null }], has_cycles: false, cycle_paths: [], rule_hierarchy: "" },
    };
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(dialog.textContent).toContain("Missing GCore");
    expect(dialog.textContent).toContain("Code at shared lines");
    expect(within(dialog).getByRole("button", { name: "Launch anyway" })).toBeTruthy();
  });

  it("checks again once the simulation is ready when the notice opened first", async () => {
    loadOrder.simulation = { status: "loading" };
    renderWithTooltips(GateHarness);
    // The Launch button waits for the simulation; the gate itself still opens the notice.
    expect(screen.getByTestId("launch-button")).toHaveProperty("disabled", true);
    await prelaunch.request();
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    expect(dialog.textContent).toContain("Checking which places this changes...");
    expect(within(dialog).getByRole("button", { name: "Review" })).toHaveProperty("disabled", true);
    expect(within(dialog).getByRole("button", { name: "Launch" })).toHaveProperty("disabled", true);
    setSimulation();
    await waitFor(() => expect(dialog.textContent).toContain("This changes 1 place in this profile."));
    expect(within(dialog).getByRole("button", { name: "Review" })).toHaveProperty("disabled", false);
    expect(within(dialog).getByRole("button", { name: "Launch" })).toHaveProperty("disabled", false);
  });

  it("says the check failed when the simulation failed", async () => {
    loadOrder.simulation = { status: "error", message: "boom" };
    renderWithTooltips(GateHarness);
    await prelaunch.request();
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    expect(dialog.textContent).toContain("QuarterMaster could not check which places this changes.");
    expect(within(dialog).getByRole("button", { name: "Launch" })).toHaveProperty("disabled", true);
  });

  it("after the choice, Launch waits for the new simulation and then shows what blocks it", async () => {
    const user = userEvent.setup();
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Before you launch" });
    // The write clears the simulation, as the service does.
    vi.mocked(commands.stackingSet).mockImplementationOnce(() => {
      loadOrder.simulation = { status: "loading" };
      return ok(null);
    });
    await user.click(within(dialog).getByRole("button", { name: "Use dependency order" }));
    await waitFor(() => expect(dialog.textContent).toContain("Code at shared lines: dependencies first."));
    const launch = within(dialog).getByRole("button", { name: "Launch" });
    expect(launch).toHaveProperty("disabled", true);
    await user.click(launch);
    expect(game.launch).not.toHaveBeenCalled();
    // Dependency order stops a file from compiling: the dialog now blocks a plain launch.
    loadOrder.simulation = {
      status: "ready",
      data: {
        total_patches: 1, applied_patches: 1, broken_anchors: 0, files: [], file_stats: [], compile_check: { ran: true, files_checked: 1, note: null },
        plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [],
        conflicts: [{
          id: "compile:main.lua:gcore:halt", severity: "error", kind: "compile_error", target_file: "main.lua", mod_a_id: "gcore", mod_b_id: null,
          patch_a_id: "gcore:halt", patch_b_id: null, description: "'main.lua' does not compile after patch 'Halt'.", suggestions: [],
        }],
      },
    };
    await waitFor(() => expect(within(dialog).getByRole("button", { name: "Launch anyway" })).toHaveProperty("disabled", false));
    expect(within(dialog).queryByRole("button", { name: "Launch" })).toBeNull();
    expect(dialog.textContent).toContain("does not compile");
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("does not stop a launch when dependency order changes nothing", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.simulationPreview).mockImplementation(() => ok(preview([])));
    renderWithTooltips(GateHarness);
    await user.click(screen.getByTestId("launch-button"));
    await waitFor(() => expect(game.launch).toHaveBeenCalledWith("p1"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});
