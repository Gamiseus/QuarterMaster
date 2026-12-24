//! Stacking at shared lines.
//!
//! The stack orders on the fixture cases in all three modes, the slot rule's edge cases on
//! small tables (same-mod blocks, mutual deps, after L vs before L+1, nested code, the guard),
//! and parity in every mode. Legacy, the default, keeps today's bytes (the goldens hold it).

use crate::common;
#[allow(unused_imports)]
use crate::common::{case_names, copy_tree, fixtures, read_tree, vanilla_files, DIRECTIVES};

use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, StackMode, StackMove, StackReason};
use qm_core::patch::copy::{CopyPatch, CopyPosition};
use qm_core::patch::linemap::Side;
use qm_core::patch::parity::{check_dll_parity, check_linemap, check_parity};
use qm_core::patch::plan::ModMeta;
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use qm_core::prepare::simulate_buffer;
use std::path::{Path, PathBuf};

const MODES: [StackMode; 3] = [
    StackMode::Legacy,
    StackMode::Dependencies,
    StackMode::LoadOrder,
];

fn load_mods(mods: &Path) -> PatchTable {
    let table = PatchTable::load(mods).unwrap_or_else(|e| panic!("load failed: {e:#}"));
    assert!(table.load_errors.is_empty(), "{:#?}", table.load_errors);
    table
}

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
    run_table(table, case, file)
}

fn run_table(table: PatchTable, case: &str, file: &str) -> (PatchTable, TracedApply) {
    let files = vanilla_files(case);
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

#[test]
fn love_load_stacks_by_dependency() {
    // GDumper runs before GMenu (its `before` rule); Dependencies still puts GMenu between.
    for (mode, after) in [
        (StackMode::Legacy, ["gmenu", "g_dumper", "gcore"]),
        (StackMode::Dependencies, ["gcore", "gmenu", "g_dumper"]),
        (StackMode::LoadOrder, ["gcore", "g_dumper", "gmenu"]),
    ] {
        let (table, t) = run_case("love_load", mode, "main.lua");
        assert_eq!(
            chain_of(&table, &t, "function love.load()", Side::After),
            after,
            "{mode:?}"
        );
        // GCore #17 (before) is a separate chain.
        assert_eq!(
            chain_of(&table, &t, "function love.load()", Side::Before),
            ["gcore"],
            "{mode:?}"
        );
    }
}

#[test]
fn borderless_sites_stack_per_site() {
    for (mode, want) in [
        (StackMode::Legacy, ["tactical_overhaul", "gcore"]),
        (StackMode::Dependencies, ["gcore", "tactical_overhaul"]),
        (StackMode::LoadOrder, ["gcore", "tactical_overhaul"]),
    ] {
        let (table, t) = run_case("borderless_sites", mode, "includes/urb_engine.lua");
        let mut sites = 0;
        for text in ["player.borderLess = 0", "print(\"patching for 0.5.1\")"] {
            for line in lines_of(&t, text) {
                assert_eq!(
                    chain_at(&table, &t, line, Side::After),
                    want,
                    "{mode:?} {text} at {line}"
                );
                sites += 1;
            }
        }
        assert!(sites >= 4, "{sites} sites");
    }
}

#[test]
fn before_stacks_and_their_inversion() {
    let music = "function op_musicButton()";
    // GCore first: before keeps [GCore, TO] in every mode.
    for mode in MODES {
        let (table, t) = run_case("before_stack", mode, "includes/urb_engine.lua");
        assert_eq!(
            chain_of(&table, &t, music, Side::Before),
            ["gcore", "tactical_overhaul"],
            "{mode:?}"
        );
        assert!(
            t.records.iter().all(|r| r.stack_moves.is_empty()),
            "{mode:?}"
        );
    }
    // TO first (priority inversion): only Dependencies puts GCore above TO.
    for (mode, want) in [
        (StackMode::Legacy, ["tactical_overhaul", "gcore"]),
        (StackMode::Dependencies, ["gcore", "tactical_overhaul"]),
        (StackMode::LoadOrder, ["tactical_overhaul", "gcore"]),
    ] {
        let mut table = load_case("before_stack_inverted", mode);
        // TO loads after GCore, so its patches run after GCore's; taken away here, as for
        // patches with a priority of their own.
        assert_eq!(table.patches[table.ordered().order[0]].0.mod_id(), Some("gcore"));
        for (p, _, _) in &mut table.patches {
            p.extra_mut().after_mods.clear();
        }
        let (table, t) = run_table(table, "before_stack_inverted", "includes/urb_engine.lua");
        assert_eq!(chain_of(&table, &t, music, Side::Before), want, "{mode:?}");
        let moves = &record(&t, "gcore:includes_urb_engine_lua:33").stack_moves;
        if mode == StackMode::Dependencies {
            assert_eq!(moves.len(), 1);
            assert_eq!((moves[0].legacy_slot, moves[0].slot), (1, 0));
            assert_eq!(
                moves[0].reason,
                StackReason::AboveDependent {
                    of: "tactical_overhaul".into()
                }
            );
            assert_eq!(
                moves[0].above.as_deref(),
                Some("tactical_overhaul:includes_urb_engine_lua:11")
            );
        } else {
            assert!(moves.is_empty(), "{mode:?}");
        }
    }
}

#[test]
fn a_copy_keeps_the_order_of_its_sources() {
    use CopyPosition::{Append, Prepend};
    for (position, want) in [
        (Prepend, "one\ntwo\nthree\ngame\n"),
        (Append, "game\n\none\ntwo\nthree"),
    ] {
        let mut patch: qm_core::patch::Patch = serde_json::from_value(serde_json::json!({
            "copy": {"target": "x.lua", "position": position, "payload": "three"}
        }))
        .unwrap();
        if let qm_core::patch::Patch::Copy(c) = &mut patch {
            c.contents = vec!["one".to_string(), "two".to_string()];
        }
        let table = PatchTable {
            patches: vec![(patch, 0, "m/qm.toml".into())],
            ..PatchTable::default()
        };
        let (text, _, _) = table.apply_patches_offline("x.lua", "game\n").unwrap();
        assert_eq!(text, want, "{position:?}");
    }
}

#[test]
fn an_insert_after_a_kept_line_is_not_stacked() {
    // TO #6 hangs on a line GCore #16's `at` wrote back: GCore's lines are a Replace block
    // with no anchor, so the chain is empty and TO keeps the legacy slot. With the
    // line rules on, the block hangs on that line: see the twin below.
    let target = "player.deployedTroops[i].targety = player.deployedTroops[i].y";
    let mut texts = Vec::new();
    for mode in MODES {
        let (_, t) = run_case("halt_follow", mode, "main.lua");
        assert!(record(&t, "tactical_overhaul:main_lua:6")
            .stack_moves
            .is_empty());
        let line = lines_of(&t, target);
        let after: Vec<String> = line
            .iter()
            .map(|&l| t.text.lines().nth(l + 1).unwrap().to_string())
            .collect();
        texts.push(after);
    }
    assert!(texts.windows(2).all(|w| w[0] == w[1]), "{texts:?}");
}

#[test]
fn with_the_line_rules_an_insert_after_a_kept_line_stacks() {
    // The twin of `an_insert_after_a_kept_line_is_not_stacked`: GCore #16's new lines
    // follow the `targety` line it kept, so they hang on it, and TO #6 (which requires GCore)
    // goes below them outside Legacy (targety, GCore's lines, TO's lines, if).
    let target = "player.deployedTroops[i].targety = player.deployedTroops[i].y";
    let mut legacy_text = None;
    for mode in MODES {
        let mut table = load_case("halt_follow", mode);
        table.line_rules_v2 = true;
        let (table, t) = run_table(table, "halt_follow", "main.lua");
        let line = lines_of(&t, target);
        assert_eq!(line.len(), 1);
        let moves = &record(&t, "tactical_overhaul:main_lua:6").stack_moves;
        if mode == StackMode::Legacy {
            assert!(moves.is_empty(), "Legacy places nothing");
            let chain = chain_of(&table, &t, target, Side::After);
            assert!(chain.iter().all(|m| m == "tactical_overhaul"), "{chain:?}");
            legacy_text = Some(t.text.clone());
            continue;
        }
        let chain = chain_of(&table, &t, target, Side::After);
        assert_eq!(chain, ["gcore", "tactical_overhaul"], "{mode:?}");
        assert_eq!(moves.len(), 1, "{mode:?}");
        assert_eq!(
            moves[0].below.as_deref(),
            Some("gcore:main_lua:16"),
            "{mode:?}"
        );
        let below = t.text.lines().nth(line[0] + 1).unwrap();
        assert!(
            below.contains("_pfGoalX"),
            "{mode:?}: GCore's lines come first: {below}"
        );
        assert!(t.text != *legacy_text.as_ref().unwrap(), "{mode:?}");
    }
    // Legacy with the rules on keeps today's text.
    let (_, today) = run_case("halt_follow", StackMode::Legacy, "main.lua");
    assert_eq!(legacy_text.as_deref(), Some(today.text.as_str()));
}

/// x's insert-only `at` puts `r` below `L`, then TO (which
/// requires GCore) adds `t` after `L`.
fn anchorless_patches() -> Vec<Patch> {
    vec![
        pat("gcore:1", "L", InsertPosition::After, "g"),
        pat("x:1", "L", InsertPosition::At, "L\nr"),
        pat("to:1", "L", InsertPosition::After, "t"),
    ]
}

#[test]
fn an_anchorless_insert_no_longer_ends_the_chain() {
    let rules = |on: bool, mode: StackMode| {
        let mut t = table(small_mods(), anchorless_patches(), mode);
        t.line_rules_v2 = on;
        t
    };
    // With the line rules: `r` hangs on `L`, so the chain is [x, gcore] and TO goes
    // below its dependency.
    let tb = rules(true, StackMode::Dependencies);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L\nr\ng\nt\nE\n");
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["x", "gcore", "to"]);
    let moves = &record(&t, "to:1").stack_moves;
    assert_eq!(moves.len(), 1);
    assert_eq!(
        moves[0].reason,
        StackReason::BelowDependency { of: "gcore".into() }
    );
    assert_eq!((moves[0].legacy_slot, moves[0].slot), (0, 2));
    // Today's rules: `r` ends the chain, TO stays on top.
    for mode in MODES {
        let t = apply(&rules(false, mode), "L\nE\n");
        assert_eq!(t.text, "L\nt\nr\ng\nE\n", "{mode:?}");
        assert!(record(&t, "to:1").stack_moves.is_empty(), "{mode:?}");
    }
    // Legacy with the rules on places nothing and its chain ignores the implicit anchor.
    let tb = rules(true, StackMode::Legacy);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L\nt\nr\ng\nE\n");
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["to"]);
}

#[test]
fn the_plan_field_sets_the_line_rules() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path().join("Mods");
    copy_tree(&fixtures().join("cases/halt_follow/Mods"), &mods);
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    let plan = |extra: &str| {
        format!(
            r#"{{"profile_id": "p", "generated_at": "now", "stacking": "dependencies",
                "enabled_mods": ["gcore", "tactical_overhaul"]{extra}}}"#
        )
    };
    let target = "player.deployedTroops[i].targety = player.deployedTroops[i].y";
    for (extra, on) in [
        ("", false),
        (r#", "line_rules_v2": false"#, false),
        (r#", "line_rules_v2": true"#, true),
        (r#", "line_rules_v2": "yes""#, false),
    ] {
        std::fs::write(mods.join("qm/load-order.json"), plan(extra)).unwrap();
        let table = load_mods(&mods);
        assert_eq!(table.line_rules_v2, on, "{extra}");
        assert!(table.plan_report.plan_error.is_none(), "{extra}");
        if extra.contains("yes") {
            assert!(
                table
                    .plan_report
                    .plan_warnings
                    .iter()
                    .any(|w| w.contains("line_rules_v2")),
                "{:?}",
                table.plan_report.plan_warnings
            );
        }
        let (table, t) = run_table(table, "halt_follow", "main.lua");
        let chain = chain_of(&table, &t, target, Side::After);
        let want: &[&str] = if on {
            &["gcore", "tactical_overhaul"]
        } else {
            &["tactical_overhaul"]
        };
        assert_eq!(chain, want, "{extra}");
    }
}

#[test]
fn legacy_output_with_the_line_rules_changes_only_through_rungs() {
    // In Legacy the line rules change nothing but how rungs resolve: every fixture gives
    // today's text with them on, except the rung case.
    let mut checked = 0;
    for case in case_names() {
        for (file, _) in vanilla_files(&case) {
            let off = {
                let mut t = load_case(&case, StackMode::Legacy);
                t.line_rules_v2 = false;
                t
            };
            if !off.needs_patching(&file) {
                continue;
            }
            let mut on = load_case(&case, StackMode::Legacy);
            on.line_rules_v2 = true;
            let (_, a) = run_table(off, &case, &file);
            let (_, b) = run_table(on, &case, &file);
            if case.starts_with("rung_owner_touched") {
                assert_ne!(
                    a.text, b.text,
                    "{case} {file}: the line rules move the rung's code"
                );
            } else {
                assert_eq!(a.text, b.text, "{case} {file}");
                assert_eq!(a.records.len(), b.records.len(), "{case} {file}");
            }
            checked += 1;
        }
    }
    assert!(checked >= 15, "{checked}");
}

#[test]
fn single_inserts_regex_in_lines_and_literal_at_do_not_move() {
    // These fixtures have no shared line, in-line regex edits, and literal `at` patches
    // (they have no insert to stack): every mode gives today's text.
    for case in [
        "regex",
        "two_site_at",
        "copy_append",
        "unterminated_last_line",
    ] {
        for (file, _) in vanilla_files(case) {
            let legacy = load_case(case, StackMode::Legacy);
            if !legacy.needs_patching(&file) {
                continue;
            }
            let (_, base) = run_table(legacy, case, &file);
            for mode in [StackMode::Dependencies, StackMode::LoadOrder] {
                let (_, t) = run_case(case, mode, &file);
                assert_eq!(t.text, base.text, "{case} {file} {mode:?}");
                assert!(
                    t.records.iter().all(|r| r.stack_moves.is_empty()),
                    "{case} {file}"
                );
            }
        }
    }
}

#[test]
fn parity_holds_in_every_mode() {
    let launches = [
        LaunchConfig::default(),
        LaunchConfig {
            save_identity_override: Some("mnb_golden".to_string()),
            ..Default::default()
        },
    ];
    // Cases only read their fixtures, so each runs on its own thread (over a minute in a row).
    let cases = case_names();
    let launches = &launches;
    let checked: usize = std::thread::scope(|s| {
        let runs: Vec<_> = cases
            .iter()
            .map(|case| {
                s.spawn(move || {
                    let mut checked = 0;
                    // Each case also with the line rules on: owners, owner sites and
                    // implicit anchors against the replay.
                    for (mode, rules) in MODES.into_iter().flat_map(|m| [(m, false), (m, true)]) {
                        let mut table = load_case(case, mode);
                        table.line_rules_v2 |= rules;
                        for (file, text) in vanilla_files(case) {
                            if !table.needs_patching(&file) {
                                continue;
                            }
                            let at = format!(
                                "{case} {file} {mode:?} line rules {}",
                                table.line_rules_v2
                            );
                            check_parity(&table, &file, &text)
                                .unwrap_or_else(|e| panic!("{at}: {e}"));
                            for launch in launches {
                                check_dll_parity(&table, &file, &text, launch)
                                    .unwrap_or_else(|e| panic!("{at}: DLL: {e}"));
                                check_linemap(&table, launch, &file, &text)
                                    .unwrap_or_else(|e| panic!("{at}: map: {e}"));
                            }
                            checked += 1;
                        }
                    }
                    checked
                })
            })
            .collect();
        runs.into_iter()
            .map(|r| r.join().unwrap_or_else(|p| std::panic::resume_unwind(p)))
            .sum()
    });
    assert!(checked >= 78, "{checked}");
}

#[test]
fn the_plan_field_sets_the_mode_and_bad_values_mean_legacy() {
    let tmp = tempfile::TempDir::new().unwrap();
    let mods = tmp.path().join("Mods");
    copy_tree(&fixtures().join("cases/directives_stack/Mods"), &mods);
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    let plan = |stacking: &str| {
        format!(
            r#"{{"profile_id": "p", "generated_at": "now",
                "enabled_mods": ["gcore", "gmenu", "g_special_events", "tactical_overhaul", "g_dumper"]{stacking}}}"#
        )
    };
    let cases = [
        ("", StackMode::Legacy, "gcore"),
        (r#", "stacking": "legacy""#, StackMode::Legacy, "gcore"),
        (
            r#", "stacking": "dependencies""#,
            StackMode::Dependencies,
            "g_special_events",
        ),
        (
            r#", "stacking": "load_order""#,
            StackMode::LoadOrder,
            "g_dumper",
        ),
        (r#", "stacking": "sideways""#, StackMode::Legacy, "gcore"),
        (r#", "stacking": 7"#, StackMode::Legacy, "gcore"),
    ];
    for (field, mode, last) in cases {
        std::fs::write(mods.join("qm/load-order.json"), plan(field)).unwrap();
        let table = load_mods(&mods);
        assert_eq!(table.stack_mode, mode, "{field}");
        assert!(table.plan_report.plan_error.is_none(), "{field}");
        let src = &vanilla_files("directives_stack")["main.lua"];
        let prep = table.prepare();
        let (_, t) =
            simulate_buffer(&table, &prep, &LaunchConfig::default(), "main.lua", src).unwrap();
        let chain = chain_of(&table, &t, DIRECTIVES, Side::After);
        assert_eq!(
            chain.last().map(String::as_str),
            Some(last),
            "{field}: {chain:?}"
        );
        if field.contains("sideways") || field.contains('7') {
            assert!(
                table
                    .plan_report
                    .plan_warnings
                    .iter()
                    .any(|w| w.contains("stacking")),
                "{field}: {:?}",
                table.plan_report.plan_warnings
            );
        }
    }
}

// ---- Small tables ----

fn meta(id: &str, requires: &[&str], ix: u32) -> ModMeta {
    ModMeta {
        id: id.to_string(),
        folder: id.to_string(),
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
        target: Target::Single("main.lua".to_string()),
        payload: payload.to_string(),
        match_indent: false,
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
    })
}

/// Patches run in the order given (rising priority).
fn table(mods: Vec<ModMeta>, patches: Vec<Patch>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    t.targets.insert("main.lua".to_string());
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

fn apply(t: &PatchTable, src: &str) -> TracedApply {
    let traced = t
        .apply_prepared_traced(&t.prepare(), "main.lua", src)
        .unwrap();
    check_linemap(t, &LaunchConfig::default(), "main.lua", src).unwrap();
    check_parity(t, "main.lua", src).unwrap();
    traced
}

fn small_mods() -> Vec<ModMeta> {
    vec![
        meta("gcore", &[], 0),
        meta("p", &["gcore"], 1),
        meta("q", &["gcore", "p"], 2),
        meta("to", &["gcore"], 3),
        meta("x", &[], 4),
    ]
}

#[test]
fn same_mod_blocks_keep_the_legacy_order() {
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g1"),
            pat("gcore:2", "L", InsertPosition::After, "g2"),
            pat("gcore:3", "M", InsertPosition::Before, "b1"),
            pat("gcore:4", "M", InsertPosition::Before, "b2"),
        ]
    };
    for mode in MODES {
        let t = apply(&table(small_mods(), patches(), mode), "L\nM\n");
        assert_eq!(t.text, "L\ng2\ng1\nb1\nb2\nM\n", "{mode:?}");
        assert!(
            t.records.iter().all(|r| r.stack_moves.is_empty()),
            "{mode:?}"
        );
    }
}

#[test]
fn mutual_dependencies_keep_the_legacy_order() {
    let mods = vec![meta("a", &["b"], 0), meta("b", &["a"], 1)];
    let patches = || {
        vec![
            pat("a:1", "L", InsertPosition::After, "a"),
            pat("b:1", "L", InsertPosition::After, "b"),
        ]
    };
    let legacy = apply(&table(mods.clone(), patches(), StackMode::Legacy), "L\n");
    let deps = apply(&table(mods, patches(), StackMode::Dependencies), "L\n");
    assert_eq!(legacy.text, "L\nb\na\n");
    assert_eq!(deps.text, legacy.text);
}

#[test]
fn after_l_stays_above_before_the_next_line() {
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g"),
            pat("x:1", "M", InsertPosition::Before, "x"),
            pat("to:1", "L", InsertPosition::After, "t"),
        ]
    };
    let legacy = apply(&table(small_mods(), patches(), StackMode::Legacy), "L\nM\n");
    assert_eq!(legacy.text, "L\nt\ng\nx\nM\n");
    let tb = table(small_mods(), patches(), StackMode::Dependencies);
    let t = apply(&tb, "L\nM\n");
    assert_eq!(t.text, "L\ng\nt\nx\nM\n");
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["gcore", "to"]);
    assert_eq!(chain_at(&tb, &t, 4, Side::Before), ["x"]);
}

#[test]
fn a_nested_insert_travels_with_its_item() {
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g1\ng2"),
            pat("x:1", "g1", InsertPosition::After, "x"),
            pat("to:1", "L", InsertPosition::After, "t"),
        ]
    };
    let legacy = apply(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(legacy.text, "L\nt\ng1\nx\ng2\nE\n");
    let tb = table(small_mods(), patches(), StackMode::Dependencies);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L\ng1\nx\ng2\nt\nE\n");
    let chain = t.lines.chain(0, Side::After);
    assert_eq!(chain.len(), 2);
    assert_eq!(
        (chain[0].first, chain[0].last),
        (1, 3),
        "x's line is inside GCore's item"
    );
}

#[test]
fn nested_chains_stack_by_dependency_inside_the_item() {
    // The edge-end shape: p and q both add code after GCore's last line, p first.
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g1\ngend"),
            pat("p:1", "gend", InsertPosition::After, "p"),
            pat("q:1", "gend", InsertPosition::After, "q"),
            pat("to:1", "L", InsertPosition::After, "t"),
        ]
    };
    let legacy = apply(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(legacy.text, "L\nt\ng1\ngend\nq\np\nE\n");

    let tb = table(small_mods(), patches(), StackMode::Dependencies);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L\ng1\ngend\np\nq\nt\nE\n");
    // Inner chain: by dependency. Outer chain: p and q stay inside GCore's item.
    assert_eq!(chain_at(&tb, &t, 2, Side::After), ["p", "q"]);
    let outer = t.lines.chain(0, Side::After);
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["gcore", "to"]);
    assert_eq!((outer[0].first, outer[0].last), (1, 4));
    let q = &record(&t, "q:1").stack_moves;
    assert_eq!(q[0].reason, StackReason::BelowDependency { of: "p".into() });
    assert_eq!(q[0].anchor_line, 3);
}

#[test]
fn the_guard_keeps_a_site_from_crossing_the_next_match_after() {
    // GCore's code holds a line TO also matches; moving TO's first site below GCore's item
    // would cross TO's second match, so it stays in the legacy slot.
    let patches = || {
        vec![
            pat("gcore:1", "x", InsertPosition::After, "g1\nx\ng2"),
            pat("to:1", "x", InsertPosition::After, "TO"),
        ]
    };
    let legacy = apply(
        &table(small_mods(), patches(), StackMode::Legacy),
        "x\ntail\n",
    );
    assert_eq!(legacy.text, "x\nTO\ng1\nx\nTO\ng2\ntail\n");
    let t = apply(
        &table(small_mods(), patches(), StackMode::Dependencies),
        "x\ntail\n",
    );
    assert_eq!(t.text, legacy.text);
    let moves = &record(&t, "to:1").stack_moves;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].reason, StackReason::GuardClamped);
    assert_eq!(
        (moves[0].site, moves[0].slot, moves[0].legacy_slot),
        (0, 0, 0)
    );
}

#[test]
fn the_guard_keeps_a_site_from_crossing_the_previous_match_before() {
    // TO runs first here; GCore's second site would go above TO's item, across GCore's
    // first match.
    let patches = || {
        vec![
            pat("to:1", "x", InsertPosition::Before, "t1\nx\nt2"),
            pat("gcore:1", "x", InsertPosition::Before, "G"),
        ]
    };
    let legacy = apply(
        &table(small_mods(), patches(), StackMode::Legacy),
        "head\nx\n",
    );
    assert_eq!(legacy.text, "head\nt1\nG\nx\nt2\nG\nx\n");
    let t = apply(
        &table(small_mods(), patches(), StackMode::Dependencies),
        "head\nx\n",
    );
    assert_eq!(t.text, legacy.text);
    let moves = &record(&t, "gcore:1").stack_moves;
    assert_eq!(moves.len(), 1);
    assert_eq!(moves[0].reason, StackReason::GuardClamped);
    assert_eq!(
        (moves[0].site, moves[0].slot, moves[0].legacy_slot),
        (1, 1, 1)
    );

    // Without the second match the move happens.
    let patches = vec![
        pat("to:1", "x", InsertPosition::Before, "t1\nt2"),
        pat("gcore:1", "x", InsertPosition::Before, "G"),
    ];
    let t = apply(
        &table(small_mods(), patches, StackMode::Dependencies),
        "head\nx\n",
    );
    assert_eq!(t.text, "head\nG\nt1\nt2\nx\n");
}

#[test]
fn an_unknown_mod_is_unrelated() {
    // A patch whose mod is not in `mods` (no mod.json data): no relations, never moved by
    // Dependencies, and placed last by LoadOrder.
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g"),
            pat("ghost:1", "L", InsertPosition::After, "h"),
        ]
    };
    let t = apply(
        &table(small_mods(), patches(), StackMode::Dependencies),
        "L\n",
    );
    assert_eq!(t.text, "L\nh\ng\n");
    let t = apply(&table(small_mods(), patches(), StackMode::LoadOrder), "L\n");
    assert_eq!(t.text, "L\ng\nh\n");
}

fn rx(id: &str, pattern: &str, position: InsertPosition, payload: &str) -> Patch {
    Patch::Regex(qm_core::patch::regex::RegexPatch {
        group: None,
        target: Target::Single("main.lua".to_string()),
        pattern: pattern.to_string(),
        position,
        root_capture: None,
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

/// `apply`, plus the DLL's prepared path against the simulation.
fn apply_all(t: &PatchTable, src: &str) -> TracedApply {
    let traced = apply(t, src);
    check_dll_parity(t, "main.lua", src, &LaunchConfig::default()).unwrap();
    traced
}

#[test]
fn a_regex_line_insert_stacks_by_dependency() {
    // A regex whole-line insert hangs on the line it goes next to and stacks like a
    // pattern insert, after a line and before one.
    let after = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g"),
            rx("to:1", "^L\n", InsertPosition::After, "t\n"),
        ]
    };
    let legacy = apply_all(&table(small_mods(), after(), StackMode::Legacy), "L\nE\n");
    assert_eq!(legacy.text, "L\nt\ng\nE\n");
    assert!(record(&legacy, "to:1").stack_moves.is_empty());
    for mode in [StackMode::Dependencies, StackMode::LoadOrder] {
        let tb = table(small_mods(), after(), mode);
        let t = apply_all(&tb, "L\nE\n");
        assert_eq!(t.text, "L\ng\nt\nE\n", "{mode:?}");
        assert_eq!(
            chain_at(&tb, &t, 0, Side::After),
            ["gcore", "to"],
            "{mode:?}"
        );
        let moves = &record(&t, "to:1").stack_moves;
        assert_eq!(moves.len(), 1, "{mode:?}");
        assert_eq!((moves[0].legacy_slot, moves[0].slot), (0, 1), "{mode:?}");
        assert_eq!(moves[0].below.as_deref(), Some("gcore:1"), "{mode:?}");
    }
    let tb = table(small_mods(), after(), StackMode::Dependencies);
    let t = apply_all(&tb, "L\nE\n");
    let moves = &record(&t, "to:1").stack_moves;
    assert_eq!(
        moves[0].reason,
        StackReason::BelowDependency { of: "gcore".into() }
    );

    // Before a line: GCore's regex runs after TO's pattern and goes above it.
    let before = || {
        vec![
            pat("to:1", "M", InsertPosition::Before, "t"),
            rx("gcore:1", "^M", InsertPosition::Before, "g\n"),
        ]
    };
    let legacy = apply_all(&table(small_mods(), before(), StackMode::Legacy), "H\nM\n");
    assert_eq!(legacy.text, "H\nt\ng\nM\n");
    let tb = table(small_mods(), before(), StackMode::Dependencies);
    let t = apply_all(&tb, "H\nM\n");
    assert_eq!(t.text, "H\ng\nt\nM\n");
    assert_eq!(chain_at(&tb, &t, 3, Side::Before), ["gcore", "to"]);
    let moves = &record(&t, "gcore:1").stack_moves;
    assert_eq!(
        moves[0].reason,
        StackReason::AboveDependent { of: "to".into() }
    );
}

#[test]
fn an_in_line_regex_insert_and_a_regex_replacement_do_not_move() {
    // An insert inside a line and a whole-line replacement keep their byte place in
    // every mode, so their text is today's.
    let cases: [(&str, Vec<Patch>); 2] = [
        (
            "in line",
            vec![
                pat("gcore:1", "L", InsertPosition::After, "g"),
                rx("to:1", "L", InsertPosition::After, " -- t"),
            ],
        ),
        (
            "replacement",
            vec![
                pat("gcore:1", "L", InsertPosition::After, "g"),
                rx("to:1", "^L\n", InsertPosition::At, "L\nt\n"),
            ],
        ),
    ];
    for (what, patches) in cases {
        let legacy = apply_all(
            &table(small_mods(), patches.clone(), StackMode::Legacy),
            "L\nE\n",
        );
        for mode in [StackMode::Dependencies, StackMode::LoadOrder] {
            for rules in [false, true] {
                let mut tb = table(small_mods(), patches.clone(), mode);
                tb.line_rules_v2 = rules;
                let t = apply_all(&tb, "L\nE\n");
                assert_eq!(t.text, legacy.text, "{what} {mode:?} rules {rules}");
                assert!(
                    t.records.iter().all(|r| r.stack_moves.is_empty()),
                    "{what} {mode:?}"
                );
                // The replacement keeps `L` and adds `t` below it: under the line rules its
                // block hangs on `L`; without them it has no anchor and ends the chain.
                let chain = chain_at(&tb, &t, 0, Side::After);
                let want: &[&str] = match (what, rules) {
                    ("replacement", true) => &["to", "gcore"],
                    ("replacement", false) => &[],
                    _ => &["gcore"],
                };
                assert_eq!(chain, want, "{what} {mode:?} rules {rules}");
            }
        }
    }
}

fn cp(id: &str, position: CopyPosition, payload: &str) -> Patch {
    Patch::Copy(CopyPatch {
        group: None,
        position,
        target: Target::Single("main.lua".to_string()),
        sources: None,
        payload: Some(payload.to_string()),
        id: Some(id.to_string()),
        name: None,
        priority: None,
        before: Vec::new(),
        after: Vec::new(),
        on_failure: OnFailurePolicy::Warn,
        mod_id: id.split(':').next().map(str::to_string),
        disabled: false,
        qm: Default::default(),
        contents: Vec::new(),
    })
}

/// main.lua as the game loads it (prepared: inside QuarterMaster's frame), checked against the
/// DLL.
fn framed(t: &PatchTable, src: &str) -> TracedApply {
    let (_, traced) =
        simulate_buffer(t, &t.prepare(), &LaunchConfig::default(), "main.lua", src).unwrap();
    check_dll_parity(t, "main.lua", src, &LaunchConfig::default()).unwrap();
    traced
}

/// The trimmed lines of `t` that are one of `want`, top to bottom.
fn order_of(t: &TracedApply, want: &[&str]) -> Vec<String> {
    t.text
        .lines()
        .map(str::trim)
        .filter(|l| want.contains(l))
        .map(str::to_string)
        .collect()
}

#[test]
fn copies_stack_by_dependency_on_both_ends() {
    // A prepend hangs before the first line, an append after the last, and today's
    // place is the far end (prepends newest on top, appends newest at the bottom).
    use CopyPosition::{Append, Prepend};
    let two = |first: &str, second: &str, position: CopyPosition| {
        vec![cp(first, position, "a"), cp(second, position, "b")]
    };
    struct Row {
        first: &'static str,
        second: &'static str,
        position: CopyPosition,
        mode: StackMode,
        plain: &'static str,
        order: [&'static str; 2],
        moved: bool,
    }
    use StackMode::{Dependencies, Legacy, LoadOrder};
    let rows = [
        // B (to) depends on A (gcore): B goes below A on both ends.
        Row {
            first: "gcore:c",
            second: "to:c",
            position: Prepend,
            mode: Legacy,
            plain: "b\na\nL\nE",
            order: ["b", "a"],
            moved: false,
        },
        Row {
            first: "gcore:c",
            second: "to:c",
            position: Prepend,
            mode: Dependencies,
            plain: "a\nb\nL\nE",
            order: ["a", "b"],
            moved: true,
        },
        Row {
            first: "gcore:c",
            second: "to:c",
            position: Append,
            mode: Legacy,
            plain: "L\nE\na\nb",
            order: ["a", "b"],
            moved: false,
        },
        Row {
            first: "gcore:c",
            second: "to:c",
            position: Append,
            mode: Dependencies,
            plain: "L\nE\na\nb",
            order: ["a", "b"],
            moved: false,
        },
        // The reverse dependency puts B above A.
        Row {
            first: "to:c",
            second: "gcore:c",
            position: Prepend,
            mode: Dependencies,
            plain: "b\na\nL\nE",
            order: ["b", "a"],
            moved: false,
        },
        Row {
            first: "to:c",
            second: "gcore:c",
            position: Append,
            mode: Legacy,
            plain: "L\nE\na\nb",
            order: ["a", "b"],
            moved: false,
        },
        Row {
            first: "to:c",
            second: "gcore:c",
            position: Append,
            mode: Dependencies,
            plain: "L\nE\nb\na",
            order: ["b", "a"],
            moved: true,
        },
        // LoadOrder reads in application order.
        Row {
            first: "to:c",
            second: "gcore:c",
            position: Prepend,
            mode: LoadOrder,
            plain: "a\nb\nL\nE",
            order: ["a", "b"],
            moved: true,
        },
        Row {
            first: "to:c",
            second: "gcore:c",
            position: Append,
            mode: LoadOrder,
            plain: "L\nE\na\nb",
            order: ["a", "b"],
            moved: false,
        },
        // Unrelated mods keep today's place.
        Row {
            first: "gcore:c",
            second: "x:c",
            position: Prepend,
            mode: Dependencies,
            plain: "b\na\nL\nE",
            order: ["b", "a"],
            moved: false,
        },
    ];
    for (n, r) in rows.iter().enumerate() {
        let tb = table(small_mods(), two(r.first, r.second, r.position), r.mode);
        let t = apply_all(&tb, "L\nE");
        assert_eq!(t.text, r.plain, "row {n}");
        let moves = &record(&t, r.second).stack_moves;
        assert_eq!(!moves.is_empty(), r.moved, "row {n}: {moves:?}");
        let (line, side) = match r.position {
            Prepend => (2, Side::Before),
            Append => (1, Side::After),
        };
        assert_eq!(t.lines.chain(line, side).len(), 2, "row {n}");
        // main.lua inside the frame gives the same order.
        let f = framed(&tb, "L\nE\n");
        assert_eq!(order_of(&f, &["a", "b"]), r.order, "row {n}: framed");
        assert!(!f.lines.resized(), "row {n}");
    }
    // The moved prepend reports where it went.
    let tb = table(small_mods(), two("gcore:c", "to:c", Prepend), Dependencies);
    let t = apply_all(&tb, "L\nE");
    let m = &record(&t, "to:c").stack_moves[0];
    assert_eq!((m.side, m.legacy_slot, m.slot), (Side::Before, 0, 1));
    assert_eq!(
        m.reason,
        StackReason::BelowDependency { of: "gcore".into() }
    );
    assert_eq!(m.below.as_deref(), Some("gcore:c"));
    // A moved append is whole lines; on a file ending with a newline it moves the same way.
    let tb = table(small_mods(), two("to:c", "gcore:c", Append), Dependencies);
    let t = apply_all(&tb, "L\nE\n");
    assert_eq!(t.text, "L\nE\nb\n\na");
}

#[test]
fn a_copy_prepend_and_a_pattern_before_the_first_line_stack() {
    // The copy runs first and goes on top; the pattern goes right above the line. When the
    // pattern's mod is the dependency, Dependencies puts it above the copy.
    let patches = |copy: &str, pattern: &str| {
        vec![
            cp(copy, CopyPosition::Prepend, "c"),
            pat(pattern, "L", InsertPosition::Before, "p"),
        ]
    };
    for mode in MODES {
        let tb = table(small_mods(), patches("gcore:c", "to:1"), mode);
        let t = apply_all(&tb, "L\nE\n");
        assert_eq!(t.text, "c\np\nL\nE\n", "{mode:?}");
        assert_eq!(
            chain_at(&tb, &t, 2, Side::Before),
            ["gcore", "to"],
            "{mode:?}"
        );
    }
    let legacy = apply_all(
        &table(small_mods(), patches("to:c", "gcore:1"), StackMode::Legacy),
        "L\nE\n",
    );
    assert_eq!(legacy.text, "c\np\nL\nE\n");
    let tb = table(
        small_mods(),
        patches("to:c", "gcore:1"),
        StackMode::Dependencies,
    );
    let t = apply_all(&tb, "L\nE\n");
    assert_eq!(t.text, "p\nc\nL\nE\n");
    assert_eq!(chain_at(&tb, &t, 2, Side::Before), ["gcore", "to"]);
    let moves = &record(&t, "gcore:1").stack_moves;
    assert_eq!(
        moves[0].reason,
        StackReason::AboveDependent { of: "to".into() }
    );
}

#[test]
fn legacy_keeps_today_s_copy_order() {
    // Several prepends keep newest on top and appends newest at the bottom, in every mode
    // when the mods are unrelated, and in Legacy whatever the relations.
    let patches = || {
        vec![
            cp("gcore:p1", CopyPosition::Prepend, "p1"),
            cp("to:p2", CopyPosition::Prepend, "p2"),
            cp("x:p3", CopyPosition::Prepend, "p3"),
            cp("gcore:a1", CopyPosition::Append, "a1"),
            cp("to:a2", CopyPosition::Append, "a2"),
            cp("x:a3", CopyPosition::Append, "a3"),
        ]
    };
    let want = ["p3", "p2", "p1", "L", "E", "a1", "a2", "a3"];
    let t = apply_all(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(order_of(&t, &want), want);
    assert!(t.records.iter().all(|r| r.stack_moves.is_empty()));
    let f = framed(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(order_of(&f, &want), want);
    let unrelated = vec![meta("gcore", &[], 0), meta("to", &[], 1), meta("x", &[], 2)];
    let t = apply_all(
        &table(unrelated, patches(), StackMode::Dependencies),
        "L\nE\n",
    );
    assert_eq!(order_of(&t, &want), want);
}

#[test]
fn blocks_on_a_line_stay_in_its_chain_after_an_at_rewrites_it() {
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g"),
            pat("x:1", "L", InsertPosition::At, "L2"),
            pat("to:1", "L2", InsertPosition::After, "t"),
        ]
    };
    let tb = table(small_mods(), patches(), StackMode::Legacy);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L2\nt\ng\nE\n");
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["to", "gcore"]);
    let tb = table(small_mods(), patches(), StackMode::Dependencies);
    let t = apply(&tb, "L\nE\n");
    assert_eq!(t.text, "L2\ng\nt\nE\n", "TO goes below its dependency");
    assert_eq!(chain_at(&tb, &t, 0, Side::After), ["gcore", "to"]);
    let moves = &record(&t, "to:1").stack_moves;
    assert_eq!(
        moves[0].reason,
        StackReason::BelowDependency { of: "gcore".into() }
    );
}

#[test]
fn blocks_before_a_line_stay_in_its_chain_after_an_at_rewrites_it() {
    let patches = || {
        vec![
            pat("to:1", "M", InsertPosition::Before, "t"),
            pat("x:1", "M", InsertPosition::At, "M2"),
            pat("gcore:1", "M2", InsertPosition::Before, "g"),
        ]
    };
    let legacy = apply(&table(small_mods(), patches(), StackMode::Legacy), "H\nM\n");
    assert_eq!(legacy.text, "H\nt\ng\nM2\n");
    let tb = table(small_mods(), patches(), StackMode::Dependencies);
    let t = apply(&tb, "H\nM\n");
    assert_eq!(t.text, "H\ng\nt\nM2\n", "GCore goes above its dependent");
    assert_eq!(chain_at(&tb, &t, 3, Side::Before), ["gcore", "to"]);
}

#[test]
fn a_regex_line_inside_an_item_stays_in_the_item() {
    let patches = || {
        vec![
            pat("gcore:1", "L", InsertPosition::After, "g1\ng2"),
            rx("x:1", "g1\n", InsertPosition::After, "r\n"),
            pat("to:1", "L", InsertPosition::After, "t"),
        ]
    };
    let legacy = apply(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(legacy.text, "L\nt\ng1\nr\ng2\nE\n");
    for mode in [StackMode::Dependencies, StackMode::LoadOrder] {
        let tb = table(small_mods(), patches(), mode);
        let t = apply(&tb, "L\nE\n");
        assert_eq!(
            t.text, "L\ng1\nr\ng2\nt\nE\n",
            "{mode:?}: TO lands after the whole item"
        );
        let chain = t.lines.chain(0, Side::After);
        assert_eq!(
            chain_at(&tb, &t, 0, Side::After),
            ["gcore", "to"],
            "{mode:?}"
        );
        assert_eq!((chain[0].first, chain[0].last), (1, 3), "{mode:?}");
    }
}

#[test]
fn a_stacked_insert_after_an_unterminated_copy_append_starts_a_new_line() {
    // Outside main.lua's frame a copy append keeps today's bytes ("\n" then the code), so the
    // file ends without a newline. An insert that stacks below it at the end of the file
    // starts with the newline instead of joining the copy's last line.
    let after = |second: Patch| vec![cp("gcore:c", CopyPosition::Append, "-- B"), second];
    let pattern = || pat("to:1", "E", InsertPosition::After, "t");
    let regex = || rx("to:1", "^E\n", InsertPosition::After, "t\n");
    for (what, second) in [("pattern", pattern as fn() -> Patch), ("regex", regex)] {
        let legacy = apply_all(
            &table(small_mods(), after(second()), StackMode::Legacy),
            "L\nE\n",
        );
        assert_eq!(legacy.text, "L\nE\nt\n\n-- B", "{what} Legacy");
        for mode in [StackMode::Dependencies, StackMode::LoadOrder] {
            let t = apply_all(&table(small_mods(), after(second()), mode), "L\nE\n");
            assert_eq!(t.text, "L\nE\n\n-- B\nt", "{what} {mode:?}");
            assert!(
                !record(&t, "to:1").stack_moves.is_empty(),
                "{what} {mode:?}"
            );
        }
    }
    // The source itself without a final newline.
    let t = apply_all(
        &table(small_mods(), after(pattern()), StackMode::Dependencies),
        "L\nE",
    );
    assert_eq!(t.text, "L\nE\n-- B\nt");
    let legacy = apply_all(
        &table(small_mods(), after(pattern()), StackMode::Legacy),
        "L\nE",
    );
    assert_eq!(legacy.text, "L\nE\nt\n-- B", "Legacy keeps today's bytes");
}

#[test]
fn in_legacy_a_rung_within_a_copy_falls_back_as_before() {
    // Copies hang on lines for stacking; in Legacy that does not make a copy cover the
    // line, so a rung within the copy falls back as before.
    let mut a = pat("to:a", "E", InsertPosition::After, "x");
    a.extra_mut().rungs = vec![(
        qm_core::patch::anchor::Rung {
            within: Some("gcore:c".into()),
            pattern: Some("-- B".into()),
            exact: true,
            ..Default::default()
        },
        qm_core::patch::anchor::AnchorSource::Author,
    )];
    let patches = || vec![cp("gcore:c", CopyPosition::Append, "-- B"), a.clone()];
    let t = apply_all(&table(small_mods(), patches(), StackMode::Legacy), "L\nE\n");
    assert_eq!(t.text, "L\nE\nx\n\n-- B");
    let anchoring = record(&t, "to:a").anchoring.as_ref().expect("anchoring");
    let site = &anchoring.sites[0];
    assert_eq!(site.rung, None, "{anchoring:?}");
    assert!(
        site.fallback
            .as_deref()
            .is_some_and(|f| f.contains("does not touch this line")),
        "{anchoring:?}"
    );
}
