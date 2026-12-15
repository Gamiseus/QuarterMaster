#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{self, PROBE_TOML};
use qm_manager::QuarterMasterPaths;
use qm_service::dto::{IssueArea, IssueReportRequest};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service};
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
fn nothing_is_found_in_a_clean_game_folder() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    assert!(svc.manual_install_check().is_none());
    assert_eq!(
        svc.manual_install_import().unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn a_winmm_dll_that_is_not_quartermaster_is_not_a_manual_install() {
    let fx = support::Fixture::new();
    fx.write_dll(b"MZ some other tool");
    let svc = service(&fx.paths);
    assert!(svc.manual_install_check().is_none());
    assert!(fx.game_dir.join("winmm.dll").is_file());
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
fn any_loader_beside_a_manual_mods_folder_is_deleted_even_read_only() {
    let fx = support::Fixture::new();
    manual_install(&fx);
    let svc = service(&fx.paths);
    // Not recognisable as an old QuarterMaster build on its own, and marked read-only.
    let dll = fx.game_dir.join("winmm.dll");
    fs::write(&dll, b"MZ a loader with no name in it").unwrap();
    let mut perms = fs::metadata(&dll).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&dll, perms).unwrap();
    assert!(svc.manual_install_check().unwrap().has_loader);
    let r = svc.manual_install_import().unwrap();
    assert!(r.loader_removed && !dll.exists());
}

#[test]
fn a_mod_already_in_the_library_is_not_imported_again() {
    let fx = support::Fixture::new();
    fx.add_mod("alpha", "2.0.0", PROBE_TOML);
    manual_install(&fx);
    let svc = service(&fx.paths);
    let r = svc.manual_install_import().unwrap();
    assert_eq!(r.imported, ["Loose"]);
    assert_eq!(r.skipped.len(), 1);
    assert!(r.skipped[0].reason.contains("already in the library"));
    assert!(!fx.paths.library_dir.join("alpha/1.2.0").exists());
}

#[test]
fn a_manual_install_is_not_imported_while_the_game_runs() {
    let fx = support::Fixture::new();
    manual_install(&fx);
    let probe = Arc::new(FakeProbe::new());
    probe.set_running(Some(support::FAKE_PID));
    let svc = Service::new(fx.paths.clone(), Arc::new(RecordingSink::new()), probe)
        .with_net(NetPolicy::deny_all());
    svc.start();
    assert_eq!(
        svc.manual_install_import().unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert!(fx.game_dir.join("Mods/Alpha").is_dir());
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

#[test]
fn an_issue_report_gives_a_filled_in_link_and_a_zip() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let req = |title: &str, attach| IssueReportRequest {
        area: IssueArea::Loader,
        title: title.to_string(),
        description: "The game closes when I open the map & press M.".to_string(),
        attach_files: attach,
    };
    assert_eq!(
        svc.issue_report_build(req("  ", false)).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    let plain = svc.issue_report_build(req("Crash on map", false)).unwrap();
    assert!(plain.file.is_none());
    assert!(plain
        .url
        .starts_with("https://github.com/Gamiseus/QuarterMaster/issues/new?template=bug_report.yml&title=Crash%20on%20map&"));
    assert!(plain.url.contains("map%20%26%20press"), "{}", plain.url);
    assert!(!plain.url.contains(' '));

    let full = svc.issue_report_build(req("Crash on map", true)).unwrap();
    let file = full.file.unwrap();
    assert!(file.starts_with(fx.paths.cache_dir.join("diagnostics")));
    let mut zip = zip::ZipArchive::new(fs::File::open(&file).unwrap()).unwrap();
    let names: Vec<String> = (0..zip.len())
        .map(|i| zip.by_index(i).unwrap().name().to_string())
        .collect();
    assert_eq!(names, ["report.md", "diagnostics.json"]);
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("report.md").unwrap(), &mut text).unwrap();
    assert!(text.contains("# Crash on map") && text.contains("The game closes"));
}
