//! Compatibility mod overrides: the requires gate,
//! precedence, compat order strength, compat rungs, binding and drift, and what
//! an older loader does with the key. Every run is checked against the other entry points and
//! the DLL's `dll_transform`.

use crate::common::write;
use qm_core::handshake::{LaunchConfig, OverrideReport, PatchExecutionRecord, PatchOutcomeStatus};
use qm_core::patch::parity::{check_dll_parity, check_parity};
use qm_core::patch::table::{PatchTable, TracedApply};
use std::path::Path;

const FILE: &str = "x.lua";
const SRC: &str = "a\nb\nc\n";

/// A mod in `folder` with mod.json `relationships` and a qm.toml made of `body`.
fn add_mod(mods: &Path, folder: &str, id: &str, rel: serde_json::Value, body: &str) {
    let name = format!("{}{}", id[..1].to_uppercase(), &id[1..]);
    let json =
        serde_json::json!({"id": id, "name": name, "version": "1.0.0", "relationships": rel});
    write(mods, &format!("{folder}/mod.json"), &json.to_string());
    write(
        mods,
        &format!("{folder}/qm.toml"),
        &format!("[manifest]\nversion = \"1.0.0\"\n\n{body}"),
    );
}

/// One pattern patch on x.lua (its id is the loader's fallback `<mod>:x_lua:<n>`), with
/// `extra` TOML after it (its anchors).
fn pat(pattern: &str, position: &str, payload: &str, extra: &str) -> String {
    format!(
        "[[patches]]\n[patches.pattern]\ntarget = \"x.lua\"\npattern = {pattern:?}\nposition = {position:?}\nmatch_indent = false\npayload = {payload:?}\n{extra}\n"
    )
}

fn req(mods: &[&str]) -> serde_json::Value {
    let map: serde_json::Map<String, serde_json::Value> = mods
        .iter()
        .map(|m| (m.to_string(), serde_json::json!("*")))
        .collect();
    serde_json::json!({ "requires": map })
}

fn none() -> serde_json::Value {
    serde_json::json!({})
}

/// `base`: A, "-- A" after "b".
fn base(mods: &Path, rel: serde_json::Value, extra: &str) {
    add_mod(mods, "base", "base", rel, &pat("b", "after", "-- A", extra));
}

fn plan(mods: &Path, json: serde_json::Value) {
    write(mods, "qm/load-order.json", &json.to_string());
}

fn load(mods: &Path) -> PatchTable {
    let t = PatchTable::load(mods).unwrap();
    assert!(t.load_errors.is_empty(), "{:?}", t.load_errors);
    assert!(t.plan_report.plan_error.is_none(), "{:?}", t.plan_report);
    assert!(
        t.plan_report.plan_warnings.is_empty(),
        "{:?}",
        t.plan_report.plan_warnings
    );
    t
}

/// x.lua through every entry point and the DLL's path, which must agree.
fn run(t: &PatchTable) -> TracedApply {
    check_parity(t, FILE, SRC).unwrap_or_else(|e| panic!("parity: {e}"));
    check_dll_parity(t, FILE, SRC, &LaunchConfig::default())
        .unwrap_or_else(|e| panic!("DLL parity: {e}"));
    t.apply_prepared_traced(&t.prepare(), FILE, SRC).unwrap()
}

fn text(t: &PatchTable) -> String {
    run(t).text
}

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}: {:#?}", t.records))
}

fn only(t: &PatchTable) -> &OverrideReport {
    assert_eq!(
        t.plan_report.overrides.len(),
        1,
        "{:#?}",
        t.plan_report.overrides
    );
    &t.plan_report.overrides[0]
}

const DISABLE_A: &str = "[[overrides]]\npatch = \"base:x_lua:1\"\ndisable = true\n";

#[test]
fn allowed_through_requires_and_rejected_for_load_after_only() {
    // Requires base: the override applies.
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    add_mod(mods, "zfix", "fixpack", req(&["base"]), DISABLE_A);
    let t = load(mods);
    let r = only(&t);
    assert_eq!(
        (r.from_mod.as_str(), r.action.as_str()),
        ("fixpack", "disable")
    );
    assert_eq!(r.status, "applied", "{r:?}");
    assert_eq!(r.target, "base:x_lua:1");
    let traced = run(&t);
    assert_eq!(traced.text, SRC);
    let rec = record(&traced, "base:x_lua:1");
    assert_eq!(rec.status, PatchOutcomeStatus::SkippedDisabled);
    assert_eq!(rec.mod_id, "base", "A keeps its mod");
    assert_eq!(rec.changed_by, ["fixpack"]);

    // Only load_after (the TO -> gmenu shape): rejected, A as authored.
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    let rel = serde_json::json!({"load_after": ["base"], "recommends": {"base": "*"}});
    add_mod(mods, "zfix", "loose", rel, DISABLE_A);
    let t = load(mods);
    let r = only(&t);
    assert_eq!(r.status, "rejected_not_required");
    assert_eq!(
        r.detail,
        "Loose lists a change to Base's patch but does not require Base; QuarterMaster ignores it"
    );
    let traced = run(&t);
    assert_eq!(traced.text, "a\nb\n-- A\nc\n");
    assert!(record(&traced, "base:x_lua:1").changed_by.is_empty());

    // Required but off: waiting, inert.
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    add_mod(mods, "zfix", "fixpack", req(&["base"]), DISABLE_A);
    plan(
        mods,
        serde_json::json!({"profile_id": "p", "generated_at": "now", "enabled_mods": ["fixpack"]}),
    );
    let t = load(mods);
    assert_eq!(only(&t).status, "waiting");
    assert!(
        only(&t).detail.starts_with("Waiting for base"),
        "{}",
        only(&t).detail
    );
    assert_eq!(text(&t), SRC);
}
