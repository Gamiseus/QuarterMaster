#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::{idle, CONSOLE_PATCH};
use qm_manager::ConflictResolutionSuggestion;
use qm_service::net::NetPolicy;
use qm_service::testing::{hold_preview_lock, FakeProbe, RecordingSink};
use qm_service::{
    ErrorKind, LoadOrderUpdate, Loadable, PreviewChanges, QmEvent, Scope, Service, SettingsPatch,
    SimulationOverview,
};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const PLAIN_TOML: &str = "[manifest]\nversion = \"1.0.0\"\n";

struct Ctx {
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    svc: Service,
}

fn ctx() -> Ctx {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(NetPolicy::deny_all());
    Ctx { fx, sink, svc }
}

/// Install the console patch mod, stage the default profile and run every warm-up job.
fn warmed_with_patch() -> Ctx {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", CONSOLE_PATCH);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);
    c
}

fn overview(svc: &Service) -> SimulationOverview {
    match svc.simulation_get() {
        Loadable::Ready(o) => o,
        Loadable::Loading => panic!("simulation still loading"),
    }
}

#[test]
fn simulation_ready_after_warm_reports_applied_patch() {
    let c = ctx();
    assert!(matches!(c.svc.simulation_get(), Loadable::Loading));
    drop(c);

    let c = warmed_with_patch();
    let o = overview(&c.svc);
    assert_eq!(o.total_patches, 1);
    assert_eq!(o.applied_patches, 1);
    assert_eq!(o.broken_anchors, 0);
    assert_eq!(o.files, vec!["conf.lua".to_string()]);
    let stat = &o.file_stats[0];
    assert_eq!(stat.target_file, "conf.lua");
    assert_eq!(
        (
            stat.original_lines,
            stat.patched_lines,
            stat.patches,
            stat.broken,
            stat.conflicts
        ),
        (1, 1, 1, 0, 0)
    );
    assert_eq!(stat.mods.len(), 1);
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::Invalidated {
            scope: Scope::LoadOrder
        }
    )));
    match c.svc.app_info().game {
        Loadable::Ready(Some(g)) => assert_eq!(g.version, "0.5.3b"),
        other => panic!("unexpected game info {other:?}"),
    }
}

#[test]
fn file_diff_uses_cached_simulation() {
    let c = ctx();
    assert!(matches!(
        c.svc.file_diff_get("conf.lua").unwrap(),
        Loadable::Loading
    ));
    drop(c);

    let c = warmed_with_patch();
    // Remove the staged mod: a fresh simulation would no longer touch conf.lua.
    let staged = c.fx.paths.profiles_dir.join("default").join("Mods");
    qm_manager::remove_junction_or_dir(&staged.join("probe")).unwrap();

    let diff = match c.svc.file_diff_get("conf.lua").unwrap() {
        Loadable::Ready(d) => d,
        Loadable::Loading => panic!("diff still loading"),
    };
    assert_eq!(diff.result.target_file, "conf.lua");
    assert_eq!(diff.original_lines, vec!["t.console = false".to_string()]);
    assert!(diff
        .result
        .attributed_lines
        .iter()
        .any(|l| l.text.contains("t.console = true")));
    assert_eq!(
        c.svc.file_diff_get("nope.lua").unwrap_err().kind,
        ErrorKind::NotFound
    );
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

#[test]
fn select_winner_without_index_is_invalid_input() {
    let c = ctx();
    let sug = ConflictResolutionSuggestion::SelectWinner {
        patch_a_id: "a".into(),
        mod_a_id: "ma".into(),
        patch_b_id: "b".into(),
        mod_b_id: "mb".into(),
        explanation: String::new(),
    };
    let e = c.svc.conflict_resolve(sug.clone(), None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);

    c.svc.conflict_resolve(sug, Some(0)).unwrap();
    let p = c.svc.profile_get("default").unwrap();
    assert_eq!(p.disabled_patches, vec!["b".to_string()]);
    idle(&c.svc);
}

#[test]
fn settings_update_rejects_non_mnb_exe() {
    let c = ctx();
    let other = c.fx.game_dir.join("game.exe");
    std::fs::write(&other, b"x").unwrap();
    let bad = SettingsPatch {
        game_exe_path: Some(other),
        ..Default::default()
    };
    assert_eq!(
        c.svc.settings_update(bad).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let missing = SettingsPatch {
        game_exe_path: Some(c.fx.game_dir.join("sub").join("MNB.EXE")),
        ..Default::default()
    };
    assert_eq!(
        c.svc.settings_update(missing).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let backups = SettingsPatch {
        max_save_backups: Some(0),
        ..Default::default()
    };
    assert_eq!(
        c.svc.settings_update(backups).unwrap_err().kind,
        ErrorKind::InvalidInput
    );

    let ok = SettingsPatch {
        game_exe_path: Some(c.fx.game_exe.clone()),
        max_save_backups: Some(5),
        ..Default::default()
    };
    let view = c.svc.settings_update(ok).unwrap();
    assert_eq!(view.max_save_backups, 5);
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::Invalidated {
            scope: Scope::Settings
        }
    )));
    idle(&c.svc);
}

#[test]
fn active_profile_edits_refused_while_running() {
    let probe = Arc::new(FakeProbe::new());
    let fx = support::Fixture::new();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    svc.profile_get("default").unwrap();
    let game2 = fx.tmp.path().join("game2");
    std::fs::create_dir_all(&game2).unwrap();
    std::fs::copy(&fx.game_exe, game2.join("mnb.exe")).unwrap();
    probe.set_running(Some(4242));

    let update = LoadOrderUpdate {
        mod_priorities: HashMap::new(),
        user_load_after: HashMap::new(),
        locked_mods: vec![],
        separators: vec![],
    };
    assert_eq!(
        svc.load_order_set(update).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    assert_eq!(
        svc.patch_set_enabled("p", false).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    let sug = ConflictResolutionSuggestion::SelectWinner {
        patch_a_id: "a".into(),
        mod_a_id: "ma".into(),
        patch_b_id: "b".into(),
        mod_b_id: "mb".into(),
        explanation: String::new(),
    };
    assert_eq!(
        svc.conflict_resolve(sug, Some(1)).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    let move_exe = SettingsPatch {
        game_exe_path: Some(game2.join("mnb.exe")),
        ..Default::default()
    };
    assert_eq!(
        svc.settings_update(move_exe).unwrap_err().kind,
        ErrorKind::GameRunning
    );
    // Re-sending the current path is not a change.
    let same = SettingsPatch {
        game_exe_path: Some(fx.game_exe.clone()),
        ..Default::default()
    };
    svc.settings_update(same).unwrap();
    assert!(svc
        .profile_get("default")
        .unwrap()
        .disabled_patches
        .is_empty());

    probe.exit(4242);
    let deadline = Instant::now() + Duration::from_secs(10);
    while svc.game_status().is_busy() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    idle(&svc);
}

#[test]
fn vanilla_rebuilds_after_game_exe_change() {
    let c = ctx();
    c.svc.warm_vanilla();
    idle(&c.svc);
    match c.svc.app_info().game {
        Loadable::Ready(Some(g)) => assert_eq!(g.version, "0.5.3b"),
        other => panic!("unexpected game info {other:?}"),
    }

    // A second install reporting another version.
    let game2 = c.fx.tmp.path().join("game2");
    std::fs::create_dir_all(&game2).unwrap();
    let exe2 = game2.join("mnb.exe");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&exe2).unwrap());
    zip.start_file("main.lua", zip::write::SimpleFileOptions::default())
        .unwrap();
    std::io::Write::write_all(
        &mut zip,
        b"version = \"0.6.0\"
",
    )
    .unwrap();
    zip.finish().unwrap();

    c.svc
        .settings_update(SettingsPatch {
            game_exe_path: Some(exe2),
            ..Default::default()
        })
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        if let Loadable::Ready(Some(g)) = c.svc.app_info().game {
            if g.version == "0.6.0" {
                break;
            }
        }
        assert!(Instant::now() < deadline, "vanilla was not rebuilt");
        std::thread::sleep(Duration::from_millis(10));
    }
    idle(&c.svc);
}

/// Like the game, a mod that fails to load is skipped and listed; the others still apply.
#[test]
fn simulation_lists_load_errors_and_keeps_other_mods() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", CONSOLE_PATCH);
    c.fx.add_mod("broken", "1.0.0", PLAIN_TOML);
    let installed = c.fx.paths.list_installed_mods();
    let broken = installed
        .iter()
        .find(|m| m.manifest.id == "broken")
        .unwrap();
    std::fs::write(broken.install_path.join("qm.toml"), "[manifest\nversion = ").unwrap();
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into(), "broken".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);

    let o = overview(&c.svc);
    assert_eq!(o.load_errors.len(), 1, "{:?}", o.load_errors);
    assert_eq!(o.load_errors[0].mod_id, "broken");
    assert!(o.plan_error.is_none());
    assert_eq!(o.applied_patches, 1);
}

/// A staged plan the game cannot use means no mods; the simulation says so.
#[test]
fn simulation_reports_a_plan_error() {
    let c = warmed_with_patch();
    assert!(overview(&c.svc).plan_error.is_none());
    let plan =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("load-order.json");
    std::fs::write(&plan, "{\"profile_id\": ").unwrap();
    c.svc.invalidate(Scope::LoadOrder);
    idle(&c.svc);
    let o = overview(&c.svc);
    let e = o.plan_error.expect("plan error");
    assert!(e.contains("line 1"), "{e}");
    assert_eq!(o.total_patches, 0);
}

const MAIN_PATCH: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "version = \"0.5.3b\""
position = "after"
payload = "print(\"probe\")"
"#;

/// main.lua is patched as the game loads it, with QuarterMaster's lines first, but the
/// diff and the anchor picker keep the file's own line numbers.
#[test]
fn main_lua_diff_and_anchor_lines_keep_file_numbers() {
    let c = ctx();
    c.fx.add_mod("probe", "1.0.0", MAIN_PATCH);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["probe".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);

    let diff = match c.svc.file_diff_get("main.lua").unwrap() {
        Loadable::Ready(d) => d,
        Loadable::Loading => panic!("diff still loading"),
    };
    assert_eq!(diff.original_lines.len(), 3);
    let lines: Vec<(usize, &str, bool)> = diff
        .result
        .attributed_lines
        .iter()
        .map(|l| (l.line_number, l.text.as_str(), l.mod_id.is_some()))
        .collect();
    assert_eq!(
        lines,
        vec![
            (1, "gameVersion = \"0.5.3b\"", false),
            (2, "version = \"0.5.3b\"", false),
            (3, "print(\"probe\")", true),
            (4, "love.audio.play(snd_halt)", false),
        ]
    );
    let rec = &diff.result.records[0];
    assert_eq!((rec.regions[0].start_line, rec.regions[0].end_line), (3, 3));
    assert_eq!(
        (
            diff.result.original_line_count,
            diff.result.patched_line_count
        ),
        (3, 4)
    );

    let got = c.svc.anchor_candidates("main.lua", 3, 1, None).unwrap();
    let seen: Vec<(u32, &str)> = got.iter().map(|a| (a.line, a.text.as_str())).collect();
    assert_eq!(
        seen,
        [
            (2, "version = \"0.5.3b\""),
            (3, "print(\"probe\")"),
            (4, "love.audio.play(snd_halt)")
        ]
    );
}

/// Anchored on the line CONSOLE_PATCH rewrites, so it breaks when it runs after it.
fn late_addon(payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"late\"\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"{payload}\"\n"
    )
}

/// `core` rewrites the console line, then `addon` (inserting `payload`) loses its anchor.
/// With `lua`, the game's lua51.dll is copied in first; None when it is not on this machine.
fn glue_world(payload: &str, lua: bool) -> Option<Ctx> {
    let c = ctx();
    if lua {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let dll = [
            qm_schema::dev_game!().join("lua51.dll"),
            root.join("../../game/lua51.dll"),
        ]
        .into_iter()
        .find(|p| p.is_file())?;
        std::fs::copy(dll, c.fx.game_dir.join("lua51.dll")).unwrap();
    }
    c.fx.add_mod_with_priority("core", "1.0.0", CONSOLE_PATCH, Some(10));
    c.fx.add_mod_with_priority("addon", "1.0.0", &late_addon(payload), Some(20));
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["core".into(), "addon".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);
    Some(c)
}

fn glue_suggestion(svc: &Service) -> ConflictResolutionSuggestion {
    overview(svc)
        .conflicts
        .iter()
        .flat_map(|c| &c.suggestions)
        .find(|s| matches!(s, ConflictResolutionSuggestion::GenerateGluePatch { .. }))
        .cloned()
        .unwrap_or_else(|| panic!("no Tier 2 suggestion: {:?}", overview(svc).conflicts))
}

fn profile_files(c: &Ctx) -> (Vec<u8>, Vec<u8>) {
    let dir = c.fx.paths.profiles_dir.join("default");
    let read = |p: std::path::PathBuf| std::fs::read(p).unwrap_or_default();
    (
        read(dir.join("profile.json")),
        read(dir.join("Mods").join("qm").join("load-order.json")),
    )
}

/// The glue tier goes through the preview, and a copy that stops a file from compiling
/// is refused with nothing written.
#[test]
fn conflict_resolve_refuses_a_glue_that_breaks_a_file() {
    let Some(c) = glue_world("if t.console then", true) else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    assert!(overview(&c.svc).compile_check.ran);
    let sug = glue_suggestion(&c.svc);
    let before = profile_files(&c);
    let e = c.svc.conflict_resolve(sug, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict);
    assert_eq!(
        e.message,
        "The fix was not applied: it would stop conf.lua from compiling."
    );
    assert!(before == profile_files(&c), "the profile was written");
    let p = c.svc.profile_get("default").unwrap();
    assert!(p.glue_patches.is_empty() && p.fixes.is_empty());
    idle(&c.svc);
}

/// A copy that breaks nothing passes the check and resolves the conflict.
#[test]
fn conflict_resolve_applies_a_clean_glue() {
    let c = glue_world("-- addon", false).unwrap();
    let sug = glue_suggestion(&c.svc);
    let ConflictResolutionSuggestion::GenerateGluePatch { glue_patch, .. } = &sug else {
        unreachable!()
    };
    let id = glue_patch.id.clone();
    c.svc.conflict_resolve(sug, None).unwrap();
    let p = c.svc.profile_get("default").unwrap();
    assert!(
        p.glue_patches.iter().any(|g| g.id == id),
        "{:?}",
        p.glue_patches
    );
    idle(&c.svc);
    let o = overview(&c.svc);
    assert!(o.conflicts.is_empty(), "{:?}", o.conflicts);
    assert_eq!(o.broken_anchors, 0);
}

/// A UI preview that starts while the glue check waits does not cancel the check.
#[test]
fn conflict_resolve_is_not_cancelled_by_a_newer_preview() {
    let c = glue_world("-- addon", false).unwrap();
    let sug = glue_suggestion(&c.svc);
    let hold = hold_preview_lock(&c.svc);
    let svc = c.svc.clone();
    let resolve = std::thread::spawn(move || svc.conflict_resolve(sug, None));
    std::thread::sleep(Duration::from_millis(200));
    let svc = c.svc.clone();
    let preview = std::thread::spawn(move || svc.simulation_preview(PreviewChanges::default()));
    std::thread::sleep(Duration::from_millis(200));
    drop(hold);
    resolve.join().unwrap().unwrap();
    preview.join().unwrap().unwrap();
    assert_eq!(c.svc.profile_get("default").unwrap().glue_patches.len(), 1);
    idle(&c.svc);
}

const CHAIN_PATCH: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "root"
name = "Root"
target = "conf.lua"
pattern = "t.missing = 1"
position = "after"
payload = "t.root = 1"

[[patches]]
[patches.pattern]
id = "next"
name = "Next"
target = "conf.lua"
pattern = "t.root = 1"
position = "after"
payload = "t.next = 1"
"#;

/// A patch that anchors on code that did not apply is grouped under it.
#[test]
fn simulation_lists_failure_groups_and_inferred_edges() {
    let c = ctx();
    c.fx.add_mod("chain", "1.0.0", CHAIN_PATCH);
    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["chain".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    idle(&c.svc);
    let o = overview(&c.svc);
    assert_eq!(o.failure_groups.len(), 1, "{:?}", o.failure_groups);
    let g = &o.failure_groups[0];
    assert_eq!(g.target_file, "conf.lua");
    assert_eq!(g.root_name, "Root");
    assert_eq!(
        g.members
            .iter()
            .map(|m| m.name.as_str())
            .collect::<Vec<_>>(),
        ["Next"]
    );
    assert_eq!(g.reason, qm_manager::failure_groups::FailureReason::NoMatch);
    assert_eq!(o.inferred_edges.len(), 1, "{:?}", o.inferred_edges);
    assert_eq!(o.inferred_edges[0].patch_id, g.members[0].patch_id);
    assert_eq!(o.inferred_edges[0].uses_patch_id, g.root);
}
