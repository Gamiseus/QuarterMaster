#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(unused_imports)]
use crate::support::{ctx, wait_health, Ctx, FAKE_PID};
use qm_service::dto::{HealthReport, RevealKind};
use qm_service::testing::{cached, seed_health};
use qm_service::{ErrorKind, JobId, LogSource, QmEvent, Scope};
use std::path::PathBuf;
use std::time::Duration;

fn write_lines(path: &std::path::Path, n: usize) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text: String = (0..n).map(|i| format!("line {i}\n")).collect();
    std::fs::write(path, text).unwrap();
}

fn launcher_log(c: &Ctx) -> PathBuf {
    c.fx.paths.logs_dir.join("launcher.log")
}

fn finished_output(c: &Ctx, id: JobId) -> Option<String> {
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(60)));
    c.sink.events().into_iter().find_map(|e| match e {
        QmEvent::JobFinished {
            id: fid,
            error,
            output,
            ..
        } if fid == id => {
            assert!(error.is_none(), "job failed: {error:?}");
            output
        }
        _ => None,
    })
}

#[test]
fn logs_tail_returns_last_n_lines() {
    let c = ctx();
    write_lines(&launcher_log(&c), 10);
    assert_eq!(
        c.svc.logs_tail(LogSource::Launcher, 3).unwrap(),
        vec!["line 7", "line 8", "line 9"]
    );

    let runtime =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("log");
    write_lines(&runtime.join("latest.log"), 5);
    std::fs::write(runtime.join("err.log"), "boom\r\n").unwrap();
    assert_eq!(
        c.svc.logs_tail(LogSource::Runtime, 2).unwrap(),
        vec!["line 3", "line 4"]
    );
    assert_eq!(
        c.svc.logs_tail(LogSource::RuntimeErrors, 10).unwrap(),
        vec!["boom"]
    );
}

#[test]
fn logs_tail_caps_at_1000() {
    let c = ctx();
    write_lines(&launcher_log(&c), 1500);
    let lines = c.svc.logs_tail(LogSource::Launcher, 5000).unwrap();
    assert_eq!(lines.len(), 1000);
    assert_eq!(lines.first().unwrap(), "line 500");
    assert_eq!(lines.last().unwrap(), "line 1499");
}

#[test]
fn logs_tail_reads_across_chunks_of_large_log() {
    let c = ctx();
    write_lines(&launcher_log(&c), 30_000);
    let lines = c.svc.logs_tail(LogSource::Launcher, 1000).unwrap();
    assert_eq!(lines.len(), 1000);
    assert_eq!(lines.first().unwrap(), "line 29000");
    assert_eq!(lines.last().unwrap(), "line 29999");
    assert!(c.svc.logs_tail(LogSource::Launcher, 0).unwrap().is_empty());
}

#[test]
fn bundle_job_outputs_written_path() {
    let c = ctx();
    let id = c.svc.diagnostic_bundle_build().unwrap();
    let out = PathBuf::from(finished_output(&c, id).expect("bundle path"));
    assert!(out.is_file());
    assert_eq!(
        out.parent().unwrap(),
        c.fx.paths.cache_dir.join("diagnostics")
    );
    let name = out.file_name().unwrap().to_string_lossy().to_string();
    assert!(
        name.starts_with("bundle-") && name.ends_with(".json"),
        "{name}"
    );
    assert_eq!(name.len(), "bundle-yyyymmdd-hhmmss.json".len());
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
    assert!(v.get("qm_version").is_some());
    assert!(v["launcher_log"].is_array());
}

#[test]
fn bundle_redacts_user_paths_in_launcher_log() {
    let c = ctx();
    std::fs::create_dir_all(&c.fx.paths.logs_dir).unwrap();
    std::fs::write(
        launcher_log(&c),
        "opened C:\\Users\\alice\\AppData\\Roaming\\mnb\\saveMNB3.lua\nplain line\n",
    )
    .unwrap();
    let id = c.svc.diagnostic_bundle_build().unwrap();
    let out = finished_output(&c, id).unwrap();
    let v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(out).unwrap()).unwrap();
    let lines: Vec<String> = v["launcher_log"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l.as_str().unwrap().to_string())
        .collect();
    assert_eq!(
        lines,
        vec![
            "opened C:\\Users\\[REDACTED]\\AppData\\Roaming\\mnb\\saveMNB3.lua",
            "plain line"
        ]
    );
}

#[test]
fn crash_disable_suspect_missing_crash_is_not_found() {
    let c = ctx();
    let err = c.svc.crash_disable_suspect("no-such-crash").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

#[test]
fn bundles_never_overwrite_each_other() {
    let c = ctx();
    let a = c.svc.diagnostic_bundle_build().unwrap();
    let pa = finished_output(&c, a).unwrap();
    let b = c.svc.diagnostic_bundle_build().unwrap();
    let pb = finished_output(&c, b).unwrap();
    assert_ne!(pa, pb);
    assert!(PathBuf::from(&pa).is_file() && PathBuf::from(&pb).is_file());
}

fn health_invalidated(c: &Ctx) -> bool {
    c.sink.events().iter().any(|e| {
        matches!(
            e,
            QmEvent::Invalidated {
                scope: Scope::Health
            }
        )
    })
}

#[test]
fn restore_clean_invalidates_health() {
    let c = ctx();
    seed_health(&c.svc, HealthReport::default());
    c.svc.game_restore_clean().unwrap();
    assert!(health_invalidated(&c), "{:?}", c.sink.events());
    assert!(!cached(&c.svc).health);
}

#[test]
fn restore_clean_invalidates_health_on_integrity() {
    let c = ctx();
    c.fx.write_dll(b"foreign");
    seed_health(&c.svc, HealthReport::default());
    let err = c.svc.game_restore_clean().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Integrity);
    assert_eq!(
        std::fs::read(c.fx.game_dir.join("winmm.dll")).unwrap(),
        b"foreign"
    );
    assert!(health_invalidated(&c), "{:?}", c.sink.events());
    assert!(!cached(&c.svc).health);
}

#[test]
fn reveal_diagnostics_creates_folder() {
    let c = ctx();
    let want = c.fx.paths.cache_dir.join("diagnostics");
    assert!(!want.exists());
    let got = c.svc.reveal_path(RevealKind::Diagnostics).unwrap();
    assert_eq!(got, want);
    assert!(want.is_dir());
}

#[test]
fn health_reports_unknown_dll_as_not_known() {
    let c = ctx();
    let h = wait_health(&c.svc);
    assert!(!h.dll_present);
    assert!(!h.dll_is_known);

    c.fx.write_dll(b"foreign");
    c.svc.invalidate(Scope::Health);
    let h = wait_health(&c.svc);
    assert!(h.dll_present);
    assert!(!h.dll_is_known);

    // A recorded QuarterMaster build is known.
    std::fs::write(
        c.fx.paths.cache_dir.join("qm-dll-hashes.json"),
        serde_json::to_string(&vec![qm_schema::sha256_hex(b"older-qm-build")]).unwrap(),
    )
    .unwrap();
    c.fx.write_dll(b"older-qm-build");
    c.svc.invalidate(Scope::Health);
    let h = wait_health(&c.svc);
    assert!(h.dll_present);
    assert!(h.dll_is_known);
}

#[test]
fn bundle_includes_redacted_runtime_logs_and_crashes() {
    let c = ctx();
    let token = "ghp_bundletesttoken0123456789";
    // Settings files from older launchers may still hold a token.
    let raw = std::fs::read_to_string(&c.fx.paths.settings_file).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v["github_token"] = token.into();
    std::fs::write(&c.fx.paths.settings_file, v.to_string()).unwrap();

    let log_dir =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("log");
    std::fs::create_dir_all(&log_dir).unwrap();
    std::fs::write(
        log_dir.join("latest.log"),
        "start\nloaded C:\\Users\\alice\\AppData\\x.lua\n",
    )
    .unwrap();
    std::fs::write(log_dir.join("err.log"), "boom at D:/Users/bob/mods/a.lua\n").unwrap();

    let crash_dir = c.fx.paths.logs_dir.join("crashes");
    std::fs::create_dir_all(&crash_dir).unwrap();
    for i in 0..12 {
        let crash = serde_json::json!({
            "id": format!("crash-{i:02}"),
            "timestamp": format!("2026-11-01T10:{i:02}:00Z"),
            "crash_kind": "lua_runtime",
            "error_message": format!("error {i}"),
            "traceback": r"at C:\Users\carol\mods\m.lua:3",
            "crashing_file": null,
            "crashing_line": null,
            "suspected_mod_id": "m",
            "suspected_patch_id": null,
            "suspected_patch_name": null,
            "code_snippet": [],
            "active_profile_id": "default",
            "active_mods": {}
        });
        std::fs::write(
            crash_dir.join(format!("crash-{i:02}.json")),
            serde_json::to_string(&crash).unwrap(),
        )
        .unwrap();
    }

    let id = c.svc.diagnostic_bundle_build().unwrap();
    let out = finished_output(&c, id).unwrap();
    let text = std::fs::read_to_string(out).unwrap();
    assert!(!text.contains(token), "token leaked into the bundle");
    for name in ["alice", "bob", "carol"] {
        assert!(!text.contains(name), "{name} not redacted: {text}");
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        v["runtime_log"],
        serde_json::json!(["start", r"loaded C:\Users\[REDACTED]\AppData\x.lua"])
    );
    assert_eq!(
        v["runtime_errors_log"],
        serde_json::json!(["boom at D:/Users/[REDACTED]/mods/a.lua"])
    );
    let crashes = v["crashes"].as_array().unwrap();
    assert_eq!(crashes.len(), 10);
    assert_eq!(crashes[0]["id"], "crash-11");
    assert_eq!(crashes[9]["id"], "crash-02");
    assert_eq!(
        crashes[0]["traceback"],
        r"at C:\Users\[REDACTED]\mods\m.lua:3"
    );
}

fn invalidated(c: &Ctx, scope: Scope) -> bool {
    c.sink
        .events()
        .iter()
        .any(|e| matches!(e, QmEvent::Invalidated { scope: s } if *s == scope))
}

fn overwrite_dir(c: &Ctx) -> PathBuf {
    let active = c.fx.paths.load_settings().active_profile_id;
    c.fx.paths.profiles_dir.join(active).join("overwrite")
}

#[test]
fn overwrite_clear_removes_files_and_invalidates_health() {
    let c = ctx();
    let dir = overwrite_dir(&c);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    std::fs::write(dir.join("sub").join("b.txt"), "b").unwrap();
    seed_health(&c.svc, HealthReport::default());

    assert_eq!(c.svc.overwrite_clear().unwrap(), 2);
    assert!(dir.is_dir(), "the overwrite folder itself stays");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
    assert!(invalidated(&c, Scope::Health), "{:?}", c.sink.events());
    assert!(!cached(&c.svc).health);
}

#[test]
fn overwrite_clear_refused_while_running() {
    let c = ctx();
    let dir = overwrite_dir(&c);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), "a").unwrap();
    c.probe.set_running(Some(FAKE_PID));

    let err = c.svc.overwrite_clear().unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);
    assert!(dir.join("a.txt").is_file());
}

#[test]
fn acknowledge_records_exe_hash() {
    let c = ctx();
    let mut s = c.fx.paths.load_settings();
    s.last_known_exe_sha256 = Some("0".repeat(64));
    c.fx.paths.save_settings(&s).unwrap();
    seed_health(&c.svc, HealthReport::default());

    c.svc.game_update_acknowledge().unwrap();
    let expected = qm_schema::sha256_hex(&std::fs::read(&c.fx.game_exe).unwrap());
    assert_eq!(
        c.fx.paths.load_settings().last_known_exe_sha256.as_deref(),
        Some(expected.as_str())
    );
    assert!(invalidated(&c, Scope::Health), "{:?}", c.sink.events());
    assert!(invalidated(&c, Scope::Settings), "{:?}", c.sink.events());
    assert!(!cached(&c.svc).health);
}

#[test]
fn acknowledge_with_missing_game_is_not_found() {
    let c = ctx();
    let mut s = c.fx.paths.load_settings();
    // An unset path is auto-detected on load, so point at a file that does not exist.
    s.game_exe_path = Some(c.fx.game_dir.join("missing.exe"));
    c.fx.paths.save_settings(&s).unwrap();
    let err = c.svc.game_update_acknowledge().unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

#[test]
fn health_patch_report_carries_what_the_game_printed() {
    let raw = serde_json::json!({
        "patch_report": {
            "qm_version": "1.0.0",
            "plan_error": "load-order.json is invalid: missing field `profile_id`",
            "plan_warnings": ["load-order.json glue_patches[0] is invalid and was skipped: x"],
            "load_errors": [{"mod_id": "bad", "folder": "bad", "message": "no qm.toml",
                             "skipped_dependents": ["needs_bad"]}, 7],
            "fix_bindings": [
                {"fix_id": "g", "key": "glue:g", "detail": "Waiting for core",
                 "status": {"state": "waiting", "mods": ["core"]}},
                {"fix_id": "n", "key": "x", "detail": "", "status": {"state": "from_the_future"}}
            ]
        }
    });
    let h: HealthReport = serde_json::from_value(raw).unwrap();
    let p = h.patch_report.expect("the report still reads");
    assert!(p.plan_error.unwrap().contains("profile_id"));
    assert_eq!(p.plan_warnings.len(), 1);
    assert_eq!(p.load_errors.len(), 1);
    assert_eq!(p.load_errors[0].skipped_dependents, ["needs_bad"]);
    // An entry this launcher does not know is dropped, not the whole report.
    assert_eq!(p.fix_bindings.len(), 1);
    assert_eq!(
        p.fix_bindings[0].status,
        qm_core::handshake::BindingStatus::Waiting {
            mods: vec!["core".into()]
        }
    );
}

#[test]
fn a_broken_patch_report_gives_patch_report_error() {
    let c = ctx();
    let h = wait_health(&c.svc);
    assert!(h.patch_report.is_none());
    assert_eq!(h.patch_report_error, None);

    let qm = c.fx.game_dir.join("Mods").join("qm");
    std::fs::create_dir_all(&qm).unwrap();
    std::fs::write(qm.join("patch-report.json"), "{\"qm_version\": ").unwrap();
    c.svc.invalidate(Scope::Health);
    let h = wait_health(&c.svc);
    assert!(h.patch_report.is_none());
    let e = h.patch_report_error.expect("the parse error is reported");
    assert!(e.starts_with("patch-report.json is not valid: "), "{e}");

    std::fs::write(
        qm.join("patch-report.json"),
        r#"{"qm_version": "1", "launch_config_error": "launch-config.json is not valid: x"}"#,
    )
    .unwrap();
    c.svc.invalidate(Scope::Health);
    let h = wait_health(&c.svc);
    assert_eq!(h.patch_report_error, None);
    let p = h.patch_report.expect("the report reads");
    assert_eq!(
        p.launch_config_error.as_deref(),
        Some("launch-config.json is not valid: x")
    );
}
