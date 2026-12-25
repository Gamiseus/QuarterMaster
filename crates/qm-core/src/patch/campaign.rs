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
    // The ribbons for reaching each sector (postMissionAdmin): the game gives each in its
    // sector's first two or three steps. On another length a step can stand for more than one
    // of the game's, so a window could be stepped over: a sector's ribbon comes once the step
    // has reached the sector, if it isn't held yet (each branch checks hasRib).
    (
        "qm_campaign_sector_ribbons",
        "includes/urb_engine.lua",
        r#"player\.gainz >= (\d+) and player\.gainz < (\d+)( and\s+hasRib\()"#,
        r#"__qm_ribbon_step(${1}, ${2})${3}"#,
        16,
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
    ("includes/bcChecks.lua", 34),
    ("includes/campaignMemorial.lua", 1),
    ("includes/casualtyScene.lua", 1),
    ("includes/drawFiles.lua", 2),
    ("includes/mapBuild.lua", 142),
    ("includes/mnb2.lua", 22),
    ("includes/optionsMenu.lua", 2),
    ("includes/pionier.lua", 1),
    ("includes/urb_engine.lua", 133),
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
    // A mod's game mode names the maps of its battles.
    mods.iter().any(|m| m.features.contains(FEATURE))
        || crate::patch::modes::wanted(mods)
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
