#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{self, PROBE_TOML};
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::engine::{
    EngineModKind, EngineSeverity, EngineSymbolKind, EngineWriteRequest,
};
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::VanillaFiles;
use qm_service::{ErrorKind, Service};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

fn service(paths: &QuarterMasterPaths) -> Service {
    let svc = Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    testing::engine_delete_for_good(&svc);
    svc
}

fn workspace(fx: &support::Fixture) -> PathBuf {
    fx.paths.load_settings().workspace_mods_dir.unwrap()
}

/// A workspace with a patch mod, a faction mod, an assets mod, an empty folder, and the
/// folders the Mod Engine never lists.
fn sample(fx: &support::Fixture) -> PathBuf {
    let ws = workspace(fx);
    let write = |rel: &str, text: &str| {
        let p = ws.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    };
    write(
        "FieldRadio/mod.json",
        r#"{"id": "field_radio", "name": "Field Radio", "version": "1.2.0"}"#,
    );
    write("FieldRadio/qm.toml", PROBE_TOML);
    write("FieldRadio/radio.lua", "local R = {}\nreturn R\n");
    write("FieldRadio/.git/config", "x");
    write("EasternFront/faction.toml", "name = \"Eastern Front\"\n");
    write("Sounds/assets/sounds/garand1.wav", "RIFF");
    fs::create_dir_all(ws.join("Scratch")).unwrap();
    write("_game_dump/main.lua", "x");
    write(".hidden/mod.json", "{}");
    ws
}

#[test]
fn projects_are_the_workspace_folders_with_their_kind() {
    let fx = support::Fixture::new();
    sample(&fx);
    let svc = service(&fx.paths);
    let p = svc.engine_projects().unwrap();
    assert!(p.workspace_set);
    let seen: Vec<(&str, &str, EngineModKind)> = p
        .projects
        .iter()
        .map(|x| (x.folder.as_str(), x.name.as_str(), x.kind))
        .collect();
    assert_eq!(
        seen,
        [
            ("EasternFront", "EasternFront", EngineModKind::Faction),
            ("FieldRadio", "Field Radio", EngineModKind::Patch),
            ("Scratch", "Scratch", EngineModKind::Unmanaged),
            ("Sounds", "Sounds", EngineModKind::Assets),
        ]
    );
    let radio = p
        .projects
        .iter()
        .find(|x| x.folder == "FieldRadio")
        .unwrap();
    assert_eq!(radio.id.as_deref(), Some("field_radio"));
    assert_eq!(radio.version.as_deref(), Some("1.2.0"));
    assert!(!radio.in_library);
}

#[test]
fn without_a_workspace_folder_there_are_no_projects() {
    let fx = support::Fixture::new();
    let mut s = fx.paths.load_settings();
    s.workspace_mods_dir = None;
    fx.paths.save_settings(&s).unwrap();
    let svc = service(&fx.paths);
    let p = svc.engine_projects().unwrap();
    assert!(!p.workspace_set && p.projects.is_empty());
    assert_eq!(
        svc.engine_tree("Any").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn only_real_mod_folders_and_paths_inside_them_are_accepted() {
    let fx = support::Fixture::new();
    let ws = sample(&fx);
    let svc = service(&fx.paths);
    for folder in [
        "..",
        "../data",
        "_game_dump",
        ".hidden",
        "a/b",
        "C:\\x",
        "",
        "qm",
        "Missing",
    ] {
        let e = svc.engine_tree(folder).unwrap_err();
        assert!(
            matches!(e.kind, ErrorKind::InvalidInput | ErrorKind::NotFound),
            "{folder}: {e:?}"
        );
    }
    for path in [
        "../mod.json",
        "/etc/x",
        "C:/x.lua",
        "a/../../b",
        "con.lua",
        "",
    ] {
        let e = svc.engine_file_read("FieldRadio", path).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{path}: {e:?}");
    }
    // A link inside the mod that points elsewhere is not followed.
    let outside = fx.tmp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret.lua"), "x").unwrap();
    qm_manager::profiles::create_dir_junction_or_copy(
        &outside,
        &ws.join("FieldRadio").join("link"),
    )
    .unwrap();
    if qm_manager::profiles::is_reparse_point(&ws.join("FieldRadio").join("link")) {
        let e = svc
            .engine_file_read("FieldRadio", "link/secret.lua")
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput);
        let tree = svc.engine_tree("FieldRadio").unwrap();
        assert!(tree.entries.iter().all(|e| !e.path.starts_with("link")));
        // A whole mod folder that is a link is refused too.
        qm_manager::profiles::create_dir_junction_or_copy(&outside, &ws.join("Linked")).unwrap();
        assert_eq!(
            svc.engine_tree("Linked").unwrap_err().kind,
            ErrorKind::InvalidInput
        );
    }
}

#[test]
fn the_tree_lists_files_and_folders_without_dot_names() {
    let fx = support::Fixture::new();
    sample(&fx);
    let svc = service(&fx.paths);
    let tree = svc.engine_tree("FieldRadio").unwrap();
    let paths: Vec<&str> = tree.entries.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["mod.json", "qm.toml", "radio.lua"]);
    assert!(!tree.truncated);
    let sounds = svc.engine_tree("Sounds").unwrap();
    assert!(sounds
        .entries
        .iter()
        .any(|e| e.folder && e.path == "assets/sounds"));
}

#[test]
fn a_save_keeps_line_endings_and_refuses_a_file_changed_on_disk() {
    let fx = support::Fixture::new();
    let ws = sample(&fx);
    let file = ws.join("FieldRadio").join("radio.lua");
    fs::write(&file, b"\xEF\xBB\xBFlocal R = {}\r\nreturn R\r\n").unwrap();
    let svc = service(&fx.paths);
    let opened = svc.engine_file_read("FieldRadio", "radio.lua").unwrap();
    assert!(opened.crlf && opened.bom);
    assert_eq!(opened.text, "local R = {}\nreturn R\n");

    let saved = svc
        .engine_file_write(
            "FieldRadio",
            EngineWriteRequest {
                path: "radio.lua".into(),
                text: "local R = { on = true }\nreturn R\n".into(),
                expected_hash: Some(opened.hash.clone()),
                crlf: opened.crlf,
                bom: opened.bom,
            },
        )
        .unwrap();
    assert_eq!(
        fs::read(&file).unwrap(),
        b"\xEF\xBB\xBFlocal R = { on = true }\r\nreturn R\r\n"
    );
    assert_ne!(saved.hash, opened.hash);

    // Someone else changed it: the old hash no longer matches.
    fs::write(&file, "changed elsewhere\n").unwrap();
    let e = svc
        .engine_file_write(
            "FieldRadio",
            EngineWriteRequest {
                path: "radio.lua".into(),
                text: "mine\n".into(),
                expected_hash: Some(saved.hash),
                crlf: false,
                bom: false,
            },
        )
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict);
    assert_eq!(fs::read_to_string(&file).unwrap(), "changed elsewhere\n");
    // No temp file is left behind.
    let leftovers: Vec<_> = fs::read_dir(ws.join("FieldRadio"))
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".qm-tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn files_and_folders_are_created_renamed_and_deleted_inside_the_mod() {
    let fx = support::Fixture::new();
    let ws = sample(&fx);
    let svc = service(&fx.paths);
    svc.engine_file_create("FieldRadio", "scripts", true)
        .unwrap();
    svc.engine_file_create("FieldRadio", "scripts/extra.lua", false)
        .unwrap();
    assert_eq!(
        svc.engine_file_create("FieldRadio", "scripts/extra.lua", false)
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    svc.engine_file_rename("FieldRadio", "scripts/extra.lua", "scripts/more.lua")
        .unwrap();
    assert!(ws.join("FieldRadio/scripts/more.lua").is_file());
    assert_eq!(
        svc.engine_file_rename("FieldRadio", "radio.lua", "qm.toml")
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        svc.engine_file_rename("FieldRadio", "scripts", "scripts/inner")
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
    // A change of case only is allowed.
    svc.engine_file_rename("FieldRadio", "radio.lua", "Radio.lua")
        .unwrap();
    svc.engine_file_delete("FieldRadio", "scripts").unwrap();
    assert!(!ws.join("FieldRadio/scripts").exists());
    assert_eq!(
        svc.engine_file_delete("FieldRadio", "scripts")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn checks_use_the_loaders_rules_and_say_where() {
    let fx = support::Fixture::new();
    sample(&fx);
    let svc = service(&fx.paths);

    // A patch file missing keys: an error with its place.
    let broken = "[manifest]\nversion = \"1.0.0\"\n\n[[pattern]]\ntarget = \"main.lua\"\n";
    let c = svc.engine_check("FieldRadio", "qm.toml", broken).unwrap();
    assert_eq!(c.diagnostics.len(), 1);
    assert_eq!(c.diagnostics[0].severity, EngineSeverity::Error);
    assert!(c.diagnostics[0].line.is_some());

    // A key the loader ignores is a warning on its line.
    let typo = "[manifest]\nversion = \"1.0.0\"\n\n[[pattern]]\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"after\"\npayload = \"y\"\npaylod = \"z\"\n";
    let c = svc.engine_check("FieldRadio", "qm.toml", typo).unwrap();
    assert_eq!(c.diagnostics[0].severity, EngineSeverity::Warning);
    assert_eq!(c.diagnostics[0].line, Some(9));

    // TOML syntax in another file, and JSON syntax.
    let c = svc
        .engine_check("FieldRadio", "notes.toml", "a = \n")
        .unwrap();
    assert_eq!(c.diagnostics[0].source, "toml");
    let c = svc
        .engine_check("FieldRadio", "data.json", "{\n  \"a\": 1,\n}\n")
        .unwrap();
    assert_eq!(c.diagnostics[0].line, Some(3));

    // mod.json: a bad id is a warning, pointed at its key.
    let c = svc
        .engine_check(
            "FieldRadio",
            "mod.json",
            "{\n  \"id\": \"Bad Id\",\n  \"name\": \"X\",\n  \"version\": \"1.0.0\"\n}\n",
        )
        .unwrap();
    assert!(
        c.diagnostics
            .iter()
            .any(|d| d.severity == EngineSeverity::Warning && d.line == Some(2)),
        "{c:?}"
    );
    let c = svc
        .engine_check(
            "FieldRadio",
            "mod.json",
            r#"{"id": "ok", "name": "Ok", "version": "1.0.0"}"#,
        )
        .unwrap();
    assert!(
        c.diagnostics
            .iter()
            .all(|d| d.severity != EngineSeverity::Error),
        "{c:?}"
    );

    // A faction file with an unknown side.
    let c = svc
        .engine_check(
            "EasternFront",
            "faction.toml",
            "name = \"E\"\nreplaces = \"martians\"\n",
        )
        .unwrap();
    assert!(!c.diagnostics.is_empty());

    // Markdown and other text: nothing to check.
    assert!(svc
        .engine_check("FieldRadio", "README.md", "# x")
        .unwrap()
        .diagnostics
        .is_empty());
}

#[test]
fn lua_is_checked_with_the_games_compiler_when_there_is_one() {
    let fx = support::Fixture::new();
    sample(&fx);
    let has_lua = support::with_game_lua(&fx);
    let svc = service(&fx.paths);
    let c = svc
        .engine_check("FieldRadio", "radio.lua", "local x = \nreturn x\n")
        .unwrap();
    if has_lua {
        assert!(c.lua_checked);
        assert_eq!(c.diagnostics.len(), 1, "{c:?}");
        assert_eq!(c.diagnostics[0].source, "lua");
        assert!(c.diagnostics[0].line.is_some());
        let ok = svc
            .engine_check("FieldRadio", "radio.lua", "return 1\n")
            .unwrap();
        assert!(ok.diagnostics.is_empty());
    } else {
        assert!(!c.lua_checked && c.diagnostics.is_empty());
    }
}

#[test]
fn a_full_check_is_the_mods_lint_and_is_remembered() {
    let fx = support::Fixture::new();
    let ws = sample(&fx);
    fs::write(
        ws.join("FieldRadio/qm.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"field_radio:hello\"\nname = \"Hello\"\ntarget = \"main.lua\"\npattern = \"no such line\"\nposition = \"after\"\npayload = \"print(1)\"\n",
    )
    .unwrap();
    let svc = service(&fx.paths);
    let mut files = std::collections::HashMap::new();
    files.insert("main.lua".to_string(), "print(0)\n".to_string());
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files,
            assets: None,
            listing: None,
        },
    );
    let lint = svc.engine_lint("FieldRadio").unwrap();
    assert!(!lint.passed && lint.game_checked);
    assert_eq!(lint.zero_match_patches, 1);
    let miss = lint
        .diagnostics
        .iter()
        .find(|d| d.message.contains("0 matches"))
        .unwrap();
    assert_eq!(miss.path.as_deref(), Some("qm.toml"));
    assert_eq!(miss.line, Some(6));
    let p = svc.engine_projects().unwrap();
    let radio = p
        .projects
        .iter()
        .find(|x| x.folder == "FieldRadio")
        .unwrap();
    assert!(radio.last_check.unwrap().errors >= 1);
}

#[test]
fn the_games_symbols_come_from_its_files() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    assert!(svc.engine_symbols().is_empty());
    let mut files = std::collections::HashMap::new();
    files.insert(
        "main.lua".to_string(),
        "function love.update(dt)\nend\nplayer = {}\nlocal function hidden() end\n".to_string(),
    );
    files.insert(
        "includes/ai.lua".to_string(),
        "function think(dude)\nend\n".to_string(),
    );
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files,
            assets: None,
            listing: None,
        },
    );
    let s = svc.engine_symbols();
    let names: Vec<(&str, EngineSymbolKind)> =
        s.iter().map(|x| (x.name.as_str(), x.kind)).collect();
    assert_eq!(
        names,
        [
            ("love.update", EngineSymbolKind::Function),
            ("player", EngineSymbolKind::Table),
            ("think", EngineSymbolKind::Function),
        ]
    );
    assert_eq!(s[2].file, "includes/ai.lua");
}

#[test]
fn a_library_mod_is_copied_into_the_workspace_without_its_integrity_record() {
    let fx = support::Fixture::new();
    let ws = workspace(&fx);
    fx.add_mod("gcore", "1.4.0", PROBE_TOML);
    let svc = service(&fx.paths);
    let lib = svc.engine_library_mods();
    assert!(lib.iter().any(|m| m.id == "gcore" && m.version == "1.4.0"));
    let folder = svc.engine_copy_to_workspace("gcore", "1.4.0").unwrap();
    assert!(ws.join(&folder).join("qm.toml").is_file());
    assert!(!ws.join(&folder).join(".qm-integrity.json").exists());
    // A second copy gets its own folder.
    let again = svc.engine_copy_to_workspace("gcore", "1.4.0").unwrap();
    assert_ne!(again, folder);
    assert!(again.starts_with(&folder));
    assert_eq!(
        svc.engine_copy_to_workspace("gcore", "9.9.9")
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    let p = svc.engine_projects().unwrap();
    assert!(p
        .projects
        .iter()
        .any(|x| x.folder == folder && x.in_library));
}

/// A map type made with the editor and taken out again leaves qm.toml and mod.json as they
/// were apart from the feature names: no empty [map] or [map_types]; a mod.json written one
/// name a line gets its names one a line.
#[test]
fn a_map_type_made_and_deleted_leaves_no_empty_tables() {
    let fx = support::Fixture::new();
    let ws = workspace(&fx);
    fs::create_dir_all(ws.join("Maps")).unwrap();
    let before = "[manifest]\nversion = \"1.0.0\"\n";
    fs::write(ws.join("Maps/qm.toml"), before).unwrap();
    fs::write(
        ws.join("Maps/mod.json"),
        "{\n  \"id\": \"maps\",\n  \"qm_features\": [\n    \"ribbons\"\n  ]\n}\n",
    )
    .unwrap();
    let svc = service(&fx.paths);
    svc.engine_map_type_save("Maps", "fields", r#"{"name":"Fields"}"#, true)
        .unwrap();
    let text = fs::read_to_string(ws.join("Maps/qm.toml")).unwrap();
    assert!(text.contains("{ type = \"fields\", weight = 1 }"), "{text}");
    svc.engine_map_type_delete("Maps", "fields").unwrap();
    let after = fs::read_to_string(ws.join("Maps/qm.toml")).unwrap();
    assert_eq!(after.trim_end(), before.trim_end(), "{after}");
    let json = fs::read_to_string(ws.join("Maps/mod.json")).unwrap();
    assert!(
        json.contains("    \"ribbons\",\n    \"map_types\"\n  ]"),
        "{json}"
    );
}
