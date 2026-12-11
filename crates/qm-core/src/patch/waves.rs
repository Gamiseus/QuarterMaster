//! Wave tables: Classic's waves are the game's `spawnMNB2Wave`, which `QM.Waves`
//! (`waves_runtime.lua`) wraps to add a table's soldiers and vehicles. For a table that takes
//! the place of the game's own (`mode = "replace"`), two hooks in it ask first: one before the
//! loop that spawns the wave's soldiers (`__qm_wave_troops`, the number of them), one before the
//! roll for its vehicles (`__qm_wave_vehicles`). A Campaign battle's enemy needs no hook (its
//! functions are wrapped whole). Added when a loaded mod lists `wave_tables`, or an active
//! faction has `[[waves]]`.

use crate::patch::faction::{regex_patch_times, LoadedFaction};
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::WAVES_FEATURE;

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 2] = [
    (
        "qm_wave_troops",
        "includes/mnb2.lua",
        r"(\n[ \t]*)(for o=1, nbr, 1 do\s*\n[ \t]*if\(position ~= nil\) then)",
        "${1}if __qm_wave_troops then nbr = __qm_wave_troops(nbr) end${1}${2}",
        1,
    ),
    (
        "qm_wave_vehicles",
        "includes/mnb2.lua",
        r"(\n[ \t]*)if \((randNbr\(100\) < \(player\.currentWave - 25\) or randNbr\(100\) < \(player\.logicalWaveCounter - 25\) or randNbr\(1000\) == 1)\) then",
        "${1}if (not __qm_wave_vehicles or __qm_wave_vehicles()) and (${2}) then",
        1,
    ),
];

/// Whether a loaded mod asks for wave tables, or an active faction has them.
pub fn wanted(mods: &[ModMeta], active: &[LoadedFaction]) -> bool {
    mods.iter().any(|m| m.features.contains(WAVES_FEATURE))
        || active.iter().any(|lf| !lf.faction.waves.is_empty())
}

/// The two hooks, when wave tables are wanted.
pub fn build_wave_patches(mods: &[ModMeta], active: &[LoadedFaction]) -> Vec<Patch> {
    if !wanted(mods, active) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Waves: a wave table can take the place of the game's soldiers or vehicles",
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

    /// Both hooks match the game's code once, in spawnMNB2Wave: the soldiers' loop and the
    /// vehicles' roll.
    #[test]
    fn hooks_fit_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [WAVES_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_wave_patches(&[meta], &[]);
        assert_eq!(patches.len(), 2);
        let target = SITES[0].1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        for p in &patches {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let entry = p.apply(target, &mut rope, Path::new("test")).unwrap();
            assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        }
        let out = rope.to_string();
        let wave = out.find("function spawnMNB2Wave()").unwrap();
        let next = out[wave + 10..]
            .find("\nfunction ")
            .map(|i| wave + 10 + i)
            .unwrap();
        let troops = out
            .find("if __qm_wave_troops then nbr = __qm_wave_troops(nbr) end")
            .expect("the soldiers' hook");
        let vehicles = out
            .find("if (not __qm_wave_vehicles or __qm_wave_vehicles()) and (randNbr(100) < (player.currentWave - 25)")
            .expect("the vehicles' hook");
        assert!(
            wave < troops && troops < vehicles && vehicles < next,
            "both in spawnMNB2Wave"
        );
        assert!(out[troops..vehicles].contains("spawnAxisTroops(position, randNbr(720))"));
        assert!(out[vehicles..next].contains("spawnTiger()"));
        assert!(build_wave_patches(&[ModMeta::default()], &[]).is_empty());
    }
}
