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
pub const HOOKS: [(&str, &str, &str, &str, &str, bool, usize); 12] = [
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
        // Every explosion comes by here once it is made, before it hurts anybody.
        "qm_explosions_change",
        "QuarterMaster Explosions: one of the game's with other numbers",
        "includes/urb_engine.lua",
        "scareNeutrals(x, y, player.explosions[#player.explosions].fragRadius * 3)",
        "if QM and QM.Explosions and QM.Explosions.changed then QM.Explosions.changed(player.explosions[#player.explosions]) end",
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
