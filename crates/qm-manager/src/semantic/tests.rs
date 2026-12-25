use std::collections::HashMap;
use std::path::PathBuf;

use qm_core::patch::module::ModulePatch;
use qm_core::patch::table::PatchTable;
use qm_core::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};

use crate::conflict::{simulate_and_analyze_patches, DetectedConflict, SimulationReport};

fn pattern(
    mod_id: &str,
    id: &str,
    target: &str,
    anchor: &str,
    position: InsertPosition,
    payload: &str,
) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: anchor.to_string(),
        position,
        target: Target::Single(target.to_string()),
        payload: payload.to_string(),
        match_indent: false,
        times: Some(1),
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(id.to_string()),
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

fn after(mod_id: &str, id: &str, anchor: &str, payload: &str) -> Patch {
    pattern(
        mod_id,
        id,
        "main.lua",
        anchor,
        InsertPosition::After,
        payload,
    )
}

fn module(mod_id: &str, name: &str, content: &str) -> Patch {
    Patch::Module(ModulePatch {
        group: None,
        source: PathBuf::from(format!("{name}.lua")),
        before: None,
        name: name.to_string(),
        load_now: false,
        id: Some(format!("{mod_id}:module")),
        priority: None,
        on_failure: OnFailurePolicy::Warn,
        mod_id: Some(mod_id.to_string()),
        disabled: false,
        qm: Default::default(),
        display_source: String::new(),
        content: content.to_string(),
    })
}

fn table(patches: Vec<Patch>, files: &[(&str, &str)]) -> (PatchTable, HashMap<String, String>) {
    let mut t = PatchTable::default();
    for (i, p) in patches.into_iter().enumerate() {
        if let Patch::Pattern(pp) = &p {
            if let Target::Single(f) = &pp.target {
                t.targets.insert(f.clone());
            }
        }
        t.patches
            .push((p, 10 + i as i32, PathBuf::from(format!("M{i}/qm.toml"))));
    }
    let vanilla = files
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    (t, vanilla)
}

fn run(patches: Vec<Patch>, files: &[(&str, &str)]) -> SimulationReport {
    let (t, vanilla) = table(patches, files);
    simulate_and_analyze_patches(&t, &vanilla)
}

fn of_kind<'a>(r: &'a SimulationReport, kind: &str) -> Vec<&'a DetectedConflict> {
    r.conflicts.iter().filter(|c| c.kind == kind).collect()
}

const SETTINGS_SRC: &str = "\
-- top
-- bottom
function love.load()
  -- load
end
";

const PLAIN: &str = "function loadModSettings()
  read()
end";

/// A wrapper whose copy runs before another mod's definition, installed after it, drops
/// that definition.
#[test]
fn a_wrapper_installed_after_the_definition_it_missed_is_flagged() {
    let src = "-- top
-- middle
-- bottom
";
    let r = run(
        vec![
            after("to", "to:copy", "-- top", "local _orig = loadModSettings"),
            after("gcore", "gcore:settings", "-- middle", PLAIN),
            after(
                "to",
                "to:def",
                "-- bottom",
                "function loadModSettings()
  if _orig then _orig() end
end",
            ),
        ],
        &[("main.lua", src)],
    );
    let c = of_kind(&r, "capture_before_define");
    assert_eq!(c.len(), 1, "{:#?}", r.conflicts);
    assert_eq!(
        (c[0].mod_a_id.as_str(), c[0].mod_b_id.as_deref()),
        ("to", Some("gcore"))
    );
}

const RETURN_SRC: &str = "\
function love.keypressed(key)
  handle(key)
end
";

/// A `return` at function level in one patch hides another mod's code after it.
#[test]
fn code_after_another_patchs_return_never_runs() {
    let r = run(
        vec![
            after(
                "gdumper",
                "gdumper:keys",
                "function love.keypressed(key)",
                "  do return end",
            ),
            after("gcore", "gcore:keys", "  handle(key)", "  extra(key)"),
        ],
        &[("main.lua", RETURN_SRC)],
    );
    let e = of_kind(&r, "early_return_shadow");
    assert_eq!(e.len(), 1, "{:#?}", r.conflicts);
    assert_eq!(
        (e[0].mod_a_id.as_str(), e[0].mod_b_id.as_deref()),
        ("gcore", Some("gdumper"))
    );
    assert!(
        e[0].description
            .contains("returns from `love.keypressed` at main.lua line 2"),
        "{}",
        e[0].description
    );
}

// Task 37b checks.

const SAVE_MERGE: &str = "function saveA()
  local ok, loaded = pcall(love.filesystem.load, \"mod_settings.lua\")
  love.filesystem.write(\"mod_settings.lua\", ser(merged))
end";
const SAVE_PLAIN: &str = "function saveB()
  love.filesystem.write(\"mod_settings.lua\", ser(modSettings))
end";

/// Two mods write one file; the one that does not read it first drops the other's data.
#[test]
fn two_mods_writing_one_file_are_flagged() {
    let r = run(
        vec![
            after("to", "to:save", "-- top", SAVE_MERGE),
            after("gcore", "gcore:save", "-- bottom", SAVE_PLAIN),
        ],
        &[("main.lua", SETTINGS_SRC)],
    );
    let w = of_kind(&r, "shared_file_writer");
    assert_eq!(w.len(), 1, "{:#?}", r.conflicts);
    assert_eq!(w[0].severity, "warning");
    assert_eq!(
        (w[0].mod_a_id.as_str(), w[0].mod_b_id.as_deref()),
        ("to", Some("gcore"))
    );
    assert!(w[0].id.ends_with("@mod_settings.lua"), "{}", w[0].id);
    assert!(
        w[0].description.contains("'gcore' writes the whole file without reading it first, so it drops what 'to' saved there."),
        "{}",
        w[0].description
    );

    // Both read first: a note.
    let r = run(
        vec![
            after("to", "to:save", "-- top", SAVE_MERGE),
            after(
                "gcore",
                "gcore:save",
                "-- bottom",
                &SAVE_MERGE.replace("saveA", "saveB"),
            ),
        ],
        &[("main.lua", SETTINGS_SRC)],
    );
    let w = of_kind(&r, "shared_file_writer");
    assert_eq!(w.len(), 1, "{:#?}", r.conflicts);
    assert_eq!(w[0].severity, "info");
    assert!(
        w[0].description.contains("Both read the file first"),
        "{}",
        w[0].description
    );

    // Neither: a warning; a module counts as a writer, and the name's case does not matter.
    let m = module(
        "gmenu",
        "includes/gmenu_core",
        "function save() love.filesystem.write('Mod_Settings.lua', s) end\n",
    );
    let r = run(
        vec![after("gcore", "gcore:save", "-- bottom", SAVE_PLAIN), m],
        &[("main.lua", SETTINGS_SRC)],
    );
    let w = of_kind(&r, "shared_file_writer");
    assert_eq!(w.len(), 1, "{:#?}", r.conflicts);
    assert!(
        w[0].description.contains("Neither reads the file first"),
        "{}",
        w[0].description
    );
}

// Task 37c checks.
