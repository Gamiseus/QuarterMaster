//! Objectives: the battle's XP is the game's `player.ui_xpTotal`, added to the player's
//! experience near the end of `postMissionAdmin`, after the game's own objective conditions
//! have multiplied it. One hook asks `__qm_objective_xp` (`objectives_runtime.lua`) for the
//! total just before it is added, so each met objective's reward and each failed one's fail
//! multiply it too. Added when a loaded mod lists `objectives`, or an active faction's
//! condition has an `objective`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::OBJECTIVES_FEATURE;

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 1] = [(
    "qm_objective_xp",
    "includes/urb_engine.lua",
    r"(\n[ \t]*)(player\.experience = player\.experience \+ player\.ui_xpTotal\s*\n[ \t]*-- check if player is promotoed)",
    "${1}if __qm_objective_xp then player.ui_xpTotal = __qm_objective_xp(player.ui_xpTotal) end${1}${2}",
    1,
)];

/// Whether a loaded mod asks for objectives, or an active faction's condition has one.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(OBJECTIVES_FEATURE))
        || active.iter().any(|lf| {
            lf.faction
                .conditions
                .values()
                .any(|c| c.objective.is_some())
        })
}

/// The XP hook, when objectives are wanted.
pub fn build_objective_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Objectives: a battle's XP is multiplied by its objectives",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// The hook matches the game's code once, in postMissionAdmin, after the game's own
    /// objective conditions and just before the XP is added.
    #[test]
    fn hook_fits_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [OBJECTIVES_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_objective_patches(&[meta], &[]);
        assert_eq!(patches.len(), 1);
        let target = SITES[0].1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        let out = rope.to_string();
        let admin = out.find("function postMissionAdmin()").unwrap();
        let hook = out
            .find("if __qm_objective_xp then player.ui_xpTotal = __qm_objective_xp(player.ui_xpTotal) end")
            .expect("the hook");
        let add = out[hook..]
            .find("player.experience = player.experience + player.ui_xpTotal")
            .map(|i| hook + i)
            .unwrap();
        assert!(
            admin < hook && add - hook < 200,
            "just before the XP is added"
        );
        for game in [
            "player.bcModLink > 0",
            "player.bcModEscort> 0",
            "player.bcModSupply> 0",
            "if(player.learning == 1)",
        ] {
            let at = out[admin..]
                .find(game)
                .map(|i| admin + i)
                .unwrap_or_else(|| panic!("{game}"));
            assert!(at < hook, "after the game's {game}");
        }
        assert!(build_objective_patches(&[ModMeta::default()], &[]).is_empty());
    }
}
