//! Zones (`QM.Zones`, a map type's `zone`): the one hook `zones_runtime.lua` needs in the
//! game's code, where each zone's edge and name are drawn over the map. Added only when a
//! loaded mod lists `zones` in `qm_features`.

use crate::patch::plan::ModMeta;
use crate::patch::Patch;

/// The drawing hook: after the roofs and trees, so a zone's name shows over a house in its corner,
/// right before the top particles, once.
pub const ZONE_SITE: (&str, &str, &str, &str, usize) = (
    "qm_zones_draw",
    "includes/drawFiles.lua",
    r"(\r?\n)([ \t]*)(if\(#player\.topParticles > 0\) then)",
    "${1}${2}if __qm_zones_draw then __qm_zones_draw() end${1}${2}${3}",
    1,
);

pub fn build_zone_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !mods.iter().any(|m| {
        m.features
            .contains(qm_schema::faction::vanilla::ZONES_FEATURE)
    }) {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = ZONE_SITE;
    vec![crate::patch::faction::regex_patch_times(
        id,
        "QuarterMaster Zones: zones are drawn on the map",
        target,
        pattern,
        payload,
        times,
    )]
}
