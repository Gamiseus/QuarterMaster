//! Buff numbers: QuarterMaster's own (`plates`, `morale_resist`, `bleed_resist`,
//! `wall_pass_bonus`, `block_front`, `morale_damage`, `ammo_bonus`, `max_ammo_bonus`), which
//! `buffs_runtime.lua` acts on. Most need no text patch (`QM.Buffs` wraps `moraleHit`,
//! `ribNoBleed`, `applyLoot`, `savedByCover` and the functions that fire); `plates` and
//! `block_front` need one hook in `soldierHit`, and `wall_pass_bonus` the ordnance wall hook.
//! Added when a loaded mod lists `buff_numbers` in `qm_features`, or an active faction's buff
//! uses the number. `move_bonus` and `burst_bonus`: two hooks in ai.lua so they act in every mode
//! and below 0, added when a loaded mod lists `buffs` or `buff_numbers`, or a faction is active.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::BUFF_NUMBERS_FEATURE;

/// The feature name of buffs; with it (or `buff_numbers`), `move_bonus` and `burst_bonus` act in
/// every mode and below 0.
pub const BUFFS_FEATURE: &str = "buffs";

/// (id, target, pattern, payload, times): a bullet's damage, once worked out and before it is
/// dealt, is stopped by a plate when `__qm_plate_stop` (buffs_runtime.lua) says so. `qmStopped`
/// tells the rest of `soldierHit` (`STOPPED_SITES`).
pub const PLATE_SITE: (&str, &str, &str, &str, usize) = (
    "qm_buffs_plates",
    "includes/urb_engine.lua",
    r"(\n[ \t]*)player\.deployedTroops\[idz\]\.damageDealt = player\.deployedTroops\[idz\]\.damageDealt \+ damage",
    "${1}local qmStopped = __qm_plate_stop(player.deployedTroops[tgt], player.deployedTroops[idz]) if qmStopped then damage = 0 end${1}player.deployedTroops[idz].damageDealt = player.deployedTroops[idz].damageDealt + damage",
    1,
);

/// What else the game does to a man it hit, whatever the damage: an incendiary bullet can set him
/// alight, a frangible one makes him bleed, an anti-tank rifle kills. Not with a stopped bullet.
pub const STOPPED_SITES: [(&str, &str, &str, &str, usize); 3] = [
    (
        "qm_buffs_stopped_fire",
        "includes/urb_engine.lua",
        r"if\((randNbr\(100\) < player\.deployedTroops\[idz\]\.incineration or \(player\.gameType == 1 and [^\n]*)\) then",
        "if(not qmStopped and (${1})) then",
        1,
    ),
    (
        "qm_buffs_stopped_bleed",
        "includes/urb_engine.lua",
        r"if\(player\.deployedTroops\[idz\]\.ammoType == 7\) then(\s+local clone_sfx33\s+clone_sfx33 = frangibleImpact:clone\(\))",
        "if(not qmStopped and player.deployedTroops[idz].ammoType == 7) then${1}",
        1,
    ),
    (
        "qm_buffs_stopped_at_rifle",
        "includes/urb_engine.lua",
        r#"if\((\(randNbr\(100\) <= \(player\.diff \+ 1\) \* 10 and player\.deployedTroops\[tgt\]\.faction == "allied"\) or player\.deployedTroops\[tgt\]\.faction == "axis")\) then(\s+local gibs)"#,
        "if(not qmStopped and (${1})) then${2}",
        1,
    ),
];

/// Whether a loaded mod asks for the numbers, or an active faction's buffs use `stat`.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction], stat: &str) -> bool {
    mods.iter()
        .any(|m| m.features.contains(BUFF_NUMBERS_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .buffs
                .values()
                .any(|b| b.stats.contains_key(stat))
        })
}

/// The move and burst hooks for a mod that lists `buffs` or `buff_numbers`, or an active faction;
/// the plate hook when plates or a block from the front are wanted.
pub fn build_buff_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let mut sites = Vec::new();
    if !active.is_empty()
        || mods.iter().any(|m| {
            m.features.contains(BUFFS_FEATURE) || m.features.contains(BUFF_NUMBERS_FEATURE)
        })
    {
        sites.push((
            MOVE_SITE,
            "QuarterMaster Buffs: move_bonus in every mode, and below 0",
        ));
        sites.push((BURST_SITE, "QuarterMaster Buffs: burst_bonus below 0"));
    }
    if wanted(mods, active, "plates") || wanted(mods, active, "block_front") {
        sites.push((
            PLATE_SITE,
            "QuarterMaster Buffs: a plate stops a bullet before its damage",
        ));
        sites.extend(STOPPED_SITES.map(|s| {
            (
                s,
                "QuarterMaster Buffs: a stopped bullet neither burns, bleeds nor kills",
            )
        }));
    }
    sites
        .into_iter()
        .map(|((id, target, pattern, payload, times), name)| {
            regex_patch_times(id, name, target, pattern, payload, times)
        })
        .collect()
}

/// (id, target, pattern, payload, times): a soldier's walk speed takes his buffs' moveBonus in
/// every mode and below 0 too (the game reads it in Trench mode only, and only above 0, where
/// its one source is a Trench card). -100 or less stops him.
pub const MOVE_SITE: (&str, &str, &str, &str, usize) = (
    "qm_buffs_move",
    "includes/ai.lua",
    r"if\(player\.mnb2SubGame == 8\) then([ \t]*\r?\n[ \t]*--moveBonus[ \t]*\r?\n[ \t]*)if\(player\.deployedTroops\[i\]\.moveBonus > 0\) then([ \t]*\r?\n[ \t]*)currentSpeed = currentSpeed \* \(1 \+ \(player\.deployedTroops\[i\]\.moveBonus/100\)\)",
    "do${1}if((tonumber(player.deployedTroops[i].moveBonus) or 0) ~= 0) then${2}currentSpeed = currentSpeed * math.max(0, 1 + (player.deployedTroops[i].moveBonus/100))",
    1,
);

/// (id, target, pattern, payload, times): a burst takes his buffs' burstBonus below 0 too
/// (fewer rounds, never none); the game reads it only above 0.
pub const BURST_SITE: (&str, &str, &str, &str, usize) = (
    "qm_buffs_burst",
    "includes/ai.lua",
    r"if\(dude\.burstBonus > 0\) then([ \t]*\r?\n(?:[ \t]*--[^\n]*\n)?[ \t]*)dude\.currentROF = math\.ceil\(\(dude\.currentROF \* \(1 \+ \(dude\.burstBonus/100\)\)\) \)",
    "if(dude.burstBonus ~= 0) then${1}dude.currentROF = math.max(1, math.ceil((dude.currentROF * (1 + (dude.burstBonus/100))) ))",
    1,
);
