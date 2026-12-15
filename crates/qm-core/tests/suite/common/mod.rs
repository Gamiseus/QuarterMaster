//! Loading a fixture case, shared by the golden, stacking and linemap tests.
//!
//! A case is `tests/fixtures/patching/cases/<case>/` with a `Mods/` folder (and an optional
//! `Mods/qm/load-order.json`). It may also carry `plan.json` next to `Mods/`: its top-level
//! keys replace those of load-order.json (with no load-order.json it is the whole plan). A
//! case uses it to set `"stacking": "dependencies"` or `"load_order"`; such a case's name
//! ends in `_deps` or `_load_order` (checked in `stacking.rs`).

// Each test crate uses a part of this module.
#![allow(dead_code)]

use qm_core::handshake::LaunchConfig;
use qm_core::handshake::LoadOrderPlan;
use qm_core::patch::plan;
use qm_core::patch::table::PatchTable;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/patching")
}

pub fn case_dir(case: &str) -> PathBuf {
    fixtures().join("cases").join(case)
}

fn read_json_object(path: &Path) -> Option<serde_json::Map<String, serde_json::Value>> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(e) => panic!("read {}: {e}", path.display()),
    };
    match serde_json::from_str(&text) {
        Ok(serde_json::Value::Object(map)) => Some(map),
        Ok(_) => panic!("{} is not a JSON object", path.display()),
        Err(e) => panic!("{} does not parse: {e}", path.display()),
    }
}

/// The case's load-order.json with its `plan.json` laid over it, or None when the case has
/// no `plan.json` (the plan on disk is used as it is).
pub fn merged_plan(case_dir: &Path) -> Option<String> {
    let extra = read_json_object(&case_dir.join("plan.json"))?;
    let mut plan = read_json_object(&case_dir.join("Mods/qm/load-order.json")).unwrap_or_default();
    plan.extend(extra);
    Some(serde_json::Value::Object(plan).to_string())
}

/// Loads the case in `case_dir` as the DLL does (`PatchTable::load`), with its `plan.json`
/// merged into the plan. Panics when a mod fails to load or the plan cannot be used, so a
/// broken fixture fails here instead of changing a golden.
pub fn load_case_dir(case_dir: &Path) -> PatchTable {
    let mods = case_dir.join("Mods");
    let name = case_dir.display();
    let table = match merged_plan(case_dir) {
        None => PatchTable::load(&mods).unwrap_or_else(|e| panic!("{name}: load failed: {e:#}")),
        Some(text) => {
            // `PatchTable::load` with the merged text in place of the file.
            let dir = dunce::canonicalize(&mods).expect("resolve the Mods folder");
            let read = LoadOrderPlan::parse(&text);
            assert!(
                read.error.is_none(),
                "{name}: merged plan: {:?}",
                read.error
            );
            let raw = plan::load_raw(&dir, read.plan.as_ref())
                .unwrap_or_else(|e| panic!("{name}: load failed: {e:#}"));
            PatchTable::from_applied(plan::apply_plan(&raw, &read), dir)
        }
    };
    assert!(
        table.plan_report.plan_error.is_none(),
        "{name}: the plan cannot be used: {:?}",
        table.plan_report.plan_error
    );
    // The load is lenient: a mod that fails is skipped, so say so instead of a changed golden.
    assert!(
        table.load_errors.is_empty(),
        "{name}: mods failed to load: {:#?}",
        table.load_errors
    );
    table
}

pub fn load_case(case: &str) -> PatchTable {
    load_case_dir(&case_dir(case))
}

pub fn copy_tree(from: &Path, to: &Path) {
    for entry in walkdir::WalkDir::new(from)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let rel = entry.path().strip_prefix(from).unwrap();
        let dest = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&dest).unwrap();
        } else {
            std::fs::copy(entry.path(), &dest).unwrap();
        }
    }
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

/// The launch configs the DLL parity runs with: none, and a save identity override.
pub fn launch_configs() -> [LaunchConfig; 2] {
    [
        LaunchConfig::default(),
        LaunchConfig {
            save_identity_override: Some("mnb_golden".to_string()),
            ..Default::default()
        },
    ]
}

pub fn case_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures().join("cases"))
        .expect("read cases dir")
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

pub fn vanilla_files(case: &str) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    read_tree(&fixtures().join("vanilla"), &mut files);
    read_tree(
        &fixtures().join("cases").join(case).join("vanilla"),
        &mut files,
    );
    files
}

pub fn read_tree(dir: &Path, out: &mut BTreeMap<String, String>) {
    if !dir.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(dir).expect("under dir");
        let rel = rel.to_string_lossy().replace('\\', "/");
        out.insert(
            rel,
            std::fs::read_to_string(entry.path()).expect("read file"),
        );
    }
}

pub const DIRECTIVES: &str = "require \"includes/directives\"";
