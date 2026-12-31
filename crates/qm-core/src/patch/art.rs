//! Art for each soldier: the game looks a soldier's frame up by his unit's tag
//! (`frame = frame or _G[soldier.tag.."_"..soldier.state]`, in `drawSoldiers`, then draws his
//! shadow and himself with it; a Pionier at work has his own frames first) and
//! leaves a corpse as a deco named `<tag>_dead`. The hooks ask `__qm_art` (art_runtime.lua)
//! for the frame instead, so a soldier is drawn with his class's look or his unit variant's
//! (each frame they lack is the unit's), and his corpse keeps the look. Added when a loaded mod
//! lists `unit_art`, or an active faction has unit variants or class looks.
//!
//! Held launchers: right after the soldier's shadow and his frame, `__qm_held` draws the
//! launcher he holds where the frame has a hold point (art_runtime.lua). Added when a loaded mod
//! lists `held_launchers`, or an active faction has `[launchers]`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{HELD_LAUNCHERS_FEATURE, UNIT_ART_FEATURE, WEAPON_POSES_FEATURE};

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 2] = [
    (
        "qm_art_soldier",
        "includes/drawFiles.lua",
        r#"_G\[soldier\.tag\.\."_"\.\.soldier\.state\]"#,
        r#"__qm_art(soldier, "_"..soldier.state, true)"#,
        1,
    ),
    (
        "qm_art_corpse",
        "includes/urb_engine.lua",
        r#"(player\.deco\[#player\.deco\]\.name = outcome == "burn" and "allied_deadBBQ" or dude\.tag\.\."_dead")"#,
        r#"${1}; if outcome ~= "burn" then __qm_art_deco(player.deco[#player.deco], dude, "_dead") end"#,
        2,
    ),
];

/// (id, target, pattern, payload) for each held-launcher hook: after the shadow (2 pixels
/// down and right) and after the frame, both drawn from `frame`.
pub const HELD_SITES: [(&str, &str, &str, &str); 2] = [
    (
        "qm_held_shadow",
        "includes/drawFiles.lua",
        r#"(love\.graphics\.draw\(frame, soldier\.x\+2, soldier\.y\+2, soldier\.rotation, 0\.5, 0\.5, w/2, h/2\))"#,
        r#"${1}; __qm_held(soldier, 2)"#,
    ),
    (
        "qm_held_soldier",
        "includes/drawFiles.lua",
        r#"(love\.graphics\.draw\(frame, soldier\.x, soldier\.y, soldier\.rotation, 0\.5, 0\.5, w/2, h/2\))"#,
        r#"${1}; __qm_held(soldier, 0)"#,
    ),
];

/// Whether a loaded mod asks for held launchers, or an active faction has some.
pub fn held_wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter()
        .any(|m| m.features.contains(HELD_LAUNCHERS_FEATURE))
        || active.iter().any(|lf| !lf.faction.launchers.is_empty())
}

/// Whether a loaded mod asks for unit art, or an active faction has some (a launcher's pose
/// is drawn through the same hooks, and so are a tank crew's look and a crewman's bail-out).
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    crate::patch::crews::wanted(mods, active)
        || mods.iter().any(|m| {
            m.features.contains(UNIT_ART_FEATURE) || m.features.contains(WEAPON_POSES_FEATURE)
        })
        || active.iter().any(|lf| {
            !lf.faction.unit_art.is_empty()
                || !lf.faction.class_looks.is_empty()
                || lf.faction.ordnance.iter().any(|o| o.pose.is_some())
                || lf
                    .faction
                    .weapons
                    .iter()
                    .any(|w| w.behaviour.pose.as_ref().is_some_and(|p| p.name.is_some()))
        })
}

/// The art hooks, when unit art is wanted, and the held-launcher hooks, when they are.
pub fn build_art_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let mut out = Vec::new();
    if wanted(mods, active) {
        out.extend(SITES.iter().map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Art: a soldier is drawn with his class's or variant's look",
                target,
                pattern,
                payload,
                *times,
            )
        }));
    }
    if held_wanted(mods, active) {
        out.extend(HELD_SITES.iter().map(|(id, target, pattern, payload)| {
            regex_patch_times(
                id,
                "QuarterMaster Art: the launcher a soldier holds is drawn over his frame",
                target,
                pattern,
                payload,
                1,
            )
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each hook matches the game's code once for the frame his shadow and he are drawn with,
    /// and twice where he leaves his corpse; no frame is looked up by the tag alone after it.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [UNIT_ART_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_art_patches(&[meta], &[]);
        assert_eq!(patches.len(), SITES.len());
        let mut texts = std::collections::HashMap::new();
        for (p, (_, target, _, _, times)) in patches.iter().zip(SITES) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let text = texts.entry(target).or_insert_with(|| {
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned()
            });
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, times, "{target}: {:?}", entry.warnings);
            *text = rope.to_string();
        }
        let draw = &texts["includes/drawFiles.lua"];
        assert!(!draw.contains(r#"_G[soldier.tag.."_"..soldier.state]"#));
        assert!(draw.contains(r#"frame = frame or __qm_art(soldier, "_"..soldier.state, true)"#));
        let urb = &texts["includes/urb_engine.lua"];
        assert_eq!(
            urb.matches(r#"dude.tag.."_dead"; if outcome ~= "burn" then __qm_art_deco(player.deco[#player.deco], dude, "_dead") end"#)
                .count(),
            2
        );
        assert!(build_art_patches(&[ModMeta::default()], &[]).is_empty());
    }

    /// The held-launcher hooks each fit one line, the shadow's and the frame's, with or without
    /// the art hook before them.
    #[test]
    fn held_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let game =
            String::from_utf8_lossy(&std::fs::read(base.join("includes/drawFiles.lua")).unwrap())
                .into_owned();
        for features in [
            vec![HELD_LAUNCHERS_FEATURE],
            vec![UNIT_ART_FEATURE, HELD_LAUNCHERS_FEATURE],
        ] {
            let meta = ModMeta {
                id: "example_mod".into(),
                features: features.iter().map(|f| f.to_string()).collect(),
                ..ModMeta::default()
            };
            let patches = build_art_patches(&[meta], &[]);
            let mut rope = crop::Rope::from(game.as_str());
            let mut held = 0;
            for p in &patches {
                let Patch::Regex(p) = p else {
                    panic!("a regex patch")
                };
                let id = p.id.clone().unwrap_or_default();
                if id == "qm_art_corpse" {
                    continue;
                }
                let entry = p
                    .apply("includes/drawFiles.lua", &mut rope, Path::new("test"))
                    .unwrap();
                if id.starts_with("qm_held") {
                    assert_eq!(entry.matched_count, 1, "{id}: {:?}", entry.warnings);
                    held += 1;
                }
            }
            assert_eq!(held, 2);
            let text = rope.to_string();
            let shadow = text
                .lines()
                .find(|l| l.contains("soldier.x+2, soldier.y+2, soldier.rotation, 0.5, 0.5"))
                .unwrap();
            assert!(
                shadow.trim_end().ends_with("; __qm_held(soldier, 2)"),
                "{shadow}"
            );
            let body = text
                .lines()
                .find(|l| l.contains("__qm_held(soldier, 0)"))
                .unwrap();
            assert!(
                body.contains(", soldier.x, soldier.y, soldier.rotation, 0.5, 0.5,"),
                "{body}"
            );
            assert_eq!(text.matches("__qm_held(").count(), 2);
        }
    }
}
