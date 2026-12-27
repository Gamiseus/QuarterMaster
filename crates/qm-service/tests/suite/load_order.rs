#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::idle;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{LoadOrderUpdate, Loadable, Service};
use std::collections::HashMap;
use std::sync::Arc;

const PLAIN_TOML: &str = "[manifest]\nversion = \"1.0.0\"\n";

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(NetPolicy::deny_all());
    Ctx { fx, svc }
}

#[test]
fn load_order_set_persists_and_returns_resolution() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", PLAIN_TOML);
    c.fx.add_mod("other", "1.0.0", PLAIN_TOML);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into(), "other".into()];
    c.fx.paths.save_profile(&def).unwrap();
    assert!(matches!(c.svc.load_order_get(), Loadable::Loading));
    c.svc.warm_mods();
    idle(&c.svc);

    let mut prio = HashMap::new();
    prio.insert("probe".to_string(), 90);
    prio.insert("other".to_string(), 10);
    let mut after = HashMap::new();
    after.insert("probe".to_string(), vec!["other".to_string()]);
    let res = c
        .svc
        .load_order_set(LoadOrderUpdate {
            mod_priorities: prio,
            user_load_after: after.clone(),
            locked_mods: vec!["probe".into()],
            separators: vec![],
        })
        .unwrap();
    let order: Vec<&str> = res.ordered_mods.iter().map(|m| m.mod_id.as_str()).collect();
    assert_eq!(order, vec!["other", "probe"]);

    let saved = c.svc.profile_get("default").unwrap();
    assert_eq!(saved.mod_priorities.get("probe"), Some(&90));
    assert_eq!(saved.user_load_after, after);
    assert_eq!(saved.locked_mods, vec!["probe".to_string()]);
    match c.svc.load_order_get() {
        Loadable::Ready(r) => assert_eq!(r.ordered_mods.len(), 2),
        Loadable::Loading => panic!("load order still loading"),
    }
    idle(&c.svc);
}
