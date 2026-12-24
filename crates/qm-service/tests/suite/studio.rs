#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::studio::{PatchDraft, StudioForm, StudioOutcomeKind, StudioPatchKind};
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::VanillaFiles;
use qm_service::{ErrorKind, Service};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

const MAIN: &str = "function love.load()\n    setup()\nend\n\nfunction love.update(dt)\n    setup()\n    tick(dt)\nend\n";

fn service(paths: &QuarterMasterPaths) -> Service {
    Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all())
}

fn with_game(svc: &Service) {
    let mut files = HashMap::new();
    files.insert("main.lua".to_string(), MAIN.to_string());
    files.insert(
        "conf.lua".to_string(),
        "function love.conf(t)\nend\n".to_string(),
    );
    files.insert("assets/readme.txt".to_string(), "x".to_string());
    testing::seed_vanilla(
        svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files,
            assets: None,
            listing: None,
        },
    );
}

/// A workspace mod with a mod.json, a qm.toml with one comment and no patches.
fn mod_dir(fx: &support::Fixture) -> PathBuf {
    let dir = fx
        .paths
        .load_settings()
        .workspace_mods_dir
        .unwrap()
        .join("Radio");
    fs::create_dir_all(&dir).unwrap();
    fs::write(
        dir.join("mod.json"),
        "{\n  \"id\": \"radio\",\n  \"name\": \"Radio\",\n  \"version\": \"1.0.0\"\n}\n",
    )
    .unwrap();
    fs::write(
        dir.join("qm.toml"),
        "# Radio's patches\n[manifest]\nversion = \"1.0.0\"\n",
    )
    .unwrap();
    dir
}

fn hello() -> PatchDraft {
    PatchDraft {
        kind: Some(StudioPatchKind::Pattern),
        id: "radio:hello".into(),
        name: "Say hello".into(),
        target: vec!["main.lua".into()],
        pattern: "function love.load()".into(),
        position: "after".into(),
        payload: "    print(\"hello\")\n".into(),
        match_indent: Some(true),
        ..PatchDraft::default()
    }
}

#[test]
fn game_files_are_the_lua_files_once_the_game_is_read() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    assert!(!svc.studio_game_files().unwrap().game_ready);
    with_game(&svc);
    let files = svc.studio_game_files().unwrap();
    assert!(files.game_ready);
    let names: Vec<&str> = files.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["conf.lua", "main.lua"]);
    assert_eq!(files.files[1].lines, 8);
    let text = svc.studio_game_file("main.lua", true).unwrap();
    assert!(!text.with_mods, "no simulation: the game's own text");
    assert_eq!(text.text, MAIN);
    assert_eq!(
        svc.studio_game_file("nope.lua", false).unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn chosen_lines_are_counted_by_the_engines_matching() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    with_game(&svc);
    let once = svc
        .studio_matches("main.lua", "function love.load()", false)
        .unwrap();
    assert_eq!((once.count, once.lines.clone()), (1, vec![1]));
    // Indentation aside: `setup()` is in two places.
    let twice = svc.studio_matches("main.lua", "setup()", false).unwrap();
    assert_eq!((twice.count, twice.lines.clone()), (2, vec![2, 6]));
    let none = svc
        .studio_matches("main.lua", "no such line", false)
        .unwrap();
    assert_eq!(none.count, 0);
}

#[test]
fn the_preview_is_the_engines_result_without_touching_the_mod() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    let before = fs::read_to_string(dir.join("qm.toml")).unwrap();
    let svc = service(&fx.paths);
    with_game(&svc);
    let p = svc.studio_preview("Radio", &hello(), None, false).unwrap();
    assert_eq!(
        p.outcome.kind,
        StudioOutcomeKind::Applied,
        "{:?}",
        p.outcome
    );
    assert_eq!(p.outcome.matched, 1);
    assert!(
        p.text
            .starts_with("function love.load()\n    print(\"hello\")\n    setup()\n"),
        "{}",
        p.text
    );
    let mine: Vec<(u32, u32)> = p
        .changed
        .iter()
        .filter(|r| r.mine)
        .map(|r| (r.start, r.end))
        .collect();
    assert_eq!(mine, [(2, 2)]);
    assert_eq!(fs::read_to_string(dir.join("qm.toml")).unwrap(), before);

    let mut miss = hello();
    miss.pattern = "no such line".into();
    let p = svc.studio_preview("Radio", &miss, None, false).unwrap();
    assert_eq!(p.outcome.kind, StudioOutcomeKind::NoMatch);
    assert_eq!(p.text, MAIN);

    let mut nameless = hello();
    nameless.id.clear();
    let p = svc.studio_preview("Radio", &nameless, None, false).unwrap();
    assert_eq!(p.outcome.kind, StudioOutcomeKind::Invalid);
}

#[test]
fn saving_writes_the_short_form_lists_the_feature_and_reads_back() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    let svc = service(&fx.paths);
    let listed = svc.studio_patches("Radio").unwrap();
    assert!(listed.patches.is_empty());
    assert_eq!(listed.mod_id, "radio");
    let saved = svc
        .studio_save("Radio", &hello(), None, Some(&listed.hash))
        .unwrap();
    assert_eq!(saved.at.form, StudioForm::Short);
    assert!(saved.feature_added);
    let toml = fs::read_to_string(dir.join("qm.toml")).unwrap();
    assert!(
        toml.starts_with("# Radio's patches\n[manifest]\nversion = \"1.0.0\"\n"),
        "{toml}"
    );
    assert!(toml.contains("[[pattern]]\nid = \"radio:hello\""), "{toml}");
    let json = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(
        json.contains("\"qm_features\": [\"short_patches\"],\n  \"id\": \"radio\""),
        "{json}"
    );

    let back = svc.studio_patches("Radio").unwrap();
    assert_eq!(back.patches.len(), 1);
    assert_eq!(back.patches[0].draft, hello());
    assert!(back.patches[0].editable);

    // Edited in place, with the hash it read; a stale hash is refused.
    let mut changed = hello();
    changed.payload = "    print(\"hi\")\n".into();
    assert_eq!(
        svc.studio_save("Radio", &changed, Some(&back.patches[0].at), Some("stale"))
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    svc.studio_save(
        "Radio",
        &changed,
        Some(&back.patches[0].at),
        Some(&back.hash),
    )
    .unwrap();
    let again = svc.studio_patches("Radio").unwrap();
    assert_eq!(again.patches.len(), 1);
    assert_eq!(again.patches[0].draft.payload, "    print(\"hi\")\n");
    // The feature is listed once.
    let json = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert_eq!(json.matches("short_patches").count(), 1);

    let hash = svc
        .studio_remove("Radio", &again.patches[0].at, Some(&again.hash))
        .unwrap();
    let toml = fs::read_to_string(dir.join("qm.toml")).unwrap();
    assert!(!toml.contains("[[pattern]]"), "{toml}");
    assert!(toml.starts_with("# Radio's patches\n"));
    assert_eq!(svc.studio_patches("Radio").unwrap().hash, hash);
}

#[test]
fn a_long_form_file_gets_long_form_patches_and_no_feature() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    fs::write(
        dir.join("qm.toml"),
        "[[patches]]\n[patches.pattern]\nid = \"radio:old\"\ntarget = \"main.lua\"\npattern = \"tick(dt)\"\nposition = \"before\"\npayload = \"x()\"\n",
    )
    .unwrap();
    let svc = service(&fx.paths);
    let listed = svc.studio_patches("Radio").unwrap();
    assert!(listed.long_form);
    let saved = svc
        .studio_save("Radio", &hello(), None, Some(&listed.hash))
        .unwrap();
    assert_eq!(saved.at.form, StudioForm::Long);
    assert_eq!(saved.at.index, 1);
    assert!(!saved.feature_added);
    assert!(!fs::read_to_string(dir.join("mod.json"))
        .unwrap()
        .contains("qm_features"));
    let back = svc.studio_patches("Radio").unwrap();
    assert_eq!(back.patches.len(), 2);
    assert_eq!(back.patches[1].draft.id, "radio:hello");
}

#[test]
fn patches_in_qm_folder_files_are_saved_back_into_their_file() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    fs::create_dir_all(dir.join("qm")).unwrap();
    fs::write(
        dir.join("qm/hud.toml"),
        "# HUD patches
[manifest]
version = \"1.0.0\"

[[module]]
id = \"radio:hud\"
source = \"hud.lua\"
name = \"includes/hud\"
",
    )
    .unwrap();
    let svc = service(&fx.paths);
    let listed = svc.studio_patches("Radio").unwrap();
    assert_eq!(listed.patches.len(), 1);
    let hud = &listed.patches[0];
    assert_eq!(hud.at.file, "qm/hud.toml");
    assert!(hud.editable);
    let mut d = hud.draft.clone();
    d.name = "includes/hud2".into();
    // The qm.toml hash is not this file's.
    assert_eq!(
        svc.studio_save("Radio", &d, Some(&hud.at), Some(&listed.hash))
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    let saved = svc
        .studio_save("Radio", &d, Some(&hud.at), Some(&hud.hash))
        .unwrap();
    assert_eq!(saved.at.file, "qm/hud.toml");
    let text = fs::read_to_string(dir.join("qm/hud.toml")).unwrap();
    assert!(
        text.starts_with(
            "# HUD patches
"
        ),
        "{text}"
    );
    assert!(text.contains("name = \"includes/hud2\""), "{text}");
    assert!(!fs::read_to_string(dir.join("qm.toml"))
        .unwrap()
        .contains("hud2"));
    // A file that is not one of the mod's patch files is refused.
    let mut other = hud.at.clone();
    other.file = "../qm.toml".into();
    assert!(svc.studio_save("Radio", &d, Some(&other), None).is_err());
    let hash = svc.studio_patches("Radio").unwrap().patches[0].hash.clone();
    svc.studio_remove("Radio", &hud.at, Some(&hash)).unwrap();
    assert!(!fs::read_to_string(dir.join("qm/hud.toml"))
        .unwrap()
        .contains("[[module]]"));
}

/// A module patch with no name or no file would keep the whole qm.toml from loading.
#[test]
fn a_module_patch_needs_a_name_and_a_file() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    fs::create_dir_all(dir.join("qm")).unwrap();
    fs::write(
        dir.join("qm/hud.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[[module]]\nid = \"radio:hud\"\nsource = \"hud.lua\"\nname = \"includes/hud\"\n",
    )
    .unwrap();
    let svc = service(&fx.paths);
    let hud = svc.studio_patches("Radio").unwrap().patches[0].clone();
    let before = fs::read_to_string(dir.join("qm/hud.toml")).unwrap();
    let mut unnamed = hud.draft.clone();
    unnamed.name = " ".into();
    let mut no_file = hud.draft.clone();
    no_file.source = Vec::new();
    for (draft, what) in [(unnamed, "name"), (no_file, "Lua file")] {
        let e = svc
            .studio_save("Radio", &draft, Some(&hud.at), Some(&hud.hash))
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput);
        assert!(e.message.contains(what), "{}", e.message);
    }
    assert_eq!(fs::read_to_string(dir.join("qm/hud.toml")).unwrap(), before);
}

/// The active profile's result for main.lua: another mod's patch run by the engine.
fn seed_other_mod(svc: &Service, fx: &support::Fixture) {
    let stage = fx.paths.root_dir.join("other-stage");
    let m = stage.join("other");
    fs::create_dir_all(&m).unwrap();
    fs::write(
        m.join("mod.json"),
        r#"{"id": "other", "name": "Other", "version": "1.0.0"}"#,
    )
    .unwrap();
    fs::write(
        m.join("qm.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"other:tick\"\nname = \"Faster ticks\"\ntarget = \"main.lua\"\npattern = \"tick(dt)\"\nposition = \"at\"\npayload = \"tick(dt * 2)\"\n",
    )
    .unwrap();
    let table = qm_core::patch::table::PatchTable::load_strict(&stage).unwrap();
    let traced = table
        .apply_prepared_traced(&table.prepare(), "main.lua", MAIN)
        .unwrap();
    let mut report = testing::empty_simulation_report();
    report
        .traces
        .insert("main.lua".to_string(), Arc::new(traced.trace));
    testing::seed_simulation(svc, report);
}

#[test]
fn with_other_mods_the_file_and_the_preview_start_from_the_profiles_result() {
    let fx = support::Fixture::new();
    mod_dir(&fx);
    let svc = service(&fx.paths);
    with_game(&svc);
    seed_other_mod(&svc, &fx);
    let file = svc.studio_game_file("main.lua", true).unwrap();
    assert!(file.with_mods);
    assert!(file.text.contains("tick(dt * 2)"));
    assert_eq!(file.runs.len(), 1);
    assert_eq!(
        (file.runs[0].start, file.runs[0].mod_id.as_str()),
        (7, "other")
    );
    let files = svc.studio_game_files().unwrap();
    assert_eq!(
        files
            .files
            .iter()
            .find(|f| f.path == "main.lua")
            .unwrap()
            .changed_by,
        1
    );

    // The other mod took `tick(dt)`: a patch on it finds nothing with mods, one place without.
    let mut on_tick = hello();
    on_tick.pattern = "tick(dt)".into();
    on_tick.position = "before".into();
    assert_eq!(
        svc.studio_preview("Radio", &on_tick, None, false)
            .unwrap()
            .outcome
            .kind,
        StudioOutcomeKind::Applied
    );
    let with = svc.studio_preview("Radio", &on_tick, None, true).unwrap();
    assert_eq!(with.outcome.kind, StudioOutcomeKind::NoMatch);
    assert!(!with.mod_in_base);
    assert_eq!(
        svc.studio_matches("main.lua", "tick(dt)", true)
            .unwrap()
            .count,
        0
    );
    let ids = svc.studio_patch_ids("Radio").unwrap();
    assert!(ids.iter().all(|i| i.mod_id != "radio"));
}
