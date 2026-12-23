import type { FixBinding, HealthPatchReport, HealthReport, RunEntry, StagedTestPlan } from "../bindings";
import { qm, t } from "../i18n.svelte";

export type HealthTone = "ok" | "warn" | "danger" | "neutral";

/** A fix offered on the row itself. */
export type HealthAction = "clear_overwrite" | "acknowledge_update" | "find_cause" | "move_save_files";

export interface HealthRow {
  label: string;
  tone: HealthTone;
  detail: string;
  action?: HealthAction;
}

function hookRow(r: HealthReport): HealthRow {
  const label = t("health.hook");
  if (!r.source_dll_ready) {
    return { label, tone: "danger", detail: t("health.hook_source_missing") };
  }
  if (!r.dll_present) return { label, tone: "neutral", detail: t("health.hook_absent") };
  if (!r.dll_is_known) {
    return { label, tone: "danger", detail: t("health.hook_foreign") };
  }
  if (!r.dll_matches_build) {
    return { label, tone: "warn", detail: t("health.hook_other_build") };
  }
  return { label, tone: "ok", detail: t("health.hook_ok") };
}

function folderRow(r: HealthReport, busy: boolean): HealthRow {
  const label = t("health.folder");
  if (!r.is_game_dir_modded) return { label, tone: "ok", detail: t("health.folder_clean") };
  if (busy) return { label, tone: "ok", detail: t("health.folder_running") };
  return { label, tone: "warn", detail: t("health.folder_left") };
}

/** A test run's plan is staged in place of the profile's own (D68), until the game is closed. */
export function testPlanRow(plan: StagedTestPlan, busy: boolean): HealthRow {
  const what = plan.label ? t("health.plan_test", { name: qm(plan.label) }) : t("health.plan_no_mods");
  if (busy) return { label: t("health.test_plan"), tone: "neutral", detail: `${what} ${t("health.plan_back_close")}` };
  return { label: t("health.test_plan"), tone: "warn", detail: `${what} ${t("health.plan_back_launch")}` };
}

/** "Waiting for core: the adjusted copy 'X' is skipped while core is off." for each waiting fix. */
export function waitingNotes(bindings: FixBinding[]): string[] {
  return bindings
    .filter((b) => b.status.state === "waiting")
    .map((b) => qm(b.detail))
    .map((d) => (d.endsWith(".") ? d : `${d}.`));
}

/** Looks up a profile's display name by id. */
export type ProfileNameOf = (id: string) => string | undefined;

/** What the last-run rows read from a report: the game folder's report and the run log's copy both have it. */
type RunReport = Pick<HealthPatchReport, "launch_config_error" | "plan_error" | "plan_warnings" | "load_errors" | "fix_bindings"> &
  Partial<Pick<HealthPatchReport, "runtime_warnings" | "runtime_warnings_dropped" | "load_warnings" | "language">>;

/** What went wrong with the game's language, or turned achievements off in a run without mods. Null when nothing did. */
export function languageRow(p: RunReport): HealthRow | null {
  const l = p.language;
  if (!l) return null;
  const label = t("health.language");
  if (l.error) return { label, tone: "warn", detail: `${t("health.language_english")} ${qm(l.error)}` };
  const off = l.achievements_off ?? [];
  if (off.length > 0) return { label, tone: "warn", detail: `${t("health.achievements_off")} ${off.map((o) => qm(o)).join(" ")}` };
  const left = l.left_out ?? [];
  if (left.length > 0) return { label, tone: "neutral", detail: t("languages.left_out", { count: left.length, text: qm(left[0]) }) };
  return null;
}

/**
 * Problems in the mods' files when the game loaded them: a faction left out comes first. Null
 * when there are none.
 */
export function loadWarningsRow(p: RunReport): HealthRow | null {
  const notes = p.load_warnings ?? [];
  if (notes.length === 0) return null;
  const refused = notes.filter((n) => n.includes("was not loaded because of errors"));
  const rest = notes.filter((n) => !refused.includes(n));
  const first = rest[0] ? " " + t("health.the_first", { text: qm(rest[0]) }) : "";
  const lead = refused.length > 0 ? `${refused.map((n) => qm(n)).map((n) => (n.endsWith(".") ? n : `${n}.`)).join(" ")} ` : "";
  return {
    label: t("health.last_mod_files"),
    tone: refused.length > 0 ? "danger" : "warn",
    detail: `${lead}${t("health.file_problems", { count: notes.length - refused.length })}${first}`,
  };
}

/**
 * What QuarterMaster's Lua code warned about while the game ran, by mod: "3 warnings while the
 * game ran: 2 about example_mod, 1 with no mod named. The first: ...". Null without warnings.
 */
export function runtimeWarningsText(p: RunReport, modName: (id: string) => string = (id) => id): string | null {
  const list = p.runtime_warnings ?? [];
  const total = list.length + (p.runtime_warnings_dropped ?? 0);
  if (total === 0) return null;
  const by = new Map<string, number>();
  for (const w of list) by.set(w.mod_id ?? "", (by.get(w.mod_id ?? "") ?? 0) + 1);
  const parts = [...by.entries()]
    .sort((a, b) => b[1] - a[1])
    .map(([m, n]) => (m ? t("health.n_about", { n, mod: modName(m) }) : t("health.n_no_mod", { n })));
  if ((p.runtime_warnings_dropped ?? 0) > 0) parts.push(t("health.n_not_kept", { n: p.runtime_warnings_dropped }));
  const first = list[0] ? " " + t("health.the_first", { text: `[${list[0].area}] ${qm(list[0].text)}` }) : "";
  return `${t("health.logged", { count: total, parts: parts.join(", ") })}${first} ${t("health.log_has_all")}`;
}

/** Exit codes from 0x80000000 up are Windows status codes, shown in hex. */
export function exitCodeText(code: number): string {
  return code >= 0x80000000 ? `0x${code.toString(16).toUpperCase()}` : String(code);
}

/** A run that ended like this offers "Find the cause" (D68). */
export function runCrashed(run: RunEntry): boolean {
  return run.ended_at !== null && (run.outcome === "lua_error" || run.outcome === "load_error" || run.outcome === "native_crash");
}

/** How the profile's last run ended, from its run log entry (D67). A crash offers "Find the cause" (D68). */
export function runOutcomeRow(run: RunEntry): HealthRow {
  const row = outcomeRow(run);
  const label = run.trial?.diagnostics ? t("health.diagnostic_run") : t("health.test_without", { name: qm(run.trial?.label) });
  const test = run.trial ? { ...row, detail: `${label} ${row.detail}` } : row;
  return runCrashed(run) ? { ...test, action: "find_cause" } : test;
}

function outcomeRow(run: RunEntry): HealthRow {
  const label = t("health.last_run");
  if (run.ended_at === null) return { label, tone: "neutral", detail: t("health.not_finished") };
  switch (run.outcome) {
    case "clean":
      return { label, tone: "ok", detail: t("health.closed_normally") };
    case "closed":
      return { label, tone: "neutral", detail: t("health.closed_other") };
    case "lua_error":
      return { label, tone: "danger", detail: run.message ? t("health.lua_error_msg", { message: run.message }) : t("health.lua_error") };
    case "load_error":
      return { label, tone: "danger", detail: run.message ? t("health.load_error_msg", { message: qm(run.message) }) : t("health.load_error") };
    case "native_crash":
      return {
        label,
        tone: "danger",
        detail: run.exit_code === null ? t("health.crashed") : t("health.crashed_code", { code: exitCodeText(run.exit_code) }),
      };
    case "unknown":
      return { label, tone: "neutral", detail: run.message ? `${t("health.unknown")} ${qm(run.message)}` : t("health.unknown") };
  }
}

/**
 * How the active profile's last run went and what the game reported about its plan and mods.
 * The report is the game folder's patch-report.json while it is there, else the copy in the
 * profile's run log (`last_run`, D72), which outlives the game folder. A game folder report of
 * another profile gives one neutral row when the active profile has no run of its own. A null
 * `profile_id` on either side keeps the rows, so a plan error the game could not tie to a profile
 * still shows. A game folder report that cannot be read gives one row, whatever the profile.
 */
export function lastRunRows(r: HealthReport, activeId: string | null, nameOf: ProfileNameOf = () => undefined): HealthRow[] {
  const live = r.patch_report;
  const run = r.last_run;
  const otherProfile = live !== null && live.profile_id !== null && activeId !== null && live.profile_id !== activeId;
  if (live && otherProfile && !run) {
    const id = live.profile_id ?? "";
    const name = nameOf(id) ?? id;
    return [{ label: t("health.last_run"), tone: "neutral", detail: t("health.other_profile", { name }) }];
  }
  const rows: HealthRow[] = run ? [runOutcomeRow(run)] : [];
  if (!live && r.patch_report_error) {
    rows.push({ label: t("health.last_report"), tone: "warn", detail: t("health.report_unreadable", { error: qm(r.patch_report_error) }) });
  }
  const p: RunReport | null = live && !otherProfile ? live : (run?.report ?? null);
  if (!p) return rows;
  if (p.launch_config_error) {
    rows.push({
      label: t("health.last_launch_settings"),
      tone: "danger",
      detail: `${t("health.no_mods_default_saves")} ${qm(p.launch_config_error)}`,
    });
  }
  if (p.plan_error) {
    rows.push({ label: t("health.last_load_order"), tone: "danger", detail: `${t("health.no_mods")} ${qm(p.plan_error)}` });
  } else if (p.plan_warnings.length > 0) {
    rows.push({
      label: t("health.last_load_order"),
      tone: "warn",
      detail: `${t("health.skipped_entries", { count: p.plan_warnings.length })} ${qm(p.plan_warnings[0])}`,
    });
  }
  if (p.load_errors.length > 0) {
    const names = p.load_errors.map((e) => e.mod_id || e.folder).join(", ");
    rows.push({
      label: t("health.last_mods"),
      tone: "danger",
      detail: t("health.mods_skipped", { count: p.load_errors.length, mods: names }),
    });
  }
  const loadRow = loadWarningsRow(p);
  if (loadRow) rows.push(loadRow);
  const warned = runtimeWarningsText(p);
  if (warned) rows.push({ label: t("health.last_warnings"), tone: "warn", detail: warned });
  const spoken = languageRow(p);
  if (spoken) rows.push(spoken);
  const waiting = waitingNotes(p.fix_bindings);
  if (waiting.length > 0) {
    rows.push({ label: t("health.last_copies"), tone: "neutral", detail: waiting.join(" ") });
  }
  return rows;
}

/**
 * The health card's rows, in display order. `busy` means the game is starting, running or closing.
 * The last-run rows show only for `activeProfileId` (see `lastRunRows`).
 */
export function healthRows(
  r: HealthReport,
  busy: boolean,
  activeProfileId: string | null,
  nameOf: ProfileNameOf = () => undefined,
): HealthRow[] {
  const files = r.overwrite_files.length;
  return [
    hookRow(r),
    folderRow(r, busy),
    r.game_update_detected
      ? {
          label: t("health.game_update"),
          tone: "warn",
          detail: t("health.game_changed"),
          action: "acknowledge_update",
        }
      : { label: t("health.game_update"), tone: "ok", detail: t("health.game_same") },
    r.steam_cloud_warning
      ? { label: t("health.steam_cloud"), tone: "warn", detail: qm(r.steam_cloud_warning) }
      : { label: t("health.steam_cloud"), tone: "ok", detail: t("health.no_conflict") },
    files > 0
      ? {
          label: t("diagnostics.health_card.overwrite_files"),
          tone: "warn",
          detail: t("health.overwrite", { count: files }),
          action: "clear_overwrite",
        }
      : { label: t("diagnostics.health_card.overwrite_files"), tone: "ok", detail: t("common.none_dot") },
    ...(r.save_overrides.length > 0
      ? [
          {
            label: t("health.save_folder"),
            tone: "warn" as const,
            detail: t("health.save_files", { count: r.save_overrides.length }),
            action: "move_save_files" as const,
          },
        ]
      : []),
    ...(r.test_plan ? [testPlanRow(r.test_plan, busy)] : []),
    ...lastRunRows(r, activeProfileId, nameOf),
  ];
}

/** Repair replaces a QuarterMaster DLL from another build; a foreign DLL is never touched. */
export function canRepairDll(r: HealthReport, busy: boolean): boolean {
  return r.dll_present && !r.dll_matches_build && r.dll_is_known && r.source_dll_ready && !busy;
}

export function canRestoreClean(r: HealthReport, busy: boolean): boolean {
  return (r.is_game_dir_modded || r.dll_present) && !busy;
}
