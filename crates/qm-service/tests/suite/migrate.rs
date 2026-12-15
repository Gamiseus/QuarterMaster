#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The one-time launch settings migration, run by `Service::start`.
use crate::support;
use qm_manager::{LaunchMethod, ModProfile};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::Service;
use std::sync::Arc;

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    // Fresh network caches keep start() offline.
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    for f in ["update-etags.json", "community-catalog-cache.json"] {
        std::fs::write(fx.paths.cache_dir.join(f), b"{}").unwrap();
    }
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    // Seed the default profiles and slots, then mark the migration as not run.
    fx.paths.list_profiles();
    fx.paths.list_save_profiles();
    let mut s = fx.paths.load_settings();
    s.launch_model_version = 0;
    fx.paths.save_settings(&s).unwrap();
    Ctx { fx, svc }
}

impl Ctx {
    fn add_profile(&self, id: &str, mods: &[&str], edit: impl FnOnce(&mut ModProfile)) {
        let mut p = self.fx.paths.get_profile("default").unwrap();
        p.id = id.into();
        p.name = format!("Profile {id}");
        p.enabled_mods = mods.iter().map(|m| m.to_string()).collect();
        p.launch_method = None;
        p.disable_console = false;
        edit(&mut p);
        self.fx.paths.save_profile(&p).unwrap();
    }

    fn start(&self) -> Option<String> {
        let report = self.svc.start();
        assert!(self
            .svc
            .jobs()
            .wait_idle(std::time::Duration::from_secs(30)));
        report.recovered
    }

    fn ids(&self) -> Vec<String> {
        self.fx
            .paths
            .list_profiles()
            .into_iter()
            .map(|p| p.id)
            .collect()
    }
}

#[test]
fn migration_retires_empty_vanilla_method_profiles() {
    let c = ctx();
    c.add_profile("plain", &[], |p| {
        p.launch_method = Some(LaunchMethod::Vanilla)
    });
    let mut s = c.fx.paths.load_settings();
    s.active_profile_id = "plain".into();
    c.fx.paths.save_settings(&s).unwrap();

    let notice = c.start().unwrap();
    assert!(
        notice.contains("Launch settings were simplified: 1 profile updated."),
        "{notice}"
    );
    assert!(!c.ids().contains(&"plain".to_string()));
    // It was active: the Vanilla profile took over.
    assert_eq!(c.fx.paths.load_settings().active_profile_id, "vanilla");
}

#[test]
fn migration_keeps_modded_vanilla_method_profiles_launchable() {
    let c = ctx();
    c.add_profile("hybrid", &["gcore"], |p| {
        p.launch_method = Some(LaunchMethod::Vanilla)
    });
    let mut s = c.fx.paths.load_settings();
    s.default_launch_method = LaunchMethod::Vanilla;
    c.fx.paths.save_settings(&s).unwrap();

    let notice = c.start().unwrap();
    assert!(
        notice.contains("Profile hybrid now uses the default launch method"),
        "{notice}"
    );
    let p = c.fx.paths.get_profile("hybrid").unwrap();
    assert_eq!(p.launch_method, None);
    assert_eq!(p.enabled_mods, vec!["gcore".to_string()]);
    assert_eq!(
        c.fx.paths.load_settings().default_launch_method,
        LaunchMethod::DirectExe
    );
}

#[test]
fn migration_drops_profile_console_and_notes_it() {
    let c = ctx();
    c.add_profile("quiet", &["gcore"], |p| p.disable_console = true);
    let notice = c.start().unwrap();
    assert!(
        notice.contains("The console is now one setting for all profiles."),
        "{notice}"
    );
    assert!(!c.fx.paths.get_profile("quiet").unwrap().disable_console);
    // The global switch is left for the user to decide.
    assert!(!c.fx.paths.load_settings().disable_console_on_launch);
}

#[test]
fn migration_relinks_profiles_off_the_vanilla_slot() {
    let c = ctx();
    let vanilla_save = c.fx.paths.saves_dir.join("vanilla").join("active");
    std::fs::create_dir_all(&vanilla_save).unwrap();
    std::fs::write(vanilla_save.join("saveMNB3.lua"), "progress").unwrap();
    c.add_profile("squatter", &["gcore"], |p| {
        p.linked_save_profile_id = "vanilla".into()
    });

    c.start().unwrap();
    let p = c.fx.paths.get_profile("squatter").unwrap();
    assert_eq!(p.linked_save_profile_id, "squatter");
    let slot =
        c.fx.paths
            .list_save_profiles()
            .into_iter()
            .find(|s| s.id == "squatter")
            .unwrap();
    assert_eq!(slot.name, "Profile squatter");
    assert!(!slot.is_vanilla_clean);
    // The save was copied, so no progress is lost.
    let copied =
        c.fx.paths
            .saves_dir
            .join("squatter")
            .join("active")
            .join("saveMNB3.lua");
    assert_eq!(std::fs::read_to_string(copied).unwrap(), "progress");
}

#[test]
fn migration_runs_once() {
    let c = ctx();
    c.add_profile("hybrid", &["gcore"], |p| {
        p.launch_method = Some(LaunchMethod::Vanilla)
    });
    assert!(c.start().is_some());
    assert_eq!(c.fx.paths.load_settings().launch_model_version, 1);
    // A profile written in the old shape later is left alone.
    c.add_profile("later", &["gcore"], |p| {
        p.launch_method = Some(LaunchMethod::Vanilla)
    });
    assert!(c.start().is_none());
    assert_eq!(
        c.fx.paths.get_profile("later").unwrap().launch_method,
        Some(LaunchMethod::Vanilla)
    );
}

#[test]
fn nothing_to_migrate_shows_no_notice() {
    let c = ctx();
    assert!(c.start().is_none());
    assert_eq!(c.fx.paths.load_settings().launch_model_version, 1);
}

/// A data folder nothing has read yet (a new install): the first start must leave the default
/// profile with its save slot, and the player's saves in it.
#[test]
fn a_first_start_gives_the_default_profile_its_slot() {
    let fx = support::Fixture::new();
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    for f in ["update-etags.json", "community-catalog-cache.json"] {
        std::fs::write(fx.paths.cache_dir.join(f), b"{}").unwrap();
    }
    std::fs::write(fx.save_dir.join("saveMNB3.lua"), "campaign").unwrap();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    svc.start();
    assert!(svc.jobs().wait_idle(std::time::Duration::from_secs(30)));
    let slots: Vec<String> = fx
        .paths
        .list_save_profiles()
        .into_iter()
        .map(|s| s.id)
        .collect();
    assert!(slots.contains(&"default".to_string()), "{slots:?}");
    let linked = fx
        .paths
        .get_profile("default")
        .unwrap()
        .linked_save_profile_id;
    assert!(
        slots.contains(&linked),
        "the default profile's slot '{linked}' is missing: {slots:?}"
    );
    // The player's campaign is in the default slot.
    let kept = fx
        .paths
        .saves_dir
        .join("default")
        .join("active")
        .join("saveMNB3.lua");
    assert_eq!(std::fs::read_to_string(kept).unwrap(), "campaign");
}
