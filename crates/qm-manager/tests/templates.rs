#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Every mod template is a mod that passes `qm lint` against the game's own files and becomes
//! a mod of the user's when its names are replaced.
use qm_manager::devtools::lint_mod_directory;
use qm_manager::templates::{self, TemplateNames};
use std::collections::HashMap;

/// The game's Lua files from the local decompile (relative path to text), when present.
fn game_files() -> Option<HashMap<String, String>> {
    let root = qm_schema::dev_decompile!();
    if !root.join("main.lua").is_file() {
        return None;
    }
    let mut files = HashMap::new();
    for e in walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "lua") {
            let rel = p
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            files.insert(
                rel,
                String::from_utf8_lossy(&std::fs::read(p).unwrap()).into_owned(),
            );
        }
    }
    Some(files)
}

#[test]
fn every_template_passes_lint_against_the_game() {
    let Some(game) = game_files() else {
        eprintln!("decompile/ not found; skipped");
        return;
    };
    // One thread per template: each lint reads the whole game, so in turn they take long.
    let lint = |id: &str| {
        let tmp = tempfile::tempdir().unwrap();
        let names = TemplateNames::new("tpl_check", "Tpl Check", "Tester").unwrap();
        let dir = templates::create(tmp.path(), id, &names).unwrap();
        let report = lint_mod_directory(&dir, &game).unwrap();
        // A template lints clean: no errors and no warnings.
        let errors: Vec<String> = report
            .diagnostics
            .iter()
            .filter(|d| d.severity != qm_schema::DiagnosticSeverity::Info)
            .map(|d| d.message.clone())
            .collect();
        let clean = report.passed && errors.is_empty() && report.zero_match_patches.is_empty();
        (!clean).then(|| format!("{id}: {errors:?} {:?}", report.zero_match_patches))
    };
    let all = templates::templates();
    let failed: Vec<String> = std::thread::scope(|s| {
        let lint = &lint;
        let runs: Vec<_> = all.iter().map(|t| s.spawn(move || lint(&t.id))).collect();
        runs.into_iter().filter_map(|r| r.join().unwrap()).collect()
    });
    assert!(
        failed.is_empty(),
        "templates that do not lint:\n{}",
        failed.join("\n")
    );
}

#[test]
fn a_template_becomes_the_users_mod() {
    let tmp = tempfile::tempdir().unwrap();
    let names = TemplateNames::new("field_radio", "Field Radio", "Ada").unwrap();
    let dir = templates::create(tmp.path(), "keybind", &names).unwrap();
    assert_eq!(dir.file_name().unwrap(), "FieldRadio");
    let json = std::fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(
        json.contains("\"id\": \"field_radio\"") && json.contains("\"Ada\""),
        "{json}"
    );
    let config = std::fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(
        config.contains("id = \"field_radio_ping\"") && config.contains("FieldRadio.onPing"),
        "{config}"
    );
    assert!(!config.contains("example"), "{config}");
    assert!(
        templates::create(tmp.path(), "keybind", &names).is_err(),
        "an existing folder is refused"
    );
}

#[test]
fn a_name_with_quotes_keeps_every_file_readable() {
    let name = r#"Bob's "Big" Mod \"#;
    let names = TemplateNames::new("bobs_mod", name, name).unwrap();
    for t in templates::templates() {
        for (path, bytes) in templates::render(&t.id, &names).unwrap() {
            let text = String::from_utf8_lossy(&bytes);
            if path.ends_with(".toml") {
                let read = text.parse::<toml::Table>();
                assert!(read.is_ok(), "{} {path}: {read:?}", t.id);
            } else if path == "mod.json" {
                let read: serde_json::Value = serde_json::from_str(&text).unwrap();
                assert_eq!(read["name"], name, "{}", t.id);
            }
        }
    }
}
