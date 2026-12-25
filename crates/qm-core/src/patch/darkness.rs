//! A battle condition's `darkness`: the game draws its night sky at a strength of 0 to 1.
//! The game draws night in one place (`drawState0`, `nightSky` over the field and under the
//! HUD, at a `nightBlend` that is Mazocore's day and night in that mode, else 1 while
//! `player.bcModNight == 1`) and lights it by fires in `updateLight`, only while
//! `player.bcModNight == 1`. Two hooks ask `__qm_night` (conditions_runtime.lua) instead of that
//! check, and the sky's alpha is multiplied by `__qm_night_strength`. Added when a loaded mod lists `condition_keys`, or an
//! active faction's condition sets `darkness`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::CONDITION_KEYS_FEATURE;

const NIGHT_ON: &str =
    r#"player\.bcModNight == 1 or \(player\.mnb2SubGame == 99 and specialEvent == "Halloween"\)"#;

/// (id, target, pattern, payload, times) for each hook.
pub fn sites() -> [(&'static str, &'static str, String, &'static str, usize); 3] {
    [
        (
            "qm_night_draw",
            "includes/drawFiles.lua",
            format!(r"or \(\(({NIGHT_ON})\) and 1 or 0\)"),
            "or ((__qm_night(${1})) and 1 or 0)",
            1,
        ),
        (
            "qm_night_strength",
            "includes/drawFiles.lua",
            r"love\.graphics\.setColor\( love\.math\.colorFromBytes\(255, 255, 255, \(255-foo\)\*nightBlend\)\)"
                .to_string(),
            "love.graphics.setColor( love.math.colorFromBytes(255, 255, 255, (255-foo)*nightBlend * __qm_night_strength()))",
            1,
        ),
        (
            "qm_night_light",
            "includes/urb_engine.lua",
            format!(r"(function updateLight\(dt\)\s*\n[ \t]*ambientLightMax = 0\s*\n[ \t]*)if\(({NIGHT_ON})\) then"),
            "${1}if(__qm_night(${2})) then",
            1,
        ),
    ]
}

/// Whether a loaded mod asks for the condition keys, or an active faction's condition is dark.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter()
        .any(|m| m.features.contains(CONDITION_KEYS_FEATURE))
        || active
            .iter()
            .any(|lf| lf.faction.conditions.values().any(|c| c.darkness.is_some()))
}

/// The night hooks, when darkness is wanted.
pub fn build_darkness_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    sites()
        .into_iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Conditions: a condition's darkness draws the night",
                target,
                &pattern,
                payload,
                times,
            )
        })
        .collect()
}
