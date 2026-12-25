use super::*;
use crate::conflict::{simulate_and_analyze_patches, DetectedConflict, SimulationReport};
use qm_core::patch::{OnFailurePolicy, Priority, Target};
use std::collections::HashMap;
use std::path::PathBuf;

fn pattern(mod_id: &str, id: &str, anchor: &str, position: InsertPosition, payload: &str) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: anchor.to_string(),
        position,
        target: Target::Single("main.lua".to_string()),
        payload: payload.to_string(),
        match_indent: false,
        times: None,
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

fn once(mut p: Patch) -> Patch {
    if let Patch::Pattern(x) = &mut p {
        x.times = Some(1);
    }
    p
}

fn simulate(patches: Vec<(Patch, Priority)>, src: &str) -> SimulationReport {
    let mut table = PatchTable::default();
    table.targets.insert("main.lua".to_string());
    for (i, (p, prio)) in patches.into_iter().enumerate() {
        table
            .patches
            .push((p, prio, PathBuf::from(format!("M{i}/qm.toml"))));
    }
    let vanilla = HashMap::from([("main.lua".to_string(), src.to_string())]);
    simulate_and_analyze_patches(&table, &vanilla)
}

fn conflict_of<'r>(r: &'r SimulationReport, patch: &str) -> &'r DetectedConflict {
    r.conflicts
        .iter()
        .find(|c| c.patch_a_id == patch && c.consumer.is_some())
        .unwrap_or_else(|| panic!("no conflict with a consumer for {patch}: {:?}", r.conflicts))
}

const SRC: &str = "function f()\n  x()\n  y()\n  z()\nend\n";

/// B rewrites both lines of A's two-line pattern but writes A's anchor line back.
#[test]
fn reemitted_anchor_line() {
    let r = simulate(
        vec![
            (
                once(pattern(
                    "b",
                    "b:1",
                    "  x()\n  y()",
                    InsertPosition::At,
                    "  x2()\n  y()",
                )),
                10,
            ),
            (
                once(pattern(
                    "a",
                    "a:1",
                    "  x()\n  y()",
                    InsertPosition::After,
                    "  a()",
                )),
                20,
            ),
        ],
        SRC,
    );
    let c = conflict_of(&r, "a:1");
    let info = c.consumer.as_ref().unwrap();
    assert_eq!(info.kind, ConsumerKind::Reemitted);
    assert_eq!(info.patch_id, "b:1");
    assert_eq!(info.site_line, 3);
    assert_eq!(info.old_text, "y()");
    assert_eq!(info.new_text.as_deref(), Some("  y()"));
    let h = r.losses[0].rung.as_ref().unwrap();
    assert_eq!(
        (h.patch_id.as_str(), h.within.as_str(), h.pattern.as_str()),
        ("a:1", "b:1", "y()")
    );
}
