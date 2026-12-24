import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type { ErrorKind, GameStatus, RunEntry, SavePutBackOffer } from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: ErrorKind, message: string, details: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details } });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    savePutBackOffer: vi.fn(),
    savePutBackAnswer: vi.fn(() => ok(null)),
    saveRestore: vi.fn(() => ok(null)),
    gameLaunch: vi.fn(),
    engineTestLaunch: vi.fn(),
    runsList: vi.fn(),
    logTail: vi.fn(() => ok([])),
    studioGameFiles: vi.fn(() => ok({ game_ready: true, files: [] })),
    studioPatches: vi.fn(() => ok({ hash: "h", mod_id: "radio", long_form: false, patches: [] })),
    studioPatchIds: vi.fn(() => ok([])),
  },
}));

import { commands } from "../../src/lib/bindings";
import PutBackDialog from "../../src/components/PutBackDialog.svelte";
import TestPanel from "../../src/screens/modengine/TestPanel.svelte";
import { app } from "../../src/lib/stores/app.svelte";
import { engine } from "../../src/lib/stores/engine.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { loadOrder } from "../../src/lib/stores/loadorder.svelte";
import { logs } from "../../src/lib/stores/logs.svelte";
import { prelaunch } from "../../src/lib/stores/prelaunch.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { saves } from "../../src/lib/stores/saves.svelte";
import { studio } from "../../src/lib/stores/studio.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
const RUNNING: GameStatus = { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: false };
const OFFER: SavePutBackOffer = { profile_id: "p1", run_id: "r1", slot_id: "slot-a", backup_id: "bak-1" };

beforeEach(() => {
  vi.clearAllMocks();
  toasts.items = [];
  saves.reset();
  saves.list = [{ profile: { id: "slot-a", name: "Main Campaign" }, is_active: true } as never];
  game.status = IDLE;
  app.startupDone = true;
  app.settings = { active_profile_id: "p1" } as never;
  prelaunch.backupFailed = null;
  vi.mocked(commands.savePutBackOffer).mockImplementation(() => ok(null));
  vi.spyOn(logs, "ensureLoaded").mockImplementation(() => {});
});

describe("after a launch without mods", () => {
  it.each([
    ["Put the save back", true],
    ["Keep the save", false],
  ])("offers the save back once the game has closed: %s", async (button, putBack) => {
    game.status = RUNNING;
    renderWithTooltips(PutBackDialog);
    expect(commands.savePutBackOffer).not.toHaveBeenCalled();
    vi.mocked(commands.savePutBackOffer).mockImplementation(() => ok(OFFER));
    game.handle({ type: "game_status_changed", status: IDLE });
    const dialog = await screen.findByRole("dialog", { name: "Put the save back?" });
    expect(dialog.textContent).toContain("Main Campaign was backed up before the last launch");
    await userEvent.click(within(dialog).getByRole("button", { name: button }));
    expect(commands.savePutBackAnswer).toHaveBeenCalledWith(OFFER, putBack);
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  });

  it("asks before it goes on without a backup", async () => {
    profiles.list = [{ id: "p1", name: "Main", is_active: true, is_builtin: true } as never];
    loadOrder.forget();
    vi.mocked(commands.gameLaunch).mockImplementation((req) =>
      req.without_backup ? ok(RUNNING) : err("backup_failed", "Your save could not be backed up, so the game was not started without mods.", "The disk is full"),
    );
    renderWithTooltips(PutBackDialog);
    await prelaunch.launch(true);
    const dialog = await screen.findByRole("dialog", { name: "The save could not be backed up" });
    expect(dialog.textContent).toContain("The disk is full");
    expect(toasts.items).toEqual([]);
    await userEvent.click(within(dialog).getByRole("button", { name: "Launch without a backup" }));
    expect(commands.gameLaunch).toHaveBeenLastCalledWith({ profile_id: "p1", method: null, without_mods: true, without_backup: true });
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    profiles.list = [];
  });
});

describe("the test panel", () => {
  const run = (id: string, label: string | null): RunEntry =>
    ({
      run_id: id,
      started_at: "2026-12-24T10:00:00Z",
      ended_at: "2026-12-24T10:10:00Z",
      trial: label === null ? null : { bisect_id: null, step: 1, label, pause_fixes: [], disable_patches: [], disable_mods: [], save_slot_id: "slot-a", save_backup_id: `bak-${id}` },
    }) as never;

  beforeEach(() => {
    engine.target = { kind: "workspace", folder: "FieldRadio" };
    engine.testRun = null;
    studio.reset();
  });

  it("offers the backup of its own test only", async () => {
    vi.mocked(commands.engineTestLaunch).mockImplementation(() => ok({ ...RUNNING, is_modded: true }));
    vi.mocked(commands.runsList).mockImplementation(() => ok([run("t2", "Test of Field Radio"), run("t1", "Test of Field Radio")]));
    await engine.startTest();
    expect(engine.testRun).toBe("t2");
    renderWithTooltips(TestPanel, { onclose: () => {} });
    game.handle({ type: "game_status_changed", status: IDLE });
    await userEvent.click(await screen.findByRole("button", { name: "Put the save back" }));
    await userEvent.click(screen.getByRole("button", { name: "Put the save back" }));
    expect(commands.saveRestore).toHaveBeenCalledWith("slot-a", "bak-t2");

    // An ordinary launch after it: neither test's backup is that run's.
    vi.mocked(commands.runsList).mockImplementation(() => ok([run("r3", null), run("t2", "Test of Field Radio")]));
    game.handle({ type: "game_status_changed", status: RUNNING });
    await waitFor(() => expect(screen.queryByText(/The save/)).toBeNull());
    const asked = vi.mocked(commands.runsList).mock.calls.length;
    game.handle({ type: "game_status_changed", status: IDLE });
    await waitFor(() => expect(vi.mocked(commands.runsList).mock.calls.length).toBeGreaterThan(asked));
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByRole("button", { name: "Put the save back" })).toBeNull();
  });

  it("reads the mod's module patches itself, for the links in the log", async () => {
    renderWithTooltips(TestPanel, { onclose: () => {} });
    await waitFor(() => expect(commands.studioPatches).toHaveBeenCalledWith("FieldRadio"));
  });
});
