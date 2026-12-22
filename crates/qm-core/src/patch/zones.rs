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

#[cfg(test)]
mod tests {
    use super::*;

    /// The hook goes in once, after the trees, with the wrap round the top particles' loop beside
    /// it, and only for a mod that lists zones.
    #[test]
    fn the_zone_hook_fits_the_games_code() {
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        assert!(build_zone_patches(&[ModMeta::default()]).is_empty());
        let meta = ModMeta {
            id: "example_mod".into(),
            features: ["zones", "particles"].map(String::from).into(),
            ..ModMeta::default()
        };
        let mods = [meta];
        let mut patches = crate::patch::layers::build_layer_patches(&mods);
        patches.extend(build_zone_patches(&mods));
        let target = ZONE_SITE.1;
        let text = String::from_utf8_lossy(&std::fs::read(base.join(target)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        for p in &patches {
            let Patch::Regex(p) = p else {
                panic!("a regex patch")
            };
            let entry = p
                .apply(target, &mut rope, std::path::Path::new("test"))
                .unwrap();
            assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        }
        let out = rope.to_string();
        let hook = out
            .find("if __qm_zones_draw then __qm_zones_draw() end")
            .unwrap();
        let trees = out.find("for n=1, #player.forest, 1 do").unwrap();
        assert!(trees < hook && hook < out.find("__qm_layer(\"top_particles\"").unwrap());
    }
}
