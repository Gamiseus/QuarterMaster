import type { CrashReport, HealthReport } from "../../src/lib/bindings";

/** A healthy report: hook installed and matching, idle clean folder. Override what a test needs. */
export function healthReport(overrides: Partial<HealthReport> = {}): HealthReport {
  return {
    dll_present: false,
    is_game_dir_modded: false,
    source_dll_ready: true,
    dll_sha256: null,
    source_dll_sha256: "a".repeat(64),
    dll_matches_build: false,
    dll_is_known: false,
    game_running_pid: null,
    game_update_detected: null,
    overwrite_files: [],
    steam_cloud_warning: null,
    save_overrides: [],
    patch_report: null,
    patch_report_error: null,
    recent_logs: [],
    last_run: null,
    test_plan: null,
    ...overrides,
  } as HealthReport;
}

export function crash(id: string, overrides: Partial<CrashReport> = {}): CrashReport {
  return {
    id,
    timestamp: "2026-11-02T21:14:00+00:00[UTC]",
    crash_kind: "lua_error",
    error_message: "attempt to index a nil value",
    traceback: "",
    crashing_file: "scripts/ui/hud.lua",
    crashing_line: 41,
    suspected_mod_id: null,
    suspected_patch_id: null,
    suspected_patch_name: null,
    code_snippet: [],
    active_profile_id: "p1",
    active_mods: {},
    ...overrides,
  };
}
