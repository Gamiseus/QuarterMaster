//! Author stack hints: `stack = "first"` or `"last"`
//! on a pattern or regex patch puts its block at the top or bottom of the code at its line, in
//! every stacking mode, inside the dependency guard's range, and later inserts respect it.

use crate::common;

use std::path::Path;

use common::{case_dir, load_case};
use qm_core::handshake::{LaunchConfig, StackMode, StackReason};
use qm_core::patch::parity::{check_dll_parity, check_linemap, check_parity};
use qm_core::patch::stack::StackHint;
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::prepare::simulate_buffer;

const FILE: &str = "includes/hint.lua";

fn hint_lua() -> String {
    std::fs::read_to_string(case_dir("stack_hint_deps").join("vanilla").join(FILE))
        .expect("vanilla hint.lua")
}

/// The traced apply of hint.lua, after the parity and line map checks.
fn run_on(table: &PatchTable, src: &str) -> TracedApply {
    check_parity(table, FILE, src).expect("parity");
    let launch = LaunchConfig::default();
    check_dll_parity(table, FILE, src, &launch).expect("DLL parity");
    check_linemap(table, &launch, FILE, src).expect("line map");
    simulate_buffer(table, &table.prepare(), &launch, FILE, src)
        .expect("simulation")
        .1
}

fn run(table: &PatchTable) -> TracedApply {
    run_on(table, &hint_lua())
}

fn hints_case(mode: StackMode) -> PatchTable {
    let mut t = load_case("stack_hint_legacy");
    t.stack_mode = mode;
    t
}

/// The lines between the first line and `function hooks.run()`.
fn body(t: &TracedApply) -> Vec<&str> {
    t.text
        .lines()
        .skip(1)
        .take_while(|l| !l.starts_with("function"))
        .collect()
}

fn moves(t: &TracedApply, id: &str) -> Vec<StackReason> {
    t.records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record {id}"))
        .stack_moves
        .iter()
        .map(|m| m.reason.clone())
        .collect()
}

/// A later LoadOrder insert, which would go last, stays above a `last` block; a `first`
/// block stays on top of the later ones.
#[test]
fn hints_are_sticky_in_load_order() {
    let t = run(&hints_case(StackMode::LoadOrder));
    let body = body(&t);
    assert_eq!(body.first(), Some(&"hooks.first = true"));
    assert_eq!(body.get(3), Some(&"hooks.last = true"));
    assert_eq!(body.get(4), Some(&"hooks.first_before = true"));
    assert_eq!(body.last(), Some(&"hooks.last_before = true"));
    assert_eq!(
        moves(&t, "gcore:hint:2"),
        [StackReason::AuthorHint {
            hint: StackHint::Last,
            of: "last_mod".into()
        }]
    );
}

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
    std::fs::write(p, text).expect("write");
}

/// Two patches of one mod at one line: they keep the older order between them, and
/// the mod's blocks as a whole go first.
#[test]
fn same_mod_blocks_keep_their_order() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let mods = tmp.path();
    let patch = |id: &str, payload: &str, hint: &str| {
        format!(
            "[[patches]]\n[patches.pattern]\nid = \"{id}\"\ntarget = \"t.lua\"\npattern = \"anchor\"\nposition = \"before\"\npayload = \"{payload}\"\n{hint}\n"
        )
    };
    write(
        mods,
        "a/qm.toml",
        &format!(
            "[manifest]\nversion = \"1.0.0\"\npriority = 20\n\n{}{}",
            patch("a:1", "-- a1", "stack = \"first\""),
            patch("a:2", "-- a2", "stack = \"first\"")
        ),
    );
    write(
        mods,
        "b/qm.toml",
        &format!(
            "[manifest]\nversion = \"1.0.0\"\npriority = 10\n\n{}",
            patch("b:1", "-- b", "")
        ),
    );
    let table = PatchTable::load(mods).expect("load");
    assert!(table.load_errors.is_empty(), "{:?}", table.load_errors);
    let t = run_on(&table, "top\nanchor\n");
    // Before a line the older order puts a mod's newer block nearest the line.
    assert_eq!(t.text, "top\n-- a1\n-- a2\n-- b\nanchor\n");
}

/// A bad value is ignored with a warning, and the patch still applies.
#[test]
fn a_bad_hint_is_ignored_with_a_warning() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let mods = tmp.path();
    write(
        mods,
        "m/qm.toml",
        r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.regex]
id = "m:r"
target = "t.lua"
pattern = '^anchor\n'
position = "after"
payload = "-- r\n"
stack = 3

[[patches]]
[patches.pattern]
id = "m:p"
target = "t.lua"
pattern = "anchor"
position = "after"
payload = "-- p"
stack = "middle"
"#,
    );
    let table = PatchTable::load(mods).expect("load");
    for id in ["m:r", "m:p"] {
        assert!(
            table
                .plan_report
                .warnings
                .iter()
                .any(|w| w.starts_with(&format!("{id}: `stack` must be"))),
            "{id}: {:?}",
            table.plan_report.warnings
        );
    }
    assert!(table
        .patches
        .iter()
        .all(|(p, _, _)| p.stack_hint().is_none()));
    assert!(table.prepare().hints().is_empty());
    let t = run_on(&table, "anchor\nend\n");
    assert_eq!(t.text, "anchor\n-- p\n-- r\nend\n");
}
