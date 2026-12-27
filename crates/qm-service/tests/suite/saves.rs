#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::FAKE_PID;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, SaveSlotSummary, Service};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    svc: Service,
}

fn ctx(auto_backup: bool) -> Ctx {
    let fx = support::Fixture::new();
    let mut s = fx.paths.load_settings();
    s.auto_backup_saves = auto_backup;
    fx.paths.save_settings(&s).unwrap();
    // A second user slot to switch to (the Vanilla slot only goes with the Vanilla profile).
    fx.paths.list_save_profiles();
    fx.paths
        .clone_save_profile("default", "second", "Second")
        .unwrap();
    let probe = Arc::new(FakeProbe::new());
    let sink = Arc::new(RecordingSink::new());
    let svc =
        Service::new(fx.paths.clone(), sink.clone(), probe.clone()).with_net(NetPolicy::deny_all());
    Ctx { fx, probe, svc }
}

fn slot<'a>(list: &'a [SaveSlotSummary], id: &str) -> &'a SaveSlotSummary {
    list.iter().find(|s| s.profile.id == id).unwrap()
}

fn write_live(c: &Ctx, text: &str) {
    std::fs::write(c.fx.save_dir.join("saveMNB3.lua"), text).unwrap();
}

fn stop_game(c: &Ctx) {
    c.probe.exit(FAKE_PID);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn switch_save_changes_the_active_slot() {
    let c = ctx(true);
    let before = c.svc.saves_list();
    assert!(slot(&before, "default").is_active);

    c.svc.save_activate("second").unwrap();

    let after = c.svc.saves_list();
    assert!(slot(&after, "second").is_active);
    assert!(!slot(&after, "default").is_active);
    assert_eq!(
        c.svc.save_activate("missing-slot").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn save_activate_refused_while_running() {
    let c = ctx(false);
    c.svc.saves_list();
    let backup = c.svc.save_backup("default", "manual").unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(
        c.svc.save_activate("second").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert_eq!(
        c.svc.save_restore("default", &backup.id).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    stop_game(&c);
    assert_eq!(c.fx.paths.load_settings().active_save_profile_id, "default");
}

#[test]
fn restore_creates_auto_backup() {
    let c = ctx(true);
    c.svc.saves_list();
    write_live(&c, "old = true\n");
    let manual = c.svc.save_backup("default", "manual").unwrap();
    write_live(&c, "new = true\n");

    c.svc.save_restore("default", &manual.id).unwrap();

    let live = std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap();
    assert_eq!(live, "old = true\n");
    let list = c.svc.saves_list();
    let backups = &slot(&list, "default").profile.backups;
    let auto = backups
        .iter()
        .find(|b| b.label == "Auto-backup before restore")
        .expect("auto-backup entry");
    let saved = std::fs::read_to_string(auto.path.join("saveMNB3.lua")).unwrap();
    assert_eq!(saved, "new = true\n");
    assert!(backups.iter().any(|b| b.id == manual.id));
    assert_eq!(
        c.svc
            .save_restore("default", "bak-missing")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn delete_backs_up_first() {
    let c = ctx(false);
    let file =
        c.fx.paths
            .saves_dir
            .join("second")
            .join("active")
            .join("saveMNB3.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "progress").unwrap();
    c.svc.save_delete("second").unwrap();
    assert!(!c.svc.saves_list().iter().any(|s| s.profile.id == "second"));
    let trash: Vec<_> = std::fs::read_dir(c.fx.paths.saves_dir.join(".deleted"))
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert_eq!(trash.len(), 1);
    assert!(trash[0]
        .file_name()
        .to_string_lossy()
        .starts_with("second-"));
    assert_eq!(
        std::fs::read_to_string(trash[0].path().join("active").join("saveMNB3.lua")).unwrap(),
        "progress"
    );
}

/// A restore is exact for save files: one made after the backup is removed, and it is in the
/// backup made before the restore. Settings the backup lacks stay.
#[test]
fn restore_removes_a_save_file_the_backup_does_not_have() {
    let c = ctx(true);
    c.svc.saves_list();
    write_live(&c, "old = true\n");
    let manual = c.svc.save_backup("default", "manual").unwrap();
    let classic = c.fx.save_dir.join("saveMNB2.lua");
    let settings = c.fx.save_dir.join("saveModSettings.lua");
    std::fs::write(&classic, "classic = true\n").unwrap();
    std::fs::write(&settings, "return {}\n").unwrap();

    c.svc.save_restore("default", &manual.id).unwrap();

    assert!(!classic.exists(), "the later save is gone");
    assert!(settings.exists(), "settings stay");
    let list = c.svc.saves_list();
    let auto = slot(&list, "default")
        .profile
        .backups
        .iter()
        .find(|b| b.label == "Auto-backup before restore")
        .expect("auto-backup entry");
    assert_eq!(
        std::fs::read_to_string(auto.path.join("saveMNB2.lua")).unwrap(),
        "classic = true\n"
    );
}

fn write_all(dir: &std::path::Path, files: &[(&str, &str)]) {
    std::fs::create_dir_all(dir).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
}

fn read(dir: &std::path::Path, name: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(name)).ok()
}

/// The game loads the copy with the highest revision, so a switch may leave none of the old
/// slot's behind, and Mazocore's run belongs to its slot like the other saves.
#[test]
fn a_switch_moves_mazocore_and_every_copy_the_game_keeps() {
    let c = ctx(false);
    c.svc.saves_list();
    let live = c.fx.save_dir.clone();
    let mut names = Vec::new();
    for save in ["saveMNB3.lua", "saveMNB2.lua", "saveMazocore.lua"] {
        for copy in ["", ".pending", ".bak", ".bak2", ".prev"] {
            names.push(format!("{save}{copy}"));
        }
    }
    for n in &names {
        std::fs::write(live.join(n), format!("first {n}")).unwrap();
    }
    let second = c.fx.paths.saves_dir.join("second").join("active");
    write_all(&second, &[("saveMNB3.lua", "second")]);

    c.svc.save_activate("second").unwrap();
    assert_eq!(read(&live, "saveMNB3.lua").as_deref(), Some("second"));
    for n in names.iter().filter(|n| *n != "saveMNB3.lua") {
        assert!(
            !live.join(n).exists(),
            "{n} of the other slot is still there"
        );
    }

    c.svc.save_activate("default").unwrap();
    for n in &names {
        assert_eq!(read(&live, n), Some(format!("first {n}")));
    }
}
