//! The Campaign's maps: the hooks that let `QM.Campaign` (`campaign_runtime.lua`) choose the
//! builder of a step's map. The runtime wraps `generateBiome` itself; these hooks hand the
//! game's checks for the beach landing (`player.gainz == 1`) to `__qm_beach` and its checks for a
//! Roer map (the river across the middle) to `__qm_roer`, so another map at step 1 starts as any
//! other battle and a Roer map anywhere has its river. `__qm_opening` draws a faction's opening
//! card there in place of the landing's. Added when a loaded mod lists
//! `campaign_maps` in `qm_features`, or an active faction has `[campaign]`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The feature name a mod lists to get the hooks.
pub const FEATURE: &str = "campaign_maps";

/// (id, target, pattern, payload, times). Each check left out here goes by the step, as the
/// game's: the sector names, the Campaign's difficulty (which Germans carry what, bunker guns),
/// Violence of Action never on the first battle, and the options only the first battle offers.
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    // Hardcore D-Day: the Germans' kit, the landing's armour and the squad's start.
    (
        "qm_campaign_hardcore_kit",
        "includes/ai.lua",
        r#"\(player\.hardcoreDDay == 1 and player\.gainz == 1\)"#,
        r#"(player.hardcoreDDay == 1 and __qm_beach())"#,
        6,
    ),
    (
        "qm_campaign_hardcore_start",
        "includes/urb_engine.lua",
        r#"player\.hardcoreDDay == 1 and player\.gainz == 1"#,
        r#"player.hardcoreDDay == 1 and __qm_beach()"#,
        2,
    ),
    (
        "qm_campaign_hardcore_armour",
        "includes/urb_engine.lua",
        r#"player\.gainz == 1 and player\.hardcoreDDay == 1"#,
        r#"__qm_beach() and player.hardcoreDDay == 1"#,
        1,
    ),
    // The Germans on the bluffs see a flagged soldier coming up the beach.
    (
        "qm_campaign_bluffs",
        "includes/ai.lua",
        r#"soldier\.faction == "axis" and player\.gainz == 1 and alliedFrontLine\(\) < 2000"#,
        r#"soldier.faction == "axis" and __qm_beach() and alliedFrontLine() < 2000"#,
        1,
    ),
    // Loot past the waterline, and the Stuart and jeep that come later on the beach.
    (
        "qm_campaign_beach_loot_vehicles",
        "includes/bcChecks.lua",
        r#"if\(player\.gainz == 1\) then"#,
        r#"if(__qm_beach()) then"#,
        4,
    ),
    // Step 1 on another map: the faction's opening card ([intro] date and unit) over the field,
    // drawn where the landing's is.
    (
        "qm_campaign_opening",
        "includes/drawFiles.lua",
        r#"if\(player\.gainz == 1 and player\.landed == 0\) then"#,
        "if __qm_opening then __qm_opening() end\n  if(player.gainz == 1 and player.landed == 0) then",
        1,
    ),
    // The beach's overlay while the boats come in.
    (
        "qm_campaign_beach_head",
        "includes/drawFiles.lua",
        r#"player\.beaching == 1 and player\.gainz == 1"#,
        r#"player.beaching == 1 and __qm_beach()"#,
        1,
    ),
    // Roads, houses and walls kept off the sand.
    (
        "qm_campaign_beach_clear",
        "includes/mapBuild.lua",
        r#"if\(player\.gainz == 1\) then"#,
        r#"if(__qm_beach()) then"#,
        11,
    ),
    // The surf, the distant explosions and "don't stop" on the sand.
    (
        "qm_campaign_beach_surf",
        "includes/urb_engine.lua",
        r#"if\(player\.gainz == 1 \) then(\s*)ddayExploLoop:setVolume"#,
        r#"if(__qm_beach()) then${1}ddayExploLoop:setVolume"#,
        1,
    ),
    (
        "qm_campaign_beach_explosions",
        "includes/urb_engine.lua",
        r#"if\(player\.gainz == 1\) then(\s*)ddayExploLoop:play\(\)"#,
        r#"if(__qm_beach()) then${1}ddayExploLoop:play()"#,
        1,
    ),
    // Where the Germans and the squad's replacements come in.
    (
        "qm_campaign_beach_enemies",
        "includes/urb_engine.lua",
        r#"if\(player\.gainz == 1\) then(\s*)spawnAxisTroops\(randNbr\(9800\)\+3000"#,
        r#"if(__qm_beach()) then${1}spawnAxisTroops(randNbr(9800)+3000"#,
        2,
    ),
    (
        "qm_campaign_beach_boat",
        "includes/urb_engine.lua",
        r#"if\(player\.gainz == 1\) then((?:\s*--[^\n]*)*\s*)createPara\(665"#,
        r#"if(__qm_beach()) then${1}createPara(665"#,
        2,
    ),
    // A Roer map: the river across the middle, its bridges, sounds and wading.
    (
        "qm_campaign_roer_ai",
        "includes/ai.lua",
        r#"player\.gainz > 215 and player\.gainz < 232 and player\.shuffleMaps == 0 or inRoer\(\)"#,
        r#"__qm_roer(player.gainz > 215 and player.gainz < 232 and player.shuffleMaps == 0 or inRoer())"#,
        3,
    ),
    (
        "qm_campaign_roer_map",
        "includes/mapBuild.lua",
        r#"player\.gainz > 215 and player\.gainz < 232 and player\.shuffleMaps == 0 or inRoer\(\)"#,
        r#"__qm_roer(player.gainz > 215 and player.gainz < 232 and player.shuffleMaps == 0 or inRoer())"#,
        16,
    ),
    (
        "qm_campaign_roer_game",
        "includes/urb_engine.lua",
        r#"player\.gainz > 215 and player\.gainz < 232 and player\.shuffleMaps == 0 or inRoer\(\)"#,
        r#"__qm_roer(player.gainz > 215 and player.gainz < 232 and player.shuffleMaps == 0 or inRoer())"#,
        3,
    ),
];

/// The snow hooks (`QM.Maps.snow`): snow falls wherever a map's snow is on, not only at the
/// Ardennes steps or on a cold morning, and the game's `mapReset` (and a new profile) clears
/// the map's snow with its own `snowDay`.
pub const SNOW_SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_snow_falls",
        "includes/ai.lua",
        r#"if\(\(player\.gainz > 186 and player\.gainz < 216\) or checkBc\(12\)\) then"#,
        r#"if((player.gainz > 186 and player.gainz < 216) or checkBc(12) or (__qm_snowing and __qm_snowing())) then"#,
        1,
    ),
    (
        "qm_snow_reset",
        "includes/urb_engine.lua",
        r#"(?m)^([ \t]*)player\.snowDay = 0[ \t]*$"#,
        r#"${1}player.snowDay = 0 player.qmSnow = nil"#,
        3,
    ),
];

fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(FEATURE))
        || active.iter().any(|lf| lf.faction.campaign.is_some())
}

/// The snow hooks, wherever a map's snow can be set: `[campaign]` or map types.
pub fn build_snow_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) && !crate::patch::map::wanted(mods, active) {
        return Vec::new();
    }
    SNOW_SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Maps: a map's snow",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

/// The hooks, for a mod that lists `campaign_maps` or an active faction with `[campaign]`.
pub fn build_campaign_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Campaign: the map a step is built on",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each hook matches the game's code as often as it says, and no `player.gainz == 1` of the
    /// beach's is left in the lines it hooks.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_campaign_patches(&[meta], &[]);
        assert_eq!(patches.len(), SITES.len());
        let mut files: std::collections::BTreeMap<&str, crop::Rope> = Default::default();
        for (patch, (id, target, _, _, times)) in patches.iter().zip(SITES) {
            let Patch::Regex(p) = patch else {
                panic!("{id} is a regex patch")
            };
            let rope = files.entry(target).or_insert_with(|| {
                crop::Rope::from(
                    String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).as_ref(),
                )
            });
            let entry = p.apply(target, rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, *times, "{id}: {:?}", entry.warnings);
        }
        let ai = files["includes/ai.lua"].to_string();
        assert_eq!(ai.matches("__qm_beach()").count(), 7);
        assert_eq!(ai.matches("__qm_roer(").count(), 3);
        let map = files["includes/mapBuild.lua"].to_string();
        assert!(!map.contains("if(player.gainz == 1) then"));
        assert!(map.contains("if(player.shuffleMaps == 0 or player.gainz == 1) then"));
        let urb = files["includes/urb_engine.lua"].to_string();
        // Left as the game's: the landing's own start (landed is set for another map), the
        // options, the sector names.
        assert!(urb.contains("if (player.gainz == 1 and player.landed == 0) then"));
        // The options (Shuffle Maps, Hardcore D-Day) and an empty check.
        assert_eq!(urb.matches("if(player.gainz == 1) then").count(), 4);
        assert_eq!(urb.matches("__qm_beach()").count(), 9);
        let draw = files["includes/drawFiles.lua"].to_string();
        assert!(draw.contains(
            "if __qm_opening then __qm_opening() end\n  if(player.gainz == 1 and player.landed == 0) then"
        ));
    }

    #[test]
    fn no_hooks_unless_asked() {
        assert!(build_campaign_patches(&[ModMeta::default()], &[]).is_empty());
        assert!(build_snow_patches(&[ModMeta::default()], &[]).is_empty());
    }

    /// The snow hooks match the game's code as often as they say.
    #[test]
    fn snow_hooks_fit_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_snow_patches(&[meta], &[]);
        assert_eq!(patches.len(), SNOW_SITES.len());
        for (patch, (id, target, _, _, times)) in patches.iter().zip(SNOW_SITES) {
            let text =
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
            let mut rope = crop::Rope::from(text.as_str());
            let Patch::Regex(p) = patch else {
                panic!("a regex patch")
            };
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, *times, "{id}: {:?}", entry.warnings);
        }
    }
}
