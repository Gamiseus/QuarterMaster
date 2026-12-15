//! The fix ledger through the service: migration, the fix commands, the
//! legacy commands' ledger entries and undo across restarts.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::{idle, CONSOLE};
use qm_core::handshake::{PatchOutcomeStatus, StackMode};
use qm_core::patch::edits::ApplyAs;
use qm_core::patch::order::OrderRule;
use qm_manager::fixes::{set_fail_migration, FixSource};
use qm_manager::ConflictResolutionSuggestion;
use qm_service::net::NetPolicy;
use qm_service::testing::{
    fail_next_suggestions, hold_pass, on_next_suggestions_pass, plan_views_built, FakeProbe,
    RecordingSink,
};
use qm_service::{
    ErrorKind, FixChangeDraft, FixDraft, FixStatus, FixesView, JobKind, LoadOrderUpdate, Loadable,
    PreviewChanges, QmEvent, Scope, Service,
};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const GCORE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "gcore:main_lua:16"
target = "main.lua"
pattern = "love.audio.play(snd_halt)"
position = "after"
payload = "-- gcore halt"
"#;

const TO: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "tactical_overhaul:main_lua:6"
target = "main.lua"
pattern = "love.audio.play(snd_halt)"
position = "before"
payload = "-- to halt"
"#;

/// Anchors on the line CONSOLE rewrites, so it breaks when it runs after it.
const ADDON: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "late"
target = "conf.lua"
pattern = "t.console = false"
position = "after"
payload = "-- addon"
"#;

const USERS_DISABLE: &str = "gcore:main_lua:16";

struct Ctx {
    fx: support::Fixture,
    probe: Arc<FakeProbe>,
    svc: Service,
}

fn service(fx: &support::Fixture, probe: Arc<FakeProbe>) -> Service {
    Service::new(fx.paths.clone(), Arc::new(RecordingSink::new()), probe)
        .with_net(NetPolicy::deny_all())
}

/// Installs a mod with `requires` in its mod.json.
fn add(fx: &support::Fixture, id: &str, name: &str, prio: i32, requires: &[&str], toml: &str) {
    let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
    std::fs::create_dir_all(&dir).unwrap();
    let req: serde_json::Map<String, serde_json::Value> = requires
        .iter()
        .map(|r| (r.to_string(), serde_json::json!("*")))
        .collect();
    let json = serde_json::json!({
        "id": id, "name": name, "version": "1.0.0", "load_priority": prio,
        "relationships": {"requires": req},
    });
    std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
    std::fs::write(dir.join("qm.toml"), toml).unwrap();
    fx.paths.import_mod_from_path(&dir, None, false).unwrap();
}

/// GCore and Tactical Overhaul (which requires GCore), enabled; `edit` changes the default
/// profile before the first activation. Every cache is warm.
fn warmed(edit: impl FnOnce(&mut qm_manager::ModProfile)) -> Ctx {
    warmed_with(edit, true).0
}

/// `warmed`, with the service's events; without `game_files` the game path points at no file,
/// so the game files are empty.
fn warmed_with(
    edit: impl FnOnce(&mut qm_manager::ModProfile),
    game_files: bool,
) -> (Ctx, Arc<RecordingSink>) {
    let fx = support::Fixture::new();
    if !game_files {
        let mut s = fx.paths.load_settings();
        s.game_exe_path = Some(fx.game_dir.join("missing.exe"));
        fx.paths.save_settings(&s).unwrap();
    }
    let probe = Arc::new(FakeProbe::new());
    let sink = Arc::new(RecordingSink::new());
    let svc =
        Service::new(fx.paths.clone(), sink.clone(), probe.clone()).with_net(NetPolicy::deny_all());
    add(&fx, "gcore", "GCore", 10, &[], GCORE);
    add(
        &fx,
        "tactical_overhaul",
        "Tactical Overhaul",
        20,
        &["gcore"],
        TO,
    );
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "tactical_overhaul".into()];
    edit(&mut def);
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    (Ctx { fx, probe, svc }, sink)
}

/// The user's profile from before the ledger: one disable.
fn users_profile(p: &mut qm_manager::ModProfile) {
    p.disabled_patches = vec![USERS_DISABLE.into()];
    p.fixes_version = 0;
}

/// Writes the profile back as one from before the ledger, with `disabled` (no activation).
fn unmigrate(c: &Ctx, disabled: &[&str]) {
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.fixes.clear();
    p.fix_journal.clear();
    p.fixes_version = 0;
    p.disabled_patches = disabled.iter().map(|s| s.to_string()).collect();
    c.fx.paths.save_profile(&p).unwrap();
}

fn profile_json(c: &Ctx) -> Vec<u8> {
    std::fs::read(c.fx.paths.profiles_dir.join("default").join("profile.json")).unwrap()
}

fn list(svc: &Service) -> FixesView {
    svc.fixes_list().unwrap()
}

/// The Fixes view once its suggestions are made: the first read starts the `FixSuggestions`
/// job and does not wait for it.
fn list_suggested(svc: &Service) -> FixesView {
    let first = list(svc);
    idle(svc);
    let v = list(svc);
    assert!(!v.suggestions_pending, "{first:?}");
    v
}

fn disable(patch: &str) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::Disable {
            patch_id: patch.into(),
        },
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

fn order(patch: &str, before: &str) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::Order {
            rule: OrderRule {
                patch: patch.into(),
                before: vec![before.into()],
                after: Vec::new(),
            },
        },
        ..disable(patch)
    }
}

#[test]
fn the_users_profile_migrates_once_on_activation() {
    let c = warmed(users_profile);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 1);
    assert!(c
        .fx
        .paths
        .profiles_dir
        .join("default")
        .join("profile.json.pre-fixes-v1.bak")
        .is_file());
    let v = list(&c.svc);
    assert!(v.migrated && v.migration_error.is_none());
    assert_eq!(v.fixes.len(), 1);
    let f = &v.fixes[0];
    assert_eq!(
        (f.kind.as_str(), f.source),
        ("disable", FixSource::Migrated)
    );
    assert_eq!(f.status, FixStatus::Active);
    assert_eq!(f.status_text, "Working");
    assert_eq!(f.target_file.as_deref(), Some("main.lua"));
    let label = f.patch.as_ref().unwrap();
    assert_eq!(label.mod_name.as_deref(), Some("GCore"));
    assert!(f.drift.is_none() && !f.legacy && f.can_export);
    assert_eq!(v.journal.len(), 1);
    assert_eq!(v.journal[0].op, "migrated");

    // The game still has the patch off, through a ref.
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert!(plan.is_disabled(&[USERS_DISABLE]));
    assert!(plan.refs.contains_key(USERS_DISABLE));

    // With the vanilla files cached, activating again imports nothing new.
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let again = list(&c.svc);
    assert_eq!(again.fixes[0].id, f.id);
    assert_eq!(again.journal.len(), 1);
}

#[test]
fn migration_with_cached_vanilla_files() {
    let c = warmed(|_| {});
    unmigrate(&c, &[USERS_DISABLE]);
    // The vanilla files are cached now, so the text guard runs too.
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let v = list(&c.svc);
    assert!(v.migrated, "{:?}", v.migration_error);
    assert_eq!(v.fixes.len(), 1);
}

#[test]
fn migration_abort_keeps_schema_0_and_the_legacy_plan() {
    let c = warmed(|_| {});
    unmigrate(&c, &[USERS_DISABLE]);
    set_fail_migration(true);
    let r = c.svc.profile_activate("default");
    set_fail_migration(false);
    r.unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 0);
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert!(plan.is_disabled(&[USERS_DISABLE]));
    assert!(plan.refs.is_empty());
    let v = list(&c.svc);
    assert!(!v.migrated);
    assert!(v.migration_error.unwrap().contains("stopped"));
}

#[test]
fn fix_create_on_unmigrated_profile() {
    let c = warmed(|_| {});
    unmigrate(&c, &[USERS_DISABLE]);
    let before = profile_json(&c);

    set_fail_migration(true);
    let e = c
        .svc
        .fix_create(disable("tactical_overhaul:main_lua:6"))
        .unwrap_err();
    let v = list(&c.svc);
    set_fail_migration(false);
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(
        e.message
            .starts_with("Your existing fixes could not be imported yet: "),
        "{}",
        e.message
    );
    assert!(e.message.contains("stopped"));
    assert_eq!(profile_json(&c), before, "nothing saved");
    // The Fixes view shows the legacy fields, read-only.
    assert!(!v.migrated);
    assert_eq!(v.fixes.len(), 1);
    assert_eq!(v.fixes[0].id, "legacy:disabled_patches:0");
    assert!(v.fixes[0].legacy && !v.fixes[0].can_export);

    // Without the failure the migration runs first, then the new fix is added.
    let made = c
        .svc
        .fix_create(disable("tactical_overhaul:main_lua:6"))
        .unwrap();
    assert_eq!(made.kind, "disable");
    let v = list(&c.svc);
    assert!(v.migrated);
    let sources: Vec<FixSource> = v.fixes.iter().map(|f| f.source).collect();
    assert_eq!(sources, [FixSource::Migrated, FixSource::Resolver]);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        p.disabled_patches,
        [USERS_DISABLE, "tactical_overhaul:main_lua:6"]
    );
}

#[test]
fn preview_add_fixes_on_unmigrated_profile() {
    let c = warmed(|_| {});
    unmigrate(&c, &[]);
    let before = profile_json(&c);
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![disable("tactical_overhaul:main_lua:6")],
            focus_file: Some("main.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let file = r.file.expect("focus file");
    let rec = file
        .records
        .iter()
        .find(|r| r.patch_id == "tactical_overhaul:main_lua:6")
        .unwrap();
    assert_eq!(rec.status, PatchOutcomeStatus::SkippedDisabled);
    idle(&c.svc);
    assert_eq!(profile_json(&c), before, "migrated in memory only");
    assert_eq!(c.fx.paths.get_profile("default").unwrap().fixes_version, 0);
}

#[test]
fn fix_create_then_restart_keeps_fix_and_undo() {
    let c = warmed(|_| {});
    let mut draft = disable("tactical_overhaul:main_lua:6");
    draft.conflict_id = Some("conflict-1".into());
    draft.label = "Turn off Tactical Overhaul's halt line".into();
    let made = c.svc.fix_create(draft).unwrap();
    assert_eq!(made.label, "Turn off Tactical Overhaul's halt line");
    idle(&c.svc);

    // A new service reads everything from disk.
    let svc = service(&c.fx, c.probe.clone());
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    let v = list(&svc);
    let f = v.fixes.iter().find(|f| f.id == made.id).expect("kept");
    assert_eq!(f.provenance.conflict_id.as_deref(), Some("conflict-1"));
    let preview = svc.fix_undo_preview(&made.id).unwrap();
    assert!(preview.also_undoes.is_empty() && preview.asks.is_empty());
    assert_eq!(preview.impact.files_changed, ["main.lua"]);
    svc.fix_undo(&made.id, false).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.disabled_patches.is_empty());
    assert!(list(&svc).fixes.is_empty());
    assert_eq!(
        svc.fix_undo(&made.id, false).unwrap_err().kind,
        ErrorKind::NotFound
    );
    idle(&svc);
}

#[test]
fn undo_with_a_later_fix_on_the_same_patch_asks_first() {
    let c = warmed(|_| {});
    let a = c
        .svc
        .fix_create(order("tactical_overhaul:main_lua:6", "gcore:main_lua:16"))
        .unwrap();
    let mut later = disable("tactical_overhaul:main_lua:6");
    later.source = FixSource::PatchToggle;
    let b = c.svc.fix_create(later).unwrap();
    idle(&c.svc);
    let preview = c.svc.fix_undo_preview(&a.id).unwrap();
    assert_eq!(preview.also_undoes, std::slice::from_ref(&b.id));
    let e = c.svc.fix_undo(&a.id, false).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict);
    assert_eq!(list(&c.svc).fixes.len(), 2, "nothing undone");
    c.svc.fix_undo(&a.id, true).unwrap();
    assert!(list(&c.svc).fixes.is_empty(), "both undone");
    idle(&c.svc);
}

/// CONSOLE in `core` and ADDON in `addon`, with the Tier 1 conflict between them.
fn swap_world() -> (Ctx, String, ConflictResolutionSuggestion) {
    let fx = support::Fixture::new();
    let probe = Arc::new(FakeProbe::new());
    let svc = service(&fx, probe.clone());
    add(&fx, "core", "Core", 10, &[], CONSOLE);
    add(&fx, "addon", "Addon", 20, &[], ADDON);
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["core".into(), "addon".into()];
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    let (id, sug) = tier1(&svc);
    (Ctx { fx, probe, svc }, id, sug)
}

fn tier1(svc: &Service) -> (String, ConflictResolutionSuggestion) {
    let Loadable::Ready(sim) = svc.simulation_get() else {
        panic!("not ready")
    };
    sim.conflicts
        .iter()
        .find_map(|c| {
            c.suggestions
                .iter()
                .find(|s| matches!(s, ConflictResolutionSuggestion::SwapModOrder { .. }))
                .map(|s| (c.id.clone(), s.clone()))
        })
        .unwrap_or_else(|| panic!("no Tier 1 suggestion: {:?}", sim.conflicts))
}

#[test]
fn tier1_swap_undo_after_restart() {
    let (c, conflict, sug) = swap_world();
    c.svc.conflict_resolve(sug, None).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        p.user_load_after.get("core"),
        Some(&vec!["addon".to_string()])
    );
    let prio = *p.mod_priorities.get("addon").unwrap();
    idle(&c.svc);

    let svc = service(&c.fx, c.probe.clone());
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    let v = list(&svc);
    assert_eq!(v.fixes.len(), 1);
    let f = &v.fixes[0];
    assert_eq!(f.kind, "mod_order");
    assert_eq!(f.provenance.conflict_id.as_deref(), Some(conflict.as_str()));
    assert_eq!(f.status, FixStatus::Active);
    svc.fix_undo(&f.id, false).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.user_load_after.is_empty());
    assert!(!p.mod_priorities.contains_key("addon"), "{prio}");
    idle(&svc);

    // Resolve again, then change the load order by hand: undo asks first.
    let (_, sug) = tier1(&svc);
    svc.conflict_resolve(sug, None).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    let mut prios = p.mod_priorities.clone();
    prios.insert("addon".into(), 7);
    svc.load_order_set(LoadOrderUpdate {
        mod_priorities: prios,
        user_load_after: p.user_load_after.clone(),
        locked_mods: Vec::new(),
        separators: Vec::new(),
    })
    .unwrap();
    idle(&svc);
    let f = list(&svc).fixes.remove(0);
    assert!(
        matches!(f.status, FixStatus::NeedsReview { .. }),
        "{:?}",
        f.status
    );
    let preview = svc.fix_undo_preview(&f.id).unwrap();
    assert_eq!(preview.asks.len(), 1, "{:?}", preview.asks);
    assert_eq!(
        svc.fix_undo(&f.id, false).unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(list(&svc).fixes.len(), 1, "nothing touched");
    svc.fix_undo(&f.id, true).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.user_load_after.is_empty());
    assert_eq!(
        p.mod_priorities.get("addon"),
        Some(&7),
        "the user's priority stays"
    );
    idle(&svc);
}

#[test]
fn drift_shows_old_and_new() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    // GCore changes its patch on disk.
    let gcore =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == "gcore")
            .unwrap();
    std::fs::write(
        gcore.install_path.join("qm.toml"),
        GCORE.replace("-- gcore halt", "-- gcore halt v2"),
    )
    .unwrap();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let f = list(&c.svc).fixes.into_iter().find(|f| f.id == id).unwrap();
    assert!(
        matches!(f.status, FixStatus::NeedsReview { .. }),
        "{:?}",
        f.status
    );
    let drift = f.drift.expect("drift");
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0].role, "fix");
    assert_eq!(drift[0].before.payload, "-- gcore halt");
    assert_eq!(drift[0].after.payload, "-- gcore halt v2");
    assert!(!f.can_export);
    assert_eq!(
        f.export_blocked_reason.as_deref(),
        Some("Review this fix first.")
    );
    // It stays off.
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.disabled_patches, [USERS_DISABLE]);

    // Accepting pins the new text.
    let f = c.svc.fix_accept(&id).unwrap();
    assert!(f.drift.is_none());
    assert_eq!(f.status, FixStatus::Active);
    idle(&c.svc);
}

#[test]
fn relation_warning_for_order_against_requires() {
    let c = warmed(|_| {});
    let warn = |changes: PreviewChanges| c.svc.simulation_preview(changes).unwrap().impact;
    // Tactical Overhaul requires GCore; running its patch first warns.
    let impact = warn(PreviewChanges {
        add_fixes: vec![order("tactical_overhaul:main_lua:6", "gcore:main_lua:16")],
        ..Default::default()
    });
    assert_eq!(
        impact.relation_warnings.len(),
        1,
        "{:?}",
        impact.relation_warnings
    );
    let w = &impact.relation_warnings[0];
    assert_eq!(
        (w.mod_id.as_str(), w.depends_on.as_str()),
        ("tactical_overhaul", "gcore")
    );
    assert_eq!(
        w.text,
        "Tactical Overhaul requires GCore; this runs Tactical Overhaul's patch before GCore's"
    );
    // The legacy field too.
    let impact = warn(PreviewChanges {
        order_rules: vec![OrderRule {
            patch: "gcore:main_lua:16".into(),
            before: Vec::new(),
            after: vec!["tactical_overhaul:main_lua:6".into()],
        }],
        ..Default::default()
    });
    assert_eq!(impact.relation_warnings.len(), 1);
    // The order the relation asks for does not.
    let impact = warn(PreviewChanges {
        add_fixes: vec![order("gcore:main_lua:16", "tactical_overhaul:main_lua:6")],
        ..Default::default()
    });
    assert!(impact.relation_warnings.is_empty());

    // Tier 1 refuses such a load order.
    let sug = ConflictResolutionSuggestion::SwapModOrder {
        move_mod_id: "tactical_overhaul".into(),
        before_mod_id: "gcore".into(),
        move_patch_id: "tactical_overhaul:main_lua:6".into(),
        suggested_priority: 5,
        explanation: String::new(),
    };
    let e = c.svc.conflict_resolve(sug, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(
        e.message.contains("Tactical Overhaul needs GCore"),
        "{}",
        e.message
    );
}

#[test]
fn profile_code_has_no_fixes() {
    let c = warmed(users_profile);
    let code = c.svc.profile_export_code("default").unwrap().code;
    c.svc
        .profile_import_code(&code, "Imported".into(), None)
        .unwrap();
    assert!(c.svc.jobs().wait_idle(std::time::Duration::from_secs(60)));
    let p = c.fx.paths.get_profile("imported").unwrap();
    assert!(p.fixes.is_empty());
    assert_eq!(p.fixes_version, 1);
    assert_eq!(p.stacking, Some(StackMode::Dependencies));
    assert!(p.disabled_patches.is_empty());
}

#[test]
fn legacy_commands_write_ledger_entries() {
    let c = warmed(|_| {});
    c.svc
        .patch_set_enabled("tactical_overhaul:main_lua:6", false)
        .unwrap();
    c.svc
        .patch_order_set(OrderRule {
            patch: "gcore:main_lua:16".into(),
            before: vec!["tactical_overhaul:main_lua:6".into()],
            after: Vec::new(),
        })
        .unwrap();
    let v = list(&c.svc);
    let got: Vec<(&str, FixSource)> = v
        .fixes
        .iter()
        .map(|f| (f.kind.as_str(), f.source))
        .collect();
    assert_eq!(
        got,
        [
            ("disable", FixSource::PatchToggle),
            ("order", FixSource::OrderView)
        ]
    );
    c.svc.patch_order_reset("gcore:main_lua:16").unwrap();
    c.svc
        .patch_set_enabled("tactical_overhaul:main_lua:6", true)
        .unwrap();
    assert!(list(&c.svc).fixes.is_empty());
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.disabled_patches.is_empty() && p.patch_order.is_empty());
    idle(&c.svc);
}

#[test]
fn a_legacy_adjusted_copy_names_its_glue_and_profile() {
    let c = warmed(users_profile);
    unmigrate(&c, &[USERS_DISABLE]);
    set_fail_migration(true);
    let made = c.svc.glue_patch_create(
        USERS_DISABLE,
        "love.audio.play(snd_halt)",
        qm_core::patch::InsertPosition::Before,
    );
    let v = list(&c.svc);
    let removed = made.as_ref().ok().map(|g| c.svc.glue_patch_remove(&g.id));
    let after = list(&c.svc);
    set_fail_migration(false);
    let glue = made.unwrap();
    assert_eq!(v.profile_id, "default");
    assert!(!v.migrated);
    let row = v
        .fixes
        .iter()
        .find(|f| f.kind == "adjusted_copy")
        .unwrap_or_else(|| panic!("no copy: {:?}", v.fixes));
    assert!(row.legacy);
    // The Fixes view removes a legacy copy with the command that made it.
    assert_eq!(row.glue_id.as_deref(), Some(glue.id.as_str()));
    removed.unwrap().unwrap();
    assert!(after.fixes.iter().all(|f| f.kind != "adjusted_copy"));
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 0);
    assert!(p.glue_patches.is_empty());
    idle(&c.svc);
}

#[test]
fn pause_resume_and_journal_undo() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    let f = c.svc.fix_set_paused(&id, true).unwrap();
    assert_eq!(f.status, FixStatus::Paused);
    assert!(c
        .fx
        .paths
        .get_profile("default")
        .unwrap()
        .disabled_patches
        .is_empty());
    c.svc.fix_set_paused(&id, false).unwrap();
    assert_eq!(
        c.fx.paths.get_profile("default").unwrap().disabled_patches,
        [USERS_DISABLE]
    );

    // A later fix: undoing the import would lose it, so it is refused and nothing changes.
    let later = c
        .svc
        .fix_create(disable("tactical_overhaul:main_lua:6"))
        .unwrap();
    let before = profile_json(&c);
    let e = c.svc.fix_journal_undo(0, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
    assert_eq!(profile_json(&c), before);
    // A paused imported fix is a change since the import too.
    c.svc.fix_undo(&later.id, false).unwrap();
    c.svc.fix_set_paused(&id, true).unwrap();
    assert_eq!(
        c.svc.fix_journal_undo(0, None).unwrap_err().kind,
        ErrorKind::Conflict
    );
    c.svc.fix_set_paused(&id, false).unwrap();

    // The load order is edited after the import; undoing the import keeps that edit.
    let p = c.fx.paths.get_profile("default").unwrap();
    let mut prios = p.mod_priorities.clone();
    prios.insert("tactical_overhaul".into(), 33);
    c.svc
        .load_order_set(LoadOrderUpdate {
            mod_priorities: prios,
            user_load_after: p.user_load_after.clone(),
            locked_mods: Vec::new(),
            separators: Vec::new(),
        })
        .unwrap();
    idle(&c.svc);

    // Nothing since: the fields from before come back and stay unimported.
    c.svc.fix_journal_undo(0, None).unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.disabled_patches, [USERS_DISABLE]);
    assert_eq!(p.fixes_version, 0);
    assert!(p.fixes.is_empty() && p.fix_journal.is_empty());
    assert_eq!(p.mod_priorities.get("tactical_overhaul"), Some(&33));
    let v = list(&c.svc);
    assert!(!v.migrated);
    assert_eq!(
        v.migration_error.as_deref(),
        Some(qm_manager::fixes::IMPORT_UNDONE)
    );
    // The legacy commands keep working on the legacy fields.
    c.svc
        .patch_set_enabled("tactical_overhaul:main_lua:6", false)
        .unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 0);
    assert_eq!(
        p.disabled_patches,
        [USERS_DISABLE, "tactical_overhaul:main_lua:6"]
    );
    // Retry import brings the ledger back.
    let v = c.svc.fixes_import().unwrap();
    assert!(v.migrated && v.migration_error.is_none());
    assert_eq!(v.fixes.len(), 2);
    assert_ne!(v.fixes[0].id, id);
    assert_eq!(
        c.svc.fix_journal_undo(5, None).unwrap_err().kind,
        ErrorKind::NotFound
    );
    idle(&c.svc);
}

#[test]
fn a_patch_turned_back_on_outside_the_ledger_stays_on() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    // The old launcher turns the patch back on in profile.json.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.disabled_patches.clear();
    c.fx.paths.save_profile(&p).unwrap();
    let v = list(&c.svc);
    assert_eq!(v.fixes[0].status, FixStatus::Paused);
    c.svc
        .patch_set_enabled("tactical_overhaul:main_lua:6", false)
        .unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.disabled_patches, ["tactical_overhaul:main_lua:6"]);
    let f = list(&c.svc).fixes.into_iter().find(|f| f.id == id).unwrap();
    assert!(f.paused);
    idle(&c.svc);
}

#[test]
fn a_load_order_change_cannot_be_paused() {
    let (c, _, sug) = swap_world();
    c.svc.conflict_resolve(sug, None).unwrap();
    idle(&c.svc);
    let f = list(&c.svc).fixes.remove(0);
    assert_eq!(f.kind, "mod_order");
    let e = c.svc.fix_set_paused(&f.id, true).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert_eq!(list(&c.svc).fixes[0].status, FixStatus::Active);
    idle(&c.svc);
}

#[test]
fn fix_create_many_is_one_write() {
    let c = warmed(|_| {});
    let drafts = vec![
        disable(USERS_DISABLE),
        disable("tactical_overhaul:main_lua:6"),
    ];
    let made = c.svc.fix_create_many(drafts).unwrap();
    assert_eq!(made.len(), 2);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        p.disabled_patches,
        [USERS_DISABLE, "tactical_overhaul:main_lua:6"]
    );
    idle(&c.svc);

    // One bad draft: nothing is written.
    let before = profile_json(&c);
    let e = c
        .svc
        .fix_create_many(vec![
            order(USERS_DISABLE, "tactical_overhaul:main_lua:6"),
            disable(""),
        ])
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert_eq!(profile_json(&c), before);

    // Refused while the game runs.
    c.probe.set_running(Some(4242));
    assert_eq!(
        c.svc.fix_create_many(vec![disable("x")]).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_suggestion_applies_in_one_write_and_keeps_later_fixes() {
    let c = warmed(|_| {});
    let a = c
        .svc
        .fix_create(order("tactical_overhaul:main_lua:6", "gcore:main_lua:16"))
        .unwrap();
    let mut later = disable("tactical_overhaul:main_lua:6");
    later.source = FixSource::PatchToggle;
    let b = c.svc.fix_create(later).unwrap();
    idle(&c.svc);

    // A bad draft or a fix that is gone: nothing is written, the removes included.
    let before = profile_json(&c);
    let e = c
        .svc
        .fix_suggestion_apply(vec![disable("")], vec![a.id.clone()])
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert_eq!(profile_json(&c), before);
    let e = c
        .svc
        .fix_suggestion_apply(Vec::new(), vec!["fx_none".into()])
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    assert_eq!(profile_json(&c), before);

    // Only the listed fix is undone; the later one on the same patch stays.
    let made = c
        .svc
        .fix_suggestion_apply(vec![disable(USERS_DISABLE)], vec![a.id.clone()])
        .unwrap();
    assert_eq!(made.len(), 1);
    let ids: Vec<String> = list(&c.svc).fixes.iter().map(|f| f.id.clone()).collect();
    assert!(!ids.contains(&a.id), "{ids:?}");
    assert!(ids.contains(&b.id), "{ids:?}");
    assert_eq!(ids.len(), 2, "{ids:?}");
    idle(&c.svc);
}

#[test]
fn rebind_points_the_fix_at_another_patch() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    let f = c
        .svc
        .fix_rebind(&id, "tactical_overhaul:main_lua:6")
        .unwrap();
    assert_eq!(f.patch.unwrap().patch_id, "tactical_overhaul:main_lua:6");
    assert_eq!(
        c.fx.paths.get_profile("default").unwrap().disabled_patches,
        ["tactical_overhaul:main_lua:6"]
    );
    assert_eq!(
        c.svc.fix_rebind(&id, "nope").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    idle(&c.svc);
}

#[test]
fn glue_from_the_resolver_records_its_conflict() {
    let (c, conflict, _) = swap_world();
    let glue = c
        .svc
        .glue_patch_create_for(
            "late",
            "t.console = true",
            qm_core::patch::InsertPosition::After,
            Some(&conflict),
        )
        .unwrap();
    idle(&c.svc);
    // A new Service from disk still knows which conflict the copy resolved.
    let svc = service(&c.fx, c.probe.clone());
    let v = list(&svc);
    let f = v
        .fixes
        .iter()
        .find(|f| f.kind == "adjusted_copy")
        .unwrap_or_else(|| panic!("no copy: {:?}", v.fixes));
    assert_eq!(f.provenance.conflict_id.as_deref(), Some(conflict.as_str()));
    assert!(f.provenance.conflict_kind.is_some());
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.glue_patches[0].id, glue.id);
    // Without a conflict id the copy records none, as before.
    c.svc.glue_patch_remove(&glue.id).unwrap();
    c.svc.warm_mods();
    idle(&c.svc);
    c.svc
        .glue_patch_create(
            "late",
            "t.console = true",
            qm_core::patch::InsertPosition::After,
        )
        .unwrap();
    let v = list(&c.svc);
    let f = v.fixes.iter().find(|f| f.kind == "adjusted_copy").unwrap();
    assert!(f.provenance.conflict_id.is_none());
    idle(&c.svc);
}

#[test]
fn fixes_import_retries_the_import() {
    let c = warmed(|_| {});
    unmigrate(&c, &[USERS_DISABLE]);
    set_fail_migration(true);
    let e = c.svc.fixes_import().unwrap_err();
    set_fail_migration(false);
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(e.message.contains("stopped"), "{}", e.message);
    assert_eq!(c.fx.paths.get_profile("default").unwrap().fixes_version, 0);

    let v = c.svc.fixes_import().unwrap();
    assert!(v.migrated && v.migration_error.is_none());
    assert_eq!(v.fixes.len(), 1);
    assert_eq!(v.fixes[0].source, FixSource::Migrated);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 1);
    assert!(p.migration_error.is_none());
    idle(&c.svc);
}

#[test]
fn fix_reads_never_write() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    let before = profile_json(&c);
    list(&c.svc);
    c.svc.fix_undo_preview(&id).unwrap();
    idle(&c.svc);
    assert_eq!(profile_json(&c), before);
}

#[test]
fn fix_writes_refused_while_running() {
    let c = warmed(users_profile);
    let id = list(&c.svc).fixes[0].id.clone();
    c.probe.set_running(Some(4242));
    let running = |e: qm_service::QmError| assert_eq!(e.kind, ErrorKind::GameRunning);
    running(
        c.svc
            .fix_create(disable("tactical_overhaul:main_lua:6"))
            .unwrap_err(),
    );
    running(c.svc.fix_undo(&id, true).unwrap_err());
    running(c.svc.fix_journal_undo(0, None).unwrap_err());
    running(c.svc.fix_set_paused(&id, true).unwrap_err());
    running(c.svc.fix_accept(&id).unwrap_err());
    running(c.svc.fix_rebind(&id, USERS_DISABLE).unwrap_err());
    running(c.svc.fixes_import().unwrap_err());
    // Reads still work.
    assert_eq!(list(&c.svc).fixes.len(), 1);
    c.probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// An Order fix that puts Tactical Overhaul's patch before the
/// GCore patch it is anchored on is ignored, the simulation reports it, and the fix needs
/// review. The Anchor fix itself works.
#[test]
fn an_order_fix_against_an_anchor_fix_needs_review() {
    use qm_core::patch::anchor::Rung;
    use qm_core::patch::fingerprint::PatchRef;
    use qm_core::patch::InsertPosition;
    use qm_manager::fixes::{make_fix, push, sync_legacy, FixChange, Provenance, UndoRecord};
    let to6 = "tactical_overhaul:main_lua:6";
    let gcore16 = "gcore:main_lua:16";
    let c = warmed(|p| {
        p.fixes_version = 1;
        let anchor = FixChange::Anchor {
            patch: PatchRef {
                id: to6.into(),
                mod_id: "tactical_overhaul".into(),
                fp: None,
            },
            anchors: vec![Rung {
                within: Some(gcore16.into()),
                pattern: Some("-- gcore halt".into()),
                exact: true,
                position: Some(InsertPosition::After),
                ..Rung::default()
            }],
            sites: Vec::new(),
            replace_author_anchors: false,
        };
        let order = FixChange::Order {
            rule: OrderRule {
                patch: to6.into(),
                before: vec![gcore16.into()],
                after: Vec::new(),
            },
            refs: Vec::new(),
        };
        for (id, change) in [("fx_anchor", anchor), ("fx_order", order)] {
            let prov = Provenance::new(FixSource::Resolver);
            push(
                p,
                make_fix(
                    None,
                    id.into(),
                    String::new(),
                    change,
                    prov,
                    UndoRecord::Remove,
                ),
            );
        }
        sync_legacy(p);
    });
    let want = "profile rule tactical_overhaul:main_lua:6 before gcore:main_lua:16 ignored: \
                tactical_overhaul:main_lua:6 is anchored on gcore:main_lua:16";
    let Loadable::Ready(sim) = c.svc.simulation_get() else {
        panic!("not ready")
    };
    assert_eq!(sim.overridden_rules, [want]);
    let v = list(&c.svc);
    let status = |id: &str| v.fixes.iter().find(|f| f.id == id).unwrap().status.clone();
    assert_eq!(
        status("fx_order"),
        FixStatus::NeedsReview {
            reasons: vec![
                "ignored: tactical_overhaul:main_lua:6 is anchored on gcore:main_lua:16".into()
            ]
        }
    );
    assert_eq!(status("fx_anchor"), FixStatus::Active);
    // The game's plan carries the Anchor fix.
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert_eq!(plan.anchor_fixes.len(), 1);
}

/// Suggestions through the service: in this fixture the user's GCore disable is no longer needed
/// (turning the patch back on adds no conflict), so `fixes_list` suggests turning it back on,
/// checked with a preview. Reading never writes; Apply, as the Fixes view does it, undoes the
/// fix.
#[test]
fn suggestions_are_listed_by_fixes_list() {
    let c = warmed(users_profile);
    let before = profile_json(&c);
    // The rows come at once; the suggestions follow from a job.
    let first = list(&c.svc);
    assert!(first.suggestions_pending && first.suggestions.is_empty());
    let v = list_suggested(&c.svc);
    let fix = v.fixes[0].id.clone();
    assert_eq!(first.fixes[0].id, fix);
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
    let s = &v.suggestions[0];
    assert_eq!(s.kind, "stale");
    assert!(
        s.label.starts_with("Turn GCore › ") && s.label.ends_with(" back on"),
        "{}",
        s.label
    );
    assert_eq!(s.removes, std::slice::from_ref(&fix));
    assert!(s.safe && s.drafts.is_empty());
    assert_eq!(s.fix_id.as_deref(), Some(fix.as_str()));
    // Kept until the simulation or the profile changes.
    assert_eq!(list(&c.svc).suggestions[0].key, s.key);
    assert_eq!(profile_json(&c), before);

    c.svc.fix_undo(&fix, true).unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.disabled_patches.is_empty());
    assert!(list_suggested(&c.svc).suggestions.is_empty());
}

/// The drafts a suggestion carries: an Anchor fix, with the other patch's fingerprint pinned
/// by the backend, compiled into the plan and used by the simulation.
#[test]
fn fix_create_makes_an_anchor_fix() {
    use qm_core::patch::anchor::Rung;
    use qm_manager::fixes::FixChange;
    let c = warmed(|_| {});
    let anchor = |patch_id: &str| FixDraft {
        change: FixChangeDraft::Anchor {
            patch_id: patch_id.into(),
            anchors: vec![Rung {
                within: Some("gcore:main_lua:16".into()),
                pattern: Some("-- gcore halt".into()),
                exact: true,
                ..Rung::default()
            }],
            sites: Vec::new(),
        },
        label: "Keep the Halt reset next to GCore's line".into(),
        ..disable(patch_id)
    };
    let err = c.svc.fix_create(anchor(" ")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);

    let f = c
        .svc
        .fix_create(anchor("tactical_overhaul:main_lua:6"))
        .unwrap();
    assert_eq!(f.kind, "anchor");
    assert_eq!(f.label, "Keep the Halt reset next to GCore's line");
    let p = c.fx.paths.get_profile("default").unwrap();
    let fix = p
        .fixes
        .iter()
        .filter_map(|f| f.ok())
        .find(|x| x.id == f.id)
        .unwrap();
    let FixChange::Anchor { anchors, .. } = &fix.change else {
        panic!("{:?}", fix.change)
    };
    assert!(anchors[0].b_fp.is_some());
    assert!(fix.snapshots.contains_key("gcore:main_lua:16"));
    idle(&c.svc);
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert_eq!(plan.anchor_fixes.len(), 1);
}

/// A paused rule is kept when a new one is set on its patch, and it cannot be resumed while
/// the new one runs: that would leave two rules for one patch.
#[test]
fn resume_waits_for_a_later_fix_on_the_same_patch() {
    let c = warmed(|_| {});
    let a = c
        .svc
        .fix_create(order("tactical_overhaul:main_lua:6", "gcore:main_lua:16"))
        .unwrap();
    c.svc.fix_set_paused(&a.id, true).unwrap();
    let mut newer = order("tactical_overhaul:main_lua:6", "gcore:main_lua:16");
    newer.label = "The newer rule".into();
    let b = c.svc.fix_create(newer).unwrap();
    idle(&c.svc);
    let ids: Vec<String> = list(&c.svc).fixes.iter().map(|f| f.id.clone()).collect();
    assert_eq!(ids, [a.id.clone(), b.id.clone()], "the paused rule is kept");

    let before = profile_json(&c);
    let e = c.svc.fix_set_paused(&a.id, false).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
    assert!(e.message.contains("The newer rule"), "{}", e.message);
    assert_eq!(profile_json(&c), before);

    // Undoing the newer rule leaves the paused one paused; then it can be resumed.
    c.svc.fix_undo(&b.id, false).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.patch_order.is_empty());
    c.svc.fix_set_paused(&a.id, false).unwrap();
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.patch_order.len(), 1);
    idle(&c.svc);
}

/// The patch ids of mod `id`.
fn patch_ids(svc: &Service, id: &str) -> Vec<String> {
    let Loadable::Ready(rows) = svc.mod_patches_get(id).unwrap() else {
        panic!("patches of {id} not ready");
    };
    rows.into_iter().map(|r| r.patch_id).collect()
}

/// A mod update splits a patch the user turned off into two files with new code: the fix
/// could mean either, lists both as candidates, and `fix_rebind` settles it on the one the
/// user picks, the one that kept the id included.
#[test]
fn an_ambiguous_fix_lists_its_candidates_and_rebind_picks_one() {
    let body = |payload: &str| {
        format!(
            "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = \"love.audio.play(snd_halt)\"\nposition = \"after\"\npayload = \"{payload}\"\n"
        )
    };
    let c = warmed(|_| {});
    add(&c.fx, "dup", "Dup", 30, &[], &body("-- dup"));
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.enabled_mods.push("dup".into());
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.warm_mods();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let [x] = patch_ids(&c.svc, "dup").try_into().unwrap();
    let id = c.svc.fix_create(disable(&x)).unwrap().id;
    assert!(list(&c.svc).fixes.iter().all(|f| f.candidates.is_empty()));

    // The update: the patch is now in two files, each with other code.
    let dup =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == "dup")
            .unwrap();
    std::fs::remove_file(dup.install_path.join("qm.toml")).unwrap();
    std::fs::create_dir_all(dup.install_path.join("qm")).unwrap();
    std::fs::write(dup.install_path.join("qm").join("a.toml"), body("-- dup a")).unwrap();
    std::fs::write(dup.install_path.join("qm").join("b.toml"), body("-- dup b")).unwrap();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let ids = patch_ids(&c.svc, "dup");
    assert_eq!(ids.len(), 2, "{ids:?}");
    assert!(ids.contains(&x), "{ids:?}");

    let f = list(&c.svc).fixes.into_iter().find(|f| f.id == id).unwrap();
    assert!(matches!(f.status, FixStatus::NeedsReview { .. }), "{f:?}");
    let mut cands: Vec<String> = f.candidates.iter().map(|l| l.patch_id.clone()).collect();
    cands.sort();
    let mut want = ids.clone();
    want.sort();
    assert_eq!(cands, want);
    assert!(f
        .candidates
        .iter()
        .all(|l| l.mod_id == "dup" && l.mod_name.as_deref() == Some("Dup")));

    // The renamed one, then back to the one that kept the id.
    let renamed = ids.iter().find(|i| **i != x).unwrap().clone();
    for pick in [renamed, x] {
        let after = c.svc.fix_rebind(&id, &pick).unwrap();
        assert_eq!(after.patch.as_ref().unwrap().patch_id, pick);
        assert!(after.candidates.is_empty(), "{after:?}");
        assert!(
            !matches!(after.status, FixStatus::NeedsReview { .. }),
            "{after:?}"
        );
        idle(&c.svc);
    }
}

/// How many `Invalidated { Fixes }` events `sink` saw; every suggestions pass ends with one.
fn fixes_events(sink: &RecordingSink) -> usize {
    sink.events()
        .iter()
        .filter(|e| {
            matches!(
                e,
                QmEvent::Invalidated {
                    scope: Scope::Fixes
                }
            )
        })
        .count()
}

/// With no game files the suggestions cannot be made. The pending state still clears:
/// the pass caches why, emits `Fixes`, and the next read shows the reason once.
#[test]
fn suggestions_pending_clears_without_game_files() {
    let (c, sink) = warmed_with(users_profile, false);
    let Loadable::Ready(_) = c.svc.simulation_get() else {
        panic!("no simulation")
    };
    sink.clear();
    let first = list(&c.svc);
    assert!(first.migrated, "{first:?}");
    assert!(first.suggestions_pending, "{first:?}");
    assert_eq!(first.suggestions_note, None);
    idle(&c.svc);
    assert_eq!(fixes_events(&sink), 1);
    let v = list(&c.svc);
    assert!(!v.suggestions_pending, "{v:?}");
    assert!(v.suggestions.is_empty());
    assert_eq!(
        v.suggestions_note.as_deref(),
        Some("No suggested fixes: the game files could not be read. Check the game folder in Settings.")
    );
    // Kept: reading again starts no pass.
    idle(&c.svc);
    assert_eq!(list(&c.svc).suggestions_note, v.suggestions_note);
    idle(&c.svc);
    assert_eq!(fixes_events(&sink), 1);
}

/// A pass that fails still ends: the view says so instead of "Checking..." forever.
#[test]
fn a_failed_suggestions_pass_says_so() {
    let (c, sink) = warmed_with(users_profile, true);
    sink.clear();
    fail_next_suggestions(&c.svc);
    assert!(list(&c.svc).suggestions_pending);
    idle(&c.svc);
    assert_eq!(fixes_events(&sink), 1);
    let v = list(&c.svc);
    assert!(!v.suggestions_pending, "{v:?}");
    assert_eq!(
        v.suggestions_note.as_deref(),
        Some("No suggested fixes: the check failed. The log has the details.")
    );
    // A new simulation tries again.
    c.svc.invalidate(Scope::LoadOrder);
    idle(&c.svc);
    let v = list_suggested(&c.svc);
    assert_eq!(v.suggestions_note, None);
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
}

/// Reads while a pass runs join it; ten reads make one pass (one `Fixes` event).
#[test]
fn repeated_reads_queue_one_pass() {
    let (c, sink) = warmed_with(users_profile, true);
    sink.clear();
    let hold = hold_pass(&c.svc, JobKind::FixSuggestions);
    for _ in 0..10 {
        let v = list(&c.svc);
        assert!(v.suggestions_pending && v.suggestions.is_empty(), "{v:?}");
    }
    drop(hold);
    idle(&c.svc);
    let passes = sink
        .events()
        .iter()
        .filter(|e| {
            matches!(
                e,
                QmEvent::JobFinished {
                    kind: JobKind::FixSuggestions,
                    ..
                }
            )
        })
        .count();
    assert_eq!(passes, 1);
    assert_eq!(fixes_events(&sink), 1);
    let v = list(&c.svc);
    assert!(!v.suggestions_pending);
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
}

/// While a simulation runs the suggestions are pending (they are made from it), and no
/// pass runs against the old one; the rows still show.
#[test]
fn pending_while_simulation_runs() {
    let (c, _sink) = warmed_with(users_profile, true);
    assert_eq!(list_suggested(&c.svc).suggestions.len(), 1);
    let hold = hold_pass(&c.svc, JobKind::Simulation);
    c.svc.invalidate(Scope::LoadOrder);
    for _ in 0..3 {
        let v = list(&c.svc);
        assert!(v.suggestions_pending, "{v:?}");
        assert!(v.suggestions.is_empty() && v.suggestions_note.is_none());
        assert_eq!(v.fixes.len(), 1);
    }
    let kinds: Vec<JobKind> = c.svc.jobs().list().iter().map(|j| j.kind).collect();
    assert!(kinds.contains(&JobKind::Simulation), "{kinds:?}");
    assert!(!kinds.contains(&JobKind::FixSuggestions), "{kinds:?}");
    drop(hold);
    idle(&c.svc);
    let v = list_suggested(&c.svc);
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
}

/// While the game files reload with a report still cached, reads are pending and the
/// pass they queue waits; the suggestions come from the next simulation, with no further read.
#[test]
fn pending_while_game_files_reload() {
    let (c, _sink) = warmed_with(users_profile, true);
    assert_eq!(list_suggested(&c.svc).suggestions.len(), 1);
    // A report is cached; the suggestions are not.
    c.svc.invalidate(Scope::Fixes);
    let ran = Arc::new(AtomicBool::new(false));
    let flag = ran.clone();
    on_next_suggestions_pass(&c.svc, move || flag.store(true, Ordering::SeqCst));
    let hold = hold_pass(&c.svc, JobKind::WarmVanilla);
    c.svc.warm_vanilla();
    for _ in 0..3 {
        let v = list(&c.svc);
        assert!(v.suggestions_pending, "{v:?}");
        assert!(v.suggestions.is_empty() && v.suggestions_note.is_none());
        assert_eq!(v.fixes.len(), 1);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !ran.load(Ordering::SeqCst),
        "no pass works from the old report"
    );
    drop(hold);
    idle(&c.svc);
    assert!(ran.load(Ordering::SeqCst));
    let v = list(&c.svc);
    assert!(!v.suggestions_pending, "{v:?}");
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
}

/// The profile changes while a pass runs: the pass runs once more before its event, so
/// the read that joined it is not left pending.
#[test]
fn a_profile_change_during_a_pass_runs_it_again() {
    let (c, _sink) = warmed_with(users_profile, true);
    list_suggested(&c.svc);
    let paths = c.fx.paths.clone();
    on_next_suggestions_pass(&c.svc, move || {
        let mut p = paths.get_profile("default").unwrap();
        p.favorites.push("gcore".into());
        paths.save_profile(&p).unwrap();
    });
    c.svc.invalidate(Scope::Fixes);
    assert!(list(&c.svc).suggestions_pending);
    idle(&c.svc);
    let v = list(&c.svc);
    assert!(!v.suggestions_pending, "{v:?}");
    assert_eq!(v.suggestions.len(), 1, "{:?}", v.suggestions);
}

/// The plan view is built once per simulation and profile, not on every read.
#[test]
fn plan_view_cached_per_generation() {
    let c = warmed(users_profile);
    list_suggested(&c.svc);
    idle(&c.svc);
    let n = plan_views_built(&c.svc);
    assert!(n >= 1);
    for _ in 0..3 {
        list(&c.svc);
    }
    assert_eq!(plan_views_built(&c.svc), n);
    // A new simulation: built once more, shared by the reads and the suggestions pass.
    c.svc.invalidate(Scope::LoadOrder);
    idle(&c.svc);
    list_suggested(&c.svc);
    list(&c.svc);
    idle(&c.svc);
    assert_eq!(plan_views_built(&c.svc), n + 1);
    // `Fixes` clears it too.
    c.svc.invalidate(Scope::Fixes);
    list(&c.svc);
    list(&c.svc);
    idle(&c.svc);
    assert_eq!(plan_views_built(&c.svc), n + 2);
}

/// A staged load-order.json that cannot be read: the view falls back to the profile's mod
/// order and says so.
#[test]
fn a_broken_staged_plan_gives_a_plan_note() {
    let c = warmed(|_| {});
    let v = list(&c.svc);
    assert_eq!(v.plan_note, None);
    let plan =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("load-order.json");
    // The suggestions pass the first read started is done, so only reads build below.
    idle(&c.svc);
    let built = plan_views_built(&c.svc);
    std::fs::write(&plan, "{").unwrap();
    let v = list(&c.svc);
    // The note and the view come from the same read: the view is built again.
    assert_eq!(plan_views_built(&c.svc), built + 1);
    list(&c.svc);
    assert_eq!(plan_views_built(&c.svc), built + 1);
    let note = v.plan_note.expect("the broken plan is noted");
    assert!(
        note.starts_with("The game's load order file could not be read"),
        "{note}"
    );
    assert!(note.contains("load-order.json is not valid JSON"), "{note}");
    // A missing plan (never staged) is no error.
    std::fs::remove_file(&plan).unwrap();
    assert_eq!(list(&c.svc).plan_note, None);
}

/// A copy whose base mod failed to load waits: the simulation skips it and the Fixes
/// view says why.
#[test]
fn a_copy_waits_while_its_base_mod_failed_to_load() {
    let c = warmed(|_| {});
    let glue = c
        .svc
        .glue_patch_create(
            USERS_DISABLE,
            "love.audio.play(snd_halt)",
            qm_core::patch::InsertPosition::Before,
        )
        .unwrap();
    idle(&c.svc);
    let copy = |v: &FixesView| {
        v.fixes
            .iter()
            .find(|f| f.kind == "adjusted_copy")
            .cloned()
            .unwrap_or_else(|| panic!("no copy: {:?}", v.fixes))
    };
    assert_eq!(copy(&list(&c.svc)).status, FixStatus::Active);

    let gcore =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == "gcore")
            .unwrap();
    std::fs::write(gcore.install_path.join("qm.toml"), "[manifest\nversion = ").unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);

    let f = copy(&list(&c.svc));
    assert_eq!(
        f.status,
        FixStatus::Waiting {
            mods: vec!["gcore".into()]
        }
    );
    assert_eq!(f.status_text, "Waiting for GCore (failed to load)");
    let r = qm_service::testing::simulation_report(&c.svc).expect("simulation");
    assert!(r
        .files_touched
        .iter()
        .flat_map(|f| &f.records)
        .all(|rec| rec.patch_id != glue.id));
    let b = r
        .fix_bindings
        .iter()
        .find(|b| b.key == format!("glue:{}", glue.id))
        .unwrap_or_else(|| panic!("no copy binding: {:?}", r.fix_bindings));
    assert!(
        b.detail.ends_with("because gcore failed to load"),
        "{}",
        b.detail
    );
}

// ---- ApplyAs: the Halt pair ----

/// The Halt loop as main.lua has it.
const HALT_MAIN: &str = "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nfunction halt()\n    for i = 1, #player.deployedTroops do\n        player.deployedTroops[i].targetx = player.deployedTroops[i].x\n        player.deployedTroops[i].targety = player.deployedTroops[i].y\n        if(spamTimer <= 0) then\n            spamTimer = 1\n        end\n    end\nend\n";

/// GCore's "Clear pathfinding on Halt" (#16, an `at` on three lines that adds three lines
/// after `targety`), and #17, an `at` whose lines pair two ways.
const GCORE_HALT: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "gcore:main_lua:16"
name = "Clear pathfinding on Halt"
target = "main.lua"
pattern = '''
        player.deployedTroops[i].targetx = player.deployedTroops[i].x
        player.deployedTroops[i].targety = player.deployedTroops[i].y
        if(spamTimer <= 0) then
'''
position = "at"
payload = '''
        player.deployedTroops[i].targetx = player.deployedTroops[i].x
        player.deployedTroops[i].targety = player.deployedTroops[i].y
        player.deployedTroops[i]._pfGoalX = nil
        player.deployedTroops[i]._savedOrderX = nil
        player.deployedTroops[i]._savedOrderY = nil
        if(spamTimer <= 0) then
'''
match_indent = true

[[patches]]
[patches.pattern]
id = "gcore:main_lua:17"
name = "Spam timer twice"
target = "main.lua"
pattern = '''
            spamTimer = 1
        end
'''
position = "at"
payload = '''
            spamTimer = 1
            spamTimer = 1
        end
'''
match_indent = true
"#;

/// Tactical Overhaul's Halt reset (#6): two lines after `targety`.
const TO_HALT: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "tactical_overhaul:main_lua:6"
target = "main.lua"
pattern = 'player.deployedTroops[i].targety = player.deployedTroops[i].y'
position = "after"
payload = '''
        player.deployedTroops[i]._inCombatReaction = nil
        player.deployedTroops[i].combatHaltTimer = 0
'''
match_indent = true
"#;

const HALT16: &str = "gcore:main_lua:16";

/// GCore and Tactical Overhaul (which requires GCore) on the Halt loop, in Dependencies.
fn halt_world() -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", HALT_MAIN), ("conf.lua", "t.console = false\n")]);
    let probe = Arc::new(FakeProbe::new());
    let svc = service(&fx, probe.clone());
    add(&fx, "gcore", "GCore", 10, &[], GCORE_HALT);
    add(
        &fx,
        "tactical_overhaul",
        "Tactical Overhaul",
        20,
        &["gcore"],
        TO_HALT,
    );
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "tactical_overhaul".into()];
    def.stacking = Some(StackMode::Dependencies);
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn apply_as(patch: &str, mode: ApplyAs) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::ApplyAs {
            patch_id: patch.into(),
            mode,
        },
        ..disable(patch)
    }
}

/// The trimmed lines of main.lua between `targety` and `if`.
fn between_targety_and_if(lines: &[String]) -> Vec<String> {
    let at = |want: &str| lines.iter().position(|l| l.contains(want)).unwrap();
    let (from, to) = (at("].targety ="), at("if(spamTimer"));
    lines[from + 1..to]
        .iter()
        .map(|l| l.trim().to_string())
        .collect()
}

fn committed_lines(svc: &Service) -> Vec<String> {
    let report = qm_service::testing::simulation_report(svc).unwrap();
    report
        .files_touched
        .iter()
        .find(|f| f.target_file == "main.lua")
        .unwrap()
        .attributed_lines
        .iter()
        .map(|l| l.text.clone())
        .collect()
}

/// "Run it as separate edits" previews and applies as a profile fix: GCore's kept
/// lines stay as the game wrote them, its three lines go in after `targety`, and Tactical
/// Overhaul's lines stack below them (it depends on GCore).
#[test]
fn the_halt_pair_runs_as_separate_edits_through_the_service() {
    let c = halt_world();
    let before_lines = committed_lines(&c.svc);
    // Literal: GCore rewrites the three lines (with a double indent), TO hangs on its line.
    assert_eq!(
        between_targety_and_if(&before_lines),
        [
            "player.deployedTroops[i]._inCombatReaction = nil",
            "player.deployedTroops[i].combatHaltTimer = 0",
            "player.deployedTroops[i]._pfGoalX = nil",
            "player.deployedTroops[i]._savedOrderX = nil",
            "player.deployedTroops[i]._savedOrderY = nil",
        ]
    );
    let profile_before = profile_json(&c);
    let plan_before = std::fs::read(
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("load-order.json"),
    )
    .ok();

    let mut draft = apply_as(HALT16, ApplyAs::Edits);
    draft.label = "Run it as separate edits".into();
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft.clone()],
            focus_file: Some("main.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let file = r.file.clone().expect("focus file");
    let rec = file.records.iter().find(|r| r.patch_id == HALT16).unwrap();
    assert_eq!(rec.status, PatchOutcomeStatus::Applied);
    assert!(!rec.fix_ids.is_empty(), "{rec:?}");
    assert!(
        rec.warnings.iter().all(|w| !w.starts_with("edits_refused")),
        "{:?}",
        rec.warnings
    );
    let previewed: Vec<String> = file
        .attributed_lines
        .iter()
        .map(|l| l.text.clone())
        .collect();
    assert_eq!(
        between_targety_and_if(&previewed),
        [
            "player.deployedTroops[i]._pfGoalX = nil",
            "player.deployedTroops[i]._savedOrderX = nil",
            "player.deployedTroops[i]._savedOrderY = nil",
            "player.deployedTroops[i]._inCombatReaction = nil",
            "player.deployedTroops[i].combatHaltTimer = 0",
        ]
    );
    // The kept lines are the game's own bytes.
    for kept in HALT_MAIN
        .lines()
        .filter(|l| l.contains("deployedTroops[i].target"))
    {
        assert!(previewed.iter().any(|l| l == kept), "{kept}");
    }
    assert!(!r.impact.breaks_file && r.impact.compile_errors_new.is_empty());
    assert!(r.new_conflicts.is_empty(), "{:?}", r.new_conflicts);
    assert_eq!(r.impact.files_changed, ["main.lua"]);

    // The preview wrote nothing.
    idle(&c.svc);
    assert_eq!(profile_json(&c), profile_before);
    let plan_after = std::fs::read(
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("load-order.json"),
    )
    .ok();
    assert_eq!(plan_after, plan_before);
    assert_eq!(committed_lines(&c.svc), before_lines);

    // Apply: the fix, the plan and the game code are what the preview showed.
    let made = c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    assert_eq!(made.kind, "apply_as");
    assert_eq!(made.label, "Run it as separate edits");
    assert_eq!(made.status, FixStatus::Active);
    assert_eq!(made.status_text, "Working");
    assert_eq!(made.target_file.as_deref(), Some("main.lua"));
    let label = made.patch.as_ref().unwrap();
    assert_eq!(label.name.as_deref(), Some("Clear pathfinding on Halt"));
    assert!(made.can_export, "{:?}", made.export_blocked_reason);
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert_eq!(
        plan.apply_as.get(HALT16),
        Some(&qm_core::lenient::Lenient::Ok(ApplyAs::Edits))
    );
    assert!(plan.refs.contains_key(HALT16));
    assert_eq!(
        plan.fix_of
            .get(&format!("apply_as:{HALT16}"))
            .and_then(|f| f.ok()),
        Some(&made.id)
    );
    assert_eq!(committed_lines(&c.svc), previewed);

    // Pausing it runs the patch literal again; undo takes it out.
    c.svc.fix_set_paused(&made.id, true).unwrap();
    idle(&c.svc);
    assert_eq!(committed_lines(&c.svc), before_lines);
    c.svc.fix_set_paused(&made.id, false).unwrap();
    idle(&c.svc);
    assert_eq!(committed_lines(&c.svc), previewed);
    c.svc.fix_undo(&made.id, false).unwrap();
    idle(&c.svc);
    assert!(list(&c.svc).fixes.is_empty());
    assert_eq!(committed_lines(&c.svc), before_lines);
}

/// A patch whose lines pair two ways still runs as one replacement, and the fix says why.
#[test]
fn an_apply_as_fix_that_cannot_run_as_edits_says_why() {
    let c = halt_world();
    let made = c
        .svc
        .fix_create(apply_as("gcore:main_lua:17", ApplyAs::Edits))
        .unwrap();
    idle(&c.svc);
    assert_eq!(made.label, "Run Spam timer twice as separate edits");
    let v = list(&c.svc);
    let f = v.fixes.iter().find(|f| f.id == made.id).unwrap();
    assert!(
        matches!(&f.status, FixStatus::FellBack { sites: 1, .. }),
        "{:?}",
        f.status
    );
    assert!(
        f.status_text.starts_with("Runs as one replacement: "),
        "{}",
        f.status_text
    );
}

/// Only an `at` patch has separate edits.
#[test]
fn apply_as_is_refused_for_a_patch_that_adds_lines() {
    let c = halt_world();
    let before = profile_json(&c);
    let e = c
        .svc
        .fix_create(apply_as("tactical_overhaul:main_lua:6", ApplyAs::Edits))
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(
        e.message
            .ends_with("does not replace lines, so it has no separate edits."),
        "{}",
        e.message
    );
    let e = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![apply_as("tactical_overhaul:main_lua:6", ApplyAs::Edits)],
            ..Default::default()
        })
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    idle(&c.svc);
    assert_eq!(profile_json(&c), before);
}

/// The Halt pair with Tactical Overhaul first (no relation, Legacy): its lines split GCore's
/// window, so GCore's `at` loses its place.
fn halt_split_world() -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", HALT_MAIN), ("conf.lua", "t.console = false\n")]);
    let probe = Arc::new(FakeProbe::new());
    let svc = service(&fx, probe.clone());
    add(
        &fx,
        "tactical_overhaul",
        "Tactical Overhaul",
        5,
        &[],
        TO_HALT,
    );
    add(&fx, "gcore", "GCore", 10, &[], GCORE_HALT);
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["tactical_overhaul".into(), "gcore".into()];
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

/// The conflict's "Run it as separate edits" goes through the resolver as the ApplyAs draft:
/// checked first, made as a fix that names the conflict, and the split is gone.
#[test]
fn the_halt_split_resolves_as_separate_edits_from_its_conflict() {
    let c = halt_split_world();
    let Loadable::Ready(sim) = c.svc.simulation_get() else {
        panic!("not ready")
    };
    let (conflict, sug) = sim
        .conflicts
        .iter()
        .find_map(|c| {
            c.suggestions
                .iter()
                .find(|s| matches!(s, ConflictResolutionSuggestion::ApplyAs { patch_id, .. } if patch_id == HALT16))
                .map(|s| (c.id.clone(), s.clone()))
        })
        .unwrap_or_else(|| panic!("no ApplyAs suggestion: {:?}", sim.conflicts));
    c.svc.conflict_resolve(sug, None).unwrap();
    idle(&c.svc);
    let v = list(&c.svc);
    assert_eq!(v.fixes.len(), 1, "{:?}", v.fixes);
    let f = &v.fixes[0];
    assert_eq!(f.kind, "apply_as");
    assert_eq!(f.label, "Run Clear pathfinding on Halt as separate edits");
    assert_eq!(f.provenance.conflict_id.as_deref(), Some(conflict.as_str()));
    assert_eq!(f.status, FixStatus::Active);
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    assert!(
        !report.conflicts.iter().any(|x| x.id == conflict),
        "{:?}",
        report.conflicts
    );
    let lines = committed_lines(&c.svc);
    let between = between_targety_and_if(&lines);
    assert_eq!(between.len(), 5, "{between:?}");
    assert!(between.contains(&"player.deployedTroops[i]._pfGoalX = nil".to_string()));
    assert!(between.contains(&"player.deployedTroops[i].combatHaltTimer = 0".to_string()));
}

/// The inspector's "Runs as" line: one replacement until the patch runs as edits.
#[test]
fn patch_detail_says_how_an_at_patch_runs() {
    let c = halt_world();
    let v = c.svc.patch_detail(HALT16).unwrap().runs_as.unwrap();
    assert_eq!((v.asks, v.runs_as), (ApplyAs::Literal, ApplyAs::Literal));
    assert_eq!(v.text, "Runs as one replacement");
    assert_eq!(v.edits.map(|e| e.inserted), Some(3));
    c.svc.fix_create(apply_as(HALT16, ApplyAs::Edits)).unwrap();
    idle(&c.svc);
    let v = c.svc.patch_detail(HALT16).unwrap().runs_as.unwrap();
    assert_eq!(v.runs_as, ApplyAs::Edits);
    assert_eq!(v.text, "Runs as 3 insertions");
    // A patch whose lines pair two ways says why.
    c.svc
        .fix_create(apply_as("gcore:main_lua:17", ApplyAs::Edits))
        .unwrap();
    idle(&c.svc);
    let v = c
        .svc
        .patch_detail("gcore:main_lua:17")
        .unwrap()
        .runs_as
        .unwrap();
    assert!(
        v.text.starts_with("Runs as one replacement ("),
        "{}",
        v.text
    );
    // A patch that adds lines has none.
    assert!(c
        .svc
        .patch_detail("tactical_overhaul:main_lua:6")
        .unwrap()
        .runs_as
        .is_none());
}

// ---- SkipHunk: two `at` patches change one line ----

const STATS_MAIN: &str = "gameVersion = \"0.5.3b\"\nfunction unitStats(u)\n    u.speed = 10\n    u.armor = 2\n    u.range = 5\nend\n";

/// AMod changes `u.armor` and adds `u.morale` below `u.range`.
const AMOD_STATS: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "amod:main_lua:1"
name = "Armor tweak"
target = "main.lua"
pattern = '''
u.speed = 10
u.armor = 2
u.range = 5
'''
position = "at"
payload = '''
u.speed = 10
u.armor = 4
u.range = 5
u.morale = 1
'''
match_indent = true
"#;

/// BMod changes `u.armor` too and adds `u.stamina` below `u.range`.
const BMOD_STATS: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "bmod:main_lua:1"
name = "Range tweak"
target = "main.lua"
pattern = '''
u.armor = 2
u.range = 5
'''
position = "at"
payload = '''
u.armor = 3
u.range = 5
u.stamina = 7
'''
match_indent = true
"#;

const AMOD1: &str = "amod:main_lua:1";
const BMOD1: &str = "bmod:main_lua:1";

/// AMod then BMod, both literal, on the stats function.
fn stats_world() -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[
        ("main.lua", STATS_MAIN),
        ("conf.lua", "t.console = false\n"),
    ]);
    let probe = Arc::new(FakeProbe::new());
    let svc = service(&fx, probe.clone());
    add(&fx, "amod", "AMod", 10, &[], AMOD_STATS);
    add(&fx, "bmod", "BMod", 20, &[], BMOD_STATS);
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["amod".into(), "bmod".into()];
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { fx, probe, svc }
}

fn skip_hunk(patch: &str, keep: &str) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::SkipHunk {
            patch_id: patch.into(),
            ordinal: 0,
            keep_patch_id: Some(keep.into()),
        },
        ..disable(patch)
    }
}

/// The trimmed lines of the stats function's body.
fn stats_body(lines: &[String]) -> Vec<String> {
    let at = |want: &str| lines.iter().position(|l| l.contains(want)).unwrap();
    let from = at("function unitStats");
    let to = from
        + lines[from..]
            .iter()
            .position(|l| l.trim() == "end")
            .unwrap();
    lines[from + 1..to]
        .iter()
        .map(|l| l.trim().to_string())
        .collect()
}

/// The simulation's `same_line_edit` warning and its two choices.
fn same_line(svc: &Service) -> (String, Vec<ConflictResolutionSuggestion>) {
    let report = qm_service::testing::simulation_report(svc).unwrap();
    let c = report
        .conflicts
        .iter()
        .find(|c| c.kind == "same_line_edit")
        .unwrap_or_else(|| panic!("no same_line_edit: {:?}", report.conflicts));
    (c.id.clone(), c.suggestions.clone())
}

/// "Keep AMod's change" previews and applies as a SkipHunk fix: BMod skips its change to
/// `u.armor`, still adds its line, and the warning is gone. Pause, resume and undo work.
#[test]
fn keep_one_change_previews_and_applies() {
    let c = stats_world();
    let before_lines = committed_lines(&c.svc);
    // Without a choice BMod misses: its `u.armor = 2` is gone.
    assert_eq!(
        stats_body(&before_lines),
        ["u.speed = 10", "u.armor = 4", "u.range = 5", "u.morale = 1"]
    );
    let (conflict, suggestions) = same_line(&c.svc);
    let keeps: Vec<(&str, &str)> = suggestions
        .iter()
        .filter_map(|s| match s {
            ConflictResolutionSuggestion::SkipHunk {
                patch_id,
                keep_patch_id,
                ..
            } => Some((patch_id.as_str(), keep_patch_id.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(keeps, [(BMOD1, AMOD1), (AMOD1, BMOD1)]);

    let profile_before = profile_json(&c);
    let plan_file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("load-order.json");
    let plan_before = std::fs::read(&plan_file).ok();
    let draft = skip_hunk(BMOD1, AMOD1);
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft.clone()],
            focus_file: Some("main.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let file = r.file.clone().expect("focus file");
    let rec = file.records.iter().find(|r| r.patch_id == BMOD1).unwrap();
    assert_eq!(
        (rec.status, rec.matched_count),
        (PatchOutcomeStatus::Applied, 1)
    );
    assert!(
        rec.warnings
            .iter()
            .any(|w| w.starts_with("hunk_skipped:0:")),
        "{:?}",
        rec.warnings
    );
    let previewed: Vec<String> = file
        .attributed_lines
        .iter()
        .map(|l| l.text.clone())
        .collect();
    assert_eq!(
        stats_body(&previewed),
        [
            "u.speed = 10",
            "u.armor = 4",
            "u.range = 5",
            "u.stamina = 7",
            "u.morale = 1"
        ]
    );
    assert!(r.new_conflicts.is_empty(), "{:?}", r.new_conflicts);
    assert!(r.resolved.contains(&conflict), "{:?}", r.resolved);
    assert!(!r.impact.breaks_file && r.impact.compile_errors_new.is_empty());
    idle(&c.svc);
    assert_eq!(
        profile_json(&c),
        profile_before,
        "the preview wrote nothing"
    );
    assert_eq!(std::fs::read(&plan_file).ok(), plan_before);
    assert_eq!(committed_lines(&c.svc), before_lines);

    let made = c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    assert_eq!(made.kind, "skip_hunk");
    assert_eq!(made.label, "Keep Armor tweak's change to u.armor = 2");
    assert_eq!(made.status, FixStatus::Active);
    assert!(made.can_export, "{:?}", made.export_blocked_reason);
    assert_eq!(committed_lines(&c.svc), previewed);
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert_eq!(plan.skip_hunks.len(), 1);

    c.svc.fix_set_paused(&made.id, true).unwrap();
    idle(&c.svc);
    assert_eq!(committed_lines(&c.svc), before_lines);
    c.svc.fix_set_paused(&made.id, false).unwrap();
    idle(&c.svc);
    assert_eq!(committed_lines(&c.svc), previewed);
    c.svc.fix_undo(&made.id, false).unwrap();
    idle(&c.svc);
    assert!(list(&c.svc).fixes.is_empty());
    assert_eq!(committed_lines(&c.svc), before_lines);
}

/// "Keep BMod's change": AMod skips its change to `u.armor`, so BMod finds its line and both
/// patches add their lines. The resolver applies it as a fix too.
#[test]
fn keep_the_other_change_through_the_resolver() {
    let c = stats_world();
    let (_, suggestions) = same_line(&c.svc);
    let keep_b = suggestions
        .into_iter()
        .find(|s| {
            matches!(s, ConflictResolutionSuggestion::SkipHunk { patch_id, .. } if patch_id == AMOD1)
        })
        .unwrap();
    c.svc.conflict_resolve(keep_b, None).unwrap();
    idle(&c.svc);
    let v = list(&c.svc);
    assert_eq!(v.fixes.len(), 1);
    assert_eq!(v.fixes[0].kind, "skip_hunk");
    assert_eq!(v.fixes[0].label, "Keep Range tweak's change to u.armor = 2");
    assert_eq!(
        stats_body(&committed_lines(&c.svc)),
        [
            "u.speed = 10",
            "u.armor = 3",
            "u.range = 5",
            "u.stamina = 7",
            "u.morale = 1"
        ]
    );
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    assert!(
        !report.conflicts.iter().any(|c| c.kind == "same_line_edit"),
        "{:?}",
        report.conflicts
    );
}

/// Keep A / Keep B and "Run as separate edits" are ledger fixes: on a profile whose fixes
/// could not be imported, the resolver refuses them with why and saves nothing.
#[test]
fn ledger_only_resolutions_are_refused_on_an_unimported_profile() {
    let c = stats_world();
    let (_, suggestions) = same_line(&c.svc);
    let keep_b = suggestions
        .iter()
        .find(|s| {
            matches!(s, ConflictResolutionSuggestion::SkipHunk { patch_id, .. } if patch_id == AMOD1)
        })
        .unwrap()
        .clone();
    unmigrate(&c, &[]);
    let before = profile_json(&c);
    let apply_as = ConflictResolutionSuggestion::ApplyAs {
        patch_id: AMOD1.to_string(),
        mod_id: "amod".to_string(),
        explanation: String::new(),
    };
    set_fail_migration(true);
    let errs = [
        c.svc.conflict_resolve(keep_b, None).unwrap_err(),
        c.svc.conflict_resolve(apply_as, None).unwrap_err(),
    ];
    set_fail_migration(false);
    for e in errs {
        assert_eq!(e.kind, ErrorKind::InvalidInput);
        assert!(
            e.message
                .starts_with("Your existing fixes could not be imported yet: "),
            "{}",
            e.message
        );
    }
    assert_eq!(profile_json(&c), before, "nothing saved");
}

const MAIN_V1: &str = "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nlove.audio.play(snd_halt)\n";
const MAIN_V2: &str =
    "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nlove.audio.play(snd_halt)\n-- patched\n";

/// The game is updated to these files; the vanilla cache reads them again.
fn update_game(c: &Ctx, main: &str, conf: &str) {
    c.fx.set_game_files(&[("main.lua", main), ("conf.lua", conf)]);
    c.svc.warm_vanilla();
    idle(&c.svc);
}

fn stored_fix(c: &Ctx, id: &str) -> qm_manager::fixes::ProfileFix {
    let p = c.fx.paths.get_profile("default").unwrap();
    qm_manager::fixes::find(&p, id).unwrap()
}

fn view(svc: &Service, id: &str) -> qm_service::FixView {
    list(svc).fixes.into_iter().find(|f| f.id == id).unwrap()
}

#[test]
fn a_game_update_puts_a_fix_in_review_until_accepted() {
    use qm_manager::fixes::game_stamp::sha256_hex;
    let c = warmed(|_| {});
    let id = c
        .svc
        .fix_create(disable("tactical_overhaul:main_lua:6"))
        .unwrap()
        .id;
    let stamp = stored_fix(&c, &id).vanilla_hashes;
    let files: Vec<&str> = stamp.keys().map(String::as_str).collect();
    assert_eq!(files, ["main.lua"], "only the file its patch targets");
    assert_eq!(stamp["main.lua"], sha256_hex(MAIN_V1));

    // An update that leaves main.lua as it was changes nothing.
    update_game(&c, MAIN_V1, "t.console = false\n-- new\n");
    let f = view(&c.svc, &id);
    assert_eq!(f.status, FixStatus::Active);
    assert!(f.game_drift.is_empty());

    // An update of main.lua puts the fix in review, with the file that changed.
    update_game(&c, MAIN_V2, "t.console = false\n");
    let f = view(&c.svc, &id);
    assert_eq!(
        f.status,
        FixStatus::NeedsReview {
            reasons: vec![qm_manager::fixes::GAME_CHANGED.to_string()]
        }
    );
    assert_eq!(f.status_text, "The game changed since you made this fix");
    assert_eq!(f.game_drift.len(), 1);
    let d = &f.game_drift[0];
    assert_eq!(d.file, "main.lua");
    assert_eq!(d.before, sha256_hex(MAIN_V1));
    assert_eq!(d.after.as_deref(), Some(sha256_hex(MAIN_V2).as_str()));
    assert!(!f.can_export);
    // Nothing is suspended: the patch stays off.
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    let plan = qm_core::handshake::LoadOrderPlan::read(&staged)
        .plan
        .unwrap();
    assert!(plan.is_disabled(&["tactical_overhaul:main_lua:6"]));

    // Accepting stamps it against the game as it is now.
    let f = c.svc.fix_accept(&id).unwrap();
    assert_eq!(f.status, FixStatus::Active);
    assert!(f.game_drift.is_empty());
    assert_eq!(
        stored_fix(&c, &id).vanilla_hashes["main.lua"],
        sha256_hex(MAIN_V2)
    );
    idle(&c.svc);
}

#[test]
fn a_pending_stamp_never_overwrites_a_profile_write_made_during_its_pass() {
    let (c, _) = warmed_with(|_| {}, false);
    let id = c
        .svc
        .fix_create(disable("tactical_overhaul:main_lua:6"))
        .unwrap()
        .id;
    assert!(stored_fix(&c, &id).stamp_pending);
    idle(&c.svc);
    let mut s = c.fx.paths.load_settings();
    s.game_exe_path = Some(c.fx.game_exe.clone());
    c.fx.paths.save_settings(&s).unwrap();

    // A user write lands while the simulation pass runs: its stamp step leaves the profile
    // alone, so the write is never overwritten by the profile the pass would have read.
    let svc = c.svc.clone();
    let paths = c.fx.paths.clone();
    qm_service::testing::on_next_simulation_pass(&c.svc, move || {
        let mut p = paths.get_profile("default").unwrap();
        p.name = "Edited during the pass".into();
        qm_service::testing::save_profile(&svc, &p).unwrap();
    });
    update_game(&c, MAIN_V1, "t.console = false\n");
    assert_eq!(
        c.fx.paths.get_profile("default").unwrap().name,
        "Edited during the pass"
    );
    assert!(stored_fix(&c, &id).stamp_pending, "stamped by a later pass");

    // The next stored simulation stamps it and keeps the write.
    c.svc.invalidate(qm_service::Scope::LoadOrder);
    idle(&c.svc);
    let f = stored_fix(&c, &id);
    assert!(!f.stamp_pending);
    assert_eq!(
        f.vanilla_hashes["main.lua"],
        qm_manager::fixes::game_stamp::sha256_hex(MAIN_V1)
    );
    assert_eq!(
        c.fx.paths.get_profile("default").unwrap().name,
        "Edited during the pass"
    );
}
