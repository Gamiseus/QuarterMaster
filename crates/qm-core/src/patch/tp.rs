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
