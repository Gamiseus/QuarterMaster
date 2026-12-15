import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { render, screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import { commands, type DiagnosticSeverity, type SimulationOverview, type SolverDiagnostic } from "../../src/lib/bindings";
import HealthSummary from "../../src/components/HealthSummary.svelte";
import SaveSlotChip from "../../src/components/SaveSlotChip.svelte";
import Sidebar from "../../src/components/Sidebar.svelte";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { saves } from "../../src/lib/stores/saves.svelte";
import { modList } from "../../src/screens/mods/modlist-controller.svelte";
import GateHarness from "./harness/GateHarness.svelte";
import { mod } from "./helpers";
import { renderWithTooltips } from "./harness/render";

/** Marks the active profile as the built-in Vanilla profile (or not). */
function setVanillaActive(on: boolean): void {
  profiles.list = profiles.list.map((p) => (p.is_active ? { ...p, is_builtin: on } : p));
}

function diag(severity: DiagnosticSeverity, message: string): SolverDiagnostic {
  return { severity, mod_id: "m", kind: "k", message, related_mod_id: null };
}

function setDiagnostics(diagnostics: SolverDiagnostic[]) {
  loadOrder.resolution = {
    status: "ready",
    data: { ordered_mods: [], diagnostics, has_cycles: false, cycle_paths: [], rule_hierarchy: "" },
  };
}

const SIM_EMPTY: SimulationOverview = {
  total_patches: 0, applied_patches: 0, broken_anchors: 0, conflicts: [], files: [], file_stats: [], compile_check: { ran: true, files_checked: 0, note: null }, plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [],
};

function setSimulation(overrides: Partial<SimulationOverview>) {
  loadOrder.simulation = {
    status: "ready",
    data: { ...SIM_EMPTY, ...overrides },
  };
}

beforeEach(() => {
  app.startupDone = true;
  app.page = "mods";
  app.mode = "launcher";
  prelaunch.open = false;
  profiles.list = [
    { id: "p1", name: "Main", description: "", enabled_count: 1, is_active: true, linked_save_profile_id: "s1", updated_at: "", is_builtin: false },
  ];
  setDiagnostics([]);
  // A launch waits for the simulation (its blockers are only known from it); tests that need it
  // loading say so.
  setSimulation({});
  vi.spyOn(game, "launch").mockResolvedValue(undefined);
});

afterEach(() => {
  vi.restoreAllMocks();
  localStorage.clear();
});

describe("HealthSummary", () => {
  it("shows applied/total patches when there are no conflicts", () => {
    setSimulation({ total_patches: 5, applied_patches: 4 });
    render(HealthSummary);
    expect(screen.getByText("4/5 patches ok")).toBeTruthy();
  });

  it("shows Checking... while loading", () => {
    loadOrder.simulation = { status: "loading" };
    render(HealthSummary);
    expect(screen.getByText("Checking...")).toBeTruthy();
  });
});

describe("LaunchButton and the pre-launch gate", () => {
  it("is disabled until startup is done", () => {
    app.startupDone = false;
    renderWithTooltips(GateHarness);
    expect((screen.getByTestId("launch-button") as HTMLButtonElement).disabled).toBe(true);
  });

  it("launches directly when there are no error diagnostics, even with warnings", async () => {
    setDiagnostics([diag("warning", "Soft problem"), diag("info", "FYI")]);
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    expect(game.launch).toHaveBeenCalledWith("p1");
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(screen.queryByText("Review")).toBeNull();
  });

  it("opens the dialog instead of launching when an error diagnostic exists", async () => {
    setDiagnostics([diag("error", "Missing dependency A"), diag("warning", "Soft problem"), diag("error", "Cycle B")]);
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("Missing dependency A");
    expect(dialog.textContent).toContain("Cycle B");
    expect(dialog.textContent).not.toContain("Soft problem");
  });

  it("a patched file that does not compile opens the dialog; Launch anyway still launches", async () => {
    setSimulation({
      conflicts: [{
        id: "compile:main.lua:gcore:halt", severity: "error", kind: "compile_error", target_file: "main.lua",
        mod_a_id: "gcore", mod_b_id: null, patch_a_id: "gcore:halt", patch_b_id: null,
        description: "'main.lua' does not compile after patch 'Halt' (from 'gcore'): line 12: 'end' expected.", suggestions: [],
      }],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("does not compile");
    expect(dialog.textContent).toContain("stop with a Lua error");
    await userEvent.click(within(dialog).getByRole("button", { name: "Launch anyway" }));
    expect(game.launch).toHaveBeenCalledWith("p1");
  });

  it("a mod module that does not compile opens the dialog", async () => {
    setSimulation({
      conflicts: [{
        id: "compile-module:includes/ser:gcore:ser", severity: "error", kind: "compile_error", target_file: "includes/ser",
        mod_a_id: "gcore", mod_b_id: null, patch_a_id: "gcore:ser", patch_b_id: null,
        description: "Module 'includes/ser' from 'gcore' (ser.lua) does not compile: line 3: 'end' expected. The game would stop with a Lua error when a mod requires this module.",
        suggestions: [],
      }],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("A mod's module does not compile.");
    expect(dialog.textContent).toContain("Module 'includes/ser' from 'gcore' (ser.lua) does not compile");
  });

  it("a patch that aborts its file opens the dialog; Launch anyway still launches", async () => {
    setSimulation({
      conflicts: [{
        id: "abort:main.lua:gmenu:entry", severity: "error", kind: "patch_aborts_file", target_file: "main.lua",
        mod_a_id: "gmenu", mod_b_id: null, patch_a_id: "gmenu:entry", patch_b_id: null,
        description: "Patch 'Entry' (from 'gmenu') does not match in 'main.lua' and has on_failure = \"abort\", so the game fails to load 'main.lua' and stops with a Lua error.",
        suggestions: [],
      }],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("set to stop when it cannot find its line");
    await userEvent.click(within(dialog).getByRole("button", { name: "Launch anyway" }));
    expect(game.launch).toHaveBeenCalledWith("p1");
  });

  it("an info note does not open the dialog", async () => {
    setSimulation({
      conflicts: [{
        id: "multi-match:main.lua:gcore:x", severity: "info", kind: "multi_match", target_file: "main.lua",
        mod_a_id: "gcore", mod_b_id: null, patch_a_id: "gcore:x", patch_b_id: null, description: "Note.", suggestions: [],
      }],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    expect(game.launch).toHaveBeenCalledWith("p1");
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("Cancel closes without launching; Launch anyway launches", async () => {
    setDiagnostics([diag("error", "Missing dependency A")]);
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    await userEvent.click(await screen.findByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(game.launch).not.toHaveBeenCalled();

    await userEvent.click(screen.getByTestId("launch-button"));
    await userEvent.click(await screen.findByRole("button", { name: "Launch anyway" }));
    expect(game.launch).toHaveBeenCalledWith("p1");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("is disabled while the resolution refreshes after a write, except in vanilla mode", async () => {
    const fresh = { ordered_mods: [], diagnostics: [diag("error", "Needs GCore")], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };
    let resolveReload!: (v: unknown) => void;
    vi.spyOn(commands, "loadOrderGet").mockImplementation(() => new Promise((r) => (resolveReload = r)) as never);
    renderWithTooltips(GateHarness);
    const button = screen.getByTestId("launch-button") as HTMLButtonElement;
    expect(button.disabled).toBe(false);
    let finish!: () => void;
    const write = loadOrder.whileChanging(() => new Promise<void>((r) => (finish = r)));
    await waitFor(() => expect(button.disabled).toBe(true));
    setVanillaActive(true);
    await waitFor(() => expect(button.disabled).toBe(false));
    setVanillaActive(false);
    finish();
    await write;
    // Still refreshing: clicking cannot launch past the gate on the old (error-free) resolution.
    await waitFor(() => expect(button.disabled).toBe(true));
    await userEvent.click(button);
    expect(game.launch).not.toHaveBeenCalled();
    resolveReload({ status: "ok", data: { status: "ready", data: fresh } });
    await waitFor(() => expect(button.disabled).toBe(false));
    await userEvent.click(button);
    expect(await screen.findByRole("dialog", { name: "Fix before launching" })).toBeTruthy();
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("is disabled while the simulation runs: files that do not compile and mods that fail to load are not known yet", async () => {
    renderWithTooltips(GateHarness);
    const button = screen.getByTestId("launch-button") as HTMLButtonElement;
    expect(button.disabled).toBe(false);
    // A profile write cleared the simulation; the resolution is current.
    loadOrder.simulation = { status: "loading" };
    await waitFor(() => expect(button.disabled).toBe(true));
    expect(prelaunch.canLaunch).toBe(false);
    await prelaunch.launch();
    expect(game.launch).not.toHaveBeenCalled();
    // The Vanilla profile loads no mods: nothing to wait for.
    setVanillaActive(true);
    await waitFor(() => expect(button.disabled).toBe(false));
    setVanillaActive(false);
    setSimulation({ load_errors: [{ folder: "GCore", mod_id: "gcore", message: "mod.toml cannot be read", skipped_dependents: [] }] });
    await waitFor(() => expect(button.disabled).toBe(false));
    await userEvent.click(button);
    expect(await screen.findByRole("dialog", { name: "Fix before launching" })).toBeTruthy();
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("Launch anyway is disabled and does not launch before startup is done", async () => {
    setDiagnostics([diag("error", "Missing dependency A")]);
    renderWithTooltips(GateHarness);
    prelaunch.review();
    const anyway = (await screen.findByRole("button", { name: "Launch anyway" })) as HTMLButtonElement;
    app.startupDone = false;
    await waitFor(() => expect(anyway.disabled).toBe(true));
    await userEvent.click(anyway);
    await prelaunch.launch();
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("closes the dialog when the errors clear", async () => {
    setDiagnostics([diag("error", "Missing dependency A")]);
    renderWithTooltips(GateHarness);
    prelaunch.review();
    await screen.findByRole("dialog", { name: "Fix before launching" });
    setDiagnostics([]);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(prelaunch.open).toBe(false);
  });

  it("mods that fail to load block the launch; Launch anyway starts without them", async () => {
    setSimulation({
      load_errors: [
        { mod_id: "gcore", folder: "gcore", message: "qm.toml is not valid TOML", skipped_dependents: ["gmenu"] },
      ],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("gcore: qm.toml is not valid TOML. Also off because they need it: gmenu.");
    expect(dialog.textContent).toContain("Launch anyway starts the game without these mods.");
    expect(within(dialog).queryByRole("button", { name: "Launch without mods" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Launch anyway" }));
    expect(game.launch).toHaveBeenCalledWith("p1");
  });

  it("a load order file error offers Launch without mods instead of Launch anyway", async () => {
    setSimulation({ plan_error: "load-order.json is not valid JSON at line 3, column 1" });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    expect(game.launch).not.toHaveBeenCalled();
    expect(dialog.textContent).toContain("load-order.json is not valid JSON at line 3, column 1");
    expect(dialog.textContent).toContain("the game would start with no mods");
    expect(within(dialog).queryByRole("button", { name: "Launch anyway" })).toBeNull();
    await userEvent.click(within(dialog).getByRole("button", { name: "Launch without mods" }));
    expect(game.launch).toHaveBeenCalledWith("p1", null, true);
  });

  it("a waiting adjusted copy is listed but does not block the launch", async () => {
    const waiting = { fix_id: "fx_1", key: "glue:g", detail: "Waiting for core: the adjusted copy 'Copy' is skipped while core is off", status: { state: "waiting" as const, mods: ["core"] } };
    setSimulation({ fix_bindings: [waiting] });
    expect(prelaunch.blocked).toBe(false);
    expect(prelaunch.waiting).toEqual(["Waiting for core: the adjusted copy 'Copy' is skipped while core is off."]);
    setSimulation({
      fix_bindings: [waiting],
      load_errors: [{ mod_id: "gcore", folder: "gcore", message: "bad", skipped_dependents: [] }],
    });
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    const list = within(dialog).getByRole("list", { name: "Waiting adjusted copies" });
    expect(list.textContent).toBe("Waiting for core: the adjusted copy 'Copy' is skipped while core is off.");
  });

  it("plan warnings alone do not block the launch", async () => {
    setSimulation({ plan_warnings: ["load-order.json glue_patches[0] is invalid and was skipped"] });
    expect(prelaunch.blocked).toBe(false);
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    expect(game.launch).toHaveBeenCalledWith("p1");
  });

  it("never opens the dialog when no error diagnostic exists", () => {
    setDiagnostics([diag("warning", "Soft problem")]);
    prelaunch.review();
    renderWithTooltips(GateHarness);
    expect(prelaunch.open).toBe(false);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("BlockingBanner", () => {
  it("shows the first error and the remaining count, and Review opens the dialog without launching", async () => {
    setDiagnostics([diag("warning", "Soft problem"), diag("error", "First error"), diag("error", "Second"), diag("error", "Third")]);
    renderWithTooltips(GateHarness);
    const banner = screen.getByRole("alert");
    expect(banner.textContent).toContain("First error");
    expect(banner.textContent).toContain("(2 more)");
    await userEvent.click(screen.getByRole("button", { name: "Review" }));
    expect(await screen.findByRole("dialog", { name: "Fix before launching" })).toBeTruthy();
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("omits the more-count for a single error", () => {
    setDiagnostics([diag("error", "Only error")]);
    renderWithTooltips(GateHarness);
    expect(screen.getByRole("alert").textContent).not.toContain("more");
  });
});

describe("one-click fixes", () => {
  const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };
  const missing: SolverDiagnostic = {
    severity: "error",
    kind: "missing_dependency",
    mod_id: "gmenu",
    related_mod_id: "gcore",
    message: "'GMenu' requires 'gcore' (>=1.0), which is not enabled.",
  };

  beforeEach(() => {
    modList.reset();
    mods.list = { status: "ready", data: [mod("gcore", { name: "GCore", enabled: false }), mod("gmenu", { name: "GMenu" })] };
    profiles.active = {
      id: "p1",
      name: "Main",
      created_at: "",
      updated_at: "",
      enabled_mods: ["gmenu"],
      mod_priorities: { gcore: 10, gmenu: 20 },
      separators: [],
      locked_mods: [],
    };
    game.status = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
    vi.spyOn(commands, "modSetEnabled").mockResolvedValue({ status: "ok", data: mod("gcore", { enabled: true }) });
    vi.spyOn(commands, "loadOrderGet").mockResolvedValue({ status: "ok", data: { status: "ready", data: resolution } });
  });

  it("the banner offers the first error's fix", async () => {
    setDiagnostics([missing]);
    renderWithTooltips(GateHarness);
    await userEvent.click(within(screen.getByRole("alert")).getByRole("button", { name: "Enable GCore" }));
    await waitFor(() => expect(commands.modSetEnabled).toHaveBeenCalledWith("gcore", true));
  });

  it("prelaunch_fix_enables_dependency", async () => {
    setDiagnostics([missing, { ...missing, kind: "game_version", related_mod_id: null, message: "Needs a newer game." }]);
    renderWithTooltips(GateHarness);
    await userEvent.click(screen.getByTestId("launch-button"));
    const dialog = await screen.findByRole("dialog", { name: "Fix before launching" });
    // One fix per row that has one; the game version error has none.
    expect(within(dialog).getAllByRole("button", { name: /^Enable / })).toHaveLength(1);
    await userEvent.click(within(dialog).getByRole("button", { name: "Enable GCore" }));
    await waitFor(() => expect(commands.modSetEnabled).toHaveBeenCalledWith("gcore", true));
    expect(game.launch).not.toHaveBeenCalled();
  });

  it("fix buttons are disabled while the game runs and before startup", () => {
    setDiagnostics([missing]);
    game.status = { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: true };
    const { unmount } = renderWithTooltips(GateHarness);
    expect((screen.getByRole("button", { name: "Enable GCore" }) as HTMLButtonElement).disabled).toBe(true);
    unmount();
    game.status = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
    app.startupDone = false;
    renderWithTooltips(GateHarness);
    expect((screen.getByRole("button", { name: "Enable GCore" }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("load_order_ipc_failure_offers_retry", async () => {
    vi.spyOn(commands, "loadOrderGet").mockResolvedValue({
      status: "error",
      error: { kind: "internal", message: "IPC failed.", details: null },
    });
    vi.spyOn(commands, "simulationGet").mockResolvedValue({
      status: "error",
      error: { kind: "internal", message: "IPC failed.", details: null },
    });
    await loadOrder.load().catch(() => {});
    expect(loadOrder.resolution).toMatchObject({ status: "error" });
    renderWithTooltips(GateHarness);
    render(HealthSummary);
    expect((screen.getByTestId("launch-button") as HTMLButtonElement).disabled).toBe(true);
    const retries = screen.getAllByRole("button", { name: /Retry/ });
    expect(retries.length).toBe(2);
    expect(screen.getByRole("button", { name: "Could not check. Retry" })).toBeTruthy();

    vi.mocked(commands.loadOrderGet).mockResolvedValue({ status: "ok", data: { status: "ready", data: resolution } });
    vi.mocked(commands.simulationGet).mockResolvedValue({ status: "ok", data: { status: "loading" } });
    await userEvent.click(screen.getByRole("button", { name: "Retry checking the load order" }));
    await waitFor(() => expect(loadOrder.resolution.status).toBe("ready"));
    // The simulation is still running: its blockers are not known yet.
    expect((screen.getByTestId("launch-button") as HTMLButtonElement).disabled).toBe(true);
    vi.mocked(commands.simulationGet).mockResolvedValue({ status: "ok", data: { status: "ready", data: SIM_EMPTY } });
    await loadOrder.load();
    await waitFor(() => expect((screen.getByTestId("launch-button") as HTMLButtonElement).disabled).toBe(false));
  });
});

describe("SaveSlotChip", () => {
  it("shows the linked slot name, falling back to the id", () => {
    profiles.active = { id: "p1", linked_save_profile_id: "s1" } as never;
    saves.list = [{ profile: { id: "s1", name: "Main Campaign" }, is_active: true } as never];
    const { unmount } = render(SaveSlotChip);
    expect(screen.getByText("Main Campaign")).toBeTruthy();
    unmount();
    saves.list = [];
    render(SaveSlotChip);
    expect(screen.getByText("s1")).toBeTruthy();
  });
});

describe("Sidebar", () => {
  it("navigates and marks the current page", async () => {
    renderWithTooltips(Sidebar);
    await userEvent.click(screen.getByRole("button", { name: "Saves" }));
    expect(app.page).toBe("saves");
    expect(screen.getByRole("button", { name: "Saves" }).getAttribute("aria-current")).toBe("page");
  });

  it("works when localStorage throws", async () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    renderWithTooltips(Sidebar);
    await userEvent.click(screen.getByRole("button", { name: "Expand sidebar" }));
    expect(screen.getByRole("navigation", { name: "Main" }).classList.contains("expanded")).toBe(true);
  });
});
