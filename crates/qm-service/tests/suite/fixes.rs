//! The fix ledger through the service: migration, the fix commands, the
//! legacy commands' ledger entries and undo across restarts.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::idle;
use qm_core::handshake::PatchOutcomeStatus;
use qm_manager::fixes::FixSource;
use qm_manager::ConflictResolutionSuggestion;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{
    ErrorKind, FixChangeDraft, FixDraft, FixStatus, FixesView, LoadOrderUpdate, PreviewChanges,
    Service,
};
use std::sync::Arc;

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

fn profile_json(c: &Ctx) -> Vec<u8> {
    std::fs::read(c.fx.paths.profiles_dir.join("default").join("profile.json")).unwrap()
}

fn list(svc: &Service) -> FixesView {
    svc.fixes_list().unwrap()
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

// ---- ApplyAs: the Halt pair ----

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
