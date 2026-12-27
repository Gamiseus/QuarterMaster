//! Helpers for the integration tests.
//!
//! A case is `tests/fixtures/patching/cases/<case>/Mods/`, patching the files in
//! `tests/fixtures/patching/vanilla/`.

use qm_core::patch::table::PatchTable;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patching")
}

/// Loads a case as the DLL does. Panics when a mod fails to load.
pub fn load_case(case: &str) -> PatchTable {
    let mods = fixtures().join("cases").join(case).join("Mods");
    let table = PatchTable::load(&mods).unwrap_or_else(|e| panic!("{case}: load failed: {e:#}"));
    // The load is lenient: a mod that fails is skipped.
    assert!(
        table.load_errors.is_empty(),
        "{case}: mods failed to load: {:#?}",
        table.load_errors
    );
    table
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

pub fn vanilla_files() -> BTreeMap<String, String> {
    let main = std::fs::read_to_string(fixtures().join("vanilla/main.lua")).expect("read main.lua");
    BTreeMap::from([("main.lua".to_string(), main)])
}

pub const DIRECTIVES: &str = "require \"includes/directives\"";
