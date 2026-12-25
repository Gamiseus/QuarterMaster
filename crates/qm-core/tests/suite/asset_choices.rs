//! Asset choices in the plan: the files a choice leaves out are not
//! in their mod's asset manifest, in the DLL and in the simulation alike.

use std::fs;
use std::path::Path;

use qm_core::handshake::LaunchConfig;
use qm_core::patch::loader::{auto_asset_manifest, AutoAssetManifest};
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
