//! Placed objects: the game draws a map object as the global its name holds
//! (`_G[player.placeables[n].name]`, the same for `rocks`, and `_G[deco.name]` for `deco`, in
//! `drawFiles.lua`), and
//! keeps those tables in the save. QM.Map (`map_runtime.lua`) keeps a game image's name on every
//! object it puts down and holds a new image on it as `qmArt`; the hooks ask `__qm_map_img` for
//! what to draw, which is the object's own image while its mod is loaded and the game's
//! otherwise. A building's floor and roof and a tree go through `__qm_map_part` and
//! `__qm_map_tree`, so `[sprites]` variants can stand in for them too. Objects on a roof (a map
//! type's rooftops) are drawn by `__qm_map_roofs` after the roofs, as clear as their roof.
//! Added when a loaded mod
//! lists `placed_objects`, `map_variants` or `map_types`, or an active faction has a condition or ability
//! with `place`, an objective with an object as its target, or `[sprites]` variants.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{
    MAP_GROUPS_FEATURE, MAP_TYPES_FEATURE, MAP_VARIANTS_FEATURE, PLACED_OBJECTS_FEATURE,
};

/// (id, target, pattern, payload, times) for each hook. A building's floor and roof and a
/// tree are drawn as `<name>_floor`, `<name>_roof` and `tree<type>`; the fortified floor stays
/// the game's.
pub const SITES: [(&str, &str, &str, &str, usize); 6] = [
    (
        "qm_map_draw",
        "includes/drawFiles.lua",
        r#"_G\[player\.(placeables|deco|rocks|bgPatch)\[n\]\.name\]"#,
        r#"__qm_map_img(player.${1}[n])"#,
        15,
    ),
    (
        "qm_map_deco",
        "includes/drawFiles.lua",
        r#"or _G\[deco\.name\]"#,
        r#"or __qm_map_img(deco)"#,
        1,
    ),
    (
        "qm_map_floor",
        "includes/drawFiles.lua",
        r#"_G\[player\.buildings\[n\]\.name\.\."_floor"\]"#,
        r#"__qm_map_part(player.buildings[n], "_floor")"#,
        5,
    ),
    (
        "qm_map_roof",
        "includes/drawFiles.lua",
        r#"_G\[player\.buildings\[n\]\.name\.\."_roof"\]"#,
        r#"__qm_map_part(player.buildings[n], "_roof")"#,
        6,
    ),
    (
        "qm_map_tree",
        "includes/drawFiles.lua",
        r#"_G\["tree"\.\.player\.forest\[n\]\.type\]"#,
        r#"__qm_map_tree(player.forest[n])"#,
        6,
    ),
    (
        "qm_map_roofs",
        "includes/drawFiles.lua",
        r#"(?m)^(\s*)--draw the turrets for the bunkers"#,
        "${1}if __qm_map_roofs then __qm_map_roofs() end\n${1}--draw the turrets for the bunkers",
        1,
    ),
];

/// Sight on a grid: the game's line-of-sight checks (`los`, `los2`, `los3` in
/// `urb_engine.lua`) walk every tree and every rock at each 10-pixel step. These hooks hand each
/// step to `__qm_los_trees` and `__qm_los_rocks` (`mapgroups_runtime.lua`), which look only at
/// the grid cells round it, with the game's own test, so the answers are the game's; and note
/// who looks at whom (`__qm_los_begin`) for a map type's ridges. Added when a mod uses map
/// groups, which can lay thousands of trees.
pub const SIGHT_SITES: [(&str, &str, &str, &str, usize); 5] = [
    (
        "qm_sight_trees",
        "includes/urb_engine.lua",
        r"for ii=1, #player\.forest, 1 do \s*\n\s*if\(player\.forest\[ii\]\.type == 8\) then \s*\n\s*treeTrunk = player\.forest\[ii\]\.radius/4\s*\n\s*else\s*\n\s*treeTrunk = player\.forest\[ii\]\.radius\s*\n\s*end\s*\n\s*--\s*\n\s*if\(distanceCheck\(losx, losy, player\.forest\[ii\]\.x, player\.forest\[ii\]\.y\)< treeTrunk\) then\s*\n\s*return false \s*\n\s*end\s*\n\s*end",
        "if __qm_los_trees(losx, losy) then return false end",
        3,
    ),
    (
        "qm_sight_rocks",
        "includes/urb_engine.lua",
        r"for ii=1, #player\.rocks, 1 do \s*\n\s*if\(distanceCheck\(losx, losy, player\.rocks\[ii\]\.x, player\.rocks\[ii\]\.y\)< \(50\*player\.rocks\[ii\]\.size\)/10\) then\s*\n\s*return false \s*\n\s*end\s*\n\s*end",
        "if __qm_los_rocks(losx, losy) then return false end",
        3,
    ),
    (
        "qm_sight_from_los",
        "includes/urb_engine.lua",
        r"(?m)^function los\(x1, x2, y1, y2\)[ \t]*\r?$",
        "function los(x1, x2, y1, y2) __qm_los_begin(x1, y1, x2, y2)",
        1,
    ),
    (
        "qm_sight_from_los2",
        "includes/urb_engine.lua",
        r"(?m)^function los2\(shooter, target\)[ \t]*\r?$",
        "function los2(shooter, target) __qm_los_begin(shooter.x, shooter.y, target.x, target.y)",
        1,
    ),
    (
        "qm_sight_from_los3",
        "includes/urb_engine.lua",
        r"(?m)^function los3\(shooter, target\)[ \t]*\r?$",
        "function los3(shooter, target) __qm_los_begin(shooter.x, shooter.y, target.x, target.y)",
        1,
    ),
];

/// A group's `hill`: the game waits between two steps only within 700 pixels of the screen's
/// middle. Beyond it a soldier on a slope rolled for a fall at every frame and never got up one.
pub const HILL_SITE: (&str, &str, &str, &str, usize) = (
    "qm_map_hill_steps",
    "includes/ai.lua",
    r"(local audible = math\.abs\(walker\.x - \(pointOfContention \+ player\.screenx\)\) < 700)",
    "${1} if not audible and onIncline(walker) then walker.stepTimer = (randNbr(30)+15)/50 end",
    1,
);

/// Whether a loaded mod asks for placed objects or map variants, or an active faction has
/// some.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| {
        m.features.contains(PLACED_OBJECTS_FEATURE)
            || m.features.contains(MAP_VARIANTS_FEATURE)
            || m.features.contains(MAP_TYPES_FEATURE)
    }) || active.iter().any(|lf| {
        lf.faction.conditions.values().any(|c| !c.place.is_empty())
            || lf.faction.abilities.values().any(|a| !a.place.is_empty())
            || !lf.faction.sprite_variants.is_empty()
            || lf.faction.conditions.values().any(|c| {
                matches!(
                    c.objective.as_ref().and_then(|o| o.target.as_ref()),
                    Some(qm_schema::faction::ObjectiveTarget::Object(_))
                )
            })
    })
}

/// The map hooks, when placed objects are wanted; the sight hooks with map groups.
pub fn build_map_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    let mut out: Vec<Patch> = SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Map: a map object is drawn with its own image",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect();
    if mods.iter().any(|m| m.features.contains(MAP_GROUPS_FEATURE)) {
        out.extend(
            SIGHT_SITES
                .iter()
                .map(|(id, target, pattern, payload, times)| {
                    regex_patch_times(
                id,
                "QuarterMaster Map: sight checks look at the trees and rocks near each step",
                target,
                pattern,
                payload,
                *times,
            )
                }),
        );
        let (id, target, pattern, payload, times) = HILL_SITE;
        out.push(regex_patch_times(
            id,
            "QuarterMaster Map: a soldier on a slope away from the screen falls no more often than on it",
            target,
            pattern,
            payload,
            times,
        ));
    }
    out
}
