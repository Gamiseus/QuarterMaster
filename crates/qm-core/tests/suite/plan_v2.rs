//! Plan v2 parsing: strict scalars, lenient entries, hard errors and the
//! atomic write.

use std::fs;
use std::path::PathBuf;

use qm_core::handshake::{LoadOrderPlan, StackMode};
use qm_core::patch::table::PatchTable;
use qm_core::patch::Patch;
use serde_json::{json, Value};
use tempfile::TempDir;

fn base_plan() -> Value {
    json!({
        "profile_id": "p",
        "generated_at": "2026-11-08T00:00:00Z",
        "enabled_mods": ["alpha"]
    })
}

fn with(mut plan: Value, key: &str, v: Value) -> Value {
    plan[key] = v;
    plan
}

/// A Mods folder with one mod `alpha` (two pattern patches on main.lua) and a plan.
fn mods_with_plan(plan: &Value) -> TempDir {
    let temp = TempDir::new().unwrap();
    let mods = temp.path();
    fs::create_dir_all(mods.join("qm")).unwrap();
    fs::write(
        mods.join("qm").join("load-order.json"),
        serde_json::to_string_pretty(plan).unwrap(),
    )
    .unwrap();
    let alpha = mods.join("alpha");
    fs::create_dir_all(&alpha).unwrap();
    fs::write(
        alpha.join("qm.toml"),
        r#"[manifest]
version = "1.0.0"
priority = 50

[[patches]]
[patches.pattern]
id = "one"
target = "main.lua"
pattern = "local x = 1"
position = "after"
payload = "-- one"

[[patches]]
[patches.pattern]
id = "two"
target = "main.lua"
pattern = "local x = 1"
position = "after"
payload = "-- two"
"#,
    )
    .unwrap();
    temp
}

fn patch<'a>(table: &'a PatchTable, id: &str) -> Option<&'a (Patch, i32, PathBuf)> {
    table.patches.iter().find(|(p, _, _)| p.id() == Some(id))
}

#[test]
fn bad_refs_and_fix_of_values_are_skipped_and_the_rest_applies() {
    let mut plan = with(base_plan(), "disabled_patches", json!(["alpha:main_lua:2"]));
    plan["refs"] = json!({
        // A future fingerprint shape this version cannot read.
        "alpha:main_lua:2": {"id": "alpha:main_lua:2", "mod_id": "alpha",
            "fp": {"v": 2, "digest": {"algo": "blake3", "hex": "00"}}},
        "one": {"id": "one", "mod_id": "alpha"}
    });
    plan["fix_of"] = json!({"disable:alpha:main_lua:2": 7, "disable:one": "fx_1"});
    plan["stacking"] = json!("dependencies");
    let read = LoadOrderPlan::parse(&plan.to_string());
    assert!(read.error.is_none());
    let p = read.plan.as_ref().unwrap();
    assert!(p.refs["alpha:main_lua:2"].ok().is_none());
    assert_eq!(p.refs["one"].ok().map(|r| r.mod_id.as_str()), Some("alpha"));
    assert!(p.fix_of["disable:alpha:main_lua:2"].ok().is_none());
    assert_eq!(
        p.fix_of["disable:one"].ok().map(String::as_str),
        Some("fx_1")
    );
    assert_eq!(p.stack_mode(), StackMode::Dependencies);
    assert_eq!(read.warnings.len(), 2, "{:?}", read.warnings);
    assert!(read.warnings.iter().any(|w| w.contains("refs[")));
    assert!(read.warnings.iter().any(|w| w.contains("fix_of[")));

    // Patch ids: "one" and "two" are explicit, so the fallback id names nothing; disable "two".
    let plan = with(plan, "disabled_patches", json!(["two"]));
    let temp = mods_with_plan(&plan);
    let table = PatchTable::load(temp.path()).unwrap();
    assert!(table.plan_report.plan_error.is_none());
    assert_eq!(table.plan_report.plan_warnings.len(), 2);
    assert!(patch(&table, "two").unwrap().0.is_disabled());
    assert!(!patch(&table, "one").unwrap().0.is_disabled());
}
