#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::studio::{PatchDraft, StudioForm, StudioOutcomeKind, StudioPatchKind};
use qm_service::ops::vehicle_edit::{TurretEdit, VehicleEdits};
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

/// A mod's root patch file made by a tool has the `[manifest]` the loader needs, one named
/// `quartermaster.toml` is written and no second file made beside it, and a save over a file
/// that changed since it was read is refused.
#[test]
fn the_tools_write_the_patch_file_the_mod_has() {
    let fx = support::Fixture::new();
    let dir = mod_dir(&fx);
    let svc = service(&fx.paths);
    let turret = || VehicleEdits {
        turrets: Some(vec![TurretEdit {
            was: None,
            def: serde_json::from_value(serde_json::json!({ "id": "mg", "file": "mg.png" }))
                .unwrap(),
        }]),
        overlays: None,
    };
    let loads = |file: &str| {
        let text = fs::read_to_string(dir.join(file)).unwrap();
        toml::from_str::<qm_core::patch::PatchFile>(&text).unwrap();
        text
    };

    fs::remove_file(dir.join("qm.toml")).unwrap();
    svc.engine_map_type_save("Radio", "field", "{}", false)
        .unwrap();
    assert!(loads("qm.toml").contains("[map_types.field]"));
    fs::remove_file(dir.join("qm.toml")).unwrap();
    let saved = svc
        .engine_vehicle_save("Radio", "tiger", None, turret(), None)
        .unwrap();
    assert!(loads("qm.toml").contains("[vehicles.tiger]"));

    fs::rename(dir.join("qm.toml"), dir.join("quartermaster.toml")).unwrap();
    svc.studio_save("Radio", &hello(), None, None).unwrap();
    svc.engine_map_type_save("Radio", "field", "{}", false)
        .unwrap();
    let listed = svc.studio_patches("Radio").unwrap();
    assert_eq!(listed.patches[0].at.file, "quartermaster.toml");
    let text = loads("quartermaster.toml");
    assert!(text.contains("[[pattern]]") && text.contains("[map_types.field]"));
    assert!(!dir.join("qm.toml").exists());

    let stale = svc.engine_vehicle_save("Radio", "tiger", None, turret(), Some(&saved.hash));
    assert_eq!(stale.unwrap_err().kind, ErrorKind::Conflict);

    // One in a folder below qm/ is edited where it is.
    fs::create_dir_all(dir.join("qm/hud")).unwrap();
    fs::write(
        dir.join("qm/hud/a.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[[pattern]]\nid = \"radio:a\"\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"at\"\npayload = \"y\"\n",
    )
    .unwrap();
    let listed = svc.studio_patches("Radio").unwrap();
    let nested = listed
        .patches
        .iter()
        .find(|p| p.draft.id == "radio:a")
        .unwrap();
    svc.studio_save("Radio", &nested.draft, Some(&nested.at), Some(&nested.hash))
        .unwrap();
}
