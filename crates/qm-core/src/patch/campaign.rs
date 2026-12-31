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
        r#"player\.gainz ~= 1 or player\.hardcoreDDay ~= 1"#,
        r#"not __qm_beach() or player.hardcoreDDay ~= 1"#,
        1,
    ),
    // The Assault condition's armour: the game leaves it out of the landing alone.
    (
        "qm_campaign_assault_armour",
        "includes/bcChecks.lua",
        r#"if player\.gainz > 1 then spawnAssaultArmor\(\) end"#,
        r#"if not __qm_beach() then spawnAssaultArmor() end"#,
        1,
    ),
    (
        "qm_campaign_assault_armour_again",
        "includes/urb_engine.lua",
        r#"if player\.gainz > 1 then spawnAssaultArmor\(\) end"#,
        r#"if not __qm_beach() then spawnAssaultArmor() end"#,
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
    // drawn where the landing's cards are (`Landing.briefing`; the landing itself is off, since
    // `landed` is set for another map).
    (
        "qm_campaign_opening",
        "includes/drawFiles.lua",
        r#"(\r?\n[ \t]*)(if landingTime then\r?\n[ \t]*Landing\.briefing\()"#,
        "${1}if __qm_opening then __qm_opening() end${1}${2}",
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
        r#"if\(player\.gainz == 1\) then(\s*)spawnAxisTroops\(randNbr\(9800"#,
        r#"if(__qm_beach()) then${1}spawnAxisTroops(randNbr(9800"#,
        2,
    ),
    (
        "qm_campaign_beach_zb60",
        "includes/urb_engine.lua",
        r#"if\(player\.gainz == 1\) then(\s*player\.deployedVehicles\[#player\.deployedVehicles\]\.x = randNbr\(9000\))"#,
        r#"if(__qm_beach()) then${1}"#,
        1,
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
        r#"or checkBc\(12\)\) then"#,
        r#"or checkBc(12) or (__qm_snowing and __qm_snowing())) then"#,
        1,
    ),
    (
        "qm_snow_reset",
        "includes/urb_engine.lua",
        r#"(?m)^([ \t]*)player\.snowDay = 0[ \t]*$"#,
        r#"${1}player.snowDay = 0 player.qmSnow = nil"#,
        // mapReset and newProfile; the profile migration that adds a missing snowDay
        // (profileMigrations.lua) has no QuarterMaster snow to clear.
        2,
    ),
];

/// The feature name a mod lists for `[campaign]` `length` and `days`.
pub const LENGTH_FEATURE: &str = "campaign_length";

/// The war's end, by `[campaign]` `length` and `days` (`QM.Campaign.length`, `days`): the
/// Campaign menu's checks for a won war (step 333) and a lost one (day 333).
pub const LENGTH_SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_campaign_won",
        "includes/urb_engine.lua",
        r#"player\.gainz >= 333"#,
        r#"player.gainz >= __qm_campaign_length()"#,
        2,
    ),
    (
        "qm_campaign_lost",
        "includes/urb_engine.lua",
        r#"player\.dayz >= 333"#,
        r#"player.dayz >= __qm_campaign_days()"#,
        2,
    ),
    // The ribbons for reaching each sector (awardSectorRibbon): the game looks through the
    // steps a won battle went over for one a sector starts at. On another length they are read
    // on the game's scale, and one battle can go over more than one sector's start: a sector's
    // ribbon comes once the step has reached the sector, if it isn't held yet.
    (
        "qm_campaign_sector_ribbons",
        "includes/urb_engine.lua",
        r#"for map = previousMap \+ 1, player\.gainz do"#,
        r#"for map in __qm_ribbon_steps(previousMap, player.gainz, sectorRibbons) do"#,
        1,
    ),
    // The map the game builds goes by the step of the game's Campaign.
    (
        "qm_campaign_step_biome",
        "includes/mapBuild.lua",
        r#"(?m)^([ \t]*)foo = player\.gainz[ \t]*$"#,
        r#"${1}foo = __qm_vstep()"#,
        1,
    ),
    // The debrief's sector, by the step the battle started at.
    (
        "qm_campaign_step_debrief",
        "includes/urb_engine.lua",
        r#"player\.gainStart(\s*)(==|~=|<=|>=|<|>)(\s*)(\d+)"#,
        r#"__qm_vstep(player.gainStart)${1}${2}${3}${4}"#,
        19,
    ),
    // The chance of a German counter-attack grows with the step.
    (
        "qm_campaign_step_counter",
        "includes/bcChecks.lua",
        r#"\(player\.gainz/3\)"#,
        r#"(__qm_vstep()/3)"#,
        1,
    ),
];

/// The step map: every check of the Campaign's step against a number, in the files the game
/// loads, reads the matching step of the game's Campaign (`QM.Campaign.vanillaStep`, the step
/// itself outside the Campaign or at the game's length). (target, matches in the game's code.)
pub const STEP_MAP_FILES: &[(&str, usize)] = &[
    ("includes/ai.lua", 34),
    ("includes/bcChecks.lua", 37),
    ("includes/campaignMemorial.lua", 1),
    ("includes/casualtyScene.lua", 1),
    ("includes/drawFiles.lua", 2),
    ("includes/mapBuild.lua", 140),
    ("includes/mnb2.lua", 23),
    ("includes/optionsMenu.lua", 2),
    ("includes/pionier.lua", 1),
    ("includes/urb_engine.lua", 136),
];

/// A check of the step against a number.
pub const STEP_MAP_PATTERN: &str = r#"player\.gainz(\s*)(==|~=|<=|>=|<|>)(\s*)(\d+)"#;
/// A threshold (`<`, `>=` ...) reads the step of the game's Campaign that the step stands for;
/// an exact check (`==`, `~=`) holds at the first step that stands for the number, so what the
/// game does once at a step (the beach, leaving it) is done once.
pub const STEP_MAP_PAYLOAD: &str = r#"__qm_step_check(player.gainz, "${2}", ${4})"#;

/// After every other patch, QuarterMaster's own included: the checks they write or keep (the
/// Roer's, the snow's) are read on the Campaign's scale too.
const STEP_MAP_PRIORITY: crate::patch::Priority = crate::patch::faction::FACTION_PATCH_PRIORITY + 5;

/// Whether a loaded mod lists `campaign_length` or an active faction sets `length` or `days`.
pub fn length_wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(LENGTH_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .campaign
                .as_ref()
                .is_some_and(|c| c.length.is_some() || c.days.is_some())
        })
}

/// The war's end and the step map, for a mod that lists `campaign_length` or an active
/// faction whose `[campaign]` sets `length` or `days`.
pub fn build_length_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !length_wanted(mods, active) {
        return Vec::new();
    }
    let mut out: Vec<Patch> = LENGTH_SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Campaign: the war's length",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect();
    for (target, _) in STEP_MAP_FILES {
        let id = format!(
            "qm_campaign_step_map_{}",
            target
                .trim_start_matches("includes/")
                .trim_end_matches(".lua")
        );
        let mut p = regex_patch_times(
            &id,
            "QuarterMaster Campaign: the game's checks by step, on the Campaign's scale",
            target,
            STEP_MAP_PATTERN,
            STEP_MAP_PAYLOAD,
            1,
        );
        if let Patch::Regex(r) = &mut p {
            // Every check there is, however many the game has.
            r.times = None;
            r.priority = Some(STEP_MAP_PRIORITY);
        }
        out.push(p);
    }
    out
}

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
        let base = qm_schema::dev_decompile!();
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
        assert_eq!(urb.matches("__qm_beach()").count(), 11);
        let draw = files["includes/drawFiles.lua"].to_string();
        assert!(draw.contains(
            "if __qm_opening then __qm_opening() end\r\n  if landingTime then\r\n    Landing.briefing("
        ));
    }

    /// A mod may have changed the numbers on the lines these hooks go to: they still find them.
    #[test]
    fn hooks_find_lines_a_mod_has_edited() {
        for (id, sites, line) in [
            (
                "qm_campaign_beach_enemies",
                SITES,
                "if(player.gainz == 1) then \n      spawnAxisTroops(randNbr(9800 + extra)+3000, randNbr(720), \"\")",
            ),
            (
                "qm_snow_falls",
                SNOW_SITES,
                "if((player.gainz > 184 and player.gainz < 216) or checkBc(12)) then",
            ),
        ] {
            let (_, _, pattern, _, _) = sites.iter().find(|s| s.0 == id).unwrap();
            assert!(regex::Regex::new(pattern).unwrap().is_match(line), "{id}");
        }
    }

    #[test]
    fn no_hooks_unless_asked() {
        assert!(build_campaign_patches(&[ModMeta::default()], &[]).is_empty());
        assert!(build_snow_patches(&[ModMeta::default()], &[]).is_empty());
        assert!(build_length_patches(&[ModMeta::default()], &[]).is_empty());
        // campaign_maps alone leaves the game's steps alone.
        let maps = ModMeta {
            id: "example_mod".into(),
            features: [FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        assert!(build_length_patches(&[maps], &[]).is_empty());
    }

    /// The war's end and the step map fit the game's code: each hook matches as often as it
    /// says, the step map finds as many checks as it says, and afterwards no check of the step
    /// against a number is left in the files the game loads.
    #[test]
    fn length_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [LENGTH_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_length_patches(&[meta], &[]);
        assert_eq!(patches.len(), LENGTH_SITES.len() + STEP_MAP_FILES.len());
        let mut files: std::collections::BTreeMap<String, crop::Rope> = Default::default();
        let expected: Vec<(&str, usize)> = LENGTH_SITES
            .iter()
            .map(|(_, t, _, _, n)| (*t, *n))
            .chain(STEP_MAP_FILES.iter().copied())
            .collect();
        for (patch, (target, times)) in patches.iter().zip(&expected) {
            let Patch::Regex(p) = patch else {
                panic!("{target}: a regex patch")
            };
            let rope = files.entry(target.to_string()).or_insert_with(|| {
                crop::Rope::from(
                    String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).as_ref(),
                )
            });
            let entry = p.apply(target, rope, Path::new("test")).unwrap();
            assert_eq!(
                entry.matched_count, *times,
                "{:?} on {target}: {:?}",
                p.id, entry.warnings
            );
        }
        let left = regex::Regex::new(STEP_MAP_PATTERN).unwrap();
        for (target, rope) in &files {
            let text = rope.to_string();
            assert!(!left.is_match(&text), "{target}: a check of the step left");
        }
        let urb = files["includes/urb_engine.lua"].to_string();
        assert_eq!(
            urb.matches("player.gainz >= __qm_campaign_length()")
                .count(),
            2
        );
        assert_eq!(
            urb.matches("player.dayz >= __qm_campaign_days()").count(),
            2
        );
        // The sector ribbons: reached, not stepped over; the game's checks on its scale.
        assert!(urb
            .contains("for map in __qm_ribbon_steps(previousMap, player.gainz, sectorRibbons) do"));
        // Steps counted against days stay the Campaign's own.
        assert!(urb.contains("local margin = player.gainz - 1 - player.dayz"));
        assert!(files["includes/mapBuild.lua"]
            .to_string()
            .contains("foo = __qm_vstep()"));
    }

    /// The snow hooks match the game's code as often as they say.
    #[test]
    fn snow_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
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
