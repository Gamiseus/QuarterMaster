//! Service commands for the patch tools.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::{idle, patches, with_game_lua, CONSOLE};
use qm_core::patch::order::OrderRule;
use qm_core::patch::InsertPosition;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, PatchState, PreviewChanges, Service};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Rewrites the line CONSOLE wrote, so the two overlap; it needs CONSOLE to run first.
const FOLLOW_UP: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "follow"
requires = ["core:base"]
target = "conf.lua"
pattern = "t.console = true"
position = "at"
payload = "t.console = 1"
"#;

/// FOLLOW_UP without its `requires`, so an order rule can run it first.
const FOLLOW_UP_LOOSE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "follow"
target = "conf.lua"
pattern = "t.console = true"
position = "at"
payload = "t.console = 1"
"#;

/// Replaces the console line with four lines, two of them the same.
const DUPLICATES: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "conf.lua"
pattern = "t.console = false"
position = "at"
payload = "t.console = false\nlocal a = 1\nlocal a = 1\nlocal b = 2"
"#;

const MISSING: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
name = "lost"
target = "conf.lua"
pattern = "no such line"
position = "after"
payload = "-- added"
"#;

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    svc: Service,
}

/// Install `(id, load_priority, qm.toml)` mods, enable them all and warm every cache.
fn warmed(mods: &[(&str, i32, &str)]) -> Ctx {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    for (id, prio, toml) in mods {
        fx.add_mod_with_priority(id, "1.0.0", toml, Some(*prio));
    }
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|(id, _, _)| id.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn conflict_ids(svc: &Service) -> Vec<String> {
    match svc.simulation_get() {
        Loadable::Ready(s) => s.conflicts.into_iter().map(|c| c.id).collect(),
        Loadable::Loading => panic!("simulation still loading"),
    }
}

fn profile_files(c: &Ctx) -> (Vec<u8>, Vec<u8>) {
    let dir = c.fx.paths.profiles_dir.join("default");
    let read = |p: std::path::PathBuf| std::fs::read(p).unwrap_or_default();
    (
        read(dir.join("profile.json")),
        read(dir.join("Mods").join("qm").join("load-order.json")),
    )
}

#[test]
fn detail_has_required_by() {
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP)]);
    let base = c.svc.patch_detail("base").unwrap();
    assert_eq!(base.mod_id, "core");
    assert_eq!(base.required_by, ["follow"]);
    assert_eq!(base.positions.len(), 1);
    assert_eq!(
        (
            base.positions[0].target_file.as_str(),
            base.positions[0].index,
            base.positions[0].count
        ),
        ("conf.lua", 0, 2)
    );
    let follow = c.svc.patch_detail("addon:follow").unwrap();
    assert_eq!(follow.requires, ["core:base"]);
    assert_eq!(follow.positions[0].index, 1);
    assert!(!follow.disabled);
    assert_eq!(
        c.svc.patch_detail("nope").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn preview_never_writes() {
    let c = warmed(&[("core", 10, CONSOLE)]);
    let before = profile_files(&c);
    let sim_before = c.svc.simulation_get();
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            disable: vec!["base".into()],
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    // The preview sees the patch disabled...
    let file = r.file.expect("focus file");
    assert_eq!(
        file.records[0].status,
        qm_core::handshake::PatchOutcomeStatus::SkippedDisabled
    );
    // A stacking preview saves nothing either.
    c.svc
        .simulation_preview(PreviewChanges {
            stacking: Some(qm_core::handshake::StackMode::LoadOrder),
            ..Default::default()
        })
        .unwrap();
    // ...but nothing was saved and the cached simulation is the same.
    idle(&c.svc);
    assert_eq!(profile_files(&c), before);
    assert_eq!(
        format!("{:?}", c.svc.simulation_get()),
        format!("{sim_before:?}")
    );
    assert_eq!(patches(&c.svc, "core")[0].state, PatchState::Applied);
}

#[test]
fn preview_reports_resolved_conflicts() {
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP)]);
    let ids = conflict_ids(&c.svc);
    assert_eq!(ids.len(), 1, "{ids:?}");
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            disable: vec!["follow".into()],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(r.resolved, ids);
    assert!(r.new_conflicts.is_empty());
    assert!(r.conflicts.is_empty());
    assert!(r.file.is_none());
}

/// `follow` requires `core:base` in the same file, so turning `base` off skips `follow`
/// too. The disable preview lists it, and the cascade finds it through `required_by`.
#[test]
fn disable_preview_lists_the_partner() {
    use qm_core::handshake::PatchOutcomeStatus;
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP)]);
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            disable: vec!["base".into()],
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let follow = r
        .impact
        .patch_changes
        .iter()
        .find(|p| p.patch_id == "follow")
        .unwrap_or_else(|| panic!("{:?}", r.impact.patch_changes));
    assert_eq!(follow.before, Some(PatchOutcomeStatus::Applied));
    assert_eq!(follow.after, Some(PatchOutcomeStatus::SkippedByPolicy));
    let file = r.file.expect("focus file");
    let rec = file
        .records
        .iter()
        .find(|x| x.patch_id == "follow")
        .unwrap();
    assert_eq!(
        rec.warnings,
        ["needs_patch:core:base: needs 'core:base', which did not apply"]
    );
    // A profile rule cannot run it before what it requires.
    c.svc
        .patch_order_set(OrderRule {
            patch: "addon:follow".into(),
            before: vec!["core:base".into()],
            after: vec![],
        })
        .unwrap();
    idle(&c.svc);
    assert_eq!(patches(&c.svc, "addon")[0].state, PatchState::Applied);
    // Once applied, the skipped partner shows as skipped, not broken.
    c.svc.patch_set_enabled("base", false).unwrap();
    idle(&c.svc);
    let follow = patches(&c.svc, "addon")
        .into_iter()
        .find(|p| p.patch_id == "follow")
        .unwrap();
    assert_eq!(follow.state, PatchState::Skipped);
}

/// Opens a block in conf.lua that nothing closes.
const OPENS_IF: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "opener"
target = "conf.lua"
pattern = "t.console = true"
position = "after"
payload = "if t.console then"
"#;

#[test]
fn preview_reports_impact_and_refuses_to_resolve_by_breaking_a_file() {
    let fx = support::Fixture::new();
    if !with_game_lua(&fx) {
        eprintln!("lua51.dll not found; skipped");
        return;
    }
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    fx.add_mod_with_priority("core", "1.0.0", CONSOLE, Some(10));
    fx.add_mod_with_priority("addon", "1.0.0", FOLLOW_UP, Some(20));
    fx.add_mod_with_priority("opener", "1.0.0", OPENS_IF, Some(30));
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["core".into(), "addon".into()];
    def.disabled_patches = vec!["opener".into()];
    def.enabled_mods.push("opener".into());
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    let Loadable::Ready(sim) = svc.simulation_get() else {
        panic!("not ready")
    };
    assert!(sim.compile_check.ran, "{:?}", sim.compile_check);
    assert_eq!(sim.conflicts.len(), 1, "{:?}", sim.conflicts);
    let overlap = sim.conflicts[0].id.clone();

    // Disabling `follow` resolves the overlap; enabling `opener` at the same time breaks conf.lua.
    let r = svc
        .simulation_preview(PreviewChanges {
            disable: vec!["follow".into()],
            enable: vec!["opener".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(r.impact.breaks_file, "{:?} {:?}", r.impact, r.conflicts);
    assert_eq!(r.impact.compile_errors_new, vec!["conf.lua".to_string()]);
    assert!(
        r.resolved.is_empty(),
        "a change that breaks a file resolves nothing"
    );
    assert!(r.conflicts.iter().any(|c| c.kind == "compile_error"));
    assert_eq!(r.impact.files_changed, vec!["conf.lua".to_string()]);
    assert!(r
        .impact
        .patch_changes
        .iter()
        .any(|p| p.patch_id == "follow"));

    // Disabling `follow` alone is a clean fix.
    let r = svc
        .simulation_preview(PreviewChanges {
            disable: vec!["follow".into()],
            ..Default::default()
        })
        .unwrap();
    assert!(!r.impact.breaks_file);
    assert_eq!(r.resolved, vec![overlap]);
}

#[test]
fn anchor_candidates_counts_matches() {
    let c = warmed(&[("dup", 10, DUPLICATES)]);
    let got = c.svc.anchor_candidates("conf.lua", 2, 2, None).unwrap();
    let seen: Vec<(u32, &str, u32)> = got
        .iter()
        .map(|a| (a.line, a.text.as_str(), a.matches_in_file))
        .collect();
    assert_eq!(
        seen,
        [
            (1, "t.console = false", 1),
            (2, "local a = 1", 2),
            (3, "local a = 1", 2),
            (4, "local b = 2", 1)
        ]
    );
    assert_eq!(
        c.svc
            .anchor_candidates("nope.lua", 1, 2, None)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn glue_create_disables_base_and_remove_restores() {
    let c = warmed(&[("lost", 10, MISSING)]);
    let base = patches(&c.svc, "lost")[0].clone();
    assert_eq!(base.state, PatchState::Broken);

    let glue = c
        .svc
        .glue_patch_create(&base.patch_id, "t.console = false", InsertPosition::After)
        .unwrap();
    assert_eq!(glue.name, "Adjusted copy of lost");
    assert_eq!(
        glue.replaces_patch_id.as_deref(),
        Some(base.patch_id.as_str())
    );
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.glue_patches.len(), 1);
    assert!(p.disabled_patches.contains(&base.patch_id));
    idle(&c.svc);
    assert!(
        conflict_ids(&c.svc).is_empty(),
        "the glue patch applies cleanly"
    );

    c.svc.glue_patch_remove(&glue.id).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.glue_patches.is_empty());
    assert!(p.disabled_patches.is_empty(), "{:?}", p.disabled_patches);
    idle(&c.svc);
    assert_eq!(patches(&c.svc, "lost")[0].state, PatchState::Broken);
    assert_eq!(
        c.svc.glue_patch_remove(&glue.id).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn order_set_and_reset_roundtrip() {
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP_LOOSE)]);
    let rule = OrderRule {
        patch: "addon:follow".into(),
        before: vec!["core:base".into()],
        after: vec![],
    };
    c.svc.patch_order_set(rule.clone()).unwrap();
    // A second rule for the same patch replaces the first.
    c.svc.patch_order_set(rule.clone()).unwrap();
    assert_eq!(
        c.fx.paths.get_profile("default").unwrap().patch_order,
        [rule]
    );
    let (_, plan) = profile_files(&c);
    assert!(
        String::from_utf8(plan).unwrap().contains("addon:follow"),
        "staged into load-order.json"
    );
    idle(&c.svc);
    // Run first, the follow-up finds no `t.console = true` line.
    assert_eq!(patches(&c.svc, "addon")[0].state, PatchState::Broken);

    c.svc.patch_order_reset("addon:follow").unwrap();
    assert!(c
        .fx
        .paths
        .get_profile("default")
        .unwrap()
        .patch_order
        .is_empty());
    idle(&c.svc);
    assert_eq!(patches(&c.svc, "addon")[0].state, PatchState::Applied);

    let empty = OrderRule {
        patch: "addon:follow".into(),
        ..Default::default()
    };
    assert_eq!(
        c.svc.patch_order_set(empty).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn writes_refused_while_running() {
    let c = warmed(&[("lost", 10, MISSING), ("core", 20, CONSOLE)]);
    let lost = patches(&c.svc, "lost")[0].patch_id.clone();
    c.probe.set_running(Some(4242));
    let running = |e: qm_service::QmError| assert_eq!(e.kind, ErrorKind::GameRunning);
    running(
        c.svc
            .glue_patch_create(&lost, "t.console = false", InsertPosition::After)
            .unwrap_err(),
    );
    running(c.svc.glue_patch_remove("glue").unwrap_err());
    running(
        c.svc
            .patch_order_set(OrderRule {
                patch: "core:base".into(),
                before: vec![lost.clone()],
                after: vec![],
            })
            .unwrap_err(),
    );
    running(c.svc.patch_order_reset("core:base").unwrap_err());
    running(c.svc.patch_set_enabled_many(&[lost], false).unwrap_err());
    // Reads still work.
    assert!(c.svc.patch_detail("base").is_ok());
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// What a simulation says about `file`: its records, its lines and every conflict.
fn sim_view(
    file: Option<&qm_manager::SimulatedFileResult>,
    conflicts: &[qm_manager::DetectedConflict],
) -> String {
    let mut v = serde_json::json!({
        "file": file,
        "conflicts": conflicts,
    });
    // A fix gets a new id each time it is made, so a copy's record names another fix id in
    // the preview than after the commit.
    if let Some(records) = v["file"]["records"].as_array_mut() {
        for r in records {
            if let Some(o) = r.as_object_mut() {
                o.remove("fix_ids");
            }
        }
    }
    serde_json::to_string_pretty(&v).unwrap()
}

fn committed_view(svc: &Service, file: &str) -> String {
    idle(svc);
    let r = qm_service::testing::simulation_report(svc).expect("simulation");
    sim_view(
        r.files_touched.iter().find(|f| f.target_file == file),
        &r.conflicts,
    )
}

fn preview_view(svc: &Service, changes: PreviewChanges) -> String {
    let r = svc.simulation_preview(changes).unwrap();
    sim_view(r.file.as_ref(), &r.conflicts)
}

/// Rewrites the console line again: a third patch on the same line as FOLLOW_UP.
const SECOND_FOLLOW: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "second"
target = "conf.lua"
pattern = "t.console = true"
position = "after"
payload = "-- second"
"#;

#[test]
fn preview_equals_commit() {
    let file = "conf.lua";
    let focus = || Some(file.to_string());

    // disable
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP)]);
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            disable: vec!["follow".into()],
            focus_file: focus(),
            ..Default::default()
        },
    );
    c.svc
        .patch_set_enabled_many(&["follow".into()], false)
        .unwrap();
    assert_eq!(preview, committed_view(&c.svc, file), "disable");

    // enable (the same profile, now with `follow` off)
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            enable: vec!["follow".into()],
            focus_file: focus(),
            ..Default::default()
        },
    );
    c.svc
        .patch_set_enabled_many(&["follow".into()], true)
        .unwrap();
    assert_eq!(preview, committed_view(&c.svc, file), "enable");

    // a `mod:*` disable is expanded to the mod's patches
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            disable: vec!["addon:*".into()],
            focus_file: focus(),
            ..Default::default()
        },
    );
    c.svc
        .patch_set_enabled_many(&["follow".into()], false)
        .unwrap();
    assert_eq!(preview, committed_view(&c.svc, file), "mod:* disable");
    c.svc
        .patch_set_enabled_many(&["follow".into()], true)
        .unwrap();
    idle(&c.svc);

    // order rule
    let rule = OrderRule {
        patch: "addon:follow".into(),
        before: vec!["core:base".into()],
        after: vec![],
    };
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            order_rules: vec![rule.clone()],
            focus_file: focus(),
            ..Default::default()
        },
    );
    c.svc.patch_order_set(rule).unwrap();
    assert_eq!(preview, committed_view(&c.svc, file), "order rule");

    // glue: commit first to get the entry, undo it, then preview the same entry
    let c = warmed(&[("lost", 10, MISSING), ("other", 20, SECOND_FOLLOW)]);
    let base = patches(&c.svc, "lost")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&base, "t.console = false", InsertPosition::After)
        .unwrap();
    let committed = committed_view(&c.svc, file);
    c.svc.glue_patch_remove(&glue.id).unwrap();
    idle(&c.svc);
    assert_ne!(
        committed_view(&c.svc, file),
        committed,
        "the glue changes the file"
    );
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            glue_patches: vec![glue],
            focus_file: focus(),
            ..Default::default()
        },
    );
    assert_eq!(preview, committed, "glue");
}

#[test]
fn glue_waits_while_its_base_mod_is_off() {
    let c = warmed(&[("lost", 10, MISSING), ("other", 20, SECOND_FOLLOW)]);
    let base = patches(&c.svc, "lost")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&base, "t.console = false", InsertPosition::After)
        .unwrap();
    let runs = |svc: &Service| -> (bool, Vec<qm_core::handshake::FixBinding>) {
        idle(svc);
        let r = qm_service::testing::simulation_report(svc).expect("simulation");
        let ran = r
            .files_touched
            .iter()
            .flat_map(|f| &f.records)
            .any(|rec| rec.patch_id == glue.id);
        // The copy's base has a ref, so its disable and Bound entries are reported too; only
        // the copy's own waiting entry counts here.
        let unbound = r
            .fix_bindings
            .iter()
            .filter(|b| b.key.starts_with("glue:"))
            .filter(|b| b.status != qm_core::handshake::BindingStatus::Bound)
            .cloned()
            .collect();
        (ran, unbound)
    };
    assert_eq!(runs(&c.svc), (true, Vec::new()));

    c.svc.mod_set_enabled("lost", false).unwrap();
    let (ran, bindings) = runs(&c.svc);
    assert!(!ran, "the copy is skipped while its mod is off");
    assert_eq!(bindings.len(), 1, "{bindings:?}");
    assert_eq!(
        bindings[0].status,
        qm_core::handshake::BindingStatus::Waiting {
            mods: vec!["lost".into()]
        }
    );
    assert!(bindings[0].detail.starts_with("Waiting for lost"));

    c.svc.mod_set_enabled("lost", true).unwrap();
    assert_eq!(runs(&c.svc), (true, Vec::new()), "and runs again");
}

#[test]
fn raw_load_cache_invalidated_on_mod_change() {
    let c = warmed(&[("core", 10, CONSOLE), ("addon", 20, FOLLOW_UP)]);
    let ids = |svc: &Service| -> Vec<String> {
        qm_service::testing::raw_load(svc)
            .expect("raw load cached with the simulation")
            .mods
            .iter()
            .map(|m| m.id.clone())
            .collect()
    };
    assert_eq!(ids(&c.svc), ["addon", "core"]);
    c.svc.mod_set_enabled("addon", false).unwrap();
    idle(&c.svc);
    assert_eq!(ids(&c.svc), ["core"], "read again after the mod change");
    // The preview lays its plan over the new mods.
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let file = r.file.expect("focus file");
    let seen: Vec<&str> = file.records.iter().map(|r| r.patch_id.as_str()).collect();
    assert_eq!(seen, ["base"]);

    // A preview with no cached RawLoad reads the mods once and caches them.
    qm_service::testing::clear_raw_load(&c.svc);
    assert!(!qm_service::testing::cached(&c.svc).raw_load);
    let again = c
        .svc
        .simulation_preview(PreviewChanges {
            focus_file: Some("conf.lua".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(again.file.expect("focus file").records.len(), 1);
    assert_eq!(ids(&c.svc), ["core"]);
}

const AFTER_ONE: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"-- one\"\n";

#[test]
fn preview_equals_commit_for_a_renamed_duplicate() {
    // Two files of one mod give the same fallback id; the second gets its file as a suffix.
    let c = warmed(&[]);
    let dir = c.fx.tmp.path().join("src_mods").join("dup-1.0.0");
    std::fs::create_dir_all(dir.join("qm")).unwrap();
    std::fs::write(
        dir.join("mod.json"),
        r#"{"id": "dup", "name": "dup", "version": "1.0.0"}"#,
    )
    .unwrap();
    std::fs::write(dir.join("qm.toml"), AFTER_ONE).unwrap();
    std::fs::write(
        dir.join("qm").join("more.toml"),
        AFTER_ONE.replace("-- one", "-- two"),
    )
    .unwrap();
    c.fx.paths.import_mod_from_path(&dir, None, false).unwrap();
    // An old profile disabled the base id, which turns off both.
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["dup".into()];
    def.disabled_patches = vec!["dup:conf_lua:1".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    idle(&c.svc);
    let file = "conf.lua";
    let before = committed_view(&c.svc, file);
    assert!(!before.contains("-- two"), "{before}");

    let dup = "dup:conf_lua:1#qm/more.toml".to_string();
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            enable: vec![dup.clone()],
            focus_file: Some(file.to_string()),
            ..Default::default()
        },
    );
    c.svc.patch_set_enabled_many(&[dup], true).unwrap();
    let after = committed_view(&c.svc, file);
    assert_eq!(preview, after);
    // The legacy entry named both, so both come back on.
    assert!(after.contains("-- two"), "{after}");
    let def = c.fx.paths.get_profile("default").unwrap();
    assert!(
        def.disabled_patches.is_empty(),
        "{:?}",
        def.disabled_patches
    );
}

/// Game files for the adjusted copy tests: three `mark()` lines, and two lines that the
/// wildcard `local a = x * y` both matches.
const COPY_MAIN: &str =
    "mark()\nmark()\nmark()\nlocal a = x * y\nlocal a = x + y\nlove.audio.play(snd_halt)\n";

/// After every `mark()` (three places).
const THREE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "mark()"
position = "after"
payload = "-- three"
"#;

/// After the first line `local a = x * y` matches (a wildcard: it also matches `x + y`).
const STAR: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "local a = x * y"
position = "after"
payload = "-- star"
times = 1
"#;

/// A regex that reads its match (`$1`).
const CAPTURE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.regex]
target = "main.lua"
pattern = '(mark)\(\)'
position = "at"
payload = "$1_hook()"
times = 1
"#;

/// `warmed`, with `COPY_MAIN` as the game's main.lua.
fn warmed_copies(mods: &[(&str, i32, &str)]) -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", COPY_MAIN), ("conf.lua", "t.console = false\n")]);
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    for (id, prio, toml) in mods {
        fx.add_mod_with_priority(id, "1.0.0", toml, Some(*prio));
    }
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|(id, _, _)| id.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn main_records(svc: &Service) -> Vec<qm_core::handshake::PatchExecutionRecord> {
    idle(svc);
    let r = qm_service::testing::simulation_report(svc).expect("simulation");
    r.files_touched
        .iter()
        .find(|f| f.target_file == "main.lua")
        .map(|f| f.records.clone())
        .unwrap_or_default()
}

fn copy_pattern(glue: &qm_core::handshake::GluePatchEntry) -> qm_core::patch::PatternPatch {
    match &glue.patch {
        qm_core::patch::Patch::Pattern(p) => p.clone(),
        _ => panic!("a copy is a pattern patch"),
    }
}

/// A new copy runs as its base mod at the base's place, keeps every place of its
/// base (3 here, not 1), and its anchor matches only its own text.
#[test]
fn a_new_copy_runs_as_its_base_mod_and_keeps_its_sites() {
    let c = warmed_copies(&[("three", 10, THREE), ("star", 20, STAR)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    assert_eq!(glue.run_as, Some(qm_core::handshake::RunAs::Base));
    assert!(glue.exact);
    assert_eq!(glue.base_mod_id.as_deref(), Some("three"));
    assert_eq!(copy_pattern(&glue).times, Some(3));
    let recs = main_records(&c.svc);
    let rec = recs
        .iter()
        .find(|r| r.patch_id == glue.id)
        .expect("the copy runs");
    assert_eq!(rec.mod_id, "three");
    assert_eq!(rec.matched_count, 3);
    assert_eq!(rec.status, qm_core::handshake::PatchOutcomeStatus::Applied);
    assert_eq!(rec.fix_ids.len(), 1, "the copy's record names its fix");

    // An exact copy of the wildcard patch: one place, where the wildcard has two. The anchor
    // picker counts the line the same way (`count_matches`).
    let star = patches(&c.svc, "star")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&star, "local a = x * y", InsertPosition::Before)
        .unwrap();
    assert_eq!(copy_pattern(&glue).times, Some(1));
    let recs = main_records(&c.svc);
    let rec = recs
        .iter()
        .find(|r| r.patch_id == glue.id)
        .expect("the copy runs");
    assert_eq!(rec.matched_count, 1);
    assert_eq!(rec.mod_id, "star");
    let candidates = c.svc.anchor_candidates("main.lua", 1, 50, None).unwrap();
    let count = |text: &str| {
        candidates
            .iter()
            .find(|x| x.text.trim() == text)
            .map(|x| x.matches_in_file)
    };
    assert_eq!(count("local a = x * y"), Some(1));
    assert_eq!(count("local a = x + y"), Some(1));
}

/// A regex that reads its match is not copied; a rung places it instead.
#[test]
fn a_regex_that_reads_its_match_is_not_copied() {
    let c = warmed_copies(&[("rx", 10, CAPTURE)]);
    let base = patches(&c.svc, "rx")[0].patch_id.clone();
    let before = profile_files(&c);
    let err = c
        .svc
        .glue_patch_create(&base, "local a = x + y", InsertPosition::After)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(
        err.message.contains("uses parts of what it matches"),
        "{}",
        err.message
    );
    assert_eq!(profile_files(&c), before, "nothing written");
}

/// A regex that replaces text reads no capture but is not copied either: a copy would
/// replace the whole new line.
#[test]
fn a_regex_that_replaces_text_is_not_copied() {
    let c = warmed_copies(&[("rx", 10, CAPTURE.replace("$1_hook()", "hook()").as_str())]);
    let base = patches(&c.svc, "rx")[0].patch_id.clone();
    let before = profile_files(&c);
    let err = c
        .svc
        .glue_patch_create(&base, "local a = x + y", InsertPosition::After)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(
        err.message.contains("changes text inside a line"),
        "{}",
        err.message
    );
    assert_eq!(profile_files(&c), before, "nothing written");
}

/// A copy of a copy binds to the first copy's base and base mod, and replaces the older
/// copy instead of waiting for `qm_glue`. The older copy's fix stays, stopped by the newer one,
/// so undoing the newer copy brings it back.
#[test]
fn a_copy_of_a_copy_replaces_the_older_copy() {
    let c = warmed_copies(&[("three", 10, THREE)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let first = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    idle(&c.svc);
    let second = c
        .svc
        .glue_patch_create(&first.id, "local a = x + y", InsertPosition::After)
        .unwrap();
    assert_eq!(second.replaces_patch_id.as_deref(), Some(first.id.as_str()));
    assert_eq!(second.base_mod_id.as_deref(), Some("three"));
    assert_eq!(second.name, first.name);
    let p = c.fx.paths.get_profile("default").unwrap();
    let ids: Vec<&str> = p.glue_patches.iter().map(|g| g.id.as_str()).collect();
    assert_eq!(
        ids,
        [first.id.as_str(), second.id.as_str()],
        "the older copy's fix stays"
    );
    assert!(p.disabled_patches.contains(&base), "the base stays off");
    let recs = main_records(&c.svc);
    let rec = recs
        .iter()
        .find(|r| r.patch_id == second.id)
        .expect("the newer copy runs");
    assert_eq!(rec.mod_id, "three");
    // It keeps the older copy's `times` (3); its new line is there once.
    assert_eq!(rec.matched_count, 1);
    let copies = recs
        .iter()
        .filter(|r| r.patch_id.starts_with("glue:"))
        .count();
    assert_eq!(copies, 1, "only the newer copy runs");

    // Undo the newer copy: the older one runs again.
    let fix = rec.fix_ids.first().cloned().expect("the newer copy's fix");
    c.svc.fix_undo(&fix, false).unwrap();
    let recs = main_records(&c.svc);
    let running: Vec<&str> = recs
        .iter()
        .filter(|r| r.patch_id.starts_with("glue:") && r.matched_count > 0)
        .map(|r| r.patch_id.as_str())
        .collect();
    assert_eq!(running, [first.id.as_str()]);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.disabled_patches.contains(&base), "the base stays off");
}

/// A copy of an older copy made before copies kept their base's places (`times` 1) takes
/// the first copy's base's places, not the older copy's.
#[test]
fn a_copy_of_an_old_copy_keeps_the_first_bases_places() {
    let c = warmed_copies(&[("three", 10, THREE)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let first = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    assert_eq!(copy_pattern(&first).times, Some(3));
    // Make it an old copy: one place.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    for f in p.fixes.iter_mut() {
        let qm_core::lenient::Lenient::Ok(f) = f else {
            continue;
        };
        if let qm_manager::fixes::FixChange::AdjustedCopy { glue, .. } = &mut f.change {
            if let qm_core::patch::Patch::Pattern(x) = &mut glue.patch {
                x.times = Some(1);
            }
        }
    }
    qm_manager::fixes::sync_legacy(&mut p);
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let second = c
        .svc
        .glue_patch_create(&first.id, "mark()", InsertPosition::After)
        .unwrap();
    assert_eq!(copy_pattern(&second).times, Some(3));
}

/// Turns every adjusted copy of the profile into an old copy: it runs as `qm_glue`, names no
/// base mod and matches with wildcards.
fn make_copies_old(c: &Ctx) {
    let mut p = c.fx.paths.get_profile("default").unwrap();
    for f in p.fixes.iter_mut() {
        let qm_core::lenient::Lenient::Ok(f) = f else {
            continue;
        };
        if let qm_manager::fixes::FixChange::AdjustedCopy { glue, .. } = &mut f.change {
            glue.run_as = None;
            glue.base_mod_id = None;
            glue.exact = false;
        }
    }
    qm_manager::fixes::sync_legacy(&mut p);
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
}

fn run_like(glue_id: &str) -> qm_service::FixDraft {
    run_as(glue_id, qm_core::handshake::RunAs::Base)
}

fn run_as(glue_id: &str, run_as: qm_core::handshake::RunAs) -> qm_service::FixDraft {
    qm_service::FixDraft {
        change: qm_service::FixChangeDraft::AdjustedCopyRunAs {
            glue_id: glue_id.to_string(),
            run_as,
        },
        label: String::new(),
        source: qm_manager::fixes::FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

/// An old copy runs as `qm_glue` after every mod patch. The Fixes view offers "Run it
/// like <mod>"; its preview equals the commit, the copy's fix changes in place, and the copy
/// then runs as its base mod.
#[test]
fn an_old_copy_can_run_like_its_base_mod() {
    let c = warmed_copies(&[("three", 10, THREE), ("star", 20, STAR)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    let view = c.svc.fixes_list().unwrap();
    let row = view
        .fixes
        .iter()
        .find(|f| f.glue_id.as_deref() == Some(&glue.id));
    assert_eq!(
        row.unwrap().run_like_mod,
        None,
        "a new copy runs like its mod"
    );
    assert!(
        !row.unwrap().can_run_last,
        "it was made that way, not switched"
    );
    make_copies_old(&c);
    let rec = main_records(&c.svc)
        .into_iter()
        .find(|r| r.patch_id == glue.id)
        .expect("the old copy runs");
    assert_eq!(rec.mod_id, "qm_glue");
    let view = c.svc.fixes_list().unwrap();
    let row = view
        .fixes
        .iter()
        .find(|f| f.glue_id.as_deref() == Some(&glue.id))
        .cloned()
        .expect("the copy's row");
    assert_eq!(row.run_like_mod.as_deref(), Some("three"));
    let detail = c.svc.patch_detail(&glue.id).unwrap();
    assert_eq!(detail.mod_id, "qm_glue");
    assert_eq!(detail.base_mod_id, None);

    let before = profile_files(&c);
    let preview = preview_view(
        &c.svc,
        PreviewChanges {
            add_fixes: vec![run_like(&glue.id)],
            focus_file: Some("main.lua".to_string()),
            ..Default::default()
        },
    );
    assert_eq!(profile_files(&c), before, "the preview writes nothing");
    let made = c.svc.fix_create(run_like(&glue.id)).unwrap();
    assert_eq!(made.id, row.id, "the copy's fix changes in place");
    assert_eq!(made.label, row.label);
    assert_eq!(made.run_like_mod, None);
    assert_eq!(preview, committed_view(&c.svc, "main.lua"));
    let rec = main_records(&c.svc)
        .into_iter()
        .find(|r| r.patch_id == glue.id)
        .expect("the copy runs");
    assert_eq!(rec.mod_id, "three");
    assert_eq!(rec.fix_ids, std::slice::from_ref(&row.id));
    let p = c.fx.paths.get_profile("default").unwrap();
    let copy = p.glue_patches.iter().find(|g| g.id == glue.id).unwrap();
    assert_eq!(copy.run_as, Some(qm_core::handshake::RunAs::Base));
    assert_eq!(copy.base_mod_id.as_deref(), Some("three"));
    assert!(!copy.exact, "it keeps how it matches");
    assert!(p.disabled_patches.contains(&base), "the base stays off");
    let detail = c.svc.patch_detail(&glue.id).unwrap();
    assert_eq!(detail.mod_id, "three");
    assert_eq!(detail.base_mod_id.as_deref(), Some("three"));

    // The switched copy can go back to running last, in place again.
    assert!(made.can_run_last);
    let back = c
        .svc
        .fix_create(run_as(&glue.id, qm_core::handshake::RunAs::Legacy))
        .unwrap();
    assert_eq!(back.id, row.id);
    assert!(!back.can_run_last);
    assert_eq!(back.run_like_mod.as_deref(), Some("three"));
    let rec = main_records(&c.svc)
        .into_iter()
        .find(|r| r.patch_id == glue.id)
        .expect("the copy runs");
    assert_eq!(rec.mod_id, "qm_glue");
}

/// "Run it like <mod>" is refused for a copy that is gone or paused, and is not offered
/// on a copy a newer copy stands in for.
#[test]
fn run_like_is_refused_for_a_gone_or_paused_copy() {
    let c = warmed_copies(&[("three", 10, THREE)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let first = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    make_copies_old(&c);
    let err = c.svc.fix_create(run_like("glue:none")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    let second = c
        .svc
        .glue_patch_create(&first.id, "mark()", InsertPosition::After)
        .unwrap();
    make_copies_old(&c);
    let view = c.svc.fixes_list().unwrap();
    let like = |id: &str| {
        view.fixes
            .iter()
            .find(|f| f.glue_id.as_deref() == Some(id))
            .map(|f| f.run_like_mod.clone())
    };
    assert_eq!(
        like(&first.id),
        Some(None),
        "the newer copy stands in for it"
    );
    assert_eq!(like(&second.id), Some(Some("three".to_string())));

    let fix = view
        .fixes
        .iter()
        .find(|f| f.glue_id.as_deref() == Some(second.id.as_str()))
        .map(|f| f.id.clone())
        .unwrap();
    c.svc.fix_set_paused(&fix, true).unwrap();
    let before = profile_files(&c);
    let err = c.svc.fix_create(run_like(&second.id)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(err.message.contains("paused"), "{}", err.message);
    assert_eq!(profile_files(&c), before, "nothing written");
}

/// A crash in a copy points at its fix. "Test without" pauses the fix and leaves its
/// base mod on.
#[test]
fn a_crash_in_a_copy_pauses_its_fix_not_its_base_mod() {
    let c = warmed_copies(&[("three", 10, THREE)]);
    let base = patches(&c.svc, "three")[0].patch_id.clone();
    let glue = c
        .svc
        .glue_patch_create(&base, "mark()", InsertPosition::Before)
        .unwrap();
    let fix = main_records(&c.svc)
        .into_iter()
        .find(|r| r.patch_id == glue.id)
        .and_then(|r| r.fix_ids.first().cloned())
        .expect("the copy's fix");
    let crash = serde_json::json!({
        "id": "crash-copy", "timestamp": "2026-11-09T00:00:00Z", "crash_kind": "lua_runtime",
        "error_message": "main.lua:2: boom", "traceback": "", "crashing_file": "main.lua",
        "crashing_line": 2, "suspected_mod_id": "three", "suspected_patch_id": glue.id,
        "suspected_patch_name": glue.name, "code_snippet": [], "active_profile_id": "default",
        "active_mods": {}, "suspected_fix_ids": [fix], "suspected_adjusted_copy": true,
    });
    let dir = c.fx.paths.logs_dir.join("crashes");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("crash-copy.json"), crash.to_string()).unwrap();
    c.svc.crash_disable_suspect("crash-copy").unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(
        p.enabled_mods.contains(&"three".to_string()),
        "the base mod stays on"
    );
    let paused = qm_manager::fixes::find(&p, &fix).expect("the fix").paused;
    assert!(paused);
}

/// Installs mod `id` with load priority `prio` and a faction that replaces the allied side.
fn add_faction_mod(fx: &support::Fixture, id: &str, prio: i32, faction: &str, name: &str) {
    let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
    std::fs::create_dir_all(&dir).unwrap();
    let json = serde_json::json!({
        "id": id, "name": id, "version": "1.0.0", "load_priority": prio,
    });
    std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
    std::fs::write(dir.join("qm.toml"), "[manifest]\nversion = \"1.0.0\"\n").unwrap();
    std::fs::write(
        dir.join("faction.toml"),
        format!("schema = 1\nid = \"{faction}\"\nname = \"{name}\"\nreplaces = \"allied\"\n"),
    )
    .unwrap();
    fx.paths.import_mod_from_path(&dir, None, false).unwrap();
}

/// Two faction mods for the allied side: Blue Army (priority 60) is the one that runs.
fn two_factions() -> Ctx {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    add_faction_mod(&fx, "reds", 50, "red_army", "Red Army");
    add_faction_mod(&fx, "blues", 60, "blue_army", "Blue Army");
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["reds".into(), "blues".into()];
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn pick(id: &str, faction: &str, name: &str) -> Option<qm_service::FactionPick> {
    Some(qm_service::FactionPick {
        mod_id: id.into(),
        faction_id: faction.into(),
        name: name.into(),
    })
}

#[test]
fn a_load_order_preview_that_changes_the_faction_lists_it() {
    let c = two_factions();
    // Nothing that moves a mod changes the faction.
    let same = c.svc.simulation_preview(PreviewChanges::default()).unwrap();
    assert!(same.impact.faction_changes.is_empty());

    // "Load Red Army's mod before Blue Army's" gives reds the higher priority.
    let sug = qm_manager::ConflictResolutionSuggestion::SwapModOrder {
        move_mod_id: "reds".into(),
        before_mod_id: "blues".into(),
        move_patch_id: String::new(),
        suggested_priority: 70,
        explanation: String::new(),
    };
    c.svc.conflict_resolve(sug, None).unwrap();
    idle(&c.svc);
    let fix = c.svc.fixes_list().unwrap().fixes;
    let fix = fix.iter().find(|f| f.kind == "mod_order").unwrap();

    // Undoing that load order fix gives the allied side back to Blue Army.
    let undo = c.svc.fix_undo_preview(&fix.id).unwrap();
    let changes = undo.impact.faction_changes;
    let want = vec![qm_service::FactionChange {
        side: "allied".into(),
        before: pick("reds", "red_army", "Red Army"),
        after: pick("blues", "blue_army", "Blue Army"),
    }];
    assert_eq!(changes, want);
    let preview = c
        .svc
        .simulation_preview(PreviewChanges {
            remove_fixes: vec![fix.id.clone()],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(preview.impact.faction_changes, want);
}

#[test]
fn a_trial_without_the_faction_mod_lists_the_faction_change() {
    let c = two_factions();
    let changes = qm_manager::runs::TrialChanges {
        disable_mods: vec!["blues".into()],
        ..Default::default()
    };
    let preview = c.svc.trial_preview(changes).unwrap();
    assert_eq!(
        preview.impact.faction_changes,
        [qm_service::FactionChange {
            side: "allied".into(),
            before: pick("blues", "blue_army", "Blue Army"),
            after: pick("reds", "red_army", "Red Army"),
        }]
    );
    // Without either faction the side plays as the game's own.
    let changes = qm_manager::runs::TrialChanges {
        disable_mods: vec!["blues".into(), "reds".into()],
        ..Default::default()
    };
    let preview = c.svc.trial_preview(changes).unwrap();
    assert_eq!(preview.impact.faction_changes.len(), 1);
    assert_eq!(preview.impact.faction_changes[0].after, None);
}
