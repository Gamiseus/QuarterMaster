//! Adjusted copies that run as their base mod (D58), exact copies and copies of copies (D59).

use super::*;
use crate::handshake::RunAs;
use crate::patch::table::PatchTable;
use std::fs;
use tempfile::TempDir;

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap_or(dir)).unwrap();
    fs::write(p, text).unwrap();
}

/// Mod folder `id` with a mod.json that requires `requires` and the qm.toml `toml`.
fn add_mod(dir: &Path, id: &str, requires: &[&str], toml: &str) {
    let req: serde_json::Map<String, serde_json::Value> = requires
        .iter()
        .map(|r| (r.to_string(), serde_json::json!(">=1.0.0")))
        .collect();
    let manifest = serde_json::json!({
        "schema_version": 1, "id": id, "name": id, "version": "1.0.0",
        "entry_patch": "qm.toml",
        "relationships": {"requires": req, "load_after": requires},
    });
    write(dir, &format!("{id}/mod.json"), &manifest.to_string());
    write(dir, &format!("{id}/qm.toml"), toml);
}

/// One pattern patch of main.lua, as qm.toml text.
fn pattern(id: &str, anchor: &str, position: &str, payload: &str, extra: &str) -> String {
    format!(
        "[[patches]]\n[patches.pattern]\nid = \"{id}\"\ntarget = \"main.lua\"\npattern = \"{anchor}\"\nposition = \"{position}\"\npayload = \"{payload}\"\n{extra}"
    )
}

fn toml(patches: &[String]) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\npriority = 50\n\n{}",
        patches.join("\n")
    )
}

/// An adjusted copy of `base` (core's), anchored after `x`.
fn copy(id: &str, base: &str, run_as: Option<RunAs>, exact: bool) -> GluePatchEntry {
    GluePatchEntry {
        id: id.to_string(),
        name: format!("Adjusted copy of {base}"),
        replaces_patch_id: Some(base.to_string()),
        priority: 50,
        patch: serde_json::from_value(serde_json::json!({"pattern": {"target": "main.lua",
            "pattern": "x", "position": "after", "payload": "-- copy"}}))
        .unwrap(),
        base_mod_id: Some("core".to_string()),
        run_as,
        exact,
    }
}

fn plan_with(enabled: &[&str], glues: Vec<GluePatchEntry>, extra: serde_json::Value) -> PlanLoad {
    let mut v = serde_json::json!({
        "profile_id": "p", "generated_at": "now", "enabled_mods": enabled,
        "glue_patches": glues,
        "fix_of": {"glue:glue:a": "fx_a", "glue:glue:b": "fx_b"},
    });
    if let (Some(o), Some(e)) = (v.as_object_mut(), extra.as_object()) {
        o.extend(e.clone());
    }
    let plan = LoadOrderPlan::parse(&v.to_string());
    assert!(plan.error.is_none() && plan.warnings.is_empty(), "{plan:?}");
    plan
}

fn table(dir: &Path, plan: &PlanLoad) -> PatchTable {
    let raw = load_raw(dir, plan.plan.as_ref()).unwrap();
    PatchTable::from_applied(apply_plan(&raw, plan), dir.to_path_buf())
}

fn ids(t: &PatchTable) -> Vec<(String, String)> {
    t.patches
        .iter()
        .map(|(p, _, _)| {
            let s = |x: Option<&str>| x.unwrap_or_default().to_string();
            (s(p.id()), s(p.mod_id()))
        })
        .collect()
}

/// Core: a patch that fails with `skip_mod` and the base `core:a`; other: a patch after `x`.
fn world(core_extra: &[String]) -> TempDir {
    let temp = TempDir::new().unwrap();
    let mut core = core_extra.to_vec();
    core.push(pattern("core:a", "gone", "after", "-- a", ""));
    add_mod(temp.path(), "core", &[], &toml(&core));
    let other = pattern("other:b", "x", "after", "-- other", "");
    add_mod(temp.path(), "other", &["core"], &toml(&[other]));
    temp
}

#[test]
fn a_base_copy_takes_its_base_s_place_as_its_mod() {
    let temp = world(&[]);
    let plan = plan_with(
        &["core", "other"],
        vec![copy("glue:a", "core:a", Some(RunAs::Base), false)],
        serde_json::json!({}),
    );
    let t = table(temp.path(), &plan);
    assert_eq!(
        ids(&t),
        [
            ("glue:a".into(), "core".into()),
            ("other:b".into(), "other".into())
        ]
    );
    let (p, _, path) = &t.patches[0];
    assert!(p.extra().adjusted_copy);
    assert_eq!(p.extra().replaces.as_deref(), Some("core:a"));
    assert_eq!(p.extra().fix_ids, ["fx_a"]);
    assert!(p.extra().exact_lines.is_none());
    assert!(
        path.starts_with(temp.path().join("core")) || path.starts_with("core"),
        "{path:?}"
    );

    // The record keeps the copy's id and fix next to the base mod (D58).
    let (text, _, recs) = t.apply_patches_offline("main.lua", "x\n").unwrap();
    assert_eq!(recs[0].patch_id, "glue:a");
    assert_eq!(recs[0].mod_id, "core");
    assert_eq!(recs[0].fix_ids, ["fx_a"]);
    // Legacy: the later patch goes on top, right below the line.
    assert_eq!(text, "x\n-- other\n-- copy\n");
    assert!(t.is_adjusted_copy("core", "glue:a"));
    assert!(!t.is_adjusted_copy("other", "other:b"));
}
