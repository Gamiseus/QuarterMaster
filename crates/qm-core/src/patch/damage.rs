//! `QM.Damage` in the game's code: every place Mud and Blood takes health from a soldier on the
//! field asks `__qm_hurt` (damage_runtime.lua) how much he takes, and the two that kill outright
//! ask `__qm_kill` whether they go ahead. Added when a loaded mod lists `damage_hook`.
//!
//! Left alone: a crew killed inside its vehicle (no soldier on the field), the clean-up after a
//! death (`gib`), soldiers taken off the map, and the training mode's halving.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::DAMAGE_HOOK_FEATURE;

const ENGINE: &str = "includes/urb_engine.lua";
const AI: &str = "includes/ai.lua";

/// (id, file, pattern, payload, times) for each hook. Where the damage is in a variable it is
/// changed there, so what the game does with it after (blood, the memorial) follows.
pub fn sites() -> [(
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    usize,
); 18] {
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
            r#"if\((\(randNbr\(100\) <= \(player\.diff \+ 1\) \* 10 and victim\.faction == "allied"\) or victim\.faction == "axis")\) then"#,
            r#"if((${1}) and __qm_kill(victim, "shot", player.deployedTroops[idz])) then"#,
            1,
        ),
        (
            "qm_damage_vehicle_gib",
            ENGINE,
            r#"(if randNbr\(100\) < damage/20 and victim\.dead == 0\s+and not \([^\r\n]*\)) then"#,
            r#"${1} and __qm_kill(victim, "vehicle_gun", player.deployedVehicles[idz]) then"#,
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
        // An air burst, with the attack bonus of the Campaign's ribbons.
        (
            "qm_damage_airburst",
            ENGINE,
            r"dude\.health = dude\.health - randNbr\(35\) - campaignAttackBonus\(dude\)",
            r#"dude.health = dude.health - __qm_hurt(dude, randNbr(35) + campaignAttackBonus(dude), "blast")"#,
            1,
        ),
        (
            "qm_damage_airburst_white",
            ENGINE,
            r"dude\.health = dude\.health - randNbr\(15\)",
            r#"dude.health = dude.health - __qm_hurt(dude, randNbr(15), "blast")"#,
            1,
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

/// The hooks, when a loaded mod lists `damage_hook`.
pub fn build_damage_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !mods
        .iter()
        .any(|m| m.features.contains(DAMAGE_HOOK_FEATURE))
    {
        return Vec::new();
    }
    sites()
        .into_iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Damage: mods are asked about a soldier's wound",
                target,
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
    use std::collections::BTreeMap;
    use std::path::Path;

    /// Each hook matches the game's code the times it should, and no place that takes health
    /// from a soldier is left without one but those the module's comment names.
    #[test]
    fn hooks_cover_the_games_wounds() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_damage_patches(&[ModMeta::default()]).is_empty());
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [DAMAGE_HOOK_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let mut files: BTreeMap<&str, String> = BTreeMap::new();
        for (p, (id, target, _, _, times)) in build_damage_patches(&[meta]).iter().zip(sites()) {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let text = files.entry(target).or_insert_with(|| {
                String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned()
            });
            let mut rope = crop::Rope::from(text.as_str());
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, times, "{id}: {:?}", entry.warnings);
            *text = rope.to_string();
        }
        let took = regex::Regex::new(
            r"(?m)^[^\r\n]*\b(dude|soldier|defender|man|player\.deployedTroops\[[^\]\r\n]+\])\.health = [\w.#\[\]]+\.health - [^\r\n]*",
        )
        .unwrap();
        for (file, text) in &files {
            for m in took.find_iter(text) {
                let line = m.as_str();
                // vehicleHit, which nothing calls.
                if line.contains("__qm_hurt") || line.contains("[tgt].health - randNbr(50)") {
                    continue;
                }
                panic!("{file}: no hook at {}", line.trim());
            }
        }
    }
}
