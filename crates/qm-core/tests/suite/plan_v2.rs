//! Plan v2 parsing: strict scalars, lenient entries, hard errors and the
//! atomic write.

use std::fs;
use std::path::{Path, PathBuf};

use qm_core::handshake::{LoadOrderPlan, PlanError, StackMode};
use qm_core::patch::table::PatchTable;
use qm_core::patch::Patch;
use serde_json::{json, Value};
use tempfile::TempDir;

fn user_plan_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("plans")
        .join("user-load-order.json")
}

fn glue(id: &str, target: &str) -> Value {
    json!({
        "id": id,
        "name": format!("Glue {id}"),
        "replaces_patch_id": null,
        "priority": 90,
        "patch": {"pattern": {
            "pattern": "local x = 1",
            "position": "after",
            "target": target,
            "payload": format!("-- {id}"),
            "id": id,
            "name": null,
            "priority": null
        }}
    })
}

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
fn one_bad_glue_is_skipped_and_the_rest_kept() {
    let mut bad = glue("bad", "main.lua");
    bad["patch"] = json!({"pattern": 5});
    let plan = with(
        base_plan(),
        "glue_patches",
        json!([bad, glue("good", "main.lua")]),
    );
    let read = LoadOrderPlan::parse(&plan.to_string());
    assert!(read.error.is_none());
    let p = read.plan.as_ref().unwrap();
    let ids: Vec<_> = p.glues().map(|g| g.id.as_str()).collect();
    assert_eq!(ids, ["good"]);
    assert_eq!(read.warnings.len(), 1, "{:?}", read.warnings);
    assert!(
        read.warnings[0].contains("glue_patches[0]"),
        "{}",
        read.warnings[0]
    );

    let temp = mods_with_plan(&plan);
    let table = PatchTable::load(temp.path()).unwrap();
    assert!(table.plan_report.plan_error.is_none());
    assert_eq!(table.plan_report.plan_warnings.len(), 1);
    let glue = patch(&table, "good").expect("the good glue applies");
    assert_eq!(glue.0.mod_id(), Some("qm_glue"));
    assert!(patch(&table, "bad").is_none());
    assert!(patch(&table, "one").is_some() && patch(&table, "two").is_some());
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

#[test]
fn a_bad_patch_priorities_entry_is_skipped() {
    let plan = with(
        base_plan(),
        "patch_priorities",
        json!({"one": "high", "two": 5}),
    );
    let read = LoadOrderPlan::parse(&plan.to_string());
    let p = read.plan.as_ref().unwrap();
    assert_eq!(p.patch_priority(&["one"]), None);
    assert_eq!(p.patch_priority(&["two"]), Some(5));
    assert_eq!(read.warnings.len(), 1);
    assert!(
        read.warnings[0].contains("patch_priorities[\"one\"]"),
        "{}",
        read.warnings[0]
    );

    let temp = mods_with_plan(&plan);
    let table = PatchTable::load(temp.path()).unwrap();
    assert_eq!(patch(&table, "one").unwrap().1, 50);
    assert_eq!(patch(&table, "two").unwrap().1, 5);
}

#[test]
fn a_bad_entry_falls_through_to_the_next_key() {
    // mod_priorities by id is invalid, so the folder name entry is used.
    let plan = with(
        base_plan(),
        "mod_priorities",
        json!({"alpha": [1], "Alpha": 12}),
    );
    let p = LoadOrderPlan::parse(&plan.to_string()).plan.unwrap();
    assert_eq!(p.mod_priority(&["alpha", "Alpha"]), Some(12));
}

#[test]
fn truncated_json_is_malformed_with_line_and_column() {
    let text = fs::read_to_string(user_plan_path()).unwrap();
    let cut = &text[..text.len() / 2];
    let read = LoadOrderPlan::parse(cut);
    assert!(read.plan.is_none());
    match read.error {
        Some(PlanError::Malformed { line, column, .. }) => {
            assert!(line > 1, "line {line}");
            assert!(column > 0, "column {column}");
        }
        other => panic!("expected Malformed, got {other:?}"),
    }
}

#[test]
fn strict_scalars_and_shapes_are_hard_errors() {
    let mut no_mods = base_plan();
    no_mods.as_object_mut().unwrap().remove("enabled_mods");
    let bad_list = with(base_plan(), "glue_patches", json!({"not": "a list"}));
    let bad_map = with(base_plan(), "mod_priorities", json!([1, 2]));
    let bad_id = with(base_plan(), "profile_id", json!(3));
    for plan in [no_mods, bad_list, bad_map, bad_id] {
        let read = LoadOrderPlan::parse(&plan.to_string());
        assert!(
            matches!(read.error, Some(PlanError::Invalid(_))),
            "{plan}: {:?}",
            read.error
        );
        assert!(read.plan.is_none());
    }
}

#[test]
fn a_hard_plan_error_loads_no_mods() {
    let temp = mods_with_plan(&json!({"profile_id": "p"}));
    let table = PatchTable::load(temp.path()).unwrap();
    let e = table.plan_report.plan_error.as_deref().expect("plan error");
    assert!(e.contains("load-order.json"), "{e}");
    assert!(table.patches.is_empty());
    assert!(table.targets.is_empty());
    assert!(PatchTable::load_strict(temp.path()).is_err());
    assert!(PatchTable::load_strict_prepared(temp.path()).is_err());
}

/// The hot reload's load: the table `load_strict` gives, with its `Prepared` kept.
#[test]
fn load_strict_prepared_keeps_the_prepared_order() {
    let temp = mods_with_plan(&base_plan());
    let (table, prep) = PatchTable::load_strict_prepared(temp.path()).unwrap();
    assert_eq!(table.patches.len(), 2);
    assert_eq!(prep.order(), &table.ordered());
}

#[test]
fn the_users_plan_parses_identically() {
    let text = fs::read_to_string(user_plan_path()).unwrap();
    let original: Value = serde_json::from_str(&text).unwrap();
    let read = LoadOrderPlan::parse(&text);
    assert!(read.error.is_none(), "{:?}", read.error);
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    let plan = read.plan.unwrap();
    assert_eq!(plan.schema_version, 1);
    assert_eq!(plan.stack_mode(), StackMode::Legacy);
    assert!(plan.is_disabled(&["gcore:main_lua:16"]));
    assert_eq!(plan.mod_priority(&["tactical_overhaul"]), Some(40));
    let again = serde_json::to_value(&plan).unwrap();
    for (k, v) in original.as_object().unwrap() {
        assert_eq!(&again[k], v, "field {k}");
    }
}

#[test]
fn invalid_entries_round_trip_raw() {
    let bad_glue = json!({"id": "x", "patch": {"future": {"a": 1}}});
    let bad_rule = json!({"patch": ["not", "a", "string"]});
    let mut plan = with(
        base_plan(),
        "glue_patches",
        json!([bad_glue.clone(), glue("good", "main.lua")]),
    );
    plan["patch_order"] = json!([bad_rule.clone()]);
    plan["disabled_patches"] = json!(["ok", {"future": true}]);
    plan["anchor_fixes"] = json!([{"fix_id": "fx", "kind": "from the future"}]);
    plan["stacking"] = json!("sideways");
    let read = LoadOrderPlan::parse(&plan.to_string());
    let p = read.plan.unwrap();
    assert_eq!(p.stack_mode(), StackMode::Legacy);
    assert_eq!(read.warnings.len(), 5, "{:?}", read.warnings);
    let out = serde_json::to_value(&p).unwrap();
    assert_eq!(out["glue_patches"][0], bad_glue);
    assert_eq!(out["patch_order"][0], bad_rule);
    assert_eq!(out["disabled_patches"], json!(["ok", {"future": true}]));
    assert_eq!(out["anchor_fixes"], plan["anchor_fixes"]);
    assert_eq!(out["stacking"], json!("sideways"));
}

#[test]
fn a_newer_schema_warns_and_applies_known_fields() {
    let mut plan = with(base_plan(), "schema_version", json!(5));
    plan["disabled_patches"] = json!(["two"]);
    plan["something_new"] = json!({"a": 1});
    let read = LoadOrderPlan::parse(&plan.to_string());
    assert_eq!(read.warnings.len(), 1);
    assert!(
        read.warnings[0].contains("newer QuarterMaster"),
        "{}",
        read.warnings[0]
    );
    assert!(read.plan.unwrap().is_disabled(&["two"]));
}

#[test]
fn atomic_write_replaces_the_plan_and_leaves_no_temp_file() {
    let temp = TempDir::new().unwrap();
    let mut plan: LoadOrderPlan = serde_json::from_value(base_plan()).unwrap();
    plan.save_to_mod_dir_atomic(temp.path()).unwrap();
    plan.profile_id = "second".into();
    plan.disabled_patches = vec!["two".to_string().into()];
    plan.save_to_mod_dir_atomic(temp.path()).unwrap();
    let qm = temp.path().join("qm");
    assert!(!qm.join("load-order.json.tmp").exists());
    let read = LoadOrderPlan::read(temp.path());
    let back = read.plan.unwrap();
    assert_eq!(back.profile_id, "second");
    assert!(back.is_disabled(&["two"]));
    let names: Vec<_> = fs::read_dir(&qm)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, ["load-order.json"]);
}
