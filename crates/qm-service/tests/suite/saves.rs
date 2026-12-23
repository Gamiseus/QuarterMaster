#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::FAKE_PID;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, QmEvent, SaveSlotSummary, Scope, Service};
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    sink: Arc<RecordingSink>,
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
    Ctx {
        fx,
        probe,
        sink,
        svc,
    }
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
fn saves_list_does_not_parse_saves() {
    let c = ctx(false);
    c.svc.saves_list();
    let corrupt = "this is {{ not lua ]] at all \u{0}\u{1}";
    let slot_file =
        c.fx.paths
            .saves_dir
            .join("default")
            .join("active")
            .join("saveMNB3.lua");
    std::fs::create_dir_all(slot_file.parent().unwrap()).unwrap();
    std::fs::write(&slot_file, corrupt).unwrap();
    write_live(&c, corrupt);

    let list = c.svc.saves_list();
    let ids: Vec<&str> = list.iter().map(|s| s.profile.id.as_str()).collect();
    assert_eq!(ids, vec!["default", "second", "vanilla"]);
}

/// Every backup of every slot, as `(slot id, label)`.
fn all_backups(c: &Ctx) -> Vec<(String, String)> {
    c.svc
        .saves_list()
        .into_iter()
        .flat_map(|s| {
            let id = s.profile.id.clone();
            s.profile
                .backups
                .into_iter()
                .map(move |b| (id.clone(), b.label))
        })
        .collect()
}

fn set_max_backups(c: &Ctx, n: usize) {
    let mut s = c.fx.paths.load_settings();
    s.max_save_backups = n;
    c.fx.paths.save_settings(&s).unwrap();
}

#[test]
fn save_activate_invalidates_profiles() {
    let c = ctx(false);
    c.svc.saves_list();
    c.sink.clear();
    c.svc.save_activate("second").unwrap();
    let events = c.sink.events();
    for scope in [Scope::Saves, Scope::Profiles] {
        assert!(
            events
                .iter()
                .any(|e| matches!(e, QmEvent::Invalidated { scope: s } if *s == scope)),
            "missing {scope:?} in {events:?}"
        );
    }
}

#[test]
fn switch_makes_one_backup_with_auto_backup_on() {
    let c = ctx(true);
    c.svc.saves_list();
    write_live(&c, "campaign = 1\n");
    c.svc.save_activate("second").unwrap();
    let backups = all_backups(&c);
    assert_eq!(
        backups,
        vec![(
            "default".to_string(),
            "Auto-backup before save switch".to_string()
        )]
    );
}

#[test]
fn switch_makes_no_backup_with_auto_backup_off() {
    let c = ctx(false);
    c.svc.saves_list();
    write_live(&c, "campaign = 1\n");
    c.svc.save_activate("second").unwrap();
    c.svc.save_activate("default").unwrap();
    assert_eq!(all_backups(&c), Vec::<(String, String)>::new());
    assert_eq!(
        std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap(),
        "campaign = 1\n"
    );
}

#[test]
fn manual_backups_survive_pruning() {
    let c = ctx(true);
    c.svc.saves_list();
    set_max_backups(&c, 2);
    let manual = c.svc.save_backup("default", "My checkpoint").unwrap();
    for _ in 0..4 {
        c.fx.paths
            .create_save_backup("default", "Auto-backup before game launch")
            .unwrap();
    }
    let list = c.svc.saves_list();
    let backups = &slot(&list, "default").profile.backups;
    assert!(backups.iter().any(|b| b.id == manual.id), "{backups:?}");
    let autos = backups
        .iter()
        .filter(|b| b.label.starts_with("Auto-backup"))
        .count();
    assert_eq!(autos, 2, "{backups:?}");
}

#[test]
fn max_backups_zero_from_a_legacy_file_still_keeps_one() {
    let c = ctx(true);
    c.svc.saves_list();
    // Settings validation refuses 0, but a hand-edited or legacy settings.json can hold it.
    set_max_backups(&c, 0);
    for _ in 0..3 {
        c.fx.paths
            .create_save_backup("default", "Auto-backup before game launch")
            .unwrap();
    }
    let list = c.svc.saves_list();
    let autos = slot(&list, "default")
        .profile
        .backups
        .iter()
        .filter(|b| b.label.starts_with("Auto-backup"))
        .count();
    assert_eq!(autos, 1);
}

#[test]
fn max_backups_one_keeps_one_auto_backup() {
    let c = ctx(true);
    c.svc.saves_list();
    set_max_backups(&c, 1);
    let mut last = None;
    for _ in 0..3 {
        last = Some(
            c.fx.paths
                .create_save_backup("default", "Auto-backup before game launch")
                .unwrap(),
        );
    }
    let list = c.svc.saves_list();
    let backups = &slot(&list, "default").profile.backups;
    assert_eq!(backups.len(), 1, "{backups:?}");
    assert_eq!(backups[0].id, last.unwrap().id);
}

#[test]
fn backup_active_slot_refused_while_running() {
    let c = ctx(false);
    c.svc.saves_list();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(
        c.svc.save_backup("default", "manual").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert_eq!(
        c.svc
            .save_clone("default", "copy", "Copy")
            .unwrap_err()
            .kind,
        ErrorKind::GameRunning
    );
    stop_game(&c);
    assert!(all_backups(&c).is_empty());
}

#[test]
fn backup_inactive_slot_allowed_while_running() {
    let c = ctx(false);
    c.svc.saves_list();
    c.probe.set_running(Some(FAKE_PID));
    c.svc.save_backup("vanilla", "manual").unwrap();
    let copy = c.svc.save_clone("vanilla", "copy", "Copy").unwrap();
    assert_eq!(copy.id, "copy");
    stop_game(&c);
}

#[test]
fn active_slot_detail_reads_live_save() {
    let c = ctx(false);
    c.svc.saves_list();
    write_live(&c, "return {currentao=\"Omaha Beach\",dayz=4}");
    // Syncs live into `saves/default/active/`, which then goes stale.
    c.svc.save_backup("default", "manual").unwrap();
    write_live(&c, "return {currentao=\"Carentan\",dayz=9}");
    c.svc.invalidate(Scope::Saves);

    let live = c.svc.save_detail("default").unwrap();
    assert_eq!(live.day, 9);
    assert_eq!(live.area_of_operations, "Carentan");

    let other = c.fx.paths.saves_dir.join("vanilla").join("active");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("saveMNB3.lua"),
        "return {currentao=\"Bastogne\",dayz=2}",
    )
    .unwrap();
    assert_eq!(c.svc.save_detail("vanilla").unwrap().day, 2);
}

fn slot_named(c: &Ctx, name: &str) -> SaveSlotSummary {
    c.svc
        .saves_list()
        .into_iter()
        .find(|s| s.profile.name == name)
        .unwrap()
}

#[test]
fn rename_unique_and_persists() {
    let c = ctx(false);
    let p = c.svc.save_rename("second", "Ironman run").unwrap();
    assert_eq!(p.name, "Ironman run");
    assert_eq!(
        slot(&c.svc.saves_list(), "second").profile.name,
        "Ironman run"
    );
    // Names are unique, ignoring case.
    let default_name = slot(&c.svc.saves_list(), "default").profile.name.clone();
    let err = c
        .svc
        .save_rename("second", &default_name.to_uppercase())
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(
        c.svc.save_rename("vanilla", "Mine").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn create_empty_slot_is_vanilla() {
    let c = ctx(false);
    let p = c.svc.save_create("Fresh start").unwrap();
    assert_eq!(p.id, "fresh-start");
    let s = slot_named(&c, "Fresh start");
    assert!(!s.profile.tags.modded && !s.profile.tags.edited);
    assert!(!s.profile.locked_vanilla && !s.profile.builtin);
    assert!(!c
        .fx
        .paths
        .saves_dir
        .join("fresh-start")
        .join("active")
        .join("saveMNB3.lua")
        .exists());
    assert_eq!(
        c.svc.save_create("fresh START").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn delete_refused_for_active_and_vanilla() {
    let c = ctx(false);
    assert_eq!(
        c.svc.save_delete("default").unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        c.svc.save_delete("vanilla").unwrap_err().kind,
        ErrorKind::InvalidInput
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

#[test]
fn reset_backs_up_then_clears() {
    let c = ctx(false);
    let file =
        c.fx.paths
            .saves_dir
            .join("second")
            .join("active")
            .join("saveMNB3.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "progress").unwrap();
    c.svc.save_reset("second").unwrap();
    assert!(!file.exists());
    let list = c.svc.saves_list();
    let backups = &slot(&list, "second").profile.backups;
    assert!(
        backups.iter().any(|b| b.label == "Before reset"),
        "{backups:?}"
    );
    // The Vanilla slot may be reset too.
    c.svc.save_reset("vanilla").unwrap();
    // Not while the game runs.
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(
        c.svc.save_reset("second").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    stop_game(&c);
}

#[test]
fn vanilla_slot_cannot_be_unlocked() {
    let c = ctx(false);
    let err = c.svc.save_lock_set("vanilla", false).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(err.message, "The Vanilla save slot is always locked.");
    let list = c.svc.saves_list();
    let s = slot(&list, "vanilla");
    assert!(s.profile.locked_vanilla && s.profile.builtin);
    // Any user slot can be locked and unlocked.
    assert!(c.svc.save_lock_set("second", true).unwrap().locked_vanilla);
    assert!(!c.svc.save_lock_set("second", false).unwrap().locked_vanilla);
}

#[test]
fn stamp_marks_modded_and_lost_stamp_keeps_it() {
    let c = ctx(false);
    let file =
        c.fx.paths
            .saves_dir
            .join("second")
            .join("active")
            .join("saveMNB3.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "return {_qm_meta={qm_version=\"1\"},dayz=3}").unwrap();
    let list = c.svc.saves_list();
    let s = slot(&list, "second");
    assert!(s.profile.tags.modded);
    assert!(s.tamper_note.is_none());

    // The stamp is removed by hand: the slot stays modded, with a note.
    std::fs::write(&file, "return {dayz=3}").unwrap();
    let list = c.svc.saves_list();
    let s = slot(&list, "second");
    assert!(s.profile.tags.modded);
    assert_eq!(
        s.tamper_note.as_deref(),
        Some("The save file lost its modded stamp; it stays marked as modded.")
    );
}

#[test]
fn modded_tag_is_sticky() {
    let c = ctx(false);
    c.fx.paths.mark_slot_modded("second").unwrap();
    // Locking, renaming and cloning never clear it; a clone carries it.
    c.svc.save_lock_set("second", true).unwrap();
    c.svc.save_lock_set("second", false).unwrap();
    c.svc.save_rename("second", "Renamed").unwrap();
    assert!(slot(&c.svc.saves_list(), "second").profile.tags.modded);
    let copy = c.svc.save_clone("second", "copy", "Copy").unwrap();
    assert!(copy.tags.modded);
}

#[test]
fn modded_profile_cannot_switch_to_a_locked_slot() {
    let c = ctx(false);
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.enabled_mods = vec!["gcore".into()];
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.save_lock_set("second", true).unwrap();
    let err = c.svc.save_activate("second").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("locked as vanilla"), "{}", err.message);
    c.svc.save_lock_set("second", false).unwrap();
    c.svc.save_activate("second").unwrap();
}

/// A stamped save shows what a removed mod left, and Clean up takes out only
/// what one removed mod alone wrote, after a backup.
#[test]
fn leftover_values_are_listed_and_cleaned_on_request() {
    let c = ctx(false);
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.enabled_mods = vec!["probe".into()];
    c.fx.paths.save_profile(&p).unwrap();
    let save = "local _={}\n_[2]={\"gone_a\"}\n_[3]={\"probe_field\"}\n_[1]={gone=_[2],probe=_[3]}\nreturn {rank=4,gone_a=1,probe_field=2,_qm_meta={profile_id=\"default\",fields=_[1]},dayz=9}";
    write_live(&c, save);

    let list = c.svc.saves_list();
    let left = slot(&list, "default").leftover.clone().unwrap();
    assert_eq!(left.mods, ["gone"]);
    assert_eq!(left.cleanable, ["gone_a"]);
    assert_eq!(left.owners["gone_a"], ["gone"]);
    assert!(slot(&list, "second").leftover.is_none());

    // A value of a mod the profile still loads is never removed.
    let err = c
        .svc
        .save_cleanup("default", &["probe_field".to_string()])
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(
        std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap(),
        save
    );

    if !support::with_game_lua(&c.fx) {
        // Without the game's Lua the result cannot be checked: refused, save unchanged.
        assert!(c
            .svc
            .save_cleanup("default", &["gone_a".to_string()])
            .is_err());
        assert_eq!(
            std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap(),
            save
        );
        eprintln!("lua51.dll not found; the rest is skipped");
        return;
    }
    c.sink.clear();
    let done = c
        .svc
        .save_cleanup("default", &["gone_a".to_string()])
        .unwrap();
    assert_eq!(done.removed, ["gone_a"]);
    assert_eq!(
        std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap(),
        save.replace("gone_a=1,", "")
    );
    assert!(all_backups(&c).contains(&("default".to_string(), "Before clean up".to_string())));
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::Invalidated {
            scope: Scope::Saves
        }
    )));
    let list = c.svc.saves_list();
    assert!(slot(&list, "default").leftover.is_none());
}

/// A restore drops QuarterMaster's `.prev` copy when the backup has none: that copy was made
/// from saves newer than the backup.
#[test]
fn restore_drops_a_previous_copy_newer_than_the_backup() {
    let c = ctx(true);
    c.svc.saves_list();
    write_live(&c, "old = true\n");
    let manual = c.svc.save_backup("default", "manual").unwrap();
    write_live(&c, "new = true\n");
    let prev = c.fx.save_dir.join("saveMNB3.lua.prev");
    std::fs::write(&prev, "newer = true\n").unwrap();

    c.svc.save_restore("default", &manual.id).unwrap();

    assert!(
        !prev.exists(),
        "the stale copy is gone from the game's save folder"
    );
    let live = std::fs::read_to_string(c.fx.save_dir.join("saveMNB3.lua")).unwrap();
    assert_eq!(live, "old = true\n");
    // It was kept in the backup made before the restore.
    let list = c.svc.saves_list();
    let auto = slot(&list, "default")
        .profile
        .backups
        .iter()
        .find(|b| b.label == "Auto-backup before restore")
        .expect("auto-backup entry");
    assert_eq!(
        std::fs::read_to_string(auto.path.join("saveMNB3.lua.prev")).unwrap(),
        "newer = true\n"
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

/// Reset Classic deletes its save in the game: the slot's copy must not bring it back, also
/// when the same slot is loaded again. A live folder without any save takes nothing away.
#[test]
fn a_save_the_game_deleted_stays_deleted() {
    let c = ctx(false);
    c.svc.saves_list();
    let live = c.fx.save_dir.clone();
    let slot = c.fx.paths.saves_dir.join("default").join("active");
    write_all(&live, &[("saveMNB3.lua", "campaign")]);
    write_all(
        &slot,
        &[("saveMNB2.lua", "classic"), ("saveMNB2.lua.bak", "classic")],
    );
    c.fx.paths.activate_save_profile("default").unwrap();
    assert_eq!(read(&live, "saveMNB3.lua").as_deref(), Some("campaign"));
    assert!(!live.join("saveMNB2.lua").exists() && !live.join("saveMNB2.lua.bak").exists());

    std::fs::remove_file(live.join("saveMNB3.lua")).unwrap();
    c.fx.paths.activate_save_profile("default").unwrap();
    assert_eq!(read(&live, "saveMNB3.lua").as_deref(), Some("campaign"));
}

/// The game's newer copies would win over a restored save. A backup from before QuarterMaster
/// kept Mazocore's save leaves the slot's run alone.
#[test]
fn a_restore_clears_the_games_newer_copies() {
    let c = ctx(false);
    c.svc.saves_list();
    let live = c.fx.save_dir.clone();
    write_all(
        &live,
        &[("saveMNB3.lua", "old"), ("saveMNB3.lua.bak", "older")],
    );
    let without_run = c.svc.save_backup("default", "campaign only").unwrap();
    assert!(!without_run.path.join("saveMNB3.lua.bak").exists());
    write_all(&live, &[("saveMazocore.lua", "run 1")]);
    let with_run = c.svc.save_backup("default", "with a run").unwrap();
    write_all(
        &live,
        &[
            ("saveMNB3.lua", "new"),
            ("saveMNB3.lua.bak", "newer than old"),
            ("saveMNB3.lua.pending", "newer than old"),
            ("saveMazocore.lua", "run 2"),
            ("saveMazocore.lua.bak", "run 2"),
        ],
    );

    c.svc.save_restore("default", &without_run.id).unwrap();
    assert_eq!(read(&live, "saveMNB3.lua").as_deref(), Some("old"));
    assert!(!live.join("saveMNB3.lua.bak").exists());
    assert!(!live.join("saveMNB3.lua.pending").exists());
    assert_eq!(read(&live, "saveMazocore.lua").as_deref(), Some("run 2"));
    assert!(live.join("saveMazocore.lua.bak").exists());

    c.svc.save_restore("default", &with_run.id).unwrap();
    assert_eq!(read(&live, "saveMazocore.lua").as_deref(), Some("run 1"));
    assert!(!live.join("saveMazocore.lua.bak").exists());
}
