//! Stacking at shared lines.
//!
//! The stack orders on a fixture case in all three modes.

use crate::common::{self, vanilla_files, DIRECTIVES};

use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, StackMode, StackMove, StackReason};
use qm_core::patch::linemap::Side;
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::prepare::simulate_buffer;

/// The mode a case's plan sets: only a case named `*_deps` or `*_load_order` sets one.
fn case_mode(case: &str) -> StackMode {
    if case.ends_with("_deps") {
        StackMode::Dependencies
    } else if case.ends_with("_load_order") {
        StackMode::LoadOrder
    } else {
        StackMode::Legacy
    }
}

fn load_case(case: &str, mode: StackMode) -> PatchTable {
    let mut table = common::load_case(case);
    assert_eq!(
        table.stack_mode,
        case_mode(case),
        "{case}: a fixture plan sets stacking only in a case named *_deps or *_load_order"
    );
    table.stack_mode = mode;
    table
}

/// The DLL's buffer path, traced (the simulation's path).
fn run_case(case: &str, mode: StackMode, file: &str) -> (PatchTable, TracedApply) {
    let table = load_case(case, mode);
    run_table(table, file)
}

fn run_table(table: PatchTable, file: &str) -> (PatchTable, TracedApply) {
    let files = vanilla_files();
    let src = files.get(file).expect("fixture file");
    let prep = table.prepare();
    let (_, t) = simulate_buffer(&table, &prep, &LaunchConfig::default(), file, src).unwrap();
    (table, t)
}

/// The 0-based lines of `t` whose trimmed text is `text`.
fn lines_of(t: &TracedApply, text: &str) -> Vec<usize> {
    t.text
        .lines()
        .enumerate()
        .filter(|(_, l)| l.trim() == text)
        .map(|(i, _)| i)
        .collect()
}

/// The mod ids of the chain on `side` of `line`.
fn chain_at(table: &PatchTable, t: &TracedApply, line: usize, side: Side) -> Vec<String> {
    t.lines
        .chain(line, side)
        .iter()
        .map(|c| table.mods[c.mod_ix as usize].id.clone())
        .collect()
}

/// The chain of the only line whose text is `text`.
fn chain_of(table: &PatchTable, t: &TracedApply, text: &str, side: Side) -> Vec<String> {
    let lines = lines_of(t, text);
    assert_eq!(lines.len(), 1, "{text}: {lines:?}");
    chain_at(table, t, lines[0], side)
}

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}"))
}

#[test]
fn directives_stack_in_all_three_modes() {
    let want: [(StackMode, [&str; 5]); 3] = [
        (
            StackMode::Legacy,
            [
                "g_dumper",
                "tactical_overhaul",
                "g_special_events",
                "gmenu",
                "gcore",
            ],
        ),
        (
            StackMode::Dependencies,
            [
                "gcore",
                "gmenu",
                "g_dumper",
                "tactical_overhaul",
                "g_special_events",
            ],
        ),
        (
            StackMode::LoadOrder,
            [
                "gcore",
                "gmenu",
                "g_special_events",
                "tactical_overhaul",
                "g_dumper",
            ],
        ),
    ];
    for (mode, order) in want {
        let (table, t) = run_case("directives_stack", mode, "main.lua");
        assert_eq!(
            chain_of(&table, &t, DIRECTIVES, Side::After),
            order,
            "{mode:?}"
        );
        assert!(chain_of(&table, &t, DIRECTIVES, Side::Before).is_empty());
    }

    // The moves Dependencies reports.
    let (_, t) = run_case("directives_stack", StackMode::Dependencies, "main.lua");
    let moves = |id: &str| record(&t, id).stack_moves.clone();
    assert!(
        moves("gcore:main_lua:11").is_empty(),
        "first, nothing to move past"
    );
    let gmenu = moves("gmenu:main_lua:3");
    assert_eq!(gmenu.len(), 1);
    assert_eq!(
        (gmenu[0].legacy_slot, gmenu[0].slot, gmenu[0].side),
        (0, 1, Side::After)
    );
    assert_eq!(
        gmenu[0].reason,
        StackReason::BelowDependency { of: "gcore".into() }
    );
    let to = moves("tactical_overhaul:main_lua:2");
    assert_eq!(to.len(), 1);
    assert_eq!(
        to[0],
        StackMove {
            site: 0,
            anchor_line: to[0].anchor_line,
            side: Side::After,
            legacy_slot: 0,
            slot: 2,
            reason: StackReason::BelowDependency { of: "gmenu".into() },
            below: Some("gmenu:main_lua:3".into()),
            above: Some("g_special_events:main_lua:6".into()),
            overridden: Vec::new(),
        }
    );
    let dumper = moves("g_dumper:main_lua:2");
    assert_eq!((dumper[0].slot, dumper[0].legacy_slot), (2, 0));
    assert_eq!(
        dumper[0].above.as_deref(),
        Some("tactical_overhaul:main_lua:2")
    );

    // LoadOrder reports its own reason; Legacy reports nothing.
    let (_, t) = run_case("directives_stack", StackMode::LoadOrder, "main.lua");
    let dumper = &record(&t, "g_dumper:main_lua:2").stack_moves;
    assert_eq!(dumper[0].reason, StackReason::LoadOrder);
    assert_eq!(
        (dumper[0].slot, dumper[0].below.as_deref()),
        (4, Some("tactical_overhaul:main_lua:2"))
    );
    let (_, t) = run_case("directives_stack", StackMode::Legacy, "main.lua");
    assert!(t.records.iter().all(|r| r.stack_moves.is_empty()));
}
