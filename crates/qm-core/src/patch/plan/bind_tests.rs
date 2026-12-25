//! The binding matrix (§7.1) and the drift policy for the legacy fields (§7.2).

use super::*;

/// A pattern patch of mod `m` with id `id`.
fn pat(m: &str, id: &str, pattern: &str, payload: &str) -> Patch {
    let mut p: Patch = serde_json::from_value(serde_json::json!({"pattern": {
        "id": id, "target": "main.lua", "pattern": pattern, "position": "after",
        "payload": payload}}))
    .unwrap();
    p.set_metadata(m.to_string(), id.to_string(), None);
    p
}

/// One raw patch: the patch, its toml and its ordinal.
struct P(Patch, &'static str, u32);

/// A raw load of `mods`, each with its patches, in order.
fn raw_of(mods: Vec<(&str, Vec<P>)>) -> RawLoad {
    let mut raw = RawLoad::default();
    for (ix, (id, patches)) in mods.into_iter().enumerate() {
        raw.mods.push(ModMeta {
            id: id.to_string(),
            folder: id.to_string(),
            manifest_ok: true,
            loader_index: ix as u32,
            version: Some("1.0.0".into()),
            ..ModMeta::default()
        });
        for P(patch, source, ordinal) in patches {
            raw.patches.push(RawPatch {
                patch,
                base_priority: 10,
                explicit_priority: None,
                path: PathBuf::from(format!("{id}/{source}")),
                vars: HashMap::new(),
                mod_ix: ix as u32,
                source: source.to_string(),
                ordinal,
            });
        }
    }
    raw
}

/// A ref to `id` of mod `m` with the fingerprint of `like` (None: no fingerprint).
fn rf(m: &str, id: &str, like: Option<(&Patch, &str, u32)>) -> PatchRef {
    PatchRef {
        id: id.to_string(),
        mod_id: m.to_string(),
        fp: like.map(|(p, s, o)| p.fingerprint(Path::new(""), s, o)),
    }
}

fn ambiguous(ids: &[&str]) -> BindingStatus {
    BindingStatus::Ambiguous {
        candidates: ids.iter().map(|s| s.to_string()).collect(),
    }
}

/// Mods `m` (patches m:1, m:2, m:3 at "a", "b", "c") and `o` (o:1 at "d"), and a plan.
fn world() -> (RawLoad, LoadOrderPlan) {
    let raw = raw_of(vec![
        (
            "m",
            vec![
                P(pat("m", "m:1", "a", "-- 1"), "qm.toml", 1),
                P(pat("m", "m:2", "b", "-- 2"), "qm.toml", 2),
                P(pat("m", "m:3", "c", "-- 3"), "qm.toml", 3),
            ],
        ),
        ("o", vec![P(pat("o", "o:1", "d", "-- o"), "qm.toml", 1)]),
    ]);
    let plan = LoadOrderPlan {
        profile_id: "p".into(),
        generated_at: "now".into(),
        enabled_mods: vec!["m".into(), "o".into()],
        ..LoadOrderPlan::default()
    };
    (raw, plan)
}

fn applied(raw: &RawLoad, plan: &LoadOrderPlan) -> Applied {
    apply_plan_with(
        raw,
        &PlanLoad {
            plan: Some(plan.clone()),
            ..PlanLoad::default()
        },
        FpMode::All,
    )
}

fn disabled(a: &Applied) -> Vec<String> {
    a.patches
        .iter()
        .filter(|(p, _, _)| p.is_disabled())
        .map(|(p, _, _)| p.id().unwrap_or_default().to_string())
        .collect()
}

/// The refs of `cases`: (entry, ref).
fn with_refs(plan: &LoadOrderPlan, cases: &[(&str, PatchRef)]) -> LoadOrderPlan {
    let mut p = plan.clone();
    for (k, r) in cases {
        p.refs.insert(k.to_string(), r.clone().into());
    }
    p
}

fn status(a: &Applied, key: &str) -> Vec<BindingStatus> {
    a.report
        .bindings
        .iter()
        .filter(|b| b.key == key)
        .map(|b| b.status.clone())
        .collect()
}

/// A ref whose fingerprint matches m:2 under the old id `m:old`.
fn moved_ref(payload_changed: bool) -> PatchRef {
    let like = if payload_changed {
        pat("m", "m:old", "b", "-- 2 old")
    } else {
        pat("m", "m:old", "b", "-- 2")
    };
    rf("m", "m:old", Some((&like, "qm.toml", 2)))
}

#[test]
fn drift_policy_disable() {
    let (raw, mut plan) = world();
    let m2 = pat("m", "m:2", "b", "-- 2");
    let drifted_like = pat("m", "m:2", "b", "-- 2 old");

    // No ref: by name, as before.
    plan.disabled_patches = vec!["m:2".to_string().into()];
    let a = applied(&raw, &plan);
    assert_eq!(disabled(&a), ["m:2"]);
    assert!(a.report.bindings.is_empty());

    // Bound.
    let p = with_refs(&plan, &[("m:2", rf("m", "m:2", Some((&m2, "qm.toml", 2))))]);
    let a = applied(&raw, &p);
    assert_eq!(disabled(&a), ["m:2"]);
    assert_eq!(status(&a, "disable:m:2"), [BindingStatus::Bound]);

    // Drifted: stays off, flagged.
    let p = with_refs(
        &plan,
        &[("m:2", rf("m", "m:2", Some((&drifted_like, "qm.toml", 2))))],
    );
    let a = applied(&raw, &p);
    assert_eq!(disabled(&a), ["m:2"]);
    assert_eq!(
        status(&a, "disable:m:2"),
        [BindingStatus::Drifted {
            anchor: false,
            payload: true
        }]
    );
    assert!(a.report.bindings[0].detail.contains("stays off"));

    // Rebound: the new id is off.
    plan.disabled_patches = vec!["m:old".to_string().into()];
    let p = with_refs(&plan, &[("m:old", moved_ref(false))]);
    let a = applied(&raw, &p);
    assert_eq!(disabled(&a), ["m:2"]);
    assert!(matches!(
        status(&a, "disable:m:old")[..],
        [BindingStatus::Rebound { .. }]
    ));
    assert_eq!(a.report.bindings[0].new_id.as_deref(), Some("m:2"));

    // Anchor-only: nothing new is turned off (D20).
    let p = with_refs(&plan, &[("m:old", moved_ref(true))]);
    let a = applied(&raw, &p);
    assert!(disabled(&a).is_empty());
    assert_eq!(status(&a, "disable:m:old"), [ambiguous(&["m:2"])]);

    // Missing: nothing.
    let gone = rf(
        "m",
        "m:old",
        Some((&pat("m", "q", "zz", "-- zz"), "qm.toml", 9)),
    );
    let p = with_refs(&plan, &[("m:old", gone)]);
    let a = applied(&raw, &p);
    assert!(disabled(&a).is_empty());
    assert_eq!(status(&a, "disable:m:old"), [BindingStatus::Missing]);

    // Mod off: Waiting, and a fix id from fix_of.
    plan.disabled_patches = vec!["x:1".to_string().into()];
    let mut p = with_refs(&plan, &[("x:1", rf("x", "x:1", None))]);
    p.fix_of
        .insert("disable:x:1".into(), "fx_1".to_string().into());
    let a = applied(&raw, &p);
    assert!(disabled(&a).is_empty());
    assert_eq!(a.report.bindings[0].fix_id, "fx_1");
    assert_eq!(a.report.bindings[0].detail, "Waiting for x");
    assert_eq!(
        status(&a, "disable:x:1"),
        [BindingStatus::Waiting {
            mods: vec!["x".into()]
        }]
    );
}
