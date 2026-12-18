//! mod.json inside zip mods: the zip's id, relations, requirer
//! skipping and the stem names old plan entries still use.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use qm_core::handshake::LoadOrderPlan;
use qm_core::patch::order::matching_patches;
use qm_core::patch::plan::{apply_plan, load_raw, ModMeta, RawLoad};
use tempfile::TempDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn make_zip(mods: &Path, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let path = mods.join(name);
    let mut zip = ZipWriter::new(fs::File::create(&path).unwrap());
    for (name, content) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    path
}

fn mods_dir() -> TempDir {
    let temp = TempDir::new().unwrap();
    fs::create_dir_all(temp.path().join("qm")).unwrap();
    temp
}

fn write_dir_mod(mods: &Path, folder: &str, mod_json: Option<&str>, qm_toml: &str) {
    let m = mods.join(folder);
    fs::create_dir_all(&m).unwrap();
    fs::write(m.join("qm.toml"), qm_toml).unwrap();
    if let Some(j) = mod_json {
        fs::write(m.join("mod.json"), j).unwrap();
    }
}

/// One pattern patch on main.lua with no id, so it gets the loader's fallback id.
const PATCH: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "local x = 1"
position = "after"
payload = "-- zip"
"#;

const MALFORMED_TOML: &str = "[manifest]\nversion = \"1.0.0\"\n[[patches]]\n[patches.pattern\n";

const MOD_A: &str = r#"{"id": "mod_a", "name": "Mod A", "version": "1.2.0",
    "relationships": {"requires": {"Core": ">=1.0.0"}, "provides": ["a-api"],
    "load_after": ["other"]}}"#;

fn meta<'a>(raw: &'a RawLoad, id: &str) -> &'a ModMeta {
    raw.mods
        .iter()
        .find(|m| m.id == id)
        .unwrap_or_else(|| panic!("no mod {id} in {:?}", raw.mods))
}

fn set(v: &[&str]) -> std::collections::BTreeSet<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_nested_zip_reads_its_mod_json() {
    let temp = mods_dir();
    let mods = temp.path();
    write_dir_mod(mods, "Core", None, &PATCH.replace("-- zip", "-- core"));
    make_zip(
        mods,
        "PackA.zip",
        &[("ModA/mod.json", MOD_A), ("ModA/qm.toml", PATCH)],
    );

    let raw = load_raw(mods, None).unwrap();
    assert!(raw.load_errors.is_empty(), "{:?}", raw.load_errors);
    assert!(raw.warnings.is_empty(), "{:?}", raw.warnings);
    let m = meta(&raw, "mod_a");
    assert!(m.manifest_ok);
    assert_eq!(m.folder, "PackA");
    assert_eq!(m.name.as_deref(), Some("Mod A"));
    assert_eq!(m.version.as_deref(), Some("1.2.0"));
    assert_eq!(m.requires, set(&["core"]));
    assert_eq!(m.load_after, set(&["core", "other"]));
    // The stem stays a name other mods require it by.
    assert_eq!(m.provides, set(&["a-api", "packa"]));
    assert!(m.base.ends_with("PackA.zip"));

    // The patch takes the mod.json id.
    let ix = raw.mods.iter().position(|x| x.id == "mod_a").unwrap();
    let p = raw
        .patches
        .iter()
        .find(|p| p.mod_ix as usize == ix)
        .unwrap();
    assert_eq!(p.patch.mod_id(), Some("mod_a"));
    assert_eq!(p.patch.id(), Some("mod_a:main_lua:1"));
}

/// A zip's config is found as a folder's is: a `[config]` in qm.toml with only keybinds, or a
/// config.lua.
#[test]
fn a_zip_reads_its_config_as_a_folder_does() {
    let json = r#"{"id": "example_mod", "name": "Example Mod", "version": "1.0.0"}"#;
    let keybinds = format!(
        "{PATCH}\n[config]\nname = \"Example Mod\"\n[[config.keybinds]]\nid = \"example_mod_ping\"\nname = \"Ping\"\ndefault = \"t\"\n"
    );
    let lua = r#"return { name = "Example Mod", options = { { id = "on", label = "On", type = "checkbox", default = true } } }"#;
    for (extra, keybinds_n, options_n) in [
        (("qm.toml", keybinds.as_str()), 1, 0),
        (("config.lua", lua), 0, 1),
    ] {
        let temp = mods_dir();
        let mut files = vec![("mod.json", json), extra];
        if extra.0 != "qm.toml" {
            files.push(("qm.toml", PATCH));
        }
        make_zip(temp.path(), "ExampleMod.zip", &files);
        let raw = load_raw(temp.path(), None).unwrap();
        assert_eq!(raw.configs.len(), 1, "{}", extra.0);
        assert_eq!(
            raw.configs[0].config.keybinds.len(),
            keybinds_n,
            "{}",
            extra.0
        );
        assert_eq!(
            raw.configs[0].config.options.len(),
            options_n,
            "{}",
            extra.0
        );
    }
}

#[test]
fn a_zip_with_mod_json_at_its_root() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "PackA.zip",
        &[("mod.json", MOD_A), ("ModA/qm.toml", PATCH)],
    );

    let raw = load_raw(mods, None).unwrap();
    let m = meta(&raw, "mod_a");
    assert!(m.manifest_ok);
    assert_eq!(m.requires, set(&["core"]));
    assert!(m.provides.contains("a-api"));

    // A mod.json next to qm.toml wins over the one at the root.
    let temp = mods_dir();
    let mods = temp.path();
    let inner = r#"{"id": "inner", "name": "Inner", "version": "1.0.0"}"#;
    make_zip(
        mods,
        "PackA.zip",
        &[
            ("mod.json", MOD_A),
            ("ModA/qm.toml", PATCH),
            ("ModA/mod.json", inner),
        ],
    );
    let raw = load_raw(mods, None).unwrap();
    assert_eq!(raw.mods.len(), 1);
    assert_eq!(raw.mods[0].id, "inner");
}

#[test]
fn a_zip_without_mod_json_keeps_its_stem_id() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(mods, "PackA.zip", &[("qm.toml", PATCH)]);

    let raw = load_raw(mods, None).unwrap();
    assert!(raw.warnings.is_empty(), "{:?}", raw.warnings);
    let m = meta(&raw, "packa");
    assert!(!m.manifest_ok);
    assert!(m.provides.is_empty());
    let p = &raw.patches[0].patch;
    assert_eq!(p.id(), Some("packa:main_lua:1"));
    assert!(p.extra().legacy_ids.is_empty());
    assert_eq!(p.extra().legacy_mod, None);
}

#[test]
fn a_zip_requiring_a_failed_mod_is_skipped() {
    let temp = mods_dir();
    let mods = temp.path();
    write_dir_mod(
        mods,
        "Core",
        Some(r#"{"id": "core", "name": "Core", "version": "1.0.0"}"#),
        MALFORMED_TOML,
    );
    make_zip(
        mods,
        "PackA.zip",
        &[("ModA/mod.json", MOD_A), ("ModA/qm.toml", PATCH)],
    );
    // A folder mod that requires the zip by its old stem id goes with it.
    write_dir_mod(
        mods,
        "NeedsStem",
        Some(
            r#"{"id": "needs_stem", "name": "N", "version": "1.0.0", "relationships": {"requires": {"PackA": "*"}}}"#,
        ),
        &PATCH.replace("-- zip", "-- needs"),
    );

    let raw = load_raw(mods, None).unwrap();
    assert!(raw.mods.is_empty(), "{:?}", raw.mods);
    assert!(raw.patches.is_empty());
    assert_eq!(raw.load_errors.len(), 1, "{:?}", raw.load_errors);
    let e = &raw.load_errors[0];
    assert_eq!(e.mod_id, "core");
    let mut dependents = e.skipped_dependents.clone();
    dependents.sort();
    assert_eq!(dependents, ["mod_a", "needs_stem"]);
}

#[test]
fn a_failed_zip_fails_under_its_mod_json_id() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "PackA.zip",
        &[("ModA/mod.json", MOD_A), ("ModA/qm.toml", MALFORMED_TOML)],
    );
    write_dir_mod(
        mods,
        "NeedsApi",
        Some(
            r#"{"id": "needs_api", "name": "N", "version": "1.0.0", "relationships": {"requires": {"a-api": "*"}}}"#,
        ),
        PATCH,
    );

    let raw = load_raw(mods, None).unwrap();
    assert!(raw.mods.is_empty(), "{:?}", raw.mods);
    assert_eq!(raw.load_errors.len(), 1, "{:?}", raw.load_errors);
    let e = &raw.load_errors[0];
    assert_eq!(e.mod_id, "mod_a");
    assert_eq!(e.folder, "PackA");
    assert_eq!(e.skipped_dependents, ["needs_api"]);
}

#[test]
fn a_broken_mod_json_in_a_zip_warns() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "PackA.zip",
        &[("ModA/mod.json", "{ not json"), ("ModA/qm.toml", PATCH)],
    );

    let raw = load_raw(mods, None).unwrap();
    assert!(raw.load_errors.is_empty(), "{:?}", raw.load_errors);
    assert_eq!(raw.warnings.len(), 1, "{:?}", raw.warnings);
    let w = &raw.warnings[0];
    assert!(
        w.starts_with("PackA.zip: mod.json unreadable, using the zip name as id"),
        "{w}"
    );
    assert!(w.contains("Invalid mod.json"), "{w}");
    // It loads under its stem id, as before.
    let m = meta(&raw, "packa");
    assert!(!m.manifest_ok);
    assert_eq!(raw.patches[0].patch.id(), Some("packa:main_lua:1"));

    // So does a mod.json missing a required field.
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "PackB.zip",
        &[("mod.json", r#"{"id": "b"}"#), ("qm.toml", PATCH)],
    );
    let raw = load_raw(mods, None).unwrap();
    assert_eq!(raw.warnings.len(), 1, "{:?}", raw.warnings);
    assert!(raw.warnings[0].starts_with("PackB.zip: mod.json unreadable"));
    assert!(!meta(&raw, "packb").manifest_ok);
}

#[test]
fn old_stem_names_still_match() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "PackA.zip",
        &[("ModA/mod.json", MOD_A), ("ModA/qm.toml", PATCH)],
    );
    let raw = load_raw(mods, None).unwrap();
    let p = &raw.patches[0].patch;
    assert_eq!(p.id(), Some("mod_a:main_lua:1"));
    assert_eq!(
        p.extra().legacy_ids,
        ["packa:main_lua:1", "packa:packa:main_lua:1"]
    );
    assert_eq!(p.extra().legacy_mod.as_deref(), Some("packa"));

    // A profile written while the zip's id was its stem: enabled, disabled and priority.
    let plan = LoadOrderPlan::parse(
        r#"{"profile_id": "p", "generated_at": "now", "enabled_mods": ["packa"],
            "disabled_patches": ["packa:main_lua:1"],
            "patch_priorities": {"packa:main_lua:1": 77}}"#,
    );
    let applied = apply_plan(&raw, &plan);
    assert_eq!(applied.patches.len(), 1);
    let (patch, prio, _) = &applied.patches[0];
    assert!(patch.is_disabled());
    assert_eq!(*prio, 77);

    // Rule names: the stem id, the stem mod wildcard, and the new names.
    for name in [
        "packa:main_lua:1",
        "packa:*",
        "mod_a:*",
        "mod_a:main_lua:1",
        "PackA:*",
    ] {
        assert_eq!(matching_patches(name, &applied.patches), [0], "{name}");
    }
    assert!(matching_patches("other:*", &applied.patches).is_empty());

    // A mod priority saved under the stem id still sets the base priority.
    let plan = LoadOrderPlan::parse(
        r#"{"profile_id": "p", "generated_at": "now", "enabled_mods": ["packa"],
            "mod_priorities": {"packa": 7}}"#,
    );
    let raw = load_raw(mods, plan.plan.as_ref()).unwrap();
    assert_eq!(raw.patches[0].base_priority, 7);
    let applied = apply_plan(&raw, &plan);
    assert_eq!(applied.patches[0].1, 7);
}

#[test]
fn an_asset_only_zip_reads_its_mod_json_under_the_asset_root() {
    let temp = mods_dir();
    let mods = temp.path();
    make_zip(
        mods,
        "Sounds.zip",
        &[
            (
                "SoundMod/mod.json",
                r#"{"id": "sound_mod", "name": "S", "version": "1.0.0"}"#,
            ),
            ("SoundMod/assets/sounds/m60_1.wav", "RIFF"),
        ],
    );

    let raw = load_raw(mods, None).unwrap();
    let m = meta(&raw, "sound_mod");
    assert!(m.manifest_ok);
    let p = &raw.patches[0].patch;
    assert_eq!(p.id(), Some("sound_mod_auto_assets"));
    // The old asset patch id still matches.
    assert_eq!(
        p.extra().legacy_ids.first().map(String::as_str),
        Some("sounds_auto_assets")
    );
    // Assets still extract under the zip's stem.
    assert!(mods
        .join("qm/zip_assets/Sounds/assets/sounds/m60_1.wav")
        .is_file());
}
