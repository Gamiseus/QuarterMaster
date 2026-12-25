#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{ctx, Ctx};
use qm_service::{JobId, QmEvent};
use std::time::Duration;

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
