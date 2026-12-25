//! Objectives: the battle's XP is the game's `player.ui_xpTotal`, added to the player's
//! experience near the end of `postMissionAdmin`, after the game's own objective conditions
//! have multiplied it. One hook asks `__qm_objective_xp` (`objectives_runtime.lua`) for the
//! total just before it is added, so each met objective's reward and each failed one's fail
//! multiply it too. Added when a loaded mod lists `objectives`, or an active faction's
//! condition has an `objective`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::OBJECTIVES_FEATURE;

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 1] = [(
    "qm_objective_xp",
    "includes/urb_engine.lua",
    r"(\n[ \t]*)(player\.experience = player\.experience \+ player\.ui_xpTotal\s*\n[ \t]*-- check if player is promotoed)",
    "${1}if __qm_objective_xp then player.ui_xpTotal = __qm_objective_xp(player.ui_xpTotal) end${1}${2}",
    1,
)];

/// Whether a loaded mod asks for objectives, or an active faction's condition has one.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(OBJECTIVES_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .conditions
                .values()
                .any(|c| c.objective.is_some())
        })
}

/// The XP hook, when objectives are wanted.
pub fn build_objective_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Objectives: a battle's XP is multiplied by its objectives",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
