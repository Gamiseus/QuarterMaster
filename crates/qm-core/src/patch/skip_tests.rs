//! Per-edit choices (D49, Task 21): a skipped edit of an `at` patch does not run, and its lines
//! match the game's text or the kept patch's lines at the patch's own places.
use super::*;
use crate::handshake::{LaunchConfig, PatchExecutionRecord, PatchOutcomeStatus, StackMode};
use crate::patch::parity::{check_dll_parity, check_linemap, check_parity};
use crate::patch::plan::{HunkSkip, ModMeta};
use crate::patch::table::PatchTable;
use crate::patch::{OnFailurePolicy, Patch};
use std::path::PathBuf;

const FILE: &str = "includes/skip.lua";

fn src() -> String {
    "function f()\n  local a = 1\n  local b = 2\n  local c = 3\nend\n".to_string()
}

fn at_patch(id: &str, pattern: &str, payload: &str) -> PatternPatch {
    PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position: InsertPosition::At,
        target: Target::Single(FILE.to_string()),
        payload: payload.to_string(),
        match_indent: true,
        times: None,
        overwrite: false,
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
        apply_as: None,
        mod_id: id.split(':').next().map(str::to_string),
        disabled: false,
        qm: Default::default(),
    }
}

/// A's change: `b` becomes 20, and `d` goes below `c` (Keep, Change, Keep, Insert).
fn a_patch() -> PatternPatch {
    at_patch(
        "amod:skip:1",
        "local a = 1\nlocal b = 2\nlocal c = 3",
        "local a = 1\nlocal b = 20\nlocal c = 3\nlocal d = 4",
    )
}

/// B's change: `b` becomes 200, and `e` goes below `c` (Change, Keep, Insert).
fn b_patch() -> PatternPatch {
    at_patch(
        "bmod:skip:1",
        "local b = 2\nlocal c = 3",
        "local b = 200\nlocal c = 3\nlocal e = 5",
    )
}

/// `p` with edit `ordinal` skipped and edits mode on, as the plan sets them.
fn skipping(mut p: PatternPatch, ordinal: u32, keep: Option<&str>) -> PatternPatch {
    let h = p.normalized().expect("normalizes");
    let (_, hunk) = edits::edit_hunks(&h)
        .find(|(o, _)| *o == ordinal)
        .expect("the edit");
    p.qm.skip_hunks.push(HunkSkip {
        ordinal,
        vanilla: edits::hunk_vanilla(&p.pattern, hunk),
        keep: keep.map(str::to_string),
    });
    p.qm.apply_as = Some(ApplyAs::Edits);
    p
}

/// A table of `patches` in order (each one's priority is its place).
fn table(patches: Vec<PatternPatch>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert(FILE.to_string());
    for (i, p) in patches.into_iter().enumerate() {
        let m = p.mod_id.clone().unwrap_or_default();
        let prio = i32::try_from(i).expect("small") * 10;
        t.patches.push((
            Patch::Pattern(p),
            prio,
            PathBuf::from(format!("{m}/qm.toml")),
        ));
    }
    let meta = |id: &str, ix: u32| ModMeta {
        id: id.to_string(),
        folder: id.to_string(),
        manifest_ok: true,
        loader_index: ix,
        ..ModMeta::default()
    };
    t.mods = vec![meta("amod", 0), meta("bmod", 1), meta("cmod", 2)];
    t.stack_mode = mode;
    t
}

fn run(t: &PatchTable, src: &str) -> (String, Vec<PatchExecutionRecord>) {
    check_parity(t, FILE, src).unwrap_or_else(|e| panic!("parity: {e}"));
    check_dll_parity(t, FILE, src, &LaunchConfig::default())
        .unwrap_or_else(|e| panic!("DLL parity: {e}"));
    check_linemap(t, &LaunchConfig::default(), FILE, src)
        .unwrap_or_else(|e| panic!("line map: {e}"));
    let (text, _, records) = t.apply_patches_offline(FILE, src).expect("no abort");
    (text, records)
}

fn record<'a>(records: &'a [PatchExecutionRecord], id: &str) -> &'a PatchExecutionRecord {
    records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record for {id}"))
}

fn applied(records: &[PatchExecutionRecord], id: &str) -> bool {
    let r = record(records, id);
    r.status == PatchOutcomeStatus::Applied && r.matched_count == 1
}

/// Keep A and Keep B, in both orders and in Legacy and Dependencies: the kept change is the
/// only one on `b`, and both patches' other edits apply.
#[test]
fn keep_a_and_keep_b_in_both_orders() {
    for mode in [StackMode::Legacy, StackMode::Dependencies] {
        for a_first in [true, false] {
            for keep_a in [true, false] {
                let (a, b) = if keep_a {
                    (a_patch(), skipping(b_patch(), 0, Some("amod:skip:1")))
                } else {
                    (skipping(a_patch(), 0, Some("bmod:skip:1")), b_patch())
                };
                let patches = if a_first { vec![a, b] } else { vec![b, a] };
                let t = table(patches, mode);
                let (text, records) = run(&t, &src());
                let what = format!("{mode:?}, a first {a_first}, keep a {keep_a}: {text}");
                assert!(applied(&records, "amod:skip:1"), "{what}");
                assert!(applied(&records, "bmod:skip:1"), "{what}");
                let (kept, gone) = if keep_a {
                    ("local b = 20\n", "local b = 200")
                } else {
                    ("local b = 200\n", "local b = 20\n")
                };
                assert_eq!(text.matches(kept).count(), 1, "{what}");
                assert!(!text.contains(gone), "{what}");
                assert!(!text.contains("local b = 2\n"), "{what}");
                assert!(
                    text.contains("local d = 4") && text.contains("local e = 5"),
                    "{what}"
                );
                assert_eq!(text.matches("local a = 1").count(), 1, "{what}");
                assert_eq!(text.matches("local c = 3").count(), 1, "{what}");
                // The skipped patch says so.
                let skipper = if keep_a { "bmod:skip:1" } else { "amod:skip:1" };
                let w = &record(&records, skipper).warnings;
                assert!(
                    w.iter()
                        .any(|w| w
                            .starts_with("hunk_skipped:0: the change to 'local b = 2' is skipped")),
                    "{what}: {w:?}"
                );
            }
        }
    }
}
