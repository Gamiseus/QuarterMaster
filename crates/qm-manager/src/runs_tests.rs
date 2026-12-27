use super::*;
use std::collections::HashMap;

const START: &str = "2026-11-09T10:00:00Z";

fn at(s: &str) -> Timestamp {
    Timestamp::parse(s).unwrap()
}

fn entry(run_id: &str) -> RunEntry {
    RunEntry {
        run_id: run_id.into(),
        started_at: START.into(),
        ..RunEntry::default()
    }
}

fn report(run_id: Option<&str>, profile: Option<&str>, timestamp: &str) -> PatchReportSummary {
    PatchReportSummary {
        run_id: run_id.map(str::to_string),
        profile_id: profile.map(str::to_string),
        timestamp: timestamp.into(),
        ..PatchReportSummary::default()
    }
}

fn crash(id: &str, run_id: Option<&str>, profile: Option<&str>, timestamp: &str) -> CrashReport {
    CrashReport {
        id: id.into(),
        timestamp: timestamp.into(),
        crash_kind: "lua_runtime".into(),
        error_message: format!("{id} failed"),
        traceback: String::new(),
        crashing_file: None,
        crashing_line: None,
        suspected_mod_id: None,
        suspected_patch_id: None,
        suspected_patch_name: None,
        code_snippet: Vec::new(),
        active_profile_id: profile.map(str::to_string),
        active_mods: HashMap::new(),
        run_id: run_id.map(str::to_string),
        suspected_fix_ids: Vec::new(),
        suspected_adjusted_copy: false,
        ..CrashReport::default()
    }
}

fn finish(
    e: &mut RunEntry,
    reports: &[PatchReportSummary],
    crashes: &[CrashReport],
    exit: Option<u32>,
) {
    finish_entry(
        e,
        "p",
        reports,
        crashes,
        exit,
        at("2026-11-09T10:30:00Z"),
        None,
    );
}

#[test]
fn a_crash_report_with_the_run_id_gives_lua_error() {
    let mut e = entry("r1");
    // The time does not matter when the run id matches.
    let c = crash("c1", Some("r1"), Some("p"), "2026-11-09T12:00:00Z");
    let other = crash("c2", Some("r0"), Some("p"), "2026-11-09T10:10:00Z");
    finish(
        &mut e,
        &[report(Some("r1"), Some("p"), START)],
        &[c, other],
        Some(0),
    );
    assert_eq!(e.outcome, RunOutcome::LuaError);
    assert_eq!(e.crashes, vec!["c1".to_string()]);
    assert_eq!(e.message.as_deref(), Some("c1 failed"));
}

#[test]
fn a_non_zero_exit_without_a_report_is_a_native_crash() {
    let mut e = entry("r1");
    finish(&mut e, &[], &[], Some(0xC000_0005));
    assert_eq!(e.outcome, RunOutcome::NativeCrash);
    assert_eq!(e.report, None);
    // A report of another run is not this run's.
    let mut e = entry("r1");
    let old = PatchReportSummary {
        clean_exit: true,
        ..report(Some("r0"), Some("p"), START)
    };
    finish(&mut e, &[old], &[], Some(1));
    assert_eq!(e.outcome, RunOutcome::NativeCrash);
    assert_eq!(e.report, None);
}

fn staged(paths: &QuarterMasterPaths, profile: &str) -> PathBuf {
    let mods = paths.profiles_dir.join(profile).join("Mods");
    // A game folder inside the test's own folder: without one the settings find the real
    // install, and its crash reports would be listed with the test's.
    let mut settings = paths.load_settings();
    settings.game_exe_path = Some(paths.profiles_dir.with_file_name("game").join("mnb.exe"));
    paths.save_settings(&settings).unwrap();
    LaunchConfig {
        profile_id: Some(profile.into()),
        ..LaunchConfig::default()
    }
    .save_to_mod_dir(&mods)
    .unwrap();
    mods
}

#[test]
fn a_broken_log_is_kept_aside_and_started_again() {
    let temp = tempfile::tempdir().unwrap();
    let paths = QuarterMasterPaths::resolve(Some(temp.path()));
    staged(&paths, "p");
    let file = paths.runs_file("p");
    std::fs::write(&file, "{ not json").unwrap();
    assert!(paths.list_runs("p").is_empty());
    paths.begin_run("p", false).unwrap();
    assert_eq!(paths.list_runs("p").len(), 1);
    assert_eq!(
        std::fs::read_to_string(file.with_extension("json.bad")).unwrap(),
        "{ not json"
    );
    // A second broken log does not overwrite the first copy.
    std::fs::write(&file, "[ also bad").unwrap();
    paths.begin_run("p", false).unwrap();
    assert_eq!(paths.list_runs("p").len(), 1);
    assert_eq!(
        std::fs::read_to_string(file.with_extension("json.bad")).unwrap(),
        "{ not json"
    );
    let kept: Vec<String> = std::fs::read_dir(file.parent().unwrap())
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.starts_with("runs.json.") && n.ends_with(".bad") && n != "runs.json.bad")
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let copy = file.parent().unwrap().join(&kept[0]);
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "[ also bad");
}
