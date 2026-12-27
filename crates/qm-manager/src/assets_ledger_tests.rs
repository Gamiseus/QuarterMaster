use std::collections::BTreeMap;
use std::path::Path;

use qm_core::patch::faction::LoadedFaction;
use qm_core::patch::loader::{classify_asset_relative_path, AutoAssetManifest};

use super::*;
use crate::vanilla_assets::{VanillaAsset, VanillaAssetListing};

fn game(paths: &[&str]) -> VanillaAssetListing {
    VanillaAssetListing::new(
        paths
            .iter()
            .map(|p| VanillaAsset {
                path: (*p).to_string(),
                size: 1,
                width: p.ends_with(".png").then_some(32),
                height: p.ends_with(".png").then_some(48),
            })
            .collect(),
    )
}

fn manifest(mod_id: &str, dir: &Path, rels: &[&str]) -> AutoAssetManifest {
    AutoAssetManifest {
        mod_id: mod_id.to_string(),
        dir: dir.to_string_lossy().replace('\\', "/"),
        assets: rels
            .iter()
            .map(|r| classify_asset_relative_path(r).unwrap())
            .collect(),
    }
}

fn ledger(
    manifests: &[AutoAssetManifest],
    factions: &[LoadedFaction],
    listing: Option<&VanillaAssetListing>,
    choices: &[(&str, &str)],
) -> AssetLedger {
    let choices: BTreeMap<String, String> = choices
        .iter()
        .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
        .collect();
    build(&LedgerInput {
        manifests,
        factions,
        listing,
        choices: &choices,
        compat: &BTreeMap::new(),
        last_run: &BTreeMap::new(),
    })
}

fn codes(notes: &[LedgerNote]) -> Vec<&str> {
    notes.iter().map(|n| n.code.as_str()).collect()
}

#[test]
fn the_last_source_wins_until_a_choice_names_another() {
    let d = Path::new("D:/Mods");
    let listing = game(&[
        "sounds/garand1.wav",
        "sounds/garand2.wav",
        "sounds/garand3.wav",
    ]);
    let a = manifest(
        "a",
        d,
        &["assets/sounds/garand1.wav", "assets/sounds/garand2.wav"],
    );
    let b = manifest(
        "b",
        d,
        &["assets/sounds/garand1.wav", "assets/sounds/garand3.wav"],
    );
    let ms = [a, b];

    let l = ledger(&ms, &[], Some(&listing), &[]);
    let g = l.group("sounds/garand#").unwrap();
    assert_eq!(
        g.claimants,
        [
            GroupClaimant {
                source: "a".into(),
                files: 2
            },
            GroupClaimant {
                source: "b".into(),
                files: 2
            }
        ]
    );
    let winners = |l: &AssetLedger| -> Vec<String> {
        l.group("sounds/garand#")
            .unwrap()
            .slots
            .iter()
            .map(|s| s.winner.clone())
            .collect()
    };
    assert_eq!(winners(&l), ["b", "a", "b"]);

    // A group choice: `a` wins where it has a file; where it has none, today's winner stays.
    let l = ledger(&ms, &[], Some(&listing), &[("sounds/garand#", "a")]);
    assert_eq!(winners(&l), ["a", "a", "b"]);
    assert_eq!(
        codes(&l.slot("sounds/garand3").unwrap().notes),
        ["filled_from"]
    );
    assert_eq!(
        exclusions(&l),
        BTreeMap::from([(
            "b".to_string(),
            vec!["assets/sounds/garand1.wav".to_string()]
        )])
    );

    // A slot choice beats the group's; `vanilla` leaves every file of the slot out.
    let l = ledger(
        &ms,
        &[],
        Some(&listing),
        &[
            ("sounds/garand#", "a"),
            ("sounds/garand1", "b"),
            ("sounds/garand2", "vanilla"),
        ],
    );
    assert_eq!(winners(&l), ["b", "vanilla", "b"]);
    assert_eq!(
        l.slot("sounds/garand1").unwrap().choice.as_deref(),
        Some("b")
    );
    assert_eq!(
        exclusions(&l),
        BTreeMap::from([(
            "a".to_string(),
            vec![
                "assets/sounds/garand1.wav".to_string(),
                "assets/sounds/garand2.wav".to_string()
            ]
        )])
    );

    // Vanilla for the whole group.
    let l = ledger(&ms, &[], Some(&listing), &[("sounds/garand#", "vanilla")]);
    assert_eq!(winners(&l), ["vanilla", "vanilla", "vanilla"]);
    let ex = exclusions(&l);
    assert_eq!(ex["a"].len(), 2);
    assert_eq!(ex["b"].len(), 2);
    assert!(l.has_key("sounds/garand#") && l.has_key("sounds/garand2") && !l.has_key("sounds"));
}
