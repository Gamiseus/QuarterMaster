#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{self, PROBE_TOML};
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::Service;
use std::fs;
use std::sync::Arc;

fn service(paths: &QuarterMasterPaths) -> Service {
    Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all())
}

const OLD_LOADER: &[u8] = b"MZ....QuarterMaster (QM) v1.4.0 old build....";

fn manual_install(fx: &support::Fixture) {
    let mods = fx.game_dir.join("Mods");
    fs::create_dir_all(mods.join("Alpha")).unwrap();
    fs::write(
        mods.join("Alpha/mod.json"),
        r#"{"id": "alpha", "name": "Alpha", "version": "1.2.0"}"#,
    )
    .unwrap();
    fs::write(mods.join("Alpha/qm.toml"), PROBE_TOML).unwrap();
    // A faction mod with no mod.json states no version.
    fs::create_dir_all(mods.join("Loose")).unwrap();
    fs::write(mods.join("Loose/faction.toml"), "name = \"Loose\"\n").unwrap();
    // The loader's own folder is not a mod.
    fs::create_dir_all(mods.join("qm/log")).unwrap();
    fs::write(mods.join("qm/log/latest.log"), "old log").unwrap();
    fx.write_dll(OLD_LOADER);
}

#[test]
fn a_manual_install_is_found_with_its_mods_and_missing_versions() {
    let fx = support::Fixture::new();
    manual_install(&fx);
    let svc = service(&fx.paths);
    let found = svc.manual_install_check().unwrap();
    assert!(found.has_loader && found.has_mods_folder);
    let mut names: Vec<_> = found
        .mods
        .iter()
        .map(|m| (m.name.as_str(), m.version.as_str(), m.version_missing))
        .collect();
    names.sort();
    assert_eq!(names, [("Alpha", "1.2.0", false), ("Loose", "0.0.0", true)]);
}

#[test]
fn importing_a_manual_install_fills_the_library_and_clears_the_game_folder() {
    let fx = support::Fixture::new();
    manual_install(&fx);
    let svc = service(&fx.paths);
    let r = svc.manual_install_import().unwrap();
    assert_eq!(r.imported.len(), 2, "{r:?}");
    assert_eq!(r.unversioned, ["Loose"]);
    assert!(r.skipped.is_empty(), "{:?}", r.skipped);
    assert!(r.enabled && r.loader_removed);

    assert!(fx.paths.library_dir.join("alpha/1.2.0/qm.toml").is_file());
    assert!(fx
        .paths
        .library_dir
        .join("loose/0.0.0/faction.toml")
        .is_file());
    let active = fx.paths.load_settings().active_profile_id;
    let profile = fx.paths.get_profile(&active).unwrap();
    assert!(profile.enabled_mods.contains(&"alpha".to_string()));
    assert!(profile.enabled_mods.contains(&"loose".to_string()));

    // The old folder is kept in the backups, with the loader's log; the old loader is gone.
    let backup = r.backup_dir.unwrap();
    assert!(backup.starts_with(&fx.paths.backups_dir));
    assert!(backup.join("Mods/Alpha/qm.toml").is_file());
    assert!(backup.join("Mods/qm/log/latest.log").is_file());
    assert!(!fx.game_dir.join("Mods").exists());
    assert!(!fx.game_dir.join("winmm.dll").exists());
    assert!(svc.manual_install_check().is_none());
}

#[test]
fn earlier_data_is_moved_into_an_empty_data_folder() {
    let guard = support::exclusive();
    let fx = support::Fixture::new();
    let old = fx.tmp.path().join("appdata-qm");
    let old_paths = QuarterMasterPaths::resolve(Some(&old));
    let mut s = old_paths.load_settings();
    s.game_exe_path = Some(fx.game_exe.clone());
    s.first_run_completed = true;
    s.max_save_backups = 42;
    old_paths.save_settings(&s).unwrap();
    fs::create_dir_all(old.join("library/alpha/1.0.0")).unwrap();
    fs::write(old.join("library/alpha/1.0.0/qm.toml"), PROBE_TOML).unwrap();
    std::env::set_var("QM_LEGACY_DATA_DIR", &old);

    // A data folder in use is never offered the old data.
    let svc = service(&fx.paths);
    assert!(svc.legacy_data_check().is_none());

    let mut fresh = fx.paths.load_settings();
    fresh.first_run_completed = false;
    fx.paths.save_settings(&fresh).unwrap();
    let found = svc.legacy_data_check().unwrap();
    assert_eq!(found.path, old);
    assert_eq!(found.mods, 1);

    let moved = svc.legacy_data_move().unwrap();
    assert!(moved.old_removed && moved.files >= 2);
    assert!(!old.exists());
    assert!(fx.paths.library_dir.join("alpha/1.0.0/qm.toml").is_file());
    let now = fx.paths.load_settings();
    assert!(now.first_run_completed);
    assert_eq!(now.max_save_backups, 42);
    assert!(svc.legacy_data_check().is_none());

    // The next start stages the active profile again and clears the marker.
    let again = service(&fx.paths);
    again.start();
    assert!(!fx.paths.cache_dir.join("restage-needed").exists());
    drop(guard);
}
