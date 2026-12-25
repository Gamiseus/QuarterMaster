//! Compatibility mods through the service: `compat_changes_get`, the simulation overview
//! and "Save as compatibility patch".
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::idle;
use qm_core::patch::order::OrderRule;
use qm_manager::fixes::FixSource;
use qm_manager::SimulationReport;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{CompatExportRequest, FixChangeDraft, FixDraft, Service};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

const MAIN: &str =
    "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nfunction f()\n  x()\n  y()\nend\n";

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn pat(pattern: &str, payload: &str, extra: &str) -> String {
    format!(
        "[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = {pattern:?}\nposition = \"after\"\nmatch_indent = false\npayload = {payload:?}\n{extra}\n"
    )
}

/// `mods` as (id, name, requires, qm.toml body), all enabled. Every cache is warm.
fn world(mods: &[(&str, &str, &[&str], String)]) -> Ctx {
    world_with(mods, &[])
}

/// `world` with a mod.json `load_priority` for the mods in `prios`.
fn world_with(mods: &[(&str, &str, &[&str], String)], prios: &[(&str, i32)]) -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", MAIN), ("conf.lua", "t.console = false\n")]);
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    for (id, name, requires, body) in mods {
        let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
        std::fs::create_dir_all(&dir).unwrap();
        let requires: serde_json::Map<String, serde_json::Value> = requires
            .iter()
            .map(|r| (r.to_string(), serde_json::json!(">=1.0.0")))
            .collect();
        let mut json = serde_json::json!({"id": id, "name": name, "version": "1.0.0",
            "relationships": {"requires": requires}});
        if let Some((_, prio)) = prios.iter().find(|(m, _)| m == id) {
            json["load_priority"] = (*prio).into();
        }
        std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
        std::fs::write(
            dir.join("qm.toml"),
            format!("[manifest]\nversion = \"1.0.0\"\n\n{body}"),
        )
        .unwrap();
        fx.paths.import_mod_from_path(&dir, None, false).unwrap();
    }
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|m| m.0.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    Ctx { fx, svc }
}

// ---- Save as compatibility patch ----

const G1: &str = "gcore:main_lua:1";
const T1: &str = "tactical_overhaul:main_lua:1";
const T2: &str = "tactical_overhaul:main_lua:2";

fn draft(change: FixChangeDraft) -> FixDraft {
    FixDraft {
        change,
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

fn make(c: &Ctx, change: FixChangeDraft) -> String {
    let id = c.svc.fix_create(draft(change)).unwrap().id;
    idle(&c.svc);
    id
}

fn req(fix_ids: &[String], name: &str) -> CompatExportRequest {
    CompatExportRequest {
        fix_ids: fix_ids.to_vec(),
        name: name.to_string(),
    }
}

/// The patched text of every file the simulation touches.
fn texts(c: &Ctx) -> BTreeMap<String, String> {
    texts_of(&qm_service::testing::simulation_report(&c.svc).unwrap())
}

fn texts_of(r: &SimulationReport) -> BTreeMap<String, String> {
    r.traces
        .iter()
        .map(|(k, t)| (k.clone(), t.text.clone()))
        .collect()
}

/// GCore and Tactical Overhaul (which requires GCore), both after `  x()`, and a second
/// Tactical Overhaul patch after `  y()`. `to_extra` goes into Tactical Overhaul's first patch.
fn reemit_world(to_extra: &str, more: &[(&str, &str, &[&str], String)]) -> Ctx {
    let mut mods = vec![
        ("gcore", "GCore", &[][..], pat("  x()", "  -- G", "")),
        (
            "tactical_overhaul",
            "Tactical Overhaul",
            &["gcore"][..],
            format!(
                "{}{}",
                pat("  x()", "  -- T", to_extra),
                pat("  y()", "  -- T2", "")
            ),
        ),
    ];
    mods.extend(more.iter().cloned());
    world(&mods)
}

#[test]
fn compat_export_keeps_the_game_code_identical() {
    let c = reemit_world("", &[]);
    let vanilla = texts(&c);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let rule = OrderRule {
        patch: T1.into(),
        before: vec![G1.into()],
        after: Vec::new(),
    };
    let order = make(&c, FixChangeDraft::Order { rule });
    let before = texts(&c);
    assert_ne!(before, vanilla, "the fixes change the game code");

    let ids = vec![off.clone(), order.clone()];
    let done = c.svc.compat_export(req(&ids, "")).unwrap();
    idle(&c.svc);
    assert_eq!(done.mod_id, "compat_tactical_overhaul_gcore");
    assert_eq!(done.version, "1.0.0");
    assert_eq!(done.removed_fix_ids, ids);
    assert_eq!(texts(&c), before, "byte-identical game code");
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.fixes.is_empty());
    assert!(p.disabled_patches.is_empty() && p.patch_order.is_empty());
    assert!(p.enabled_mods.contains(&done.mod_id));
    let entry = p.fix_journal.last().and_then(|e| e.ok()).unwrap();
    assert_eq!(entry.op, "compat_export");
    assert_eq!(entry.mods_enabled, std::slice::from_ref(&done.mod_id));
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let statuses: Vec<&str> = report.overrides.iter().map(|o| o.status.as_str()).collect();
    assert_eq!(statuses, ["applied", "applied"], "{:#?}", report.overrides);
}
