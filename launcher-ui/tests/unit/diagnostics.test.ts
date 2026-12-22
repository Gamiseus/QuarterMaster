import { beforeEach, describe, expect, it, vi } from "vitest";
import type { PatchReportSummary, RunEntry } from "../../src/lib/bindings";
import { crash, healthReport } from "./diag-fixtures";

const ok = <T>(data: T) => Promise.resolve({ status: "ok" as const, data });

vi.mock("../../src/lib/bindings", () => ({
  commands: {
    healthGet: vi.fn(),
    crashesList: vi.fn(),
    logsTail: vi.fn(),
  },
}));

import { commands } from "../../src/lib/bindings";
import { isAtBottom } from "../../src/lib/diagnostics/autoscroll";
import { canRepairDll, canRestoreClean, exitCodeText, healthRows, lastRunRows } from "../../src/lib/diagnostics/health";
import { diagnostics } from "../../src/lib/stores/diagnostics.svelte";
import { LOG_CAP, logs } from "../../src/lib/stores/logs.svelte";

const row = (rows: ReturnType<typeof healthRows>, label: string) => rows.find((r) => r.label === label);

beforeEach(() => {
  vi.clearAllMocks();
  logs.reset();
  diagnostics.reset();
});

describe("health rows", () => {
  it("shows what the game reported in its last run", () => {
    const report = {
      qm_version: "1.0.0", timestamp: "", profile_id: "p", total_patches_applied: 0, total_warnings: 0, total_failures: 0, builtin_matches: 0, records: [],
      plan_error: "load-order.json is invalid: missing field `profile_id`",
      plan_warnings: [],
      load_errors: [{ mod_id: "gcore", folder: "gcore", message: "bad", skipped_dependents: [] }],
      fix_bindings: [{ fix_id: "fx_1", key: "glue:g", detail: "Waiting for core: the adjusted copy 'Copy' is skipped while core is off", status: { state: "waiting" as const, mods: ["core"] } }],
      launch_config_error: null,
    };
    const rows = healthRows(healthReport({ patch_report: report }), false, null);
    expect(row(rows, "Last run: load order")).toEqual({
      label: "Last run: load order",
      tone: "danger",
      detail: "The game started with no mods. load-order.json is invalid: missing field `profile_id`",
    });
    expect(row(rows, "Last run: mods")).toMatchObject({ tone: "danger", detail: "1 mod could not be loaded and was skipped: gcore." });
    expect(row(rows, "Last run: adjusted copies")?.detail).toBe("Waiting for core: the adjusted copy 'Copy' is skipped while core is off.");
    const warned = healthRows(healthReport({ patch_report: { ...report, plan_error: null, load_errors: [], fix_bindings: [], plan_warnings: ["a", "b"] } }), false, null);
    expect(row(warned, "Last run: load order")).toMatchObject({ tone: "warn", detail: "The game skipped 2 entries of the load order file. a" });
    expect(row(warned, "Last run: mods")).toBeUndefined();
  });

  describe("last run of another profile", () => {
    const lastRun = (profile_id: string | null) => ({
      qm_version: "1.0.0", timestamp: "", profile_id, total_patches_applied: 0, total_warnings: 0, total_failures: 0, builtin_matches: 0, records: [],
      plan_error: "load-order.json is invalid",
      plan_warnings: [],
      load_errors: [{ mod_id: "gcore", folder: "gcore", message: "bad", skipped_dependents: [] }],
      fix_bindings: [],
      launch_config_error: null,
    });
    const NAMES: Record<string, string> = { p: "Main", q: "Hard mode" };
    const names = (id: string) => NAMES[id];

    it("shows the rows when the run used the active profile", () => {
      const rows = healthRows(healthReport({ patch_report: lastRun("p") }), false, "p", names);
      expect(row(rows, "Last run: load order")?.tone).toBe("danger");
      expect(row(rows, "Last run: mods")?.tone).toBe("danger");
      expect(row(rows, "Last run")).toBeUndefined();
    });

    it("shows one neutral row naming the other profile", () => {
      const rows = healthRows(healthReport({ patch_report: lastRun("q") }), false, "p", names);
      expect(rows.filter((r) => r.label.startsWith("Last run"))).toEqual([
        { label: "Last run", tone: "neutral", detail: 'The last run used the profile "Hard mode".' },
      ]);
      // An unknown profile (deleted since) is named by its id.
      expect(lastRunRows(healthReport({ patch_report: lastRun("gone") }), "p", names)).toEqual([
        { label: "Last run", tone: "neutral", detail: 'The last run used the profile "gone".' },
      ]);
    });

    it("keeps the rows when the run has no profile id", () => {
      const rows = healthRows(healthReport({ patch_report: lastRun(null) }), false, "p", names);
      expect(row(rows, "Last run: load order")).toEqual({
        label: "Last run: load order",
        tone: "danger",
        detail: "The game started with no mods. load-order.json is invalid",
      });
      expect(row(rows, "Last run")).toBeUndefined();
      // Before the profiles load there is no active id; the rows stay.
      expect(row(healthRows(healthReport({ patch_report: lastRun("q") }), false, null), "Last run: mods")?.tone).toBe("danger");
    });
  });

  describe("handshake files", () => {
    const run = (launch_config_error: string | null) => ({
      qm_version: "1.0.0", timestamp: "", profile_id: null, total_patches_applied: 0, total_warnings: 0, total_failures: 0, builtin_matches: 0, records: [],
      plan_error: null,
      plan_warnings: [],
      load_errors: [],
      fix_bindings: [],
      launch_config_error,
    });

    it("shows a launch config the game could not read", () => {
      const error = "launch-config.json is not valid: EOF while parsing an object at line 1 column 1";
      const rows = healthRows(healthReport({ patch_report: run(error) }), false, "p");
      expect(row(rows, "Last run: launch settings")).toEqual({
        label: "Last run: launch settings",
        tone: "danger",
        detail: `The game started with no mods and its default save folder. ${error}`,
      });
      expect(row(healthRows(healthReport({ patch_report: run(null) }), false, "p"), "Last run: launch settings")).toBeUndefined();
    });

    it("shows a last-run report that could not be read", () => {
      const error = "patch-report.json is not valid: expected value at line 1 column 1";
      const rows = healthRows(healthReport({ patch_report: null, patch_report_error: error }), false, "p");
      expect(row(rows, "Last run: report")).toEqual({
        label: "Last run: report",
        tone: "warn",
        detail: `The last run's report could not be read: ${error}`,
      });
      expect(healthRows(healthReport({ patch_report: null, patch_report_error: null }), false, "p").some((r) => r.label.startsWith("Last run"))).toBe(false);
    });
  });

  describe("run log", () => {
    const summary = (over: Partial<PatchReportSummary> = {}): PatchReportSummary => ({
      qm_version: "1.0.0", timestamp: "", profile_id: "p", run_id: "r1", clean_exit: false,
      total_patches_applied: 0, total_warnings: 0, total_failures: 0, builtin_matches: 0,
      plan_error: null, plan_warnings: [], load_errors: [], fix_bindings: [], launch_config_error: null, dll_degraded: null,
      ...over,
    });
    const run = (over: Partial<RunEntry> = {}): RunEntry => ({
      run_id: "r1", started_at: "2026-11-09T10:00:00Z", ended_at: "2026-11-09T10:30:00Z", exit_code: 0, plan_stamp: null,
      mods: [], active_fixes: [], report: null, crashes: [], outcome: "clean", message: null, trial: null,
      ...over,
    });
    const lastRun = (r: RunEntry) => row(healthRows(healthReport({ last_run: r }), false, "p"), "Last run");

    it("says how the last run ended", () => {
      expect(lastRun(run())).toEqual({ label: "Last run", tone: "ok", detail: "The game closed normally." });
      expect(lastRun(run({ outcome: "closed" }))).toMatchObject({ tone: "neutral", detail: "The game closed without its normal quit." });
      expect(lastRun(run({ outcome: "lua_error", message: "attempt to index a nil value" }))).toEqual({
        label: "Last run",
        tone: "danger",
        detail: "The game stopped with a Lua error: attempt to index a nil value",
        action: "find_cause",
      });
      expect(lastRun(run({ outcome: "load_error", message: "gcore: bad mod.json" }))?.detail).toBe("The game did not load everything: gcore: bad mod.json");
      expect(lastRun(run({ outcome: "native_crash", exit_code: 0xc0000005 }))).toMatchObject({
        tone: "danger",
        detail: "The game crashed (exit code 0xC0000005).",
      });
      expect(lastRun(run({ outcome: "native_crash", exit_code: null }))?.detail).toBe("The game crashed.");
      expect(lastRun(run({ outcome: "unknown", message: "Mud and Blood did not start within 60 seconds." }))).toMatchObject({
        tone: "neutral",
        detail: "Could not tell how the game closed. Mud and Blood did not start within 60 seconds.",
      });
      expect(lastRun(run({ outcome: "unknown", ended_at: null }))?.detail).toBe("Not finished yet.");
      // Only a crash offers "Find the cause".
      expect(lastRun(run({ outcome: "native_crash" }))?.action).toBe("find_cause");
      expect(lastRun(run({ outcome: "load_error" }))?.action).toBe("find_cause");
      for (const outcome of ["clean", "closed", "unknown"] as const) expect(lastRun(run({ outcome }))?.action).toBeUndefined();
      expect(lastRun(run({ outcome: "lua_error", ended_at: null }))?.action).toBeUndefined();
      expect(exitCodeText(1)).toBe("1");
    });

    it("keeps the report rows after the game folder is clean", () => {
      const r = run({ outcome: "load_error", report: summary({ load_errors: [{ mod_id: "gcore", folder: "gcore", message: "bad", skipped_dependents: [] }] }) });
      const rows = healthRows(healthReport({ patch_report: null, last_run: r }), false, "p");
      expect(rows.filter((x) => x.label.startsWith("Last run")).map((x) => x.label)).toEqual(["Last run", "Last run: mods"]);
      expect(row(rows, "Last run: mods")?.detail).toBe("1 mod could not be loaded and was skipped: gcore.");
    });

    it("prefers the game folder's report while it is there", () => {
      const live = { ...summary({ plan_error: "load-order.json is invalid" }), records: [] };
      const r = run({ report: summary({ plan_warnings: ["old"] }) });
      const rows = lastRunRows(healthReport({ patch_report: live, last_run: r }), "p");
      expect(rows.map((x) => x.label)).toEqual(["Last run", "Last run: load order"]);
      expect(rows[1].tone).toBe("danger");
    });

    it("shows the active profile's run, not another profile's report", () => {
      const other = { ...summary({ profile_id: "q", plan_error: "broken" }), records: [] };
      const rows = lastRunRows(healthReport({ patch_report: other, last_run: run() }), "p", () => "Hard mode");
      expect(rows).toEqual([{ label: "Last run", tone: "ok", detail: "The game closed normally." }]);
    });
  });

  it("idle_clean_folder_is_ok", () => {
    const rows = healthRows(healthReport(), false, null);
    expect(rows.map((r) => r.label)).toEqual(["Game hook", "Game folder", "Game update", "Steam Cloud", "Overwrite files"]);
    expect(row(rows, "Game folder")).toEqual({ label: "Game folder", tone: "ok", detail: "Clean. QuarterMaster sets it up at launch." });
    expect(row(rows, "Game hook")?.tone).toBe("neutral");
    expect(rows.filter((r) => r.label !== "Game hook").every((r) => r.tone === "ok")).toBe(true);
  });

  it("says a test run's plan is staged until the profile's own is back", () => {
    const trial = healthReport({ test_plan: { label: 'the fix "Copy"', staged_at: "2026-11-09T10:00:00Z" } });
    expect(row(healthRows(trial, true, null), "Test plan")).toEqual({
      label: "Test plan",
      tone: "neutral",
      detail: 'The plan of the test without the fix "Copy" is staged. Your own plan is staged again when the game closes.',
    });
    expect(row(healthRows(trial, false, null), "Test plan")).toEqual({
      label: "Test plan",
      tone: "warn",
      detail: 'The plan of the test without the fix "Copy" is staged. Your own plan is staged again at the next launch.',
    });
    const noMods = healthReport({ test_plan: { label: null, staged_at: "" } });
    expect(row(healthRows(noMods, false, null), "Test plan")?.detail).toBe(
      "The plan of the run without mods is staged. Your own plan is staged again at the next launch.",
    );
    expect(row(healthRows(healthReport(), false, null), "Test plan")).toBeUndefined();
  });

  it("flags a folder left modded, a game update, Steam Cloud and overwrite files", () => {
    const rows = healthRows(
      healthReport({
        is_game_dir_modded: true,
        dll_present: true,
        dll_is_known: true,
        dll_matches_build: true,
        game_update_detected: { previous_sha256: "a", current_sha256: "b" },
        steam_cloud_warning: "Steam Cloud may overwrite your save slots.",
        overwrite_files: ["scripts/a.lua", "scripts/b.lua"],
      }),
      false,
      null,
    );
    expect(row(rows, "Game folder")?.tone).toBe("warn");
    expect(row(rows, "Game update")?.tone).toBe("warn");
    expect(row(rows, "Steam Cloud")).toMatchObject({ tone: "warn", detail: "Steam Cloud may overwrite your save slots." });
    expect(row(rows, "Overwrite files")).toMatchObject({
      tone: "warn",
      detail: "2 files in the overwrite folder: files the game or a mod wrote into the active profile's Mods folder.",
      action: "clear_overwrite",
    });
    expect(row(rows, "Game update")?.action).toBe("acknowledge_update");
    // Modded while the game runs is expected.
    expect(row(healthRows(healthReport({ is_game_dir_modded: true, dll_present: true }), true, null), "Game folder")?.tone).toBe("ok");
  });

  it("flags a foreign or mismatched hook DLL", () => {
    expect(row(healthRows(healthReport({ dll_present: true, dll_is_known: false }), false, null), "Game hook")?.tone).toBe("danger");
    expect(row(healthRows(healthReport({ dll_present: true, dll_is_known: true }), false, null), "Game hook")?.tone).toBe("warn");
    const good = healthReport({ dll_present: true, dll_is_known: true, dll_matches_build: true });
    expect(row(healthRows(good, false, null), "Game hook")?.tone).toBe("ok");
  });

  it("repair_needs_known_mismatched_dll", () => {
    const mismatched = healthReport({ dll_present: true, dll_is_known: true, dll_matches_build: false });
    expect(canRepairDll(mismatched, false)).toBe(true);
    expect(canRepairDll(mismatched, true)).toBe(false);
    expect(canRepairDll({ ...mismatched, dll_is_known: false }, false)).toBe(false);
    expect(canRepairDll({ ...mismatched, dll_matches_build: true }, false)).toBe(false);
    expect(canRepairDll({ ...mismatched, source_dll_ready: false }, false)).toBe(false);
    expect(canRepairDll({ ...mismatched, dll_present: false }, false)).toBe(false);
    expect(canRestoreClean(healthReport(), false)).toBe(false);
    expect(canRestoreClean(healthReport({ is_game_dir_modded: true }), false)).toBe(true);
    expect(canRestoreClean(healthReport({ dll_present: true }), false)).toBe(true);
    expect(canRestoreClean(healthReport({ dll_present: true }), true)).toBe(false);
  });
});

describe("logs store", () => {
  it("logs_seed_merges_buffered_events", async () => {
    let seed!: (v: unknown) => void;
    vi.mocked(commands.logsTail).mockImplementation(() => new Promise((r) => (seed = r)) as never);
    const loading = logs.load("runtime");
    logs.handle({ type: "log_line", source: "runtime", line: "live 1" });
    logs.handle({ type: "log_line", source: "launcher", line: "other source" });
    seed({ status: "ok", data: ["old 1", "old 2"] });
    await loading;
    expect(commands.logsTail).toHaveBeenCalledWith("runtime", 500);
    expect(logs.lines.runtime.map((l) => l.line)).toEqual(["old 1", "old 2", "live 1"]);
    expect(logs.lines.launcher.map((l) => l.line)).toEqual(["other source"]);
    logs.handle({ type: "log_line", source: "runtime", line: "live 2" });
    expect(logs.lines.runtime.at(-1)?.line).toBe("live 2");
  });

  it("a launcher line reported after the seed read it is not shown twice", async () => {
    let seed!: (v: unknown) => void;
    vi.mocked(commands.logsTail).mockImplementation(() => new Promise((r) => (seed = r)) as never);
    const loading = logs.load("launcher");
    logs.handle({ type: "log_line", source: "launcher", line: "t1 a" });
    logs.handle({ type: "log_line", source: "launcher", line: "t3 c" });
    seed({ status: "ok", data: ["t1 a", "t2 b"] });
    await loading;
    logs.handle({ type: "log_line", source: "launcher", line: "t2 b" });
    logs.handle({ type: "log_line", source: "launcher", line: "t4 d" });
    expect(logs.lines.launcher.map((l) => l.line)).toEqual(["t1 a", "t2 b", "t3 c", "t4 d"]);
  });

  it("logs_cap_per_source", () => {
    for (let i = 0; i < LOG_CAP + 25; i++) logs.handle({ type: "log_line", source: "launcher", line: `l${i}` });
    logs.handle({ type: "log_line", source: "runtime", line: "r" });
    expect(LOG_CAP).toBe(1000);
    expect(logs.lines.launcher).toHaveLength(LOG_CAP);
    expect(logs.lines.launcher[0].line).toBe("l25");
    expect(logs.lines.runtime).toHaveLength(1);
    logs.clear("launcher");
    expect(logs.lines.launcher).toHaveLength(0);
    expect(logs.lines.runtime).toHaveLength(1);
  });

  it("reseeds the game logs when the profile changes", async () => {
    vi.mocked(commands.logsTail).mockImplementation(() => ok(["seed"]));
    await logs.load("runtime");
    await logs.load("launcher");
    vi.mocked(commands.logsTail).mockClear();
    logs.handle({ type: "invalidated", scope: "profiles" });
    await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(commands.logsTail).mock.calls.map((c) => c[0])).toEqual(["runtime"]);
  });
});

describe("diagnostics store", () => {
  it("store_reacts_to_health_and_crashes_only", async () => {
    vi.mocked(commands.healthGet).mockImplementation(() => ok({ status: "ready" as const, data: healthReport() }));
    vi.mocked(commands.crashesList).mockImplementation(() => ok([crash("c1")]));
    diagnostics.handle({ type: "invalidated", scope: "health" });
    diagnostics.handle({ type: "invalidated", scope: "crashes" });
    diagnostics.handle({ type: "invalidated", scope: "mods" });
    diagnostics.handle({ type: "invalidated", scope: "saves" });
    await new Promise((r) => setTimeout(r, 0));
    expect(commands.healthGet).toHaveBeenCalledTimes(1);
    expect(commands.crashesList).toHaveBeenCalledTimes(1);
    expect(diagnostics.crashes?.map((c) => c.id)).toEqual(["c1"]);
  });

  it("diagnostics_store_drops_stale_health", async () => {
    let first!: (v: unknown) => void;
    vi.mocked(commands.healthGet)
      .mockImplementationOnce(() => new Promise((r) => (first = r)) as never)
      .mockImplementationOnce(() => ok({ status: "ready" as const, data: healthReport({ dll_present: true }) }));
    const slow = diagnostics.loadHealth();
    await diagnostics.loadHealth();
    first({ status: "ok", data: { status: "ready", data: healthReport({ dll_present: false }) } });
    await slow;
    expect(diagnostics.health).toMatchObject({ status: "ready", data: { dll_present: true } });
  });
});

describe("autoscroll", () => {
  it("autoscroll_stops_when_user_scrolls_up", () => {
    expect(isAtBottom({ scrollTop: 600, scrollHeight: 1000, clientHeight: 400 })).toBe(true);
    expect(isAtBottom({ scrollTop: 590, scrollHeight: 1000, clientHeight: 400 })).toBe(true);
    expect(isAtBottom({ scrollTop: 300, scrollHeight: 1000, clientHeight: 400 })).toBe(false);
    expect(isAtBottom({ scrollTop: 0, scrollHeight: 300, clientHeight: 400 })).toBe(true);
  });
});
