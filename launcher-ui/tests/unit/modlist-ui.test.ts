import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ModProfile } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    loadOrderSet: vi.fn(() => ok(resolution)),
    modSetEnabled: vi.fn((id: string, enabled: boolean) => ok({ id, enabled })),
    // The detail panel loads these for the focused mod.
    modDetail: vi.fn(() => new Promise(() => {})),
    modPatchesGet: vi.fn(() => ok({ status: "ready", data: [] })),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { selection } from "../../src/lib/stores/selection.svelte";
import { updates } from "../../src/lib/stores/updates.svelte";
import ModsScreen from "../../src/screens/mods/ModsScreen.svelte";
import { modList } from "../../src/screens/mods/modlist-controller.svelte";
import { renderWithTooltips } from "./harness/render";

const profile: ModProfile = {
  id: "p1",
  name: "P1",
  created_at: "",
  updated_at: "",
  enabled_mods: ["alpha", "beta", "gamma"],
  mod_priorities: { alpha: 10, beta: 20, gamma: 30 },
  separators: [
    { id: "s1", title: "Core", color: "sep-1", insert_before_mod_id: "alpha" },
    { id: "s2", title: "Extras", color: "#d97706", insert_before_mod_id: "gamma" },
  ],
  locked_mods: [],
};

function rowNames(): string[] {
  return screen.getAllByRole("row").map((r) => r.getAttribute("aria-label") ?? "");
}

beforeEach(() => {
  vi.clearAllMocks();
  patches.reset();
  app.startupDone = true;
  selection.clear();
  modList.reset();
  mods.list = {
    status: "ready",
    data: [
      mod("alpha", { name: "Alpha", load_priority: 10, patch_count: 2, category: "Framework" }),
      mod("beta", { name: "Beta", load_priority: 20 }),
      mod("gamma", { name: "Gamma", load_priority: 30 }),
    ],
  };
  profiles.list = [
    { id: "p1", name: "P1", description: "", enabled_count: 3, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false },
  ];
  profiles.active = profile;
  loadOrder.resolution = { status: "ready", data: resolution };
  loadOrder.simulation = { status: "loading" };
  updates.report = { status: "loading" };
});

describe("mod list", () => {
  it("renders separators and mod rows in profile order", () => {
    renderWithTooltips(ModsScreen);
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Beta", "Separator Extras", "Gamma"]);
    const alpha = screen.getByRole("row", { name: "Alpha" });
    expect(within(alpha).getByText("Framework")).toBeTruthy();
    expect(within(alpha).getByText("2 patches")).toBeTruthy();
    // Hex colors from the real backend render as the nearest kit color.
    expect(screen.getByRole("row", { name: "Separator Extras" }).className).toMatch(/\bsep-3\b/);
  });

  it("shows a broken patch on a mod that was never opened, once the simulation is ready", async () => {
    vi.mocked(commands.modPatchesGet).mockImplementation((id: string) =>
      ok({
        status: "ready" as const,
        data:
          id === "alpha"
            ? [
                { patch_id: "a1", name: "One", target_file: "a.lua", state: "applied" as const, conflicts: [] },
                { patch_id: "a2", name: "Two", target_file: "a.lua", state: "broken" as const, conflicts: [] },
              ]
            : [],
      }),
    );
    renderWithTooltips(ModsScreen);
    expect(commands.modPatchesGet).not.toHaveBeenCalled();
    loadOrder.simulation = {
      status: "ready",
      data: { total_patches: 2, applied_patches: 1, broken_anchors: 1, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] },
    };
    const alpha = screen.getByRole("row", { name: "Alpha" });
    await waitFor(() => expect(within(alpha).getByText("1 broken")).toBeTruthy());
    expect(within(alpha).queryByText("2 patches")).toBeNull();
    // Only mods that have patches are fetched.
    expect(vi.mocked(commands.modPatchesGet).mock.calls.map((c) => c[0])).toEqual(["alpha"]);
    expect(selection.focused).toBeNull();
  });

  it("shows a disabled mod's patch count in the neutral tone", () => {
    profiles.active = { ...profile, enabled_mods: ["beta", "gamma"] };
    if (mods.list.status === "ready") {
      mods.list = { status: "ready", data: mods.list.data.map((m) => (m.id === "alpha" ? { ...m, enabled: false } : m)) };
    }
    renderWithTooltips(ModsScreen);
    const badge = within(screen.getByRole("row", { name: "Alpha" })).getByText("2 patches");
    expect(badge.className).toMatch(/\btone-neutral\b/);
    expect(within(screen.getByRole("row", { name: "Beta" })).getByText("0 patches").className).toMatch(/\btone-ok\b/);
  });

  it("unknown_state_row_shows_neutral_badge", async () => {
    // Alpha's patch states fail to load: its row makes no health claim until they do.
    vi.mocked(commands.modPatchesGet).mockImplementation(() =>
      Promise.resolve({ status: "error" as const, error: { kind: "io", message: "Could not read patches.", details: null } }) as never,
    );
    renderWithTooltips(ModsScreen);
    loadOrder.simulation = {
      status: "ready",
      data: { total_patches: 2, applied_patches: 2, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [] },
    };
    await waitFor(() => expect(commands.modPatchesGet).toHaveBeenCalledWith("alpha"));
    const badge = within(screen.getByRole("row", { name: "Alpha" })).getByText("2 patches");
    expect(badge.className).toMatch(/\btone-neutral\b/);
    expect(within(screen.getByRole("row", { name: "Beta" })).getByText("0 patches").className).toMatch(/\btone-ok\b/);
  });

  it("Alt+Down moves the focused row and calls loadOrderSet once", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Alpha" }));
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(rowNames()).toEqual(["Separator Core", "Beta", "Alpha", "Separator Extras", "Gamma"]);
    expect(vi.mocked(commands.loadOrderSet).mock.calls[0][0].mod_priorities).toEqual({ beta: 10, alpha: 20, gamma: 30 });
    expect(document.activeElement).toBe(screen.getByRole("row", { name: "Alpha" }));
  });

  it("Space toggles enable", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Beta" }));
    await user.keyboard(" ");
    await waitFor(() => expect(commands.modSetEnabled).toHaveBeenCalledWith("beta", false));
    const box = within(screen.getByRole("row", { name: "Beta" })).getByRole("checkbox");
    expect((box as HTMLInputElement).checked).toBe(false);
  });

  it("Up/Down move focus and Ctrl+Z undoes a move", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Alpha" }));
    await user.keyboard("{ArrowDown}");
    expect(document.activeElement).toBe(screen.getByRole("row", { name: "Beta" }));
    expect(selection.focused).toBe("beta");
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(rowNames()).toEqual(["Separator Core", "Beta", "Alpha", "Separator Extras", "Gamma"]);
    await user.keyboard("{Control>}z{/Control}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(2));
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Beta", "Separator Extras", "Gamma"]);
    await user.keyboard("{Control>}y{/Control}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(3));
    expect(rowNames()).toEqual(["Separator Core", "Beta", "Alpha", "Separator Extras", "Gamma"]);
  });

  it("Ctrl+click selects several rows and Alt+Down moves them as a group", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Alpha" }));
    await user.keyboard("{Control>}");
    await user.click(screen.getByRole("row", { name: "Beta" }));
    await user.keyboard("{/Control}");
    expect([...selection.selected].sort()).toEqual(["alpha", "beta"]);
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(rowNames()).toEqual(["Separator Core", "Separator Extras", "Alpha", "Beta", "Gamma"]);
  });

  it("rows hidden by the filter leave the selection and are not moved or toggled", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Alpha" }));
    await user.keyboard("{Control>}");
    await user.click(screen.getByRole("row", { name: "Beta" }));
    await user.keyboard("{/Control}");
    expect([...selection.selected].sort()).toEqual(["alpha", "beta"]);
    const filter = screen.getByLabelText("Filter mods");
    await user.type(filter, "bet");
    expect(rowNames()).toEqual(["Separator Core", "Beta", "Separator Extras"]);
    await waitFor(() => expect([...selection.selected]).toEqual(["beta"]));

    screen.getByRole("row", { name: "Beta" }).focus();
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    const update = vi.mocked(commands.loadOrderSet).mock.calls[0][0];
    expect(update.mod_priorities).toEqual({ alpha: 10, beta: 20, gamma: 30 });
    expect(update.separators.find((s) => s.id === "s2")?.insert_before_mod_id).toBe("beta");

    await user.keyboard(" ");
    await waitFor(() => expect(commands.modSetEnabled).toHaveBeenCalledTimes(1));
    expect(commands.modSetEnabled).toHaveBeenCalledWith("beta", false);

    await user.clear(filter);
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Separator Extras", "Beta", "Gamma"]);
    const alphaBox = within(screen.getByRole("row", { name: "Alpha" })).getByRole("checkbox");
    expect((alphaBox as HTMLInputElement).checked).toBe(true);
  });

  it("Add separator goes before the keyboard cursor row even when the selection is elsewhere", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Alpha" }));
    await user.keyboard("{Control>}{ArrowDown}{ArrowDown}{/Control}"); // cursor to Separator Extras, selection stays Alpha
    expect(document.activeElement).toBe(screen.getByRole("row", { name: "Separator Extras" }));
    expect(selection.focused).toBe("alpha");
    await user.click(screen.getByRole("button", { name: "Add separator" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "Late");
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Beta", "Separator Late", "Separator Extras", "Gamma"]);
  });

  it("Delete on a separator asks before removing it", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Separator Extras" }));
    await user.keyboard("{Delete}");
    const dialog = await screen.findByRole("dialog");
    expect(within(dialog).getByText(/Remove "Extras"/)).toBeTruthy();
    expect(commands.loadOrderSet).not.toHaveBeenCalled();
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Beta", "Gamma"]);
  });

  it("Add separator inserts a named separator before the focused row", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(screen.getByRole("row", { name: "Beta" }));
    await user.click(screen.getByRole("button", { name: "Add separator" }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getByLabelText("Name"), "Tools");
    await user.click(within(dialog).getByRole("radio", { name: "Steel" }));
    await user.click(within(dialog).getByRole("button", { name: "Add" }));
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    const added = vi.mocked(commands.loadOrderSet).mock.calls[0][0].separators.find((s) => s.title === "Tools");
    expect(added).toMatchObject({ color: "sep-4", insert_before_mod_id: "beta" });
    expect(rowNames()).toEqual(["Separator Core", "Alpha", "Separator Tools", "Beta", "Separator Extras", "Gamma"]);
  });

  it("lock button toggles the lock and disables mutations before startup", async () => {
    const user = userEvent.setup();
    renderWithTooltips(ModsScreen);
    await user.click(within(screen.getByRole("row", { name: "Alpha" })).getByRole("button", { name: "Lock position" }));
    await waitFor(() => expect(commands.loadOrderSet).toHaveBeenCalledTimes(1));
    expect(vi.mocked(commands.loadOrderSet).mock.calls[0][0].locked_mods).toEqual(["alpha"]);
    expect(within(screen.getByRole("row", { name: "Alpha" })).getByRole("button", { name: "Unlock position" })).toBeTruthy();

    app.startupDone = false;
    await waitFor(() => expect(screen.getByRole("button", { name: "Add separator" })).toHaveProperty("disabled", true));
    const box = within(screen.getByRole("row", { name: "Beta" })).getByRole("checkbox");
    expect(box.hasAttribute("disabled") || box.getAttribute("data-disabled") !== null).toBe(true);
  });
});
