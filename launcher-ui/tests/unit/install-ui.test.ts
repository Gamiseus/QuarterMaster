import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ArchiveModCandidate, GameStatus, ModProfile } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });
const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    modImportInspect: vi.fn(),
    modImport: vi.fn(),
    modUninstall: vi.fn(() => ok(null)),
    modDetail: vi.fn(() => new Promise(() => {})),
    modPatchesGet: vi.fn(() => ok({ status: "ready", data: [] })),
    loadOrderGet: vi.fn(() => ok({ status: "ready", data: resolution })),
    loadOrderSet: vi.fn(() => ok(resolution)),
    modSetEnabled: vi.fn((id: string, enabled: boolean) => ok({ id, enabled })),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { selection } from "../../src/lib/stores/selection.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import { updates } from "../../src/lib/stores/updates.svelte";
import Toasts from "../../src/components/Toasts.svelte";
import ModsScreen from "../../src/screens/mods/ModsScreen.svelte";
import AddModDialog from "../../src/screens/mods/install/AddModDialog.svelte";
import { modList } from "../../src/screens/mods/modlist-controller.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
const RUNNING: GameStatus = { stage: { stage: "running", pid: 42 }, profile_id: "p1", is_modded: true };

const NO_MANIFEST = "No `qm.toml`, `faction.toml` or supported `assets/` directory found in 'notmod.zip'.";

function candidate(id: string, name: string, version: string, installed: string | null = null): ArchiveModCandidate {
  return {
    manifest: { id, name, version },
    relative_folder: id,
    already_installed_version: installed,
    all_installed_versions: installed ? [installed] : [],
  };
}

const profile: ModProfile = {
  id: "p1",
  name: "P1",
  created_at: "",
  updated_at: "",
  enabled_mods: ["alpha", "beta"],
  mod_priorities: { alpha: 10, beta: 20 },
  separators: [],
  locked_mods: [],
};

const tick = () => new Promise((r) => setTimeout(r, 0));

function openDialog(path: string) {
  renderWithTooltips(AddModDialog, { open: true, dropped: { paths: [path] } });
}

async function moreActionsItem(label: string): Promise<HTMLElement> {
  screen.getByRole("button", { name: "More actions" }).focus();
  await userEvent.keyboard("{Enter}");
  await screen.findByRole("menu", { hidden: true });
  // The menu stays hidden in jsdom (no popper layout), so look items up by their label.
  return waitFor(() => {
    const item = Array.from(document.querySelectorAll<HTMLElement>('[role^="menuitem"]')).find(
      (el) => el.querySelector(".qm-menu-label")?.textContent === label,
    );
    expect(item).toBeTruthy();
    return item as HTMLElement;
  });
}

afterEach(() => vi.unstubAllEnvs());

beforeEach(() => {
  // Mock-mode events, so the detail panel's live-update listener works under jsdom.
  vi.stubEnv("VITE_MOCK", "1");
  vi.clearAllMocks();
  toasts.items = [];
  jobs.list = [];
  game.status = IDLE;
  game.banner = null;
  app.startupDone = true;
  patches.reset();
  selection.clear();
  modList.reset();
  mods.list = { status: "ready", data: [mod("alpha", { name: "Alpha", load_priority: 10 }), mod("beta", { name: "Beta", load_priority: 20 })] };
  profiles.list = [
    { id: "p1", name: "P1", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false },
  ];
  profiles.active = profile;
  loadOrder.resolution = { status: "ready", data: resolution };
  loadOrder.simulation = { status: "loading" };
  updates.report = { status: "loading" };
});

describe("add mod dialog", () => {
  it("inspect_without_manifest_offers_unmanaged", async () => {
    vi.mocked(commands.modImportInspect).mockImplementation((_path: string, unmanaged: boolean) =>
      unmanaged ? ok([candidate("notmod", "notmod", "0.0.0")]) : (err("invalid_input", NO_MANIFEST) as never),
    );
    openDialog("C:\\Mods\\notmod.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    await within(dialog).findByText(NO_MANIFEST);
    expect(toasts.items).toEqual([]);
    expect(within(dialog).getByRole("button", { name: "Install" }).hasAttribute("disabled")).toBe(true);

    await userEvent.click(within(dialog).getByRole("button", { name: "Import as unmanaged" }));
    expect(commands.modImportInspect).toHaveBeenLastCalledWith("C:\\Mods\\notmod.zip", true);
    const box = await within(dialog).findByRole("checkbox", { name: "notmod 0.0.0" });
    expect((box as HTMLInputElement).checked).toBe(true);
    expect(within(dialog).queryByText(NO_MANIFEST)).toBeNull();
  });

  it("invalid_archive_shows_error_without_unmanaged", async () => {
    vi.mocked(commands.modImportInspect).mockImplementation(
      () => err("invalid_input", "Mod id '..' is not a valid folder name.") as never,
    );
    openDialog("C:\\Mods\\badid.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    await within(dialog).findByText("Mod id '..' is not a valid folder name.");
    expect(within(dialog).queryByRole("button", { name: "Import as unmanaged" })).toBeNull();
    expect(toasts.items).toEqual([]);
  });

  it("install_shows_progress_then_success_toast", async () => {
    vi.mocked(commands.modImportInspect).mockImplementation(() =>
      ok([candidate("better-things", "Better Things", "1.0.0")]),
    );
    vi.mocked(commands.modImport).mockImplementation(() => ok(77));
    renderWithTooltips(Toasts);
    openDialog("C:\\Mods\\things.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    await within(dialog).findByRole("checkbox", { name: "Better Things 1.0.0" });
    await userEvent.click(within(dialog).getByRole("button", { name: "Install" }));

    expect(commands.modImport).toHaveBeenCalledWith({
      path: "C:\\Mods\\things.zip",
      allow_unmanaged: false,
      selected_mod_ids: ["better-things"],
      conflict_policy: null,
    });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "progress", jobId: 77 });

    jobs.handle({ type: "job_finished", id: 77, kind: "mod_import", output: "better-things", error: null });
    await waitFor(() => expect(toasts.items[0]).toMatchObject({ tone: "info", message: "Installed Better Things." }));
    expect(toasts.items).toHaveLength(1);
  });

  it("asks what to do with an installed mod and sends one request per choice", async () => {
    vi.mocked(commands.modImportInspect).mockImplementation(() =>
      ok([candidate("radio", "Field Radio", "1.0.0"), candidate("gmenu", "GMenu", "1.3.0", "1.2.1")]),
    );
    let next = 80;
    vi.mocked(commands.modImport).mockImplementation(() => ok(next++));
    openDialog("C:\\Mods\\pack.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    const group = await within(dialog).findByRole("radiogroup", { name: "GMenu is already installed" });
    expect(within(dialog).getByText("Installed: 1.2.1")).toBeTruthy();
    expect((within(group).getByRole("radio", { name: "Upgrade" }) as HTMLInputElement).checked).toBe(true);
    await userEvent.click(within(group).getByRole("radio", { name: "Install alongside" }));
    await userEvent.click(within(dialog).getByRole("button", { name: "Install" }));

    await waitFor(() => expect(commands.modImport).toHaveBeenCalledTimes(1));
    jobs.handle({ type: "job_finished", id: 80, kind: "mod_import", output: "radio", error: null });
    await waitFor(() => expect(commands.modImport).toHaveBeenCalledTimes(2));
    expect(vi.mocked(commands.modImport).mock.calls.map((c) => [c[0].selected_mod_ids, c[0].conflict_policy])).toEqual([
      [["radio"], null],
      [["gmenu"], "install_alongside"],
    ]);
    jobs.handle({ type: "job_finished", id: 81, kind: "mod_import", output: "gmenu", error: null });
  });

  it("install_disabled_while_game_busy", async () => {
    game.status = RUNNING;
    vi.mocked(commands.modImportInspect).mockImplementation(() => ok([candidate("radio", "Field Radio", "1.0.0")]));
    openDialog("C:\\Mods\\pack.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    await within(dialog).findByRole("checkbox", { name: "Field Radio 1.0.0" });
    expect(within(dialog).getByRole("button", { name: "Install" }).hasAttribute("disabled")).toBe(true);
    expect(within(dialog).getByText("Close the game to install mods.")).toBeTruthy();
  });

  it("allows only one install at a time", async () => {
    jobs.list = [{ id: 5, kind: "mod_import", progress: 0.3, label: "Importing", cancelling: false }];
    vi.mocked(commands.modImportInspect).mockImplementation(() => ok([candidate("radio", "Field Radio", "1.0.0")]));
    openDialog("C:\\Mods\\pack.zip");
    const dialog = await screen.findByRole("dialog", { name: "Add mod" });
    await within(dialog).findByRole("checkbox", { name: "Field Radio 1.0.0" });
    expect(within(dialog).getByRole("button", { name: "Install" }).hasAttribute("disabled")).toBe(true);
    expect(within(dialog).getByText("Wait for the install to finish.")).toBeTruthy();
  });
});

describe("mods screen install and uninstall", () => {
  it("shows Add mod in the filter bar and on the empty state", async () => {
    renderWithTooltips(ModsScreen);
    expect(screen.getByRole("button", { name: "Add mod" })).toBeTruthy();
    mods.list = { status: "ready", data: [] };
    await userEvent.click(await screen.findByRole("button", { name: "Add a mod from a file" }));
    expect(await screen.findByRole("dialog", { name: "Add mod" })).toBeTruthy();
    expect(screen.getByText("Drop .zip files or folders here")).toBeTruthy();
  });

  it("uninstall_open_mod_clears_detail", async () => {
    selection.focused = "beta";
    renderWithTooltips(ModsScreen);
    const detail = screen.getByRole("complementary", { name: "Mod details" });
    await within(detail).findByRole("heading", { name: "Beta", level: 2 });
    await waitFor(() => expect(commands.modPatchesGet).toHaveBeenCalledWith("beta"));

    await userEvent.click(await moreActionsItem("Uninstall..."));
    const dialog = await screen.findByRole("dialog", { name: "Uninstall Beta?" });
    expect(dialog.textContent).toContain("This removes every installed version and its settings from all profiles.");
    await userEvent.click(within(dialog).getByRole("button", { name: "Uninstall" }));

    expect(commands.modUninstall).toHaveBeenCalledWith("beta");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(selection.focused).toBeNull();
    expect(within(detail).getByText("Select a mod")).toBeTruthy();

    // The backend's mods invalidation lands before the list reload drops Beta.
    vi.mocked(commands.modPatchesGet).mockClear();
    patches.handle({ type: "invalidated", scope: "mods" });
    await tick();
    expect(vi.mocked(commands.modPatchesGet).mock.calls.map((c) => c[0])).not.toContain("beta");
    expect(toasts.items.filter((t) => t.tone === "error")).toEqual([]);
  });

  it("uninstall_menu_disabled_while_running_shows_reason", async () => {
    game.status = RUNNING;
    selection.focused = "beta";
    renderWithTooltips(ModsScreen);
    const item = await moreActionsItem("Uninstall...");
    expect(item.getAttribute("aria-disabled")).toBe("true");
    expect(item.querySelector(".qm-menu-reason")?.textContent).toBe("Close the game to uninstall mods.");
  });

  it("disables uninstall before startup has finished", async () => {
    app.startupDone = false;
    selection.focused = "beta";
    renderWithTooltips(ModsScreen);
    const item = await moreActionsItem("Uninstall...");
    expect(item.getAttribute("aria-disabled")).toBe("true");
    expect(item.querySelector(".qm-menu-reason")?.textContent).toBe("Available once startup has finished.");
  });
});

describe("patches retain", () => {
  it("drops entries of removed mods so an invalidation does not refetch them", async () => {
    await patches.load("alpha");
    await patches.load("beta");
    expect(patches.get("beta").status).toBe("ready");
    patches.retain(["alpha"]);
    expect(patches.get("beta").status).toBe("loading");
    vi.mocked(commands.modPatchesGet).mockClear();
    patches.handle({ type: "invalidated", scope: "load_order" });
    await tick();
    expect(vi.mocked(commands.modPatchesGet).mock.calls.map((c) => c[0])).toEqual(["alpha"]);
  });

  it("drops a response for a removed mod that was in flight", async () => {
    let resolve!: (v: unknown) => void;
    vi.mocked(commands.modPatchesGet).mockImplementationOnce(() => new Promise((r) => (resolve = r)) as never);
    const p = patches.load("beta");
    patches.retain(["alpha"]);
    resolve({ status: "ok", data: { status: "ready", data: [] } });
    await p;
    expect(patches.get("beta").status).toBe("loading");
  });
});
