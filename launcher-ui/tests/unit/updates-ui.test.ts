import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { GameStatus, ModProfile, ModUpdateInfo, UpdatesReport } from "../../src/lib/bindings";
import { mod } from "./helpers";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: string, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });
const resolution = { ordered_mods: [], diagnostics: [], has_cycles: false, cycle_paths: [], rule_hierarchy: "" };

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    updatesGet: vi.fn(),
    updatesRefresh: vi.fn(),
    modUpdateInstall: vi.fn(),
    catalogGet: vi.fn(() => new Promise(() => {})),
    catalogRefresh: vi.fn(),
    catalogInstall: vi.fn(),
    modDetail: vi.fn(() => new Promise(() => {})),
    modPatchesGet: vi.fn(() => ok({ status: "ready", data: [] })),
    loadOrderGet: vi.fn(() => ok({ status: "ready", data: resolution })),
    simulationGet: vi.fn(() => new Promise(() => {})),
    loadOrderSet: vi.fn(() => ok(resolution)),
    modSetEnabled: vi.fn((id: string, enabled: boolean) => ok({ id, enabled })),
    modAutoUpdateSet: vi.fn(() => ok(null)),
  },
}));

import { commands } from "../../src/lib/bindings";
import { app } from "../../src/lib/stores/app.svelte";
import { catalog } from "../../src/lib/stores/catalog.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { jobs } from "../../src/lib/stores/jobs.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { mods } from "../../src/lib/stores/mods.svelte";
import { patches } from "../../src/lib/stores/patches.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { selection } from "../../src/lib/stores/selection.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import { CHECK_INTERVAL_MS, READY_TOAST_MS, updates } from "../../src/lib/stores/updates.svelte";
import { settingsView } from "./settings-fixtures";
import ModsScreen from "../../src/screens/mods/ModsScreen.svelte";
import DetailPanel from "../../src/screens/mods/detail/DetailPanel.svelte";
import { modList } from "../../src/screens/mods/modlist-controller.svelte";
import { modsView } from "../../src/screens/mods/mods-view.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
const RUNNING: GameStatus = { stage: { stage: "running", pid: 42 }, profile_id: "p1", is_modded: true };

function info(id: string, name: string, from: string, to: string): ModUpdateInfo {
  return {
    mod_id: id,
    name,
    installed_version: from,
    latest_version: to,
    update_available: true,
    update_key: `GitHub:owner/${id}`,
    pinned_source_url: null,
    source_changed_warning: false,
    auto_update: false,
    changelog: "",
    download_url: `https://github.com/owner/${id}/releases/download/v${to}/${id}.zip`,
  } as ModUpdateInfo;
}

function report(list: ModUpdateInfo[], extra: Partial<UpdatesReport> = {}): UpdatesReport {
  return {
    checked_at: "",
    rate_limit_mode: "normal",
    launcher: {} as UpdatesReport["launcher"],
    mods: list,
    ...extra,
  };
}

const profile: ModProfile = {
  id: "p1",
  name: "P1",
  created_at: "",
  updated_at: "",
  enabled_mods: ["gmenu", "radio"],
  mod_priorities: { gmenu: 10, radio: 20 },
  separators: [],
  locked_mods: [],
};

const finish = (id: number, kind: "mod_update_install" | "updates_refresh", error: { kind: string; message: string } | null = null) =>
  jobs.handle({ type: "job_finished", id, kind, output: null, error: error ? { ...error, details: null } as never : null });

afterEach(() => vi.unstubAllEnvs());

beforeEach(() => {
  vi.stubEnv("VITE_MOCK", "1");
  vi.clearAllMocks();
  toasts.items = [];
  jobs.list = [];
  game.status = IDLE;
  game.banner = null;
  app.startupDone = true;
  patches.reset();
  catalog.reset();
  selection.clear();
  modList.reset();
  modsView.tab = "installed";
  modsView.detailTab = "overview";
  mods.list = {
    status: "ready",
    data: [mod("gmenu", { name: "GMenu", version: "1.2.1", load_priority: 10 }), mod("radio", { name: "Radio", load_priority: 20 })],
  };
  profiles.list = [
    { id: "p1", name: "P1", description: "", enabled_count: 2, is_active: true, linked_save_profile_id: "s", updated_at: "", is_builtin: false },
  ];
  profiles.active = profile;
  loadOrder.resolution = { status: "ready", data: resolution };
  loadOrder.simulation = { status: "loading" };
  updates.reset();
  updates.report = { status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0")]) };
  app.setSettings(settingsView());
});

describe("updates", () => {
  it("update_button_runs_tracked_job", async () => {
    vi.mocked(commands.modUpdateInstall).mockImplementation(() => ok(31));
    renderWithTooltips(DetailPanel, { mod: mods.list.status === "ready" ? mods.list.data[0] : null, canMutate: true });
    await userEvent.click(screen.getByRole("button", { name: "Update to 1.3.0" }));
    expect(commands.modUpdateInstall).toHaveBeenCalledWith("gmenu");
    await waitFor(() => expect(toasts.items[0]).toMatchObject({ tone: "progress", jobId: 31 }));
    finish(31, "mod_update_install");
    await waitFor(() => expect(toasts.items[0]).toMatchObject({ tone: "info", message: "Updated GMenu to 1.3.0." }));
    expect(toasts.items).toHaveLength(1);
  });

  it("update button is hidden for workspace-linked mods and disabled while the game runs", async () => {
    const { unmount } = renderWithTooltips(DetailPanel, { mod: mod("gmenu", { name: "GMenu", is_workspace_linked: true }), canMutate: true });
    expect(screen.queryByRole("button", { name: "Update to 1.3.0" })).toBeNull();
    unmount();
    game.status = RUNNING;
    renderWithTooltips(DetailPanel, { mod: mod("gmenu", { name: "GMenu" }), canMutate: true });
    expect(screen.getByRole("button", { name: "Update to 1.3.0" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByText("Close the game to install mods.")).toBeTruthy();
  });

  it("update_all_stops_at_first_failure", async () => {
    updates.report = {
      status: "ready",
      data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0"), info("radio", "Radio", "1.0.0", "1.1.0")]),
    };
    renderWithTooltips(ModsScreen);
    let next = 40;
    vi.mocked(commands.modUpdateInstall).mockImplementation(() => ok(next++));
    await userEvent.click(screen.getByRole("button", { name: "Update all (2)" }));
    await waitFor(() => expect(commands.modUpdateInstall).toHaveBeenCalledTimes(1));
    finish(40, "mod_update_install", { kind: "io", message: "Disk full." });
    await waitFor(() => expect(toasts.items[0]).toMatchObject({ tone: "error", message: "Disk full." }));
    await new Promise((r) => setTimeout(r, 10));
    expect(commands.modUpdateInstall).toHaveBeenCalledTimes(1);
  });

  it("busy_report_shows_one_note_without_token_advice", () => {
    updates.report = {
      status: "ready",
      data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0")], { rate_limit_mode: "busy" }),
    };
    renderWithTooltips(ModsScreen);
    const notes = screen.getAllByText("GitHub is busy. Some mods were not checked.");
    expect(notes).toHaveLength(1);
    const note = notes[0].closest(".callout") as HTMLElement;
    expect(within(note).getByRole("button", { name: "Refresh" })).toBeTruthy();
    expect(screen.queryByText(/token/i)).toBeNull();
    expect(toasts.items).toEqual([]);
  });

  it("network_calls_pass_retry", async () => {
    // A refused start offers Retry.
    vi.mocked(commands.updatesRefresh).mockImplementationOnce(() => err("network", "Could not reach GitHub.") as never);
    await updates.refresh().catch(() => {});
    expect(toasts.items[0]).toMatchObject({ tone: "error", action: { label: "Retry" } });
    vi.mocked(commands.updatesRefresh).mockImplementation(() => ok(50));
    toasts.items[0].action!.run();
    await waitFor(() => expect(commands.updatesRefresh).toHaveBeenCalledTimes(2));

    // A job-level network failure offers Retry too.
    toasts.items = [];
    const done = updates.refresh().catch(() => {});
    await waitFor(() => expect(toasts.items.some((t) => t.tone === "progress")).toBe(true));
    finish(50, "updates_refresh", { kind: "network", message: "Could not reach GitHub." });
    await done;
    const failed = toasts.items.find((t) => t.tone === "error");
    expect(failed).toMatchObject({ message: "Could not reach GitHub.", action: { label: "Retry" } });

    vi.mocked(commands.modUpdateInstall).mockImplementationOnce(() => err("network", "Download failed.") as never);
    toasts.items = [];
    await updates.install("gmenu").catch(() => {});
    expect(toasts.items[0]).toMatchObject({ tone: "error", action: { label: "Retry" } });

    vi.mocked(commands.catalogRefresh).mockImplementationOnce(() => err("network", "Could not reach GitHub.") as never);
    toasts.items = [];
    await catalog.refresh().catch(() => {});
    expect(toasts.items[0]).toMatchObject({ tone: "error", action: { label: "Retry" } });
  });

  it("scheduler_checks_every_six_hours_until_stopped", async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(commands.updatesRefresh).mockImplementation(() => ok(60));
      const stop = updates.schedule();
      await vi.advanceTimersByTimeAsync(CHECK_INTERVAL_MS - 1000);
      expect(commands.updatesRefresh).not.toHaveBeenCalled();
      await vi.advanceTimersByTimeAsync(1000);
      expect(commands.updatesRefresh).toHaveBeenCalledTimes(1);
      await vi.advanceTimersByTimeAsync(CHECK_INTERVAL_MS);
      expect(commands.updatesRefresh).toHaveBeenCalledTimes(2);
      stop();
      await vi.advanceTimersByTimeAsync(CHECK_INTERVAL_MS * 2);
      expect(commands.updatesRefresh).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
    }
  });

  it("ready_toast_offers_install_and_review_once", async () => {
    const review = vi.fn();
    updates.onReview = review;
    vi.mocked(commands.updatesGet).mockImplementation(() =>
      ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0"), info("radio", "Radio", "1.0.0", "1.1.0")]) }),
    );
    await updates.load();
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0]).toMatchObject({ tone: "info", message: "2 mod updates are ready." });
    expect(toasts.items[0].actions?.map((a) => a.label)).toEqual(["Install", "Review"]);
    expect(commands.modUpdateInstall).not.toHaveBeenCalled();

    // The same updates again: no second toast.
    await updates.load();
    expect(toasts.items).toHaveLength(1);

    toasts.items[0].actions![1].run();
    expect(review).toHaveBeenCalledTimes(1);
  });

  it("the ready toast closes by itself, and the update stays offered", async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(commands.updatesGet).mockImplementation(() => ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0")]) }));
      await updates.load();
      expect(toasts.items).toHaveLength(1);
      await vi.advanceTimersByTimeAsync(READY_TOAST_MS - 1);
      expect(toasts.items).toHaveLength(1);
      await vi.advanceTimersByTimeAsync(1);
      expect(toasts.items).toHaveLength(0);
      // Not offered a second time for the same update.
      await updates.load();
      expect(toasts.items).toHaveLength(0);
      expect(updates.report.status === "ready" && updates.report.data.mods.some((m) => m.update_available)).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("a newer update replaces the ready toast", async () => {
    vi.mocked(commands.updatesGet).mockImplementation(() => ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0")]) }));
    await updates.load();
    vi.mocked(commands.updatesGet).mockImplementation(() => ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.4.0")]) }));
    await updates.load();
    expect(toasts.items).toHaveLength(1);
    expect(toasts.items[0].message).toBe("1 mod update is ready.");
  });

  it("auto_install_only_when_idle", async () => {
    app.setSettings(settingsView({ auto_install_updates: true }));
    vi.mocked(commands.modUpdateInstall).mockImplementation(() => ok(70));
    vi.mocked(commands.updatesGet).mockImplementation(() => ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0")]) }));

    game.status = RUNNING;
    await updates.load();
    expect(commands.modUpdateInstall).not.toHaveBeenCalled();
    expect(toasts.items[0]).toMatchObject({ message: "1 mod update is ready." });

    updates.reset();
    toasts.items = [];
    game.status = IDLE;
    await updates.load();
    await waitFor(() => expect(commands.modUpdateInstall).toHaveBeenCalledWith("gmenu"));
    expect(toasts.items.some((t) => t.message.includes("ready"))).toBe(false);
  });

  it("a mod with no update source is offered, not installed by the global setting", async () => {
    app.setSettings(settingsView({ auto_install_updates: true }));
    vi.mocked(commands.modUpdateInstall).mockImplementation(() => ok(72));
    const unkeyed = { ...info("loose", "Loose", "1.0.0", "1.1.0"), update_key: "" };
    vi.mocked(commands.updatesGet).mockImplementation(() => ok({ status: "ready", data: report([unkeyed]) }));
    await updates.load();
    expect(commands.modUpdateInstall).not.toHaveBeenCalled();
    expect(toasts.items[0]).toMatchObject({ message: "1 mod update is ready." });

    // The user's own choice for that mod still installs it.
    updates.reset();
    toasts.items = [];
    app.setSettings(settingsView({ auto_install_updates: false, auto_update_mods: { loose: true } }));
    await updates.load();
    await waitFor(() => expect(commands.modUpdateInstall).toHaveBeenCalledWith("loose"));
  });

  it("per_mod_override_wins", async () => {
    // Global off, but this mod is set to Always; another mod is set to Never under a global on.
    app.setSettings(settingsView({ auto_install_updates: false, auto_update_mods: { gmenu: true } }));
    vi.mocked(commands.modUpdateInstall).mockImplementation(() => ok(71));
    vi.mocked(commands.updatesGet).mockImplementation(() =>
      ok({ status: "ready", data: report([info("gmenu", "GMenu", "1.2.1", "1.3.0"), info("radio", "Radio", "1.0.0", "1.1.0")]) }),
    );
    await updates.load();
    await waitFor(() => expect(commands.modUpdateInstall).toHaveBeenCalledWith("gmenu"));
    expect(commands.modUpdateInstall).not.toHaveBeenCalledWith("radio");
    expect(toasts.items.find((t) => t.message === "1 mod update is ready.")).toBeTruthy();
    finish(71, "mod_update_install");

    updates.reset();
    toasts.items = [];
    vi.mocked(commands.modUpdateInstall).mockClear();
    app.setSettings(settingsView({ auto_install_updates: true, auto_update_mods: { radio: false } }));
    await updates.load();
    await waitFor(() => expect(commands.modUpdateInstall).toHaveBeenCalledWith("gmenu"));
    expect(commands.modUpdateInstall).not.toHaveBeenCalledWith("radio");
  });

  it("the detail overview sets the per-mod choice", async () => {
    const { default: AutoUpdateField } = await import("../../src/screens/mods/detail/AutoUpdateField.svelte");
    renderWithTooltips(AutoUpdateField, { modId: "gmenu" });
    expect(screen.getByText("Default in Settings: ask first.")).toBeTruthy();
    await updates.setChoice("gmenu", "never");
    expect(commands.modAutoUpdateSet).toHaveBeenCalledWith("gmenu", false);
    await updates.setChoice("gmenu", "default");
    expect(commands.modAutoUpdateSet).toHaveBeenLastCalledWith("gmenu", null);
    app.setSettings(settingsView({ auto_update_mods: { gmenu: true } }));
    expect(updates.choiceFor("gmenu")).toBe("always");
  });
});
