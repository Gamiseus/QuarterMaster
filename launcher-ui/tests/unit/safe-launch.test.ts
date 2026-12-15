import { beforeEach, describe, expect, it, vi } from "vitest";
import { screen, waitFor, within } from "@testing-library/svelte";
import userEvent from "@testing-library/user-event";
import type {
  BisectView,
  ErrorKind,
  GameStatus,
  PatchReportSummary,
  PreviewImpact,
  PreviewResult,
  RunEntry,
  TrialSuspect,
} from "../../src/lib/bindings";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });
const err = (kind: ErrorKind, message: string) => Promise.resolve({ status: "error" as const, error: { kind, message, details: null } });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    healthGet: vi.fn(),
    crashSuspect: vi.fn(),
    trialPreview: vi.fn(),
    gameLaunchTrial: vi.fn(),
    bisectGet: vi.fn(),
    bisectStart: vi.fn(),
    bisectPreview: vi.fn(),
    bisectLaunch: vi.fn(),
    bisectAnswer: vi.fn(),
    bisectStop: vi.fn(),
    runsList: vi.fn(),
    fixSetPaused: vi.fn(() => ok(null)),
    fixesList: vi.fn(() => new Promise(() => {})),
    fixUndoPreview: vi.fn(),
    fixUndo: vi.fn(() => ok(null)),
    patchSetEnabled: vi.fn(() => ok(null)),
    modSetEnabled: vi.fn(() => ok(null)),
    saveRestore: vi.fn(() => ok(null)),
    loadOrderGet: vi.fn(() => new Promise(() => {})),
    simulationGet: vi.fn(() => new Promise(() => {})),
  },
}));

import { commands } from "../../src/lib/bindings";
import { diagnostics } from "../../src/lib/stores/diagnostics.svelte";
import HealthCard from "../../src/screens/diagnostics/HealthCard.svelte";
import { healthReport } from "./diag-fixtures";
import {
  finishedTest,
  foundCandidate,
  keepOffLabel,
  openSearch,
  readTest,
  remainingLabels,
  searchEndText,
  searchModsNext,
  searchSources,
  MODS_NEXT_NOTE,
  testCount,
  testSteps,
} from "../../src/lib/diagnostics/safelaunch";
import { app } from "../../src/lib/stores/app.svelte";
import { game } from "../../src/lib/stores/game.svelte";
import { profiles } from "../../src/lib/stores/profiles.svelte";
import { toasts } from "../../src/lib/stores/toasts.svelte";
import SafeLaunchDialog from "../../src/screens/diagnostics/SafeLaunchDialog.svelte";
import { renderWithTooltips } from "./harness/render";

const IDLE: GameStatus = { stage: { stage: "idle" }, profile_id: null, is_modded: false };
const NONE = { pause_fixes: [], disable_patches: [], disable_mods: [] };

const run = (over: Partial<RunEntry> = {}): RunEntry => ({
  run_id: "r1", started_at: "2026-11-09T10:00:00Z", ended_at: "2026-11-09T10:30:00Z", exit_code: 0, plan_stamp: null,
  mods: [], active_fixes: [], report: null, crashes: ["c1"], outcome: "lua_error", message: "copy broke", trial: null,
  ...over,
});

const impact = (over: Partial<PreviewImpact> = {}): PreviewImpact => ({
  files_changed: ["scripts/ai.lua"], patch_changes: [], compile_errors_new: [], compile_errors_existing: [], compile_errors_fixed: [], placement_new: [],
  breaks_file: false, stack_changes: [], ...over,
});
const preview = (over: Partial<PreviewImpact> = {}): PreviewResult => ({ file: null, conflicts: [], resolved: [], new_conflicts: [], impact: impact(over) });

const copySuspect: TrialSuspect = { kind: "fix", id: "fx_copy", label: 'the fix "Copy of AI overlay"', name: "Copy of AI overlay", changes: { ...NONE, pause_fixes: ["fx_copy"] } };

/** The test run the service logs, finished with `outcome`. */
const testRun = (over: Partial<RunEntry> = {}): RunEntry =>
  run({
    run_id: "t1", crashes: [], outcome: "clean", message: null,
    trial: { bisect_id: null, step: 1, label: copySuspect.label, ...copySuspect.changes, save_slot_id: "slot-a", save_backup_id: "bak-1" },
    ...over,
  });

beforeEach(() => {
  vi.clearAllMocks();
  toasts.items = [];
  game.status = IDLE;
  app.startupDone = true;
  profiles.active = { id: "p1", name: "Default", created_at: "", updated_at: "", enabled_mods: [], mod_priorities: {}, separators: [], locked_mods: [] };
  vi.mocked(commands.crashSuspect).mockImplementation(() => ok(copySuspect));
  vi.mocked(commands.trialPreview).mockImplementation(() => ok(preview()));
  vi.mocked(commands.gameLaunchTrial).mockImplementation(() => ok({ stage: { stage: "deploying" }, profile_id: "p1", is_modded: true } as GameStatus));
  vi.mocked(commands.bisectGet).mockImplementation(() => ok({ bisect: null, note: null }));
});

/** Opens the dialog for a crashed run and starts the test; then the game runs and closes. */
async function runTest(finished: RunEntry, end: GameStatus = IDLE) {
  const user = userEvent.setup();
  vi.mocked(commands.runsList).mockImplementation(() => ok([finished, run()]));
  renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
  const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
  const start = await within(dialog).findByRole("button", { name: 'Test without the fix "Copy of AI overlay"' });
  await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
  await user.click(start);
  await waitFor(() =>
    expect(commands.gameLaunchTrial).toHaveBeenCalledWith({ changes: copySuspect.changes, label: copySuspect.label }),
  );
  await within(dialog).findByText(/Test running without/);
  game.handle({ type: "game_status_changed", status: { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: true } });
  game.handle({ type: "game_status_changed", status: end });
  return { user, dialog };
}

describe("safe launch", () => {
  it("reads a test run from its outcome and asks when it cannot tell", () => {
    expect(readTest(run({ outcome: "lua_error" }), "lua_error")).toBe("crashed");
    expect(readTest(run({ outcome: "native_crash" }), "lua_error")).toBe("crashed");
    expect(readTest(run({ outcome: "lua_error" }), "native_crash")).toBe("crashed");
    expect(readTest(run({ outcome: "clean" }), "lua_error")).toBe("fine");
    expect(readTest(run({ outcome: "closed" }), "lua_error")).toBe("ask");
    expect(readTest(run({ outcome: "unknown" }), "lua_error")).toBe("ask");
    expect(finishedTest([testRun(), run()], "r1")?.run_id).toBe("t1");
    expect(finishedTest([testRun({ ended_at: null }), run()], "r1")).toBeNull();
    expect(finishedTest([run()], "r1")).toBeNull();
    expect(keepOffLabel(copySuspect)).toBe("Pause the fix");
    expect(keepOffLabel({ ...copySuspect, kind: "mod", label: "AI Tweaks" })).toBe("Turn off AI Tweaks");
    expect(testSteps(copySuspect)[1]).toBe('The game starts without the fix "Copy of AI overlay". Nothing in your profile changes.');
  });

  it("reads a test against the crash it tests: a standing load error is not the Lua crash", () => {
    const loadError = { mod_id: "broken", folder: "broken", message: "patch file does not parse", skipped_dependents: [] };
    const report = (over: Partial<PatchReportSummary> = {}): PatchReportSummary => ({
      qm_version: "1.0.0", timestamp: "", profile_id: "p1", run_id: "t1", clean_exit: true, total_patches_applied: 3, total_warnings: 0,
      total_failures: 0, builtin_matches: 0, plan_error: null, plan_warnings: [], load_errors: [loadError], fix_bindings: [],
      launch_config_error: null, dll_degraded: null, ...over,
    });
    // One mod does not load on every run; the game quit cleanly: the Lua crash is gone.
    const standing = run({ outcome: "load_error", crashes: [], report: report() });
    expect(readTest(standing, "lua_error")).toBe("fine");
    expect(readTest(standing, "native_crash")).toBe("fine");
    // Closed from outside, a bad plan, or a DLL panic: it cannot tell.
    expect(readTest(run({ outcome: "load_error", crashes: [], report: report({ clean_exit: false }) }), "lua_error")).toBe("ask");
    expect(readTest(run({ outcome: "load_error", crashes: [], report: report({ plan_error: "bad plan" }) }), "lua_error")).toBe("ask");
    expect(readTest(run({ outcome: "load_error", crashes: ["panic"], report: report() }), "lua_error")).toBe("ask");
    // For a load error, only a load problem counts.
    expect(readTest(standing, "load_error")).toBe("crashed");
    expect(readTest(run({ outcome: "lua_error", report: report({ load_errors: [] }) }), "load_error")).toBe("fine");
    expect(readTest(run({ outcome: "clean", report: null }), "load_error")).toBe("fine");
    expect(readTest(run({ outcome: "native_crash", report: null }), "load_error")).toBe("ask");
  });

  it("a crash in an adjusted copy runs one test without its fix and offers to pause it", async () => {
    const { user, dialog } = await runTest(testRun());
    expect(commands.crashSuspect).toHaveBeenCalledWith("c1");
    expect(commands.trialPreview).toHaveBeenCalledWith(copySuspect.changes);
    await within(dialog).findByText('The fix "Copy of AI overlay" causes the crash: the game ran without problems without it.');
    await user.click(within(dialog).getByRole("button", { name: "Pause the fix" }));
    await waitFor(() => expect(commands.fixSetPaused).toHaveBeenCalledWith("fx_copy", true));
    expect(commands.patchSetEnabled).not.toHaveBeenCalled();
    expect(commands.modSetEnabled).not.toHaveBeenCalled();
  });

  it("says the save is backed up and offers the restore at the end", async () => {
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText(/Your save is backed up before each test/);
    expect(within(dialog).getByRole("list", { name: "Test steps" })).toBeTruthy();
    await within(dialog).findByText(/scripts\/ai\.lua/);

    document.body.innerHTML = "";
    const done = await runTest(testRun({ outcome: "lua_error", message: "copy broke" }));
    await within(done.dialog).findByText('The problem came back without the fix "Copy of AI overlay", so it is not the cause.');
    expect(within(done.dialog).queryByRole("button", { name: "Pause the fix" })).toBeNull();
    await done.user.click(within(done.dialog).getByRole("button", { name: "Restore the save from before the test" }));
    await done.user.click(within(done.dialog).getByRole("button", { name: "Restore save" }));
    await waitFor(() => expect(commands.saveRestore).toHaveBeenCalledWith("slot-a", "bak-1"));
  });

  it("asks when the run cannot tell, and Stop changes nothing", async () => {
    const { user, dialog } = await runTest(testRun({ outcome: "closed" }));
    await within(dialog).findByText("Did the problem happen?");
    await user.click(within(dialog).getByRole("button", { name: "No" }));
    await within(dialog).findByText(/causes the crash/);

    document.body.innerHTML = "";
    const again = await runTest(testRun({ outcome: "unknown" }));
    await again.user.click(await within(again.dialog).findByRole("button", { name: "Stop" }));
    await within(again.dialog).findByText("Stopped. Nothing in your profile changed.");
  });

  it("a test that ran is read from its run even when cleaning up after it failed", async () => {
    const failed: GameStatus = { stage: { stage: "failed", reason: "The game folder could not be restored." }, profile_id: "p1", is_modded: false };
    const { dialog } = await runTest(testRun(), failed);
    await within(dialog).findByText('The fix "Copy of AI overlay" causes the crash: the game ran without problems without it.');
    expect(within(dialog).getByText(/putting the game folder back afterwards failed: The game folder could not be restored\./)).toBeTruthy();
    expect(within(dialog).queryByText(/The test did not run/)).toBeNull();

    // A launch that never ran the game is still "did not run".
    document.body.innerHTML = "";
    const never = await runTest(testRun({ outcome: "unknown", message: "Mud and Blood did not start within 60 seconds." }), {
      ...failed,
      stage: { stage: "failed", reason: "Mud and Blood did not start within 60 seconds." },
    });
    await within(never.dialog).findByText("The test did not run: Mud and Blood did not start within 60 seconds.");
  });

  it("undoing the fix lists what else the undo takes along before it confirms", async () => {
    vi.mocked(commands.fixUndoPreview).mockImplementation(() =>
      ok({ impact: impact(), also_undoes: ["fx_later"], asks: ["You turned the patch back on by hand."] }),
    );
    const { user, dialog } = await runTest(testRun());
    await within(dialog).findByText(/causes the crash/);
    await user.click(within(dialog).getByRole("button", { name: "Undo the fix..." }));
    const also = await within(dialog).findByRole("list", { name: "Also undone" });
    expect(within(also).getByText("fx_later")).toBeTruthy();
    const left = within(dialog).getByRole("list", { name: "Left as it is" });
    expect(within(left).getByText("You turned the patch back on by hand.")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Undo the fix" }));
    await waitFor(() => expect(commands.fixUndo).toHaveBeenCalledWith("fx_copy", true));
  });

  it("a test that would break a file cannot start", async () => {
    vi.mocked(commands.trialPreview).mockImplementation(() => ok(preview({ breaks_file: true, compile_errors_new: ["main.lua"] })));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText(/main\.lua would not compile/);
    expect((within(dialog).getByRole("button", { name: 'Test without the fix "Copy of AI overlay"' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it("shows a refused test inline and stays on the first step", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.gameLaunchTrial).mockImplementation(() => err("io", "Your save could not be backed up, so the test was not started."));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    const start = await within(dialog).findByRole("button", { name: 'Test without the fix "Copy of AI overlay"' });
    await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
    await user.click(start);
    await within(dialog).findByText("Your save could not be backed up, so the test was not started.");
    expect(toasts.items).toHaveLength(0);
    expect(within(dialog).getByRole("list", { name: "Test steps" })).toBeTruthy();
  });

  it("the health card offers Find the cause after a crash", async () => {
    const user = userEvent.setup();
    diagnostics.reset();
    vi.mocked(commands.healthGet).mockImplementation(() => ok({ status: "ready" as const, data: healthReport({ last_run: run() }) }));
    renderWithTooltips(HealthCard);
    await diagnostics.loadHealth();
    const checks = await screen.findByRole("list", { name: "Health checks" });
    await within(checks).findByText("The game stopped with a Lua error: copy broke");
    await user.click(within(checks).getByRole("button", { name: "Find the cause" }));
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText('The crash report names the fix "Copy of AI overlay".');

    game.status = { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: true };
    await waitFor(() => expect((within(checks).getByRole("button", { name: "Find the cause" }) as HTMLButtonElement).disabled).toBe(true));
  });

  it("stays open while a single test runs, so its result is not lost", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.runsList).mockImplementation(() => ok([testRun(), run()]));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    const start = await within(dialog).findByRole("button", { name: 'Test without the fix "Copy of AI overlay"' });
    await waitFor(() => expect((start as HTMLButtonElement).disabled).toBe(false));
    await user.click(start);
    await within(dialog).findByText(/Test running without/);
    game.handle({ type: "game_status_changed", status: { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: true } });
    const closes = within(dialog).getAllByRole("button", { name: "Close" });
    expect(closes.length).toBeGreaterThan(0);
    expect(closes.every((b) => (b as HTMLButtonElement).disabled)).toBe(true);
    await user.keyboard("{Escape}");
    expect(screen.getByRole("dialog", { name: "Find the cause" })).toBeTruthy();
    game.handle({ type: "game_status_changed", status: IDLE });
    await within(dialog).findByText('The fix "Copy of AI overlay" causes the crash: the game ran without problems without it.');
    expect(within(dialog).getAllByRole("button", { name: "Close" }).some((b) => !(b as HTMLButtonElement).disabled)).toBe(true);
  });

  it("a run without a crash report says so, and a load error is not called a crash", async () => {
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run({ crashes: [], outcome: "native_crash", message: null }) });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText("The game left no crash report naming a fix, patch or mod. Search the recent changes to find the cause.");
    expect(within(dialog).getByText("The last run crashed.")).toBeTruthy();
    expect(commands.crashSuspect).not.toHaveBeenCalled();

    document.body.innerHTML = "";
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run({ crashes: [], outcome: "load_error", message: "GCore failed to load" }) });
    const again = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(again).findByText("The last run did not load everything: GCore failed to load");
  });

  it("a test preview that failed can be checked again", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.trialPreview).mockImplementationOnce(() => err("cancelled", "A newer preview replaced this one."));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText("Could not check the test: A newer preview replaced this one.");
    const start = within(dialog).getByRole("button", { name: 'Test without the fix "Copy of AI overlay"' }) as HTMLButtonElement;
    expect(start.disabled).toBe(true);
    await user.click(within(dialog).getByRole("button", { name: "Check again" }));
    await within(dialog).findByText(/scripts\/ai\.lua/);
    expect(commands.trialPreview).toHaveBeenCalledTimes(2);
    await waitFor(() => expect(start.disabled).toBe(false));
  });

  it("a crash that names nothing has nothing to test", async () => {
    vi.mocked(commands.crashSuspect).mockImplementation(() => ok(null));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText("The crash report does not name a fix, patch or mod. Search the recent changes to find the cause.");
    expect(commands.trialPreview).not.toHaveBeenCalled();
    expect(within(dialog).queryByRole("button", { name: /^Test without/ })).toBeNull();
    expect(await within(dialog).findByRole("button", { name: "Search recent changes" })).toBeTruthy();
  });
});

// ---- The search for the cause ----

const fixCandidate = (i: number) => ({
  suspect: { kind: "fix" as const, id: `fx_${i}`, label: `the fix "F${i}"`, name: `F${i}`, changes: { ...NONE, pause_fixes: [`fx_${i}`] } },
  source: "recent_fix" as const,
});

const view = (over: Partial<BisectView> = {}): BisectView => ({
  id: "b1", profile_id: "p1", run_id: "r1", candidates: [0, 1, 2, 3].map(fixCandidate), remaining: [0, 1, 2, 3], trials: [],
  next: { step: 1, left_out: [0, 1], label: 'the fix "F0" and the fix "F1"', changes: { ...NONE, pause_fixes: ["fx_0", "fx_1"] } },
  expected_trials: 2, running: false, ask: false, skipped: 0, end: null, found: null, message: null, save_slot_id: null, save_backup_id: null,
  ...over,
});

const foundView = view({
  remaining: [2], next: null, expected_trials: 2, end: "found", found: 2, save_slot_id: "slot-a", save_backup_id: "bak-0",
  trials: [
    { step: 1, left_out: [0, 1], run_id: "t1", result: "crashed" },
    { step: 2, left_out: [2], run_id: "t2", result: "fine" },
  ],
});

describe("the search for the cause", () => {
  beforeEach(() => {
    vi.mocked(commands.crashSuspect).mockImplementation(() => ok(null));
    vi.mocked(commands.bisectStart).mockImplementation(() => ok(view()));
    vi.mocked(commands.bisectPreview).mockImplementation(() => ok({ bisect: view(), preview: preview() }));
    vi.mocked(commands.bisectLaunch).mockImplementation(() => ok({ stage: { stage: "deploying" }, profile_id: "p1", is_modded: true } as GameStatus));
  });

  it("reads the search for the dialog", () => {
    expect(testCount(view())).toBe("test 1 of about 2");
    expect(testCount(view({ next: { ...view().next!, step: 3 }, expected_trials: 2 }))).toBe("test 3 of about 3");
    expect(foundCandidate(foundView)?.suspect.id).toBe("fx_2");
    expect(foundCandidate(view())).toBeNull();
    expect(remainingLabels(view({ remaining: [1, 3] }))).toEqual(['the fix "F1"', 'the fix "F3"']);
    expect(openSearch({ bisect: view(), note: null }, "p1")?.id).toBe("b1");
    expect(openSearch({ bisect: view(), note: null }, "p2")).toBeNull();
    expect(openSearch({ bisect: foundView, note: null }, "p1")).toBeNull();
    expect(searchEndText(view({ end: "stopped" }))).toBe("Stopped. Nothing in your profile changed.");
    expect(searchEndText(view({ end: "could_not_tell", message: "Two tests could not tell whether the problem happened." }))).toBe(
      "Two tests could not tell whether the problem happened.",
    );
  });

  it("finds the cause and its fix buttons go through the preview", async () => {
    const user = userEvent.setup();
    let current: BisectView = view();
    vi.mocked(commands.bisectGet).mockImplementation(() => ok({ bisect: current, note: null }));
    vi.mocked(commands.bisectGet).mockImplementationOnce(() => ok({ bisect: null, note: null }));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await user.click(await within(dialog).findByRole("button", { name: "Search recent changes" }));
    await waitFor(() => expect(commands.bisectStart).toHaveBeenCalledWith("r1"));
    await within(dialog).findByText('Test 1 of about 2 leaves out the fix "F0" and the fix "F1".');
    expect(within(dialog).getByRole("list", { name: "Search steps" })).toBeTruthy();
    const launch = await within(dialog).findByRole("button", { name: "Launch test 1 of about 2" });
    await waitFor(() => expect((launch as HTMLButtonElement).disabled).toBe(false));

    current = view({ running: true });
    await user.click(launch);
    await waitFor(() => expect(commands.bisectLaunch).toHaveBeenCalledWith(null));
    await within(dialog).findByText(/Test 1 of about 2 is running without/);
    game.handle({ type: "game_status_changed", status: { stage: { stage: "running", pid: 1 }, profile_id: "p1", is_modded: true } });
    current = foundView;
    game.handle({ type: "game_status_changed", status: IDLE });

    await within(dialog).findByText('The fix "F2" causes the crash: the game ran without problems without it.');
    await waitFor(() => expect(commands.trialPreview).toHaveBeenCalledWith(foundView.candidates[2].suspect.changes));
    const pause = within(dialog).getByRole("button", { name: "Pause the fix" });
    await waitFor(() => expect((pause as HTMLButtonElement).disabled).toBe(false));
    await user.click(pause);
    await waitFor(() => expect(commands.fixSetPaused).toHaveBeenCalledWith("fx_2", true));
    expect(commands.patchSetEnabled).not.toHaveBeenCalled();
    expect(within(dialog).getByRole("button", { name: "Restore the save from before the tests" })).toBeTruthy();
  });

  it("a found cause whose preview failed can be checked again", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.bisectStart).mockImplementation(() => ok(foundView));
    vi.mocked(commands.trialPreview).mockImplementationOnce(() => err("conflict", "The patch simulation is still running. Try again in a moment."));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await user.click(await within(dialog).findByRole("button", { name: "Search recent changes" }));
    await within(dialog).findByText("The patch simulation is still running. Try again in a moment.");
    const pause = within(dialog).getByRole("button", { name: "Pause the fix" }) as HTMLButtonElement;
    expect(pause.disabled).toBe(true);
    await user.click(within(dialog).getByRole("button", { name: "Check again" }));
    await waitFor(() => expect(pause.disabled).toBe(false));
    expect(within(dialog).queryByText("The patch simulation is still running. Try again in a moment.")).toBeNull();
    expect(commands.trialPreview).toHaveBeenCalledTimes(2);
  });

  it("asks when a test cannot be read, with Not sure", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.bisectGet).mockImplementation(() => ok({ bisect: view({ ask: true }), note: null }));
    vi.mocked(commands.bisectAnswer).mockImplementation(() =>
      ok(view({ end: "could_not_tell", next: null, message: "Two tests could not tell whether the problem happened." })),
    );
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText("Did the problem happen?");
    await user.click(within(dialog).getByRole("button", { name: "Not sure" }));
    await waitFor(() => expect(commands.bisectAnswer).toHaveBeenCalledWith("unknown"));
    await within(dialog).findByText("Two tests could not tell whether the problem happened.");
    expect(commands.crashSuspect).not.toHaveBeenCalled();
  });

  it("a skipped test is named, and Stop ends the search", async () => {
    const user = userEvent.setup();
    vi.mocked(commands.bisectGet).mockImplementation(() => ok({ bisect: view({ skipped: 1 }), note: null }));
    vi.mocked(commands.bisectPreview).mockImplementation(() => ok({ bisect: view({ skipped: 1 }), preview: preview() }));
    vi.mocked(commands.bisectStop).mockImplementation(() => ok(view({ end: "stopped", next: null })));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText("1 test was skipped because it would stop a file from compiling.");
    await user.click(within(dialog).getByRole("button", { name: "Stop" }));
    await within(dialog).findByText("Stopped. Nothing in your profile changed.");
  });

  it("names what a search tests, and after a search that found nothing offers the mods", async () => {
    const user = userEvent.setup();
    const mod = (id: string) => ({
      suspect: { kind: "mod" as const, id, label: id, name: id, changes: { ...NONE, disable_mods: [id] } },
      source: "mod" as const,
    });
    const patch = { ...fixCandidate(9), source: "crash_file" as const };
    expect(searchSources(view())).toBe("Searching 4 suspects: fixes changed since the last run without problems.");
    expect(searchSources(view({ candidates: [fixCandidate(0), patch] }))).toBe(
      "Searching 2 suspects: fixes changed since the last run without problems and the patches of the file that crashed.",
    );
    expect(searchSources(view({ candidates: [mod("a")] }))).toBe("Searching 1 suspect: every mod in the profile.");
    const ended = view({ candidates: [patch], end: "not_found", next: null, message: "The problem came back without each of them, so none of them is the cause." });
    expect(searchModsNext(ended)).toBe(true);
    expect(searchModsNext({ ...ended, candidates: [mod("a")] })).toBe(false);
    expect(searchModsNext(view())).toBe(false);

    const mods = view({ candidates: [mod("a"), mod("b")], remaining: [0, 1] });
    vi.mocked(commands.bisectStart).mockImplementation(() => ok(mods));
    vi.mocked(commands.bisectStart).mockImplementationOnce(() => ok(ended));
    vi.mocked(commands.bisectPreview).mockImplementation(() => ok({ bisect: mods, preview: preview() }));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await user.click(await within(dialog).findByRole("button", { name: "Search recent changes" }));
    await within(dialog).findByText("The problem came back without each of them, so none of them is the cause.");
    expect(within(dialog).getByText(MODS_NEXT_NOTE)).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Search the mods" }));
    await waitFor(() => expect(commands.bisectStart).toHaveBeenCalledTimes(2));
    await within(dialog).findByText("Searching 2 suspects: every mod in the profile.");
  });

  it("says when a restart ended the last search", async () => {
    const note = "The search for the cause ended when QuarterMaster closed. Start it again if the problem is still there.";
    vi.mocked(commands.bisectGet).mockImplementation(() => ok({ bisect: null, note }));
    renderWithTooltips(SafeLaunchDialog, { open: true, run: run() });
    const dialog = await screen.findByRole("dialog", { name: "Find the cause" });
    await within(dialog).findByText(note);
    expect(await within(dialog).findByRole("button", { name: "Search recent changes" })).toBeTruthy();
  });
});
