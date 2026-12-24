//! Bodies (`QM.Bodies`, `[bodies]`): every place Mud and Blood measures from the middle of a
//! soldier asks `bodies_runtime.lua` for the distance to his body, and a shot's chance, his click
//! square and his circles go through it. Added when a loaded mod lists `bodies` in `qm_features`,
//! or an active faction has `[bodies]`. After the damage hooks: one of them looks for a line of
//! sight as the game writes it, and leaves it standing for these.

use qm_schema::faction::vanilla::BODIES_FEATURE;

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;

const ENGINE: &str = "includes/urb_engine.lua";
const AI: &str = "includes/ai.lua";
const DRAW: &str = "includes/drawFiles.lua";

/// (id, file, pattern, payload, times) for each hook.
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_bodies_blast",
        ENGINE,
        r"distanceCheck\(x, y, dude\.x, dude\.y\)",
        "__qm_body_dist(dude, x, y)",
        6,
    ),
    (
        "qm_bodies_blast_sight",
        ENGINE,
        r"los\(x, dude\.x, y, dude\.y\)",
        "__qm_body_los(dude, x, y)",
        5,
    ),
    (
        "qm_bodies_fire",
        ENGINE,
        r"distanceCheck\(firez\.x, firez\.y, dude\.x, dude\.y\)",
        "__qm_body_dist(dude, firez.x, firez.y)",
        1,
    ),
    // The second is a vehicle on a mine, which has no body: the game's distance.
    (
        "qm_bodies_mine",
        ENGINE,
        r"distanceCheck2\(player\.mineField\[i\], soldier\)",
        "__qm_body_dist(soldier, player.mineField[i].x, player.mineField[i].y)",
        2,
    ),
    (
        "qm_bodies_gas",
        ENGINE,
        r"distanceCheck\(x,y,player\.deployedTroops\[i\]\.x,player\.deployedTroops\[i\]\.y\)",
        "__qm_body_dist(player.deployedTroops[i], x, y)",
        1,
    ),
    (
        "qm_bodies_stun",
        ENGINE,
        r"distanceCheck2\(explo, player\.deployedTroops\[u\]\)",
        "__qm_body_dist(player.deployedTroops[u], explo.x, explo.y)",
        1,
    ),
    (
        "qm_bodies_hit",
        ENGINE,
        r"(        )(local dicez = randNbr\(100\))",
        "${1}baseBonus = __qm_body_hit(player.deployedTroops[tgt], baseBonus) ${2}",
        1,
    ),
    (
        "qm_bodies_hit_turret",
        ENGINE,
        r"local hitDice = randNbr\(100\)",
        "local hitDice = __qm_body_dice(randNbr(100), veh, veh.secondTurretTgt)",
        1,
    ),
    (
        "qm_bodies_hit_coax",
        AI,
        r"local hitDice = randNbr\(200\)",
        "local hitDice = __qm_body_dice(randNbr(200), player.deployedVehicles[i], player.deployedVehicles[i].coaxTgt)",
        1,
    ),
    (
        "qm_bodies_click",
        ENGINE,
        r#"player\.deployedTroops\[i\]\.x-12, player\.deployedTroops\[i\]\.y-12, 25, 25,("troop_")"#,
        "__qm_body_square(player.deployedTroops[i], 1), __qm_body_square(player.deployedTroops[i], 2), __qm_body_square(player.deployedTroops[i], 3), __qm_body_square(player.deployedTroops[i], 3),${1}",
        1,
    ),
    (
        "qm_bodies_box",
        ENGINE,
        r"(v\.retreating <= 0\) then[ \t]*\r?\n[ \t]*if )v\.x >= x1 and v\.x <= x2 and\r?\n[ \t]*v\.y >= y1 and v\.y <= y2 then",
        "${1}__qm_body_boxed(v, x1, y1, x2, y2) then",
        1,
    ),
    (
        "qm_bodies_ring",
        DRAW,
        r"1 \+ \((selectCircle|panicCircle)/10\), 1\+ \((?:selectCircle|panicCircle)/10\)",
        "__qm_body_ring(player.deployedTroops[i], 1 + (${1}/10)), __qm_body_ring(player.deployedTroops[i], 1 + (${1}/10))",
        2,
    ),
];

pub fn build_body_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let wanted = mods.iter().any(|m| m.features.contains(BODIES_FEATURE))
        || active.iter().any(|lf| !lf.faction.bodies.is_empty());
    if !wanted {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|&(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Bodies: a soldier's size in play",
                target,
                pattern,
                payload,
                times,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Each hook matches as often as it should, on the game's files and after the damage hooks,
    /// and no place that measures a blast from a soldier's middle is left.
    #[test]
    fn the_body_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_body_patches(&[ModMeta::default()], &[]).is_empty());
        let meta = |features: &[&str]| ModMeta {
            id: "example_mod".into(),
            features: features.iter().map(|f| f.to_string()).collect(),
            ..ModMeta::default()
        };
        for features in [&["bodies"][..], &["bodies", "damage_hook"]] {
            let mods = [meta(features)];
            let mut patches = crate::patch::damage::build_damage_patches(&mods);
            let before = patches.len();
            patches.extend(build_body_patches(&mods, &[]));
            let mut files: BTreeMap<String, crop::Rope> = BTreeMap::new();
            for (ix, p) in patches.iter().enumerate() {
                let Patch::Regex(p) = p else {
                    panic!("a regex patch")
                };
                let crate::patch::Target::Single(target) = &p.target else {
                    panic!("one file")
                };
                let rope = files.entry(target.clone()).or_insert_with(|| {
                    let text = std::fs::read(base.join(target)).unwrap();
                    crop::Rope::from(String::from_utf8_lossy(&text).as_ref())
                });
                let entry = p.apply(target, rope, Path::new("test")).unwrap();
                if let Some(site) = ix.checked_sub(before).map(|i| SITES[i]) {
                    assert_eq!(
                        entry.matched_count, site.4,
                        "{}: {:?}",
                        site.0, entry.warnings
                    );
                }
            }
            let engine = files[ENGINE].to_string();
            assert!(!engine.contains("dude.x, y, dude.y)"));
            assert_eq!(engine.matches("__qm_kill(dude").count(), before.min(1));
        }
    }
}
