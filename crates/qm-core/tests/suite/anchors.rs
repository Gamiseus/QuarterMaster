//! Rungs, ladders and required order.
//!
//! Every run is checked against the other entry points and the DLL's `dll_transform`.

use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, StackMode};
use qm_core::lenient::Lenient;
use qm_core::patch::anchor::{Edge, Rung, SiteKey};
use qm_core::patch::parity::{check_dll_parity, check_linemap, check_parity};
use qm_core::patch::plan::ModMeta;
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use qm_core::prepare::simulate_buffer;
use std::path::PathBuf;

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}: {:#?}", t.records))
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

fn edge(b: &str, e: Edge) -> Rung {
    Rung {
        within: Some(b.to_string()),
        edge: Some(e),
        ..Rung::default()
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
