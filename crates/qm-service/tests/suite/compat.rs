//! Compatibility mods through the service: `compat_changes_get`, the simulation overview
//! and "Save as compatibility patch".
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::{idle, FAKE_PID};
use qm_core::lenient::Lenient;
use qm_core::patch::anchor::Rung;
use qm_core::patch::order::OrderRule;
use qm_core::patch::InsertPosition;
use qm_manager::fixes::{self, FixEventKind, FixSource};
use qm_manager::SimulationReport;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{
    CompatEquivalence, CompatExportPreview, CompatExportRequest, ErrorKind, FixChangeDraft,
    FixDraft, JournalUndoChoice, Loadable, Service,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAIN: &str =
    "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nfunction f()\n  x()\n  y()\nend\n";

struct Ctx {
    fx: support::Fixture,
    svc: Service,
    probe: Arc<FakeProbe>,
}

fn pat(pattern: &str, payload: &str, extra: &str) -> String {
    format!(
        "[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = {pattern:?}\nposition = \"after\"\nmatch_indent = false\npayload = {payload:?}\n{extra}\n"
    )
}

/// `mods` as (id, name, requires, qm.toml body), all enabled. Every cache is warm.
fn world(mods: &[(&str, &str, &[&str], String)]) -> Ctx {
    world_with(mods, &[])
}

/// `world` with a mod.json `load_priority` for the mods in `prios`.
fn world_with(mods: &[(&str, &str, &[&str], String)], prios: &[(&str, i32)]) -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", MAIN), ("conf.lua", "t.console = false\n")]);
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        probe.clone(),
    )
    .with_net(NetPolicy::deny_all());
    for (id, name, requires, body) in mods {
        let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
        std::fs::create_dir_all(&dir).unwrap();
        let requires: serde_json::Map<String, serde_json::Value> = requires
            .iter()
            .map(|r| (r.to_string(), serde_json::json!(">=1.0.0")))
            .collect();
        let mut json = serde_json::json!({"id": id, "name": name, "version": "1.0.0",
            "relationships": {"requires": requires}});
        if let Some((_, prio)) = prios.iter().find(|(m, _)| m == id) {
            json["load_priority"] = (*prio).into();
        }
        std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
        std::fs::write(
            dir.join("qm.toml"),
            format!("[manifest]\nversion = \"1.0.0\"\n\n{body}"),
        )
        .unwrap();
        fx.paths.import_mod_from_path(&dir, None, false).unwrap();
    }
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|m| m.0.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    Ctx { fx, svc, probe }
}

#[test]
fn compat_changes_reach_the_simulation_and_the_mod_view() {
    // fixpack requires base only: its disable applies, its `after` on lib and its own rung
    // within lib are refused.
    let rung = "[[patches.pattern.anchors]]\nwithin = \"lib:main_lua:1\"\npattern = \"  -- L\"\n";
    let fixpack = format!(
        "{}[[overrides]]\npatch = \"base:main_lua:1\"\ndisable = true\n\n[[overrides]]\npatch = \"base:main_lua:1\"\nafter = [\"lib:main_lua:1\"]\n",
        pat("  y()", "  -- C", rung)
    );
    let c = world(&[
        ("lib", "Lib", &[], pat("  x()", "  -- L", "")),
        ("base", "Base", &[], pat("  x()", "  -- A", "")),
        ("fixpack", "Fixpack", &["base"], fixpack),
    ]);

    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let text = &report.traces["main.lua"].text;
    assert!(!text.contains("-- A"), "{text}");
    assert!(text.contains("  y()\n  -- C"), "{text}");
    assert_eq!(report.overrides.len(), 2, "{:#?}", report.overrides);

    let Loadable::Ready(view) = c.svc.compat_changes_get("fixpack").unwrap() else {
        panic!("the simulation is cached");
    };
    let applied: Vec<(&str, &str)> = view
        .applied
        .iter()
        .map(|o| (o.target.as_str(), o.action.as_str()))
        .collect();
    assert_eq!(applied, [("base:main_lua:1", "disable")]);
    assert_eq!(view.rejected.len(), 1);
    assert_eq!(view.rejected[0].status, "rejected_not_required");
    assert_eq!(
        view.rejected[0].detail,
        "Fixpack lists a change to base:main_lua:1 that refers to Lib but does not require Lib; QuarterMaster ignores it"
    );
    assert_eq!(view.rejected_rungs.len(), 1, "{:#?}", view.rejected_rungs);
    let r = &view.rejected_rungs[0];
    assert_eq!(
        (r.patch_id.as_str(), r.reason.as_str()),
        ("fixpack:main_lua:1", "not_required")
    );
    assert_eq!(
        r.detail,
        "Fixpack places code inside Lib's change but does not require Lib; QuarterMaster uses its own line"
    );

    // The mod's patch rows carry who changed each patch, as the engine bound it.
    let Loadable::Ready(rows) = c.svc.mod_patches_get("base").unwrap() else {
        panic!("the simulation is cached");
    };
    assert_eq!(rows.len(), 1, "{rows:#?}");
    assert_eq!(rows[0].changed_by, ["fixpack"]);
    let Loadable::Ready(rows) = c.svc.mod_patches_get("lib").unwrap() else {
        panic!("the simulation is cached");
    };
    assert!(rows.iter().all(|r| r.changed_by.is_empty()));

    // Another mod has none of them.
    let Loadable::Ready(view) = c.svc.compat_changes_get("lib").unwrap() else {
        panic!("the simulation is cached");
    };
    assert!(view.applied.is_empty() && view.rejected.is_empty() && view.rejected_rungs.is_empty());

    // The overview carries the reports too.
    let Loadable::Ready(overview) = c.svc.simulation_get() else {
        panic!("the simulation is cached");
    };
    assert_eq!(overview.overrides, report.overrides);

    let err = c.svc.compat_changes_get("nope").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

// ---- Save as compatibility patch ----

const G1: &str = "gcore:main_lua:1";
const T1: &str = "tactical_overhaul:main_lua:1";
const T2: &str = "tactical_overhaul:main_lua:2";

fn draft(change: FixChangeDraft) -> FixDraft {
    FixDraft {
        change,
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

fn make(c: &Ctx, change: FixChangeDraft) -> String {
    let id = c.svc.fix_create(draft(change)).unwrap().id;
    idle(&c.svc);
    id
}

fn req(fix_ids: &[String], name: &str) -> CompatExportRequest {
    CompatExportRequest {
        fix_ids: fix_ids.to_vec(),
        name: name.to_string(),
    }
}

/// The patched text of every file the simulation touches.
fn texts(c: &Ctx) -> BTreeMap<String, String> {
    texts_of(&qm_service::testing::simulation_report(&c.svc).unwrap())
}

fn texts_of(r: &SimulationReport) -> BTreeMap<String, String> {
    r.traces
        .iter()
        .map(|(k, t)| (k.clone(), t.text.clone()))
        .collect()
}

/// GCore and Tactical Overhaul (which requires GCore), both after `  x()`, and a second
/// Tactical Overhaul patch after `  y()`. `to_extra` goes into Tactical Overhaul's first patch.
fn reemit_world(to_extra: &str, more: &[(&str, &str, &[&str], String)]) -> Ctx {
    let mut mods = vec![
        ("gcore", "GCore", &[][..], pat("  x()", "  -- G", "")),
        (
            "tactical_overhaul",
            "Tactical Overhaul",
            &["gcore"][..],
            format!(
                "{}{}",
                pat("  x()", "  -- T", to_extra),
                pat("  y()", "  -- T2", "")
            ),
        ),
    ];
    mods.extend(more.iter().cloned());
    world(&mods)
}

/// Installs the preview's files as the user would, enables the mod and removes `fix_ids`,
/// then activates: the real post-install state.
fn install_by_hand(c: &Ctx, preview: &CompatExportPreview, fix_ids: &[String]) {
    let dir = c.fx.tmp.path().join("by_hand").join(&preview.mod_id);
    std::fs::create_dir_all(&dir).unwrap();
    for f in &preview.files {
        std::fs::write(dir.join(&f.name), &f.text).unwrap();
    }
    c.fx.paths.import_mod_from_path(&dir, None, false).unwrap();
    let mut p = c.fx.paths.get_profile("default").unwrap();
    for id in fix_ids {
        fixes::remove(&mut p, id).unwrap();
    }
    fixes::sync_legacy(&mut p);
    p.enabled_mods.push(preview.mod_id.clone());
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    idle(&c.svc);
}

/// Every file under `root` (relative path -> bytes), skipping `skip`.
fn tree(root: &Path, skip: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p == skip {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
            } else {
                let bytes = std::fs::read(&p).unwrap();
                out.insert(p.strip_prefix(root).unwrap().to_path_buf(), bytes);
            }
        }
    }
    out
}

#[test]
fn compat_export_identical_and_undo() {
    let c = reemit_world("", &[]);
    let vanilla = texts(&c);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let rule = OrderRule {
        patch: T1.into(),
        before: vec![G1.into()],
        after: Vec::new(),
    };
    let order = make(&c, FixChangeDraft::Order { rule });
    let before = texts(&c);
    assert_ne!(before, vanilla, "the fixes change the game code");

    let ids = vec![off.clone(), order.clone()];
    let preview = c.svc.compat_export_preview(req(&ids, "")).unwrap();
    assert_eq!(preview.mod_id, "compat_tactical_overhaul_gcore");
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(preview.included, ids);
    assert!(preview.refused.is_empty());
    let req_ids: Vec<&str> = preview.requires.iter().map(|r| r.mod_id.as_str()).collect();
    assert_eq!(req_ids, ["tactical_overhaul", "gcore"]);
    assert_eq!(preview.requires[1].range, ">=1.0.0");
    assert_eq!(
        preview.requires[1].reasons,
        ["it runs a patch before or after GCore's patch"]
    );
    assert_eq!(
        preview.name,
        "Compatibility patch for Tactical Overhaul and GCore"
    );
    let names: Vec<&str> = preview.files.iter().map(|f| f.name.as_str()).collect();
    assert_eq!(names, ["mod.json", "qm.toml", "README.txt"]);
    // The mod lists the QuarterMaster features its qm.toml uses.
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(mod_json["qm_features"], serde_json::json!(["overrides"]));
    assert!(mod_json.get("min_qm").is_none(), "{mod_json}");
    let toml = &preview.files[1].text;
    let entries = toml.lines().filter(|l| *l == "[[overrides]]").count();
    assert_eq!(entries, 2, "{toml}");
    assert!(toml.contains("[overrides.fingerprint]"), "{toml}");
    assert!(toml.ends_with("ordinal = 1\n"), "{toml}");
    let readme = &preview.files[2].text;
    assert!(
        readme.contains("- GCore 1.0.0 or newer: it runs a patch"),
        "{readme}"
    );
    // Nothing was written by the preview.
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fixes.len(), 2);
    assert!(!c.fx.paths.library_dir.join(&preview.mod_id).exists());

    let done = c.svc.compat_export(req(&ids, "")).unwrap();
    idle(&c.svc);
    assert_eq!(done.mod_id, preview.mod_id);
    assert_eq!(done.version, "1.0.0");
    assert_eq!(done.removed_fix_ids, ids);
    assert_eq!(texts(&c), before, "byte-identical game code");
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(p.fixes.is_empty());
    assert!(p.disabled_patches.is_empty() && p.patch_order.is_empty());
    assert!(p.enabled_mods.contains(&done.mod_id));
    let entry = p.fix_journal.last().and_then(|e| e.ok()).unwrap();
    assert_eq!(entry.op, "compat_export");
    assert_eq!(entry.mods_enabled, std::slice::from_ref(&done.mod_id));
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let statuses: Vec<&str> = report.overrides.iter().map(|o| o.status.as_str()).collect();
    assert_eq!(statuses, ["applied", "applied"], "{:#?}", report.overrides);

    // Undo: the fixes come back and the mod is off.
    let at = u32::try_from(p.fix_journal.len() - 1).unwrap();
    // Its preview lists both and, with nothing newer in the way, needs no choice.
    let file = c.fx.paths.profiles_dir.join("default").join("profile.json");
    let saved = std::fs::read(&file).unwrap();
    let ask = c.svc.fix_journal_undo_preview(at).unwrap();
    assert_eq!(ask.op, "compat_export");
    assert_eq!(ask.label, entry.label);
    assert_eq!(ask.restores.len(), 2, "{:?}", ask.restores);
    assert_eq!(ask.turns_off_mods, std::slice::from_ref(&preview.name));
    assert!(ask.clashes.is_empty() && ask.impact_pause.is_none());
    let keep = ask.impact_keep.expect("the simulation is ready");
    assert!(keep.files_changed.is_empty(), "{:?}", keep.files_changed);
    assert!(!keep.breaks_file);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        saved,
        "the preview saves nothing"
    );
    c.svc.fix_journal_undo(at, None).unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    let mut back: Vec<String> = fixes::fixes(&p).map(|f| f.id.clone()).collect();
    back.sort();
    let mut want = ids.clone();
    want.sort();
    assert_eq!(back, want);
    assert!(!p.enabled_mods.contains(&done.mod_id));
    assert!(p
        .fix_journal
        .iter()
        .all(|e| e.ok().is_some_and(|e| e.op != "compat_export")));
    assert_eq!(texts(&c), before);
}

#[test]
fn export_preview_equals_post_install() {
    // Equivalent: an anchor fix that puts T inside GCore's change.
    let c = reemit_world("", &[]);
    let vanilla = texts(&c);
    let rung = Rung {
        within: Some(G1.into()),
        pattern: Some("  -- G".into()),
        exact: true,
        position: Some(InsertPosition::After),
        ..Rung::default()
    };
    let anchor = make(
        &c,
        FixChangeDraft::Anchor {
            patch_id: T1.into(),
            anchors: vec![rung],
            sites: Vec::new(),
        },
    );
    assert_ne!(texts(&c), vanilla, "the fix changes the game code");
    let ids = vec![anchor];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "R1")).unwrap();
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(
        preview.requires[1].reasons,
        ["it places code next to GCore's change"]
    );
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["qm_features"],
        serde_json::json!(["overrides", "anchors"])
    );
    let previewed = texts_of(&report.unwrap());
    install_by_hand(&c, &preview, &ids);
    assert_eq!(texts(&c), previewed);

    // Differs: a later compat mod's priority beats the exported one, not the profile's.
    let fixpack = "[[overrides]]\npatch = \"tactical_overhaul:main_lua:1\"\npriority = 10\n";
    let c = reemit_world(
        "",
        &[(
            "zz_fixpack",
            "Fixpack",
            &["tactical_overhaul"],
            fixpack.to_string(),
        )],
    );
    let plain = texts(&c);
    let prio = make(
        &c,
        FixChangeDraft::Priority {
            patch_id: T1.into(),
            priority: 90,
        },
    );
    let fixed = texts(&c);
    assert_ne!(fixed, plain, "the profile's priority wins over the fixpack");
    let ids = vec![prio];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "")).unwrap();
    assert_eq!(
        preview.equivalence,
        CompatEquivalence::Differs {
            files: vec!["main.lua".into()]
        }
    );
    let previewed = texts_of(&report.unwrap());
    assert_eq!(previewed, plain, "the fixpack wins again");
    install_by_hand(&c, &preview, &ids);
    let installed = texts(&c);
    assert_eq!(installed, previewed);
    let differs: Vec<&String> = installed
        .iter()
        .filter(|(k, v)| fixed.get(*k) != Some(*v))
        .map(|(k, _)| k)
        .collect();
    assert_eq!(differs, ["main.lua"], "the same verdict");
}

/// An anchor fix on a regex patch exports with `regex_anchors` in `qm_features`, and the
/// installed mod gives the same game code.
#[test]
fn export_of_a_regex_anchor_fix_lists_regex_anchors() {
    let regex = r#"[[patches]]
[patches.regex]
target = "main.lua"
pattern = '(?m)^  x\(\)\n'
position = "after"
payload = "  -- T\n"
"#;
    let c = world(&[
        ("gcore", "GCore", &[][..], pat("  x()", "  -- G", "")),
        (
            "tactical_overhaul",
            "Tactical Overhaul",
            &["gcore"][..],
            regex.to_string(),
        ),
    ]);
    let before = texts(&c);
    let rung = Rung {
        within: Some(G1.into()),
        edge: Some(qm_core::patch::anchor::Edge::End),
        ..Rung::default()
    };
    let anchor = make(
        &c,
        FixChangeDraft::Anchor {
            patch_id: T1.into(),
            anchors: vec![rung],
            sites: Vec::new(),
        },
    );
    let fixed = texts(&c);
    assert_ne!(fixed, before, "the fix changes the game code");
    let want = "  x()\n  -- G\n  -- T\n";
    assert!(fixed["main.lua"].contains(want), "{fixed:?}");
    let ids = vec![anchor];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "Regex")).unwrap();
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["qm_features"],
        serde_json::json!(["overrides", "anchors", "regex_anchors"])
    );
    let previewed = texts_of(&report.unwrap());
    install_by_hand(&c, &preview, &ids);
    assert_eq!(texts(&c), previewed);
    assert_eq!(previewed, fixed);
}

#[test]
fn export_recomputes_solver() {
    let mods = [
        ("gcore", "GCore", &[][..], pat("  x()", "  -- G", "")),
        (
            "tactical_overhaul",
            "Tactical Overhaul",
            &["gcore"][..],
            pat("  x()", "  -- T", ""),
        ),
    ];
    let c = world_with(&mods, &[("gcore", 10), ("tactical_overhaul", 80)]);
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.mod_priorities.insert("gcore".into(), 15);
    c.fx.paths.save_profile(&p).unwrap();
    c.svc.profile_activate("default").unwrap();
    idle(&c.svc);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T1.into(),
        },
    );
    let (preview, plan, _) =
        qm_service::testing::compat_export_work(&c.svc, &req(&[off], "")).unwrap();
    let plan = plan.unwrap();
    let id = preview.mod_id.as_str();
    assert_eq!(id, "compat_tactical_overhaul");
    // Priority 50 would put it before Tactical Overhaul (80); its load_after does not.
    assert_eq!(plan.enabled_mods, ["gcore", "tactical_overhaul", id]);
    let prio = |m: &str| plan.mod_priority(&[m]);
    assert_eq!(
        (prio("gcore"), prio("tactical_overhaul"), prio(id)),
        (Some(15), Some(80), Some(50))
    );
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["relationships"]["load_after"],
        serde_json::json!(["tactical_overhaul"])
    );
}

#[test]
fn compat_export_writes_only_under_app_data() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let root = c.fx.tmp.path();
    let data = c.fx.paths.root_dir.clone();
    let outside = tree(root, &data);

    // A name with path characters is cleaned; the id never comes from it.
    let name = "..\\..\\Evil/name";
    let preview = c
        .svc
        .compat_export_preview(req(std::slice::from_ref(&off), name))
        .unwrap();
    assert_eq!(preview.name, "Evilname");
    assert_eq!(preview.mod_id, "compat_tactical_overhaul");
    let done = c.svc.compat_export(req(&[off], name)).unwrap();
    idle(&c.svc);

    assert_eq!(
        tree(root, &data),
        outside,
        "nothing written outside the app data"
    );
    let lib = c.fx.paths.library_dir.join(&done.mod_id).join("1.0.0");
    assert!(lib.join("qm.toml").is_file() && lib.join("README.txt").is_file());
    assert!(
        Path::new(&done.shown_path).starts_with(&data),
        "{}",
        done.shown_path
    );
    let mod_json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(lib.join("mod.json")).unwrap()).unwrap();
    assert_eq!(mod_json["name"], "Evilname");
    assert!(!data
        .join("tmp")
        .join(format!("compat-{}", done.mod_id))
        .exists());
}

#[test]
fn adjusted_copy_is_refused() {
    let c = reemit_world("", &[]);
    c.svc
        .glue_patch_create(T2, "  x()", InsertPosition::After)
        .unwrap();
    idle(&c.svc);
    let view = c.svc.fixes_list().unwrap();
    let copy = view
        .fixes
        .iter()
        .find(|f| f.kind == "adjusted_copy")
        .unwrap();
    assert!(!copy.can_export);
    let ids = vec![copy.id.clone()];
    let preview = c.svc.compat_export_preview(req(&ids, "")).unwrap();
    assert_eq!(preview.refused.len(), 1);
    assert_eq!(
        preview.refused[0].reason,
        "An adjusted copy cannot be saved as a compatibility patch."
    );
    assert!(matches!(
        preview.equivalence,
        CompatEquivalence::NotChecked { .. }
    ));
    let err = c.svc.compat_export(req(&ids, "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);

    // With a fix that can be saved, the copy still blocks the export.
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T1.into(),
        },
    );
    let both = vec![copy.id.clone(), off];
    let preview = c.svc.compat_export_preview(req(&both, "")).unwrap();
    assert_eq!(preview.included.len(), 1);
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    let err = c.svc.compat_export(req(&both, "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(!c.fx.paths.library_dir.join(&preview.mod_id).exists());
}

/// A new copy runs as its base mod, but an export still cannot name it, by its id or
/// with that mod's prefix.
#[test]
fn an_order_fix_naming_an_adjusted_copy_is_refused() {
    let c = reemit_world("", &[]);
    let glue = c
        .svc
        .glue_patch_create(T2, "  x()", InsertPosition::After)
        .unwrap();
    idle(&c.svc);
    for name in [glue.id.clone(), format!("tactical_overhaul:{}", glue.id)] {
        let rule = qm_core::patch::order::OrderRule {
            patch: T1.into(),
            before: vec![name.clone()],
            after: vec![],
        };
        let order = make(&c, FixChangeDraft::Order { rule });
        let ids = vec![order.clone()];
        let preview = c.svc.compat_export_preview(req(&ids, "")).unwrap();
        assert_eq!(preview.refused.len(), 1, "{name}: {:?}", preview.refused);
        assert_eq!(
            preview.refused[0].reason,
            "It refers to an adjusted copy, which a compatibility patch cannot name."
        );
        c.svc.fix_undo(&order, true).unwrap();
        idle(&c.svc);
    }
}

#[test]
fn a_suspended_anchor_fix_is_refused() {
    let c = reemit_world("", &[]);
    let rung = Rung {
        within: Some(G1.into()),
        pattern: Some("  -- G".into()),
        exact: true,
        position: Some(InsertPosition::After),
        ..Rung::default()
    };
    let anchor = make(
        &c,
        FixChangeDraft::Anchor {
            patch_id: T1.into(),
            anchors: vec![rung],
            sites: Vec::new(),
        },
    );
    // Tactical Overhaul changes where its patch attaches: the profile turns the fix off.
    let to =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == "tactical_overhaul")
            .unwrap();
    let body = format!(
        "[manifest]\nversion = \"1.0.0\"\n\n{}{}",
        pat("  y()", "  -- T", ""),
        pat("  y()", "  -- T2", "")
    );
    std::fs::write(to.install_path.join("qm.toml"), body).unwrap();
    c.svc.profile_activate("default").unwrap();
    c.svc.warm_mods();
    idle(&c.svc);

    let view = c.svc.fixes_list().unwrap();
    let f = view.fixes.iter().find(|f| f.id == anchor).unwrap();
    assert!(
        matches!(f.status, qm_service::FixStatus::Suspended { .. }),
        "{:?}",
        f.status
    );
    assert!(!f.can_export);
    assert_eq!(
        f.export_blocked_reason.as_deref(),
        Some("Review this fix first.")
    );
    let ids = vec![anchor];
    let preview = c.svc.compat_export_preview(req(&ids, "")).unwrap();
    assert_eq!(preview.refused.len(), 1, "{:?}", preview.refused);
    assert_eq!(preview.refused[0].reason, "Review this fix first.");
    let err = c.svc.compat_export(req(&ids, "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
}

#[test]
fn differs_blocks_the_export() {
    let fixpack = "[[overrides]]\npatch = \"tactical_overhaul:main_lua:1\"\npriority = 10\n";
    let c = reemit_world(
        "",
        &[(
            "zz_fixpack",
            "Fixpack",
            &["tactical_overhaul"],
            fixpack.to_string(),
        )],
    );
    let prio = make(
        &c,
        FixChangeDraft::Priority {
            patch_id: T1.into(),
            priority: 90,
        },
    );
    let before = c.fx.paths.get_profile("default").unwrap();
    let err = c.svc.compat_export(req(&[prio], "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("main.lua"), "{}", err.message);
    let after = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(after.fixes.len(), before.fixes.len());
    assert_eq!(after.enabled_mods, before.enabled_mods);
    assert!(!c
        .fx
        .paths
        .library_dir
        .join("compat_tactical_overhaul")
        .exists());
}

/// Undoing an export never overrides a fix made since on the same patch; it is refused
/// and nothing changes until that fix is undone.
#[test]
fn export_undo_waits_for_a_later_fix_on_the_same_patch() {
    let (c, _, later, at, _) = clash_world();
    let file = profile_file(&c);
    let before = std::fs::read(&file).unwrap();
    let e = c.svc.fix_journal_undo(at, None).unwrap_err();
    assert_eq!(e.kind, ErrorKind::Conflict, "{}", e.message);
    assert_eq!(std::fs::read(&file).unwrap(), before, "nothing changed");

    c.svc.fix_undo(&later, false).unwrap();
    idle(&c.svc);
    c.svc.fix_journal_undo(at, None).unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.patch_order.len(), 1, "{:?}", p.patch_order);
    assert_eq!(p.patch_order[0].before, [G1]);
}

/// The anchor world after exporting a Disable of T2 and an order rule for T1, with a newer order
/// rule for T1 made since. Returns the context, the two exported fix ids, the newer fix id,
/// the step's journal index and the game code from before the export.
fn clash_world() -> (Ctx, [String; 2], String, u32, BTreeMap<String, String>) {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let rule = OrderRule {
        patch: T1.into(),
        before: vec![G1.into()],
        after: Vec::new(),
    };
    let order = make(&c, FixChangeDraft::Order { rule });
    let exported = texts(&c);
    c.svc
        .compat_export(req(&[off.clone(), order.clone()], ""))
        .unwrap();
    idle(&c.svc);
    let later = make(
        &c,
        FixChangeDraft::Order {
            rule: OrderRule {
                patch: T1.into(),
                before: Vec::new(),
                after: vec![G1.into()],
            },
        },
    );
    let at =
        u32::try_from(c.fx.paths.get_profile("default").unwrap().fix_journal.len() - 1).unwrap();
    (c, [off, order], later, at, exported)
}

/// The preview of an undo with a clash names it and shows the game code with each
/// choice; nothing is saved.
#[test]
fn export_undo_preview_lists_clashes_and_both_impacts() {
    let (c, [_, order], later, at, _) = clash_world();
    let file = profile_file(&c);
    let saved = std::fs::read(&file).unwrap();
    let ask = c.svc.fix_journal_undo_preview(at).unwrap();
    assert_eq!(ask.op, "compat_export");
    assert_eq!(ask.restores.len(), 2);
    assert_eq!(
        ask.turns_off_mods,
        ["Compatibility patch for Tactical Overhaul and GCore"]
    );
    let p = c.fx.paths.get_profile("default").unwrap();
    let label = |id: &str| fixes::find(&p, id).map(|f| f.label).unwrap_or_default();
    let restored = p.fix_journal[at as usize]
        .ok()
        .and_then(|e| {
            e.removed
                .iter()
                .filter_map(|f| f.ok())
                .find(|f| f.id == order)
        })
        .map(|f| f.label.clone())
        .unwrap();
    assert_eq!(
        ask.clashes,
        [qm_service::JournalClash {
            restored_fix_id: order.clone(),
            restored_label: restored,
            newer_fix_id: later.clone(),
            newer_label: label(&later),
            slot: "order".into(),
            patch_id: T1.into(),
        }]
    );
    // Restored paused: the newer rule keeps running, so the game code stays.
    let keep = ask.impact_keep.expect("the simulation is ready");
    assert!(keep.files_changed.is_empty(), "{:?}", keep.files_changed);
    // The newer rule paused: the old rule puts T1 back before GCore.
    let pause = ask.impact_pause.expect("the simulation is ready");
    assert_eq!(pause.files_changed, ["main.lua"]);
    assert_eq!(
        std::fs::read(&file).unwrap(),
        saved,
        "the preview saves nothing"
    );

    let e = c.svc.fix_journal_undo_preview(at + 1).unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
}

/// `PauseNewer`: the newer clashing fix is paused with a history event, and the export's
/// fixes come back running; the game code is what it was before the export.
#[test]
fn export_undo_pause_newer_pauses_them_and_restores() {
    let (c, [off, order], later, at, exported) = clash_world();
    c.svc
        .fix_journal_undo(at, Some(JournalUndoChoice::PauseNewer))
        .unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    let newer = fixes::find(&p, &later).unwrap();
    assert!(newer.paused);
    let last = newer.provenance.history.last().unwrap();
    assert_eq!(last.what, FixEventKind::Paused);
    assert!(
        last.detail.contains("Saved as compatibility patch"),
        "{}",
        last.detail
    );
    for id in [&off, &order] {
        assert!(!fixes::find(&p, id).unwrap().paused, "{id} runs");
    }
    assert_eq!(
        p.enabled_mods,
        ["gcore", "tactical_overhaul"],
        "the export is off"
    );
    assert!(p
        .fix_journal
        .iter()
        .all(|e| e.ok().is_some_and(|e| e.op != "compat_export")));
    assert_eq!(p.patch_order.len(), 1, "{:?}", p.patch_order);
    assert_eq!(p.patch_order[0].before, [G1]);
    assert_eq!(texts(&c), exported);
}

/// `RestorePaused`: the clashing fix comes back paused with a history event, the other
/// one running, and the newer fix keeps running.
#[test]
fn export_undo_restore_paused_restores_them_paused() {
    let (c, [off, order], later, at, _) = clash_world();
    let now = texts(&c);
    c.svc
        .fix_journal_undo(at, Some(JournalUndoChoice::RestorePaused))
        .unwrap();
    idle(&c.svc);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert!(!fixes::find(&p, &later).unwrap().paused);
    assert!(!fixes::find(&p, &off).unwrap().paused);
    let back = fixes::find(&p, &order).unwrap();
    assert!(back.paused);
    let last = back.provenance.history.last().unwrap();
    assert_eq!(last.what, FixEventKind::Paused);
    assert!(
        last.detail.contains("is on the same patch"),
        "{}",
        last.detail
    );
    assert_eq!(p.patch_order.len(), 1, "{:?}", p.patch_order);
    assert_eq!(p.patch_order[0].after, [G1]);
    assert!(p
        .fix_journal
        .iter()
        .all(|e| e.ok().is_some_and(|e| e.op != "compat_export")));
    assert_eq!(texts(&c), now, "the newer rule still decides");
}

/// The undo preview runs without the mods the undo turns off, as staging would.
#[test]
fn export_undo_preview_turns_the_mods_off() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    c.svc.compat_export(req(&[off], "")).unwrap();
    idle(&c.svc);
    // A step that also turned Tactical Overhaul on: its undo turns it off with the export.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    let at = p.fix_journal.len() - 1;
    if let Some(Lenient::Ok(e)) = p.fix_journal.get_mut(at) {
        e.mods_enabled.push("tactical_overhaul".into());
    }
    c.fx.paths.save_profile(&p).unwrap();
    let ask = c
        .svc
        .fix_journal_undo_preview(u32::try_from(at).unwrap())
        .unwrap();
    assert_eq!(ask.turns_off_mods.len(), 2);
    assert_eq!(ask.turns_off_mods[1], "Tactical Overhaul");
    let keep = ask.impact_keep.expect("the simulation is ready");
    assert_eq!(
        keep.files_changed,
        ["main.lua"],
        "Tactical Overhaul's lines go"
    );
}

const EXPORT_ID: &str = "compat_tactical_overhaul";

fn profile_file(c: &Ctx) -> PathBuf {
    c.fx.paths.profiles_dir.join("default").join("profile.json")
}

/// The staged load-order.json of the default profile, without its time stamp.
fn staged_plan(c: &Ctx) -> serde_json::Value {
    let file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("load-order.json");
    let mut v: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    v.as_object_mut().unwrap().remove("generated_at");
    v
}

/// Ends the fake game and waits until the service is idle again.
fn end_game(c: &Ctx) {
    c.probe.exit(FAKE_PID);
    let deadline = Instant::now() + Duration::from_secs(10);
    while c.svc.game_status().is_busy() {
        assert!(Instant::now() < deadline, "the game never ended");
        std::thread::sleep(Duration::from_millis(10));
    }
    idle(&c.svc);
}

/// Staging fails after the import, so the mod is uninstalled and the profile and its
/// staged plan are put back, with no journal entry.
#[test]
fn export_rolls_back_when_staging_fails() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let before = std::fs::read(profile_file(&c)).unwrap();
    let staged = staged_plan(&c);
    let journal = c.fx.paths.get_profile("default").unwrap().fix_journal.len();

    qm_manager::corrupt_next_staged_plan();
    let err = c
        .svc
        .compat_export(req(std::slice::from_ref(&off), ""))
        .unwrap_err();
    idle(&c.svc);
    assert_eq!(err.kind, ErrorKind::InvalidInput, "{}", err.message);
    assert!(
        err.message.ends_with(
            "The export was undone: the compatibility patch was uninstalled and the profile was put back."
        ),
        "{}",
        err.message
    );
    assert!(!c.fx.paths.library_dir.join(EXPORT_ID).exists());
    assert!(c
        .fx
        .paths
        .list_installed_mods()
        .iter()
        .all(|m| m.manifest.id != EXPORT_ID));
    assert_eq!(std::fs::read(profile_file(&c)).unwrap(), before);
    assert_eq!(staged_plan(&c), staged);
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(p.fix_journal.len(), journal, "no journal entry");
    assert!(!p.enabled_mods.iter().any(|m| m == EXPORT_ID));
    assert!(fixes::find(&p, &off).is_some());

    // Nothing is left behind: the same export works now.
    let done = c.svc.compat_export(req(&[off], "")).unwrap();
    idle(&c.svc);
    assert_eq!(done.mod_id, EXPORT_ID);
}

/// The game starts while the export is worked out; the check just before the import
/// refuses it and nothing is installed.
#[test]
fn export_refuses_when_the_game_started() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let before = std::fs::read(profile_file(&c)).unwrap();

    // The first check passes; the game is running at the second.
    c.probe.set_running_after(1, FAKE_PID);
    let err = c.svc.compat_export(req(&[off], "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning, "{}", err.message);
    // Refused before the import: there was nothing to undo.
    assert_eq!(
        err.message,
        "Mud and Blood is running. Close the game first."
    );
    assert!(!c.fx.paths.library_dir.join(EXPORT_ID).exists());
    assert!(!c
        .fx
        .paths
        .root_dir
        .join("tmp")
        .join(format!("compat-{EXPORT_ID}"))
        .exists());
    assert_eq!(std::fs::read(profile_file(&c)).unwrap(), before);
    end_game(&c);
}

/// The game starts after the import, so the profile is never saved; the mod is
/// uninstalled again and the error says so.
#[test]
fn export_rolls_back_when_the_game_starts_after_the_import() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let before = std::fs::read(profile_file(&c)).unwrap();

    c.probe.set_running_after(2, FAKE_PID);
    let err = c.svc.compat_export(req(&[off], "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning, "{}", err.message);
    assert!(
        err.message.ends_with(
            "The export was undone: the compatibility patch was uninstalled and your fixes were not changed."
        ),
        "{}",
        err.message
    );
    assert!(!c.fx.paths.library_dir.join(EXPORT_ID).exists());
    assert_eq!(std::fs::read(profile_file(&c)).unwrap(), before);
    end_game(&c);
}

/// Another profile already names the id the export would take: the export takes another
/// id, and a rollback leaves that profile as it was.
#[test]
fn export_rollback_leaves_other_profiles_alone() {
    let c = reemit_world("", &[]);
    let off = make(
        &c,
        FixChangeDraft::Disable {
            patch_id: T2.into(),
        },
    );
    let mut other = c.fx.paths.get_profile("default").unwrap();
    other.id = "other".into();
    other.name = "Other".into();
    other.enabled_mods.push(EXPORT_ID.into());
    other.favorites.push(EXPORT_ID.into());
    c.fx.paths.save_profile(&other).unwrap();
    let other_file = c.fx.paths.profiles_dir.join("other").join("profile.json");
    let other_before = std::fs::read(&other_file).unwrap();
    let preview = c
        .svc
        .compat_export_preview(req(std::slice::from_ref(&off), ""))
        .unwrap();
    assert_ne!(preview.mod_id, EXPORT_ID);

    c.probe.set_running_after(2, FAKE_PID);
    let err = c.svc.compat_export(req(&[off], "")).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning, "{}", err.message);
    assert!(!c.fx.paths.library_dir.join(&preview.mod_id).exists());
    assert_eq!(std::fs::read(&other_file).unwrap(), other_before);
    end_game(&c);
}

/// An ApplyAs fix exports as `apply_as`, lists the feature in `qm_features`, and the
/// installed mod gives the same game code.
#[test]
fn export_of_an_apply_as_fix_is_equivalent() {
    // An `at` on two lines whose payload re-indents them and adds one between.
    let at = r#"[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "  x()\n  y()"
position = "at"
match_indent = false
payload = "    x()\n    -- T\n    y()"
"#;
    let c = world(&[(
        "tactical_overhaul",
        "Tactical Overhaul",
        &[][..],
        at.to_string(),
    )]);
    let literal = texts(&c);
    assert!(literal["main.lua"].contains("    x()\n    -- T\n    y()\n"));
    let fix = make(
        &c,
        FixChangeDraft::ApplyAs {
            patch_id: T1.into(),
            mode: qm_core::patch::edits::ApplyAs::Edits,
        },
    );
    let fixed = texts(&c);
    assert!(
        fixed["main.lua"].contains("  x()\n    -- T\n  y()\n"),
        "the kept lines stay as the game wrote them: {fixed:?}"
    );
    let ids = vec![fix];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "Edits")).unwrap();
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(preview.included, ids);
    assert!(preview.refused.is_empty());
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["qm_features"],
        serde_json::json!(["overrides", "apply_as"])
    );
    let toml = &preview.files[1].text;
    assert!(toml.contains("apply_as = \"edits\""), "{toml}");
    assert!(
        toml.contains("patch = \"tactical_overhaul:main_lua:1\""),
        "{toml}"
    );
    let previewed = texts_of(&report.unwrap());
    assert_eq!(previewed, fixed);
    install_by_hand(&c, &preview, &ids);
    assert_eq!(texts(&c), previewed);
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let statuses: Vec<(&str, &str)> = report
        .overrides
        .iter()
        .map(|o| (o.action.as_str(), o.status.as_str()))
        .collect();
    assert_eq!(
        statuses,
        [("apply_as", "applied")],
        "{:#?}",
        report.overrides
    );
}

/// A SkipHunk fix exports as `skip_hunks` with the kept patch named, lists the feature
/// in `qm_features`, requires the kept patch's mod, and the installed mod gives the same game
/// code.
#[test]
fn export_of_a_skip_hunk_fix_is_equivalent() {
    // Both change `  x()`; Tactical Overhaul also adds a line below `  y()`.
    let g = r#"[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "  x()"
position = "at"
match_indent = false
payload = "  x(1)"
"#;
    let t = r#"[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "  x()\n  y()"
position = "at"
match_indent = false
payload = "  x(2)\n  y()\n  -- T"
"#;
    let c = world_with(
        &[
            ("gcore", "GCore", &[][..], g.to_string()),
            (
                "tactical_overhaul",
                "Tactical Overhaul",
                &[][..],
                t.to_string(),
            ),
        ],
        &[("gcore", 10), ("tactical_overhaul", 20)],
    );
    // GCore runs first, so Tactical Overhaul misses without a choice.
    assert!(!texts(&c)["main.lua"].contains("-- T"));
    let fix = make(
        &c,
        FixChangeDraft::SkipHunk {
            patch_id: T1.into(),
            ordinal: 0,
            keep_patch_id: Some("gcore:main_lua:1".into()),
        },
    );
    let fixed = texts(&c);
    assert!(
        fixed["main.lua"].contains("  x(1)\n  y()\n  -- T\n"),
        "{fixed:?}"
    );
    let ids = vec![fix];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "Keep one")).unwrap();
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(preview.included, ids);
    assert!(preview.refused.is_empty(), "{:?}", preview.refused);
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["qm_features"],
        serde_json::json!(["overrides", "skip_hunks"])
    );
    let reasons: Vec<(String, Vec<String>)> = preview
        .requires
        .iter()
        .map(|r| (r.mod_id.clone(), r.reasons.clone()))
        .collect();
    assert_eq!(
        reasons,
        [
            (
                "tactical_overhaul".to_string(),
                vec!["it changes Tactical Overhaul's patch".to_string()]
            ),
            (
                "gcore".to_string(),
                vec!["it keeps GCore's change to a line".to_string()]
            ),
        ]
    );
    let toml = &preview.files[1].text;
    assert!(toml.contains("[[overrides.skip_hunks]]"), "{toml}");
    assert!(toml.contains("keep = \"gcore:main_lua:1\""), "{toml}");
    let previewed = texts_of(&report.unwrap());
    assert_eq!(previewed, fixed);
    install_by_hand(&c, &preview, &ids);
    assert_eq!(texts(&c), previewed);
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let statuses: Vec<(&str, &str)> = report
        .overrides
        .iter()
        .map(|o| (o.action.as_str(), o.status.as_str()))
        .collect();
    assert_eq!(
        statuses,
        [("skip_hunks", "applied")],
        "{:#?}",
        report.overrides
    );
}

/// A StackRule fix exports as `stack_below` with the line's key and side, lists the
/// feature in `qm_features`, requires the other block's mod, and the installed mod gives the
/// same game code.
#[test]
fn export_of_a_stack_rule_fix_is_equivalent() {
    let c = world(&[
        ("gcore", "GCore", &[][..], pat("  x()", "  -- G", "")),
        (
            "tactical_overhaul",
            "Tactical Overhaul",
            &[][..],
            pat("  x()", "  -- T", ""),
        ),
    ]);
    let before = texts(&c);
    let stacks = c.svc.stacks_get(Some("main.lua")).unwrap();
    assert_eq!(stacks.len(), 1, "{stacks:#?}");
    let s = &stacks[0];
    let (top, under) = (s.blocks[0].patch_id.clone(), s.blocks[1].patch_id.clone());
    let fix = make(
        &c,
        FixChangeDraft::StackRule {
            patch_id: top.clone(),
            site: s.site.clone(),
            side: s.side,
            below_patch_id: Some(under.clone()),
            above_patch_id: None,
        },
    );
    let fixed = texts(&c);
    assert_ne!(fixed, before, "the blocks trade places");
    let ids = vec![fix];
    let (preview, _, report) =
        qm_service::testing::compat_export_work(&c.svc, &req(&ids, "Order")).unwrap();
    assert_eq!(preview.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(preview.included, ids);
    assert!(preview.refused.is_empty(), "{:?}", preview.refused);
    let mod_json: serde_json::Value = serde_json::from_str(&preview.files[0].text).unwrap();
    assert_eq!(
        mod_json["qm_features"],
        serde_json::json!(["overrides", "stack_rules"])
    );
    let (top_mod, under_mod) = (
        top.split(':').next().unwrap().to_string(),
        under.split(':').next().unwrap().to_string(),
    );
    let reasons: Vec<(String, Vec<String>)> = preview
        .requires
        .iter()
        .map(|r| (r.mod_id.clone(), r.reasons.clone()))
        .collect();
    let name = |m: &str| {
        if m == "gcore" {
            "GCore"
        } else {
            "Tactical Overhaul"
        }
    };
    assert_eq!(
        reasons,
        [
            (
                top_mod.clone(),
                vec![format!("it changes {}'s patch", name(&top_mod))]
            ),
            (
                under_mod.clone(),
                vec![format!(
                    "it puts its code next to {}'s code at a shared line",
                    name(&under_mod)
                )]
            ),
        ]
    );
    let toml = &preview.files[1].text;
    assert!(
        toml.contains(&format!("stack_below = \"{under}\"")),
        "{toml}"
    );
    assert!(toml.contains("stack_side = \"after\""), "{toml}");
    assert!(toml.contains(&s.site.context), "{toml}");
    let previewed = texts_of(&report.unwrap());
    assert_eq!(previewed, fixed);
    install_by_hand(&c, &preview, &ids);
    assert_eq!(texts(&c), previewed);
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let statuses: Vec<(&str, &str)> = report
        .overrides
        .iter()
        .map(|o| (o.action.as_str(), o.status.as_str()))
        .collect();
    assert_eq!(statuses, [("stack", "applied")], "{:#?}", report.overrides);
}
