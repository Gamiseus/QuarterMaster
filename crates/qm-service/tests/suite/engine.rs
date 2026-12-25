#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{self, PROBE_TOML};
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::engine::{EngineSeverity, EngineWriteRequest};
use qm_service::testing::{self, FakeProbe, RecordingSink};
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
/// folders QM Engine never lists.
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
