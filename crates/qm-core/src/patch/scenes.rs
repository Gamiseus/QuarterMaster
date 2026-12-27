//! Scenes (`QM.Scenes`, `[scenes]`) in the game's code. A scene's map is drawn and moved by the
//! battle's own code (`scenes_map_runtime.lua` wraps its functions), so two things need a place
//! inside them: `drawState0` stops before the battle's bar, and the pause menu's words, which are
//! local to it, name the scene in place of a battle. Added when a loaded mod lists `scenes`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::SCENES_FEATURE;

/// (id, file, pattern, payload, times) for each hook.
pub const SITES: &[(&str, &str, &str, &str, usize)] = &[
    (
        "qm_scenes_bar",
        "includes/drawFiles.lua",
        r"(?m)^([ \t]*-- icons\r?\n)([ \t]*if\(showFaces == 1 and player\.gameType ~= 1\) then)",
        "${1}  if __qm_scene_bare() then return end\n${2}",
        1,
    ),
    (
        "qm_scenes_pause",
        "includes/pauseMenu.lua",
        r"return player\.gameType==1 and (\x27CLASSIC\x27)",
        "return __qm_scene_name() or player.gameType==1 and ${1}",
        1,
    ),
    (
        "qm_scenes_resume",
        "includes/pauseMenu.lua",
        r"add\(\x27pause_resume\x27,(\x27RESUME\x20BATTLE\x27)",
        "add('pause_resume',__qm_scene_name() and 'GO ON' or ${1}",
        1,
    ),
    (
        "qm_scenes_resume_key",
        "includes/pauseMenu.lua",
        r"or (\x27ESC    Resume\x20battle\x27)\)",
        "or __qm_scene_name() and 'ESC    Go on' or ${1})",
        1,
    ),
];

/// The hooks, when a loaded mod lists `scenes`.
pub fn build_scene_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !mods.iter().any(|m| m.features.contains(SCENES_FEATURE)) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Scenes: a scene's map without the battle's bar",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
