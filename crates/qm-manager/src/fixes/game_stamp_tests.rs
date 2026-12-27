//! Tests for the game-update stamps (D74).
use super::super::*;
use super::*;
use crate::profiles::builtin_vanilla_profile;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const GCORE: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"gcore:main_lua:16\"\ntarget = \"main.lua\"\npattern = \"love.audio.play(snd_halt)\"\nposition = \"after\"\npayload = \"-- gcore halt\"\n";
const OTHER: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"other:a\"\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"-- other\"\n";

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn mods() -> (TempDir, RawLoad) {
    let t = TempDir::new().unwrap();
    write(
        t.path(),
        "gcore/mod.json",
        r#"{"id": "gcore", "name": "GCore", "version": "1.0.0"}"#,
    );
    write(t.path(), "gcore/qm.toml", GCORE);
    write(
        t.path(),
        "other/mod.json",
        r#"{"id": "other", "name": "Other", "version": "2.0.0"}"#,
    );
    write(t.path(), "other/qm.toml", OTHER);
    let raw = qm_core::patch::plan::load_raw(t.path(), None).unwrap();
    (t, raw)
}

/// A migrated profile with one fix from before (the migrated disable of GCore's patch).
fn migrated(raw: &RawLoad) -> ModProfile {
    let mut p = builtin_vanilla_profile(None);
    p.id = "p".into();
    p.enabled_mods = vec!["gcore".into(), "other".into()];
    p.fixes_version = 0;
    p.disabled_patches = vec!["gcore:main_lua:16".into()];
    migrate(&p, raw, None).unwrap()
}

fn game() -> Vec<String> {
    vec![
        "main.lua".to_string(),
        "conf.lua".to_string(),
        "lib/main.lua".to_string(),
    ]
}

fn hashes(v: &[(&str, &str)]) -> HashMap<String, String> {
    v.iter()
        .map(|(k, h)| (k.to_string(), h.to_string()))
        .collect()
}

fn by_id<'a>(p: &'a ModProfile, id: &str) -> &'a ProfileFix {
    fixes(p).find(|f| f.id == id).unwrap()
}

#[test]
fn a_changed_or_missing_file_is_drift_and_accept_stamps_again() {
    let (_t, raw) = mods();
    let mut p = migrated(&raw);
    let id = fixes(&p).next().unwrap().id.clone();
    assert!(accept(&mut p, &raw, &id));
    assert!(by_id(&p, &id).fresh);
    let files = game();
    let then = hashes(&[("main.lua", "m1"), ("lib/main.lua", "l1")]);
    stamp_fresh(
        &mut p,
        Some(&raw),
        Some((&files, &|f: &str| then.get(f).cloned())),
    );
    assert_eq!(by_id(&p, &id).vanilla_hashes.len(), 2);
    assert!(game_drift(by_id(&p, &id), &|f| then.get(f).cloned()).is_empty());

    // The game changed main.lua and dropped lib/main.lua.
    let now = hashes(&[("main.lua", "m2")]);
    let drift = game_drift(by_id(&p, &id), &|f| now.get(f).cloned());
    assert_eq!(
        drift,
        [
            GameFileDrift {
                file: "lib/main.lua".into(),
                before: "l1".into(),
                after: None,
            },
            GameFileDrift {
                file: "main.lua".into(),
                before: "m1".into(),
                after: Some("m2".into()),
            },
        ]
    );

    // Accepting it stamps it against the game as it is now.
    assert!(accept(&mut p, &raw, &id));
    let files = vec!["main.lua".to_string()];
    stamp_fresh(
        &mut p,
        Some(&raw),
        Some((&files, &|f: &str| now.get(f).cloned())),
    );
    assert!(game_drift(by_id(&p, &id), &|f| now.get(f).cloned()).is_empty());
}
