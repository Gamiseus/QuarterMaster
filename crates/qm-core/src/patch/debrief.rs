//! Debrief lines: a mod's own lines on the screens after a battle. Hooks under the title of the
//! Campaign's won debrief (`menuPage == 4`, "MISSION SUCCESSFUL"), under the tip of its lost
//! screen (`menuPage == 5`), on Classic's end screen (`menuPage == 10`) and on Trench mode's
//! after-action screen (`includes/trenchDebrief.lua`, under the summary's button once the
//! battle's card is settled) call `__qm_debrief_draw` (`debrief_runtime.lua`), which draws what
//! `QM.Debrief` handlers return. Added when a loaded mod lists `debrief_lines`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::DEBRIEF_FEATURE;

/// (id, target, pattern, payload, times) for each hook.
pub const SITES: [(&str, &str, &str, &str, usize); 4] = [
    (
        "qm_debrief_won",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(255,255,255,uiFade\)\}, "MISSION SUCCESSFUL"\}, 0, 45, 1280, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("won") end"#,
        1,
    ),
    (
        "qm_debrief_lost",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(101, 24, 24,uiFade\)\}, tipText\}, 0, 400, 1280, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("lost") end"#,
        1,
    ),
    (
        "qm_debrief_classic",
        "includes/drawFiles.lua",
        r#"(\n[ \t]*)(love\.graphics\.printf\(\{\{love\.math\.colorFromBytes\(255,255,255,255\)\}, waveCountTxt\}, 50, 185, 1180, "center"\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("classic") end"#,
        1,
    ),
    (
        "qm_debrief_trench",
        "includes/trenchDebrief.lua",
        // (\x27 for the quotes: the launcher's message scan reads quoted text in raw strings too)
        r#"(\n[ \t]*)(UI\.button\(739,383,337,51,\x27RETURN TO TRENCH\x27,\x27gold\x27\))"#,
        r#"${1}${2}${1}if __qm_debrief_draw then __qm_debrief_draw("trench") end"#,
        1,
    ),
];

/// Whether a loaded mod asks for debrief lines.
pub fn wanted(mods: &[ModMeta]) -> bool {
    mods.iter().any(|m| m.features.contains(DEBRIEF_FEATURE))
}

/// The four hooks, when debrief lines are wanted.
pub fn build_debrief_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !wanted(mods) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Debrief: a mod's lines on the screens after a battle",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
