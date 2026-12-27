//! `QM.Damage` in the game's code: every place Mud and Blood takes health from a soldier on the
//! field asks `__qm_hurt` (damage_runtime.lua) how much he takes, and the two that kill outright
//! ask `__qm_kill` whether they go ahead. Added when a loaded mod lists `damage_hook`.
//!
//! Left alone: a crew killed inside its vehicle (no soldier on the field), the clean-up after a
//! death (`gib`), soldiers taken off the map, and the training mode's halving.
//!
//! The same for vehicles (`QM.Damage.on_vehicle`, `damage_from`), for `vehicle_hits`: each place
//! asks `__qm_veh_hurt`, `__qm_veh_shot`, `__qm_veh_rifle`, `__qm_veh_crew` or `__qm_veh_kill`.
//! Left alone, as nothing hits the vehicle there: the Goliath setting itself off (`tankAI`), the
//! clean-up in every `<tag>Explo`, and the hull a full repair replaces (`repairVehicle`).

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::{DAMAGE_HOOK_FEATURE, VEHICLE_HITS_FEATURE};

const ENGINE: &str = "includes/urb_engine.lua";
const VEHICLES: &str = "includes/vehicleEngine.lua";
const AI: &str = "includes/ai.lua";

/// (id, file, pattern, payload, times) for each hook. Where the damage is in a variable it is
/// changed there, so what the game does with it after (blood, the memorial) follows.
pub fn sites() -> [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    usize,
); 17] {
    [
        (
            "qm_damage_shot",
            ENGINE,
            r"(player\.deployedTroops\[tgt\]\.health = player\.deployedTroops\[tgt\]\.health - damage)",
            r#"damage = __qm_hurt(player.deployedTroops[tgt], damage, "shot", idz) ${1}"#,
            2,
        ),
        (
            "qm_damage_at_rifle",
            ENGINE,
            // With plates the buffs' hook has put its guard round the condition.
            r#"if\(((?:not qmStopped and \()?\(randNbr\(100\) <= \(player\.diff \+ 1\) \* 10 and player\.deployedTroops\[tgt\]\.faction == "allied"\) or player\.deployedTroops\[tgt\]\.faction == "axis"\)?)\) then"#,
            r#"if((${1}) and __qm_kill(player.deployedTroops[tgt], "shot", player.deployedTroops[idz])) then"#,
            1,
        ),
        (
            "qm_damage_vehicle_gib",
            ENGINE,
            r"if\(randNbr\(100\) < damage/20\) then",
            r#"if(randNbr(100) < damage/20 and __qm_kill(player.deployedTroops[tgt], "vehicle_gun", player.deployedVehicles[idz])) then"#,
            1,
        ),
        (
            "qm_damage_melee",
            ENGINE,
            r"(defender\.health = defender\.health - damage)",
            r#"damage = __qm_hurt(defender, damage, "melee", attacker) ${1}"#,
            1,
        ),
        (
            "qm_damage_backblast",
            ENGINE,
            r"player\.deployedTroops\[o\]\.health = player\.deployedTroops\[o\]\.health - randNbr\(10\)",
            r#"player.deployedTroops[o].health = player.deployedTroops[o].health - __qm_hurt(player.deployedTroops[o], randNbr(10), "backblast", firer)"#,
            1,
        ),
        (
            "qm_damage_blast_kill",
            ENGINE,
            r"if\(los\(x, dude\.x, y, dude\.y\) or dude\.onRock == 1\) then([ \t]*\r?\n[ \t]*local gibs = dude\.dead)",
            r#"if((los(x, dude.x, y, dude.y) or dude.onRock == 1) and __qm_kill(dude, "blast", explo)) then${1}"#,
            1,
        ),
        (
            "qm_damage_fragments",
            ENGINE,
            r"(dude\.health = dude\.health - exDamage)",
            r#"exDamage = __qm_hurt(dude, exDamage, "blast", explo) ${1}"#,
            2,
        ),
        (
            "qm_damage_airburst",
            ENGINE,
            r"dude\.health = dude\.health - randNbr\((35|15)\)",
            r#"dude.health = dude.health - __qm_hurt(dude, randNbr(${1}), "blast")"#,
            2,
        ),
        (
            "qm_damage_betty",
            ENGINE,
            r"dude\.health = dude\.health - randNbr\(25\)",
            r#"dude.health = dude.health - __qm_hurt(dude, randNbr(25), "mine")"#,
            1,
        ),
        (
            "qm_damage_mine",
            ENGINE,
            r"soldier\.health = soldier\.health - randNbr\(50\)",
            r#"soldier.health = soldier.health - __qm_hurt(soldier, randNbr(50), "mine")"#,
            1,
        ),
        (
            "qm_damage_fire",
            ENGINE,
            r"(dude\.health = dude\.health - fireDamage)",
            r#"fireDamage = __qm_hurt(dude, fireDamage, "fire", firez.molotovSource) ${1}"#,
            1,
        ),
        (
            "qm_damage_bleed_gas",
            ENGINE,
            r"player\.deployedTroops\[i\]\.health = player\.deployedTroops\[i\]\.health - 1(\s)",
            r#"player.deployedTroops[i].health = player.deployedTroops[i].health - __qm_hurt(player.deployedTroops[i], 1, "bleed")${1}"#,
            2,
        ),
        (
            "qm_damage_bleed",
            AI,
            r"player\.deployedTroops\[i\]\.health = player\.deployedTroops\[i\]\.health - 1(\s)",
            r#"player.deployedTroops[i].health = player.deployedTroops[i].health - __qm_hurt(player.deployedTroops[i], 1, "bleed")${1}"#,
            2,
        ),
        (
            "qm_damage_wire",
            AI,
            r"player\.deployedTroops\[i\]\.health = player\.deployedTroops\[i\]\.health - randNbr\(5\)",
            r#"player.deployedTroops[i].health = player.deployedTroops[i].health - __qm_hurt(player.deployedTroops[i], randNbr(5), "wire")"#,
            1,
        ),
        (
            "qm_damage_burning",
            AI,
            r"soldier\.health = soldier\.health - \(randNbr\(4\)-1\)",
            r#"soldier.health = soldier.health - __qm_hurt(soldier, randNbr(4)-1, "fire")"#,
            1,
        ),
        (
            "qm_damage_fall_german",
            ENGINE,
            r"(player\.deployedTroops\[#player\.deployedTroops\])\.health = player\.deployedTroops\[#player\.deployedTroops\]\.health - randNbr\(25\)",
            r#"${1}.health = ${1}.health - __qm_hurt(${1}, randNbr(25), "fall")"#,
            1,
        ),
        (
            "qm_damage_fall",
            "includes/particlesSystem.lua",
            r"(player\.deployedTroops\[#player\.deployedTroops\])\.health = player\.deployedTroops\[#player\.deployedTroops\]\.health - randNbr\(25\)",
            r#"${1}.health = ${1}.health - __qm_hurt(${1}, randNbr(25), "fall")"#,
            1,
        ),
    ]
}

/// (id, file, pattern, payload, times) for each hook on a vehicle's damage. A refused hit ends
/// where it stands: no broken part, no wounded crew.
pub const VEHICLE_SITES: [(&str, &str, &str, &str, usize); 13] = [
    // An anti-tank round, or a blast that struck it. What breaks on it follows in the function.
    (
        "qm_vehicle_hit",
        VEHICLES,
        r"(target\.health = target\.health - dam)(\r?\n)",
        r#"local qmRefused dam, qmRefused = __qm_veh_hurt(target, dam, "hit", veh) if qmRefused then return end ${1}${2}"#,
        1,
    ),
    // A bullet on the hull: the game's rolls differ by armour, so what they took is asked about.
    (
        "qm_vehicle_shot_before",
        VEHICLES,
        r"(local foobar)(\r?\n)",
        "local qmHealth = target.health ${1}${2}",
        1,
    ),
    (
        "qm_vehicle_shot",
        VEHICLES,
        r"(end\r?\n\r?\n[ \t]*)(if\(target\.health <= 0 ?\) then)",
        "${1}if __qm_veh_shot(target, qmHealth, veh) then return end ${2}",
        1,
    ),
    (
        "qm_vehicle_autocannon",
        ENGINE,
        r"target\.health = target\.health - randNbr\(25\)",
        r#"target.health = target.health - __qm_veh_hurt(target, randNbr(25), "hit", veh)"#,
        1,
    ),
    (
        "qm_vehicle_at_rifle",
        ENGINE,
        r"(target\.health =  target\.health - dicer)",
        "dicer = __qm_veh_rifle(target, dicer, shooter) ${1}",
        1,
    ),
    (
        "qm_vehicle_blast_ends",
        ENGINE,
        r"(for ii, veh in ipairs\(player\.deployedVehicles\) do[ \t]*\r?\n)([ \t]*-- gib[ \t]*\r?\n)",
        "${1}    __qm_veh_blast(veh, player.explosions[#player.explosions])\n${2}",
        1,
    ),
    (
        "qm_vehicle_fragments",
        ENGINE,
        r"(local temp = math\.floor\(dam/10\))",
        r#"local qmRefused dam, qmRefused = __qm_veh_hurt(veh, dam, "blast", player.explosions[#player.explosions]) ${1}"#,
        1,
    ),
    (
        "qm_vehicle_fragments_crew",
        ENGINE,
        r"if\((veh\.armor == 1[^\r\n]*)\) then([ \t]*\r?\n[ \t]*--check for the driver)",
        "if((${1}) and not qmRefused) then${2}",
        1,
    ),
    // The game's own condition never gets here; a mod that corrects it does.
    (
        "qm_vehicle_blast_kill",
        ENGINE,
        r#"(_G\[veh\.tag\.\."Explo"\]\(veh, player\.explosions\[#player\.explosions\]\))([ \t]*\r?\n[ \t]*end[ \t]*\r?\n[ \t]*--panzer4Explo)"#,
        r#"if __qm_veh_kill(veh, "blast", player.explosions[#player.explosions]) then ${1} end${2}"#,
        1,
    ),
    (
        "qm_vehicle_goliath",
        ENGINE,
        r"(vehicle\.health = 0)([ \t]*\r?\n[ \t]*else)",
        r#"if __qm_veh_kill(vehicle, "shot", shooter) then ${1} end${2}"#,
        1,
    ),
    (
        "qm_vehicle_driver",
        ENGINE,
        r#"if\((vehicle\.driver > 0 and \(vehicle\.tag ~= "flakPanzer" and vehicle\.tag ~= "sdkfz222"\))\) then"#,
        "if(${1} and __qm_veh_crew(vehicle, shooter)) then",
        1,
    ),
    (
        "qm_vehicle_gunner",
        ENGINE,
        r"(elseif\(dice == 2\) then[ \t]*\r?\n[ \t]*)if\(vehicle\.gunner > 0\) then",
        "${1}if(vehicle.gunner > 0 and __qm_veh_crew(vehicle, shooter)) then",
        1,
    ),
    (
        "qm_vehicle_passenger",
        ENGINE,
        r"if\(#vehicle\.passengers > 0\) then([ \t]*\r?\n[ \t]*--  print)",
        "if(#vehicle.passengers > 0 and __qm_veh_crew(vehicle, shooter)) then${1}",
        1,
    ),
];

/// The hooks: a soldier's when a loaded mod lists `damage_hook`, a vehicle's when one lists
/// `vehicle_hits` or an active faction's vehicle or variant has `damage_from`.
pub fn build_damage_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    let lists = |f: &str| mods.iter().any(|m| m.features.contains(f));
    let sided = active.iter().any(|lf| {
        let f = &lf.faction;
        let of = |t: &qm_schema::faction::ResolvedVehicleTweak| t.damage_from.is_some();
        f.vehicles.iter().any(|v| of(&v.tweak)) || f.vehicle_variants.iter().any(|v| of(&v.tweak))
    });
    let mut out = Vec::new();
    let mut add = |reason: &str, list: &[(&str, &str, &str, &str, usize)]| {
        out.extend(list.iter().map(|(id, target, pattern, payload, times)| {
            regex_patch_times(id, reason, target, pattern, payload, *times)
        }));
    };
    if lists(DAMAGE_HOOK_FEATURE) {
        add(
            "QuarterMaster Damage: mods are asked about a soldier's wound",
            &sites(),
        );
    }
    if lists(VEHICLE_HITS_FEATURE) || sided {
        add(
            "QuarterMaster Damage: mods are asked about a hit on a vehicle",
            &VEHICLE_SITES,
        );
    }
    out
}
