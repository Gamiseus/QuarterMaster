//! Split windows (D48), `at` stacking and `at` rungs in edits mode (Task 20).
use super::*;
use crate::handshake::{LaunchConfig, PatchExecutionRecord, PatchOutcomeStatus, StackMode};
use crate::lenient::Lenient;
use crate::patch::parity::{check_dll_parity, check_linemap, check_parity};
use crate::patch::plan::ModMeta;
use crate::patch::table::PatchTable;
use crate::patch::{OnFailurePolicy, Patch};
use std::path::PathBuf;

// --- find_split_windows ---------------------------------------------------------------------

// --- the engine -----------------------------------------------------------------------------

const FILE: &str = "includes/split.lua";
const X: &str = "        player.deployedTroops[i].targetx = player.deployedTroops[i].x";
const Y: &str = "        player.deployedTroops[i].targety = player.deployedTroops[i].y";
const IF: &str = "        if(spamTimer <= 0) then";

fn halt_src() -> String {
    format!("function halt()\n  for i = 1, n do\n{X}\n{Y}\n{IF}\n          spam()\n        end\n  end\nend\n")
}

fn pattern_patch(
    id: &str,
    position: InsertPosition,
    pattern: &str,
    payload: &str,
    apply_as: Option<ApplyAs>,
) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: pattern.to_string(),
        position,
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
        apply_as: apply_as.map(Lenient::Ok),
        mod_id: id.split(':').next().map(str::to_string),
        disabled: false,
        qm: Default::default(),
    })
}

/// GCore #16 (D47: Keep, Keep, Insert 3, Keep).
fn gcore_at(apply_as: Option<ApplyAs>) -> Patch {
    let new = "        player.deployedTroops[i]._pfGoalX = nil\n        player.deployedTroops[i]._savedOrderX = nil\n        player.deployedTroops[i]._savedOrderY = nil\n";
    pattern_patch(
        "gcore:halt:16",
        InsertPosition::At,
        &format!("{X}\n{Y}\n{IF}\n"),
        &format!("{X}\n{Y}\n{new}{IF}\n"),
        apply_as,
    )
}

/// TO #6: two lines after `targety`.
fn to_after() -> Patch {
    pattern_patch(
        "tactical_overhaul:halt:6",
        InsertPosition::After,
        Y.trim(),
        "        player.deployedTroops[i]._inCombatReaction = nil\n        player.deployedTroops[i].combatHaltTimer = 0\n",
        None,
    )
}

/// A table of `patches` (with priorities: lower runs first); `tactical_overhaul` requires
/// `gcore`.
fn table(patches: Vec<(Patch, i32)>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert(FILE.to_string());
    for (p, prio) in patches {
        let m = p.mod_id().unwrap_or("x").to_string();
        t.patches
            .push((p, prio, PathBuf::from(format!("{m}/qm.toml"))));
    }
    let meta = |id: &str, ix: u32, requires: &[&str]| ModMeta {
        id: id.to_string(),
        folder: id.to_string(),
        manifest_ok: true,
        loader_index: ix,
        requires: requires.iter().map(|s| s.to_string()).collect(),
        load_after: requires.iter().map(|s| s.to_string()).collect(),
        ..ModMeta::default()
    };
    t.mods = vec![
        meta("gcore", 0, &[]),
        meta("tactical_overhaul", 1, &["gcore"]),
        meta("bmod", 2, &[]),
        meta("cmod", 3, &[]),
        meta("amod", 4, &["bmod"]),
    ];
    t.stack_mode = mode;
    t
}

/// The text and records of `src`, after checking that every entry point, the DLL and the
/// line map agree.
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

fn pos(text: &str, needle: &str) -> usize {
    text.find(needle)
        .unwrap_or_else(|| panic!("{needle} not in {text}"))
}

/// §10.1 in both orders and both modes: in edits mode GCore's Halt patch always applies,
/// its kept lines stay as the game wrote them, and Dependencies puts GCore's block above TO's.
#[test]
fn the_halt_pair_applies_in_either_order() {
    let src = halt_src();
    for (gcore_prio, to_prio) in [(5, 50), (50, 5)] {
        for mode in [StackMode::Legacy, StackMode::Dependencies] {
            let t = table(
                vec![
                    (gcore_at(Some(ApplyAs::Edits)), gcore_prio),
                    (to_after(), to_prio),
                ],
                mode,
            );
            let (text, records) = run(&t, &src);
            let what = format!("gcore {gcore_prio}, {mode:?}");
            for r in &records {
                assert_eq!(
                    (r.status, r.matched_count),
                    (PatchOutcomeStatus::Applied, 1),
                    "{what}: {}",
                    r.patch_id
                );
                assert!(r.warnings.is_empty(), "{what}: {:?}", r.warnings);
            }
            assert!(text.contains(&format!("{X}\n{Y}\n")), "{what}: {text}");
            assert_eq!(text.matches("targetx").count(), 1, "{what}: {text}");
            let (gcore, to) = (pos(&text, "_savedOrderY"), pos(&text, "_inCombatReaction"));
            assert!(pos(&text, Y) < gcore && pos(&text, Y) < to, "{what}");
            assert!(gcore < pos(&text, IF) && to < pos(&text, IF), "{what}");
            // Legacy: the newer block next to the line. Dependencies: GCore above TO.
            let gcore_above = match mode {
                StackMode::Legacy => gcore_prio > to_prio,
                _ => true,
            };
            assert_eq!(gcore < to, gcore_above, "{what}: {text}");
        }
    }
    // TO first: GCore's three lines go right after `targety`, above TO's lines, and the
    // `if` stays below both.
    let t = table(
        vec![(gcore_at(Some(ApplyAs::Edits)), 50), (to_after(), 5)],
        StackMode::Dependencies,
    );
    let (text, records) = run(&t, &src);
    let want = format!(
        "{Y}\n                player.deployedTroops[i]._pfGoalX = nil\n                player.deployedTroops[i]._savedOrderX = nil\n                player.deployedTroops[i]._savedOrderY = nil\n                player.deployedTroops[i]._inCombatReaction = nil\n                player.deployedTroops[i].combatHaltTimer = 0\n{IF}\n"
    );
    assert!(text.contains(&want), "{text}");
    assert!(record(&records, "gcore:halt:16").stack_moves.is_empty());
}

// --- rungs on an edits-mode `at` (§4.7) -----------------------------------------------------
