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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each hook matches the game's code once, in the night drawing and in updateLight.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [CONDITION_KEYS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_darkness_patches(&[meta], &[]);
        assert_eq!(patches.len(), 3);
        let mut texts = std::collections::HashMap::new();
        for (p, (_, target, ..)) in patches.iter().zip(sites()) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let text = texts.entry(target).or_insert_with(|| {
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned()
            });
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{target}: {:?}", entry.warnings);
            *text = rope.to_string();
        }
        let draw = &texts["includes/drawFiles.lua"];
        let at = draw.find("or ((__qm_night(player.bcModNight == 1 or (player.mnb2SubGame == 99 and specialEvent == \"Halloween\"))) and 1 or 0)").expect("the draw hook");
        let strength = draw
            .find("(255-foo)*nightBlend * __qm_night_strength()")
            .expect("the strength");
        let sky = draw.find("love.graphics.draw(nightSky").expect("the sky");
        assert!(
            at < strength && strength < sky,
            "the strength is set for the sky's draw"
        );
        let urb = &texts["includes/urb_engine.lua"];
        let light = urb.find("function updateLight(dt)").unwrap();
        assert!(urb[light..light + 200].contains("if(__qm_night(player.bcModNight == 1"));
        assert!(build_darkness_patches(&[ModMeta::default()], &[]).is_empty());
    }
}
