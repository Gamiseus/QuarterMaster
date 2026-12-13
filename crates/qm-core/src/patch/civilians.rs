//! Civilians (`[[civilians]]` in `qm.toml` and a faction, `QM.Civilians` in Lua): the one hook
//! `civilians_runtime.lua` needs in the game's code, where the game draws its animals. The
//! runtime moves them from the game's own `neutralsUpdate`, and hurts and scares them from the
//! game's shot and explosion functions, which it wraps. The hook is added only when a loaded mod
//! lists `civilians` in `qm_features` or an active faction has civilians.

use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The drawing hook: right before the game's loop over its animals (`player.neutrals`), once.
pub const CIVILIAN_SITE: (&str, &str, &str, &str, usize) = (
    "qm_civilians_draw",
    "includes/drawFiles.lua",
    r"(\r?\n)([ \t]*)(for i, soldier in ipairs\(player\.neutrals\) do)",
    "${1}${2}if __qm_civ_draw then __qm_civ_draw() end${1}${2}${3}",
    1,
);

/// The civilians' drawing hook, when a loaded mod lists `civilians` or an active faction has
/// `[[civilians]]`.
pub fn build_civilian_patches(mods: &[ModMeta], faction_civilians: bool) -> Vec<Patch> {
    if !faction_civilians
        && !mods.iter().any(|m| {
            m.features
                .contains(qm_schema::faction::vanilla::CIVILIANS_FEATURE)
        })
    {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = CIVILIAN_SITE;
    vec![crate::patch::faction::regex_patch_times(
        id,
        "QuarterMaster Civilians: civilians are drawn with the game's animals",
        target,
        pattern,
        payload,
        times,
    )]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(features: &[&str]) -> ModMeta {
        ModMeta {
            id: "example_mod".into(),
            features: features.iter().map(|f| f.to_string()).collect(),
            ..ModMeta::default()
        }
    }

    /// The drawing hook goes right before the game's animals are drawn, once.
    #[test]
    fn the_civilian_hook_fits_the_games_code() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_civilian_patches(&[meta(&[])], false).is_empty());
        assert_eq!(build_civilian_patches(&[meta(&[])], true).len(), 1);
        let patches = build_civilian_patches(&[meta(&["civilians"])], false);
        assert_eq!(patches.len(), 1);
        let target = CIVILIAN_SITE.1;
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
            .find("if __qm_civ_draw then __qm_civ_draw() end")
            .unwrap();
        let animals = out
            .find("for i, soldier in ipairs(player.neutrals) do")
            .unwrap();
        assert!(hook < animals && out[hook..animals].lines().count() == 2);
    }
}
