//! The battle's screen (`QM.Hud`, `[hud]`): the hooks `hud_runtime.lua` needs in the game's code.
//! What the game draws in functions of its own is wrapped there; these are its pieces inside
//! longer ones, the list of buttons before the game looks at the pointer, and the keys of the
//! faces. Added when a loaded mod lists `hud` in `qm_features`, with the camera's hooks
//! (`camera.rs`), which place the drawing.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::HUD_FEATURE;

const DRAW: &str = "includes/drawFiles.lua";

/// (id, file, pattern, payload, times) for each hook.
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_hud_faces",
        DRAW,
        r"(for i, soldier in ipairs\()(player\.deployedTroops)(\) do\r?\n[ \t]*if\(soldier\.playerControlled == 1\) then\r?\n[ \t]*peeps = peeps \+ 1)",
        "${1}__qm_hud_off.faces and {} or ${2}${3}",
        1,
    ),
    (
        "qm_hud_faces_tip",
        DRAW,
        r"(player\.rank < 2 and )(player\.dragTipTimer > 0 then)",
        "${1}not __qm_hud_off.faces and ${2}",
        1,
    ),
    (
        "qm_hud_abilities",
        DRAW,
        r"(local skillCount = 1\r?\n[ \t]*for i, skill in ipairs\()(player\.skill)\)",
        "${1}__qm_hud_off.abilities and {} or ${2})",
        1,
    ),
    // The corners' difficulty, and the sector and attempt after them.
    (
        "qm_hud_difficulty",
        DRAW,
        r#"(love\.graphics\.draw\(_G\["iconDiff"\.\.\(player\.diff\)\], player\.screenx\+13[\s\S]*?\r?\n)([ \t]*if not Mazocore\.active\(player\))( then\r?\n[ \t]*love\.graphics\.printf\([^\n]*sectorTell2\(\))"#,
        "if not __qm_hud_off.difficulty then ${1}end ${2} and not __qm_hud_off.progress${3}",
        1,
    ),
    (
        "qm_hud_version",
        DRAW,
        r"(love\.graphics\.draw\(mnbx, 1201\+[\s\S]*?love\.graphics\.draw\(mnb, 1200\+[^\n]*\))",
        "if not __qm_hud_off.version then ${1} end",
        1,
    ),
    (
        "qm_hud_buttons",
        "includes/urb_engine.lua",
        r"(-{20,}[ \t]*\r?\n[ \t]*-- mouse over code[^\n]*\n[ \t]*)(activeButton = 0)",
        "${1}__qm_hud_buttons() ${2}",
        1,
    ),
    (
        "qm_hud_keys",
        "main.lua",
        r#"(?m)^([ \t]*if\(key == "[1-7]")\) then"#,
        "${1} and __qm_hud_keys()) then",
        7,
    ),
];

pub fn build_hud_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !mods.iter().any(|m| m.features.contains(HUD_FEATURE)) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Hud: the battle's screen",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
