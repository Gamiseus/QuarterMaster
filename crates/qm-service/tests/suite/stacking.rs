//! Stacking in the launcher: the profile setting, the plan it
//! writes, the stack view and the preview of a mode change.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::idle;
use qm_core::handshake::{LoadOrderPlan, StackMode, StackReason};
use qm_core::patch::linemap::Side;
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, FixChangeDraft, FixDraft, FixStatus, PreviewChanges, Service};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Adds a line after `t.console = false`.
fn after_console(payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"{payload}\"\n"
    )
}

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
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

/// GCore and Tactical Overhaul (which requires GCore) both add a line after the console
/// line. `existing`: the default profile is from before stacking (no setting, notice unseen).
fn warmed(existing: bool) -> Ctx {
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
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "to".into()];
    if existing {
        def.stacking = None;
        def.notices_seen.clear();
    }
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn staged_mode(c: &Ctx, profile: &str) -> StackMode {
    let read = LoadOrderPlan::read(&c.fx.paths.profiles_dir.join(profile).join("Mods"));
    assert!(read.error.is_none(), "{:?}", read.error);
    let plan = read.plan.expect("staged plan");
    assert!(
        plan.stacking.is_some(),
        "the launcher writes stacking explicitly"
    );
    plan.stack_mode()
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

#[test]
fn an_existing_profile_writes_legacy_until_stacking_set() {
    let c = warmed(true);
    assert_eq!(staged_mode(&c, "default"), StackMode::Legacy);
    let p = c.svc.profile_get("default").unwrap();
    assert_eq!(p.stacking, None);
    assert!(!p.stacking_acknowledged());
    // The older order: the newest code goes on top.
    let stacks = c.svc.stacks_get(None).unwrap();
    assert_eq!(stacks.len(), 1, "{stacks:#?}");
    let s = &stacks[0];
    assert_eq!(
        (s.target_file.as_str(), s.side, s.mode),
        ("conf.lua", Side::After, StackMode::Legacy)
    );
    assert_eq!(
        (s.file_line, s.anchor_text.as_str()),
        (1, "t.console = false")
    );
    assert_eq!(stack_ids(&c), ["to:conf_lua:1", "gcore:conf_lua:1"]);
    assert!(!s.moved);
    assert_eq!(conf_text(&c.svc), "t.console = false\n-- to\n-- gcore\n");

    // Dismissing the notice alone keeps the older order.
    c.svc.notice_dismiss("stacking_v1").unwrap();
    assert!(c
        .svc
        .profile_get("default")
        .unwrap()
        .stacking_acknowledged());
    assert_eq!(staged_mode(&c, "default"), StackMode::Legacy);
    assert_eq!(
        c.svc.notice_dismiss("no_such_notice").unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    c.svc.stacking_set(StackMode::Dependencies).unwrap();
    assert_eq!(staged_mode(&c, "default"), StackMode::Dependencies);
    let p = c.svc.profile_get("default").unwrap();
    assert_eq!(p.stacking, Some(StackMode::Dependencies));
    assert_eq!(p.notices_seen, ["stacking_v1"]);
    assert_eq!(conf_text(&c.svc), "t.console = false\n-- gcore\n-- to\n");
    let s = &c.svc.stacks_get(Some("conf.lua")).unwrap()[0];
    assert_eq!(s.mode, StackMode::Dependencies);
    assert!(s.moved);
    assert_eq!(s.legacy, ["to:conf_lua:1", "gcore:conf_lua:1"]);
    assert_eq!(
        s.blocks[1].reason,
        Some(StackReason::BelowDependency { of: "gcore".into() })
    );
    assert!(c.svc.stacks_get(Some("main.lua")).unwrap().is_empty());

    // And back.
    c.svc.stacking_set(StackMode::Legacy).unwrap();
    assert_eq!(staged_mode(&c, "default"), StackMode::Legacy);
    assert_eq!(stack_ids(&c), ["to:conf_lua:1", "gcore:conf_lua:1"]);
}

#[test]
fn stacking_set_previews_stack_changes() {
    let c = warmed(true);
    let before = profile_files(&c);
    let legacy_text = conf_text(&c.svc);
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            stacking: Some(StackMode::Dependencies),
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(r.impact.files_changed, ["conf.lua"]);
    assert_eq!(
        r.impact.stack_changes.len(),
        1,
        "{:#?}",
        r.impact.stack_changes
    );
    let ch = &r.impact.stack_changes[0];
    assert_eq!(
        (ch.file.as_str(), ch.line, ch.side),
        ("conf.lua", 1, Side::After)
    );
    assert_eq!(ch.anchor_text, "t.console = false");
    let ids = |v: &[qm_manager::StackBlock]| -> Vec<String> {
        v.iter().map(|b| b.patch_id.clone()).collect()
    };
    assert_eq!(ids(&ch.before), ["to:conf_lua:1", "gcore:conf_lua:1"]);
    assert_eq!(ids(&ch.after), ["gcore:conf_lua:1", "to:conf_lua:1"]);
    // Stacks are not conflicts.
    assert!(
        r.new_conflicts.is_empty() && r.resolved.is_empty(),
        "{:?} {:?} {:#?}",
        r.new_conflicts,
        r.resolved,
        r.conflicts
    );
    let previewed = r.file.expect("focus file");
    assert_eq!(previewed.stacks[0].mode, StackMode::Dependencies);
    // Nothing was saved.
    idle(&c.svc);
    assert_eq!(profile_files(&c), before);
    assert_eq!(conf_text(&c.svc), legacy_text);

    // The same mode previews no change.
    let same = c
        .svc
        .simulation_preview(PreviewChanges {
            stacking: Some(StackMode::Legacy),
            ..Default::default()
        })
        .unwrap();
    assert!(same.impact.stack_changes.is_empty());
    assert!(same.impact.files_changed.is_empty());

    // The preview is what the commit gives.
    let preview_file = serde_json::to_string(&previewed).unwrap();
    c.svc.stacking_set(StackMode::Dependencies).unwrap();
    idle(&c.svc);
    let r = qm_service::testing::simulation_report(&c.svc).expect("simulation");
    let committed = r
        .files_touched
        .iter()
        .find(|f| f.target_file == "conf.lua")
        .expect("conf.lua");
    assert_eq!(serde_json::to_string(committed).unwrap(), preview_file);

    // LoadOrder from here: same order (gcore runs first), so no stack change.
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            stacking: Some(StackMode::LoadOrder),
            ..Default::default()
        })
        .unwrap();
    assert!(
        r.impact.stack_changes.is_empty(),
        "{:#?}",
        r.impact.stack_changes
    );
}

#[test]
fn stacking_writes_refused_while_running() {
    let c = warmed(true);
    c.probe.set_running(Some(4242));
    let running = |e: qm_service::QmError| assert_eq!(e.kind, ErrorKind::GameRunning);
    running(c.svc.stacking_set(StackMode::Dependencies).unwrap_err());
    running(c.svc.notice_dismiss("stacking_v1").unwrap_err());
    // Reads still work.
    assert_eq!(c.svc.stacks_get(None).unwrap().len(), 1);
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(c.svc.profile_get("default").unwrap().stacking, None);
}

// ---- The line rules notice ----

/// Rewrites the console line and adds one below it, with no anchor of its own (an insert-only
/// `at`).
fn at_console(payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"at\"\npayload = \"t.console = false\\n{payload}\"\n"
    )
}

/// GCore and TO (which requires GCore) add a line after the console line; with `x`, x's
/// insert-only `at` runs between them. The default profile has `mode` and no line rules value.
fn rules_world(mode: Option<StackMode>, x: bool) -> Ctx {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    add_mod(&fx, "gcore", 10, &[], &after_console("-- gcore"));
    add_mod(&fx, "x", 15, &[], &at_console("-- x"));
    add_mod(&fx, "to", 20, &["gcore"], &after_console("-- to"));
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "to".into()];
    if x {
        def.enabled_mods.push("x".into());
    }
    def.stacking = mode;
    def.notices_seen = vec!["stacking_v1".into()];
    def.line_rules_v2 = None;
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn line_rules_change(svc: &Service) -> Option<qm_manager::line_rules::LineRulesDiff> {
    idle(svc);
    match svc.simulation_get() {
        qm_service::Loadable::Ready(o) => o.line_rules_change,
        qm_service::Loadable::Loading => panic!("no simulation"),
    }
}

fn staged_line_rules(c: &Ctx) -> bool {
    let read = LoadOrderPlan::read(&c.fx.paths.profiles_dir.join("default").join("Mods"));
    read.plan.expect("staged plan").line_rules_v2()
}

#[test]
fn the_line_rules_notice_shows_when_the_output_differs_and_the_answer_is_kept() {
    let c = rules_world(Some(StackMode::Dependencies), true);
    let older = "t.console = false\n-- to\n-- x\n-- gcore\n";
    assert_eq!(conf_text(&c.svc), older, "no answer: the older rules");
    assert!(!staged_line_rules(&c));
    assert_eq!(qm_service::testing::line_rules_passes(&c.svc), 1);
    let before = profile_files(&c);
    let d = line_rules_change(&c.svc).expect("the rules change this profile");
    assert_eq!(d.files, ["conf.lua"]);
    assert_eq!(d.stacks.len(), 1, "{:?}", d.stacks);
    // The comparison writes nothing.
    assert_eq!(profile_files(&c), before);
    assert_eq!(c.svc.profile_get("default").unwrap().line_rules_v2, None);

    // "Use the new order".
    c.svc.line_rules_set(true).unwrap();
    let p = c.svc.profile_get("default").unwrap();
    assert_eq!(p.line_rules_v2, Some(true));
    assert!(p.notice_seen("stacking_v2"));
    assert!(staged_line_rules(&c));
    assert_eq!(
        conf_text(&c.svc),
        "t.console = false\n-- x\n-- gcore\n-- to\n"
    );
    assert_eq!(line_rules_change(&c.svc), None, "answered: no notice");
    assert_eq!(
        qm_service::testing::line_rules_passes(&c.svc),
        1,
        "and no second pass"
    );

    // "Keep the older order".
    c.svc.line_rules_set(false).unwrap();
    assert_eq!(
        c.svc.profile_get("default").unwrap().line_rules_v2,
        Some(false)
    );
    assert!(!staged_line_rules(&c));
    assert_eq!(conf_text(&c.svc), older);
    assert_eq!(line_rules_change(&c.svc), None);
    assert_eq!(qm_service::testing::line_rules_passes(&c.svc), 1);
}

#[test]
fn a_legacy_profile_with_no_rung_never_compares_the_line_rules() {
    for mode in [None, Some(StackMode::Legacy)] {
        let c = rules_world(mode, true);
        assert_eq!(
            conf_text(&c.svc),
            "t.console = false\n-- to\n-- x\n-- gcore\n"
        );
        assert_eq!(
            qm_service::testing::line_rules_passes(&c.svc),
            0,
            "{mode:?}"
        );
        assert_eq!(line_rules_change(&c.svc), None, "{mode:?}");
    }
}

#[test]
fn a_stack_change_that_moves_no_text_shows_no_notice() {
    // x rewrites the console line and adds one; y adds a line after it. No relation: both
    // rules give the same text, only the stack view differs.
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    add_mod(&fx, "x", 10, &[], &at_console("-- x"));
    add_mod(&fx, "y", 20, &[], &after_console("-- y"));
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["x".into(), "y".into()];
    def.stacking = Some(StackMode::Dependencies);
    def.notices_seen = vec!["stacking_v1".into()];
    def.line_rules_v2 = None;
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    let c = Ctx { fx, probe, svc };
    let older = conf_text(&c.svc);
    assert_eq!(qm_service::testing::line_rules_passes(&c.svc), 1);
    assert_eq!(line_rules_change(&c.svc), None, "the output is the same");
    assert_eq!(c.svc.profile_get("default").unwrap().line_rules_v2, None);
    c.svc.line_rules_set(true).unwrap();
    assert_eq!(
        conf_text(&c.svc),
        older,
        "the newer rules give the same text"
    );
}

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
    Ctx { fx, probe, svc }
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

/// A rule that puts a mod's block above the block of a mod it requires warns; it wins.
#[test]
fn a_stack_rule_against_a_dependency_warns_and_wins() {
    let c = dumper_world();
    let draft = stack_rule(&c, TO_P, None, Some(GCORE_P));
    // TO is already above GCore in Legacy: the rule holds, and it still warns.
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        r.impact.relation_warnings.len(),
        1,
        "{:?}",
        r.impact.relation_warnings
    );
    let w = &r.impact.relation_warnings[0];
    assert_eq!((w.mod_id.as_str(), w.depends_on.as_str()), ("to", "gcore"));
    assert_eq!(
        w.text,
        "to requires gcore; putting to's block above gcore's may break it"
    );

    // In Dependencies TO goes below GCore; the rule puts it back above.
    c.svc.stacking_set(StackMode::Dependencies).unwrap();
    assert_eq!(stack_ids(&c), [DUMPER_P, GCORE_P, TO_P]);
    let view = c
        .svc
        .fix_create(stack_rule(&c, TO_P, None, Some(GCORE_P)))
        .unwrap();
    assert_eq!(stack_ids(&c), [DUMPER_P, TO_P, GCORE_P]);
    assert_eq!(view.status, FixStatus::Active);
}

/// A move that passes over a dependency warns too, though the rule names another block:
/// dragging TO to the top puts it above GCore, which it requires.
#[test]
fn a_stack_move_past_a_dependency_warns() {
    // GDumper runs before TO, so TO's block is the one the rule moves.
    let c = dumper_world_at(15);
    c.svc.stacking_set(StackMode::Dependencies).unwrap();
    assert_eq!(stack_ids(&c), [DUMPER_P, GCORE_P, TO_P]);
    let draft = stack_rule(&c, TO_P, None, Some(DUMPER_P));
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft],
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let ids = |v: &[qm_manager::StackBlock]| -> Vec<String> {
        v.iter().map(|b| b.patch_id.clone()).collect()
    };
    assert_eq!(r.impact.stack_changes.len(), 1);
    assert_eq!(
        ids(&r.impact.stack_changes[0].after),
        [TO_P, DUMPER_P, GCORE_P]
    );
    assert_eq!(
        r.impact.relation_warnings.len(),
        1,
        "{:?}",
        r.impact.relation_warnings
    );
    let w = &r.impact.relation_warnings[0];
    assert_eq!(
        (w.rule.as_str(), w.mod_id.as_str(), w.depends_on.as_str()),
        (TO_P, "to", "gcore")
    );
    assert_eq!(
        w.text,
        "to requires gcore; putting to's block above gcore's may break it"
    );

    // "GDumper below TO" binds on TO, applied later, as "TO above GDumper": the same move.
    let preview = |draft: FixDraft| {
        c.svc
            .simulation_preview(PreviewChanges {
                add_fixes: vec![draft],
                focus_file: Some("conf.lua".into()),
                ..Default::default()
            })
            .unwrap()
    };
    let r = preview(stack_rule(&c, DUMPER_P, Some(TO_P), None));
    assert_eq!(
        ids(&r.impact.stack_changes[0].after),
        [TO_P, DUMPER_P, GCORE_P]
    );
    assert_eq!(r.impact.relation_warnings.len(), 1);
    assert_eq!(r.impact.relation_warnings[0].rule, DUMPER_P);

    // A move that keeps every dependency above its dependent does not warn.
    let r = preview(stack_rule(&c, DUMPER_P, Some(GCORE_P), None));
    assert_eq!(r.impact.stack_changes.len(), 1);
    assert!(
        r.impact.relation_warnings.is_empty(),
        "{:?}",
        r.impact.relation_warnings
    );
}

/// A rule whose other block is not at its line does nothing and says what it waits for.
#[test]
fn a_stack_rule_without_the_other_block_waits() {
    let c = dumper_world();
    let view = c
        .svc
        .fix_create(stack_rule(&c, DUMPER_P, Some(TO_P), None))
        .unwrap();
    c.svc.patch_set_enabled(TO_P, false).unwrap();
    idle(&c.svc);
    assert_eq!(stack_ids(&c), [DUMPER_P, GCORE_P]);
    let list = c.svc.fixes_list().unwrap();
    let f = list
        .fixes
        .iter()
        .find(|f| f.id == view.id)
        .expect("the rule");
    assert!(
        matches!(&f.status, FixStatus::Waiting { mods } if mods[0].ends_with("at this line")),
        "{:?}",
        f.status
    );
    assert!(
        f.status_text.starts_with("Waiting for "),
        "{}",
        f.status_text
    );
}

/// A draft the rule cannot be made from is refused before anything is written.
#[test]
fn a_bad_stack_rule_draft_is_refused() {
    let c = dumper_world();
    let both = stack_rule(&c, DUMPER_P, Some(TO_P), Some(GCORE_P));
    assert_eq!(
        c.svc.fix_create(both).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let same = stack_rule(&c, DUMPER_P, Some(DUMPER_P), None);
    assert_eq!(
        c.svc.fix_create(same).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let mut off_line = stack_rule(&c, DUMPER_P, Some(TO_P), None);
    if let FixChangeDraft::StackRule { site, .. } = &mut off_line.change {
        site.context.clear();
    }
    assert_eq!(
        c.svc.fix_create(off_line).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

/// Three rules in a circle: one of them a stronger rule beats. It says so, not "Waiting".
#[test]
fn a_stack_rule_a_stronger_rule_beats_is_suspended() {
    let c = dumper_world();
    let mut ids = Vec::new();
    for (patch, below) in [(DUMPER_P, TO_P), (TO_P, GCORE_P), (GCORE_P, DUMPER_P)] {
        ids.push(
            c.svc
                .fix_create(stack_rule(&c, patch, Some(below), None))
                .unwrap()
                .id,
        );
    }
    idle(&c.svc);
    let list = c.svc.fixes_list().unwrap();
    let statuses: Vec<&FixStatus> = ids
        .iter()
        .map(|id| {
            &list
                .fixes
                .iter()
                .find(|f| &f.id == id)
                .expect("the rule")
                .status
        })
        .collect();
    assert!(
        statuses
            .iter()
            .all(|s| !matches!(s, FixStatus::Waiting { .. })),
        "{statuses:?}"
    );
    assert!(
        statuses.iter().any(
            |s| matches!(s, FixStatus::Suspended { reason } if reason.contains("overridden by a stronger rule"))
        ),
        "{statuses:?}"
    );
}
