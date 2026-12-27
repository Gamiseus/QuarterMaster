//! mod.json inside zip mods: the zip's id, relations, requirer
//! skipping and the stem names old plan entries still use.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use qm_core::patch::plan::load_raw;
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
