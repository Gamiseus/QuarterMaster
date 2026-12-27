//! Service commands for the patch tools.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::{idle, patches, CONSOLE};
use qm_core::patch::order::OrderRule;
use qm_core::patch::InsertPosition;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, PatchState, PreviewChanges, Service};
use std::sync::Arc;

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
    Ctx { fx, svc }
}

fn conflict_ids(svc: &Service) -> Vec<String> {
    match svc.simulation_get() {
        Loadable::Ready(s) => s.conflicts.into_iter().map(|c| c.id).collect(),
        Loadable::Loading => panic!("simulation still loading"),
    }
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
