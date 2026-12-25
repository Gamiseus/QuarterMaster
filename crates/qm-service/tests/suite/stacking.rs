//! Stacking in the launcher: the profile setting, the plan it
//! writes, the stack view and the preview of a mode change.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::idle;
use qm_core::handshake::{LoadOrderPlan, StackMode, StackReason};
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{FixChangeDraft, FixDraft, FixStatus, PreviewChanges, Service};
use std::sync::Arc;

/// Adds a line after `t.console = false`.
fn after_console(payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"{payload}\"\n"
    )
}

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

/// Installs a mod whose mod.json requires `requires`.
fn add_mod(fx: &support::Fixture, id: &str, prio: i32, requires: &[&str], toml: &str) {
    let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
    std::fs::create_dir_all(&dir).unwrap();
    let req: serde_json::Map<String, serde_json::Value> = requires
        .iter()
        .map(|r| (r.to_string(), serde_json::Value::from("*")))
        .collect();
    let mod_json = serde_json::json!({
        "id": id, "name": id, "version": "1.0.0", "load_priority": prio,
        "relationships": { "requires": req },
    });
    std::fs::write(dir.join("mod.json"), mod_json.to_string()).unwrap();
    std::fs::write(dir.join("qm.toml"), toml).unwrap();
    fx.paths.import_mod_from_path(&dir, None, false).unwrap();
}

fn profile_files(c: &Ctx) -> (Vec<u8>, Vec<u8>) {
    let dir = c.fx.paths.profiles_dir.join("default");
    let read = |p: std::path::PathBuf| std::fs::read(p).unwrap_or_default();
    (
        read(dir.join("profile.json")),
        read(dir.join("Mods").join("qm").join("load-order.json")),
    )
}

fn stack_ids(c: &Ctx) -> Vec<String> {
    idle(&c.svc);
    let stacks = c.svc.stacks_get(Some("conf.lua")).unwrap();
    assert_eq!(stacks.len(), 1, "{stacks:#?}");
    stacks[0]
        .blocks
        .iter()
        .map(|b| b.patch_id.clone())
        .collect()
}

fn conf_text(svc: &Service) -> String {
    idle(svc);
    let r = qm_service::testing::simulation_report(svc).expect("simulation");
    r.traces
        .get("conf.lua")
        .expect("conf.lua trace")
        .text
        .clone()
}

// ---- The line rules notice ----

// ---- Stack rules ----

const GCORE_P: &str = "gcore:conf_lua:1";
const TO_P: &str = "to:conf_lua:1";
const DUMPER_P: &str = "dumper:conf_lua:1";

/// GCore, Tactical Overhaul (requires GCore) and GDumper (no relation) each add a line after
/// the console line, in a Legacy profile.
fn dumper_world() -> Ctx {
    dumper_world_at(30)
}

/// `dumper_world` with GDumper at priority `dumper`.
fn dumper_world_at(dumper: i32) -> Ctx {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    add_mod(&fx, "gcore", 10, &[], &after_console("-- gcore"));
    add_mod(&fx, "to", 20, &["gcore"], &after_console("-- to"));
    add_mod(&fx, "dumper", dumper, &[], &after_console("-- dumper"));
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "to".into(), "dumper".into()];
    def.stacking = Some(StackMode::Legacy);
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, svc }
}

fn stack_rule(c: &Ctx, patch: &str, below: Option<&str>, above: Option<&str>) -> FixDraft {
    idle(&c.svc);
    let stacks = c.svc.stacks_get(Some("conf.lua")).unwrap();
    let s = &stacks[0];
    FixDraft {
        change: FixChangeDraft::StackRule {
            patch_id: patch.into(),
            site: s.site.clone(),
            side: s.side,
            below_patch_id: below.map(str::to_string),
            above_patch_id: above.map(str::to_string),
        },
        label: String::new(),
        source: FixSource::OrderView,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

/// A stack move through the service: the drag's draft previews one stack change and writes nothing;
/// Apply gives the previewed text, and the stack view names the fix. Legacy profile.
#[test]
fn a_stack_rule_previews_applies_and_shows_in_the_stack_view() {
    let c = dumper_world();
    assert_eq!(stack_ids(&c), [DUMPER_P, TO_P, GCORE_P]);
    let stacks = c.svc.stacks_get(Some("conf.lua")).unwrap();
    assert!(!stacks[0].site.context.is_empty());
    assert!(stacks[0].stack_key.starts_with("conf.lua#"));
    let before = profile_files(&c);
    let legacy_text = conf_text(&c.svc);

    let draft = stack_rule(&c, DUMPER_P, Some(TO_P), None);
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft.clone()],
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        r.impact.stack_changes.len(),
        1,
        "{:#?}",
        r.impact.stack_changes
    );
    let ch = &r.impact.stack_changes[0];
    let ids = |v: &[qm_manager::StackBlock]| -> Vec<String> {
        v.iter().map(|b| b.patch_id.clone()).collect()
    };
    assert_eq!(ids(&ch.before), [DUMPER_P, TO_P, GCORE_P]);
    assert_eq!(ids(&ch.after), [TO_P, DUMPER_P, GCORE_P]);
    assert!(!r.impact.breaks_file);
    assert!(r.new_conflicts.is_empty(), "{:?}", r.new_conflicts);
    // GDumper depends on nothing here: no relation warning.
    assert!(
        r.impact.relation_warnings.is_empty(),
        "{:?}",
        r.impact.relation_warnings
    );
    // The preview never writes.
    idle(&c.svc);
    assert_eq!(profile_files(&c), before);
    assert_eq!(conf_text(&c.svc), legacy_text);
    let file = r.file.expect("focus file");
    // The preview names the draft by an id of its own.
    let draft_id = file.stacks[0].blocks[1]
        .rule_fix_id
        .clone()
        .expect("the draft's id");
    let previewed = serde_json::to_string(&file.stacks).unwrap();

    // Apply: the commit gives what the preview showed.
    let view = c.svc.fix_create(draft).unwrap();
    assert_eq!(view.kind, "stack_rule");
    assert!(view.label.starts_with("Put "), "{}", view.label);
    assert!(
        view.label.ends_with("'s at t.console = false"),
        "{}",
        view.label
    );
    assert!(view.label.contains("'s block below "), "{}", view.label);
    assert_eq!(view.status, FixStatus::Active);
    assert_eq!(view.related.len(), 1);
    assert_eq!(view.related[0].patch_id, TO_P);
    assert_eq!(stack_ids(&c), [TO_P, DUMPER_P, GCORE_P]);
    let stacks = c.svc.stacks_get(Some("conf.lua")).unwrap();
    assert_eq!(
        serde_json::to_string(&stacks).unwrap(),
        previewed.replace(&draft_id, &view.id)
    );
    let dumper = &stacks[0].blocks[1];
    assert_eq!(dumper.rule_fix_id.as_deref(), Some(view.id.as_str()));
    assert_eq!(
        dumper.reason,
        Some(StackReason::UserRule {
            fix_id: view.id.clone()
        })
    );
    let plan = LoadOrderPlan::read(&c.fx.paths.profiles_dir.join("default").join("Mods"))
        .plan
        .expect("staged plan");
    assert_eq!(plan.stack_rules.len(), 1);
    assert_eq!(plan.stack_mode(), StackMode::Legacy);

    // Pause, resume and undo.
    c.svc.fix_set_paused(&view.id, true).unwrap();
    assert_eq!(stack_ids(&c), [DUMPER_P, TO_P, GCORE_P]);
    c.svc.fix_set_paused(&view.id, false).unwrap();
    assert_eq!(stack_ids(&c), [TO_P, DUMPER_P, GCORE_P]);
    c.svc.fix_undo(&view.id, false).unwrap();
    assert_eq!(stack_ids(&c), [DUMPER_P, TO_P, GCORE_P]);
    assert_eq!(conf_text(&c.svc), legacy_text);
}
