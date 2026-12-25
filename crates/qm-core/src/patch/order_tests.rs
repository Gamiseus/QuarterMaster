//! Patch ordering tests (plan 2d Task 0).
use super::*;
use crate::patch::{InsertPosition, OnFailurePolicy, PatternPatch, Target};

fn pat(mod_id: &str, id: &str, before: &[&str], after: &[&str]) -> Patch {
    Patch::Pattern(PatternPatch {
        group: None,
        pattern: "-- anchor".to_string(),
        position: InsertPosition::After,
        target: Target::Single("main.lua".to_string()),
        payload: format!("-- {mod_id}:{id}"),
        match_indent: false,
        times: Some(1),
        overwrite: false,
        id: Some(id.to_string()),
        name: Some(id.to_string()),
        description: None,
        requires: Vec::new(),
        priority: None,
        before: before.iter().map(|s| s.to_string()).collect(),
        after: after.iter().map(|s| s.to_string()).collect(),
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

fn entry(p: Patch, prio: Priority) -> (Patch, Priority, PathBuf) {
    let m = p.mod_id().unwrap_or("x").to_string();
    (p, prio, PathBuf::from(format!("{m}/qm.toml")))
}

/// Names in application order.
fn names(patches: &[(Patch, Priority, PathBuf)], r: &OrderResult) -> Vec<String> {
    r.order
        .iter()
        .map(|&i| patches[i].0.id().unwrap_or_default().to_string())
        .collect()
}

fn rule(patch: &str, before: &[&str], after: &[&str]) -> OrderRule {
    OrderRule {
        patch: patch.into(),
        before: before.iter().map(|s| s.to_string()).collect(),
        after: after.iter().map(|s| s.to_string()).collect(),
    }
}

#[test]
fn after_across_mods() {
    let patches = vec![
        entry(pat("hud", "overlay", &[], &["ai:targeting"]), 10),
        entry(pat("ai", "targeting", &[], &[]), 50),
        entry(pat("ai", "other", &[], &[]), 60),
    ];
    let r = order_patches(&patches, &[]);
    assert_eq!(names(&patches, &r), ["targeting", "overlay", "other"]);
}

#[test]
fn cycle_reported_and_broken_deterministically() {
    // a -> b -> c -> a by author rules, plus a profile rule c before a (same direction as the
    // author edge c -> a, which it strengthens). The weakest edge is an author edge; of a -> b and
    // b -> c, the one from the lower-priority patch (a, priority 10) is dropped.
    let make = || {
        vec![
            entry(pat("m1", "a", &["m2:b"], &[]), 10),
            entry(pat("m2", "b", &["m3:c"], &[]), 20),
            entry(pat("m3", "c", &["m1:a"], &[]), 30),
            entry(pat("m4", "free", &[], &[]), 15),
        ]
    };
    let rules = [rule("m3:c", &["m1:a"], &[])];
    let patches = make();
    let r = order_patches(&patches, &rules);
    assert_eq!(
        r.cycles,
        [vec![
            "m1:a".to_string(),
            "m2:b".to_string(),
            "m3:c".to_string()
        ]]
    );
    // With a -> b dropped: b -> c -> a remain.
    assert_eq!(names(&patches, &r), ["free", "b", "c", "a"]);
    assert_eq!(r.messages.len(), 1);
    assert!(
        r.messages[0]
            .1
            .starts_with("Patch order cycle: m1:a -> m2:b -> m3:c."),
        "{:?}",
        r.messages
    );
    for _ in 0..5 {
        assert_eq!(order_patches(&make(), &rules), r);
    }
}
