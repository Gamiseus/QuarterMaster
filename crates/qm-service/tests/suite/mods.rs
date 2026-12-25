#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::PROBE_TOML;
use qm_schema::{ConfigValue, ModSettingsStore};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, ModSummary, Service};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    fx.add_mod("probe", "1.0.0", PROBE_TOML);
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    Ctx { fx, svc }
}

fn warm(svc: &Service) {
    svc.warm_mods();
    assert!(svc.jobs().wait_idle(Duration::from_secs(20)));
}

fn ready_mods(svc: &Service) -> Vec<ModSummary> {
    match svc.mods_list() {
        Loadable::Ready(v) => v,
        Loadable::Loading => panic!("mods still loading"),
    }
}

#[test]
fn set_enabled_updates_active_profile() {
    let c = ctx();
    warm(&c.svc);
    let probe = ["probe".to_string()];
    c.svc.mods_set_enabled(&probe, false).unwrap();
    assert!(!c
        .svc
        .profile_get("default")
        .unwrap()
        .enabled_mods
        .contains(&"probe".into()));

    c.svc.mods_set_enabled(&probe, true).unwrap();
    let prof = c.svc.profile_get("default").unwrap();
    assert_eq!(
        prof.enabled_mods.iter().filter(|m| *m == "probe").count(),
        1
    );
    assert!(ready_mods(&c.svc)[0].enabled);
    // Activation staged the mod into the profile's Mods folder.
    assert!(c
        .fx
        .paths
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("probe")
        .exists());
    assert_eq!(
        c.svc
            .mods_set_enabled(&["missing".into()], true)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn uninstall_removes_library_and_profile_refs() {
    let c = ctx();
    warm(&c.svc);
    c.svc.mods_set_enabled(&["probe".into()], true).unwrap();
    let mut other = c.fx.paths.get_profile("vanilla").unwrap();
    other.enabled_mods.push("probe".into());
    other.mod_priorities.insert("probe".into(), 10);
    other.locked_mods.push("probe".into());
    other.favorites.push("probe".into());
    other.mod_notes.insert("probe".into(), "note".into());
    other.pinned_versions.insert("probe".into(), "1.0.0".into());
    c.fx.paths.save_profile(&other).unwrap();

    c.svc.mod_uninstall("probe").unwrap();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(20)));

    assert!(!c.fx.paths.library_dir.join("probe").exists());
    for p in c.fx.paths.list_profiles() {
        assert!(!p.enabled_mods.contains(&"probe".into()), "{}", p.id);
        assert!(!p.mod_priorities.contains_key("probe"));
        assert!(!p.locked_mods.contains(&"probe".into()));
        assert!(!p.favorites.contains(&"probe".into()));
        assert!(!p.mod_notes.contains_key("probe"));
        assert!(!p.pinned_versions.contains_key("probe"));
    }
    assert!(ready_mods(&c.svc).is_empty());
    assert!(!c
        .fx
        .paths
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("probe")
        .exists());
    assert_eq!(
        c.svc.mod_uninstall("probe").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn corrupt_settings_file_is_not_overwritten() {
    let c = ctx();
    warm(&c.svc);
    let file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "return {{{ not lua").unwrap();
    let mut vals = HashMap::new();
    vals.insert("speed".to_string(), ConfigValue::Number(2.0));
    let e = c.svc.mod_config_set("probe", vals).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Io);
    assert_eq!(
        e.message,
        "Mod settings file could not be read; it was not changed."
    );
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "return {{{ not lua"
    );
}

/// What the game's Mod Settings menu does: writes the save folder's copy only, later than
/// the launcher's last write.
fn game_writes_settings(c: &Ctx, value: f64, later_by: u64) {
    let live = c.fx.save_dir.join("saveModSettings.lua");
    let mut store = ModSettingsStore::from_path(&live).unwrap();
    store
        .mods
        .entry("probe".into())
        .or_default()
        .insert("range".into(), ConfigValue::Number(value));
    store.save_to_path(&live).unwrap();
    let f = std::fs::File::options().write(true).open(&live).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(later_by))
        .unwrap();
}

fn range_in(path: &std::path::Path) -> Option<ConfigValue> {
    ModSettingsStore::from_path(path)
        .unwrap()
        .mods
        .get("probe")?
        .get("range")
        .cloned()
}

#[test]
fn options_changed_in_the_game_are_kept_by_the_launcher_and_the_next_launch() {
    let c = ctx();
    let profile_copy =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("saveModSettings.lua");
    let live = c.fx.save_dir.join("saveModSettings.lua");
    let mut vals = HashMap::new();
    vals.insert("range".to_string(), ConfigValue::Number(400.0));
    c.svc.mod_config_set("probe", vals).unwrap();
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(400.0)));

    // Changed in the game: the Options tab shows it, and a launcher edit keeps it.
    game_writes_settings(&c, 650.0, 10);
    let mut more = HashMap::new();
    more.insert("volume".to_string(), ConfigValue::Number(3.0));
    let out = c.svc.mod_config_set("probe", more).unwrap();
    assert_eq!(out.get("range"), Some(&ConfigValue::Number(650.0)));
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(650.0)));
    assert_eq!(range_in(&live), Some(ConfigValue::Number(650.0)));

    // Changed in the game again: the next launch (activation) keeps it.
    game_writes_settings(&c, 800.0, 20);
    c.fx.paths.activate_profile("default").unwrap();
    assert_eq!(range_in(&live), Some(ConfigValue::Number(800.0)));
    assert_eq!(range_in(&profile_copy), Some(ConfigValue::Number(800.0)));
}

// ---- only what the player changed is stored ----
