use super::*;
use crate::conflict::simulate_and_analyze_patches;
use qm_core::patch::plan::ModMeta;
use qm_core::patch::table::PatchTable;
use qm_core::patch::{InsertPosition, OnFailurePolicy, Patch, PatternPatch, Target};
use std::collections::HashMap;
use std::path::PathBuf;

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

fn pat(target: &str, id: &str, anchor: &str, position: InsertPosition, payload: &str) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: anchor.to_string(),
        position,
        target: Target::Single(target.to_string()),
        payload: payload.to_string(),
        match_indent: false,
        times: None,
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(format!("name of {id}")),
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

/// Patches run in the order given.
fn table(patches: Vec<Patch>, mode: StackMode) -> PatchTable {
    let mut t = PatchTable::default();
    for (i, p) in patches.into_iter().enumerate() {
        if let Patch::Pattern(x) = &p {
            if let Target::Single(f) = &x.target {
                t.targets.insert(f.clone());
            }
        }
        let folder = p.mod_id().unwrap_or("m").to_string();
        t.patches.push((
            p,
            10 * (i as i32 + 1),
            PathBuf::from(folder).join("qm.toml"),
        ));
    }
    t.mods = vec![meta("gcore", &[], 0), meta("to", &["gcore"], 1)];
    t.stack_mode = mode;
    t
}

fn stacks(t: &PatchTable, file: &str, src: &str) -> Vec<SharedStack> {
    let vanilla = HashMap::from([(file.to_string(), src.to_string())]);
    let r = simulate_and_analyze_patches(t, &vanilla);
    r.files_touched
        .into_iter()
        .find(|f| f.target_file == file)
        .map(|f| f.stacks)
        .unwrap_or_default()
}

fn ids(blocks: &[StackBlock]) -> Vec<&str> {
    blocks.iter().map(|b| b.patch_id.as_str()).collect()
}

const SRC: &str = "function love.load()\n  setup()\nend\n";

fn borderless_like() -> Vec<Patch> {
    vec![
        pat(
            "conf.lua",
            "gcore:1",
            "  setup()",
            InsertPosition::After,
            "  gcore_after()",
        ),
        pat(
            "conf.lua",
            "to:1",
            "  setup()",
            InsertPosition::After,
            "  to_after()",
        ),
        pat(
            "conf.lua",
            "to:2",
            "  setup()",
            InsertPosition::Before,
            "  to_before()",
        ),
        pat(
            "conf.lua",
            "gcore:2",
            "  setup()",
            InsertPosition::Before,
            "  gcore_before()",
        ),
    ]
}

#[test]
fn legacy_lists_stacks_in_the_older_order() {
    let s = stacks(
        &table(borderless_like(), StackMode::Legacy),
        "conf.lua",
        SRC,
    );
    assert_eq!(s.len(), 2, "{s:#?}");
    let before = &s[0];
    assert_eq!(before.side, Side::Before);
    assert_eq!(ids(&before.blocks), ["to:2", "gcore:2"]);
    assert_eq!(before.legacy, ["to:2", "gcore:2"]);
    assert!(!before.moved);
    let after = &s[1];
    assert_eq!(after.side, Side::After);
    assert_eq!(after.mode, StackMode::Legacy);
    assert_eq!(after.target_file, "conf.lua");
    assert_eq!(after.anchor_text, "setup()");
    assert_eq!(after.site_label, "in love.load");
    assert_eq!(ids(&after.blocks), ["to:1", "gcore:1"]);
    assert_eq!(after.legacy, ["to:1", "gcore:1"]);
    assert!(!after.moved);
    assert!(after.blocks.iter().all(|b| b.reason.is_none()));
    // The before stack, the shared line, the after stack.
    assert_eq!((before.file_line, after.file_line), (4, 4));
    assert_eq!(
        (before.blocks[0].first_line, before.blocks[1].last_line),
        (2, 3)
    );
    assert_eq!(
        (after.blocks[0].first_line, after.blocks[1].last_line),
        (5, 6)
    );
    assert_eq!(after.blocks[0].patch_name, "name of to:1");
    assert_eq!(after.blocks[0].mod_id, "to");
}
