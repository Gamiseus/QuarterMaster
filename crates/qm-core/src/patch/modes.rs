//! Game modes of a mod's own: what `QM.Mode` (`modes_runtime.lua`) needs in the game's code. Its
//! save store takes a mode's file and keeps a mode's profile out of every other; the game's
//! options, pause menu and squad page know a mode's battle from the Campaign's; the far edge, the
//! retreat and the lost squad ask the battle's table; and the main menu hands over its cards.
//! Added when a loaded mod lists `game_modes`.

use crate::patch::faction::regex_patch_times;
use crate::patch::plan::ModMeta;
use crate::patch::Patch;
use qm_schema::faction::vanilla::GAME_MODES_FEATURE;

/// (id, target, pattern, payload, times) for each hook. (\x27 for the quotes in a pattern: the
/// launcher's message scan reads quoted text in raw strings too.)
pub const SITES: [(&str, &str, &str, &str, usize); 14] = [
    (
        "qm_modes_slots",
        "includes/profileStore.lua",
        r#"(local validSlots = \{[^}\n]*\})"#,
        r#"${1} setmetatable(validSlots, { __index = function(_, name) return __qm_mode_slot(name) end })"#,
        1,
    ),
    (
        "qm_modes_slot_of",
        "includes/profileStore.lua",
        r#"(if profile\.mazocore then slot="saveMazocore\.lua" end)"#,
        r#"${1} slot=__qm_mode_slot_of(profile,slot)"#,
        1,
    ),
    (
        "qm_modes_settings_owner",
        "includes/gameSettings.lua",
        r#"local owner=p\.mazocore and Mazocore\.returnProfile or p"#,
        r#"local owner=p.mazocore and Mazocore.returnProfile or __qm_mode_home(p)"#,
        1,
    ),
    (
        "qm_modes_settings_campaign",
        "includes/gameSettings.lua",
        r#"if p\.gameType~=0 or p\.mazocore then return end"#,
        r#"if p.gameType~=0 or p.mazocore or p.qmMode then return end"#,
        1,
    ),
    (
        "qm_modes_options",
        "includes/optionsMenu.lua",
        r#"live and \(player\.mazocore or player\.gameType==1\) and fieldGroups"#,
        r#"live and (player.mazocore or player.qmMode or player.gameType==1) and fieldGroups"#,
        1,
    ),
    (
        "qm_modes_pause",
        "includes/pauseMenu.lua",
        r#"(\n[ \t]*)(if player\.mazocore then return \x27MAZOCORE\x27)"#,
        r#"${1}if player.qmMode then return __qm_mode_pause() end${1}${2}"#,
        1,
    ),
    (
        "qm_modes_squad_back",
        "includes/squadMenu.lua",
        r#"Chrome\.back\(player\.mazocore and \x27BACK TO MAZOCORE\x27 or nil\)"#,
        r#"Chrome.back(player.mazocore and 'BACK TO MAZOCORE' or player.qmMode and 'BACK' or nil)"#,
        1,
    ),
    (
        "qm_modes_far_edge",
        "includes/urb_engine.lua",
        r#"player\.deployedTroops\[i\]\.x > player\.endLine and player\.gameType == 0 and not Mazocore\.active\(player\)"#,
        r#"player.deployedTroops[i].x > player.endLine and player.gameType == 0 and not Mazocore.active(player) and not __qm_mode_off("far_edge")"#,
        1,
    ),
    (
        "qm_modes_retreat",
        "includes/urb_engine.lua",
        r#"player\.deployedTroops\[i\]\.x < 300 and player\.gameType == 0"#,
        r#"player.deployedTroops[i].x < 300 and player.gameType == 0 and not __qm_mode_off("retreat")"#,
        1,
    ),
    (
        "qm_modes_squad_lost",
        "includes/urb_engine.lua",
        r#"\(player\.gameType ~= 1 and squadSize\(\) <= 0\)"#,
        r#"(player.gameType ~= 1 and squadSize() <= 0 and not __qm_mode_off("squad_lost"))"#,
        1,
    ),
    (
        "qm_modes_cards",
        "includes/mainMenu.lua",
        r#"(\n)(local rows = \{tools,modes,footer\})"#,
        r#"${1}${2} __qm_mode_cards(modes)"#,
        1,
    ),
    (
        "qm_modes_card_title",
        "includes/mainMenu.lua",
        r#"text\(t\.title,x\+18,base,w-56,font\(38\)"#,
        r#"text(t.title,x+18,base,w-56,font(t.qmSize or 38)"#,
        1,
    ),
    (
        "qm_modes_card_text",
        "includes/mainMenu.lua",
        r#"text\(t\.sub,x\+19,base\+54,w-24,font\(16,true\)"#,
        r#"text(t.sub,x+19,base+54,w-24,font(t.qmSub or 16,true)"#,
        1,
    ),
    (
        "qm_modes_card_word",
        "includes/mainMenu.lua",
        r#"(\n[ \t]*)(local base=y\+h-95-math\.floor\(light\*4\))"#,
        r#"${1}__qm_mode_word(t)${1}${2}"#,
        1,
    ),
];

/// Whether a loaded mod has game modes.
pub fn wanted(mods: &[ModMeta]) -> bool {
    mods.iter().any(|m| m.features.contains(GAME_MODES_FEATURE))
}

/// The hooks, when a mod has game modes.
pub fn build_mode_patches(mods: &[ModMeta]) -> Vec<Patch> {
    if !wanted(mods) {
        return Vec::new();
    }
    SITES
        .iter()
        .map(|(id, target, pattern, payload, times)| {
            regex_patch_times(
                id,
                "QuarterMaster Modes: a mod's game mode, its save and its battles",
                target,
                pattern,
                payload,
                *times,
            )
        })
        .collect()
}
