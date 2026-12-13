//! Buff numbers: QuarterMaster's own (`plates`, `morale_resist`, `bleed_resist`,
//! `wall_pass_bonus`, `block_front`, `morale_damage`, `ammo_bonus`, `max_ammo_bonus`), which
//! `buffs_runtime.lua` acts on. Most need no text patch (`QM.Buffs` wraps `moraleHit`,
//! `ribNoBleed`, `applyLoot`, `savedByCover` and the functions that fire); `plates` and
//! `block_front` need one hook in `soldierHit`, and `wall_pass_bonus` the ordnance wall hook.
//! Added when a loaded mod lists `buff_numbers` in `qm_features`, or an active faction's buff
//! uses the number.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::BUFF_NUMBERS_FEATURE;

/// (id, target, pattern, payload, times): a bullet's damage, once worked out and before it is
/// dealt, is stopped by a plate when `__qm_plate_stop` (buffs_runtime.lua) says so.
pub const PLATE_SITE: (&str, &str, &str, &str, usize) = (
    "qm_buffs_plates",
    "includes/urb_engine.lua",
    r"(\n[ \t]*)player\.deployedTroops\[idz\]\.damageDealt = player\.deployedTroops\[idz\]\.damageDealt \+ damage",
    "${1}if __qm_plate_stop(player.deployedTroops[tgt], player.deployedTroops[idz]) then damage = 0 end${1}player.deployedTroops[idz].damageDealt = player.deployedTroops[idz].damageDealt + damage",
    1,
);

/// Whether a loaded mod asks for the numbers, or an active faction's buffs use `stat`.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction], stat: &str) -> bool {
    mods.iter()
        .any(|m| m.features.contains(BUFF_NUMBERS_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .buffs
                .values()
                .any(|b| b.stats.contains_key(stat))
        })
}

/// The plate hook, when plates or a block from the front are wanted.
pub fn build_buff_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active, "plates") && !wanted(mods, active, "block_front") {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = PLATE_SITE;
    vec![regex_patch_times(
        id,
        "QuarterMaster Buffs: a plate stops a bullet before its damage",
        target,
        pattern,
        payload,
        times,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The plate hook matches the game's code once, inside soldierHit, before the damage is
    /// dealt and after the cover and veterancy checks.
    #[test]
    fn hook_fits_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [BUFF_NUMBERS_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_buff_patches(&[meta], &[]);
        assert_eq!(patches.len(), 1);
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let target = PLATE_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        let out = rope.to_string();
        let at = out
            .find("if __qm_plate_stop(player.deployedTroops[tgt], player.deployedTroops[idz]) then damage = 0 end")
            .expect("the hook");
        let start = out[..at]
            .rfind("function soldierHit(")
            .expect("in soldierHit");
        assert!(
            !out[start..at].contains("\nfunction "),
            "still inside soldierHit"
        );
        let body = &out[start..at];
        assert!(body.contains("savedByCover("), "after the cover check");
        assert!(
            body.contains("local damage = randNbr("),
            "after the damage roll"
        );
        assert!(
            out[at..].contains("player.deployedTroops[tgt].damageRecieved = player.deployedTroops[tgt].damageRecieved + damage"),
            "before the damage is taken"
        );
        assert!(build_buff_patches(&[ModMeta::default()], &[]).is_empty());
    }
}
