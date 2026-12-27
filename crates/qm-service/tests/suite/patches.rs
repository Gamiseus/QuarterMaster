#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::{idle, patches, CONSOLE_PATCH};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{PatchState, Service};
use std::sync::Arc;

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    Ctx { fx, svc }
}

fn warmed() -> Ctx {
    warmed_with(&[("probe", 50, CONSOLE_PATCH)], &[])
}

/// Install `(id, load_priority, qm.toml)` mods, enable them all, seed `disabled_patches`
/// and run every warm-up job.
fn warmed_with(mods: &[(&str, i32, &str)], disabled: &[&str]) -> Ctx {
    let c = ctx();
    for (id, prio, toml) in mods {
        c.fx.add_mod_with_priority(id, "1.0.0", toml, Some(*prio));
    }
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|(id, _, _)| id.to_string()).collect();
    def.disabled_patches = disabled.iter().map(|d| d.to_string()).collect();
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);
    c
}

#[test]
fn mod_patches_reports_applied_patch() {
    let c = warmed();
    let list = patches(&c.svc, "probe");
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].target_file, "conf.lua");
    assert_eq!(list[0].state, PatchState::Applied);
    assert!(list[0].conflicts.is_empty());
}
