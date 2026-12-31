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
pub fn sites() -> [(&'static str, &'static str, &'static str, usize); 8] {
    [
        (
            "qm_obstacles_search",
            r"local function obstacle\(x, y, tx, ty, first, last, clearance\)(\r?\n(?s:.*?)\r?\n)(  return nearest, best)",
            "local function obstacle(x, y, tx, ty, first, last, clearance, __qm_wire)${1}  if not __qm_wire and __qm_obstacles_on then nearest, best = __qm_obstacles_near(x, y, tx, ty, nearest, best, crosses, contains, clearance) end\n${2}",
            1,
        ),
        (
            "qm_obstacles_wire",
            r"obstacle\(x,y,(aheadX,aheadY|bx,by|leg\.x,leg\.y),fires\+1,count\)",
            "obstacle(x,y,${1},fires+1,count,nil,true)",
            3,
        ),
        // The game takes a block that is no wire for a fire, which is round.
        (
            "qm_obstacles_beside",
            r"if not block\.wire and (\(tx-block\.x\)\^2)",
            "if not block.wire and block.radius and ${1}",
            1,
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Each hook matches the game's steering the times it should, and the result reads right.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        let file = base.join(TARGET);
        if !file.is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [OBSTACLES_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_obstacle_patches(&[meta]);
        assert_eq!(patches.len(), sites().len());
        let mut text = String::from_utf8_lossy(&std::fs::read(&file).unwrap()).into_owned();
        for (p, (id, _, _, times)) in patches.iter().zip(sites()) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(TARGET, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, times, "{id}: {:?}", entry.warnings);
            text = rope.to_string();
        }
        let search = text
            .find("local function obstacle(x, y, tx, ty, first, last, clearance, __qm_wire)")
            .unwrap();
        let near = text
            .find("__qm_obstacles_near(x, y, tx, ty, nearest, best, crosses, contains, clearance)")
            .unwrap();
        let ret = text.find("  return nearest, best").unwrap();
        assert!(
            search < near && near < ret,
            "ours is asked inside obstacle, before it returns"
        );
        assert_eq!(text.matches(",fires+1,count,nil,true)").count(), 3);
        assert!(text.contains("__qm_obstacles_refresh(p)"));
        assert!(text.contains("if (count == 0 and not __qm_obstacles_on) or s.pinned"));
        assert!(build_obstacle_patches(&[ModMeta::default()]).is_empty());
    }
}
