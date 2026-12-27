//! Tests for the fix ledger: migration, the compiled plan and the ledger operations.
use super::*;
use crate::profiles::builtin_vanilla_profile;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

/// GCore's patch 16, as the user's profile turns it off.
const GCORE: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"gcore:main_lua:16\"\ntarget = \"main.lua\"\npattern = \"love.audio.play(snd_halt)\"\nposition = \"after\"\npayload = \"-- gcore halt\"\n";
const OTHER: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"other:a\"\ntarget = \"main.lua\"\npattern = \"love.audio.play(snd_halt)\"\nposition = \"before\"\npayload = \"-- other\"\n";

fn write(dir: &Path, rel: &str, text: &str) {
    let p = dir.join(rel);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    fs::write(p, text).unwrap();
}

fn mods() -> (TempDir, RawLoad) {
    let t = TempDir::new().unwrap();
    write(
        t.path(),
        "gcore/mod.json",
        r#"{"id": "gcore", "name": "GCore", "version": "1.0.0"}"#,
    );
    write(t.path(), "gcore/qm.toml", GCORE);
    write(
        t.path(),
        "other/mod.json",
        r#"{"id": "other", "name": "Other", "version": "2.0.0"}"#,
    );
    write(t.path(), "other/qm.toml", OTHER);
    let raw = plan::load_raw(t.path(), None).unwrap();
    (t, raw)
}

/// An unmigrated profile with the legacy fields `f` sets.
fn old_profile(f: impl FnOnce(&mut ModProfile)) -> ModProfile {
    let mut p = builtin_vanilla_profile(None);
    p.id = "p".into();
    p.enabled_mods = vec!["gcore".into(), "other".into()];
    p.fixes_version = 0;
    f(&mut p);
    p
}

#[test]
fn a_replaced_anchor_fix_comes_back_on_undo() {
    let (_t, raw) = mods();
    let mut p = migrate(&old_profile(|_| {}), &raw, None).unwrap();
    let id = "other:a";
    let prov = || Provenance::new(FixSource::Resolver);
    let rung = |b_site| Rung {
        within: Some("gcore:main_lua:16".into()),
        pattern: Some("-- gcore halt".into()),
        exact: true,
        b_site: Some(b_site),
        ..Rung::default()
    };
    let site = |n| SiteKey {
        context: "ctx".into(),
        ordinal: Some(n),
    };
    let label = Some("Place 1".to_string());
    let first = op_anchor_set(
        &mut p,
        Some(&raw),
        id,
        vec![rung(0)],
        vec![site(1)],
        label,
        prov(),
    )
    .unwrap();
    assert_eq!(find(&p, &first).unwrap().undo, UndoRecord::Remove);
    // Moving another place replaces the fix; undo puts the first one back.
    let second = op_anchor_set(
        &mut p,
        Some(&raw),
        id,
        vec![rung(1)],
        vec![site(2)],
        None,
        prov(),
    )
    .unwrap();
    assert!(find(&p, &first).is_none());
    assert!(matches!(
        &find(&p, &second).unwrap().undo,
        UndoRecord::RestoreAnchor { label, sites, .. } if label == "Place 1" && sites == &[site(1)]
    ));
    undo(&mut p, Some(&raw), &second).unwrap();
    let back: Vec<&ProfileFix> = fixes(&p).collect();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].label, "Place 1");
    let FixChange::Anchor {
        patch,
        anchors,
        sites,
        ..
    } = &back[0].change
    else {
        panic!("an anchor fix");
    };
    assert_eq!(patch.id, id);
    assert_eq!(anchors[0].b_site, Some(0));
    assert!(anchors[0].b_fp.is_some(), "B's fingerprint is kept");
    assert_eq!(sites, &[site(1)]);
    assert_eq!(back[0].undo, UndoRecord::Remove);
}

/// A data dir with GCore in the library and the default profile turning off its patch 16, as
/// a profile from before the ledger.
fn library_with_users_profile() -> (TempDir, crate::storage::QuarterMasterPaths) {
    let temp = TempDir::new().unwrap();
    let paths = crate::storage::QuarterMasterPaths::resolve(Some(&temp.path().join("data")));
    let src = temp.path().join("src").join("gcore");
    write(
        &src,
        "mod.json",
        r#"{"id": "gcore", "name": "GCore", "version": "1.0.0"}"#,
    );
    write(&src, "qm.toml", GCORE);
    paths.import_mod_from_path(&src, None, false).unwrap();
    let mut p = paths.get_profile("default").unwrap();
    p.enabled_mods = vec!["gcore".into()];
    p.disabled_patches = vec!["gcore:main_lua:16".into()];
    p.fixes_version = 0;
    paths.save_profile(&p).unwrap();
    (temp, paths)
}

fn staged(paths: &crate::storage::QuarterMasterPaths) -> LoadOrderPlan {
    LoadOrderPlan::read(&paths.profiles_dir.join("default").join("Mods"))
        .plan
        .unwrap()
}

#[test]
fn activation_migrates_once_and_keeps_a_backup() {
    let (_t, paths) = library_with_users_profile();
    paths.activate_profile("default").unwrap();
    let p = paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 1);
    let ids: Vec<String> = fixes(&p).map(|f| f.id.clone()).collect();
    assert_eq!(ids.len(), 1);
    let bak = fs::read_to_string(paths.fixes_backup_file("default")).unwrap();
    let bak: ModProfile = serde_json::from_str(&bak).unwrap();
    assert_eq!(bak.fixes_version, 0);
    assert_eq!(bak.disabled_patches, ["gcore:main_lua:16"]);
    let plan = staged(&paths);
    assert!(plan.refs.contains_key("gcore:main_lua:16"));
    assert!(plan.is_disabled(&["gcore:main_lua:16"]));

    // Once only.
    paths.activate_profile("default").unwrap();
    let again = paths.get_profile("default").unwrap();
    let ids2: Vec<String> = fixes(&again).map(|f| f.id.clone()).collect();
    assert_eq!(ids, ids2);
    assert_eq!(again.fix_journal.len(), 1);
}

#[test]
fn migration_abort_keeps_schema_0_and_the_legacy_plan() {
    let (_t, paths) = library_with_users_profile();
    set_fail_migration(true);
    let a = paths.activate_profile_reporting("default");
    set_fail_migration(false);
    let a = a.unwrap();
    assert!(
        a.warnings
            .iter()
            .any(|w| w.contains("could not be imported")),
        "{:?}",
        a.warnings
    );
    let p = paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 0);
    assert!(p.fixes.is_empty());
    assert!(p
        .migration_error
        .as_deref()
        .unwrap_or("")
        .contains("stopped"));
    let plan = staged(&paths);
    assert!(plan.is_disabled(&["gcore:main_lua:16"]));
    assert!(plan.refs.is_empty() && plan.fix_of.is_empty());
    assert!(!paths.fixes_backup_file("default").exists());

    // The next activation imports them.
    paths.activate_profile("default").unwrap();
    let p = paths.get_profile("default").unwrap();
    assert_eq!(p.fixes_version, 1);
    assert!(p.migration_error.is_none());
}

// ---- ApplyAs fixes (D46, Task 19b) ----

/// GCore's `at` patch on three lines and another mod's `at` patch, both literal by default.
const GCORE_AT: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"gcore:main_lua:16\"\nname = \"Clear pathfinding on Halt\"\ntarget = \"main.lua\"\npattern = \"a = 1\\nb = 2\\nc = 3\"\nposition = \"at\"\npayload = \"a = 1\\nb = 2\\nx = 0\\nc = 3\"\n";
const OTHER_AT: &str = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"other:a\"\ntarget = \"main.lua\"\npattern = \"d = 4\"\nposition = \"at\"\npayload = \"d = 4\\ny = 0\"\n";

const HALT: &str = "gcore:main_lua:16";

fn at_mods() -> (TempDir, RawLoad) {
    let t = TempDir::new().unwrap();
    write(
        t.path(),
        "gcore/mod.json",
        r#"{"id": "gcore", "name": "GCore", "version": "1.0.0"}"#,
    );
    write(t.path(), "gcore/qm.toml", GCORE_AT);
    write(
        t.path(),
        "other/mod.json",
        r#"{"id": "other", "name": "Other", "version": "2.0.0"}"#,
    );
    write(t.path(), "other/qm.toml", OTHER_AT);
    let raw = plan::load_raw(t.path(), None).unwrap();
    (t, raw)
}

/// How each pattern patch of `p`'s plan asks to run, with the fix ids it carries.
fn modes(raw: &RawLoad, p: &ModProfile) -> BTreeMap<String, (ApplyAs, Vec<String>)> {
    let plan = compile_plan(p, vec!["gcore".into(), "other".into()], HashMap::new());
    let a = applied_for(raw, &plan).unwrap();
    a.patches
        .iter()
        .filter_map(|(p, _, _)| match p {
            qm_core::patch::Patch::Pattern(x) => Some((
                x.id.clone().unwrap_or_default(),
                (x.asked_apply_as(), x.qm.fix_ids.clone()),
            )),
            _ => None,
        })
        .collect()
}

#[test]
fn an_apply_as_fix_follows_a_renamed_patch_and_rebinds() {
    let (t, raw) = at_mods();
    let mut p = migrate(&old_profile(|_| {}), &raw, None).unwrap();
    let prov = Provenance::new(FixSource::Resolver);
    let id = op_apply_as_set(&mut p, Some(&raw), HALT, ApplyAs::Edits, None, prov).unwrap();

    // The author renames the patch: the plan follows it by its content (Rebound).
    write(
        t.path(),
        "gcore/qm.toml",
        &GCORE_AT.replace(HALT, "gcore:halt"),
    );
    let raw2 = plan::load_raw(t.path(), None).unwrap();
    let plan = compile_plan(&p, vec!["gcore".into()], HashMap::new());
    let a = applied_for(&raw2, &plan).unwrap();
    let b = a.report.bindings.iter().find(|b| b.fix_id == id).unwrap();
    assert!(
        matches!(&b.status, qm_core::handshake::BindingStatus::Rebound { to, .. } if to == "gcore:halt"),
        "{b:?}"
    );
    assert_eq!(
        modes(&raw2, &p)["gcore:halt"],
        (ApplyAs::Edits, vec![id.clone()])
    );

    // Accept renames the fix.
    assert!(accept(&mut p, &raw2, &id));
    let f = find(&p, &id).unwrap();
    assert_eq!(f.subject(), Some("gcore:halt"));
    assert!(f.snapshots.contains_key("gcore:halt"));
    let plan = compile_plan(&p, vec!["gcore".into()], HashMap::new());
    assert!(plan.apply_as.contains_key("gcore:halt") && !plan.apply_as.contains_key(HALT));

    // Rebind points it at another patch.
    rebind(&mut p, &raw2, &id, "other:a").unwrap();
    let f = find(&p, &id).unwrap();
    assert_eq!(f.subject(), Some("other:a"));
    assert_eq!(f.refs()[0].mod_id, "other");
    let m = modes(&raw2, &p);
    assert_eq!(m["other:a"], (ApplyAs::Edits, vec![id.clone()]));
    assert_eq!(m["gcore:halt"].0, ApplyAs::Literal);
}

// ---- SkipHunk fixes (D49, Task 21) ----

// ---- StackRule fixes (D55, Task 22) ----
