//! Crews who leave their vehicles: the game makes each one at the spot where he leaves it, at
//! about thirty places (a tank abandoned, a gun's crew knocked out or stunned, a vehicle on fire,
//! a stationary gun out of shells). A patch rule follows each of those calls with
//! `__qm_bail_out` (crews_runtime.lua), which marks the soldier just made: `qmCrew`, an Allied
//! tank's crew `qmUnit = "tank_crew"` (the game makes them First Div riflemen), and a moment of
//! his `bailout` frame. Added when a loaded mod lists `crews`, or an active faction dresses
//! `tank_crew` or draws a `bailout` frame.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{CREWS_FEATURE, CREW_UNITS, EXTRA_FRAMES};

/// (id, target, pattern, payload, times): every place a crewman is made leaving his vehicle.
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    // A German made beside the vehicle he leaves: a gun's crew knocked out, stunned or burnt
    // out, a stationary gun out of shells or with the enemy close, a car's driver.
    (
        "qm_crews_axis",
        "includes/urb_engine.lua",
        r#"(spawnAxisTroops\((\w+)\.x \+ 30 - randNbr\(60\), \w+\.y \+ 30 - randNbr\(60\), ""\))"#,
        r#"${1} __qm_bail_out(${2})"#,
        19,
    ),
    // An Allied gun's or light vehicle's crew: made, then given the crew's class (the vehicle
    // is veh at each of them).
    (
        "qm_crews_allied",
        "includes/urb_engine.lua",
        r#"(createAlliedSoldier\(player\.deployedTroops\[#player\.deployedTroops\]\)\s*player\.deployedTroops\[#player\.deployedTroops\]\.spec = "crew")"#,
        r#"${1} __qm_bail_out(veh)"#,
        8,
    ),
    // A tank abandoned (abandonDecision): the Allied crew as First Div riflemen, the German
    // crew as crew.
    (
        "qm_crews_abandon",
        "includes/vehicleEngine.lua",
        r#"((?:createGrunt|createAxisCrew)\(target\.x\+ 30 - randNbr\(60\), target\.y \+ 30 - randNbr\(60\)\))"#,
        r#"${1} __qm_bail_out(target)"#,
        6,
    ),
];

/// Whether a loaded mod lists `crews`, or an active faction dresses a crew unit or draws a
/// `bailout` frame.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(CREWS_FEATURE))
        || active.iter().any(|lf| {
            let f = &lf.faction;
            CREW_UNITS.iter().any(|u| f.frames.contains_key(*u))
                || f.unit_art
                    .iter()
                    .any(|ua| ua.tags.iter().any(|t| CREW_UNITS.contains(&t.as_str())))
                || f.class_look_units
                    .values()
                    .flatten()
                    .any(|t| CREW_UNITS.contains(&t.as_str()))
                || f.frames
                    .values()
                    .chain(f.class_looks.values())
                    .any(|fr| EXTRA_FRAMES.iter().any(|x| fr.contains_key(*x)))
                || f.unit_art.iter().any(|ua| {
                    ua.variants
                        .iter()
                        .any(|v| EXTRA_FRAMES.iter().any(|x| v.frames.contains_key(*x)))
                })
        })
}

/// The crew hooks, when crews are wanted.
pub fn build_crew_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Crews: a crewman leaving his vehicle is marked",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
