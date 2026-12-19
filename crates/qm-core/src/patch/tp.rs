//! Classic's TP cap (`QM.TP.cap`, `resources_runtime.lua`): the game's `giveTp` starts its cap
//! at 20 before ribbons add to it; the hook reads `__qm_tp_cap` there instead, the game's 20
//! when no mod set one. Added when a loaded mod lists `tp_cap`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::TP_CAP_FEATURE;

/// (id, target, pattern, payload, times).
pub const SITE: (&str, &str, &str, &str, usize) = (
    "qm_tp_cap",
    "includes/mnb2.lua",
    r#"(?m)^([ \t]*)tpMax = 20([ \t]*\r?)$"#,
    r#"${1}tpMax = __qm_tp_cap or 20${2}"#,
    1,
);

/// Whether a loaded mod asks for the hook.
pub fn wanted(mods: &[ModMeta]) -> bool {
    mods.iter().any(|m| m.features.contains(TP_CAP_FEATURE))
}

/// The hook, when a mod wants it.
pub fn build_tp_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !wanted(mods) {
        return Vec::new();
    }
    let (id, target, pattern, payload, times) = SITE;
    vec![regex_patch_times(
        id,
        "QuarterMaster TP: Classic's TP cap",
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

    /// The hook matches the game's code once, inside giveTp, before the ribbons add to the cap.
    #[test]
    fn hook_fits_the_games_code() {
        let base = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let meta = ModMeta {
            id: "example_mod".into(),
            features: [TP_CAP_FEATURE.to_string()].into_iter().collect(),
            ..ModMeta::default()
        };
        let patches = build_tp_patches(&[meta]);
        assert_eq!(patches.len(), 1);
        let text = String::from_utf8_lossy(&std::fs::read(base.join(SITE.1)).unwrap()).into_owned();
        let mut rope = crop::Rope::from(text.as_str());
        let Patch::Regex(p) = &patches[0] else {
            panic!("a regex patch")
        };
        let entry = p.apply(SITE.1, &mut rope, Path::new("test")).unwrap();
        assert_eq!(entry.matched_count, 1, "{:?}", entry.warnings);
        let out = rope.to_string();
        let func = out.find("function giveTp(nbr)").unwrap();
        let hook = out.find("tpMax = __qm_tp_cap or 20").unwrap();
        let ribbon = out.find("tpMax = tpMax + 1").unwrap();
        assert!(
            func < hook && hook < ribbon,
            "in giveTp, before the ribbons"
        );
        assert!(build_tp_patches(&[ModMeta::default()]).is_empty());
    }
}
