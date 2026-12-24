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
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use qm_schema::faction::vanilla::{game_object, GAME_OBJECTS, OWN_COVER};
    use std::path::Path;

    fn base() -> Option<std::path::PathBuf> {
        let base = qm_schema::dev_decompile!();
        if base.join("main.lua").is_file() {
            Some(base)
        } else {
            eprintln!("skipping: decompiled game sources not found");
            None
        }
    }

    /// The sight hooks match the game's three sight checks' tree and rock walks and their
    /// starts, with map groups only, and leave no walk over the trees or rocks in them.
    #[test]
    fn sight_hooks_fit_the_games_code() {
        let Some(base) = base() else { return };
        let plain = ModMeta {
            id: "example_mod".into(),
            features: [MAP_TYPES_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        assert_eq!(build_map_patches(&[plain], &[]).len(), SITES.len());
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [
                MAP_TYPES_FEATURE.to_string(),
                MAP_GROUPS_FEATURE.to_string(),
            ]
            .into_iter()
            .collect(),
            ..ModMeta::default()
        };
        let patches = build_map_patches(&[meta], &[]);
        assert_eq!(patches.len(), SITES.len() + SIGHT_SITES.len());
        let target = SIGHT_SITES[0].1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        for (i, patch) in patches[SITES.len()..].iter().enumerate() {
            let Patch::Regex(p) = patch else {
                panic!("a regex patch")
            };
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(
                entry.matched_count, SIGHT_SITES[i].4,
                "{}: {:?}",
                SIGHT_SITES[i].0, entry.warnings
            );
        }
        let out = rope.to_string();
        for f in ["los(", "los2(", "los3("] {
            let s = out.find(&format!("\nfunction {f}")).expect(f);
            let e = out[s + 1..]
                .find("\nfunction ")
                .map_or(out.len(), |e| s + 1 + e);
            let body = &out[s..e];
            assert!(body.contains("__qm_los_begin("), "{f}");
            assert!(!body.contains("#player.forest"), "{f}: a tree walk left");
            assert!(!body.contains("#player.rocks"), "{f}: a rock walk left");
        }
    }

    /// The hook matches every map object the game draws by name, and none is drawn by its
    /// name alone after it.
    #[test]
    fn hooks_fit_the_games_code() {
        let Some(base) = base() else { return };
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [PLACED_OBJECTS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_map_patches(&[meta], &[]);
        assert_eq!(patches.len(), SITES.len());
        let target = SITES[0].1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        for (i, patch) in patches.iter().enumerate() {
            let Patch::Regex(p) = patch else {
                panic!("a regex patch")
            };
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(
                entry.matched_count, SITES[i].4,
                "{}: {:?}",
                SITES[i].0, entry.warnings
            );
        }
        let out = rope.to_string();
        for list in ["placeables", "deco", "rocks"] {
            assert!(
                !out.contains(&format!("_G[player.{list}[n].name]")),
                "{list}"
            );
        }
        assert!(out.contains("or __qm_map_img(deco)"));
        assert!(!out.contains("_G[deco.name]"));
        for left in [
            r#"_G[player.buildings[n].name.."_floor"]"#,
            r#"_G[player.buildings[n].name.."_roof"]"#,
            r#"_G["tree"..player.forest[n].type]"#,
        ] {
            assert!(!out.contains(left), "{left}");
        }
        assert!(out.contains(
            "love.graphics.draw( __qm_map_img(player.placeables[n]), player.placeables[n].x+5"
        ));
        assert!(out.contains(
            r#"love.graphics.draw( __qm_map_part(player.buildings[n], "_floor"), player.buildings[n].x"#
        ));
        assert!(out.contains(
            r#"love.graphics.draw( _G["fortified_"..player.buildings[n].name.."_floor"]"#
        ));
        assert!(
            out.contains("love.graphics.draw( __qm_map_tree(player.forest[n]), player.forest[n].x")
        );
        assert!(build_map_patches(&[ModMeta::default()], &[]).is_empty());
        let variants = ModMeta {
            id: "example_mod".into(),
            features: [MAP_VARIANTS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        assert_eq!(build_map_patches(&[variants], &[]).len(), SITES.len());
    }

    /// Whether the game has an image of this name: loaded in main.lua by name, or a sprite the
    /// game loads in one of its numbered loops.
    fn game_image(base: &Path, main: &str, name: &str) -> bool {
        let named = regex::Regex::new(&format!(
            r"(?m)^\s*{}\s*=\s*love\.graphics\.newImage",
            regex::escape(name)
        ))
        .unwrap();
        named.is_match(main) || base.join("sprites").join(format!("{name}.png")).is_file()
    }

    /// The catalogue fits the game: each builder is one of its functions, each image one it
    /// loads, each destroyed image one its destruction leaves, and QM.Map's table names the same
    /// objects in the same lists.
    #[test]
    fn the_catalogue_fits_the_games_code() {
        let Some(base) = base() else { return };
        let main = std::fs::read_to_string(base.join("main.lua")).unwrap();
        let mut code = String::new();
        for f in ["mapBuild.lua", "urb_engine.lua", "particlesSystem.lua"] {
            code.push_str(&String::from_utf8_lossy(
                &std::fs::read(base.join("includes").join(f)).unwrap(),
            ));
        }
        for o in GAME_OBJECTS {
            if let Some(b) = o.build {
                assert!(code.contains(&format!("function {b}(")), "{}: {b}", o.name);
            }
            for img in o.images {
                if o.list == "buildings" {
                    assert!(
                        game_image(&base, &main, &format!("{img}_floor"))
                            || main.contains(&format!("{img}_floor")),
                        "{}: {img}_floor",
                        o.name
                    );
                } else {
                    assert!(game_image(&base, &main, img), "{}: {img}", o.name);
                }
            }
            if let Some(d) = o.destroyed {
                assert!(game_image(&base, &main, d), "{}: {d}", o.name);
            }
        }
        let lua = include_str!("map_runtime.lua");
        let entry = regex::Regex::new(r#"(?m)^\s+(\w+) = \{ list = "(\w+)"(.*)$"#).unwrap();
        let build = regex::Regex::new(r#"build = "(\w+)""#).unwrap();
        let destroyed = regex::Regex::new(r#"destroyed = "(\w+)""#).unwrap();
        let quoted = regex::Regex::new(r#""(\w+)""#).unwrap();
        let mut seen = 0;
        for c in entry.captures_iter(lua) {
            let g =
                game_object(&c[1]).unwrap_or_else(|| panic!("{} is not in GAME_OBJECTS", &c[1]));
            assert_eq!(g.list, &c[2], "{}", g.name);
            let rest = &c[3];
            assert_eq!(
                build.captures(rest).map(|b| b[1].to_string()).as_deref(),
                g.build,
                "{}",
                g.name
            );
            assert_eq!(
                destroyed
                    .captures(rest)
                    .map(|b| b[1].to_string())
                    .as_deref(),
                g.destroyed,
                "{}",
                g.name
            );
            let images = rest.split(", size").next().unwrap_or(rest);
            let images = images.split(", build").next().unwrap_or(images);
            let images = images.split(", maker").next().unwrap_or(images);
            let named: Vec<String> = quoted
                .captures_iter(images)
                .map(|q| q[1].to_string())
                .collect();
            assert_eq!(named, g.images, "{}", g.name);
            assert_eq!(
                rest.contains("move = true") && g.cover,
                OWN_COVER.contains(&g.name),
                "{}",
                g.name
            );
            seen += 1;
        }
        assert_eq!(seen, GAME_OBJECTS.len());
    }

    /// The game's `destruction` destroys every standing object in the catalogue, and the
    /// catalogue's destroyed image is the one it leaves (none where it leaves only debris).
    #[test]
    fn destroyed_images_are_the_games() {
        let Some(base) = base() else { return };
        let code = String::from_utf8_lossy(
            &std::fs::read(base.join("includes").join("particlesSystem.lua")).unwrap(),
        )
        .into_owned();
        let start = code.find("function destruction(").unwrap();
        let end = code[start..]
            .find("\nfunction destroyClosestWire(")
            .map(|e| start + e)
            .unwrap();
        let branch = regex::Regex::new(r#"^\s*(?:if|elseif)\s*\(.*\.name\s*==\s*""#).unwrap();
        let named = regex::Regex::new(r#"\.name\s*==\s*"(\w+)""#).unwrap();
        let deco = regex::Regex::new(r#"deco\[#player\.deco\]\.name\s*=\s*(.+?)\s*$"#).unwrap();
        // Each name the game's branches test -> the first deco name the branch sets.
        let mut left: std::collections::BTreeMap<String, Option<String>> = Default::default();
        let mut current: Vec<String> = Vec::new();
        for line in code[start..end].lines() {
            if branch.is_match(line) {
                current = named
                    .captures_iter(line)
                    .map(|c| c[1].to_string())
                    .collect();
                for n in &current {
                    left.entry(n.clone()).or_insert(None);
                }
                continue;
            }
            if let Some(d) = deco.captures(line) {
                for n in &current {
                    let slot = left.get_mut(n).unwrap();
                    if slot.is_none() {
                        let v = d[1].trim();
                        *slot = Some(if let Some(q) = v.strip_prefix('"') {
                            q.trim_end_matches('"').to_string()
                        } else if let Some(tail) = v.strip_prefix("place.name..\"") {
                            format!("{n}{}", tail.trim_end_matches('"'))
                        } else {
                            v.to_string()
                        });
                    }
                }
            }
        }
        for o in GAME_OBJECTS.iter().filter(|o| o.list == "placeables") {
            let mut wrecks = Vec::new();
            for img in o.images {
                let w = left
                    .get(*img)
                    .unwrap_or_else(|| panic!("{}: the game never destroys {img}", o.name));
                wrecks.push(w.clone());
            }
            match o.destroyed {
                Some(d) => assert!(
                    wrecks.iter().any(|w| w.as_deref() == Some(d)),
                    "{}: {d} is not what the game leaves ({wrecks:?})",
                    o.name
                ),
                None => assert!(
                    wrecks.iter().all(|w| w.is_none()),
                    "{}: the game leaves {wrecks:?}",
                    o.name
                ),
            }
        }
    }
}
