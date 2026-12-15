#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Every mod template is a mod that passes `qm lint` against the game's own files and becomes
//! a mod of the user's when its names are replaced.
use qm_manager::devtools::lint_mod_directory;
use qm_manager::templates::{self, TemplateNames};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

/// The game's Lua files from the local decompile (relative path to text), when present.
fn game_files() -> Option<HashMap<String, String>> {
    let root = workspace().join("decompile");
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
fn the_catalog_has_every_wiki_part_and_unique_aliases() {
    let all = templates::templates();
    assert!(all.len() >= 30, "{} templates", all.len());
    let mut aliases: Vec<&str> = all
        .iter()
        .flat_map(|t| t.aliases.iter().map(String::as_str))
        .collect();
    aliases.sort();
    let before = aliases.len();
    aliases.dedup();
    assert_eq!(before, aliases.len(), "an alias is used twice");
    for t in &all {
        assert!(
            t.files.iter().any(|f| f == "mod.json"),
            "{}: no mod.json",
            t.id
        );
        assert!(
            t.files.contains(&t.open),
            "{}: opens {} it does not have",
            t.id,
            t.open
        );
        assert!(!t.summary.is_empty() && !t.section.is_empty(), "{}", t.id);
    }
    // Every image and sound is one the game can open.
    for t in &all {
        for (path, bytes) in templates::render(&t.id, &TemplateNames::example()).unwrap() {
            let lower = path.to_lowercase();
            if lower.ends_with(".png") {
                assert!(
                    bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.get(12..16) == Some(b"IHDR"),
                    "{}: {path} is not a PNG",
                    t.id
                );
            } else if lower.ends_with(".wav") {
                assert!(
                    bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WAVE"),
                    "{}: {path} is not a WAV",
                    t.id
                );
            }
        }
    }
    for old in ["empty", "patch", "module", "settings", "assets", "faction"] {
        assert!(
            templates::find(old).is_some(),
            "qm new {old} has no template"
        );
    }
}

#[test]
fn every_template_passes_lint_against_the_game() {
    let Some(game) = game_files() else {
        eprintln!("decompile/ not found; skipped");
        return;
    };
    let mut failed = Vec::new();
    for t in templates::templates() {
        let tmp = tempfile::tempdir().unwrap();
        let names = TemplateNames::new("tpl_check", "Tpl Check", "Tester").unwrap();
        let dir = templates::create(tmp.path(), &t.id, &names).unwrap();
        let report = lint_mod_directory(&dir, &game).unwrap();
        // A template lints clean: no errors and no warnings.
        let errors: Vec<String> = report
            .diagnostics
            .iter()
            .filter(|d| d.severity != qm_schema::DiagnosticSeverity::Info)
            .map(|d| d.message.clone())
            .collect();
        if !report.passed || !errors.is_empty() || !report.zero_match_patches.is_empty() {
            failed.push(format!(
                "{}: {:?} {:?}",
                t.id, errors, report.zero_match_patches
            ));
        }
    }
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
