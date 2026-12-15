import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { FileStat, PatchDetail, PatchExecutionRecord } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    patchDetail: vi.fn(),
    patchSetEnabledMany: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { dependentsToDisable, requirementsToEnable } from "../../src/lib/patches/cascade";
import { tokenizeLua } from "../../src/lib/patches/lua";
import FileList from "../../src/screens/mods/patches/FileList.svelte";
import PatchStrip from "../../src/screens/mods/patches/PatchStrip.svelte";
import PatchInspector from "../../src/screens/mods/patches/PatchInspector.svelte";
import LuaCode from "../../src/screens/mods/patches/LuaCode.svelte";
import { renderWithTooltips } from "./harness/render";

function detail(id: string, over: Partial<PatchDetail> = {}): PatchDetail {
  return {
    patch_id: id,
    name: id[0].toUpperCase() + id.slice(1),
    mod_id: "tactical-hud",
    source_file: "TacticalHUD/qm.toml",
    priority: 40,
    definition: {
      pattern: {
        pattern: "  drawRadar()", position: "at", target: "scripts/ui/hud.lua", payload: "  drawMinimap()",
        times: 1, id, name: id, priority: null,
      },
    },
    positions: [{ target_file: "scripts/ui/hud.lua", index: 0, count: 3 }],
    declared_before: [],
    declared_after: [],
    profile_rules: [],
    requires: [],
    required_by: [],
    disabled: false,
    replaces_patch_id: null,
    ...over,
  };
}

/** minimap <- compass <- radar-ring: two levels of dependents. */
const world: Record<string, PatchDetail> = {
  minimap: detail("minimap", { required_by: ["compass"] }),
  compass: detail("compass", { requires: ["minimap"], required_by: ["ring"] }),
  ring: detail("ring", { requires: ["compass"] }),
};

function useWorld(w: Record<string, PatchDetail>) {
  vi.mocked(commands.patchDetail).mockImplementation((id: string) =>
    w[id] ? ok(w[id]) : Promise.resolve({ status: "error" as const, error: { kind: "not_found", message: "no", details: null } }),
  );
}

beforeEach(() => {
  vi.clearAllMocks();
  useWorld(world);
});

describe("file list", () => {
  it("file_list_counts_and_badges", () => {
    const stats: FileStat[] = [
      { target_file: "scripts/ui/hud.lua", original_lines: 10, patched_lines: 13, patches: 3, mods: ["tactical-hud", "ai-tweaks"], broken: 0, conflicts: 1 },
      { target_file: "scripts/ai.lua", original_lines: 3, patched_lines: 3, patches: 1, mods: ["ai-tweaks"], broken: 1, conflicts: 0 },
    ];
    render(FileList, { stats, selected: "scripts/ui/hud.lua", modNames: { "ai-tweaks": "AI Tweaks", "tactical-hud": "Tactical HUD" }, onselect: () => {} });
    const hud = screen.getByRole("button", { name: /scripts\/ui\/hud\.lua/ });
    expect(hud.getAttribute("aria-current")).toBe("true");
    expect(hud.textContent).toContain("10 → 13 lines");
    expect(hud.textContent).toContain("3 patches");
    expect(hud.textContent).toContain("2 mods");
    expect(hud.textContent).toContain("1 conflict");
    const ai = screen.getByRole("button", { name: /scripts\/ai\.lua/ });
    expect(ai.textContent).toContain("1 broken");
    expect(ai.textContent).toContain("1 patch");
  });

  it("filters by mod", async () => {
    const user = userEvent.setup();
    const stats: FileStat[] = [
      { target_file: "a.lua", original_lines: 1, patched_lines: 2, patches: 1, mods: ["m1"], broken: 0, conflicts: 0 },
      { target_file: "b.lua", original_lines: 1, patched_lines: 2, patches: 1, mods: ["m2"], broken: 0, conflicts: 0 },
    ];
    render(FileList, { stats, selected: null, modNames: {}, onselect: () => {}, modFilter: "m2" });
    expect(screen.queryByRole("button", { name: /a\.lua/ })).toBeNull();
    expect(screen.getByRole("button", { name: /b\.lua/ })).toBeTruthy();
    void user;
  });
});

describe("patch strip", () => {
  const rec = (id: string, mod: string, status: PatchExecutionRecord["status"]): PatchExecutionRecord => ({
    patch_id: id, patch_name: id, mod_id: mod, source_file: "", target_file: "hud.lua", patch_type: "pattern",
    priority: 50, matched_count: 1, expected_count: 1, on_failure: "warn", status, warnings: [], regions: [],
  });

  it("strip_order_matches_application_order", async () => {
    const user = userEvent.setup();
    const onselect = vi.fn();
    const records = [rec("minimap", "tactical-hud", "applied"), rec("overlay", "ai-tweaks", "zero_matches"), rec("compass", "tactical-hud", "skipped_disabled")];
    render(PatchStrip, { records, selected: "overlay", modNames: { "tactical-hud": "Tactical HUD" }, onselect });
    const buttons = within(screen.getByRole("list", { name: "Patches in application order" })).getAllByRole("button");
    expect(buttons.map((b) => b.textContent?.replace(/\s+/g, " ").trim())).toEqual([
      "1 minimap Tactical HUD Applied",
      "2 overlay ai-tweaks Broken",
      "3 compass Tactical HUD Disabled",
    ]);
    expect(buttons[1].getAttribute("aria-pressed")).toBe("true");
    await user.click(buttons[2]);
    expect(onselect).toHaveBeenCalledWith("compass");
  });

  it("a patch on a file a module replaces does not run in the game", () => {
    const shadow = "shadowed_by_module:gcore: 'includes/ser' from 'gcore' replaces this file, so this patch does not run in the game";
    const records = [{ ...rec("ser-fix", "ai-tweaks", "applied"), warnings: [shadow] }, { ...rec("ser-off", "ai-tweaks", "skipped_disabled"), warnings: [shadow] }];
    render(PatchStrip, { records, selected: null, modNames: {}, onselect: vi.fn() });
    const buttons = within(screen.getByRole("list", { name: "Patches in application order" })).getAllByRole("button");
    expect(buttons.map((b) => b.textContent?.replace(/\s+/g, " ").trim())).toEqual([
      "1 ser-fix ai-tweaks Does not run in the game",
      "2 ser-off ai-tweaks Disabled",
    ]);
  });
});

describe("inspector", () => {
  it("inspector_lists_required_by", async () => {
    const user = userEvent.setup();
    const onselect = vi.fn();
    renderWithTooltips(PatchInspector, { detail: world.compass, modNames: { "tactical-hud": "Tactical HUD" }, canMutate: true, onselect });
    const requires = screen.getByRole("list", { name: "Requires" });
    const requiredBy = screen.getByRole("list", { name: "Required by" });
    await user.click(within(requiredBy).getByRole("button", { name: "ring" }));
    expect(onselect).toHaveBeenCalledWith("ring");
    expect(within(requires).getByRole("button", { name: "minimap" })).toBeTruthy();
    expect(screen.getByText("1 of 3 in scripts/ui/hud.lua")).toBeTruthy();
  });

  it("shows an info note as a note, with nothing to resolve", async () => {
    const { loadOrder } = await import("../../src/lib/stores/loadorder.svelte");
    const base = { mod_a_id: "tactical-hud", mod_b_id: null, patch_a_id: "ring", patch_b_id: null, target_file: "scripts/ui/hud.lua", suggestions: [] };
    const conflicts = [
      { ...base, id: "multi", severity: "info", kind: "multi_match", description: "Ring matches 3 places." },
      { ...base, id: "abort", severity: "error", kind: "patch_aborts_file", description: "Ring stops the file." },
    ];
    loadOrder.simulation = { status: "ready", data: { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts, files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };
    renderWithTooltips(PatchInspector, { detail: world.ring, modNames: {}, canMutate: true, onselect: () => {} });
    const notes = screen.getByRole("list", { name: "Notes on this patch" });
    expect(notes.textContent).toContain("Ring matches 3 places.");
    expect(within(notes).queryByRole("button")).toBeNull();
    expect(screen.getAllByRole("button", { name: "Resolve..." })).toHaveLength(1);
    loadOrder.simulation = { status: "loading" };
  });

  it("disable_with_dependents_asks", async () => {
    const user = userEvent.setup();
    renderWithTooltips(PatchInspector, { detail: world.minimap, modNames: {}, canMutate: true, onselect: () => {} });
    await user.click(screen.getByRole("button", { name: "Disable for this profile" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain('Disabling "Minimap" also stops 2 patches that need it:');
    expect(within(dialog).getAllByRole("listitem").map((li) => li.textContent?.trim())).toEqual(["Compass", "Ring"]);
    expect(commands.patchSetEnabledMany).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Disable all 3" }));
    await waitFor(() => expect(commands.patchSetEnabledMany).toHaveBeenCalledWith(["minimap", "compass", "ring"], false));
  });

  it("disables at once when nothing depends on the patch", async () => {
    const user = userEvent.setup();
    renderWithTooltips(PatchInspector, { detail: world.ring, modNames: {}, canMutate: true, onselect: () => {} });
    await user.click(screen.getByRole("button", { name: "Disable for this profile" }));
    await waitFor(() => expect(commands.patchSetEnabledMany).toHaveBeenCalledWith(["ring"], false));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("enable_offers_required_patches", async () => {
    const user = userEvent.setup();
    const off = {
      minimap: { ...world.minimap, disabled: true },
      compass: { ...world.compass, disabled: true },
      ring: world.ring,
    };
    useWorld(off);
    renderWithTooltips(PatchInspector, { detail: off.compass, modNames: {}, canMutate: true, onselect: () => {} });
    await user.click(screen.getByRole("button", { name: "Enable" }));
    const dialog = await screen.findByRole("dialog");
    expect(dialog.textContent).toContain('"Compass" needs 1 patch that is disabled:');
    await user.click(within(dialog).getByRole("button", { name: "Enable 1 required patch too" }));
    await waitFor(() => expect(commands.patchSetEnabledMany).toHaveBeenCalledWith(["compass", "minimap"], true));
  });

  it("enable only, when chosen, leaves requirements off", async () => {
    const user = userEvent.setup();
    const off = { ...world, minimap: { ...world.minimap, disabled: true }, compass: { ...world.compass, disabled: true } };
    useWorld(off);
    renderWithTooltips(PatchInspector, { detail: off.compass, modNames: {}, canMutate: true, onselect: () => {} });
    await user.click(screen.getByRole("button", { name: "Enable" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: "Enable only this patch" }));
    await waitFor(() => expect(commands.patchSetEnabledMany).toHaveBeenCalledWith(["compass"], true));
  });
});

describe("cascade", () => {
  const fetch = async (id: string) => world[id];
  it("collects dependents and requirements through every level", async () => {
    expect((await dependentsToDisable("minimap", fetch)).map((d) => d.patch_id)).toEqual(["compass", "ring"]);
    const off = { ...world, minimap: { ...world.minimap, disabled: true }, compass: { ...world.compass, disabled: true } };
    const req = await requirementsToEnable("ring", async (id) => off[id as keyof typeof off]);
    expect(req.map((d) => d.patch_id)).toEqual(["compass", "minimap"]);
  });
});

describe("lua highlighting", () => {
  it("lua_highlight_is_text_only", () => {
    const code = 'local s = "<img src=x onerror=alert(1)>" -- note <b>\nif x then return 1 end';
    const kinds = tokenizeLua(code).filter((t) => t.kind !== "plain").map((t) => `${t.kind}:${t.text}`);
    expect(kinds).toEqual([
      "keyword:local", 'string:"<img src=x onerror=alert(1)>"', "comment:-- note <b>",
      "keyword:if", "keyword:then", "keyword:return", "number:1", "keyword:end",
    ]);
    const { container } = render(LuaCode, { code, label: "Payload" });
    expect(container.querySelector("img, b")).toBeNull();
    expect(container.textContent).toBe(code);
    expect(container.querySelector(".tok-string")?.textContent).toBe('"<img src=x onerror=alert(1)>"');
  });
});

describe("patches tab empty states", () => {
  const summary = (builtin: boolean) => ({
    id: builtin ? "vanilla" : "default", name: builtin ? "Vanilla" : "Default", description: "", enabled_count: 0,
    is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: builtin,
  });

  it("the Vanilla profile has no patches", async () => {
    const { profiles } = await import("../../src/lib/stores/profiles.svelte");
    const { default: PatchesTab } = await import("../../src/screens/mods/patches/PatchesTab.svelte");
    profiles.list = [summary(true) as never];
    render(PatchesTab);
    expect(screen.getByText(/The Vanilla profile runs the game without mods, so nothing is patched\./)).toBeTruthy();
  });

  it("lists the conflicts no file shows", async () => {
    localStorage.clear();
    const { profiles } = await import("../../src/lib/stores/profiles.svelte");
    const { loadOrder } = await import("../../src/lib/stores/loadorder.svelte");
    const { diagnosticConflicts } = await import("../../src/lib/mock/fixtures");
    const { default: PatchesTab } = await import("../../src/screens/mods/patches/PatchesTab.svelte");
    profiles.list = [summary(false) as never];
    const conflicts = diagnosticConflicts.filter((c) => ["shadowed_file", "var_collision", "multi_match"].includes(c.kind));
    loadOrder.simulation = { status: "ready", data: { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts, files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };
    render(PatchesTab);
    // One line until opened, so the notes never push the file out of view.
    const notes = screen.getByTestId("patch-notes");
    expect(notes.textContent).toContain("2 conflicts outside the files");
    expect(screen.queryByTestId("unlisted-conflicts")).toBeNull();
    await fireEvent.click(within(notes).getByRole("button", { name: "Show" }));
    const list = screen.getByTestId("unlisted-conflicts");
    expect(list.textContent).toContain("2 conflicts are not tied to a line in a file:");
    expect(within(list).getAllByRole("listitem").map((li) => li.querySelector(".text")?.textContent?.trim())).toEqual([
      "gcore replaces includes/ser.lua with a module of its own, so the game never runs includes/ser.lua or the patches on it.",
      "ai-tweaks and gcore set the same variable to different values. The game uses gcore's value in every patch.",
    ]);
    // The game's file can be read, and each conflict can be dismissed in this profile.
    expect(within(list).getByRole("button", { name: "View includes/ser.lua" })).toBeTruthy();
    expect(within(list).getAllByRole("button", { name: "Dismiss" })).toHaveLength(2);
    expect(screen.queryByTestId("dismissed-conflicts")).toBeNull();
  });

  it("a dismissed conflict is listed apart and not counted", async () => {
    localStorage.clear();
    const { profiles } = await import("../../src/lib/stores/profiles.svelte");
    const { loadOrder } = await import("../../src/lib/stores/loadorder.svelte");
    const { diagnosticConflicts } = await import("../../src/lib/mock/fixtures");
    const { default: PatchesTab } = await import("../../src/screens/mods/patches/PatchesTab.svelte");
    profiles.list = [summary(false) as never];
    const conflicts = diagnosticConflicts.filter((c) => ["shadowed_file", "var_collision"].includes(c.kind));
    loadOrder.simulation = { status: "ready", data: { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts, dismissed_conflicts: [conflicts[0].id], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] } };
    render(PatchesTab);
    const notes = screen.getByTestId("patch-notes");
    expect(notes.textContent).toContain("1 conflict outside the files, 1 dismissed conflict");
    await fireEvent.click(within(notes).getByRole("button", { name: "Show" }));
    expect(within(screen.getByTestId("unlisted-conflicts")).getAllByRole("listitem")).toHaveLength(1);
    const gone = screen.getByTestId("dismissed-conflicts");
    expect(within(gone).queryByRole("listitem")).toBeNull();
    await fireEvent.click(within(gone).getByRole("button", { name: "Show" }));
    expect(within(gone).getAllByRole("listitem")).toHaveLength(1);
    expect(within(gone).getByRole("button", { name: "Show again" })).toBeTruthy();
  });

  it("an adjusted copy waiting for its mod says so", async () => {
    localStorage.clear();
    const { profiles } = await import("../../src/lib/stores/profiles.svelte");
    const { loadOrder } = await import("../../src/lib/stores/loadorder.svelte");
    const { default: PatchesTab } = await import("../../src/screens/mods/patches/PatchesTab.svelte");
    profiles.list = [summary(false) as never];
    loadOrder.simulation = { status: "ready", data: { total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [{ fix_id: "fx_1", key: "glue:g", detail: "Waiting for core: the adjusted copy 'Copy' is skipped while core is off", status: { state: "waiting" as const, mods: ["core"] } }] } };
    render(PatchesTab);
    const notes = screen.getByTestId("patch-notes");
    expect(notes.textContent).toContain("1 adjusted copy waiting");
    await fireEvent.click(within(notes).getByRole("button", { name: "Show" }));
    expect(screen.getByTestId("waiting-note").textContent).toBe("Waiting for core: the adjusted copy 'Copy' is skipped while core is off.");
  });
});
