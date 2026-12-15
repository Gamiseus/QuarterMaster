//! Rungs, ladders and required order.
//!
//! A patch anchored on a line another patch writes back, and an author's edge rung, on the
//! fixture cases, then the rung forms and their gates on small tables. Every run is checked
//! against the other entry points and the DLL's `dll_transform`.

#[allow(unused_imports)]
use crate::common::{copy_tree, fixtures, write};
use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, PatchOutcomeStatus, StackMode};
use qm_core::lenient::Lenient;
use qm_core::patch::anchor::{AnchorSource, Edge, Rung, SiteKey};
use qm_core::patch::fingerprint::{short_hash, site_context, PatchFingerprint};
use qm_core::patch::parity::{check_dll_parity, check_linemap, check_parity};
use qm_core::patch::plan::{self, FpMode, ModMeta};
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use qm_core::prepare::{prepare_buffer, simulate_buffer};
use std::path::{Path, PathBuf};

fn vanilla_main() -> String {
    std::fs::read_to_string(fixtures().join("vanilla/main.lua")).expect("vanilla main.lua")
}

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}: {:#?}", t.records))
}

/// The 0-based lines of `text` whose trimmed text is `want`.
fn lines_of(text: &str, want: &str) -> Vec<usize> {
    text.lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == want)
        .map(|(i, _)| i)
        .collect()
}

/// The simulation of `file` (the DLL's buffer path, traced), after checking that every entry
/// point and `dll_transform` agree.
fn simulate(table: &PatchTable, file: &str, src: &str) -> TracedApply {
    check_parity(table, file, src).unwrap_or_else(|e| panic!("parity: {e}"));
    check_dll_parity(table, file, src, &LaunchConfig::default())
        .unwrap_or_else(|e| panic!("DLL parity: {e}"));
    check_linemap(table, &LaunchConfig::default(), file, src)
        .unwrap_or_else(|e| panic!("line map: {e}"));
    let prep = table.prepare();
    simulate_buffer(table, &prep, &LaunchConfig::default(), file, src)
        .unwrap()
        .1
}

// ---- TO #6 anchored on GCore #16's re-emitted line ----

const TARGETY: &str = "player.deployedTroops[i].targety = player.deployedTroops[i].y";

/// The context key of the only line `text` in the prepared main.lua.
fn main_site(text: &str) -> SiteKey {
    let buf = prepare_buffer("main.lua", &vanilla_main(), &LaunchConfig::default());
    let lines: Vec<&str> = buf.text.lines().collect();
    let at = lines_of(&buf.text, text);
    assert_eq!(at.len(), 1, "{text}");
    let builtin =
        |i: usize| buf.builtin.iter().any(|r| r.contains(&i)) || buf.builtin_edited.contains(&i);
    SiteKey {
        context: site_context(&lines, builtin, at[0], 1),
        ordinal: None,
    }
}

/// GCore #16's fingerprint in the halt_follow fixture.
fn gcore16_fp() -> PatchFingerprint {
    let mods = fixtures().join("cases/halt_follow/Mods");
    let raw = plan::load_raw(&mods, None).unwrap();
    let ix = raw
        .patches
        .iter()
        .position(|p| p.patch.id() == Some("gcore:main_lua:16"))
        .unwrap();
    plan::Fingerprints::new(&raw, FpMode::All)
        .get(ix)
        .cloned()
        .unwrap()
}

/// The halt_follow mods in a temp folder, with a plan holding the anchor fix and `extra` plan
/// fields (JSON object members, or "").
fn reemit_world(extra: &str) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path().join("Mods");
    copy_tree(&fixtures().join("cases/halt_follow/Mods"), &mods);
    let fix = serde_json::json!({
        "fix_id": "fx_r1",
        "patch": {"id": "tactical_overhaul:main_lua:6", "mod_id": "tactical_overhaul"},
        "anchors": [{"within": "gcore:main_lua:16", "pattern": TARGETY, "exact": true,
                     "b_fp": gcore16_fp()}],
        "sites": [main_site(TARGETY)],
    });
    let plan = format!(
        r#"{{"profile_id": "p", "generated_at": "now",
            "enabled_mods": ["gcore", "tactical_overhaul"],
            "anchor_fixes": [{fix}]{extra}}}"#
    );
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    std::fs::write(mods.join("qm/load-order.json"), plan).unwrap();
    (tmp, mods)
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

/// main.lua with the halt_follow mods and no fix, with `extra` plan fields.
fn reemit_without_fix(extra: &str) -> String {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path().join("Mods");
    copy_tree(&fixtures().join("cases/halt_follow/Mods"), &mods);
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    std::fs::write(
        mods.join("qm/load-order.json"),
        format!(
            r#"{{"profile_id": "p", "generated_at": "now",
                "enabled_mods": ["gcore", "tactical_overhaul"]{extra}}}"#
        ),
    )
    .unwrap();
    simulate(&load(&mods), "main.lua", &vanilla_main()).text
}

const TO6: &str = "tactical_overhaul:main_lua:6";
const TO6_FIRST: &str = "player.deployedTroops[i]._inCombatReaction = nil";

#[test]
fn reemit_order_as_today_is_identical_and_anchored() {
    let (_tmp, mods) = reemit_world("");
    let table = load(&mods);
    let prep = table.prepare();
    assert_eq!(prep.order().implicit_edges.len(), 1, "B before A");
    let t = simulate(&table, "main.lua", &vanilla_main());
    assert_eq!(t.text, reemit_without_fix(""));
    let a = record(&t, TO6);
    assert_eq!(a.status, PatchOutcomeStatus::Applied);
    assert_eq!(a.fix_ids, ["fx_r1"]);
    let rep = a.anchoring.as_ref().expect("anchoring");
    assert_eq!(rep.source, "profile:fx_r1");
    assert_eq!(rep.sites.len(), 1);
    assert_eq!(rep.sites[0].rung, Some(0));
    assert_eq!(
        rep.sites[0].anchored_on.as_deref(),
        Some("gcore:main_lua:16")
    );
    assert_eq!(rep.sites[0].fallback, None);
    assert!(!rep.sites[0].followed);
    // The file's own line, without QuarterMaster's prefix.
    let file_line = lines_of(&vanilla_main(), TARGETY)[0] + 1;
    assert_eq!(rep.sites[0].vanilla_line, Some(file_line as u32));
    // The binding is reported.
    assert!(table
        .plan_report
        .bindings
        .iter()
        .any(|b| b.fix_id == "fx_r1" && b.key == format!("anchor:{TO6}")));
}

#[test]
fn reemit_b_disabled_falls_back_with_the_reason() {
    let off = r#", "disabled_patches": ["gcore:main_lua:16"]"#;
    let (_tmp, mods) = reemit_world(off);
    let table = load(&mods);
    assert!(table.prepare().order().implicit_edges.is_empty());
    let t = simulate(&table, "main.lua", &vanilla_main());
    assert_eq!(t.text, reemit_without_fix(off));
    let site = &record(&t, TO6).anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.rung, None);
    let why = site.fallback.as_deref().unwrap();
    assert!(
        why.starts_with("GCore (fixture) › ") && why.ends_with(" is turned off"),
        "{why}"
    );
}

#[test]
fn reemit_required_beats_a_profile_rule_and_reports_it() {
    let rule = r#", "patch_order": [{"patch": "tactical_overhaul:main_lua:6", "before": ["gcore:main_lua:16"]}]"#;
    let (_tmp, mods) = reemit_world(rule);
    let table = load(&mods);
    let prep = table.prepare();
    let want = "profile rule tactical_overhaul:main_lua:6 before gcore:main_lua:16 ignored: \
                tactical_overhaul:main_lua:6 is anchored on gcore:main_lua:16";
    assert_eq!(prep.report().overridden_rules, [want]);
    assert_eq!(prep.order().overridden_rules, [want]);
    // B's window is never split: the same text as with no rule.
    let t = simulate(&table, "main.lua", &vanilla_main());
    assert_eq!(t.text, reemit_without_fix(""));
    assert_eq!(
        record(&t, TO6).anchoring.as_ref().unwrap().sites[0].rung,
        Some(0)
    );
}

/// GCore #16 with `payload` instead of its own.
fn reemit_with_gcore16(payload: &str) -> (tempfile::TempDir, PathBuf) {
    let (tmp, mods) = reemit_world("");
    let toml = mods.join("GCore/qm.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    let start = text
        .find("payload = '''\n        player.deployedTroops[i].targetx")
        .unwrap();
    let end = start + text[start..].find("'''\nmatch_indent").unwrap() + 4;
    let new = format!(
        "{}payload = '''\n{payload}'''\n{}",
        &text[..start],
        &text[end..]
    );
    std::fs::write(&toml, new).unwrap();
    (tmp, mods)
}

#[test]
fn reemit_b_drops_the_line_so_the_patch_finds_nothing() {
    let (_tmp, mods) = reemit_with_gcore16(
        "        player.deployedTroops[i].targetx = player.deployedTroops[i].x\n        player.deployedTroops[i]._pfGoalX = nil\n        if(spamTimer <= 0) then \n",
    );
    let table = load(&mods);
    assert!(
        table.prepare().order().implicit_edges.is_empty(),
        "B drifted"
    );
    let t = simulate(&table, "main.lua", &vanilla_main());
    let a = record(&t, TO6);
    assert_eq!(a.status, PatchOutcomeStatus::ZeroMatches);
    let site = &a.anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.rung, None);
    assert!(
        site.fallback.as_deref().unwrap().contains("no longer in"),
        "{site:?}"
    );
}

#[test]
fn reemit_b_changes_elsewhere_and_the_rung_follows() {
    let (_tmp, mods) = reemit_with_gcore16(
        "        player.deployedTroops[i].targetx = player.deployedTroops[i].x\n        player.deployedTroops[i].targety = player.deployedTroops[i].y\n        player.deployedTroops[i]._pfGoalX = nil\n        player.deployedTroops[i]._pfGoalY = nil\n        if(spamTimer <= 0) then \n",
    );
    let table = load(&mods);
    assert!(
        table.prepare().order().implicit_edges.is_empty(),
        "no required edge on a drifted B"
    );
    let t = simulate(&table, "main.lua", &vanilla_main());
    let site = &record(&t, TO6).anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.rung, Some(0));
    assert!(site.followed && site.b_drift);
    let ty = lines_of(&t.text, TARGETY);
    let first = lines_of(&t.text, TO6_FIRST);
    assert_eq!((ty.len(), first.len()), (1, 1));
    assert_eq!(first[0], ty[0] + 1, "same placement: right below the line");
}

// ---- An author's edge rung: edge end on GCore #11 ----

const MY_MOD_LINE: &str = "my_mod = require \"includes/my_mod\"";

fn my_mod(mods: &Path, requires: bool) {
    let dir = mods.join("MyMod");
    std::fs::create_dir_all(&dir).unwrap();
    let rel = if requires {
        r#""relationships": {"requires": {"gcore": ">=1.0.0"}},"#
    } else {
        ""
    };
    std::fs::write(
        dir.join("mod.json"),
        format!(
            r#"{{"schema_version": 1, "id": "my_mod", "name": "My Mod", "version": "1.0.0",
                {rel} "load_priority": 95, "entry_patch": "qm.toml"}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("qm.toml"),
        r#"[manifest]
version = "1.0.0"
priority = 95

[[patches]]
[patches.pattern]
id = "my_mod:main_lua:1"
target = "main.lua"
pattern = 'require "includes/directives"'
position = "after"
payload = '''
my_mod = require "includes/my_mod"
'''
[[patches.pattern.anchors]]
within = "gcore:main_lua:11"
edge = "end"
"#,
    )
    .unwrap();
}

fn directives_world(requires: bool) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path().join("Mods");
    copy_tree(&fixtures().join("cases/directives_stack/Mods"), &mods);
    my_mod(&mods, requires);
    (tmp, mods)
}

/// The record that wrote 0-based line `l`.
fn writer<'a>(t: &'a TracedApply, l: usize) -> Option<&'a PatchExecutionRecord> {
    let tag = t.lines.get(l)?;
    t.records.get(tag.record as usize)
}

#[test]
fn edge_end_on_insert_b_shared_anchor() {
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        let (_tmp, mods) = directives_world(true);
        let mut table = load(&mods);
        table.stack_mode = mode;
        let t = simulate(&table, "main.lua", &vanilla_main());
        let a = record(&t, "my_mod:main_lua:1");
        assert_eq!(a.status, PatchOutcomeStatus::Applied, "{mode:?}");
        assert_eq!(a.matched_count, 1, "applied once");
        let site = &a.anchoring.as_ref().unwrap().sites[0];
        assert_eq!(site.rung, Some(0), "{mode:?}: {site:?}");
        assert_eq!(site.anchored_on.as_deref(), Some("gcore:main_lua:11"));
        let at = lines_of(&t.text, MY_MOD_LINE);
        assert_eq!(at.len(), 1, "{mode:?}: applied once");
        // Directly below GCore's block, inside GCore's item.
        let above = writer(&t, at[0] - 1).expect("a patch line above");
        assert_eq!(above.patch_id, "gcore:main_lua:11", "{mode:?}");
        assert_eq!(t.text.lines().nth(at[0] - 1).map(str::trim), Some("end"));
        let directives = lines_of(&t.text, "require \"includes/directives\"")[0];
        let chain = t
            .lines
            .chain(directives, qm_core::patch::linemap::Side::After);
        let gcore_item = chain
            .iter()
            .find(|c| table.mods[c.mod_ix as usize].id == "gcore")
            .unwrap();
        assert!(
            gcore_item.first < at[0] && at[0] <= gcore_item.last,
            "{mode:?}"
        );
    }
}

#[test]
fn edge_end_falls_back_when_b_is_off() {
    let (_tmp, mods) = directives_world(true);
    let mut table = load(&mods);
    for (p, _, _) in &mut table.patches {
        if p.id() == Some("gcore:main_lua:11") {
            p.set_disabled(true);
        }
    }
    let t = simulate(&table, "main.lua", &vanilla_main());
    let a = record(&t, "my_mod:main_lua:1");
    assert_eq!(a.status, PatchOutcomeStatus::Applied);
    let site = &a.anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.rung, None);
    assert!(
        site.fallback.as_deref().unwrap().ends_with("is turned off"),
        "{site:?}"
    );
    // Its own line: right below the directives line (it runs last).
    let directives = lines_of(&t.text, "require \"includes/directives\"")[0];
    assert_eq!(lines_of(&t.text, MY_MOD_LINE), [directives + 1]);
}

#[test]
fn author_rung_on_a_mod_it_does_not_require_is_skipped() {
    let (_tmp, mods) = directives_world(false);
    let table = load(&mods);
    let prep = table.prepare();
    let bad = &prep.report().invalid_rungs;
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(bad[0].reason, "not_required");
    assert_eq!(bad[0].patch_id, "my_mod:main_lua:1");
    assert_eq!(
        bad[0].detail,
        "My Mod places code inside GCore (fixture)'s change but does not require GCore (fixture); QuarterMaster uses its own line"
    );
    assert!(prep.order().implicit_edges.is_empty(), "no required edge");
    let t = simulate(&table, "main.lua", &vanilla_main());
    let directives = lines_of(&t.text, "require \"includes/directives\"")[0];
    assert_eq!(lines_of(&t.text, MY_MOD_LINE), [directives + 1]);
}

// ---- Small tables ----

const FILE: &str = "test.lua";

fn meta(id: &str, requires: &[&str], ix: u32) -> ModMeta {
    ModMeta {
        id: id.to_string(),
        folder: id.to_string(),
        name: Some(id.to_uppercase()),
        requires: requires.iter().map(|s| s.to_string()).collect(),
        load_after: requires.iter().map(|s| s.to_string()).collect(),
        manifest_ok: true,
        loader_index: ix,
        ..ModMeta::default()
    }
}

fn pat(id: &str, pattern: &str, position: InsertPosition, payload: &str) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position,
        target: Target::Single(FILE.to_string()),
        payload: payload.to_string(),
        match_indent: false,
        times: None,
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(format!("{id} name")),
        description: None,
        requires: Vec::new(),
        priority: None,
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        anchors: Vec::new(),
        sites: Vec::new(),
        stack: None,
        apply_as: None,
        mod_id: id.split(':').next().map(str::to_string),
        disabled: false,
        qm: Default::default(),
    })
}

fn authored(mut p: Patch, rungs: Vec<Rung>, sites: Vec<SiteKey>) -> Patch {
    let anchors = rungs.into_iter().map(Lenient::Ok).collect();
    let sites = sites.into_iter().map(Lenient::Ok).collect();
    match &mut p {
        Patch::Pattern(x) => {
            x.anchors = anchors;
            x.sites = sites;
        }
        Patch::Regex(x) => {
            x.anchors = anchors;
            x.sites = sites;
        }
        _ => {}
    }
    p
}

fn profiled(mut p: Patch, rungs: Vec<Rung>) -> Patch {
    let src = AnchorSource::Profile {
        fix_id: "fx_t".to_string(),
    };
    p.extra_mut().rungs = rungs.into_iter().map(|r| (r, src.clone())).collect();
    p.extra_mut().fix_ids = vec!["fx_t".to_string()];
    p
}

fn within(b: &str, pattern: &str) -> Rung {
    Rung {
        within: Some(b.to_string()),
        pattern: Some(pattern.to_string()),
        exact: true,
        ..Rung::default()
    }
}

fn edge(b: &str, e: Edge) -> Rung {
    Rung {
        within: Some(b.to_string()),
        edge: Some(e),
        ..Rung::default()
    }
}

/// An edge rung for an A whose own line is elsewhere: B's first place.
fn edge0(b: &str, e: Edge) -> Rung {
    Rung {
        b_site: Some(0),
        ..edge(b, e)
    }
}

/// Patches run in the order given (rising priority).
fn table(mods: Vec<ModMeta>, patches: Vec<Patch>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert(FILE.to_string());
    for (i, p) in patches.into_iter().enumerate() {
        let folder = p.mod_id().unwrap_or("m").to_string();
        t.patches.push((
            p,
            10 * (i as i32 + 1),
            PathBuf::from(folder).join("qm.toml"),
        ));
    }
    t.mods = mods;
    t.stack_mode = mode;
    t
}

fn run(t: &PatchTable, src: &str) -> TracedApply {
    simulate(t, FILE, src)
}

fn site0(t: &TracedApply, id: &str) -> qm_core::handshake::SiteResolution {
    record(t, id).anchoring.as_ref().expect("anchoring").sites[0].clone()
}

fn mods3() -> Vec<ModMeta> {
    vec![
        meta("gcore", &[], 0),
        meta("a1", &["gcore"], 1),
        meta("a2", &["gcore", "a1"], 2),
        meta("other", &[], 3),
    ]
}

#[test]
fn two_edge_end_rungs_stack_by_dependency() {
    let b = pat(
        "gcore:b",
        "anchor",
        InsertPosition::After,
        "if x then\n  y()\nend",
    );
    let a1 = authored(
        pat("a1:p", "anchor", InsertPosition::After, "-- a1"),
        vec![edge("gcore:b", Edge::End)],
        vec![],
    );
    let a2 = authored(
        pat("a2:p", "anchor", InsertPosition::After, "-- a2"),
        vec![edge("gcore:b", Edge::End)],
        vec![],
    );
    let src = "top\nanchor\nnext\n";
    let legacy = run(
        &table(
            mods3(),
            vec![b.clone(), a1.clone(), a2.clone()],
            StackMode::Legacy,
        ),
        src,
    );
    assert_eq!(
        legacy.text, "top\nanchor\nif x then\n  y()\nend\n-- a2\n-- a1\nnext\n",
        "Legacy: the newest goes on top, as today"
    );
    let deps = run(
        &table(mods3(), vec![b, a1, a2], StackMode::Dependencies),
        src,
    );
    assert_eq!(
        deps.text,
        "top\nanchor\nif x then\n  y()\nend\n-- a1\n-- a2\nnext\n"
    );
    assert_eq!(site0(&deps, "a2:p").rung, Some(0));
}

#[test]
fn edge_gates_check_and_balance() {
    let src = "a\nz\n";
    let b = pat(
        "gcore:b",
        "a",
        InsertPosition::After,
        "if x then\n  y()\nend",
    );
    let go = |r: Rung, b: Patch| {
        let a = authored(
            pat("a1:p", "z", InsertPosition::After, "-- A"),
            vec![r],
            vec![],
        );
        run(&table(mods3(), vec![b, a], StackMode::Legacy), src)
    };
    // The checks match: start goes above B, end below it.
    let start = Rung {
        check: Some(short_hash("if x then")),
        ..edge0("gcore:b", Edge::Start)
    };
    let end = Rung {
        check: Some(short_hash("end")),
        ..edge0("gcore:b", Edge::End)
    };
    assert_eq!(
        go(start.clone(), b.clone()).text,
        "a\n-- A\nif x then\n  y()\nend\nz\n"
    );
    assert_eq!(
        go(end.clone(), b.clone()).text,
        "a\nif x then\n  y()\nend\n-- A\nz\n"
    );
    // A check that does not match falls back to A's own line.
    for r in [
        Rung {
            check: Some("0000".to_string()),
            ..start
        },
        Rung {
            check: Some(short_hash("if x then")),
            ..end
        },
    ] {
        let t = go(r, b.clone());
        assert_eq!(t.text, "a\nif x then\n  y()\nend\nz\n-- A\n");
        let s = site0(&t, "a1:p");
        assert!(
            s.fallback.as_deref().unwrap().contains("edge line changed"),
            "{s:?}"
        );
    }
    // A B that leaves a block open (GCore #16's shape) never takes an edge rung.
    let open = pat("gcore:b", "a", InsertPosition::After, "if x then\n  y()");
    let t = go(edge0("gcore:b", Edge::End), open);
    assert_eq!(t.text, "a\nif x then\n  y()\nz\n-- A\n");
    assert!(site0(&t, "a1:p")
        .fallback
        .unwrap()
        .contains("leaves a block open"));
}

#[test]
fn a_single_site_a_whose_b_is_elsewhere_needs_b_site() {
    let src = "a\nb\nc\n";
    let b = pat("gcore:b", "c", InsertPosition::After, "-- bc");
    let go = |b_site: Option<u32>| {
        let r = Rung {
            b_site,
            ..within("gcore:b", "-- bc")
        };
        let a = authored(
            pat("a1:p", "a", InsertPosition::After, "-- A"),
            vec![r],
            vec![],
        );
        run(&table(mods3(), vec![b.clone(), a], StackMode::Legacy), src)
    };
    let t = go(None);
    assert_eq!(t.text, "a\n-- A\nb\nc\n-- bc\n");
    let s = site0(&t, "a1:p");
    assert_eq!(s.rung, None);
    assert!(s.fallback.unwrap().contains("does not touch this line"));
    let t = go(Some(0));
    assert_eq!(t.text, "a\nb\nc\n-- bc\n-- A\n");
    assert_eq!(site0(&t, "a1:p").rung, Some(0));
}

fn ctx_of(src: &str, line: usize) -> SiteKey {
    let lines: Vec<&str> = src.lines().collect();
    SiteKey {
        context: site_context(&lines, |_| false, line, 1),
        ordinal: None,
    }
}

#[test]
fn a_text_rung_on_a_three_site_a_needs_one_site() {
    let src = "x\n1\nx\n2\nx\n3\n";
    let text = Rung {
        pattern: Some("3".to_string()),
        exact: true,
        ..Rung::default()
    };
    let a = |sites| {
        authored(
            pat("a1:p", "x", InsertPosition::After, "-- A"),
            vec![text.clone()],
            sites,
        )
    };
    // No site selected: the rung is not used in this file; A applies as authored.
    let t = run(&table(mods3(), vec![a(vec![])], StackMode::Legacy), src);
    assert_eq!(t.text, "x\n-- A\n1\nx\n-- A\n2\nx\n-- A\n3\n");
    let rec = record(&t, "a1:p");
    assert!(
        rec.warnings.iter().any(|w| w.contains("pick which of")),
        "{:?}",
        rec.warnings
    );
    // One site selected: only that site moves.
    let t = run(
        &table(mods3(), vec![a(vec![ctx_of(src, 4)])], StackMode::Legacy),
        src,
    );
    assert_eq!(t.text, "x\n-- A\n1\nx\n-- A\n2\nx\n3\n-- A\n");
    let sites = &record(&t, "a1:p").anchoring.as_ref().unwrap().sites;
    assert_eq!(sites.len(), 1);
    assert_eq!((sites[0].site, sites[0].rung), (2, Some(0)));
    assert_eq!(sites[0].anchored_on.as_deref(), Some("text"));
}

#[test]
fn an_author_rung_needs_requires_but_not_within_its_own_mod() {
    let src = "a\nb\n";
    let b = pat("gcore:b", "b", InsertPosition::At, "b\n-- B");
    let a = |id: &str| {
        authored(
            pat(id, "b", InsertPosition::After, "-- A"),
            vec![Rung {
                position: Some(InsertPosition::After),
                ..within("gcore:b", "-- B")
            }],
            vec![],
        )
    };
    // `other` does not require gcore: skipped, A uses its own line.
    let t = table(mods3(), vec![b.clone(), a("other:p")], StackMode::Legacy);
    let prep = t.prepare();
    assert_eq!(prep.report().invalid_rungs.len(), 1);
    assert_eq!(prep.report().invalid_rungs[0].reason, "not_required");
    assert!(prep.order().implicit_edges.is_empty());
    assert_eq!(run(&t, src).text, "a\nb\n-- A\n-- B\n");
    // `a1` requires gcore: the rung resolves.
    let t = table(mods3(), vec![b.clone(), a("a1:p")], StackMode::Legacy);
    assert!(t.prepare().report().invalid_rungs.is_empty());
    assert_eq!(t.prepare().order().implicit_edges, [(0, 1)]);
    assert_eq!(run(&t, src).text, "a\nb\n-- B\n-- A\n");
    // A rung within its own mod is not gated; neither is a profile rung.
    let own = authored(
        pat("gcore:a", "b", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "-- B")],
        vec![],
    );
    let t = table(mods3(), vec![b.clone(), own], StackMode::Legacy);
    assert_eq!(run(&t, src).text, "a\nb\n-- B\n-- A\n");
    let prof = profiled(
        pat("other:p", "b", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "-- B")],
    );
    let t = table(mods3(), vec![b, prof], StackMode::Legacy);
    let out = run(&t, src);
    assert_eq!(out.text, "a\nb\n-- B\n-- A\n");
    assert_eq!(record(&out, "other:p").fix_ids, ["fx_t"]);
}

#[test]
fn a_drifted_b_follows_within_and_falls_back_at_an_edge() {
    let src = "a\nz\n";
    let b = pat("gcore:b", "a", InsertPosition::After, "-- one\n-- two");
    let stale = PatchFingerprint {
        v: 1,
        anchor: "0".repeat(32),
        payload: "0".repeat(32),
        source: "qm.toml".to_string(),
        ordinal: 1,
        mod_version: None,
    };
    let go = |r: Rung| {
        let a = profiled(pat("other:p", "z", InsertPosition::After, "-- A"), vec![r]);
        table(mods3(), vec![b.clone(), a], StackMode::Legacy)
    };
    let t = go(Rung {
        b_fp: Some(stale.clone()),
        b_site: Some(0),
        ..within("gcore:b", "-- one")
    });
    assert!(
        t.prepare().order().implicit_edges.is_empty(),
        "no required edge"
    );
    let out = run(&t, src);
    assert_eq!(out.text, "a\n-- one\n-- A\n-- two\nz\n");
    let s = site0(&out, "other:p");
    assert!(s.followed && s.b_drift && s.rung == Some(0), "{s:?}");
    let t = go(Rung {
        b_fp: Some(stale),
        b_site: Some(0),
        ..edge("gcore:b", Edge::End)
    });
    let out = run(&t, src);
    assert_eq!(out.text, "a\n-- one\n-- two\nz\n-- A\n");
    assert!(site0(&out, "other:p")
        .fallback
        .unwrap()
        .contains("changed since"));
}

#[test]
fn b_covering_one_of_three_sites_moves_only_that_site() {
    let src = "x\n1\nx\n2\nx\n3\n";
    let b = pat("gcore:b", "x\n2", InsertPosition::At, "x\n2\n-- B");
    let a = authored(
        pat("a1:p", "x", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "2")],
        vec![],
    );
    let t = run(&table(mods3(), vec![b, a], StackMode::Legacy), src);
    assert_eq!(t.text, "x\n-- A\n1\nx\n2\n-- A\n-- B\nx\n-- A\n3\n");
    let sites = &record(&t, "a1:p").anchoring.as_ref().unwrap().sites;
    let rungs: Vec<Option<u32>> = sites.iter().map(|s| s.rung).collect();
    assert_eq!(rungs, [None, Some(0), None]);
    assert_eq!(record(&t, "a1:p").matched_count, 3);
}

#[test]
fn an_a_with_no_place_of_its_own_uses_b_site() {
    let src = "a\nb\na\n";
    let b = pat("gcore:b", "a", InsertPosition::After, "-- mark");
    let go = |b_site| {
        let a = authored(
            pat("a1:p", "-- mark", InsertPosition::After, "-- A"),
            vec![Rung {
                b_site,
                ..within("gcore:b", "-- mark")
            }],
            vec![],
        );
        run(&table(mods3(), vec![b.clone(), a], StackMode::Legacy), src)
    };
    let t = go(Some(1));
    assert_eq!(t.text, "a\n-- mark\nb\na\n-- mark\n-- A\n");
    assert_eq!(record(&t, "a1:p").matched_count, 1);
    // B has two places and none is picked: A applies as authored.
    let t = go(None);
    assert_eq!(t.text, "a\n-- mark\n-- A\nb\na\n-- mark\n-- A\n");
    assert!(site0(&t, "a1:p").fallback.unwrap().contains("pick a site"));
}

#[test]
fn nth_uniqueness_and_exact() {
    let src = "go\nend_\n";
    let b = pat(
        "gcore:b",
        "go",
        InsertPosition::After,
        "v = 1 *2\nv = 2 *2\nw = 3",
    );
    let go = |r: Rung| {
        let a = authored(
            pat("a1:p", "go", InsertPosition::After, "-- A"),
            vec![r],
            vec![],
        );
        run(&table(mods3(), vec![b.clone(), a], StackMode::Legacy), src)
    };
    let wild = |nth| Rung {
        exact: false,
        nth,
        ..within("gcore:b", "*2")
    };
    // Two lines match the wildcard: not unique, A uses its own line.
    let t = go(wild(None));
    assert_eq!(t.text, "go\n-- A\nv = 1 *2\nv = 2 *2\nw = 3\nend_\n");
    assert!(site0(&t, "a1:p")
        .fallback
        .unwrap()
        .contains("matches 2 lines"));
    assert_eq!(
        go(wild(Some(2))).text,
        "go\nv = 1 *2\nv = 2 *2\n-- A\nw = 3\nend_\n"
    );
    // `exact` takes `*` literally.
    assert_eq!(
        go(within("gcore:b", "v = 1 *2")).text,
        "go\nv = 1 *2\n-- A\nv = 2 *2\nw = 3\nend_\n"
    );
    assert_eq!(
        go(within("gcore:b", "*2")).text,
        "go\n-- A\nv = 1 *2\nv = 2 *2\nw = 3\nend_\n"
    );
}

#[test]
fn times_counts_the_final_places() {
    let src = "x\ny\nx\n";
    let b = pat("gcore:b", "x\ny", InsertPosition::At, "x\ny\n-- B");
    let mut a = authored(
        pat("a1:p", "x", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "-- B")],
        vec![],
    );
    if let Patch::Pattern(p) = &mut a {
        p.times = Some(1);
    }
    let t = run(&table(mods3(), vec![b, a], StackMode::Legacy), src);
    assert_eq!(t.text, "x\ny\n-- B\n-- A\nx\n");
    let rec = record(&t, "a1:p");
    assert_eq!(rec.matched_count, 2, "counted before truncation");
    assert_eq!(rec.status, PatchOutcomeStatus::CountMismatch);
}

/// B's `at` replaced A's vanilla line with two lines and A's wildcard matches the second:
/// that match stands for A's site, so the rung takes it and A goes in once.
#[test]
fn a_rung_claims_the_own_match_on_the_lines_b_put_in_place_of_the_site() {
    let src = "a
x
z
";
    let b = pat(
        "gcore:b",
        "x",
        InsertPosition::At,
        "-- B
x2",
    );
    let plain = pat("a1:p", "x*", InsertPosition::After, "-- A");
    let t = run(
        &table(mods3(), vec![b.clone(), plain], StackMode::Legacy),
        src,
    );
    assert_eq!(
        t.text,
        "a
-- B
x2
-- A
z
",
        "without the rung: once"
    );
    let go = |pos, mode| {
        let a = authored(
            pat("a1:p", "x*", pos, "-- A"),
            vec![within("gcore:b", "-- B")],
            vec![],
        );
        run(&table(mods3(), vec![b.clone(), a], mode), src)
    };
    for (pos, mode, want) in [
        (
            InsertPosition::After,
            StackMode::Legacy,
            "a
-- B
-- A
x2
z
",
        ),
        (
            InsertPosition::Before,
            StackMode::Dependencies,
            "a
-- A
-- B
x2
z
",
        ),
    ] {
        let t = go(pos, mode);
        assert_eq!(t.text, want, "{pos:?} {mode:?}");
        let rec = record(&t, "a1:p");
        assert_eq!(rec.matched_count, 1);
        assert_eq!(rec.status, PatchOutcomeStatus::Applied);
        let sites = &rec.anchoring.as_ref().unwrap().sites;
        assert_eq!(sites.len(), 1);
        assert_eq!(
            (sites[0].rung, sites[0].fallback.as_deref()),
            (Some(0), None)
        );
    }
}

/// Two of A's sites are covered by one B run and the rung finds one line there: the first
/// site moves, the second keeps its own match and says why (no site is lost).
#[test]
fn a_second_site_with_the_same_rung_place_keeps_its_own_match() {
    let src = "a
x
x
z
";
    let b = pat(
        "gcore:b",
        "x
x",
        InsertPosition::At,
        "x
-- B
x",
    );
    let a = authored(
        pat("a1:p", "x", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "-- B")],
        vec![],
    );
    let t = run(&table(mods3(), vec![b, a], StackMode::Legacy), src);
    assert_eq!(
        t.text,
        "a
x
-- B
-- A
x
-- A
z
"
    );
    let rec = record(&t, "a1:p");
    assert_eq!(rec.matched_count, 2);
    let sites = &rec.anchoring.as_ref().unwrap().sites;
    assert_eq!(sites.len(), 2);
    assert_eq!((sites[0].site, sites[0].rung), (0, Some(0)));
    assert_eq!(sites[0].fallback, None);
    assert_eq!((sites[1].site, sites[1].rung), (1, None));
    let why = sites[1].fallback.as_deref().unwrap();
    assert!(why.contains("its place at line 2 already goes"), "{why}");
}

#[test]
fn an_at_patch_cannot_have_rungs() {
    let src = "a\nb\n";
    let b = pat("gcore:b", "a", InsertPosition::After, "-- B");
    let plain = pat("a1:p", "b", InsertPosition::At, "B");
    let with = authored(plain.clone(), vec![within("gcore:b", "-- B")], vec![]);
    let t = table(mods3(), vec![b.clone(), with], StackMode::Legacy);
    let prep = t.prepare();
    let bad = &prep.report().invalid_rungs;
    assert_eq!(bad.len(), 1);
    assert_eq!(bad[0].reason, "at_patch");
    let same = run(&table(mods3(), vec![b, plain], StackMode::Legacy), src);
    assert_eq!(run(&t, src).text, same.text);
    assert!(t.prepare().order().implicit_edges.is_empty());
}

fn cycle_table() -> PatchTable {
    let src_b = pat("gcore:b", "a", InsertPosition::After, "-- B");
    let src_a = pat("gcore:a", "a", InsertPosition::Before, "-- A");
    let a = authored(src_a, vec![within("gcore:b", "-- B")], vec![]);
    let b = authored(src_b, vec![within("gcore:a", "-- A")], vec![]);
    table(mods3(), vec![a, b], StackMode::Legacy)
}

#[test]
fn a_cycle_of_rungs_suspends_one_and_falls_back() {
    let t = cycle_table();
    let prep = t.prepare();
    assert_eq!(prep.order().suspended_rungs.len(), 1, "{:?}", prep.order());
    let s = &prep.report().suspended_rungs;
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].source, "author");
    let out = run(&t, "a\nz\n");
    let suspended: Vec<&PatchExecutionRecord> = out
        .records
        .iter()
        .filter(|r| r.suspended.is_some())
        .collect();
    assert_eq!(suspended.len(), 1);
    let site = &suspended[0].anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.rung, None);
    assert!(site
        .fallback
        .as_deref()
        .unwrap()
        .contains("each have to run first"));
}

#[test]
fn prepared_is_immutable() {
    let t = cycle_table();
    let prep = t.prepare();
    let before: Vec<_> = (0..t.patches.len())
        .map(|i| prep.ladder(i).cloned())
        .collect();
    assert!(
        before.iter().flatten().any(|l| l.suspended.contains(&true)),
        "set in prepare"
    );
    let one = t.apply_prepared_traced(&prep, FILE, "a\nz\n").unwrap();
    let two = t.apply_prepared_traced(&prep, FILE, "a\nz\n").unwrap();
    assert_eq!(one.text, two.text);
    assert_eq!(
        serde_json::to_string(&one.records).unwrap(),
        serde_json::to_string(&two.records).unwrap()
    );
    let after: Vec<_> = (0..t.patches.len())
        .map(|i| prep.ladder(i).cloned())
        .collect();
    assert_eq!(before, after);
}

#[test]
fn overlapping_placements_keep_the_earlier() {
    let src = "a\nx\nb\nx\n";
    let text = Rung {
        pattern: Some("a\nx".to_string()),
        exact: true,
        position: Some(InsertPosition::Before),
        ..Rung::default()
    };
    let a = authored(
        pat("a1:p", "x", InsertPosition::After, "-- A"),
        vec![text],
        vec![ctx_of(src, 3)],
    );
    let t = run(&table(mods3(), vec![a], StackMode::Legacy), src);
    assert_eq!(t.text, "-- A\na\nx\nb\nx\n");
    let rec = record(&t, "a1:p");
    assert_eq!(rec.matched_count, 1);
    assert!(
        rec.warnings
            .iter()
            .any(|w| w.contains("overlapping placement")),
        "{:?}",
        rec.warnings
    );
}

// ---- Loading ----

#[test]
fn a_malformed_rung_is_skipped_and_the_patch_loads() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    write(
        mods,
        "m/qm.toml",
        r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "m:p"
target = "main.lua"
pattern = "x"
position = "after"
payload = "-- m"
[[patches.pattern.anchors]]
within = 5
[[patches.pattern.anchors]]
pattern = "y"
[[patches.pattern.sites]]
context = 7
"#,
    );
    let table = load(mods);
    assert_eq!(table.patches.len(), 1);
    let Patch::Pattern(p) = &table.patches[0].0 else {
        panic!("a pattern patch");
    };
    assert_eq!(p.anchors.len(), 2);
    assert!(p.anchors[0].error().is_some());
    assert!(p.anchors[1].ok().is_some());
    assert!(p.sites[0].error().is_some());
    let prep = table.prepare();
    let bad = &prep.report().invalid_rungs;
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!(bad[0].reason, "malformed");
    // The good text rung applies.
    let out = table.apply_patches_offline("main.lua", "x\ny\n").unwrap().0;
    assert_eq!(out, "x\ny\n-- m\n");
}

#[test]
fn a_rung_on_a_replaced_patch_finds_the_adjusted_copy() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    write(
        mods,
        "core/qm.toml",
        "[manifest]\nversion = \"1.0.0\"\npriority = 5\n\n[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"after\"\npayload = \"-- core\"\n",
    );
    write(
        mods,
        "m/mod.json",
        r#"{"id": "m", "name": "M", "version": "1.0.0", "relationships": {"requires": {"core": "*"}}}"#,
    );
    write(
        mods,
        "m/qm.toml",
        "[manifest]\nversion = \"1.0.0\"\npriority = 50\n\n[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"after\"\npayload = \"-- m\"\n[[patches.pattern.anchors]]\nwithin = \"core:main_lua:1\"\npattern = \"-- glue\"\nexact = true\n",
    );
    write(
        mods,
        "qm/load-order.json",
        r#"{"profile_id": "p", "generated_at": "now", "enabled_mods": ["core", "m"],
            "disabled_patches": ["core:main_lua:1"],
            "glue_patches": [{"id": "glue:x", "name": "Copy", "replaces_patch_id": "core:main_lua:1",
              "priority": 1, "patch": {"pattern": {"target": "main.lua", "pattern": "x",
              "position": "after", "payload": "-- glue"}}}]}"#,
    );
    let table = load(mods);
    assert!(table.prepare().report().invalid_rungs.is_empty());
    let out = table.apply_patches_offline("main.lua", "x\n").unwrap();
    assert_eq!(out.0, "x\n-- glue\n-- m\n");
    let rec = out.2.iter().find(|r| r.mod_id == "m").unwrap();
    assert_eq!(rec.anchoring.as_ref().unwrap().sites[0].rung, Some(0));
}

#[test]
fn a_rung_on_a_patch_of_another_file_never_resolves_here() {
    let mut b = pat("gcore:b", "a", InsertPosition::After, "-- B");
    if let Patch::Pattern(x) = &mut b {
        x.target = Target::Single("other.lua".to_string());
    }
    let a = authored(
        pat("a1:p", "a", InsertPosition::After, "-- A"),
        vec![within("gcore:b", "-- B")],
        vec![],
    );
    let mut t = table(mods3(), vec![b, a], StackMode::Legacy);
    t.targets.insert("other.lua".to_string());
    let out = run(&t, "a\n");
    assert_eq!(out.text, "a\n-- A\n");
    let why = site0(&out, "a1:p").fallback.unwrap();
    assert!(why.ends_with("never resolves in test.lua"), "{why}");
}

#[test]
fn a_text_rung_on_an_a_with_no_place_of_its_own_places_it_once() {
    let b = pat("gcore:b", "a", InsertPosition::After, "-- mark");
    let a = authored(
        pat("a1:p", "-- mark", InsertPosition::After, "-- A"),
        vec![Rung {
            pattern: Some("zzz".to_string()),
            exact: true,
            ..Rung::default()
        }],
        vec![],
    );
    let t = run(&table(mods3(), vec![b, a], StackMode::Legacy), "a\nzzz\n");
    assert_eq!(t.text, "a\n-- mark\nzzz\n-- A\n");
    assert_eq!(record(&t, "a1:p").matched_count, 1);
    let site = site0(&t, "a1:p");
    assert_eq!(site.rung, Some(0));
    assert_eq!(site.fallback, None);
}

#[test]
fn a_malformed_author_rung_keeps_its_index() {
    let mut a = pat("a1:p", "x", InsertPosition::After, "-- m");
    if let Patch::Pattern(x) = &mut a {
        x.anchors = vec![
            Lenient::Invalid {
                raw: serde_json::json!({"within": 5}),
                error: "bad".to_string(),
            },
            Lenient::Ok(Rung {
                within: Some("gcore:b".to_string()),
                edge: Some(Edge::End),
                pattern: Some("q".to_string()),
                ..Rung::default()
            }),
            Lenient::Ok(Rung {
                pattern: Some("y".to_string()),
                ..Rung::default()
            }),
        ];
    }
    let b = pat("gcore:b", "y", InsertPosition::After, "-- b");
    let t = table(mods3(), vec![b, a], StackMode::Legacy);
    let prep = t.prepare();
    let bad: Vec<(u32, &str)> = prep
        .report()
        .invalid_rungs
        .iter()
        .map(|r| (r.rung, r.reason.as_str()))
        .collect();
    assert_eq!(bad, [(0, "malformed"), (1, "edge_with_pattern")]);
    let out = run(&t, "x\ny\n");
    assert_eq!(out.text, "x\ny\n-- m\n-- b\n");
    assert_eq!(
        site0(&out, "a1:p").rung,
        Some(2),
        "the author's third entry"
    );
}

#[test]
fn anchors_that_are_not_a_list_are_skipped_and_the_patch_loads() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path();
    write(
        mods,
        "m/qm.toml",
        r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "m:p"
target = "main.lua"
pattern = "x"
position = "after"
payload = "-- m"
anchors = "oops"
sites = 3
"#,
    );
    let table = load(mods);
    assert_eq!(table.patches.len(), 1);
    let bad = &table.prepare().report().invalid_rungs.clone();
    assert_eq!(bad.len(), 1, "{bad:?}");
    assert_eq!((bad[0].rung, bad[0].reason.as_str()), (0, "malformed"));
    assert!(
        bad[0].detail.contains("expected a list"),
        "{}",
        bad[0].detail
    );
    let out = table.apply_patches_offline("main.lua", "x\n").unwrap().0;
    assert_eq!(out, "x\n-- m\n");
}

/// Gives `p` to `mod_id`, whatever its id says: ids are not namespaced.
fn owned_by(mut p: Patch, mod_id: &str) -> Patch {
    if let Patch::Pattern(x) = &mut p {
        x.mod_id = Some(mod_id.to_string());
    }
    p
}

/// A mod that does not require gcore ships a patch whose explicit id is gcore's: its rung
/// keeps only its own hit, so gcore's patch gets no required edge.
#[test]
fn an_author_rung_on_a_decoy_id_skips_the_other_mods_hit() {
    let src = "a\nb\n";
    let decoy = owned_by(
        pat("gcore:b", "zzz", InsertPosition::After, "-- decoy"),
        "other",
    );
    let b = pat("gcore:b", "b", InsertPosition::At, "b\n-- B");
    let a = authored(
        pat("other:p", "b", InsertPosition::After, "-- A"),
        vec![Rung {
            position: Some(InsertPosition::After),
            ..within("gcore:b", "-- B")
        }],
        vec![],
    );
    let t = table(mods3(), vec![decoy, b, a], StackMode::Legacy);
    let prep = t.prepare();
    assert_eq!(prep.order().implicit_edges, [(0, 2)]);
    assert_eq!(run(&t, src).text, "a\nb\n-- A\n-- B\n");
}

/// A bare `within` that patches of two mods share: the rung keeps the hit of the mod it
/// requires, and is skipped when it requires neither.
#[test]
fn a_bare_within_shared_by_two_mods_keeps_only_the_required_hit() {
    let src = "a\nb\n";
    let theirs = owned_by(pat("shared", "zzz", InsertPosition::After, "-- O"), "other");
    let b = owned_by(pat("shared", "b", InsertPosition::At, "b\n-- B"), "gcore");
    let a = |id: &str| {
        authored(
            pat(id, "b", InsertPosition::After, "-- A"),
            vec![Rung {
                position: Some(InsertPosition::After),
                ..within("shared", "-- B")
            }],
            vec![],
        )
    };
    // a1 requires gcore but not other: only gcore's patch is a B.
    let t = table(
        mods3(),
        vec![theirs.clone(), b.clone(), a("a1:p")],
        StackMode::Legacy,
    );
    let prep = t.prepare();
    assert!(prep.report().invalid_rungs.is_empty());
    assert_eq!(prep.order().implicit_edges, [(1, 2)]);
    assert_eq!(run(&t, src).text, "a\nb\n-- B\n-- A\n");
    // a3 requires neither: the rung is skipped and A uses its own line.
    let mut mods = mods3();
    mods.push(meta("a3", &[], 4));
    let t = table(mods, vec![theirs, b, a("a3:p")], StackMode::Legacy);
    let prep = t.prepare();
    assert_eq!(prep.report().invalid_rungs.len(), 1);
    assert_eq!(prep.report().invalid_rungs[0].reason, "not_required");
    assert!(prep.order().implicit_edges.is_empty());
    assert_eq!(run(&t, src).text, "a\nb\n-- A\n-- B\n");
}

// ---- Line owners ----

fn touch(id: &str, pattern: &str, payload: &str) -> Patch {
    Patch::Regex(qm_core::patch::regex::RegexPatch {
        group: None,
        target: Target::Single(FILE.to_string()),
        pattern: pattern.to_string(),
        position: InsertPosition::At,
        root_capture: Some("$1".to_string()),
        payload: payload.to_string(),
        line_prepend: String::new(),
        times: None,
        verbose: false,
        id: Some(id.to_string()),
        name: None,
        description: None,
        requires: Vec::new(),
        priority: None,
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        anchors: Vec::new(),
        sites: Vec::new(),
        stack: None,
        mod_id: id.split(':').next().map(str::to_string),
        disabled: false,
        qm: Default::default(),
    })
}

#[test]
fn a_rung_follows_b_lines_another_patch_changed_inside() {
    // B has two places; C changes inside B's line at place 2; A's rung asks for place 2
    // (b_site = 1). The golden `rung_owner_touched(_v2)` pins the same on fixtures.
    let src = "mode = 1\nsize = 1\nmode = 2\nsize = 2\n";
    let b = pat(
        "gcore:b",
        "mode = *",
        InsertPosition::After,
        "bx = 1\nby = 2",
    );
    let c = touch("other:c", "mode = 2\nbx = (1)", "10");
    let rung = Rung {
        within: Some("gcore:b".to_string()),
        pattern: Some("bx*".to_string()),
        b_site: Some(1),
        ..Rung::default()
    };
    let a = authored(
        pat("a1:p", "bx = 1", InsertPosition::After, "-- A"),
        vec![rung],
        vec![],
    );
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        let mut t = table(mods3(), vec![b.clone(), c.clone(), a.clone()], mode);
        // Today: the changed line is C's, so place 2 has no `bx` line and A keeps its own.
        let today = run(&t, src);
        assert_eq!(
            today.text,
            "mode = 1\nbx = 1\n-- A\nby = 2\nsize = 1\nmode = 2\nbx = 10\nby = 2\nsize = 2\n",
            "{mode:?}"
        );
        let s = site0(&today, "a1:p");
        assert_eq!(s.rung, None, "{mode:?}");
        assert!(s.fallback.is_some(), "{mode:?}");
        // The line rules: the line is still B's, at its place 2.
        t.line_rules_v2 = true;
        let v2 = run(&t, src);
        assert_eq!(
            v2.text,
            "mode = 1\nbx = 1\nby = 2\nsize = 1\nmode = 2\nbx = 10\n-- A\nby = 2\nsize = 2\n",
            "{mode:?}"
        );
        assert_eq!(site0(&v2, "a1:p").rung, Some(0), "{mode:?}");
        // Owner and owner site survive C's edit; `record` and `site` are C's.
        let line = lines_of(&v2.text, "bx = 10")[0];
        let tag = v2.lines.get(line).unwrap();
        let c_record = v2
            .records
            .iter()
            .position(|r| r.patch_id == "other:c")
            .unwrap();
        assert_eq!((tag.record as usize, tag.site), (c_record, 0));
        assert_eq!((tag.owner, tag.owner_site), (0, 1));
    }
}

/// The owner and record of the only line `text` in a run.
fn owner_of(t: &TracedApply, text: &str) -> (u32, u32, u32) {
    let at = lines_of(&t.text, text);
    assert_eq!(at.len(), 1, "{text}: {}", t.text);
    let tag = t.lines.get(at[0]).unwrap();
    (tag.owner, tag.owner_site, tag.record)
}

#[test]
fn a_rung_within_b_finds_a_line_b_keeps_over_another_patchs_insert() {
    // A inserts `ins = 1`, B's `at` keeps it and adds a line, C asks
    // for `ins = 1` within B. The kept line is B's under both rule settings.
    let src = "a\nb\n";
    let a = pat("other:x", "a", InsertPosition::After, "ins = 1");
    let b = pat("gcore:b", "ins = 1", InsertPosition::At, "ins = 1\n-- B");
    let c = authored(
        pat("a1:p", "ins = 1", InsertPosition::After, "-- C"),
        vec![within("gcore:b", "ins = 1")],
        vec![],
    );
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        let mut texts = Vec::new();
        for rules in [false, true] {
            let mut t = table(mods3(), vec![a.clone(), b.clone(), c.clone()], mode);
            t.line_rules_v2 = rules;
            let r = run(&t, src);
            let s = site0(&r, "a1:p");
            assert_eq!(s.rung, Some(0), "{mode:?} rules {rules}");
            assert_eq!(
                s.anchored_on.as_deref(),
                Some("gcore:b"),
                "{mode:?} rules {rules}"
            );
            assert_eq!(s.fallback, None, "{mode:?} rules {rules}");
            // The keeper owns the line and wrote it last.
            let b_record = r
                .records
                .iter()
                .position(|x| x.patch_id == "gcore:b")
                .unwrap();
            assert_eq!(owner_of(&r, "ins = 1"), (1, 0, b_record as u32), "{mode:?}");
            texts.push(r.text);
        }
        if mode == StackMode::Legacy {
            assert_eq!(
                texts[0], texts[1],
                "Legacy output does not depend on the rules here"
            );
        }
    }
}

#[test]
fn a_touched_edit_keeps_the_owner_of_an_inserted_or_kept_line() {
    // A inserts `ins = 1`; D changes inside it. The line stays A's, `record` is D's.
    let src = "a\nb\n";
    let a = pat("other:x", "a", InsertPosition::After, "ins = 1");
    let d = touch("other:d", "ins = (1)", "2");
    let mut t = table(mods3(), vec![a.clone(), d.clone()], StackMode::Dependencies);
    t.line_rules_v2 = true;
    let r = run(&t, src);
    assert_eq!(r.text, "a\nins = 2\nb\n");
    assert_eq!(owner_of(&r, "ins = 2"), (0, 0, 1));

    // B's `at` keeps the line first: the line is B's, and stays B's after D's edit. C's rung
    // within B follows it with the rules on; with them off the line is D's.
    let b = pat("gcore:b", "ins = 1", InsertPosition::At, "ins = 1\n-- B");
    let c = authored(
        pat("a1:p", "ins = 2", InsertPosition::After, "-- C"),
        vec![within("gcore:b", "ins = 2")],
        vec![],
    );
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        for rules in [false, true] {
            let mut t = table(
                mods3(),
                vec![a.clone(), b.clone(), d.clone(), c.clone()],
                mode,
            );
            t.line_rules_v2 = rules;
            let r = run(&t, src);
            let d_record = r
                .records
                .iter()
                .position(|x| x.patch_id == "other:d")
                .unwrap();
            assert_eq!(
                owner_of(&r, "ins = 2"),
                (1, 0, d_record as u32),
                "{mode:?} {rules}"
            );
            let s = site0(&r, "a1:p");
            if rules {
                assert_eq!(s.rung, Some(0), "{mode:?}");
                assert_eq!(s.fallback, None, "{mode:?}");
            } else {
                assert_eq!(s.rung, None, "{mode:?}");
                assert!(s.fallback.is_some(), "{mode:?}");
            }
        }
    }
}

// ---- Regex rungs ----

fn rx(
    id: &str,
    pattern: &str,
    position: InsertPosition,
    root: Option<&str>,
    payload: &str,
) -> Patch {
    let mut p = touch(id, pattern, payload);
    if let Patch::Regex(x) = &mut p {
        x.position = position;
        x.root_capture = root.map(str::to_string);
        x.name = Some(format!("{id} name"));
    }
    p
}

fn within_b(b: &str) -> Rung {
    Rung {
        within: Some(b.to_string()),
        ..Rung::default()
    }
}

#[test]
fn a_regex_within_rung_follows_a_pattern_b_and_runs_after_it() {
    let src = "local cfg = {}\ncfg.speed = 1\nreturn cfg\n";
    let b = pat(
        "gcore:b",
        "cfg.speed = 1",
        InsertPosition::At,
        "if cfg.fast then\n  cfg.speed = 1\nend",
    );
    let plain = rx(
        "a1:r",
        r"cfg\.speed = (\d+)",
        InsertPosition::At,
        Some("$1"),
        "3",
    );
    // Without the rung the regex runs first (lower priority) and B loses its line.
    let today = run(
        &table(mods3(), vec![plain.clone(), b.clone()], StackMode::Legacy),
        src,
    );
    assert_eq!(today.text, "local cfg = {}\ncfg.speed = 3\nreturn cfg\n");
    assert_eq!(
        record(&today, "gcore:b").status,
        PatchOutcomeStatus::ZeroMatches
    );
    assert!(record(&today, "a1:r").anchoring.is_none());

    let a = authored(plain, vec![within_b("gcore:b")], vec![]);
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        let t = table(mods3(), vec![a.clone(), b.clone()], mode);
        let prep = t.prepare();
        assert!(
            prep.report().invalid_rungs.is_empty(),
            "{:?}",
            prep.report().invalid_rungs
        );
        // The rung's Required edge puts B first.
        assert_eq!(prep.order().implicit_edges, [(1, 0)], "{mode:?}");
        let r = run(&t, src);
        let ids: Vec<&str> = r.records.iter().map(|x| x.patch_id.as_str()).collect();
        assert_eq!(ids, ["gcore:b", "a1:r"]);
        assert_eq!(
            r.text, "local cfg = {}\nif cfg.fast then\n  cfg.speed = 3\nend\nreturn cfg\n",
            "{mode:?}"
        );
        let s = site0(&r, "a1:r");
        assert_eq!(s.rung, Some(0));
        assert_eq!(s.anchored_on.as_deref(), Some("gcore:b"));
        assert_eq!(record(&r, "a1:r").status, PatchOutcomeStatus::Applied);
    }
}

#[test]
fn a_within_rung_searches_b_lines_on_their_own() {
    // The first alternative starts on `x = 1` and runs into B's line, so a search of the
    // whole text never finds the match inside B; a search of B's lines alone does.
    let src = "x = 1\nz\n";
    let b = pat("gcore:b", "x = 1", InsertPosition::After, "y = 2");
    let a = rx(
        "a1:r",
        r"= 1\s+y = \d|y = \d|= 1",
        InsertPosition::At,
        None,
        "y = 9",
    );
    let today = run(
        &table(mods3(), vec![b.clone(), a.clone()], StackMode::Legacy),
        src,
    );
    assert_eq!(today.text, "x y = 9\nz\n");
    let t = table(
        mods3(),
        vec![b, authored(a, vec![within_b("gcore:b")], vec![])],
        StackMode::Legacy,
    );
    let r = run(&t, src);
    assert_eq!(r.text, "x = 1\ny = 9\nz\n");
    assert_eq!(site0(&r, "a1:r").rung, Some(0));
    assert_eq!(record(&r, "a1:r").matched_count, 1);
}

#[test]
fn a_regex_text_rung_runs_on_the_line_it_finds() {
    let src = "speed = 1\nfoo()\n";
    let b = pat("other:b", "foo()", InsertPosition::Before, "cfg.speed = 7");
    let a = rx("a1:r", r"speed = \d", InsertPosition::After, None, " -- A");
    let today = run(
        &table(mods3(), vec![b.clone(), a.clone()], StackMode::Legacy),
        src,
    );
    assert_eq!(today.text, "speed = 1 -- A\ncfg.speed = 7 -- A\nfoo()\n");
    let text = Rung {
        pattern: Some("cfg.speed = *".to_string()),
        ..Rung::default()
    };
    let t = table(
        mods3(),
        vec![b, authored(a, vec![text], vec![])],
        StackMode::Legacy,
    );
    let r = run(&t, src);
    assert_eq!(r.text, "speed = 1\ncfg.speed = 7 -- A\nfoo()\n");
    let s = site0(&r, "a1:r");
    assert_eq!((s.rung, s.anchored_on.as_deref()), (Some(0), Some("text")));
    // A text rung adds no order edge.
    assert!(t.prepare().order().implicit_edges.is_empty());
}

#[test]
fn a_regex_edge_rung_with_no_capture_inserts_its_payload_at_the_edge() {
    let src = "a\nb\n";
    let b = pat(
        "gcore:b",
        "a",
        InsertPosition::After,
        "if x then\n  y()\nend",
    );
    let a = rx("a1:r", "b", InsertPosition::Before, None, "-- costs $$5");
    let t = table(
        mods3(),
        vec![b, authored(a, vec![edge0("gcore:b", Edge::End)], vec![])],
        StackMode::Legacy,
    );
    let prep = t.prepare();
    assert!(
        prep.report().invalid_rungs.is_empty(),
        "{:?}",
        prep.report().invalid_rungs
    );
    assert_eq!(prep.order().implicit_edges, [(0, 1)]);
    let r = run(&t, src);
    // Whole lines, after B's last line; `$$` is a literal `$`; `b` is left alone.
    assert_eq!(r.text, "a\nif x then\n  y()\nend\n-- costs $5\nb\n");
    let s = site0(&r, "a1:r");
    assert_eq!(s.rung, Some(0));
    let start = edge0("gcore:b", Edge::Start);
    let a = rx("a1:r", "b", InsertPosition::After, None, "-- A");
    let t = table(
        mods3(),
        vec![
            pat(
                "gcore:b",
                "a",
                InsertPosition::After,
                "if x then\n  y()\nend",
            ),
            authored(a, vec![start], vec![]),
        ],
        StackMode::Legacy,
    );
    assert_eq!(run(&t, src).text, "a\n-- A\nif x then\n  y()\nend\nb\n");
}

#[test]
fn a_regex_edge_rung_that_needs_a_capture_is_invalid_and_the_site_falls_back() {
    let src = "a\nb\n";
    let b = pat("gcore:b", "a", InsertPosition::After, "if x then\nend");
    for plain in [
        // The payload reads a capture.
        rx("a1:r", "(b)", InsertPosition::After, None, " -- $1"),
        rx("a1:r", "(?P<w>b)", InsertPosition::After, None, " -- ${w}"),
        // An `at` replaces its match; an edge has none.
        rx("a1:r", "b", InsertPosition::At, None, "c"),
    ] {
        let a = authored(plain.clone(), vec![edge0("gcore:b", Edge::End)], vec![]);
        let t = table(mods3(), vec![b.clone(), a], StackMode::Legacy);
        let prep = t.prepare();
        let bad = &prep.report().invalid_rungs;
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].reason, "needs_capture");
        assert!(prep.order().implicit_edges.is_empty());
        let same = run(
            &table(mods3(), vec![b.clone(), plain], StackMode::Legacy),
            src,
        );
        let r = run(&t, src);
        assert_eq!(r.text, same.text);
        let s = site0(&r, "a1:r");
        assert_eq!(s.rung, None);
    }
    // A rung position other than the regex's own is not used either.
    let a = authored(
        rx("a1:r", "b", InsertPosition::After, None, " -- A"),
        vec![Rung {
            position: Some(InsertPosition::Before),
            ..within("gcore:b", "end")
        }],
        vec![],
    );
    let prep = table(mods3(), vec![b, a], StackMode::Legacy).prepare();
    assert_eq!(prep.report().invalid_rungs[0].reason, "regex_position");
}

#[test]
fn a_regex_reports_each_site_and_why_it_fell_back() {
    let src = "x = 1\nx = 2\n";
    let b = pat(
        "gcore:b",
        "x = 2",
        InsertPosition::At,
        "if ok then\n  x = 2\nend",
    );
    let a = authored(
        rx("a1:r", r"x = (\d)", InsertPosition::At, Some("$1"), "9"),
        vec![within_b("gcore:b")],
        vec![],
    );
    let r = run(&table(mods3(), vec![b, a], StackMode::Legacy), src);
    assert_eq!(r.text, "x = 9\nif ok then\n  x = 9\nend\n");
    let rec = record(&r, "a1:r");
    let sites = &rec.anchoring.as_ref().unwrap().sites;
    assert_eq!(sites.len(), 2);
    assert_eq!((sites[0].site, sites[0].rung), (0, None));
    let why = sites[0].fallback.as_deref().unwrap_or_default();
    assert!(why.contains("does not touch this line"), "{why}");
    assert_eq!((sites[1].site, sites[1].rung), (1, Some(0)));
    assert_eq!(sites[1].fallback, None);
    assert_eq!(rec.matched_count, 2);
    assert_eq!(rec.anchoring.as_ref().unwrap().source, "author");
}

#[test]
fn a_profile_rung_on_a_regex_is_used_and_b_off_falls_back() {
    let src = "local cfg = {}\ncfg.speed = 1\nreturn cfg\n";
    let b = pat(
        "gcore:b",
        "cfg.speed = 1",
        InsertPosition::At,
        "if cfg.fast then\n  cfg.speed = 1\nend",
    );
    let a = profiled(
        rx(
            "a1:r",
            r"cfg\.speed = (\d+)",
            InsertPosition::At,
            Some("$1"),
            "3",
        ),
        vec![within_b("gcore:b")],
    );
    let t = table(mods3(), vec![a.clone(), b.clone()], StackMode::Legacy);
    let r = run(&t, src);
    assert_eq!(
        r.text,
        "local cfg = {}\nif cfg.fast then\n  cfg.speed = 3\nend\nreturn cfg\n"
    );
    assert_eq!(
        record(&r, "a1:r").anchoring.as_ref().unwrap().source,
        "profile:fx_t"
    );
    // B turned off: the regex keeps its own match, and the record says why.
    let mut off = b;
    off.set_disabled(true);
    let r = run(&table(mods3(), vec![a, off], StackMode::Legacy), src);
    assert_eq!(r.text, "local cfg = {}\ncfg.speed = 3\nreturn cfg\n");
    let s = site0(&r, "a1:r");
    assert_eq!(s.rung, None);
    assert!(
        s.fallback
            .as_deref()
            .unwrap_or_default()
            .contains("turned off"),
        "{s:?}"
    );
}

#[test]
fn author_rungs_on_a_regex_are_read_from_qm_toml() {
    let text = r#"
[manifest]
version = "1.0.0"

[[patches]]
[patches.regex]
target = "test.lua"
pattern = 'b'
position = "after"
payload = ' -- A'
anchors = [{ within = "gcore:b", edge = "end", b_site = 0 }, { within = 5 }]
sites = [{ context = "abc" }]
"#;
    let file: qm_core::patch::PatchFile = toml::from_str(text).unwrap();
    let Patch::Regex(r) = &file.patches[0] else {
        panic!("a regex patch");
    };
    assert_eq!(r.anchors.len(), 2);
    assert!(matches!(&r.anchors[0], Lenient::Ok(x) if x.edge == Some(Edge::End)));
    assert!(matches!(&r.anchors[1], Lenient::Invalid { .. }));
    assert_eq!(r.sites.len(), 1);
    // The bad entry keeps its slot and is reported; the good one is used.
    let mut p = Patch::Regex(r.clone());
    p.set_metadata("a1".to_string(), "a1:r".to_string(), None);
    let b = pat("gcore:b", "a", InsertPosition::After, "if x then\nend");
    let t = table(mods3(), vec![b, p], StackMode::Legacy);
    let prep = t.prepare();
    let bad = &prep.report().invalid_rungs;
    assert_eq!(bad.len(), 1);
    assert_eq!((bad[0].reason.as_str(), bad[0].rung), ("malformed", 1));
    // A file with no rungs writes none back.
    let plain = r#"
[manifest]
version = "1.0.0"
[[patches]]
[patches.regex]
target = "t"
pattern = 'b'
position = "after"
payload = 'x'
"#;
    let plain: qm_core::patch::PatchFile = toml::from_str(plain).unwrap();
    let json = serde_json::to_value(&plain.patches[0]).unwrap();
    assert!(json["regex"].get("anchors").is_none() && json["regex"].get("sites").is_none());
}

/// A regex insert (no root capture) of `payload` at `position` of `pattern`.
fn regex_insert(id: &str, pattern: &str, position: InsertPosition, payload: &str) -> Patch {
    let Patch::Regex(mut r) = touch(id, pattern, payload) else {
        unreachable!()
    };
    r.position = position;
    r.root_capture = None;
    Patch::Regex(r)
}

#[test]
fn legacy_coverage_steps_past_a_regex_block() {
    // Q inserts `s.q` after `s.x`; R's regex inserts `s.r` next to it (after Q's line, or
    // before `s.y`); P inserts `s.p` after `s.r`; A asks for `s.p = 1` within P. P's block
    // hangs on R's line, R's block on Q's (the line above it), and Q's on `s.x`, A's own
    // line: the rung resolves in Legacy.
    let src = "local s = {}\ns.x = 1\ns.y = 2\nreturn s\n";
    let q = pat("other:q", "s.x = 1", InsertPosition::After, "s.q = 1");
    let p = pat("gcore:p", "s.r = 1", InsertPosition::After, "s.p = 1");
    let a = authored(
        pat("a1:a", "s.x = 1", InsertPosition::After, "s.a = 1"),
        vec![within("gcore:p", "s.p = 1")],
        vec![],
    );
    for r in [
        regex_insert("other:r", r"s\.q = 1\n", InsertPosition::After, "s.r = 1\n"),
        regex_insert("other:r", r"s\.y = 2", InsertPosition::Before, "s.r = 1\n"),
    ] {
        let t = table(
            mods3(),
            vec![q.clone(), r, p.clone(), a.clone()],
            StackMode::Legacy,
        );
        let out = run(&t, src);
        let s = site0(&out, "a1:a");
        assert_eq!(s.rung, Some(0), "{:?}", s.fallback);
        assert_eq!(s.anchored_on.as_deref(), Some("gcore:p"));
        assert_eq!(s.fallback, None);
        assert_eq!(
            out.text,
            "local s = {}\ns.x = 1\ns.q = 1\ns.r = 1\ns.p = 1\ns.a = 1\ns.y = 2\nreturn s\n"
        );
    }
}
