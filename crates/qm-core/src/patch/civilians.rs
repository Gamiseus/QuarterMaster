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
