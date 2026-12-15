//! Asset choices in the plan: the files a choice leaves out are not
//! in their mod's asset manifest, in the DLL and in the simulation alike.
//!
//! No golden pins this: an auto-asset payload holds the mod folder's absolute path, so its
//! text differs from one machine to the next. The manifests are read back instead.

use std::fs;
use std::path::Path;

use qm_core::handshake::LaunchConfig;
use qm_core::patch::loader::{auto_asset_manifest, auto_asset_run_order, AutoAssetManifest};
use qm_core::patch::parity::{check_dll_parity, check_parity, Outcome};
use qm_core::patch::table::PatchTable;
use tempfile::TempDir;

const MAIN: &str = "function love.load()\n  loadAssets()\n  setOptionVolume()\nend\n";

fn mod_with_assets(mods: &Path, id: &str, files: &[&str]) {
    let m = mods.join(id);
    for f in files {
        let path = m.join(f);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"RIFF").unwrap();
    }
    fs::write(
        m.join("mod.json"),
        format!(r#"{{"id": "{id}", "name": "{id}", "version": "1.0.0"}}"#),
    )
    .unwrap();
}

fn world(plan_extra: &str) -> (TempDir, PatchTable) {
    let temp = TempDir::new().unwrap();
    let mods = temp.path();
    mod_with_assets(
        mods,
        "moda",
        &["assets/sounds/garand1.wav", "assets/sounds/garand2.wav"],
    );
    mod_with_assets(mods, "modb", &["assets/sounds/garand1.wav"]);
    fs::create_dir_all(mods.join("qm")).unwrap();
    fs::write(
        mods.join("qm/load-order.json"),
        format!(
            r#"{{"schema_version": 4, "profile_id": "p", "generated_at": "t",
                "enabled_mods": ["moda", "modb"]{plan_extra}}}"#
        ),
    )
    .unwrap();
    let table = PatchTable::load(mods).expect("load");
    (temp, table)
}

fn manifests(table: &PatchTable) -> Vec<AutoAssetManifest> {
    table
        .patches
        .iter()
        .filter_map(|(p, _, _)| auto_asset_manifest(p))
        .collect()
}

fn files(m: &AutoAssetManifest) -> Vec<&str> {
    m.assets.iter().map(|a| a.rel_path.as_str()).collect()
}

/// The patched main.lua, the same from every entry point and from the DLL's own path.
fn patched_main(table: &PatchTable) -> String {
    let text = match check_parity(table, "main.lua", MAIN).expect("entry points agree") {
        Outcome::Patched { text, .. } => text,
        Outcome::Aborted(why) => panic!("aborted: {why}"),
    };
    check_dll_parity(table, "main.lua", MAIN, &LaunchConfig::default()).expect("the DLL agrees");
    text
}

#[test]
fn an_excluded_file_is_left_out_of_its_mods_manifest() {
    // moda wins garand1: modb's only file is left out, so modb loads no assets at all.
    let (_t, table) = world(
        r#", "asset_choices": {"sounds/garand1": "moda"},
            "asset_exclusions": {"modb": ["assets/sounds/garand1.wav"]}"#,
    );
    let ms = manifests(&table);
    assert_eq!(
        ms.len(),
        1,
        "a mod with every file left out gets no asset block"
    );
    assert_eq!(ms[0].mod_id, "moda");
    assert_eq!(files(&ms[0]).len(), 2);
    let text = patched_main(&table);
    assert_eq!(auto_asset_run_order(&text), ["moda"]);
    assert!(!text.contains("modb"), "{text}");
}

fn faction_mod(mods: &Path, folder: &str, id: &str, priority: i32) {
    let m = mods.join(folder);
    fs::create_dir_all(&m).unwrap();
    fs::write(
        m.join("mod.json"),
        format!(r#"{{"id": "{folder}", "name": "{id}", "version": "1.0.0", "load_priority": {priority}}}"#),
    )
    .unwrap();
    fs::write(
        m.join("faction.toml"),
        format!("schema = 1\nid = \"{id}\"\nname = \"{id}\"\nreplaces = \"allied\"\n"),
    )
    .unwrap();
}

fn faction_world(plan_extra: &str) -> (TempDir, PatchTable) {
    let temp = TempDir::new().unwrap();
    let mods = temp.path();
    faction_mod(mods, "red", "red_army", 10);
    faction_mod(mods, "polish", "polish_army", 90);
    fs::create_dir_all(mods.join("qm")).unwrap();
    fs::write(
        mods.join("qm/load-order.json"),
        format!(
            r#"{{"schema_version": 4, "profile_id": "p", "generated_at": "t",
                "enabled_mods": ["red", "polish"]{plan_extra}}}"#
        ),
    )
    .unwrap();
    let table = PatchTable::load(mods).expect("load");
    (temp, table)
}

fn active_faction(table: &PatchTable) -> String {
    table
        .patches
        .iter()
        .find(|(p, _, _)| p.id() == Some("qm_factions"))
        .and_then(|(p, _, _)| p.name().map(str::to_string))
        .expect("a faction is active")
}

/// The plan's pick decides the faction of a side; without it the priority does.
#[test]
fn the_plans_faction_pick_beats_the_priority() {
    let (_t, table) = faction_world("");
    assert_eq!(active_faction(&table), "Factions: polish_army (Allies)");
    assert!(
        table.plan_report.warnings.is_empty(),
        "{:?}",
        table.plan_report.warnings
    );

    let (_t, table) = faction_world(r#", "factions": {"allied": "red_army"}"#);
    assert_eq!(active_faction(&table), "Factions: red_army (Allies)");
    assert!(
        table.plan_report.warnings.is_empty(),
        "{:?}",
        table.plan_report.warnings
    );

    // A pick that names a faction that is not there: the priority decides, and the load
    // report says so.
    let (_t, table) = faction_world(r#", "factions": {"allied": "gone"}"#);
    assert_eq!(active_faction(&table), "Factions: polish_army (Allies)");
    let w = &table.plan_report.warnings;
    assert!(
        w.iter()
            .any(|l| l.contains("picked for the Allies ('gone')")),
        "{w:?}"
    );
}

/// `world`, plus compat mods (`id`, mod.json `requires`, qm.toml body), all enabled.
fn compat_world(compats: &[(&str, &[&str], &str)], plan_extra: &str) -> (TempDir, PatchTable) {
    let temp = TempDir::new().unwrap();
    let mods = temp.path();
    mod_with_assets(
        mods,
        "moda",
        &["assets/sounds/garand1.wav", "assets/sounds/garand2.wav"],
    );
    mod_with_assets(mods, "modb", &["assets/sounds/garand1.wav"]);
    let mut enabled = vec!["\"moda\"".to_string(), "\"modb\"".to_string()];
    for (id, requires, body) in compats {
        let m = mods.join(id);
        fs::create_dir_all(&m).unwrap();
        let req: Vec<String> = requires.iter().map(|r| format!("\"{r}\": \"*\"")).collect();
        fs::write(
            m.join("mod.json"),
            format!(
                r#"{{"id": "{id}", "name": "{id}", "version": "1.0.0", "qm_features": ["asset_choices"],
                    "relationships": {{"requires": {{{}}}}}}}"#,
                req.join(", ")
            ),
        )
        .unwrap();
        fs::write(
            m.join("qm.toml"),
            format!("[manifest]\nversion = \"1.0.0\"\n\n{body}"),
        )
        .unwrap();
        enabled.push(format!("\"{id}\""));
    }
    fs::create_dir_all(mods.join("qm")).unwrap();
    fs::write(
        mods.join("qm/load-order.json"),
        format!(
            r#"{{"schema_version": 4, "profile_id": "p", "generated_at": "t",
                "enabled_mods": [{}]{plan_extra}}}"#,
            enabled.join(", ")
        ),
    )
    .unwrap();
    let table = PatchTable::load(mods).expect("load");
    assert!(table.load_errors.is_empty(), "{:?}", table.load_errors);
    (temp, table)
}

/// moda wins garand1; modb's file is left out.
const A_WINS: &str = "[[asset_choices]]\nkey = \"sounds/garand1\"\ngroup = \"sounds/garand#\"\nwinner = \"moda\"\n\n[asset_choices.leaves_out]\nmodb = [\"assets/sounds/garand1.wav\"]\n";
/// modb wins garand1; moda's file is left out.
const B_WINS: &str = "[[asset_choices]]\nkey = \"sounds/garand1\"\nwinner = \"modb\"\n\n[asset_choices.leaves_out]\nmoda = [\"assets/sounds/garand1.wav\"]\n";

fn asset_reports(table: &PatchTable) -> Vec<(String, String, String)> {
    table
        .plan_report
        .overrides
        .iter()
        .filter(|o| o.action == "asset_choice")
        .map(|o| (o.from_mod.clone(), o.target.clone(), o.status.clone()))
        .collect()
}

fn r3(from: &str, key: &str, status: &str) -> (String, String, String) {
    (from.to_string(), key.to_string(), status.to_string())
}

/// A compat mod's asset choice applies as the profile's would, when it requires both mods.
#[test]
fn a_compat_mods_asset_choice_leaves_the_losers_file_out() {
    let (_t, table) = compat_world(&[("zcompat", &["moda", "modb"], A_WINS)], "");
    assert_eq!(
        asset_reports(&table),
        [r3("zcompat", "sounds/garand1", "applied")]
    );
    let ms = manifests(&table);
    assert_eq!(ms.len(), 1, "modb's only file is left out");
    assert_eq!(ms[0].mod_id, "moda");
    let text = patched_main(&table);
    assert_eq!(auto_asset_run_order(&text), ["moda"]);
}

/// The gate: every mod the entry refers to must be required.
#[test]
fn an_asset_choice_for_a_mod_that_is_not_required_is_ignored() {
    let (_t, table) = compat_world(&[("zcompat", &["moda"], A_WINS)], "");
    assert_eq!(
        asset_reports(&table),
        [r3("zcompat", "sounds/garand1", "rejected_not_required")]
    );
    assert_eq!(manifests(&table).len(), 2, "every file loads");
    patched_main(&table);
}

/// The profile's choice for the file, or for its group, wins.
#[test]
fn the_profiles_choice_wins_over_a_compat_mods() {
    for key in ["sounds/garand1", "sounds/garand#"] {
        let extra = format!(
            r#", "asset_choices": {{"{key}": "modb"}},
                "asset_exclusions": {{"moda": ["assets/sounds/garand1.wav"]}}"#
        );
        let (_t, table) = compat_world(&[("zcompat", &["moda", "modb"], A_WINS)], &extra);
        assert_eq!(
            asset_reports(&table),
            [r3("zcompat", "sounds/garand1", "superseded_by_profile")],
            "{key}"
        );
        let ms = manifests(&table);
        let a = ms.iter().find(|m| m.mod_id == "moda").unwrap();
        assert_eq!(files(a), ["assets/sounds/garand2.wav"]);
        assert!(ms.iter().any(|m| m.mod_id == "modb"), "modb keeps its file");
        patched_main(&table);
    }
}

/// Among compat mods the later one wins a file; a bad entry is skipped and reported.
#[test]
fn the_later_compat_mod_wins_a_file_and_a_bad_entry_is_skipped() {
    let bad = format!("{B_WINS}\n[[asset_choices]]\nkey = \"sounds/garand2\"\nwiner = \"moda\"\n");
    let (_t, table) = compat_world(
        &[
            ("ycompat", &["moda", "modb"], A_WINS),
            ("zcompat", &["moda", "modb"], &bad),
        ],
        "",
    );
    assert_eq!(
        asset_reports(&table),
        [
            r3("ycompat", "sounds/garand1", "superseded"),
            r3("zcompat", "sounds/garand1", "applied"),
            r3("zcompat", "sounds/garand2", "invalid"),
        ]
    );
    let ms = manifests(&table);
    let a = ms.iter().find(|m| m.mod_id == "moda").unwrap();
    assert_eq!(files(a), ["assets/sounds/garand2.wav"]);
    assert!(ms.iter().any(|m| m.mod_id == "modb"));
    patched_main(&table);
}

/// What the export writes reads back as the same entries.
#[test]
fn asset_choices_toml_reads_back() {
    use qm_core::patch::compat::{asset_choices_toml, AssetChoiceEntry};
    use qm_core::patch::PatchFile;
    let entries = vec![
        (
            "Use Mod A for garand1".to_string(),
            AssetChoiceEntry {
                key: "sounds/garand1".into(),
                group: Some("sounds/garand#".into()),
                winner: "moda".into(),
                leaves_out: [
                    (
                        "modb".to_string(),
                        vec!["assets/sounds/garand1.wav".to_string()],
                    ),
                    (
                        "faction:example".to_string(),
                        vec!["allied_idle".to_string()],
                    ),
                ]
                .into(),
            },
        ),
        (
            String::new(),
            AssetChoiceEntry {
                key: "sprites/logo".into(),
                group: None,
                winner: "vanilla".into(),
                leaves_out: [(
                    "moda".to_string(),
                    vec!["assets/sprites/logo.png".to_string()],
                )]
                .into(),
            },
        ),
    ];
    let text = asset_choices_toml(&entries).unwrap();
    assert!(
        text.starts_with("# Use Mod A for garand1\n[[asset_choices]]"),
        "{text}"
    );
    let file: PatchFile =
        toml::from_str(&format!("[manifest]\nversion = \"1.0.0\"\n\n{text}")).unwrap();
    let back: Vec<&AssetChoiceEntry> = file.asset_choices.iter().filter_map(|e| e.ok()).collect();
    let want: Vec<&AssetChoiceEntry> = entries.iter().map(|(_, e)| e).collect();
    assert_eq!(back, want);
}
