//! Weapon behaviour: the hooks that let `QM.Weapons` (`weapons_runtime.lua`) decide what the
//! game decides by a weapon's class or tag. Each hook swaps one of the game's checks for a
//! `__qm_wk_*` call that gives the game's own answer for a weapon with no behaviour set, so a
//! hook changes nothing until a mod or faction sets the key it reads. All of them go in when a
//! loaded mod lists `weapon_kinds` in `qm_features` (its Lua can set any key); for factions, only
//! the hooks for the keys their weapons set.

use std::collections::BTreeSet;

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The feature name a mod lists to get every hook.
pub const FEATURE: &str = "weapon_kinds";

/// One hook: the game's check (a regex), what replaces it, how many times it is in its file,
/// and the behaviour keys that need it.
pub struct Site {
    pub id: &'static str,
    pub name: &'static str,
    pub target: &'static str,
    pub pattern: &'static str,
    pub payload: &'static str,
    pub times: usize,
    pub keys: &'static [&'static str],
}

pub const SITES: &[Site] = &[
    Site {
        id: "qm_weapons_ammo_fire_player",
        name: "QuarterMaster Weapons: can the soldier fire (ammo)",
        target: "includes/urb_engine.lua",
        pattern: r#"\(\(player\.deployedTroops\[idz\]\.weapon\.ammo > 0 and player\.deployedTroops\[idz\]\.weapon\.class ~= "atRifle"\) or \(player\.deployedTroops\[idz\]\.weapon\.class == "atRifle" and player\.deployedTroops\[idz\]\.atRifleShot > 0\)\)"#,
        payload: r#"(__qm_wk_can_fire(player.deployedTroops[idz]))"#,
        times: 1,
        keys: &["ammo", "when_empty", "ranged"],
    },
    Site {
        id: "qm_weapons_ammo_shot_player",
        name: "QuarterMaster Weapons: what a shot costs (ammo)",
        target: "includes/urb_engine.lua",
        pattern: r#"player\.deployedTroops\[idz\]\.weapon\.class == "atRifle"\) then(\s+)player\.deployedTroops\[idz\]\.atRifleShot = "#,
        payload: r#"__qm_wk_charges(player.deployedTroops[idz].weapon)) then${1}player.deployedTroops[idz].atRifleShot = "#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_ammo_empty_player",
        name: "QuarterMaster Weapons: when the weapon is empty (when_empty)",
        target: "includes/urb_engine.lua",
        pattern: r#"player\.deployedTroops\[idz\]\.weapon\.class == "atRifle"\) then(\s+)if\(player\.deployedTroops\[idz\]\.atRifleShot <= 0\)"#,
        payload: r#"__qm_wk_switch_back(player.deployedTroops[idz])) then${1}if(__qm_wk_empty(player.deployedTroops[idz]))"#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_ammo_text_player",
        name: "QuarterMaster Weapons: 'shots left' only for charges",
        target: "includes/urb_engine.lua",
        pattern: r#"floatyText\(player\.deployedTroops\[idz\], player\.deployedTroops\[idz\]\.atRifleShot\.\." shots left"\)"#,
        payload: r#"if(__qm_wk_charges(player.deployedTroops[idz].weapon)) then floatyText(player.deployedTroops[idz], player.deployedTroops[idz].atRifleShot.." shots left") end"#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_casing_player",
        name: "QuarterMaster Weapons: the casing a shot drops",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.weapon\.tag ~= "shotgun"\) then"#,
        payload: r#"if(__qm_wk_casing(player.deployedTroops[idz])) then elseif(player.deployedTroops[idz].weapon.tag ~= "shotgun") then"#,
        times: 1,
        keys: &["casing"],
    },
    Site {
        id: "qm_weapons_counts_as_player",
        name: "QuarterMaster Weapons: the SMG and LMG checks (counts_as)",
        target: "includes/urb_engine.lua",
        pattern: r#"([A-Za-z_][\w.\[\]]*)\.weapon\.class == "(smg|lmg)""#,
        payload: r#"__qm_wk_counts_as(${1}.weapon) == "${2}""#,
        times: 7,
        keys: &["counts_as"],
    },
    Site {
        id: "qm_weapons_night_sight_not_player",
        name: "QuarterMaster Weapons: the IR StG 44's sight (night_sight)",
        target: "includes/urb_engine.lua",
        pattern: r#"([A-Za-z_][\w.\[\]]*)\.weapon\.tag ~= "irstg44""#,
        payload: r#"not __qm_wk_night_sight(${1}.weapon)"#,
        times: 2,
        keys: &["night_sight"],
    },
    Site {
        id: "qm_weapons_night_sight_player",
        name: "QuarterMaster Weapons: the IR StG 44's sight (night_sight)",
        target: "includes/urb_engine.lua",
        pattern: r#"([A-Za-z_][\w.\[\]]*)\.weapon\.tag == "irstg44""#,
        payload: r#"__qm_wk_night_sight(${1}.weapon)"#,
        times: 1,
        keys: &["night_sight"],
    },
    Site {
        id: "qm_weapons_ammo_fire_ai",
        name: "QuarterMaster Weapons: can the soldier fire (ammo)",
        target: "includes/ai.lua",
        pattern: r#"\(\(player\.deployedTroops\[idz\]\.weapon\.ammo > 0 and player\.deployedTroops\[idz\]\.weapon\.class ~= "atRifle"\) or \(player\.deployedTroops\[idz\]\.weapon\.class == "atRifle" and player\.deployedTroops\[idz\]\.atRifleShot > 0\)\)"#,
        payload: r#"(__qm_wk_can_fire(player.deployedTroops[idz]))"#,
        times: 1,
        keys: &["ammo", "when_empty", "ranged"],
    },
    Site {
        id: "qm_weapons_ammo_shot_ai",
        name: "QuarterMaster Weapons: what a shot costs (ammo)",
        target: "includes/ai.lua",
        pattern: r#"player\.deployedTroops\[idz\]\.weapon\.class == "atRifle"\) then(\s+)player\.deployedTroops\[idz\]\.atRifleShot = "#,
        payload: r#"__qm_wk_charges(player.deployedTroops[idz].weapon)) then${1}player.deployedTroops[idz].atRifleShot = "#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_ammo_empty_ai",
        name: "QuarterMaster Weapons: when the weapon is empty (when_empty)",
        target: "includes/ai.lua",
        pattern: r#"player\.deployedTroops\[idz\]\.weapon\.class == "atRifle"\) then(\s+)if\(player\.deployedTroops\[idz\]\.atRifleShot <= 0\)"#,
        payload: r#"__qm_wk_switch_back(player.deployedTroops[idz])) then${1}if(__qm_wk_empty(player.deployedTroops[idz]))"#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_ammo_text_ai",
        name: "QuarterMaster Weapons: 'shots left' only for charges",
        target: "includes/ai.lua",
        pattern: r#"floatyText\(player\.deployedTroops\[idz\], player\.deployedTroops\[idz\]\.atRifleShot\.\." shots left"\)"#,
        payload: r#"if(__qm_wk_charges(player.deployedTroops[idz].weapon)) then floatyText(player.deployedTroops[idz], player.deployedTroops[idz].atRifleShot.." shots left") end"#,
        times: 1,
        keys: &["ammo", "when_empty"],
    },
    Site {
        id: "qm_weapons_casing_ai",
        name: "QuarterMaster Weapons: the casing a shot drops",
        target: "includes/ai.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.weapon\.tag ~= "shotgun"\) then"#,
        payload: r#"if(__qm_wk_casing(player.deployedTroops[idz])) then elseif(player.deployedTroops[idz].weapon.tag ~= "shotgun") then"#,
        times: 1,
        keys: &["casing"],
    },
    Site {
        id: "qm_weapons_counts_as_ai",
        name: "QuarterMaster Weapons: the SMG and LMG checks (counts_as)",
        target: "includes/ai.lua",
        pattern: r#"([A-Za-z_][\w.\[\]]*)\.weapon\.class == "(smg|lmg)""#,
        payload: r#"__qm_wk_counts_as(${1}.weapon) == "${2}""#,
        times: 1,
        keys: &["counts_as"],
    },
    Site {
        id: "qm_weapons_night_sight_not_ai",
        name: "QuarterMaster Weapons: the IR StG 44's sight (night_sight)",
        target: "includes/ai.lua",
        pattern: r#"([A-Za-z_][\w.\[\]]*)\.weapon\.tag ~= "irstg44""#,
        payload: r#"not __qm_wk_night_sight(${1}.weapon)"#,
        times: 1,
        keys: &["night_sight"],
    },
    Site {
        id: "qm_weapons_night_sight_ai",
        name: "QuarterMaster Weapons: the IR StG 44's sight (night_sight)",
        target: "includes/ai.lua",
        pattern: r#"(mnb2Sniper\(soldier\) or \(|candidate\.hidden == 0 or )soldier\.weapon\.tag == "irstg44""#,
        payload: r#"${1}__qm_wk_night_sight(soldier.weapon)"#,
        times: 2,
        keys: &["night_sight"],
    },
    Site {
        // Mazocore's day and night has a check of its own.
        id: "qm_weapons_night_sight_mazocore",
        name: "QuarterMaster Weapons: the IR StG 44's sight (night_sight)",
        target: "includes/mazocoreDayNight.lua",
        pattern: r#"soldier\.weapon\.tag~="irstg44""#,
        payload: r#"not __qm_wk_night_sight(soldier.weapon)"#,
        times: 1,
        keys: &["night_sight"],
    },
    Site {
        id: "qm_weapons_pellets",
        name: "QuarterMaster Weapons: a shotgun's spread (pellets)",
        target: "includes/urb_engine.lua",
        pattern: r#"shooter\.weapon\.tag ~= "shotgun""#,
        payload: r#"not __qm_wk_pellets(shooter.weapon)"#,
        times: 2,
        keys: &["pellets"],
    },
    Site {
        // The game hits deployedTroops[tgt] here, a global left over from other code (the caller keeps
        // its tgt local), so the morale hit went to a stale soldier; `target` is the one shot at.
        // The whole line goes, whatever a mod that fixes the same has made of it.
        id: "qm_weapons_misses",
        name: "QuarterMaster Weapons: a miss's tracer and its morale hit",
        target: "includes/urb_engine.lua",
        pattern: r#"elseif\(shooter\.weapon\.class == "atRifle"\) then(\s+)tracerType = "tracerAA"(\s+)[^\r\n]*moraleHit\([^\r\n]*"#,
        payload: r#"elseif(__qm_wk_tracer(shooter.weapon) ~= "tracer" or __qm_wk_miss_morale(shooter.weapon)) then${1}tracerType = __qm_wk_tracer(shooter.weapon)${2}if(__qm_wk_miss_morale(shooter.weapon)) then moraleHit(target, 1) end"#,
        times: 1,
        keys: &["tracer", "beam", "miss_morale"],
    },
    Site {
        id: "qm_weapons_breaks_trees",
        name: "QuarterMaster Weapons: a miss breaks the tree it hits",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(shooter\.weapon\.class == "atRifle"\) then(\s+)destruction\(tracerx,tracery,25\)"#,
        payload: r#"if(__qm_wk_breaks_trees(shooter.weapon)) then${1}destruction(tracerx,tracery,25)"#,
        times: 1,
        keys: &["breaks_trees"],
    },
    Site {
        id: "qm_weapons_heavy_hits",
        name: "QuarterMaster Weapons: a hit smashes light cover (heavy_hits)",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(shooter\.weapon\.tag == "boysRifle"\) then(\s+)destruction\("#,
        payload: r#"if(__qm_wk_heavy_hits(shooter.weapon)) then${1}destruction("#,
        times: 1,
        keys: &["heavy_hits"],
    },
    Site {
        id: "qm_weapons_vehicle_burst",
        name: "QuarterMaster Weapons: a miss bursts by the target",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(shooter\.weapon\.tag == "boysRifle"\) then(\s+)createExplosion\("flakExplosion", ([^\n]*?)\)(\s+)elseif\(shooter\.weapon\.tag == "pz39"\) then\s+createExplosion\("pzExplosion", [^\n]*\)"#,
        payload: r#"if(__qm_wk_burst(shooter.weapon)) then${1}createExplosion(__qm_wk_burst(shooter.weapon), ${2})"#,
        times: 1,
        keys: &["vehicle_burst", "heavy_hits"],
    },
    Site {
        id: "qm_weapons_gibs",
        name: "QuarterMaster Weapons: a kill can gib (gibs)",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.weapon\.class == "atRifle"\) then(\s+)--10% per dif level to gib"#,
        payload: r#"if(__qm_wk_gibs(player.deployedTroops[idz].weapon)) then${1}--10% per dif level to gib"#,
        times: 1,
        keys: &["gibs"],
    },
    Site {
        id: "qm_weapons_armor_hit",
        name: "QuarterMaster Weapons: the sound of a hit on armour",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(shooter\.weapon\.class == "atRifle"\) then(\s+)local clone_sfx4"#,
        payload: r#"if(__qm_wk_armor_hit(shooter.weapon)) then${1}local clone_sfx4"#,
        times: 1,
        keys: &["armor_hit"],
    },
    Site {
        id: "qm_weapons_close_range",
        name: "QuarterMaster Weapons: a shotgun's close range (close_range)",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.weapon\.tag == "shotgun"\) then(\s+if\((?:shotDistance < 200 \)|distanceCheck2\())"#,
        payload: r#"if(__qm_wk_close_range(player.deployedTroops[idz].weapon)) then${1}"#,
        times: 2,
        keys: &["close_range"],
    },
    Site {
        id: "qm_weapons_suppressed",
        name: "QuarterMaster Weapons: firing keeps stealth (suppressed)",
        target: "includes/urb_engine.lua",
        pattern: r#"player\.deployedTroops\[idz\]\.weapon\.tag ~= "stenMKVI" or stenStealth"#,
        payload: r#"not __qm_wk_suppressed(player.deployedTroops[idz].weapon) or stenStealth"#,
        times: 1,
        keys: &["suppressed", "reveal_chance"],
    },
    Site {
        id: "qm_weapons_reveal_chance",
        name: "QuarterMaster Weapons: the chance a quiet shot gives the shooter away",
        target: "includes/urb_engine.lua",
        pattern: r#"randNbr\(100\) < \(witness\*5\)"#,
        payload: r#"randNbr(100) < (witness*__qm_wk_reveal_chance(soldier.weapon))"#,
        times: 1,
        keys: &["suppressed", "reveal_chance"],
    },
    Site {
        id: "qm_weapons_fires_player",
        name: "QuarterMaster Weapons: a weapon that fires ordnance (at soldiers)",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(dicez < baseBonus\) then"#,
        payload: r#"if(__qm_wk_fires(player.deployedTroops[idz], player.deployedTroops[tgt])) then elseif(dicez < baseBonus) then"#,
        times: 1,
        keys: &["fires"],
    },
    Site {
        id: "qm_weapons_fires_ai",
        name: "QuarterMaster Weapons: a weapon that fires ordnance (at vehicles)",
        target: "includes/ai.lua",
        pattern: r#"if\(randNbr\(100\) < baseBonus\) then(\s+)vehicleHitBySmallArms\("#,
        payload: r#"if(__qm_wk_fires(player.deployedTroops[idz], player.deployedVehicles[tgt])) then elseif(randNbr(100) < baseBonus) then${1}vehicleHitBySmallArms("#,
        times: 1,
        keys: &["fires"],
    },
    Site {
        id: "qm_weapons_prone_aim",
        name: "QuarterMaster Weapons: the soldier lies down to fire (prone)",
        target: "includes/ai.lua",
        pattern: r#"(player\.deployedTroops\[i\]|dude|soldier)\.bipod == 1 or (?:player\.deployedTroops\[i\]|dude|soldier)\.primarySwap ~= """#,
        payload: r#"__qm_wk_prone(${1})"#,
        // Four orders to fire and releaseVehicleTarget's pose.
        times: 5,
        keys: &["prone"],
    },
    Site {
        // Each frame he stands still with a readied AT rifle the game lays him down: not with
        // prone = false, and not while a magazine reloads.
        id: "qm_weapons_prone_ready",
        name: "QuarterMaster Weapons: a readied pick-up keeps him prone (prone, ammo)",
        target: "includes/ai.lua",
        pattern: r#"if\(player\.deployedTroops\[i\]\.primarySwap ~= "" and player\.deployedTroops\[i\]\.pinned == 0"#,
        payload: r#"if(__qm_wk_prone_ready(player.deployedTroops[i]) and player.deployedTroops[i].pinned == 0"#,
        times: 1,
        keys: &["prone", "ammo", "when_empty", PICKUP_KEY],
    },
    Site {
        // The player readies an AT rifle: the game has laid him down just before.
        id: "qm_weapons_prone_readied",
        name: "QuarterMaster Weapons: he readies a pick-up standing (prone)",
        target: "main.lua",
        pattern: r#"(\n[ \t]*)(player\.deployedTroops\[ii\]\.primarySwap = player\.deployedTroops\[ii\]\.weapon\.tag\s+weaponCreator\(player\.deployedTroops\[ii\]\.weapon, "(?:boysRifle|pz39)"\))"#,
        payload: r#"${1}${2}${1}if(not __qm_wk_prone(player.deployedTroops[ii])) then player.deployedTroops[ii].state = "idle" end"#,
        times: 2,
        keys: &["prone"],
    },
    Site {
        id: "qm_weapons_prone_fire_player",
        name: "QuarterMaster Weapons: the firing frame of a prone weapon (prone)",
        target: "includes/urb_engine.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.bipod == 0\) then(\s+)player\.deployedTroops\[idz\]\.state = "fire""#,
        payload: r#"if(not __qm_wk_prone_fire(player.deployedTroops[idz])) then${1}player.deployedTroops[idz].state = "fire""#,
        times: 1,
        keys: &["prone"],
    },
    Site {
        id: "qm_weapons_prone_fire_ai",
        name: "QuarterMaster Weapons: the firing frame of a prone weapon (prone)",
        target: "includes/ai.lua",
        pattern: r#"if\(player\.deployedTroops\[idz\]\.bipod == 0\) then(\s+)player\.deployedTroops\[idz\]\.state = "fire""#,
        payload: r#"if(not __qm_wk_prone_fire(player.deployedTroops[idz])) then${1}player.deployedTroops[idz].state = "fire""#,
        times: 1,
        keys: &["prone"],
    },
    Site {
        id: "qm_weapons_melee_damage",
        name: "QuarterMaster Weapons: hand-to-hand damage (melee_damage)",
        target: "includes/urb_engine.lua",
        pattern: r#"local damage = randNbr\(attacker\.hthDamage\)"#,
        payload: r#"local damage = math.max(0, randNbr(attacker.hthDamage) + __qm_wk_melee_damage(attacker))"#,
        times: 1,
        keys: &["melee_damage"],
    },
    Site {
        id: "qm_weapons_melee_skill",
        name: "QuarterMaster Weapons: hand-to-hand rolls (melee_skill, melee_defense)",
        target: "includes/urb_engine.lua",
        pattern: r#"(\n[ \t]*)local obstruction = checkObstruction\(attacker\)"#,
        payload: r#"${1}aSkill = aSkill + __qm_wk_melee_skill(attacker)${1}dSkill = dSkill + __qm_wk_melee_defense(defender)${1}local obstruction = checkObstruction(attacker)"#,
        times: 1,
        keys: &["melee_skill", "melee_defense"],
    },
    // The weapon in a soldier's hands, from above or from the side: the draw call goes through the
    // pose of what he holds.
    Site {
        id: "qm_weapons_pose",
        name: "QuarterMaster Weapons: how a weapon is held (pose)",
        target: "includes/drawFiles.lua",
        pattern: r#"love\.graphics\.draw\( ?_G\["(top|side)_"\.\.soldier\.weapon\.tag\], soldier\.x"#,
        payload: r#"__qm_pose_draw(soldier, _G["${1}_"..soldier.weapon.tag], soldier.x"#,
        times: 2,
        keys: &["pose"],
    },
    Site {
        id: "qm_weapons_vehicle_damage",
        name: "QuarterMaster Weapons: what an AT rifle's hit does to a vehicle (vehicle_damage)",
        target: "includes/urb_engine.lua",
        pattern: r#"local dicer =  randNbr\(10\)\s+if\(target\.armor == 1\) then\s+dicer =  randNbr\(50\)\s+end"#,
        payload: r#"local dicer = __qm_wk_vehicle_damage(shooter.weapon, target)"#,
        times: 1,
        keys: &["vehicle_damage"],
    },
    Site {
        id: "qm_weapons_vehicle_hit",
        name: "QuarterMaster Weapons: what another weapon's hit does to a vehicle (vehicle_damage)",
        target: "includes/urb_engine.lua",
        pattern: r#"(for o=1, \(dicer/2\), 1 do[\s\S]*?hitRot = shooter\.turretCurrentAngle\s+end)(\s+)bulletDirectHit\(shooter, target\)"#,
        payload: r#"${1}${2}__qm_wk_vehicle_hit(shooter, target)${2}bulletDirectHit(shooter, target)"#,
        times: 1,
        keys: &["vehicle_damage"],
    },
    Site {
        // combatDecision, after the grenades, launchers and calls it may use instead: where
        // the game aims and fires, a hand-to-hand weapon doesn't (and charges, with charge).
        id: "qm_weapons_melee_only",
        name: "QuarterMaster Weapons: a hand-to-hand weapon is never fired (ranged, charge)",
        target: "includes/ai.lua",
        pattern: r#"(\n[ \t]*)else(\s+-- we do a check to see if the mortar man will enage with his rifle)"#,
        payload: r#"${1}elseif(__qm_wk_melee_only(dude, target)) then${1}else${2}"#,
        times: 1,
        keys: &["ranged", "charge"],
    },
    Site {
        // infantryVsVehicle, after the grenades and launchers he may use instead: he leaves the
        // vehicle alone.
        id: "qm_weapons_melee_vehicle",
        name: "QuarterMaster Weapons: a hand-to-hand weapon is never aimed at a vehicle (ranged)",
        target: "includes/ai.lua",
        pattern: r#"(\n[ \t]*)else(\s+-- then aim\s+dude\.aim = 1\s+dude\.reloading = 0\s+-- change the state for the soldier)"#,
        payload: r#"${1}elseif(__qm_wk_leaves_vehicle(dude)) then${1}else${2}"#,
        times: 1,
        keys: &["ranged"],
    },
    Site {
        // The reload's first step, where the game starts it after the last round.
        id: "qm_weapons_reload_start",
        name: "QuarterMaster Weapons: how long a reload takes (reload_time)",
        target: "includes/urb_engine.lua",
        pattern: r#"(player\.deployedTroops\[idz\]\.state = "reload1"\s+player\.deployedTroops\[idz\]\.aim = 0\s+player\.deployedTroops\[idz\]\.stateTimer = )(\d+(?:\.\d+)?)"#,
        payload: r#"${1}${2} * __qm_wk_reload(player.deployedTroops[idz])"#,
        times: 1,
        keys: &["reload_time"],
    },
    Site {
        // The first step after the last round went at a vehicle, and with an empty gun taken up.
        id: "qm_weapons_reload_start_ai",
        name: "QuarterMaster Weapons: how long a reload takes (reload_time)",
        target: "includes/ai.lua",
        pattern: r#"((player\.deployedTroops\[idz\]|soldier)\.state = "reload"\.\.[^\n]+\s+[^\n]+\.stateTimer = )(\d+(?:\.\d+)?)"#,
        payload: r#"${1}${3} * __qm_wk_reload(${2})"#,
        times: 3,
        keys: &["reload_time"],
    },
    Site {
        id: "qm_weapons_reload_start_empty",
        name: "QuarterMaster Weapons: how long a reload takes (reload_time)",
        target: "includes/urb_engine.lua",
        pattern: r#"(player\.deployedTroops\[idz\]\.state = "reload"\.\.[^\n]+\s+player\.deployedTroops\[idz\]\.stateTimer = )(\d+(?:\.\d+)?)"#,
        payload: r#"${1}${2} * __qm_wk_reload(player.deployedTroops[idz])"#,
        times: 1,
        keys: &["reload_time"],
    },
    Site {
        // The reload's nine timed steps (reload2 to reload10), scaled together.
        id: "qm_weapons_reload_time",
        name: "QuarterMaster Weapons: how long a reload takes (reload_time)",
        target: "includes/ai.lua",
        pattern: r#"(player\.deployedTroops\[i\]\.state = "reload\d+"\s+player\.deployedTroops\[i\]\.stateTimer = )(\d+(?:\.\d+)?)"#,
        payload: r#"${1}${2} * __qm_wk_reload(player.deployedTroops[i])"#,
        times: 9,
        keys: &["reload_time"],
    },
    Site {
        // A shot at a soldier, once the game has rolled it: soldier_fired, muzzle smoke.
        id: "qm_weapons_fired_soldier",
        name: "QuarterMaster Weapons: a soldier fired (soldier_fired, muzzle_smoke)",
        target: "includes/urb_engine.lua",
        pattern: r#"(\n[ \t]*)(if\(player\.deployedTroops\[idz\]\.weapon\.action == "semi"\) then\s+player\.deployedTroops\[idz\]\.consShot)"#,
        payload: r#"${1}__qm_wk_fired(player.deployedTroops[idz], player.deployedTroops[tgt], dicez < baseBonus)${1}${2}"#,
        times: 1,
        keys: &[FIRED_KEY, "beam"],
    },
    Site {
        // A shot at a vehicle: its beam, where the game has rolled the hit.
        id: "qm_weapons_beam_vehicle_hit",
        name: "QuarterMaster Weapons: a shot's beam (beam)",
        target: "includes/ai.lua",
        pattern: r#"(\n[ \t]*)(vehicleHitBySmallArms\(player\.deployedTroops\[idz\], player\.deployedVehicles\[tgt\]\))"#,
        payload: r#"${1}__qm_wk_beam(player.deployedTroops[idz], player.deployedVehicles[tgt], true)${1}${2}"#,
        times: 1,
        keys: &["beam"],
    },
    Site {
        id: "qm_weapons_beam_vehicle_miss",
        name: "QuarterMaster Weapons: a shot's beam (beam)",
        target: "includes/ai.lua",
        pattern: r#"(\n[ \t]*)(player\.delayedAction\[#player\.delayedAction\+1\] = \{\}\s+player\.delayedAction\[#player\.delayedAction\]\.action = "vehicleMissed")"#,
        payload: r#"${1}__qm_wk_beam(player.deployedTroops[idz], player.deployedVehicles[tgt], false)${1}${2}"#,
        times: 1,
        keys: &["beam"],
    },
    Site {
        // A shot at a vehicle (the game rolls its hit later).
        id: "qm_weapons_fired_vehicle",
        name: "QuarterMaster Weapons: a soldier fired (soldier_fired, muzzle_smoke)",
        target: "includes/ai.lua",
        pattern: r#"(\n[ \t]*)(local shotDistance\s+--[^\n]*\s+if\(player\.deployedTroops\[idz\]\.targetPointer > 0\) then\s+shotDistance = distanceCheck2\(player\.deployedTroops\[idz\], player\.deployedVehicles\[tgt\]\))"#,
        payload: r#"${1}__qm_wk_fired(player.deployedTroops[idz], player.deployedVehicles[tgt])${1}${2}"#,
        times: 1,
        keys: &[FIRED_KEY],
    },
];

/// The key whose hooks also raise `soldier_fired`: they go in for a mod that lists
/// `combat_events` too.
pub const FIRED_KEY: &str = "muzzle_smoke";

/// The feature whose events include `soldier_fired`.
pub const EVENTS_FEATURE: &str = "combat_events";

/// The feature for hand-to-hand weapons, reloads, muzzle smoke, volleys and impact explosions.
pub const ERA_FEATURE: &str = "era_weapons";

/// The weapon keys of `era_weapons` that need hooks.
pub const ERA_KEYS: [&str; 4] = ["ranged", "charge", "reload_time", "muzzle_smoke"];

/// Stands for a weapon with `replaces_pickup`, whatever behaviour it has.
const PICKUP_KEY: &str = "replaces_pickup";

/// The behaviour keys a faction's weapons set.
fn faction_keys(active: &[LoadedFaction]) -> BTreeSet<&'static str> {
    let mut keys = BTreeSet::new();
    for lf in active {
        for w in &lf.faction.weapons {
            if w.replaces_pickup.is_some() {
                keys.insert(PICKUP_KEY);
            }
            let v = serde_json::to_value(&w.behaviour).unwrap_or_default();
            if let Some(map) = v.as_object() {
                for site in SITES {
                    for k in site.keys {
                        if map.contains_key(*k) {
                            keys.insert(*k);
                        }
                    }
                }
            }
        }
    }
    keys
}

/// The weapon keys whose hooks a mod's Lua or `[[weapons]]` may need with `weapon_looks` alone.
pub const LOOK_KEYS: [&str; 3] = ["beam", "tracer", "casing"];

/// Whether an active faction has a beam, or a tracer or casing of its own: those are drawn from
/// QuarterMaster's particle lists.
pub fn faction_looks(active: &[LoadedFaction]) -> bool {
    use qm_schema::faction::{GunLook, Look};
    let gun = |g: &GunLook| {
        g.beam.is_some()
            || matches!(g.tracer, Some(Look::Own(_)))
            || matches!(g.casing, Some(Look::Own(_)))
    };
    active.iter().any(|lf| {
        let f = &lf.faction;
        let turrets = f
            .vehicles
            .iter()
            .filter_map(|v| v.turrets.as_ref())
            .chain(f.vehicle_variants.iter().filter_map(|v| v.turrets.as_ref()));
        f.weapons.iter().any(|w| {
            gun(&GunLook {
                beam: w.behaviour.beam.clone(),
                tracer: w.behaviour.tracer.clone(),
                casing: w.behaviour.casing.clone(),
                muzzle: None,
            })
        }) || crate::patch::vehicles::faction_guns(active)
            || turrets.flatten().filter_map(|t| t.gun.as_ref()).any(|g| {
                g.beam.is_some()
                    || matches!(g.tracer, Some(Look::Own(_)))
                    || matches!(g.casing, Some(Look::Own(_)))
            })
    })
}

/// The hooks: all of them when a loaded mod lists the feature, else those the factions' weapons
/// need; nothing otherwise.
pub fn build_weapon_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    // [[weapons]] in qm.toml may set any key.
    let all = mods.iter().any(|m| {
        m.features.contains(FEATURE)
            || m.features
                .contains(qm_schema::faction::vanilla::WEAPON_TABLES_FEATURE)
    });
    let mut keys = faction_keys(active);
    if mods.iter().any(|m| m.features.contains(EVENTS_FEATURE)) {
        keys.insert(FIRED_KEY);
    }
    // A mod's Lua may set the era keys on any weapon.
    if mods.iter().any(|m| {
        m.features
            .contains(qm_schema::faction::vanilla::WEAPON_LOOKS_FEATURE)
    }) {
        keys.extend(LOOK_KEYS);
    }
    if mods.iter().any(|m| m.features.contains(ERA_FEATURE)) {
        keys.extend(ERA_KEYS);
    }
    SITES
        .iter()
        .filter(|s| all || s.keys.iter().any(|k| keys.contains(k)))
        .map(|s| regex_patch_times(s.id, s.name, s.target, s.pattern, s.payload, s.times))
        .collect()
}

#[cfg(test)]
#[path = "weapons_tests.rs"]
mod tests;
