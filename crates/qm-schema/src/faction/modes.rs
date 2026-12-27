//! `[[game_modes]]` in `qm.toml`: a mod's own game modes, their cards and the battles they start.
//! `QM.Mode` (`modes_runtime.lua`) reads them.

use crate::faction::vanilla;
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Where a mode's card is: on the main menu, only on the Mods page, or in place of a card of the
/// game's.
pub const CARDS: &[&str] = &["main", "mods", "campaign", "classic", "mazocore", "trench"];

/// The classes a soldier of a squad can have (the game's `spec`).
const CLASSES: &[&str] = &[
    "rifle", "light", "gunner", "medic", "comms", "officer", "engy", "scout", "sniper", "commando",
    "sapper", "intel",
];

/// One entry of `[[game_modes]]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct GameModeDef {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub card: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub settings: Option<Settings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub battle: Option<BattleDef>,
}

/// `settings`: the mod's options, or one submenu of them.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Settings {
    On(bool),
    Submenu(String),
}

/// `[game_modes.battle]`: the keys of a battle.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BattleDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub map: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seed: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub conditions: Option<Conditions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enemies: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_attacks: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub far_edge: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retreat: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad_lost: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub squad: Option<Squad>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experience: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<toml::Table>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Conditions {
    Word(String),
    These(Vec<String>),
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Squad {
    Word(String),
    These(Vec<Soldier>),
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Soldier {
    Class(String),
    Keys(SoldierDef),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SoldierDef {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub xp: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

/// What a mod has beside the table: the keys of its `[map_types]` and `[conditions]`, and whether a
/// file is in it.
pub struct Around<'a> {
    pub map_types: &'a [String],
    pub conditions: &'a [String],
    pub exists: &'a dyn Fn(&str) -> bool,
}

/// `[[game_modes]]`, checked, with `label` before each message.
pub fn check_game_modes(
    label: &str,
    list: &[GameModeDef],
    around: &Around<'_>,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let mut seen = BTreeSet::new();
    for (i, m) in list.iter().enumerate() {
        let at = format!("{label}[{i}]");
        let mut error = |text: String| diags.push(ManifestDiagnostic::error(text));
        let good = !m.id.is_empty()
            && m.id
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        if !good {
            error(format!(
                "{at}.id: lowercase letters, digits, _ and -, not \"{}\". Lua reads it as \"<mod id>:{}\".",
                m.id, m.id
            ));
        }
        if !seen.insert(m.id.as_str()) {
            error(format!("{at}.id: \"{}\" is there twice.", m.id));
        }
        if let Some(card) = m.card.as_ref().filter(|c| !CARDS.contains(&c.as_str())) {
            error(format!(
                "{at}.card: one of {}, not \"{card}\".",
                CARDS.join(", ")
            ));
        }
        if let Some(image) = m
            .image
            .as_ref()
            .filter(|i| crate::faction::icon_is_file(i) && !(around.exists)(i))
        {
            error(format!("{at}.image: there is no file {image} in the mod."));
        }
        for (key, v) in [("length", m.length), ("days", m.days)] {
            if v.is_some_and(|v| !(1..=3330).contains(&v)) {
                error(format!("{at}.{key}: a whole number from 1 to 3330."));
            }
        }
        if let (Some(length), Some(days)) = (m.length, m.days) {
            if days < length {
                error(format!(
                    "{at}.days: {length} battles take at least {length} days, so with {days} the run can't be won."
                ));
            }
        }
        if let Some(b) = &m.battle {
            check_battle(&format!("{at}.battle"), b, around, diags);
        }
        if m.name.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: no name, so its card says \"{}\".",
                m.id
            )));
        }
    }
}

fn check_battle(at: &str, b: &BattleDef, around: &Around<'_>, diags: &mut Vec<ManifestDiagnostic>) {
    let mut error = |text: String| diags.push(ManifestDiagnostic::error(text));
    // Another mod's map type or condition ("other_mod:town") can't be looked up here.
    let builder = |map: &str| vanilla::MAP_BUILDERS.iter().any(|b| b.0 == map);
    if let Some(map) = &b.map {
        if !map.contains(':') && !builder(map) && !around.map_types.iter().any(|k| k == map) {
            error(format!(
                "{at}.map: \"{map}\" is no key of [map_types] and none of the game's builders ({}).",
                vanilla::MAP_BUILDERS
                    .iter()
                    .map(|b| b.0)
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
    }
    if b.height.is_some() && b.map.as_ref().is_none_or(|m| builder(m)) {
        error(format!(
            "{at}.height: only a map type can be taller than the game's 720; name one in map."
        ));
    }
    for (key, v, low, high) in [
        ("step", b.step, 2, 333),
        ("length", b.length, 2000, 60000),
        ("height", b.height, 720, 4320),
        ("seed", b.seed, 1, 2_147_483_646),
    ] {
        if v.is_some_and(|v| !(low..=high).contains(&v)) {
            error(format!("{at}.{key}: a whole number from {low} to {high}."));
        }
    }
    match &b.conditions {
        Some(Conditions::Word(w)) if w != "draw" => error(format!(
            "{at}.conditions: a list of conditions, or \"draw\" for the game's draw, not \"{w}\"."
        )),
        Some(Conditions::These(list)) => {
            if list.len() > 3 {
                error(format!("{at}.conditions: a battle has at most three."));
            }
            for c in list {
                if !c.contains(':')
                    && !vanilla::GAME_CONDITIONS.contains(&c.as_str())
                    && !around.conditions.iter().any(|k| k == c)
                {
                    error(format!(
                        "{at}.conditions: \"{c}\" is none of the game's conditions (rainy_day, night_op ...) and no key of [conditions]; another mod's is \"<mod id>:{c}\"."
                    ));
                }
            }
        }
        _ => {}
    }
    match &b.squad {
        Some(Squad::Word(w)) if w != "game" && w != "none" => error(format!(
            "{at}.squad: \"game\", \"none\" or a list of soldiers, not \"{w}\"."
        )),
        Some(Squad::These(list)) => {
            for (i, s) in list.iter().enumerate() {
                let class = match s {
                    Soldier::Class(c) => Some(c),
                    Soldier::Keys(k) => k.class.as_ref(),
                };
                if let Some(c) = class.filter(|c| !CLASSES.contains(&c.as_str())) {
                    error(format!(
                        "{at}.squad[{i}]: \"{c}\" is not a class: one of {}.",
                        CLASSES.join(", ")
                    ));
                }
            }
        }
        _ => {}
    }
}

/// The JSON Schema of `[[game_modes]]`.
pub fn game_modes_schema() -> serde_json::Value {
    let flag = |what: &str| serde_json::json!({ "type": "boolean", "description": what });
    serde_json::json!({
        "type": "array",
        "description": "Game modes of the mod's own: a card on the main menu, a save apart from the player's, and battles started from a table. What a mode does beyond that is Lua's (QM.Mode). Needs \"game_modes\" in qm_features. See the modding wiki's Making a game mode page: https://gamiseus.github.io/wiki/making-a-game-mode/",
        "items": {
            "type": "object",
            "additionalProperties": false,
            "required": ["id"],
            "properties": {
                "id": { "type": "string", "pattern": "^[a-z0-9_-]+$", "description": "Its key. In Lua, in QM.Mode.name() and in a where block's modes it is \"<mod id>:<id>\"." },
                "name": { "type": "string", "description": "The name on its card, its page and the pause menu." },
                "text": { "type": "string", "description": "The line under the name on its card." },
                "about": { "type": "string", "description": "The text on its page (text unless set)." },
                "image": { "type": "string", "description": "An image file in the mod, for the card and the page, or an image's name in the game." },
                "card": { "enum": CARDS, "description": "Where its card is: main (the default, beside the game's four), mods (only on the Mods page), or campaign, classic, mazocore or trench, in place of that one, which is then on the Mods page. Every mode is on the Mods page as well." },
                "length": { "type": "integer", "minimum": 1, "maximum": 3330, "description": "Battles to win a run. Without it a run has no end but the mod's." },
                "days": { "type": "integer", "minimum": 1, "maximum": 3330, "description": "Days a run has: each battle takes one, won or lost. Without it a run is never lost." },
                "settings": { "description": "A button to the mod's options (config.toml) on the mode's page: true, or the id of a submenu of them.", "oneOf": [{ "type": "boolean" }, { "type": "string" }] },
                "battle": {
                    "type": "object",
                    "additionalProperties": false,
                    "description": "The keys of each of its battles. QM.Mode.start's go over them.",
                    "properties": {
                        "map": { "type": "string", "description": "A key of [map_types] (\"<mod id>:<key>\" for another mod's) or one of the game's map builders. Unset: the builder of the battle's step." },
                        "seed": { "type": "integer", "minimum": 1, "maximum": 2147483646, "description": "The same map each time. Unset: another one each battle." },
                        "step": { "type": "integer", "minimum": 2, "maximum": 333, "description": "The Campaign battle it is like: the enemy's soldiers and weapons, the ground, the season. Unset: the run's battle, spread over the Campaign by length." },
                        "length": { "type": "integer", "minimum": 2000, "maximum": 60000, "description": "The map's length in pixels, to the far edge (12600, or the map type's)." },
                        "height": { "type": "integer", "minimum": 720, "maximum": 4320, "description": "The map's height in pixels (the map type's). Needs a map type, and \"tall_maps\" in qm_features." },
                        "conditions": { "description": "Its battle conditions, these and no others, three at most: the game's by name, this file's by key, another mod's as \"<mod id>:<key>\". \"draw\": the game draws three. Unset: none.", "oneOf": [{ "const": "draw" }, { "type": "array", "items": { "type": "string" }, "maxItems": 3 }] },
                        "enemies": flag("false: the game puts no soldiers and guns of the enemy's on the map. Those of a map type, and [[waves]] whose where names the mode, still come."),
                        "counter_attacks": flag("false: the enemy sends no counter-attack when the squad stands still."),
                        "far_edge": flag("false: the squad does not win by reaching the far edge."),
                        "retreat": flag("false: the squad does not leave by going back behind the start line."),
                        "squad_lost": flag("false: the battle goes on when nobody of the squad is left standing."),
                        "squad": { "description": "\"game\" (the default): six men, who stay with the mode from battle to battle, the dead replaced, as in the Campaign. \"none\": nobody. Or a list: a class, or a table.", "oneOf": [{ "enum": ["game", "none"] }, { "type": "array", "items": { "oneOf": [{ "enum": CLASSES }, { "type": "object", "additionalProperties": false, "properties": { "class": { "enum": CLASSES }, "name": { "type": "string" }, "weapon": { "type": "string", "description": "A weapon tag (the class's unless set)." }, "xp": { "type": "number", "minimum": 0, "description": "Experience he comes with, and its promotions." }, "x": { "type": "number" }, "y": { "type": "number" } } }] } }] },
                        "experience": flag("false: soldiers and commander gain no experience and no promotions."),
                        "data": { "type": "object", "description": "Anything the mod wants with the battle: it comes back with QM.Mode.battle() and in the result." }
                    }
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct File {
        game_modes: Vec<GameModeDef>,
    }

    fn check(text: &str) -> Vec<String> {
        let file: File = toml::from_str(text).unwrap();
        let mut diags = Vec::new();
        let types = ["crossroads".to_string()];
        let conditions = ["fog".to_string()];
        let around = Around {
            map_types: &types,
            conditions: &conditions,
            exists: &|f| f == "art/card.png",
        };
        check_game_modes("game_modes", &file.game_modes, &around, &mut diags);
        diags.into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn a_whole_mode_is_fine() {
        let d = check(
            r#"
[[game_modes]]
id = "holdout"
name = "Holdout"
text = "Hold the crossroads."
image = "art/card.png"
card = "classic"
length = 5
days = 8
settings = "holdout"
[game_modes.battle]
map = "crossroads"
height = 1440
conditions = ["rainy_day", "fog", "other_mod:ice"]
enemies = false
squad = ["medic", { class = "gunner", name = "Doyle", x = 600, y = 300 }]
data = { stage = 1 }
"#,
        );
        assert!(d.is_empty(), "{d:?}");
    }
}
