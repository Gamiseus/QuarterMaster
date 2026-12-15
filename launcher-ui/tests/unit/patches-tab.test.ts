import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { FileStat, ProfileSummary, SimulationOverview } from "../../src/lib/bindings";
import { fix, view } from "./fix-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    fixesList: vi.fn(),
    fixSetPaused: vi.fn(() => ok(null)),
    modPatchesGet: vi.fn(() => new Promise(() => {})),
    fileDiffGet: vi.fn(() => new Promise(() => {})),
    patchDetail: vi.fn(() => new Promise(() => {})),
    simulationPreview: vi.fn(() => new Promise(() => {})),
    stacksGet: vi.fn(() => new Promise(() => {})),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { fixes } from "../../src/lib/stores/fixes.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import { patchView } from "../../src/lib/stores/patchview.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { stacking } from "../../src/lib/stores/stacking.svelte";
import PatchesTab from "../../src/screens/mods/patches/PatchesTab.svelte";
import { renderWithTooltips } from "./harness/render";

const summary = (id: string, active: boolean): ProfileSummary => ({
  id, name: id, description: "", enabled_count: 1, is_active: active, linked_save_profile_id: "s", updated_at: "", is_builtin: false,
});

const STAT: FileStat = { target_file: "scripts/ui/keys.lua", original_lines: 10, patched_lines: 11, patches: 1, mods: ["gmenu"], broken: 0, conflicts: 0 };

function simulation(stats: FileStat[]): SimulationOverview {
  return {
    total_patches: stats.length, applied_patches: stats.length, broken_anchors: 0, conflicts: [], files: stats.map((s) => s.target_file), file_stats: stats,
    compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [],
  };
}

beforeEach(async () => {
  vi.clearAllMocks();
  fixes.reset();
  stacking.reset();
  patchView.reset();
  patches.reset();
  loadOrder.forget();
  app.startupDone = true;
  profiles.list = [summary("p1", true), summary("p2", false)];
  profiles.active = { id: "p1", name: "p1", created_at: "", updated_at: "", enabled_mods: ["gmenu"], separators: [], mod_priorities: {}, stacking: "dependencies", notices_seen: ["stacking_v1"] };
  vi.mocked(commands.fixesList).mockImplementation(() => ok(view([fix()])));
  await fixes.load();
});

describe("patches tab while a write's simulation runs", () => {
  it("keeps the Fixes view, its state and focus on screen", async () => {
    loadOrder.simulation = { status: "ready", data: simulation([STAT]) };
    patchView.view = "fixes";
    renderWithTooltips(PatchesTab);
    const region = await screen.findByRole("region", { name: "Fixes" });
    const pause = within(region).getByRole("switch", { name: "Pause" });
    pause.focus();
    // A profile write clears the simulation until the new one lands (the service's invalidate).
    loadOrder.simulation = { status: "loading" };
    await waitFor(() => expect(document.querySelector(".patches-wrap")?.getAttribute("aria-busy")).toBe("true"));
    expect(screen.queryByLabelText("Loading patches")).toBeNull();
    expect(screen.getByRole("region", { name: "Fixes" })).toBe(region);
    expect(document.activeElement).toBe(pause);
    expect(loadOrder.refreshing).toBe(true);
    loadOrder.simulation = { status: "ready", data: simulation([STAT]) };
    await waitFor(() => expect(document.querySelector(".patches-wrap")?.getAttribute("aria-busy")).toBe("false"));
    expect(screen.getByRole("region", { name: "Fixes" })).toBe(region);
  });

  it("does not show the previous profile's simulation after a switch", async () => {
    loadOrder.simulation = { status: "ready", data: simulation([STAT]) };
    renderWithTooltips(PatchesTab);
    expect(screen.getByRole("region", { name: "Changed files" })).toBeTruthy();
    profiles.list = [summary("p1", false), summary("p2", true)];
    loadOrder.simulation = { status: "loading" };
    expect(await screen.findByLabelText("Loading patches")).toBeTruthy();
    expect(screen.queryByRole("region", { name: "Changed files" })).toBeNull();
  });
});

describe("the Fixes view is reachable without changed files", () => {
  it("opens from the view switcher when no file is changed", async () => {
    const user = userEvent.setup();
    loadOrder.simulation = { status: "ready", data: simulation([]) };
    renderWithTooltips(PatchesTab);
    expect(screen.getByText(/None of your enabled mods change any, so there is nothing to show\./)).toBeTruthy();
    await user.click(within(screen.getByRole("group", { name: "View" })).getByRole("button", { name: "Fixes" }));
    const region = await screen.findByRole("region", { name: "Fixes" });
    expect(within(region).getByRole("article", { name: "Turn off Hotkeys" })).toBeTruthy();
    expect(screen.queryByText(/None of your enabled mods change any, so there is nothing to show\./)).toBeNull();
  });

  it("opens while the simulation is still loading (openFixes from the badge)", async () => {
    loadOrder.simulation = { status: "loading" };
    patchView.view = "fixes";
    renderWithTooltips(PatchesTab);
    const region = await screen.findByRole("region", { name: "Fixes" });
    expect(within(region).getByRole("article", { name: "Turn off Hotkeys" })).toBeTruthy();
    expect(screen.queryByLabelText("Loading patches")).toBeNull();
    patchView.view = "changes";
    expect(await screen.findByLabelText("Loading patches")).toBeTruthy();
  });

  it("shows the simulation error with the switcher, and the fixes still open", async () => {
    loadOrder.simulation = { status: "error", message: "boom" };
    renderWithTooltips(PatchesTab);
    expect(screen.getByText("Could not load the patch simulation.")).toBeTruthy();
    patchView.view = "fixes";
    expect(await screen.findByRole("region", { name: "Fixes" })).toBeTruthy();
  });
});

describe("order notes", () => {
  it("lists the order rules and places the simulation does not use, near the compile note", async () => {
    vi.mocked(commands.modPatchesGet).mockImplementation(() =>
      ok({ status: "ready" as const, data: [{ patch_id: "gmenu:keys", name: "Hotkeys", target_file: "scripts/ui/keys.lua", state: "applied" as const, conflicts: [] }] }),
    );
    loadOrder.simulation = {
      status: "ready",
      data: {
        ...simulation([STAT]),
        unknown_ids: ["gmenu:old"],
        invalid_rungs: [{ patch_id: "gmenu:keys", rung: 0, reason: "not_required", detail: "GMenu does not require Tactical HUD", source: "author" }],
      },
    };
    renderWithTooltips(PatchesTab);
    const bar = screen.getByTestId("patch-notes");
    expect(bar.textContent).toContain("2 order rules or places not used");
    await fireEvent.click(within(bar).getByRole("button", { name: "Show" }));
    const notes = screen.getByTestId("order-notes");
    expect(notes.textContent).toContain("2 order rules or places are not used:");
    // Each unused place names its patch, once the mod's patch list is in.
    expect(commands.modPatchesGet).toHaveBeenCalledWith("gmenu");
    await waitFor(() =>
      expect(within(notes).getAllByRole("listitem").map((li) => li.textContent)).toEqual([
        'An order rule names "gmenu:old", which matches no loaded patch.',
        "Hotkeys: place 1 is never used: GMenu does not require Tactical HUD.",
      ]),
    );
  });

  it("shows nothing when every rule and place is used", () => {
    loadOrder.simulation = { status: "ready", data: simulation([STAT]) };
    renderWithTooltips(PatchesTab);
    expect(screen.queryByTestId("patch-notes")).toBeNull();
  });
});
