//! Edits mode (D46, D47): the normalization table and the engine runs.
use super::*;
use crate::handshake::{LaunchConfig, PatchExecutionRecord, PatchOutcomeStatus, StackMode};
use crate::lenient::Lenient;
use crate::patch::parity::{check_dll_parity, check_linemap, check_parity};
use crate::patch::plan::ModMeta;
use crate::patch::table::PatchTable;
use crate::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use std::path::PathBuf;

const X: &str = "        player.deployedTroops[i].targetx = player.deployedTroops[i].x";
const Y: &str = "        player.deployedTroops[i].targety = player.deployedTroops[i].y";
const IF: &str = "        if(spamTimer <= 0) then ";

// --- normalize ----------------------------------------------------------------------------

// --- the engine ---------------------------------------------------------------------------

const FILE: &str = "includes/halt.lua";

fn halt_src() -> String {
    format!("function halt()\n  for i = 1, n do\n{X}\n{Y}\n{IF}\n          spam()\n        end\n  end\nend\n")
}

fn gcore_at(apply_as: Option<ApplyAs>) -> Patch {
    let pattern = format!("{X}\n{Y}\n{IF}\n");
    let payload = format!(
        "{X}\n{Y}\n        player.deployedTroops[i]._pfGoalX = nil\n        player.deployedTroops[i]._savedOrderX = nil\n{IF}\n"
    );
    pattern_patch(
        "gcore:halt:16",
        InsertPosition::At,
        &pattern,
        &payload,
        apply_as,
    )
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

/// A table of `patches` (with priorities); `tactical_overhaul` requires `gcore`.
fn table(patches: Vec<(Patch, i32)>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert(FILE.to_string());
    for (p, prio) in patches {
        let m = p.mod_id().unwrap_or("x").to_string();
        t.patches
            .push((p, prio, PathBuf::from(format!("{m}/qm.toml"))));
    }
    t.mods = vec![
        ModMeta {
            id: "gcore".to_string(),
            folder: "GCore".to_string(),
            manifest_ok: true,
            ..ModMeta::default()
        },
        ModMeta {
            id: "tactical_overhaul".to_string(),
            folder: "TacticalOverhaul".to_string(),
            manifest_ok: true,
            loader_index: 1,
            requires: ["gcore".to_string()].into(),
            load_after: ["gcore".to_string()].into(),
            ..ModMeta::default()
        },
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

fn trimmed(text: &str) -> Vec<&str> {
    text.lines().map(str::trim).collect()
}

/// Kept lines keep the game's bytes; new lines get the literal bytes (the match's indent in
/// front of the payload line). The trimmed lines are the literal run's.
#[test]
fn edits_mode_keeps_vanilla_bytes_and_literal_new_lines() {
    let src = halt_src();
    let literal = table(vec![(gcore_at(None), 5)], StackMode::Legacy);
    let (lit, _) = run(&literal, &src);
    let edits = table(vec![(gcore_at(Some(ApplyAs::Edits)), 5)], StackMode::Legacy);
    let (text, records) = run(&edits, &src);
    assert_eq!(trimmed(&text), trimmed(&lit));
    let want = format!(
        "function halt()\n  for i = 1, n do\n{X}\n{Y}\n                player.deployedTroops[i]._pfGoalX = nil\n                player.deployedTroops[i]._savedOrderX = nil\n{IF}\n          spam()\n        end\n  end\nend\n"
    );
    assert_eq!(text, want);
    // Literal re-emits the kept lines with the indent twice.
    assert!(lit.contains(&format!("        {X}\n")), "{lit}");
    let r = &records[0];
    assert_eq!(
        (r.status, r.matched_count),
        (PatchOutcomeStatus::Applied, 1)
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert_eq!(r.regions.len(), 1, "{:?}", r.regions);
}
