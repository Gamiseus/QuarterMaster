//! Stack rules: a profile or compat rule orders two
//! blocks at one line in every stacking mode, holds whichever patch runs first, beats the
//! dependency order, and does nothing where the other patch has no block.

use crate::common;
#[allow(unused_imports)]
use crate::common::DIRECTIVES;

use common::{case_dir, fixtures, load_case};
use qm_core::handshake::{
    BindingStatus, LaunchConfig, LoadOrderPlan, PatchExecutionRecord, StackMode, StackReason,
};
use qm_core::lenient::Lenient;
use qm_core::patch::anchor::SiteKey;
use qm_core::patch::compat::Override;
use qm_core::patch::linemap::Side;
use qm_core::patch::parity::{check_dll_parity, check_linemap, check_parity};
use qm_core::patch::plan;
use qm_core::patch::stack::{line_key, RuleSource, StackRuleSpec};
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::prepare::simulate_buffer;

const GCORE: &str = "gcore:main_lua:11";
const GMENU: &str = "gmenu:main_lua:3";
const GSE: &str = "g_special_events:main_lua:6";
const TO: &str = "tactical_overhaul:main_lua:2";
const DUMPER: &str = "g_dumper:main_lua:2";

fn main_lua() -> String {
    std::fs::read_to_string(fixtures().join("vanilla/main.lua")).expect("vanilla main.lua")
}

/// The key of the game's line with this text.
fn key_of(text: &str) -> SiteKey {
    let src = main_lua();
    let lines: Vec<&str> = src.lines().collect();
    let u = lines
        .iter()
        .position(|l| l.trim() == text)
        .expect("the line is in main.lua");
    line_key(&lines, |_| false, u)
}

fn rule(below: Option<&str>, above: Option<&str>, source: RuleSource) -> StackRuleSpec {
    StackRuleSpec {
        site: Some(key_of(DIRECTIVES)),
        side: Some(Side::After),
        below: below.map(str::to_string),
        above: above.map(str::to_string),
        source,
        seq: 0,
    }
}

fn mine(fix: &str) -> RuleSource {
    RuleSource::Profile {
        fix_id: fix.to_string(),
    }
}

fn add_rule(table: &mut PatchTable, patch: &str, spec: StackRuleSpec) {
    let (p, _, _) = table
        .patches
        .iter_mut()
        .find(|(p, _, _)| p.id() == Some(patch))
        .unwrap_or_else(|| panic!("no patch {patch}"));
    p.extra_mut().stack_rules.push(spec);
}

fn directives(mode: StackMode) -> PatchTable {
    let mut t = load_case("directives_stack");
    t.stack_mode = mode;
    t
}

/// The traced apply of main.lua, after the parity checks.
fn run(table: &PatchTable) -> TracedApply {
    let src = main_lua();
    check_parity(table, "main.lua", &src).expect("parity");
    let identity = LaunchConfig {
        save_identity_override: Some("mnb_rules".to_string()),
        ..Default::default()
    };
    for launch in [LaunchConfig::default(), identity] {
        check_dll_parity(table, "main.lua", &src, &launch).expect("DLL parity");
        check_linemap(table, &launch, "main.lua", &src).expect("line map");
    }
    let prep = table.prepare();
    simulate_buffer(table, &prep, &LaunchConfig::default(), "main.lua", &src)
        .expect("simulation")
        .1
}

/// The patch ids of the blocks after the directives line, top to bottom.
fn stack(t: &TracedApply) -> Vec<String> {
    let line = t
        .text
        .lines()
        .position(|l| l.trim() == DIRECTIVES)
        .expect("directives line");
    t.lines
        .chain(line, Side::After)
        .iter()
        .map(|c| {
            let b = t.lines.block(c.block).expect("block");
            t.records[b.record as usize].patch_id.clone()
        })
        .collect()
}

fn record<'a>(t: &'a TracedApply, id: &str) -> &'a PatchExecutionRecord {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}"))
}

const LEGACY: [&str; 5] = [DUMPER, TO, GSE, GMENU, GCORE];

#[test]
fn the_stamp_covers_stack_rules() {
    let mut table = directives(StackMode::Legacy);
    let before = table.stamp();
    add_rule(&mut table, DUMPER, rule(Some(TO), None, mine("fx_rule")));
    assert_ne!(table.stamp(), before, "the stamp covers stack rules");
}

#[test]
fn the_rule_holds_whichever_patch_runs_first() {
    // GDumper above TO, held by either patch: TO runs first by priority...
    let mut a = directives(StackMode::Legacy);
    add_rule(&mut a, DUMPER, rule(None, Some(TO), mine("fx_a")));
    let ta = run(&a);
    // ...and with GDumper first, the rule held by TO moves TO below it.
    let mut b = directives(StackMode::Legacy);
    for (p, prio, _) in &mut b.patches {
        if p.id() == Some(DUMPER) {
            *prio = 1;
        }
    }
    add_rule(&mut b, DUMPER, rule(None, Some(TO), mine("fx_a")));
    let tb = run(&b);
    for t in [&ta, &tb] {
        let s = stack(t);
        let d = s.iter().position(|x| x == DUMPER).expect("dumper");
        assert_eq!(s.get(d + 1).map(String::as_str), Some(TO), "{s:?}");
    }
    // With GDumper first, TO's own legacy slot is the top; the rule moved it.
    let moves = &record(&tb, TO).stack_moves;
    assert_eq!(moves.len(), 1, "{moves:?}");
    assert_eq!(
        moves[0].reason,
        StackReason::UserRule {
            fix_id: "fx_a".into()
        }
    );
    assert_eq!(moves[0].below.as_deref(), Some(DUMPER));
}

#[test]
fn a_rule_beats_the_dependency_order() {
    // Dependencies puts TO below GCore (TO requires it); the rule puts GCore below TO.
    let plain = run(&directives(StackMode::Dependencies));
    let s = stack(&plain);
    let pos = |s: &[String], id: &str| s.iter().position(|x| x == id).expect(id);
    assert!(pos(&s, GCORE) < pos(&s, TO), "{s:?}");

    let mut table = directives(StackMode::Dependencies);
    add_rule(&mut table, GCORE, rule(Some(TO), None, mine("fx_dep")));
    let t = run(&table);
    let s = stack(&t);
    assert!(pos(&s, TO) < pos(&s, GCORE), "{s:?}");
    let by_rule = t.records.iter().flat_map(|r| &r.stack_moves).any(|m| {
        m.reason
            == StackReason::UserRule {
                fix_id: "fx_dep".into(),
            }
    });
    assert!(by_rule);
}

#[test]
fn the_stronger_of_two_contradicting_rules_stays() {
    let mut table = directives(StackMode::Legacy);
    add_rule(&mut table, DUMPER, rule(Some(TO), None, mine("fx_mine")));
    add_rule(
        &mut table,
        DUMPER,
        rule(
            None,
            Some(TO),
            RuleSource::Compat {
                mod_id: "compat_x".into(),
            },
        ),
    );
    let t = run(&table);
    assert_eq!(stack(&t), [TO, DUMPER, GSE, GMENU, GCORE]);
    let m = &record(&t, DUMPER).stack_moves[0];
    assert_eq!(
        m.reason,
        StackReason::UserRule {
            fix_id: "fx_mine".into()
        }
    );
    assert_eq!(m.overridden.len(), 1, "{:?}", m.overridden);
    assert!(
        m.overridden[0].starts_with("Compat_x's rule"),
        "{}",
        m.overridden[0]
    );
}

#[test]
fn a_rule_does_nothing_where_the_other_block_is_not() {
    let plain = run(&directives(StackMode::Legacy));
    // The other patch is off.
    let mut off = directives(StackMode::Legacy);
    add_rule(&mut off, DUMPER, rule(Some(TO), None, mine("fx_off")));
    for (p, _, _) in &mut off.patches {
        if p.id() == Some(TO) {
            p.set_disabled(true);
        }
    }
    let t = run(&off);
    assert_eq!(stack(&t), [DUMPER, GSE, GMENU, GCORE]);
    assert!(t.records.iter().all(|r| r.stack_moves.is_empty()));
    // The rule is for another line.
    let mut elsewhere = directives(StackMode::Legacy);
    let mut spec = rule(Some(TO), None, mine("fx_else"));
    spec.site = Some(key_of("function love.load()"));
    add_rule(&mut elsewhere, DUMPER, spec);
    assert_eq!(run(&elsewhere).text, plain.text);
    // The rule is for the other side.
    let mut side = directives(StackMode::Legacy);
    let mut spec = rule(Some(TO), None, mine("fx_side"));
    spec.side = Some(Side::Before);
    add_rule(&mut side, DUMPER, spec);
    assert_eq!(run(&side).text, plain.text);
}

/// The directives case's raw load and a plan with `extra` merged in.
fn with_plan(extra: serde_json::Value) -> (plan::RawLoad, PatchTable) {
    let dir = dunce::canonicalize(case_dir("directives_stack").join("Mods")).expect("Mods");
    let raw = plan::load_raw(&dir, None).expect("load");
    let mut base = serde_json::json!({
        "profile_id": "fixture",
        "generated_at": "2026-11-09T00:00:00Z",
        "enabled_mods": ["gcore", "gmenu", "g_special_events", "tactical_overhaul", "g_dumper"],
    });
    if let (Some(b), Some(e)) = (base.as_object_mut(), extra.as_object()) {
        b.extend(e.clone());
    }
    let read = LoadOrderPlan::parse(&base.to_string());
    assert!(read.error.is_none(), "{:?}", read.error);
    assert!(read.warnings.is_empty(), "{:?}", read.warnings);
    let applied = plan::apply_plan(&raw, &read);
    (raw, PatchTable::from_applied(applied, dir))
}

fn plan_rule(fix_id: &str, below_mod: &str, below: &str) -> serde_json::Value {
    serde_json::json!({
        "stack_rules": [{
            "fix_id": fix_id,
            "patch": { "id": DUMPER, "mod_id": "g_dumper" },
            "site": key_of(DIRECTIVES),
            "side": "after",
            "below": { "id": below, "mod_id": below_mod },
        }]
    })
}

#[test]
fn a_plan_rule_binds() {
    let (_, table) = with_plan(plan_rule("fx_plan", "tactical_overhaul", TO));
    let b: Vec<_> = table
        .plan_report
        .bindings
        .iter()
        .filter(|b| b.fix_id == "fx_plan")
        .collect();
    assert_eq!(b.len(), 2, "{b:?}");
    assert!(b.iter().all(|b| b.status == BindingStatus::Bound), "{b:?}");
}

#[test]
fn a_plan_rule_waits_for_a_mod_that_is_not_loaded() {
    let (_, table) = with_plan(plan_rule("fx_wait", "absent_mod", "absent_mod:x"));
    let waiting = table
        .plan_report
        .bindings
        .iter()
        .find(|b| b.fix_id == "fx_wait" && matches!(b.status, BindingStatus::Waiting { .. }));
    assert!(waiting.is_some(), "{:?}", table.plan_report.bindings);
    assert_eq!(stack(&run(&table)), LEGACY);
}

/// Two rules of the profile that contradict each other, one on each patch: the later one holds,
/// whichever patch is first in the table.
#[test]
fn the_later_of_two_equal_rules_holds() {
    for (dumper_seq, want) in [(1, [TO, DUMPER, GSE, GMENU, GCORE]), (0, LEGACY)] {
        let mut table = directives(StackMode::Legacy);
        let below = StackRuleSpec {
            seq: dumper_seq,
            ..rule(Some(TO), None, mine("fx_a"))
        };
        let other = StackRuleSpec {
            seq: 1 - dumper_seq,
            ..rule(Some(DUMPER), None, mine("fx_b"))
        };
        add_rule(&mut table, DUMPER, below);
        add_rule(&mut table, TO, other);
        assert_eq!(stack(&run(&table)), want, "{dumper_seq}");
    }
}

#[test]
fn a_compat_rule_needs_both_mods_required() {
    let dir = dunce::canonicalize(case_dir("directives_stack").join("Mods")).expect("Mods");
    let mut raw = plan::load_raw(&dir, None).expect("load");
    let from = raw
        .mods
        .iter()
        .position(|m| m.id == "g_dumper")
        .expect("g_dumper") as u32;
    let entry = Override {
        patch: DUMPER.to_string(),
        stack_below: Some(TO.to_string()),
        stack_site: Some(key_of(DIRECTIVES)),
        stack_side: Some(Side::After),
        ..Override::default()
    };
    raw.overrides.push((from, Lenient::Ok(entry)));
    let read = LoadOrderPlan::parse(
        &serde_json::json!({
            "profile_id": "fixture",
            "generated_at": "2026-11-09T00:00:00Z",
            "enabled_mods": ["gcore", "gmenu", "g_special_events", "tactical_overhaul", "g_dumper"],
        })
        .to_string(),
    );
    // g_dumper does not require tactical_overhaul: the rule is refused.
    let refused = plan::apply_plan(&raw, &read);
    assert_eq!(refused.report.overrides[0].status, "rejected_not_required");
    let t = run(&PatchTable::from_applied(refused, dir.clone()));
    assert_eq!(stack(&t), LEGACY);
    // Once it does, the rule applies, as a compat rule.
    raw.mods[from as usize]
        .requires
        .insert("tactical_overhaul".to_string());
    let applied = plan::apply_plan(&raw, &read);
    assert_eq!(
        applied.report.overrides[0].status, "applied",
        "{:?}",
        applied.report.overrides
    );
    let t = run(&PatchTable::from_applied(applied, dir));
    assert_eq!(stack(&t), [TO, DUMPER, GSE, GMENU, GCORE]);
    assert_eq!(
        record(&t, DUMPER).stack_moves[0].reason,
        StackReason::CompatRule {
            mod_id: "g_dumper".into()
        }
    );
}
