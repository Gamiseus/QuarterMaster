//! Compatibility mod overrides: the requires gate,
//! precedence, compat order strength, compat rungs, binding and drift, and what
//! an older loader does with the key. Every run is checked against the other entry points and
//! the DLL's `dll_transform`.

#[allow(unused_imports)]
use crate::common::write;
use qm_core::handshake::{LaunchConfig, OverrideReport, PatchExecutionRecord, PatchOutcomeStatus};
use qm_core::patch::anchor::AnchorSource;
use qm_core::patch::parity::{check_dll_parity, check_parity};
use qm_core::patch::plan::{self, FpMode};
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

/// `lib` in "alib", so it loads first: an `at` on "b" that keeps it and adds "-- L1".
fn alib(mods: &Path) {
    add_mod(mods, "alib", "lib", none(), &pat("b", "at", "b\n-- L1", ""));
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

/// (from_mod, action, status) of each report.
fn statuses(t: &PatchTable) -> Vec<(String, String, String)> {
    t.plan_report
        .overrides
        .iter()
        .map(|o| (o.from_mod.clone(), o.action.clone(), o.status.clone()))
        .collect()
}

fn s3(from: &str, action: &str, status: &str) -> (String, String, String) {
    (from.to_string(), action.to_string(), status.to_string())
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

fn ix(t: &PatchTable, id: &str) -> usize {
    t.patches
        .iter()
        .position(|(p, _, _)| p.id() == Some(id))
        .unwrap_or_else(|| panic!("no patch {id}"))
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

#[test]
fn a_rung_or_order_mod_not_in_requires_is_rejected() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    alib(mods);
    base(mods, none(), "");
    let authored = text(&load(mods));
    assert_eq!(authored, "a\nb\n-- A\n-- L1\nc\n");
    // Requires base but not lib: a rung within lib and an `after` on lib are refused.
    let body = r#"[[overrides]]
patch = "base:x_lua:1"
priority = 5
[[overrides.anchors]]
within = "lib:x_lua:1"
pattern = "-- L1"
position = "after"

[[overrides]]
patch = "base:x_lua:1"
after = ["lib:x_lua:1"]
"#;
    add_mod(mods, "zfix", "fixpack", req(&["base"]), body);
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [
            s3("fixpack", "priority, anchors", "rejected_not_required"),
            s3("fixpack", "order", "rejected_not_required"),
        ]
    );
    assert!(t.plan_report.overrides[0]
        .detail
        .contains("refers to Lib but does not require Lib"));
    assert!(t.compat_rules.is_empty());
    assert!(
        t.prepare().order().implicit_edges.is_empty(),
        "no Required edge"
    );
    assert_eq!(text(&t), authored);
}

#[test]
fn a_compat_mods_own_rung_on_a_mod_it_does_not_require_is_skipped() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    alib(mods);
    base(mods, none(), "");
    // fixpack ships an ordinary patch whose author rung is within lib.
    let rung = "[[patches.pattern.anchors]]\nwithin = \"lib:x_lua:1\"\npattern = \"-- L1\"\nposition = \"after\"\n";
    let body = format!("{}{DISABLE_A}", pat("b", "after", "-- C", rung));
    add_mod(mods, "zfix", "fixpack", req(&["base"]), &body);
    let t = load(mods);
    let prep = t.prepare();
    let bad = &prep.report().invalid_rungs;
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(
        (bad[0].patch_id.as_str(), bad[0].reason.as_str()),
        ("fixpack:x_lua:1", "not_required")
    );
    assert_eq!(bad[0].source, "author");
    assert_eq!(
        bad[0].detail,
        "Fixpack places code inside Lib's change but does not require Lib; QuarterMaster uses its own line"
    );
    assert!(prep.order().implicit_edges.is_empty(), "no Required edge");
    // The override itself is fine; the patch uses its own line.
    assert_eq!(only(&t).status, "applied");
    assert_eq!(text(&t), "a\nb\n-- C\n-- L1\nc\n");

    // Requiring lib turns the rung on.
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), &body);
    let t = load(mods);
    assert!(t.prepare().report().invalid_rungs.is_empty());
    assert_eq!(t.prepare().order().implicit_edges.len(), 1);
    assert_eq!(text(&t), "a\nb\n-- L1\n-- C\nc\n");
}

#[test]
fn override_order_is_a_compat_edge() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    // A says it runs after L; lib loads after base.
    base(mods, none(), "after = [\"lib:x_lua:1\"]");
    add_mod(mods, "lib", "lib", none(), &pat("b", "after", "-- L", ""));
    assert_eq!(text(&load(mods)), "a\nb\n-- A\n-- L\nc\n");

    // A compat `before` beats the author `after`.
    let body = "[[overrides]]\npatch = \"base:x_lua:1\"\nbefore = [\"lib:x_lua:1\"]\n";
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), body);
    let t = load(mods);
    assert_eq!(only(&t).status, "applied");
    assert_eq!(t.compat_rules.len(), 1);
    assert_eq!(t.compat_rules[0].1, "fixpack");
    assert!(t.order_rules.is_empty(), "not a profile rule");
    assert_eq!(text(&t), "a\nb\n-- L\n-- A\nc\n");
    assert_eq!(
        t.prepare().report().overridden_rules,
        ["lib:x_lua:1 before base:x_lua:1 replaced by fixpack"]
    );

    // A profile rule beats the compat edge.
    plan(
        mods,
        serde_json::json!({"profile_id": "p", "generated_at": "now",
            "enabled_mods": ["base", "lib", "fixpack"],
            "patch_order": [{"patch": "lib:x_lua:1", "before": ["base:x_lua:1"]}]}),
    );
    let t = load(mods);
    assert_eq!(text(&t), "a\nb\n-- A\n-- L\nc\n");
    assert_eq!(
        t.prepare().report().overridden_rules,
        ["base:x_lua:1 before lib:x_lua:1"]
    );
}

#[test]
fn override_anchors_extend_or_replace_the_author_rungs() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    alib(mods);
    let rung = "[[patches.pattern.anchors]]\nwithin = \"lib:x_lua:1\"\npattern = \"-- L1\"\nposition = \"after\"\n";
    base(mods, req(&["lib"]), rung);
    // The author rung puts A under L1.
    assert_eq!(text(&load(mods)), "a\nb\n-- L1\n-- A\nc\n");

    // A compat rung on a lib patch that is not loaded: it comes first and falls through.
    let body = |replace: bool| {
        format!(
            "[[overrides]]\npatch = \"base:x_lua:1\"\nreplace_anchors = {replace}\n[[overrides.anchors]]\nwithin = \"lib:x_lua:9\"\npattern = \"-- L9\"\n"
        )
    };
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), &body(false));
    let t = load(mods);
    assert_eq!(statuses(&t), [s3("fixpack", "anchors", "applied")]);
    let prep = t.prepare();
    let a = ix(&t, "base:x_lua:1");
    let sources: Vec<AnchorSource> = prep
        .ladder(a)
        .unwrap()
        .spec
        .rungs
        .iter()
        .map(|(_, s)| s.clone())
        .collect();
    let compat = AnchorSource::Compat {
        mod_id: "fixpack".to_string(),
    };
    assert_eq!(sources, [compat.clone(), AnchorSource::Author]);
    let traced = run(&t);
    assert_eq!(traced.text, "a\nb\n-- L1\n-- A\nc\n");
    let rec = record(&traced, "base:x_lua:1");
    assert_eq!(rec.anchoring.as_ref().unwrap().sites[0].rung, Some(1));
    assert_eq!(rec.changed_by, ["fixpack"]);

    // replace_anchors drops the author rung: A uses its own line.
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), &body(true));
    let t = load(mods);
    let prep = t.prepare();
    let a = ix(&t, "base:x_lua:1");
    let sources: Vec<AnchorSource> = prep
        .ladder(a)
        .unwrap()
        .spec
        .rungs
        .iter()
        .map(|(_, s)| s.clone())
        .collect();
    assert_eq!(sources, [compat]);
    assert_eq!(text(&t), "a\nb\n-- A\n-- L1\nc\n");
}

#[test]
fn provides_and_ids_in_any_case() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    let rel = serde_json::json!({"provides": ["to-api"]});
    add_mod(
        mods,
        "TacticalOverhaul",
        "tactical_overhaul",
        rel,
        &pat("b", "after", "-- T", ""),
    );
    let body = "[[overrides]]\npatch = \"TO-API:X_LUA:1\"\ndisable = true\n\n[[overrides]]\npatch = \"Tactical_Overhaul:x_lua:1\"\npriority = 7\n";
    add_mod(mods, "zfix", "fixpack", req(&["TO-API"]), body);
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [
            s3("fixpack", "disable", "applied"),
            s3("fixpack", "priority", "applied")
        ]
    );
    let a = ix(&t, "tactical_overhaul:x_lua:1");
    assert!(t.patches[a].0.is_disabled());
    assert_eq!(t.patches[a].1, 7);
    assert_eq!(text(&t), SRC);
}

/// base:x_lua:1's fingerprint.
fn base_fp(mods: &Path) -> (String, String) {
    let raw = plan::load_raw(mods, None).unwrap();
    let i = raw
        .patches
        .iter()
        .position(|p| p.patch.id() == Some("base:x_lua:1"))
        .unwrap();
    let fp = plan::Fingerprints::new(&raw, FpMode::All)
        .get(i)
        .cloned()
        .unwrap();
    (fp.anchor, fp.payload)
}

#[test]
fn a_drifted_fingerprint_suspends_the_override() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    let (anchor, payload) = base_fp(mods);
    let with = |patch: &str, payload: &str| {
        format!(
            "[[overrides]]\npatch = {patch:?}\ndisable = true\nfingerprint = {{ anchor = {anchor:?}, payload = {payload:?} }}\n"
        )
    };
    // A changed since the compat mod was made: left alone.
    add_mod(
        mods,
        "zfix",
        "fixpack",
        req(&["base"]),
        &with("base:x_lua:1", &"0".repeat(32)),
    );
    let t = load(mods);
    assert_eq!(only(&t).status, "suspended_drift");
    assert_eq!(
        only(&t).detail,
        "base:x_lua:1 changed since Fixpack was made; Fixpack's change to it is off"
    );
    assert_eq!(text(&t), "a\nb\n-- A\nc\n");

    // The same content: applied.
    add_mod(
        mods,
        "zfix",
        "fixpack",
        req(&["base"]),
        &with("base:x_lua:1", &payload),
    );
    let t = load(mods);
    assert_eq!(only(&t).status, "applied");
    assert_eq!(text(&t), SRC);

    // A renamed patch is found by its content.
    add_mod(
        mods,
        "zfix",
        "fixpack",
        req(&["base"]),
        &with("base:x_lua:7", &payload),
    );
    let t = load(mods);
    assert_eq!(only(&t).status, "applied");
    assert_eq!(
        only(&t).detail,
        "Fixpack changes base:x_lua:7 (base:x_lua:7 is now base:x_lua:1): disable"
    );
    assert_eq!(text(&t), SRC);
}

#[test]
fn a_malformed_entry_is_skipped_and_the_mod_loads() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    alib(mods);
    base(mods, req(&["lib"]), "");
    let body = format!(
        "{}{}",
        pat("c", "after", "-- F", ""),
        r#"[[overrides]]
patch = "base:x_lua:1"
disable = "yes"

[[overrides]]
patch = "base:x_lua:1"
disabel = true

[[overrides]]
patch = "nocolon"
disable = true

[[overrides]]
patch = "base:x_lua:9"
disable = true

[[overrides]]
patch = "base:x_lua:1"

[[overrides]]
patch = "base:x_lua:1"
priority = 3
[[overrides.anchors]]
within = 5
[[overrides.anchors]]
within = "lib:x_lua:1"
pattern = "-- L1"
position = "after"
"#
    );
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), &body);
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [
            s3("fixpack", "", "invalid"),
            s3("fixpack", "", "invalid"),
            s3("fixpack", "disable", "invalid"),
            s3("fixpack", "disable", "target_missing"),
            s3("fixpack", "", "invalid"),
            s3("fixpack", "anchors", "invalid"),
            s3("fixpack", "priority, anchors", "applied"),
        ]
    );
    let o = &t.plan_report.overrides;
    assert!(
        o[0].detail
            .starts_with("Fixpack: an override could not be read and is skipped"),
        "{}",
        o[0].detail
    );
    assert_eq!(o[0].target, "base:x_lua:1");
    assert!(o[1].detail.contains("disabel"), "{}", o[1].detail);
    assert_eq!(
        o[3].detail,
        "base:x_lua:9 is not in Base; Fixpack's change to it does nothing"
    );
    assert!(o[4].detail.contains("changes nothing"), "{}", o[4].detail);
    assert!(
        o[5].detail
            .starts_with("A rung in Fixpack's change to base:x_lua:1"),
        "{}",
        o[5].detail
    );
    // The mod's own patch loads; the good entry applies with its good rung.
    let a = ix(&t, "base:x_lua:1");
    assert_eq!(t.patches[a].1, 3);
    assert_eq!(t.patches[a].0.extra().rungs.len(), 1);
    assert_eq!(text(&t), "a\nb\n-- L1\n-- A\nc\n-- F\n");
}

#[test]
fn a_profile_fix_supersedes_the_override() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    alib(mods);
    base(mods, req(&["lib"]), "");
    let body = "[[overrides]]\npatch = \"base:x_lua:1\"\ndisable = false\npriority = 99\n[[overrides.anchors]]\nwithin = \"lib:x_lua:1\"\npattern = \"-- L1\"\nposition = \"after\"\n";
    add_mod(mods, "zfix", "fixpack", req(&["base", "lib"]), body);
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [s3("fixpack", "priority, anchors", "applied")]
    );
    let a = ix(&t, "base:x_lua:1");
    assert_eq!(t.patches[a].1, 99);
    assert_eq!(text(&t), "a\nb\n-- L1\n-- A\nc\n");

    // The profile's priority and anchor fix win.
    let fix = serde_json::json!({"fix_id": "fx_1",
        "patch": {"id": "base:x_lua:1", "mod_id": "base"},
        "anchors": [{"within": "lib:x_lua:1", "pattern": "b", "exact": true}]});
    plan(
        mods,
        serde_json::json!({"profile_id": "p", "generated_at": "now",
            "enabled_mods": ["lib", "base", "fixpack"],
            "patch_priorities": {"base:x_lua:1": 1}, "anchor_fixes": [fix]}),
    );
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [s3("fixpack", "priority, anchors", "superseded_by_profile")]
    );
    assert_eq!(
        only(&t).detail,
        "Your fix on base:x_lua:1 replaces Fixpack's change (priority, anchors)"
    );
    let a = ix(&t, "base:x_lua:1");
    assert_eq!(t.patches[a].1, 1);
    let prep = t.prepare();
    let sources: Vec<AnchorSource> = prep
        .ladder(a)
        .unwrap()
        .spec
        .rungs
        .iter()
        .map(|(_, s)| s.clone())
        .collect();
    assert_eq!(
        sources,
        [AnchorSource::Profile {
            fix_id: "fx_1".to_string()
        }]
    );
    let traced = run(&t);
    assert_eq!(traced.text, "a\nb\n-- A\n-- L1\nc\n");
    assert!(record(&traced, "base:x_lua:1").changed_by.is_empty());

    // An adjusted copy replaces the patch: every change is superseded.
    let glue = serde_json::json!({"id": "glue:x", "name": "Copy", "replaces_patch_id": "base:x_lua:1",
        "priority": 1, "patch": {"pattern": {"target": "x.lua", "pattern": "c",
        "position": "after", "payload": "-- G"}}});
    plan(
        mods,
        serde_json::json!({"profile_id": "p", "generated_at": "now",
            "enabled_mods": ["lib", "base", "fixpack"], "glue_patches": [glue]}),
    );
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [s3("fixpack", "priority, anchors", "superseded_by_profile")]
    );
    assert_eq!(text(&t), "a\nb\n-- L1\nc\n-- G\n");
}

#[test]
fn the_later_compat_mod_wins_each_change() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    add_mod(
        mods,
        "zfix1",
        "fix1",
        req(&["base"]),
        "[[overrides]]\npatch = \"base:x_lua:1\"\ndisable = true\npriority = 11\n",
    );
    add_mod(
        mods,
        "zfix2",
        "fix2",
        req(&["base"]),
        "[[overrides]]\npatch = \"base:x_lua:1\"\npriority = 22\n",
    );
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [
            s3("fix1", "disable", "applied"),
            s3("fix1", "priority", "superseded"),
            s3("fix2", "priority", "applied"),
        ]
    );
    assert_eq!(
        t.plan_report.overrides[1].detail,
        "Fix2's change to base:x_lua:1 replaces Fix1's (priority)"
    );
    let a = ix(&t, "base:x_lua:1");
    assert_eq!(t.patches[a].1, 22);
    assert!(t.patches[a].0.is_disabled());
    assert_eq!(t.patches[a].0.extra().changed_by, ["fix1", "fix2"]);
    assert_eq!(text(&t), SRC);

    // Two entries in one compat mod: the later one wins and the report says so plainly.
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    base(mods, none(), "");
    add_mod(
        mods,
        "zfix",
        "fixpack",
        req(&["base"]),
        "[[overrides]]\npatch = \"base:x_lua:1\"\npriority = 11\n\n[[overrides]]\npatch = \"base:x_lua:1\"\npriority = 22\n",
    );
    let t = load(mods);
    assert_eq!(
        statuses(&t),
        [
            s3("fixpack", "priority", "superseded"),
            s3("fixpack", "priority", "applied"),
        ]
    );
    assert_eq!(
        t.plan_report.overrides[0].detail,
        "A later entry in Fixpack changes base:x_lua:1 too (priority)"
    );
    let a = ix(&t, "base:x_lua:1");
    assert_eq!(t.patches[a].1, 22);
    assert_eq!(t.patches[a].0.extra().changed_by, ["fixpack"]);
}

/// "Later" is the load order the launcher shows, not the folder's name: the profile's list, or
/// `load_priority` and what each mod loads after.
#[test]
fn the_later_compat_mod_is_the_later_in_the_load_order() {
    let world = |az: serde_json::Value| {
        let tmp = tempfile::TempDir::new().unwrap();
        base(tmp.path(), none(), "");
        let own = |p: i32| format!("[[overrides]]\npatch = \"base:x_lua:1\"\npriority = {p}\n");
        add_mod(tmp.path(), "aa", "aa", az, &own(11));
        add_mod(tmp.path(), "zz", "zz", req(&["base"]), &own(22));
        tmp
    };
    let prio = |mods: &Path| {
        let t = load(mods);
        t.patches[ix(&t, "base:x_lua:1")].1
    };
    let tmp = world(req(&["base"]));
    assert_eq!(prio(tmp.path()), 22);
    plan(
        tmp.path(),
        serde_json::json!({"profile_id": "p", "generated_at": "t", "enabled_mods": ["base", "zz", "aa"]}),
    );
    assert_eq!(prio(tmp.path()), 11);
    // Without a plan: aa loads after zz.
    let tmp = world(serde_json::json!({"requires": {"base": "*"}, "load_after": ["zz"]}));
    assert_eq!(prio(tmp.path()), 11);
}

/// A patch a compat mod turned off names that mod; one the profile turned off is the player's.
#[test]
fn a_patch_turned_off_says_by_whom() {
    let tmp = tempfile::TempDir::new().unwrap();
    base(tmp.path(), none(), "");
    add_mod(tmp.path(), "zfix", "fixpack", req(&["base"]), DISABLE_A);
    let why = |mods: &Path| record(&run(&load(mods)), "base:x_lua:1").warnings.clone();
    assert_eq!(why(tmp.path()), ["Turned off by Fixpack"]);
    plan(
        tmp.path(),
        serde_json::json!({"profile_id": "p", "generated_at": "t", "enabled_mods": ["base", "fixpack"],
            "disabled_patches": ["base:x_lua:1"]}),
    );
    assert_eq!(why(tmp.path()), ["Disabled by user in profile"]);
}

#[test]
fn overrides_toml_reads_back() {
    use qm_core::lenient::Lenient;
    use qm_core::patch::anchor::Rung;
    use qm_core::patch::compat::{overrides_toml, Override};
    use qm_core::patch::fingerprint::PatchFingerprintLite;

    #[derive(serde::Deserialize)]
    struct File {
        overrides: Vec<Override>,
    }
    let off = Override {
        patch: "base:x_lua:1".into(),
        fingerprint: Some(PatchFingerprintLite {
            anchor: "a".repeat(32),
            payload: "b".repeat(32),
            source: Some("qm.toml".into()),
            ordinal: Some(1),
        }),
        disable: true,
        ..Override::default()
    };
    let moved = Override {
        patch: "base:x_lua:2".into(),
        priority: Some(45),
        before: vec!["other:x_lua:1".into()],
        anchors: vec![Lenient::Ok(Rung {
            within: Some("other:x_lua:1".into()),
            pattern: Some("-- B".into()),
            exact: true,
            ..Rung::default()
        })],
        replace_anchors: true,
        ..Override::default()
    };
    let text = overrides_toml(&[
        ("Turn off\nthe first".into(), off.clone()),
        (String::new(), moved.clone()),
    ])
    .unwrap();
    assert!(
        text.starts_with("# Turn off\n# the first\n[[overrides]]\n"),
        "{text}"
    );
    let back: File = toml::from_str(&text).unwrap();
    assert_eq!(back.overrides, [off, moved]);
}

/// The editor schema for qm.toml (`qm schema`) lists every key of `[[overrides]]` and of a
/// rung, so authors get completion and no false warnings.
#[test]
fn qm_schema_lists_every_override_and_rung_key() {
    use qm_core::lenient::Lenient;
    use qm_core::patch::anchor::{Edge, Rung, SiteKey};
    use qm_core::patch::compat::Override;
    use qm_core::patch::fingerprint::{PatchFingerprint, PatchFingerprintLite};
    use qm_core::patch::InsertPosition;

    let schema = qm_schema::generate_qm_toml_schema();
    let keys =
        |v: &serde_json::Value| -> Vec<String> { v.as_object().unwrap().keys().cloned().collect() };
    let props = |path: &str| -> Vec<String> { keys(&schema.pointer(path).unwrap()["properties"]) };
    let missing = |have: Vec<String>, want: Vec<String>| -> Vec<String> {
        have.into_iter().filter(|k| !want.contains(k)).collect()
    };

    let site = SiteKey {
        context: "c".repeat(32),
        ordinal: Some(1),
    };
    let rung = Rung {
        within: Some("gcore:main_lua:11".into()),
        edge: Some(Edge::End),
        pattern: Some("x".into()),
        exact: true,
        nth: Some(1),
        position: Some(InsertPosition::After),
        b_site: Some(0),
        check: Some("0".repeat(16)),
        b_fp: Some(PatchFingerprint {
            v: 1,
            anchor: "a".repeat(32),
            payload: "b".repeat(32),
            source: "qm.toml".into(),
            ordinal: 11,
            mod_version: Some("1.0.0".into()),
        }),
    };
    let entry = Override {
        patch: "gcore:main_lua:16".into(),
        fingerprint: Some(PatchFingerprintLite {
            anchor: "a".repeat(32),
            payload: "b".repeat(32),
            source: Some("qm.toml".into()),
            ordinal: Some(16),
        }),
        disable: true,
        priority: Some(45),
        before: vec!["gcore:main_lua:20".into()],
        after: vec!["gcore:main_lua:11".into()],
        anchors: vec![Lenient::Ok(rung.clone())],
        sites: vec![Lenient::Ok(site.clone())],
        replace_anchors: true,
        apply_as: Some(qm_core::patch::edits::ApplyAs::Edits),
        skip_hunks: vec![Lenient::Ok(qm_core::patch::edits::HunkKey {
            fp: PatchFingerprintLite {
                anchor: "a".repeat(32),
                payload: "b".repeat(32),
                source: Some("qm.toml".into()),
                ordinal: Some(16),
            },
            vanilla: "x".into(),
            ordinal: 0,
            keep: Some("tactical_overhaul:main_lua:6".into()),
        })],
        stack_below: Some("tactical_overhaul:main_lua:2".into()),
        stack_above: Some("g_dumper:main_lua:2".into()),
        stack_site: Some(site.clone()),
        stack_side: Some(qm_core::patch::linemap::Side::After),
    };
    let entry_json = serde_json::to_value(&entry).unwrap();
    let rung_json = serde_json::to_value(&rung).unwrap();
    let override_props = props("/definitions/override");
    assert_eq!(
        missing(keys(&entry_json), override_props.clone()),
        Vec::<String>::new()
    );
    assert_eq!(
        missing(
            keys(&entry_json["fingerprint"]),
            props("/definitions/override/properties/fingerprint")
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        missing(override_props, keys(&entry_json)),
        Vec::<String>::new()
    );
    assert_eq!(
        missing(keys(&rung_json), props("/definitions/rung")),
        Vec::<String>::new()
    );
    assert_eq!(
        missing(
            keys(&rung_json["b_fp"]),
            props("/definitions/rung/properties/b_fp")
        ),
        Vec::<String>::new()
    );
    // Skipped edits.
    let hunk_json = &entry_json["skip_hunks"][0];
    assert_eq!(
        missing(keys(hunk_json), props("/definitions/hunk")),
        Vec::<String>::new()
    );
    assert_eq!(
        missing(
            keys(&hunk_json["fp"]),
            props("/definitions/hunk/properties/fp")
        ),
        Vec::<String>::new()
    );
    let site_json = serde_json::to_value(&site).unwrap();
    assert_eq!(
        missing(keys(&site_json), props("/definitions/site")),
        Vec::<String>::new()
    );
    let pattern = props("/properties/patches/items/properties/pattern");
    assert!(pattern.contains(&"anchors".to_string()) && pattern.contains(&"sites".to_string()));
    // Edits mode for `at` patches.
    assert!(pattern.contains(&"apply_as".to_string()));
    // Regex patches take rungs too.
    let regex = props("/properties/patches/items/properties/regex");
    assert!(regex.contains(&"anchors".to_string()) && regex.contains(&"sites".to_string()));
    // Author stack hints on pattern and regex patches.
    assert!(pattern.contains(&"stack".to_string()) && regex.contains(&"stack".to_string()));
    // Patch-level requires.
    assert!(pattern.contains(&"requires".to_string()) && regex.contains(&"requires".to_string()));
    assert!(props("").contains(&"overrides".to_string()));
    // A compat mod may have no patches of its own.
    assert_eq!(schema["required"], serde_json::json!(["manifest"]));
}
