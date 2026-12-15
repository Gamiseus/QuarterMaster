#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(unused_imports)]
use crate::support::{ctx, Ctx, PROBE_TOML};
use qm_manager::LaunchMethod;
use qm_service::{
    ErrorKind, LaunchMethodChoice, NewProfile, ProfileSettingsPatch, QmEvent, Scope, Service,
};
use std::time::{Duration, Instant};

fn new_profile(name: &str) -> NewProfile {
    NewProfile {
        name: name.into(),
        id: None,
        clone_from: None,
        linked_save_profile_id: None,
        description: Some("desc".into()),
    }
}

fn ids(svc: &Service) -> Vec<String> {
    svc.profiles_list().into_iter().map(|p| p.id).collect()
}

/// Release a FakeProbe "running" game and wait for the watcher to finish cleanup.
fn stop_game(c: &Ctx) {
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn create_rename_clone_delete_roundtrip() {
    let c = ctx();
    let a = c.svc.profile_create(new_profile("Alpha")).unwrap();
    assert_eq!(a.id, "alpha");
    assert_eq!(a.description, "desc");

    let r = c.svc.profile_rename("alpha", "Alpha Two").unwrap();
    assert_eq!(r.name, "Alpha Two");
    assert_eq!(c.svc.profile_get("alpha").unwrap().name, "Alpha Two");

    let b = c.svc.profile_clone("alpha", "Beta").unwrap();
    assert_eq!(b.id, "beta");
    assert_eq!(b.description, "desc");
    assert_eq!(b.linked_save_profile_id, a.linked_save_profile_id);
    let list = ids(&c.svc);
    assert!(list.contains(&"alpha".to_string()) && list.contains(&"beta".to_string()));

    c.svc.profile_delete("beta").unwrap();
    assert!(!ids(&c.svc).contains(&"beta".to_string()));
    assert_eq!(
        c.svc.profile_get("beta").unwrap_err().kind,
        ErrorKind::NotFound
    );
    let dup = NewProfile {
        id: Some("alpha".into()),
        ..new_profile("Other")
    };
    assert_eq!(
        c.svc.profile_create(dup).unwrap_err().kind,
        ErrorKind::Conflict
    );
}

#[test]
fn delete_active_profile_is_conflict() {
    let c = ctx();
    let active = c.svc.settings_get().active_profile_id;
    c.svc.profile_get(&active).unwrap();
    let e = c.svc.profile_delete(&active).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict);
    assert_eq!(
        e.message,
        "Switch to another profile before deleting this one."
    );
}

#[test]
fn activate_updates_settings_and_emits_profiles() {
    let c = ctx();
    c.svc.profile_create(new_profile("Alpha")).unwrap();
    c.sink.clear();
    let p = c.svc.profile_activate("alpha").unwrap();
    assert_eq!(p.id, "alpha");
    assert_eq!(c.svc.settings_get().active_profile_id, "alpha");
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::Invalidated {
            scope: Scope::Profiles
        }
    )));
    let row = c
        .svc
        .profiles_list()
        .into_iter()
        .find(|p| p.id == "alpha")
        .unwrap();
    assert!(row.is_active);
    assert!(c.fx.paths.profiles_dir.join("alpha").join("Mods").is_dir());
}

#[test]
fn inactive_profile_edits_allowed_while_running() {
    let c = ctx();
    let active = c.svc.settings_get().active_profile_id;
    c.svc.profile_get(&active).unwrap();
    c.probe.set_running(Some(4242));

    c.svc.profile_create(new_profile("Alpha")).unwrap();
    c.svc.profile_rename("alpha", "Alpha Two").unwrap();
    c.svc.profile_clone("alpha", "Beta").unwrap();
    c.svc.profile_delete("beta").unwrap();

    assert_eq!(
        c.svc.profile_activate("alpha").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert_eq!(
        c.svc.profile_rename(&active, "Renamed").unwrap_err().kind,
        ErrorKind::GameRunning
    );
    stop_game(&c);
}

#[test]
fn export_then_import_code_roundtrip() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into()];
    def.mod_priorities.insert("probe".into(), 70);
    c.fx.paths.save_profile(&def).unwrap();

    let shared = c.svc.profile_export_code("default").unwrap();
    assert!(shared.code.starts_with("QM2-"));
    // Not in the mod index, but installed here: nothing to download.
    assert_eq!(shared.left_out, ["probe"]);
    let wait = || assert!(c.svc.jobs().wait_idle(std::time::Duration::from_secs(60)));
    c.svc
        .profile_import_code(&shared.code, "Imported".into(), None)
        .unwrap();
    wait();
    let imported = c.svc.profile_get("imported").unwrap();
    assert_eq!(imported.name, "Imported");
    assert_eq!(imported.enabled_mods, vec!["probe".to_string()]);
    assert_eq!(imported.mod_priorities.get("probe"), Some(&70));
    assert_eq!(
        imported.pinned_versions.get("probe").map(String::as_str),
        Some("1.0.0")
    );

    // The same name again is another profile, never the first one replaced.
    c.svc
        .profile_import_code(&shared.code, "Imported".into(), None)
        .unwrap();
    wait();
    assert!(c.svc.profile_get("imported-2").is_ok());
    for bad in ["nope", "", "QM2-!!"] {
        assert_eq!(
            c.svc
                .profile_import_code(bad, "x".into(), None)
                .unwrap_err()
                .kind,
            ErrorKind::InvalidInput
        );
    }
    assert_eq!(
        c.svc
            .profile_import_code(&shared.code, " ".into(), None)
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
}

fn settings_patch() -> ProfileSettingsPatch {
    ProfileSettingsPatch {
        launch_method: Some(LaunchMethodChoice::SteamUrl),
        custom_launch_args: Some(vec!["-windowed".into()]),
        linked_save_profile_id: None,
    }
}

#[test]
fn profile_update_sets_launch_method_and_args() {
    let c = ctx();
    let active = c.svc.settings_get().active_profile_id;
    c.sink.clear();
    let p = c.svc.profile_update(&active, settings_patch()).unwrap();
    assert_eq!(p.launch_method, Some(LaunchMethod::SteamUrl));
    assert_eq!(p.custom_launch_args, vec!["-windowed".to_string()]);
    let saved = c.svc.profile_get(&active).unwrap();
    assert_eq!(saved.launch_method, Some(LaunchMethod::SteamUrl));
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::Invalidated {
            scope: Scope::Profiles
        }
    )));

    let cleared = ProfileSettingsPatch {
        launch_method: Some(LaunchMethodChoice::Default),
        ..Default::default()
    };
    let p = c.svc.profile_update(&active, cleared).unwrap();
    assert_eq!(p.launch_method, None);
    assert_eq!(p.custom_launch_args, vec!["-windowed".to_string()]);

    // The Vanilla slot belongs to the Vanilla profile.
    let relink = ProfileSettingsPatch {
        linked_save_profile_id: Some("vanilla".into()),
        ..Default::default()
    };
    let err = c.svc.profile_update(&active, relink).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(
        err.message,
        "The Vanilla save slot belongs to the Vanilla profile."
    );
    assert_ne!(
        c.svc.profile_get(&active).unwrap().linked_save_profile_id,
        "vanilla"
    );
}

#[test]
fn profile_update_unknown_save_is_not_found() {
    let c = ctx();
    let active = c.svc.settings_get().active_profile_id;
    let bad = ProfileSettingsPatch {
        linked_save_profile_id: Some("no-such-slot".into()),
        ..Default::default()
    };
    assert_eq!(
        c.svc.profile_update(&active, bad.clone()).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        c.svc
            .profile_update("no-such-profile", settings_patch())
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn profile_update_active_refused_while_running() {
    let c = ctx();
    let active = c.svc.settings_get().active_profile_id;
    c.probe.set_running(Some(4242));
    assert_eq!(
        c.svc
            .profile_update(&active, settings_patch())
            .unwrap_err()
            .kind,
        ErrorKind::GameRunning
    );
    assert!(c
        .svc
        .profile_get(&active)
        .unwrap()
        .custom_launch_args
        .is_empty());
    stop_game(&c);
}

#[test]
fn profile_update_inactive_allowed_while_running() {
    let c = ctx();
    c.svc.profile_create(new_profile("Alpha")).unwrap();
    c.probe.set_running(Some(4242));
    let p = c.svc.profile_update("alpha", settings_patch()).unwrap();
    assert_eq!(p.launch_method, Some(LaunchMethod::SteamUrl));
    assert_eq!(
        c.svc.profile_get("alpha").unwrap().custom_launch_args,
        vec!["-windowed".to_string()]
    );
    stop_game(&c);
}

#[test]
fn vanilla_profile_refuses_mods_rename_delete() {
    let c = ctx();
    let msg = "The Vanilla profile is built in and never loads mods.";
    let err = c.svc.profile_rename("vanilla", "Mine").unwrap_err();
    assert_eq!(
        (err.kind, err.message.as_str()),
        (ErrorKind::InvalidInput, msg)
    );
    assert_eq!(
        c.svc.profile_delete("vanilla").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        c.svc
            .profile_update("vanilla", settings_patch())
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
    let mut clone = new_profile("From vanilla");
    clone.clone_from = Some("vanilla".into());
    assert_eq!(
        c.svc.profile_create(clone).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let mut linked = new_profile("Sneaky");
    linked.linked_save_profile_id = Some("vanilla".into());
    assert_eq!(
        c.svc.profile_create(linked).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    // Mods cannot be turned on while the Vanilla profile is active.
    c.fx.add_mod(
        "probe",
        "1.0.0",
        "[mod]\nid = \"probe\"\nname = \"probe\"\nversion = \"1.0.0\"\n",
    );
    c.svc.profile_activate("vanilla").unwrap();
    let err = c.svc.mod_set_enabled("probe", true).unwrap_err();
    assert_eq!(
        (err.kind, err.message.as_str()),
        (ErrorKind::InvalidInput, msg)
    );
    assert!(c
        .svc
        .profile_get("vanilla")
        .unwrap()
        .enabled_mods
        .is_empty());
}

#[test]
fn vanilla_profile_comes_from_code_not_disk() {
    let c = ctx();
    c.svc.profiles_list(); // seeds the built-in files
    let path = c.fx.paths.profiles_dir.join("vanilla").join("profile.json");
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    raw["enabled_mods"] = serde_json::json!(["probe"]);
    raw["name"] = serde_json::json!("Hacked");
    std::fs::write(&path, raw.to_string()).unwrap();

    let p = c.svc.profile_get("vanilla").unwrap();
    assert!(p.enabled_mods.is_empty());
    assert_eq!(p.name, "Vanilla");
    assert_eq!(p.linked_save_profile_id, "vanilla");
    let summary = c
        .svc
        .profiles_list()
        .into_iter()
        .find(|s| s.id == "vanilla")
        .unwrap();
    assert!(summary.is_builtin);
}

#[test]
fn an_empty_slot_link_gets_a_slot_on_activation() {
    let c = ctx();
    c.svc.profile_create(new_profile("Alpha")).unwrap();
    // "New slot on first launch" is an empty link.
    let patch = ProfileSettingsPatch {
        linked_save_profile_id: Some(String::new()),
        ..Default::default()
    };
    assert_eq!(
        c.svc
            .profile_update("alpha", patch)
            .unwrap()
            .linked_save_profile_id,
        ""
    );
    c.svc.profile_activate("alpha").unwrap();
    let linked = c.svc.profile_get("alpha").unwrap().linked_save_profile_id;
    assert!(!linked.is_empty(), "activation creates the slot");
}

#[test]
fn vanilla_slot_only_goes_with_the_vanilla_profile() {
    let c = ctx();
    // The active profile is a modded one: it cannot switch to the Vanilla slot.
    assert_eq!(
        c.svc.save_activate("vanilla").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    c.svc.profile_activate("vanilla").unwrap();
    assert_eq!(
        c.svc.save_activate("default").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn profile_diff_lists_mods_and_priorities() {
    let c = ctx();
    let mut a = c.fx.paths.get_profile("default").unwrap();
    a.enabled_mods = vec!["gcore".into(), "hud".into()];
    a.mod_priorities = [("gcore".to_string(), 10)].into_iter().collect();
    c.fx.paths.save_profile(&a).unwrap();
    c.svc.profile_create(new_profile("Beta")).unwrap();
    let mut b = c.fx.paths.get_profile("beta").unwrap();
    b.enabled_mods = vec!["gcore".into(), "radio".into()];
    b.mod_priorities = [("gcore".to_string(), 20)].into_iter().collect();
    c.fx.paths.save_profile(&b).unwrap();

    let d = c.svc.profile_diff("default", "beta").unwrap();
    assert_eq!(d.only_in_a, vec!["hud".to_string()]);
    assert_eq!(d.only_in_b, vec!["radio".to_string()]);
    assert_eq!(d.priority_diffs, vec![("gcore".to_string(), 10, 20)]);
    assert_eq!(
        c.svc.profile_diff("default", "nope").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn profile_set_aside_by_a_plain_read_is_reported() {
    let c = ctx();
    let p = c.svc.profile_create(new_profile("Broken")).unwrap();
    let file = c.fx.paths.profiles_dir.join(&p.id).join("profile.json");
    std::fs::write(&file, "nope").unwrap();
    c.sink.clear();
    assert_eq!(
        c.svc.profile_get(&p.id).unwrap_err().kind,
        ErrorKind::NotFound
    );
    let notices: Vec<String> = c
        .sink
        .events()
        .into_iter()
        .filter_map(|e| match e {
            QmEvent::Recovered { summary } => Some(summary),
            _ => None,
        })
        .collect();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(
        notices[0].contains("profile.json.unreadable-1"),
        "{}",
        notices[0]
    );
}
