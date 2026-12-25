//! Patch-level `requires` (plan 2e Phase D, D64, Task 27): a patch whose required patch of
//! the same file did not apply there is skipped, and the required patch runs first. A
//! required patch of another file is judged by the table only (loaded and on), with a
//! warning and never a skip, so the DLL, which patches each file as it loads, and the
//! simulation agree.
use super::*;
use crate::handshake::LaunchConfig;
use crate::patch::parity::{check_dll_parity, check_linemap, check_parity};
use crate::patch::{InsertPosition, PatternPatch};
use crate::prepare::simulate_buffer;

const A: &str = "includes/a.lua";
const B: &str = "includes/b.lua";
const A_SRC: &str = "local cfg = {}\ncfg.speed = 1\ncfg.armor = 2\nreturn cfg\n";

/// A pattern patch `mod_id:id` on `file`.
fn pat(
    mod_id: &str,
    id: &str,
    file: &str,
    pattern: &str,
    position: InsertPosition,
    payload: &str,
) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position,
        target: Target::Single(file.to_string()),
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
        mod_id: Some(mod_id.to_string()),
        disabled: false,
        qm: Default::default(),
    })
}

fn requiring(mut p: Patch, names: &[&str]) -> Patch {
    if let Patch::Pattern(x) = &mut p {
        x.requires = names.iter().map(|n| n.to_string()).collect();
    }
    p
}

/// A base whose line is not in the file.
fn broken_base() -> Patch {
    pat(
        "core",
        "base",
        A,
        "cfg.nothing = 0",
        InsertPosition::At,
        "cfg.speed = 5",
    )
}

/// addon:follow adds a line after `cfg.armor = 2`; it matches without core:base.
fn follow(requires: &[&str]) -> Patch {
    let p = pat(
        "addon",
        "follow",
        A,
        "cfg.armor = 2",
        InsertPosition::After,
        "cfg.extra = true",
    );
    requiring(p, requires)
}

/// Patches with priorities in the order given, so the first one sorts first.
fn table(patches: Vec<Patch>) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert(A.to_string());
    t.targets.insert(B.to_string());
    for (i, p) in patches.into_iter().enumerate() {
        let folder = p.mod_id().unwrap_or("m").to_string();
        t.patches.push((
            p,
            10 * (i as i32 + 1),
            PathBuf::from(folder).join("qm.toml"),
        ));
    }
    t
}

/// The simulation of `file`, after checking every entry point, the DLL and the line map.
fn run(t: &PatchTable, file: &str, src: &str) -> TracedApply {
    check_parity(t, file, src).unwrap_or_else(|e| panic!("parity: {e}"));
    check_dll_parity(t, file, src, &LaunchConfig::default())
        .unwrap_or_else(|e| panic!("DLL parity: {e}"));
    check_linemap(t, &LaunchConfig::default(), file, src)
        .unwrap_or_else(|e| panic!("line map: {e}"));
    let prep = t.prepare();
    simulate_buffer(t, &prep, &LaunchConfig::default(), file, src)
        .unwrap()
        .1
}

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}: {:#?}", t.records))
}

#[test]
fn a_failed_required_patch_skips_the_patch_and_what_needs_it() {
    let third = requiring(
        pat(
            "addon",
            "third",
            A,
            "return cfg",
            InsertPosition::Before,
            "cfg.third = 3",
        ),
        &["addon:follow"],
    );
    let t = table(vec![broken_base(), follow(&["core:base"]), third]);
    let r = run(&t, A, A_SRC);
    assert_eq!(record(&r, "base").status, PatchOutcomeStatus::ZeroMatches);
    let f = record(&r, "follow");
    assert_eq!(
        (f.status, f.matched_count),
        (PatchOutcomeStatus::SkippedByPolicy, 0)
    );
    assert_eq!(
        f.warnings,
        ["needs_patch:core:base: needs 'core:base', which did not apply"]
    );
    assert!(skipped_for_requirement(f));
    let third = record(&r, "third");
    assert_eq!(third.status, PatchOutcomeStatus::SkippedByPolicy);
    assert_eq!(
        third.warnings,
        ["needs_patch:addon:follow: needs 'addon:follow', which did not apply"]
    );
    assert_eq!(r.text, A_SRC, "nothing applied");
    assert!(!skipped_for_requirement(record(&r, "base")));
}
