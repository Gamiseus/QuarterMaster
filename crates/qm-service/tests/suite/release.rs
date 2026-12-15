#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The Mod Engine's Test in game plan and Release helper.
use crate::support::{self, PROBE_TOML};
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::engine_test::EngineTestBlock;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

fn service(paths: &QuarterMasterPaths) -> Service {
    Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all())
}

/// A workspace mod `Radio` (id `radio`) that requires `lib`.
fn radio(fx: &support::Fixture, requires: &str) -> PathBuf {
    let dir = fx
        .paths
        .load_settings()
        .workspace_mods_dir
        .unwrap()
        .join("Radio");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("mod.json"),
        format!(
            "{{\n  \"id\": \"radio\",\n  \"name\": \"Radio\",\n  \"version\": \"1.0.0\",\n  \"relationships\": {{ \"requires\": {{ {requires} }} }}\n}}\n"
        ),
    )
    .unwrap();
    fs::write(
        dir.join("qm.toml"),
        "# Radio\n[manifest]\nversion = \"1.0.0\" # keep\n",
    )
    .unwrap();
    dir
}

fn enable(fx: &support::Fixture, ids: &[&str]) {
    let mut p = fx.paths.get_profile("default").unwrap();
    p.enabled_mods = ids.iter().map(|s| s.to_string()).collect();
    fx.paths.save_profile(&p).unwrap();
}

#[test]
fn a_test_needs_the_mod_in_the_set_and_on_with_what_it_requires() {
    let fx = support::Fixture::new();
    radio(&fx, "\"lib\": \"*\"");
    let svc = service(&fx.paths);
    let plan = svc.engine_test_plan("Radio").unwrap();
    assert_eq!(plan.mod_id, "radio");
    assert_eq!(plan.blocked, Some(EngineTestBlock::NotInSet));
    assert!(plan.message.unwrap().contains("Sync now"));

    fx.add_mod("radio", "1.0.0", PROBE_TOML);
    fx.add_mod("other", "1.0.0", PROBE_TOML);
    enable(&fx, &["other"]);
    let svc = service(&fx.paths);
    assert_eq!(
        svc.engine_test_plan("Radio").unwrap().blocked,
        Some(EngineTestBlock::Off)
    );

    enable(&fx, &["other", "radio"]);
    let svc = service(&fx.paths);
    let plan = svc.engine_test_plan("Radio").unwrap();
    assert_eq!(plan.blocked, Some(EngineTestBlock::RequiredMissing));
    assert_eq!(plan.requires.len(), 1);
    assert!(!plan.requires[0].installed);

    fx.add_mod("lib", "1.0.0", PROBE_TOML);
    let svc = service(&fx.paths);
    assert_eq!(
        svc.engine_test_plan("Radio").unwrap().blocked,
        Some(EngineTestBlock::RequiredOff)
    );

    enable(&fx, &["other", "radio", "lib"]);
    let svc = service(&fx.paths);
    let plan = svc.engine_test_plan("Radio").unwrap();
    assert_eq!(plan.blocked, None);
    let off: Vec<&str> = plan.turned_off.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(off, ["other"]);
    // A blocked plan refuses to launch, in its own words.
    enable(&fx, &["other"]);
    let svc = service(&fx.paths);
    let err = svc.engine_test_launch("Radio").unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(
        err.message.contains("off in the active profile"),
        "{}",
        err.message
    );
}

#[test]
fn release_info_reads_versions_repository_and_changelog() {
    let fx = support::Fixture::new();
    let dir = radio(&fx, "");
    fs::write(
        dir.join("qm.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[publish]\nrepository = \"https://github.com/you/radio.git\"\nasset = \"Radio.zip\"\n",
    )
    .unwrap();
    fs::write(
        dir.join("CHANGELOG.md"),
        "# Changelog\n\n## 1.0.0\n\n- First\n",
    )
    .unwrap();
    let svc = service(&fx.paths);
    let info = svc.release_info("Radio").unwrap();
    assert_eq!(info.json_version.as_deref(), Some("1.0.0"));
    assert_eq!(info.toml_version.as_deref(), Some("1.0.0"));
    assert_eq!(info.next, ["1.0.1", "1.1.0", "2.0.0"]);
    assert_eq!(info.repository.as_deref(), Some("you/radio"));
    assert!(info.has_publish && !info.has_readme);
    assert_eq!(info.changelog_version.as_deref(), Some("1.0.0"));
    assert_eq!(info.changelog_lines, ["First"]);
    assert_eq!(info.asset_name, "Radio.zip");
    assert!(info.last_zip.is_none());
}

#[test]
fn prepare_writes_the_version_in_place_and_the_changelog() {
    let fx = support::Fixture::new();
    let dir = radio(&fx, "");
    let svc = service(&fx.paths);
    assert_eq!(
        svc.release_prepare("Radio", "1.0.0", &[]).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        svc.release_prepare("Radio", "1.1", &[]).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    svc.release_prepare("Radio", "1.1.0", &["- Longer range".into(), " ".into()])
        .unwrap();
    let json = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(json.contains("\"version\": \"1.1.0\""), "{json}");
    assert!(json.contains("\"relationships\""));
    let toml = fs::read_to_string(dir.join("qm.toml")).unwrap();
    assert_eq!(toml, "# Radio\n[manifest]\nversion = \"1.1.0\" # keep\n");
    let log = fs::read_to_string(dir.join("CHANGELOG.md")).unwrap();
    assert_eq!(log, "# Changelog\n\n## 1.1.0\n\n- Longer range\n\n");
}

#[test]
fn pack_runs_the_check_and_writes_the_zip_into_releases() {
    let fx = support::Fixture::new();
    let dir = radio(&fx, "");
    let svc = service(&fx.paths);
    let zip = svc.release_pack("Radio").unwrap();
    assert_eq!(zip.name, "Radio.zip");
    assert_eq!(zip.version, "1.0.0");
    assert_eq!(zip.sha256.len(), 64);
    let out = dir.parent().unwrap().join("_releases/Radio/Radio.zip");
    assert!(out.is_file());
    let info = svc.release_info("Radio").unwrap();
    assert_eq!(info.last_zip.unwrap().sha256, zip.sha256);
    // The workspace list never shows the releases folder.
    assert!(svc
        .engine_projects()
        .unwrap()
        .projects
        .iter()
        .all(|p| p.folder != "_releases"));

    // An id the site's mod list refuses: a warning in the check, but nothing is packed.
    fs::write(
        dir.join("mod.json"),
        r#"{"id": "fieldRadio", "name": "Radio", "version": "1.0.0"}"#,
    )
    .unwrap();
    let lint = svc.engine_lint("Radio").unwrap();
    assert!(lint.passed);
    assert!(
        lint.diagnostics
            .iter()
            .any(|d| d.path.as_deref() == Some("mod.json")
                && d.message
                    .contains("cannot be listed on the site's mod list")),
        "{:?}",
        lint.diagnostics
    );
    let err = svc.release_pack("Radio").unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(
        err.message.contains("'fieldRadio' cannot be listed"),
        "{}",
        err.message
    );

    fs::write(dir.join("qm.toml"), "[manifest\n").unwrap();
    let err = svc.release_pack("Radio").unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(
        err.message.starts_with("The check found problems"),
        "{}",
        err.message
    );
}
