//! `QM.Obstacles` in the game's own steering. The game steers a soldier round fire and wire on
//! the way to his order (`includes/infantryHazards.lua`): `Hazards.refresh` lists the fires and
//! the wire once per infantry update, and `Hazards.steer` looks ahead along the leg for the
//! nearest one crossing it (`obstacle`), then takes a lane round it (`bypass`). The hooks make
//! that search also ask QuarterMaster's list (obstacles_runtime.lua), except the two searches
//! for wire alone; let the steering run when there is no fire or wire but the list has entries;
//! read the lookahead, the extra lane steps and whether the player's own soldiers are steered
//! from `QM.Obstacles.configure`. Added when a loaded mod lists `obstacles`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::OBSTACLES_FEATURE;

const TARGET: &str = "includes/infantryHazards.lua";

/// (id, pattern, payload, times) for each hook.
pub fn sites() -> [(&'static str, &'static str, &'static str, usize); 7] {
    [
        (
            "qm_obstacles_search",
            r"local function obstacle\(x, y, tx, ty, first, last\)(\r?\n(?s:.*?)\r?\n)(  return nearest, best)",
            "local function obstacle(x, y, tx, ty, first, last, __qm_wire)${1}  if not __qm_wire and __qm_obstacles_on then nearest, best = __qm_obstacles_near(x, y, tx, ty, nearest, best, crosses, contains) end\n${2}",
            1,
        ),
        (
            "qm_obstacles_wire",
            r"obstacle\(x,y,(aheadX,aheadY|bx,by),fires\+1,count\)",
            "obstacle(x,y,${1},fires+1,count,true)",
            2,
        ),
        (
            "qm_obstacles_refresh",
            r"(for i=count\+1,previous do blocks\[i\]\.wire = nil end)",
            "${1}\n  __qm_obstacles_refresh(p)",
            1,
        ),
        (
            "qm_obstacles_steer",
            r"if p\.gameType == 0 and s\.playerControlled == 1 then return end(\r?\n[ \t]*)if count == 0 or ",
            "__qm_obstacles_for = s${1}if p.gameType == 0 and s.playerControlled == 1 and not __qm_obstacles_player then return end${1}if (count == 0 and not __qm_obstacles_on) or ",
            1,
        ),
        (
            "qm_obstacles_lookahead",
            r"local scale = min\(1,sight/length\)",
            "local scale = min(1,(__qm_lookahead and __qm_lookahead(length) or sight)/length)",
            1,
        ),
        (
            "qm_obstacles_chain",
            r"for _=1,last\+1 do",
            "for _=1,last+1+__qm_obstacles_chain do",
            1,
        ),
        (
            "qm_obstacles_angle",
            r"if last > 0 and obstacle\(x,y,x-24",
            "if (last > 0 or __qm_obstacles_on) and obstacle(x,y,x-24",
            1,
        ),
    ]
}

/// Whether a loaded mod lists `obstacles`.
pub fn wanted(mods: &[ModMeta]) -> bool {
    mods.iter().any(|m| m.features.contains(OBSTACLES_FEATURE))
}

/// The steering hooks, when obstacles are wanted.
pub fn build_obstacle_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !wanted(mods) {
        return Vec::new();
    }
    sites()
        .into_iter()
        .map(|(id, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Obstacles: the game's steering goes round QM.Obstacles",
                TARGET,
                pattern,
                payload,
                times,
            )
        })
        .collect()
}
