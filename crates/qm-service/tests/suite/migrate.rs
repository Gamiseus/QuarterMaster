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
