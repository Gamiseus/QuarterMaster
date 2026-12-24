//! Ordnance (grenades, rifle grenades, mortars, artillery, air strikes, drops) and class
//! skills: the hooks that let `QM.Ordnance`, `QM.Explosions` (`ordnance_runtime.lua`) and
//! `QM.Skills` (`skills_runtime.lua`) work inside the game's code. They are added only when a
//! loaded mod lists `ordnance` or `skills` in `qm_features` (or an active faction has ordnance
//! or skills), so a game without such a mod is patched as before.

use crate::patch::menu::pattern_patch;
use crate::patch::plan::ModMeta;
use crate::patch::{InsertPosition, Patch};

/// The feature names a mod lists to get the hooks.
pub const FEATURES: [&str; 2] = ["ordnance", "skills"];

/// Where the hooks go: (id, name, target, the game's lines, payload, after them or before,
/// how many times the game's lines appear in their file).
pub const HOOKS: [(&str, &str, &str, &str, &str, bool, usize); 11] = [
    (
        // An impact explosion (an arrow, a ball, a round shot) hurts where it lands and nothing
        // else: none of the game's blast, smoke, sparks or crater.
        "qm_explosions_impact",
        "QuarterMaster Explosions: an impact explosion",
        "includes/urb_engine.lua",
        "function createExplosion(tag, x, y, dad, ribbonSource, memorialSource, smokeOnly)",
        "  if __qm_impact and __qm_impact(tag, x, y, dad) then return end",
        true,
        1,
    ),
    (
        "qm_ordnance_click",
        "QuarterMaster Ordnance: the click after a skill is armed",
        "main.lua",
        "if(mousePrompt == 1) then",
        "if QM and QM.Ordnance and QM.Ordnance.click then QM.Ordnance.click(x, y) end",
        false,
        1,
    ),
    (
        "qm_ordnance_throw",
        "QuarterMaster Ordnance: a soldier's throw",
        "includes/ai.lua",
        "if(player.deployedTroops[i].grenadeType == 1) then",
        "if QM and QM.Ordnance and QM.Ordnance.throwFor then QM.Ordnance.throwFor(i) end",
        false,
        1,
    ),
    (
        "qm_ordnance_blast",
        "QuarterMaster Ordnance: the blast",
        "includes/particlesSystem.lua",
        r#"if(ticle.sprite == "frag" or ticle.sprite == "fragVc") then"#,
        r#"if QM and QM.Ordnance and QM.Ordnance.blast and QM.Ordnance.blast(ticle, foox, fooy) then ticle.sprite = "" end"#,
        false,
        1,
    ),
    (
        "qm_explosions_make",
        "QuarterMaster Explosions: registered explosions",
        "includes/urb_engine.lua",
        r#"elseif(tag == "flakExplosion") then"#,
        "elseif(QM and QM.Explosions and QM.Explosions.defs[tag]) then\n  clone_sfx = QM.Explosions.make(tag, x, y, dad)",
        false,
        1,
    ),
    (
        "qm_skills_button",
        "QuarterMaster Skills: the skill buttons",
        "includes/urb_engine.lua",
        "buttons[#buttons+1] = Button.new(player.screenx+(peeps*60), 610+player.screeny, 45, 45,\"skill_1\",\"active\", true, tellTime(player.deployedTroops[convertedId(specID)].skill1Timer))\nend\nend",
        "if QM and QM.Skills and QM.Skills.addButton then QM.Skills.addButton(peeps) end",
        true,
        1,
    ),
    (
        // A rifle grenade lands (where it was aimed, or on a wall): the game's two branches. The
        // game's updateParticle returns true for one that is over.
        "qm_ordnance_rifle_blast",
        "QuarterMaster Ordnance: a rifle grenade's impact",
        "includes/particlesSystem.lua",
        r#"elseif(ticle.typez == "rifleGrenade") then"#,
        "elseif(ticle.typez == \"rifleGrenade\" and ticle.qmOrdnance and QM and QM.Ordnance and QM.Ordnance.blast and QM.Ordnance.blast(ticle, ticle.x, ticle.y)) then\n  return true",
        false,
        2,
    ),
    (
        // A thrown grenade reaches where it was thrown: an impact grenade goes off there
        // instead of bouncing (bounce = 1 skips the game's bounce, lifeSpan < 0 its blast).
        "qm_ordnance_impact",
        "QuarterMaster Ordnance: an impact grenade lands",
        "includes/particlesSystem.lua",
        "if(distanceCheck(ticle.x, ticle.y, ticle.targetx, ticle.targety) < 10 and ticle.bounce == 0) then",
        "if ticle.qmImpact and ticle.bounce == 0 and distanceCheck(ticle.x, ticle.y, ticle.targetx, ticle.targety) < 10 then\n  ticle.bounce, ticle.velocity, ticle.spin, ticle.lifeSpan = 1, 0, 0, -1\nend",
        false,
        1,
    ),
    (
        // A thrown grenade hits a bunker, house or pillbox wall: an impact grenade goes off
        // there instead of bouncing back (the game has just turned it round and halved its speed).
        "qm_ordnance_impact_wall",
        "QuarterMaster Ordnance: an impact grenade hits a wall",
        "includes/particlesSystem.lua",
        "ticle.velocity = ticle.velocity/2",
        "if ticle.qmImpact then\n  ticle.bounce, ticle.velocity, ticle.spin, ticle.lifeSpan = 1, 0, 0, -1\nend",
        true,
        1,
    ),
    (
        // The game's mortar queued a round's createExplosion: a mod's mortar changes it.
        "qm_ordnance_mortar_round",
        "QuarterMaster Ordnance: a mortar round",
        "includes/ai.lua",
        "player.delayedAction[#player.delayedAction].arg3 = player.deployedTroops[i].fragy + (randNbr(300) - 150)",
        "if QM and QM.Ordnance and QM.Ordnance.mortarRound then QM.Ordnance.mortarRound(player.deployedTroops[i], player.delayedAction[#player.delayedAction]) end",
        true,
        1,
    ),
    (
        // The promotion's skill choice: skill levels past the game's third.
        "qm_skills_select",
        "QuarterMaster Skills: skill levels past the third",
        "includes/urb_engine.lua",
        "if(player.deployedTroops[convertedId(specID)].skillUpgrade < 3) then
buttons[#buttons+1] = Button.new(player.screenx+(peeps*60), 610+player.screeny, 45, 45,\"skillSelect\",\"active\", true, _G[skillTextSelector()])
end",
        "if QM and QM.Skills and QM.Skills.addSelect then QM.Skills.addSelect(peeps) end",
        true,
        1,
    ),
];

/// (id, target, pattern, payload, times): the game's menus draw class skill images as the icons
/// of other things (MnB2's Vehicles button and its jeep and Stuart, mines, calls; the Trench
/// pools and cards; the vehicle and gear mouse-over cards). They ask
/// `__qm_menu_icon` (loader), which gives the game's picture, or a mod's `menu_<name>` image, so
/// a skill's own icon shows only on the skill.
pub const MENU_SITES: [(&str, &str, &str, &str, usize); 6] = [
    (
        "qm_skills_menu_mnb2",
        "includes/mnb2.lua",
        r"love\.graphics\.draw\(([a-z]+_skill_[1-3]),",
        r#"love.graphics.draw(__qm_menu_icon("${1}"),"#,
        17,
    ),
    (
        "qm_skills_menu_mnb2_abilities",
        "includes/mnb2.lua",
        r"love\.graphics\.draw\((playerSkillIcon[0-9]+),",
        r#"love.graphics.draw(__qm_menu_icon("${1}"),"#,
        21,
    ),
    (
        "qm_skills_menu_cards",
        "includes/urb_engine.lua",
        r"love\.graphics\.draw\(([a-z]+_skill_[1-3]),",
        r#"love.graphics.draw(__qm_menu_icon("${1}"),"#,
        8,
    ),
    (
        // A Trench card's icon, by its pool (teams cards use infantry's, under their own badge).
        "qm_skills_menu_pools_cards",
        "includes/trenchCards.lua",
        r#"_G\[_G\[(pool\.\."IconPool"\.\.tier)\]\]"#,
        "__qm_menu_icon(_G[${1}])",
        1,
    ),
    (
        "qm_skills_menu_pools_trench",
        "includes/trench.lua",
        r#"_G\[_G\[("(?:infantry|vehicle|things|calls)IconPool"\.\.\([a-zA-Z.\[]+\]?[a-zA-Z.]*(?:\+1)?\))\]\]"#,
        "__qm_menu_icon(_G[${1}])",
        5,
    ),
    (
        "qm_skills_menu_pools_hud",
        "includes/drawFiles.lua",
        r#"_G\[_G\[("(?:infantry|vehicle|things|calls)IconPool"\.\.\([a-zA-Z.\[]+\]?[a-zA-Z.]*(?:\+1)?\))\]\]"#,
        "__qm_menu_icon(_G[${1}])",
        10,
    ),
];

/// (id, target, pattern, payload, times): the game asks by tag whether an explosion hurts a man
/// (or an animal) under the same roof as it; one of a mod's own based on frag or rifle_grenade
/// does as those do (`__qm_blast_indoors`, ordnance_runtime.lua).
pub const INDOOR_SITE: (&str, &str, &str, &str, usize) = (
    "qm_explosions_indoors",
    "includes/urb_engine.lua",
    r#"\(explo\.tag == "mineExplosion" or explo\.tag == "rifleGrenadeExplosion"\)"#,
    r#"(explo.tag == "mineExplosion" or explo.tag == "rifleGrenadeExplosion" or __qm_blast_indoors(explo))"#,
    2,
);

/// The hooks, when any loaded mod lists the feature or an active faction has ordnance or
/// explosions; nothing otherwise.
pub fn build_ordnance_patches(mods: &[ModMeta], faction_ordnance: bool) -> Vec<Patch> {
    if !faction_ordnance
        && !mods
            .iter()
            .any(|m| FEATURES.iter().any(|f| m.features.contains(*f)))
    {
        return Vec::new();
    }
    HOOKS
        .iter()
        .map(|(id, name, target, lines, payload, after, times)| {
            let position = if *after {
                InsertPosition::After
            } else {
                InsertPosition::Before
            };
            let mut patch = pattern_patch(id, name, target, lines, position, payload.to_string());
            if let Patch::Pattern(p) = &mut patch {
                p.times = Some(*times);
            }
            patch
        })
        .chain(std::iter::once(crate::patch::faction::regex_patch_times(
            INDOOR_SITE.0,
            "QuarterMaster Explosions: an explosion under the same roof",
            INDOOR_SITE.1,
            INDOOR_SITE.2,
            INDOOR_SITE.3,
            INDOOR_SITE.4,
        )))
        .collect()
}

/// The menus that draw a class skill's or an ability's image as the icon of something else
/// (MnB2's buttons and buy menu, the Trench pools, mouse-over cards) ask `__qm_menu_icon` for it.
pub fn build_menu_icon_patches() -> Vec<Patch> {
    MENU_SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            crate::patch::faction::regex_patch_times(
                id,
                "QuarterMaster: menus draw the game's pictures, not a skill's or ability's new icon",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

/// The feature name for `[[ordnance]]` and `[[explosions]]` in `qm.toml`; it turns the hooks on
/// as `ordnance` does.
pub const TABLES_FEATURE: &str = "ordnance_tables";

/// The feature name for the wall hook (`wall_pass`); the other wall and scatter keys need no
/// hook.
pub const WALLS_FEATURE: &str = "ordnance_walls";

/// (id, target, pattern, payload, times): the game's wall check for a flying grenade asks
/// `__qm_wall_hit` (ordnance_runtime.lua) whether it bounces.
pub const WALL_SITE: (&str, &str, &str, &str, usize) = (
    "qm_ordnance_walls",
    "includes/particlesSystem.lua",
    r"if\(penetrateBunker\(ticle\) or penetrateHouse\(ticle\) or penetrateWoodBunker\(ticle\) or penetratePillBox\(ticle\)\) then",
    r"if(__qm_wall_hit(ticle, penetrateBunker(ticle) or penetrateHouse(ticle) or penetrateWoodBunker(ticle) or penetratePillBox(ticle))) then",
    1,
);

/// The feature name for `vehicle_damage` on ordnance: the hooks on the game's two rolls of an
/// explosion's damage to a vehicle.
pub const VEHICLE_FEATURE: &str = "ordnance_vehicle_damage";

/// (id, target, pattern, payload, times): the roll of a hit inside the explosion's anti-tank
/// radius (`ATdirectHit`, whose only caller is `createExplosion`, with the explosion as its
/// first argument) and the roll of one inside its fragment radius, each scaled by
/// `__qm_ord_vehicle_scale` (ordnance_runtime.lua) for the ordnance the explosion is.
pub const VEHICLE_SITES: [(&str, &str, &str, &str, usize); 2] = [
    (
        "qm_ordnance_vehicle_at",
        "includes/vehicleEngine.lua",
        r"local dam = randNbr\(damage\)",
        r"local dam = __qm_ord_vehicle_scale(veh, target, randNbr(damage))",
        1,
    ),
    (
        "qm_ordnance_vehicle_frag",
        "includes/urb_engine.lua",
        r"local dam = randNbr\(player\.explosions\[#player\.explosions\]\.fragDamage/2\)",
        r"local dam = __qm_ord_vehicle_scale(player.explosions[#player.explosions], veh, randNbr(player.explosions[#player.explosions].fragDamage/2))",
        1,
    ),
];

/// The vehicle damage hooks, when a loaded mod lists `ordnance_vehicle_damage` or an active
/// faction's ordnance has `vehicle_damage`.
pub fn build_vehicle_damage_patches(mods: &[ModMeta], faction_vehicle_damage: bool) -> Vec<Patch> {
    if !faction_vehicle_damage && !mods.iter().any(|m| m.features.contains(VEHICLE_FEATURE)) {
        return Vec::new();
    }
    VEHICLE_SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            crate::patch::faction::regex_patch_times(
                id,
                "QuarterMaster Ordnance: what an ordnance's explosion does to a vehicle (vehicle_damage)",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

/// (id, target, pattern, payload, times): each frame a grenade flies, the game turns it towards
/// its target point; first `QM.Ordnance.steer` moves that point for a guided round.
pub const GUIDED_SITE: (&str, &str, &str, &str, usize) = (
    "qm_ordnance_guided",
    "includes/particlesSystem.lua",
    r"(\n[ \t]*)(if\(ticle\.targetx ~= nil and ticle\.bounce ~= 1\) then)",
    "${1}if ticle.qmGuided and QM and QM.Ordnance and QM.Ordnance.steer then QM.Ordnance.steer(ticle, dt) end${1}${2}",
    1,
);

/// The steering hook, when a loaded mod lists `guided_ordnance` or `loiter_ordnance`, or an
/// active faction's ordnance is guided or a drone (which flies on the same hook).
pub fn build_guided_patches(mods: &[ModMeta], faction_guided: bool) -> Vec<Patch> {
    let features = [
        qm_schema::faction::vanilla::GUIDED_FEATURE,
        qm_schema::faction::vanilla::LOITER_FEATURE,
    ];
    if !faction_guided
        && !mods
            .iter()
            .any(|m| features.iter().any(|f| m.features.contains(*f)))
    {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = GUIDED_SITE;
    vec![crate::patch::faction::regex_patch_times(
        id,
        "QuarterMaster Ordnance: a guided round or a drone steers itself",
        target,
        pattern,
        payload,
        times,
    )]
}

/// (id, target, pattern, payload, times): where the game draws its planes, aircraft that land
/// (`QM.Air`) are drawn first. The camera's hook may stand before the loop already, on the same
/// line, so nothing before `for` is asked for. They fly on the ordnance queue's `delayUpdate` wrap, which the
/// game calls right after `planeUpdate`, so they need no other hook.
pub const AIR_SITE: (&str, &str, &str, &str, usize) = (
    "qm_ordnance_aircraft",
    "includes/drawFiles.lua",
    r"(for i=1, #player\.planes, 1 do)",
    "if __qm_air_draw then __qm_air_draw() end ${1}",
    1,
);

/// The aircraft drawing hook, when a loaded mod lists `aircraft_ordnance` or an active faction
/// has an aircraft (`kind = "lands"`).
pub fn build_air_patches(mods: &[ModMeta], faction_air: bool) -> Vec<Patch> {
    if !faction_air
        && !mods.iter().any(|m| {
            m.features
                .contains(qm_schema::faction::vanilla::AIRCRAFT_FEATURE)
        })
    {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = AIR_SITE;
    vec![crate::patch::faction::regex_patch_times(
        id,
        "QuarterMaster Ordnance: aircraft that land are drawn with the game's planes",
        target,
        pattern,
        payload,
        times,
    )]
}

/// The wall hook, when a loaded mod lists `ordnance_walls` or an active faction's ordnance has
/// `wall_pass`.
pub fn build_wall_patches(mods: &[ModMeta], faction_walls: bool) -> Vec<Patch> {
    if !faction_walls && !mods.iter().any(|m| m.features.contains(WALLS_FEATURE)) {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = WALL_SITE;
    vec![crate::patch::faction::regex_patch_times(
        id,
        "QuarterMaster Ordnance: a grenade with wall_pass may go through a wall",
        target,
        pattern,
        payload,
        times,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The steering hook goes in updateParticle (each particle's frame, which particleUpdate
    /// runs), before the game turns a grenade towards its target point, once.
    #[test]
    fn the_guided_hook_fits_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_guided_patches(&[meta(&[])], false).is_empty());
        let patches = build_guided_patches(&[meta(&["guided_ordnance"])], false);
        assert_eq!(patches.len(), 1);
        let target = GUIDED_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let entry = p
            .apply(target, &mut rope, std::path::Path::new("test"))
            .unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        let out = rope.to_string();
        let update = out
            .find("local function updateParticle(ticle, dt)")
            .unwrap();
        let hook = out
            .find("if ticle.qmGuided and QM and QM.Ordnance and QM.Ordnance.steer then QM.Ordnance.steer(ticle, dt) end")
            .unwrap();
        let turn = out
            .find("if(ticle.targetx ~= nil and ticle.bounce ~= 1) then")
            .unwrap();
        assert!(update < hook && hook < turn);
        assert!(
            out[hook..turn].lines().count() == 2,
            "right before the game's turn"
        );
    }

    /// The aircraft drawing hook goes right before the game's planes loop, once.
    #[test]
    fn the_aircraft_hook_fits_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_air_patches(&[meta(&[])], false).is_empty());
        assert_eq!(build_air_patches(&[meta(&[])], true).len(), 1);
        let patches = build_air_patches(&[meta(&["aircraft_ordnance"])], false);
        assert_eq!(patches.len(), 1);
        let target = AIR_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let entry = p
            .apply(target, &mut rope, std::path::Path::new("test"))
            .unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        let out = rope.to_string();
        let hook = out
            .find("if __qm_air_draw then __qm_air_draw() end")
            .unwrap();
        let planes = out.find("--planes").unwrap();
        let lp = out.find("for i=1, #player.planes, 1 do").unwrap();
        assert!(planes < hook && hook < lp && out[hook..lp].lines().count() == 1);
    }

    /// With the camera's hooks in the file before it, the aircraft hook still matches, and the
    /// aircraft are drawn after the camera has gone back to the map.
    #[test]
    fn the_aircraft_hook_fits_beside_the_cameras() {
        let target = AIR_SITE.1;
        let Ok(bytes) = std::fs::read(qm_schema::dev_decompile!().join(target)) else {
            eprintln!("skipping: decompiled game sources not found");
            return;
        };
        let mods = [meta(&["aircraft_ordnance", "camera"])];
        let mut patches = crate::patch::camera::build_camera_patches(&mods);
        patches.extend(build_air_patches(&mods, false));
        let mut rope = crop::Rope::from(String::from_utf8_lossy(&bytes).as_ref());
        for p in &patches {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            if matches!(&p.target, crate::patch::Target::Single(t) if t == target) {
                let entry = p
                    .apply(target, &mut rope, std::path::Path::new("test"))
                    .unwrap();
                assert_eq!(entry.matched_count, p.times.unwrap(), "{:?}", p.id);
            }
        }
        assert!(rope.to_string().contains(
            "__qm_flat(false) if __qm_air_draw then __qm_air_draw() end for i=1, #player.planes, 1 do"
        ));
    }

    /// Each vehicle damage hook matches the game's code as many times as it says.
    #[test]
    fn the_vehicle_damage_hooks_fit_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_vehicle_damage_patches(&[meta(&[])], false).is_empty());
        let patches = build_vehicle_damage_patches(&[meta(&[])], true);
        assert_eq!(patches.len(), VEHICLE_SITES.len());
        for ((id, target, _, payload, times), patch) in VEHICLE_SITES.iter().zip(&patches) {
            let Patch::Regex(p) = patch else {
                panic!("a regex patch")
            };
            let text =
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p
                .apply(target, &mut rope, std::path::Path::new("test"))
                .unwrap();
            assert_eq!(entry.matched_count, *times, "{id}: {:?}", entry.warnings);
            assert!(rope.to_string().contains(payload), "{id}");
        }
    }

    /// The wall hook matches the game's wall check once.
    #[test]
    fn the_wall_hook_fits_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let patches = build_wall_patches(&[meta(&[WALLS_FEATURE])], false);
        assert_eq!(patches.len(), 1);
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let target = WALL_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p
            .apply(target, &mut rope, std::path::Path::new("test"))
            .unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        assert!(rope
            .to_string()
            .contains("if(__qm_wall_hit(ticle, penetrateBunker(ticle)"));
        assert!(build_wall_patches(&[meta(&["ordnance"])], false).is_empty());
        assert_eq!(build_wall_patches(&[], true).len(), 1);
    }

    fn meta(features: &[&str]) -> ModMeta {
        ModMeta {
            id: "example_mod".into(),
            features: features.iter().map(|f| f.to_string()).collect(),
            ..ModMeta::default()
        }
    }

    fn lua() -> Option<&'static str> {
        ["luajit", "lua5.1", "lua"]
            .into_iter()
            .find(|exe| std::process::Command::new(exe).arg("-v").output().is_ok())
    }

    /// The game's Lua files from the local decompile, when it is there.
    fn game_file(rel: &str) -> Option<String> {
        let root = qm_schema::dev_decompile!();
        std::fs::read(root.join(rel))
            .ok()
            .map(|b| String::from_utf8_lossy(&b).into_owned())
    }

    #[test]
    fn the_runtime_in_a_lua_interpreter() {
        let Some(lua) = lua() else {
            eprintln!("skipping: needs a Lua interpreter");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let out = std::process::Command::new(lua)
            .arg(dir.join("testdata/ordnance_harness.lua"))
            .arg(dir.join("src/patch/events_runtime.lua"))
            .arg(dir.join("src/patch/skills_runtime.lua"))
            .arg(dir.join("src/patch/ordnance_runtime.lua"))
            .arg(dir.join("src/patch/faction_runtime.lua"))
            .arg(dir.join("src/patch/data_runtime.lua"))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.trim_end().ends_with("ok"),
            "ordnance harness failed:\n{text}"
        );
    }

    #[test]
    fn the_skills_runtime_in_a_lua_interpreter() {
        let Some(lua) = lua() else {
            eprintln!("skipping: needs a Lua interpreter");
            return;
        };
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let out = std::process::Command::new(lua)
            .arg(dir.join("testdata/skills_harness.lua"))
            .arg(dir.join("src/patch/events_runtime.lua"))
            .arg(dir.join("src/patch/skills_runtime.lua"))
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            out.status.success() && text.trim_end().ends_with("ok"),
            "skills harness failed:
{text}"
        );
    }

    /// `skill_blank.lua` as made from `assets/skill_blank.png`: the bytes in a Lua string,
    /// letters and plain signs as they are, every other byte as a three-digit escape.
    fn skill_blank_lua(png: &[u8]) -> String {
        let mut s = String::from(
            "-- QuarterMaster: the game's blank skill button (46 by 47), for QM.Skills: a picture drawn on it\n\
             -- looks like the game's skill icons. The bytes of assets/skill_blank.png, made by a test in\n\
             -- ordnance.rs (QM_UPDATE_GOLDENS=1); not edited by hand.\n\
             _G.__qm_skill_blank_png = table.concat({\n",
        );
        for chunk in png.chunks(48) {
            s.push_str("  \"");
            for &b in chunk {
                if b.is_ascii_graphic() && b != b'"' && b != b'\\' {
                    s.push(b as char);
                } else {
                    s.push_str(&format!("\\{b:03}"));
                }
            }
            s.push_str("\",\n");
        }
        s.push_str("})\n");
        s
    }

    #[test]
    fn the_blank_skill_button_is_its_png() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let png = std::fs::read(dir.join("assets/skill_blank.png")).unwrap();
        let want = skill_blank_lua(&png);
        let path = dir.join("src/patch/skill_blank.lua");
        if std::env::var_os("QM_UPDATE_GOLDENS").is_some() {
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        assert!(
            have == want,
            "skill_blank.lua is not assets/skill_blank.png; run with QM_UPDATE_GOLDENS=1"
        );
        assert!(
            crate::patch::loader::STEAM_SAFETY_PAYLOAD.contains("_G.__qm_skill_blank_png"),
            "the payload carries the button"
        );
        // Lua reads the string back as the PNG's bytes.
        let Some(lua) = lua() else {
            eprintln!("skipping the Lua read: needs a Lua interpreter");
            return;
        };
        let script = format!(
            "dofile([[{}]]) local s = _G.__qm_skill_blank_png io.write(#s, ' ', s:byte(1), ' ', s:byte(#s))",
            path.display()
        );
        let out = std::process::Command::new(lua)
            .arg("-e")
            .arg(script)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        assert_eq!(
            text,
            format!("{} {} {}", png.len(), png[0], png[png.len() - 1])
        );
    }

    /// Each hook's lines are in their game file as many times as the hook says, and the file
    /// with the hook in each place still compiles.
    #[test]
    fn hooks_fit_the_games_code() {
        let mut checked = 0;
        for (_, _, target, pattern, payload, after, times) in HOOKS {
            let Some(text) = game_file(target) else {
                eprintln!("decompile/ not found; skipped");
                return;
            };
            let lines: Vec<&str> = text.lines().collect();
            let want: Vec<&str> = pattern.lines().map(str::trim).collect();
            let at: Vec<usize> = (0..lines.len().saturating_sub(want.len() - 1))
                .filter(|&i| (0..want.len()).all(|k| lines[i + k].trim() == want[k]))
                .collect();
            assert_eq!(
                at.len(),
                times,
                "{target}: '{pattern}' appears {} times",
                at.len()
            );
            let mut patched: Vec<&str> = lines.clone();
            // From the last place back, so the earlier places keep their line numbers.
            for &start in at.iter().rev() {
                let place = if after { start + want.len() } else { start };
                patched.insert(place, payload);
            }
            if let Some(lua) = lua() {
                let dir = tempfile::tempdir().unwrap();
                let file = dir.path().join("patched.lua");
                std::fs::write(&file, patched.join("\n")).unwrap();
                let luac = lua.replace("lua", "luac");
                if let Ok(out) = std::process::Command::new(&luac)
                    .arg("-p")
                    .arg(&file)
                    .output()
                {
                    assert!(
                        out.status.success(),
                        "{target} with the hook does not compile: {}",
                        String::from_utf8_lossy(&out.stderr)
                    );
                }
            }
            checked += 1;
        }
        assert_eq!(checked, HOOKS.len());
    }

    /// The explosion presets carry the game's own numbers.
    #[test]
    fn presets_match_the_games_explosions() {
        let Some(game) = game_file("includes/urb_engine.lua") else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        // Only createExplosion's branches: other functions test the same tags.
        let from = game
            .find(
                "function createExplosion(tag, x, y, dad, ribbonSource, memorialSource, smokeOnly)",
            )
            .expect("createExplosion");
        let game = &game[from..];
        let runtime = include_str!("ordnance_runtime.lua");
        let preset_re = regex::Regex::new(r#"(?s)(\w+) = \{ tag = "(\w+)",(.*?)\}"#).unwrap();
        let field_re = regex::Regex::new(r"(\w+) = ([0-9.]+)").unwrap();
        let game_field_re =
            regex::Regex::new(r"player\.explosions\[#player\.explosions\]\.(\w+) = ([0-9.]+)")
                .unwrap();
        let else_re = regex::Regex::new(r"\n[ \t]*else[ \t]*\r?\n").unwrap();
        let mut seen = 0;
        for c in preset_re.captures_iter(runtime) {
            let (name, tag, body) = (&c[1], &c[2], &c[3]);
            let start = game
                .find(&format!("(tag == \"{tag}\") then"))
                .unwrap_or_else(|| panic!("the game has no {tag}"));
            let rest = &game[start..];
            // The branch ends at the next one, or at the game's catch-all `else` (the last
            // branch, artyExplosion, runs into it).
            let next = rest[1..]
                .find("elseif(tag ==")
                .map_or(rest.len(), |e| e + 1);
            let catch_all = else_re.find(rest).map_or(rest.len(), |m| m.start());
            let end = next.min(catch_all);
            let block = &rest[..end];
            for f in field_re.captures_iter(body) {
                let key = &f[1];
                if matches!(key, "crater" | "sounds") {
                    continue;
                }
                // The last assignment is the one that holds (the game sets some twice).
                let want = game_field_re
                    .captures_iter(block)
                    .filter(|g| &g[1] == key)
                    .last()
                    .map(|g| g[2].to_string())
                    .unwrap_or_else(|| panic!("{name}: the game's {tag} has no {key}"));
                assert_eq!(&f[2], want, "{name}.{key} (the game's {tag})");
            }
            seen += 1;
        }
        assert_eq!(seen, 10);
    }

    /// The names a `[[ordnance]]` entry's `replaces` and `explosion` take are the ones the runtime
    /// knows, and each names a function the game has.
    #[test]
    fn replace_names_and_effects_match_the_runtime_and_the_game() {
        let lua = include_str!("ordnance_runtime.lua");
        let block = |start: &str| -> Vec<(String, String)> {
            let from = lua.find(start).expect(start) + start.len();
            let body = &lua[from..from + lua[from..].find('}').unwrap()];
            body.split(',')
                .filter_map(|kv| {
                    let (k, v) = kv.split_once('=')?;
                    Some((
                        k.trim().trim_start_matches('{').trim().to_string(),
                        v.trim().trim_matches('"').to_string(),
                    ))
                })
                .filter(|(k, _)| !k.is_empty() && !k.contains(' '))
                .collect()
        };
        let throws = block("G.THROWS = {");
        let effects = block("X.effects = {");
        let rust: Vec<&str> = qm_schema::faction::vanilla::GAME_ORDNANCE
            .iter()
            .map(|o| o.0)
            .collect();
        for (name, _) in &throws {
            assert!(
                rust.contains(&name.as_str()),
                "{name} is in vanilla::GAME_ORDNANCE"
            );
        }
        for called in [
            "frag",
            "rifle_grenade",
            "mortar",
            "artillery",
            "bombing",
            "strafing",
            "supply_drop",
        ] {
            assert!(
                rust.contains(&called) && lua.contains(&format!("{called} = {{ kinds")),
                "{called}"
            );
        }
        assert_eq!(rust.len(), throws.len() + 7, "every name is the runtime's");
        let mut lua_effects: Vec<&str> = effects.iter().map(|(k, _)| k.as_str()).collect();
        lua_effects.sort_unstable();
        let mut rust_effects = qm_schema::faction::vanilla::GAME_EFFECTS.to_vec();
        rust_effects.sort_unstable();
        assert_eq!(lua_effects, rust_effects);
        let Some(game) = game_file("includes/urb_engine.lua") else {
            eprintln!("decompile/ not found; skipped the game's functions");
            return;
        };
        for (name, func) in throws.iter().chain(&effects) {
            assert!(
                game.contains(&format!("function {func}(")),
                "{name}: the game has {func}"
            );
        }
    }

    #[test]
    fn the_indoor_site_matches_the_game() {
        let (id, target, pattern, _, times) = INDOOR_SITE;
        let Some(game) = game_file(target) else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        let found = regex::Regex::new(pattern).unwrap().find_iter(&game).count();
        assert_eq!(found, times, "{id}: {target}");
    }

    #[test]
    fn menu_sites_match_the_game() {
        let root = qm_schema::dev_decompile!();
        if !root.is_dir() {
            return;
        }
        for (id, target, pattern, _, times) in MENU_SITES {
            let game = std::fs::read_to_string(root.join(target)).unwrap();
            let found = regex::Regex::new(pattern).unwrap().find_iter(&game).count();
            assert_eq!(found, times, "{id}: {target}");
        }
        assert_eq!(build_menu_icon_patches().len(), MENU_SITES.len());
    }

    #[test]
    fn hooks_only_for_a_mod_that_lists_grenades() {
        assert!(build_ordnance_patches(&[meta(&["events"])], false).is_empty());
        assert_eq!(
            build_ordnance_patches(&[meta(&["events"])], true).len(),
            12,
            "a faction's ordnance"
        );
        assert_eq!(
            build_ordnance_patches(&[meta(&["skills"])], false).len(),
            12,
            "class skills alone"
        );
        let patches = build_ordnance_patches(&[meta(&[]), meta(&["ordnance"])], false);
        assert_eq!(patches.len(), 12);
        let times: Vec<Option<usize>> = patches
            .iter()
            .map(|p| match p {
                Patch::Pattern(x) => x.times,
                Patch::Regex(x) => x.times,
                _ => None,
            })
            .collect();
        assert_eq!(
            times,
            [
                Some(1),
                Some(1),
                Some(1),
                Some(1),
                Some(1),
                Some(1),
                Some(2),
                Some(1),
                Some(1),
                Some(1),
                Some(1),
                Some(2)
            ],
            "the rifle grenade's two places, and the two of the same roof"
        );
    }
}
