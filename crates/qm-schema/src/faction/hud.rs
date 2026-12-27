//! `[hud]` in a mod's `qm.toml`: the battle's screen. The game's pieces it hides, the lines over
//! soldiers it drops, and buttons of its own; `QM.Hud` reads it.

use crate::faction::campaign::{resolve_where, Where};
use crate::faction::vanilla;
use crate::manifest::{DiagnosticSeverity, ManifestDiagnostic};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The game's pieces that can be hidden, as `hud_runtime.lua` has them.
pub const PIECES: &[&str] = &[
    "faces",
    "columns",
    "abilities",
    "minimap",
    "progress",
    "difficulty",
    "version",
    "soldier_card",
    "vehicle_card",
];

/// The game's lines with a name; any other text is looked for in the line.
pub const LINES: &[&str] = &["all", "obstructed", "jam", "bleeding"];

const ALIGN: &[&str] = &["left", "right", "center"];
const TARGETS: &[&str] = &["spot", "soldier", "vehicle"];
const SIDES: &[&str] = &["allied", "axis", "any"];
const EXCEPT: &[&str] = &["selected", "squad"];

/// `[hud]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct HudDef {
    /// Where all of it holds.
    #[serde(rename = "where")]
    pub place: Option<Where>,
    #[serde(default)]
    pub hide: Vec<String>,
    pub lines: Option<LinesDef>,
    #[serde(default)]
    pub rows: BTreeMap<String, RowDef>,
    #[serde(default)]
    pub buttons: Vec<ButtonDef>,
}

/// `[hud.lines]`: the game's lines over soldiers that are not shown.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct LinesDef {
    pub hide: Vec<String>,
    /// Whose lines still show.
    pub except: Option<String>,
}

/// `[hud.rows.<name>]`: a place for buttons.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RowDef {
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub width: Option<f64>,
    pub align: Option<String>,
    pub size: Option<Size>,
    pub gap: Option<f64>,
}

/// A side of a square, or `[width, height]`.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Size {
    Square(f64),
    Box([f64; 2]),
}

/// `[[hud.buttons]]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ButtonDef {
    pub id: String,
    pub icon: Option<String>,
    pub label: Option<String>,
    pub name: Option<String>,
    pub text: Option<String>,
    #[serde(default)]
    pub rows: Vec<[String; 2]>,
    pub row: Option<String>,
    pub menu: Option<String>,
    pub opens: Option<String>,
    pub order: Option<f64>,
    pub key: Option<String>,
    pub cost: Option<BTreeMap<String, f64>>,
    pub cooldown: Option<f64>,
    pub uses: Option<i64>,
    /// A word, or a [`TargetDef`].
    pub target: Option<toml::Value>,
    pub ability: Option<String>,
    pub event: Option<String>,
    pub sound: Option<String>,
    #[serde(rename = "where")]
    pub place: Option<Where>,
}

/// `target = { kind, side, reach, radius }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TargetDef {
    pub kind: String,
    pub side: Option<String>,
    pub reach: Option<f64>,
    pub radius: Option<f64>,
}

/// Checks `[hud]`. `abilities` are the keys of the file's `[abilities]`. False with an error.
pub fn check_hud(
    hud: &HudDef,
    abilities: &BTreeSet<String>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let from = diags.len();
    let mut say = Vec::new();
    let mut err = |m: String| say.push(ManifestDiagnostic::error(m));
    let one_of = |at: &str, v: &Option<String>, known: &[&str]| {
        v.as_ref()
            .filter(|v| !known.contains(&v.as_str()))
            .map(|v| format!("{at}: \"{v}\" is not one of {}.", known.join(", ")))
    };
    let above = |at: String, v: Option<f64>, least: f64| {
        v.filter(|v| !v.is_finite() || *v < least)
            .map(|v| format!("{at}: a number of {least} or more, not {v}."))
    };
    for p in &hud.hide {
        if !PIECES.contains(&p.as_str()) {
            err(format!(
                "hud.hide: \"{p}\" is not a piece of the game's: {}.",
                PIECES.join(", ")
            ));
        }
    }
    if let Some(l) = &hud.lines {
        if l.hide.is_empty() {
            err(format!(
                "hud.lines.hide names no lines: {}, or words of a line.",
                LINES.join(", ")
            ));
        }
        one_of("hud.lines.except", &l.except, EXCEPT).map(&mut err);
    }
    for (name, r) in &hud.rows {
        let at = format!("hud.rows.{name}");
        one_of(&format!("{at}.align"), &r.align, ALIGN).map(&mut err);
        above(format!("{at}.width"), r.width, 1.0).map(&mut err);
        above(format!("{at}.gap"), r.gap, 0.0).map(&mut err);
        let sides = match r.size {
            Some(Size::Square(a)) => vec![a],
            Some(Size::Box(b)) => b.to_vec(),
            None => Vec::new(),
        };
        for v in sides {
            above(format!("{at}.size"), Some(v), 8.0).map(&mut err);
        }
    }
    let mut ids = BTreeSet::new();
    for b in &hud.buttons {
        let at = format!("hud.buttons.{}", b.id);
        if b.id.is_empty()
            || !b
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            err(format!(
                "hud.buttons: an id has only letters, digits, _ and -, not \"{}\"; the mod's own goes before it by itself.",
                b.id
            ));
        }
        if !ids.insert(b.id.clone()) {
            err(format!("{at}: there are two buttons with this id."));
        }
        above(format!("{at}.cooldown"), b.cooldown, 0.0).map(&mut err);
        if b.uses.is_some_and(|u| u < 1) {
            err(format!("{at}.uses: a whole number of 1 or more."));
        }
        for (name, n) in b.cost.iter().flatten() {
            if name == "tp" && (!n.is_finite() || *n <= 0.0) {
                err(format!("{at}.cost.tp: an amount more than 0."));
            }
        }
        if let Some(a) = &b.ability {
            if vanilla::game_ability(a).is_some() {
                err(format!(
                    "{at}.ability: {a} is one of the game's, which only work from its cards. Name one of [abilities] with an ordnance, vehicle, buff or another effect of its own."
                ));
            } else if !a.contains(':') && !abilities.contains(a) {
                err(format!(
                    "{at}.ability: there is no [abilities.{a}] in this file. Another mod's is \"<mod id>:{a}\"."
                ));
            }
        }
        match &b.target {
            None => {}
            Some(toml::Value::String(kind)) => {
                one_of(&format!("{at}.target"), &Some(kind.clone()), TARGETS).map(&mut err);
            }
            Some(v) => match v.clone().try_into::<TargetDef>() {
                Ok(t) => {
                    one_of(&format!("{at}.target.kind"), &Some(t.kind), TARGETS).map(&mut err);
                    one_of(&format!("{at}.target.side"), &t.side, SIDES).map(&mut err);
                    above(format!("{at}.target.reach"), t.reach, 1.0).map(&mut err);
                    above(format!("{at}.target.radius"), t.radius, 1.0).map(&mut err);
                }
                Err(e) => err(format!("{at}.target: {}", e.to_string().trim_end())),
            },
        }
    }
    diags.append(&mut say);
    // Names that lead nowhere in this file: another mod's have a colon.
    let own = |n: &Option<String>| n.clone().filter(|n| !n.contains(':'));
    for b in &hud.buttons {
        let at = format!("hud.buttons.{}", b.id);
        if let Some(m) = own(&b.opens) {
            if !hud.buttons.iter().any(|o| o.menu.as_ref() == Some(&m)) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.opens: no button of this file has menu = \"{m}\", so it opens an empty menu unless the Lua adds some."
                )));
            }
        }
        if let Some(m) = own(&b.menu) {
            if !hud.buttons.iter().any(|o| o.opens.as_ref() == Some(&m)) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.menu: no button of this file has opens = \"{m}\", so it is never seen unless the Lua opens the menu."
                )));
            }
        }
        if let Some(r) = own(&b.row).filter(|r| r != "main" && !hud.rows.contains_key(r)) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}.row: there is no [hud.rows.{r}], so it stands where \"main\" does."
            )));
        }
        if b.icon.is_none() && b.label.is_none() && b.name.is_none() && b.ability.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at} has no icon, label or name: an empty box."
            )));
        }
        if let Some(w) = &b.place {
            resolve_where(&format!("{at}.where"), w, diags);
        }
    }
    if let Some(w) = &hud.place {
        resolve_where("hud.where", w, diags);
    }
    !diags[from..]
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error)
}

/// The JSON Schema of `[hud]`; `where_block` is the manifest's.
pub fn hud_schema(where_block: serde_json::Value) -> serde_json::Value {
    let text = |d: &str| serde_json::json!({ "type": "string", "description": d });
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "description": "The battle's screen, for any mod: pieces of the game's interface hidden, its lines over soldiers dropped, and buttons of the mod's own with prices, cooldowns, menus and targets. Portraits, panels and things to click on the map are QM.Hud's. Needs \"hud\" in qm_features. See the modding wiki's Battle screen page: https://gamiseus.github.io/wiki/battle-screen/",
        "properties": {
            "where": where_block.clone(),
            "hide": { "type": "array", "uniqueItems": true, "items": { "enum": PIECES }, "description": "The game's pieces that are not shown, their clicks and keys with them: faces (the squad's row, and keys 1 to 7), columns (a soldier's class, upgrades and skills above his face), abilities (the commander's), minimap, progress (the sector and attempt), difficulty (the corners), version, soldier_card and vehicle_card (what hovering shows)." },
            "lines": {
                "type": "object",
                "additionalProperties": false,
                "required": ["hide"],
                "description": "The game's lines over soldiers that are not shown.",
                "properties": {
                    "hide": { "type": "array", "minItems": 1, "items": { "type": "string" }, "description": "obstructed (\"Obstructed by ...\"), jam, bleeding, all, or words the line has in it, in English." },
                    "except": { "enum": EXCEPT, "description": "Whose lines still show: the selected soldiers', or the whole squad's." }
                }
            },
            "rows": {
                "type": "object",
                "description": "Places for buttons, by name. \"main\" is there without one, at the bottom right.",
                "propertyNames": { "pattern": "^[A-Za-z0-9_-]+$" },
                "additionalProperties": {
                    "type": "object",
                    "additionalProperties": false,
                    "properties": {
                        "x": { "type": "number", "description": "Where the first button goes on the screen (1280 wide): its left side, its right side with align = \"right\", the row's middle with \"center\"." },
                        "y": { "type": "number", "description": "The top of the first line (the screen is 720 high). More lines go up in the lower half of the screen, else down." },
                        "width": { "type": "number", "minimum": 1, "description": "Room before the row wraps to another line (560)." },
                        "align": { "enum": ALIGN, "description": "Which way it fills: \"right\" from the right end to the left, as the game's bar (the default)." },
                        "size": { "description": "A button's side (44), or [width, height].", "oneOf": [{ "type": "number", "minimum": 8 }, { "type": "array", "items": { "type": "number", "minimum": 8 }, "minItems": 2, "maxItems": 2 }] },
                        "gap": { "type": "number", "minimum": 0, "description": "Room between buttons (6)." }
                    }
                }
            },
            "buttons": {
                "type": "array",
                "description": "Buttons of the mod's own, \"<mod id>:<id>\" in Lua, where QM.Hud.button gives them what a file can't: on_click, shown_if, enabled_if, count.",
                "items": {
                    "type": "object",
                    "additionalProperties": false,
                    "required": ["id"],
                    "properties": {
                        "id": { "type": "string", "pattern": "^[A-Za-z0-9_-]+$" },
                        "icon": text("Its picture: an image's name in the game, or a file in the mod."),
                        "label": text("Words on the button."),
                        "name": text("The title of its hover text (the label unless set)."),
                        "text": text("Its hover text."),
                        "rows": { "type": "array", "items": { "type": "array", "items": { "type": "string" }, "minItems": 2, "maxItems": 2 }, "description": "Lines under the hover text: [name, value]. The price, the cooldown and the uses left are added by themselves." },
                        "row": text("The [hud.rows] place it is in; \"main\" unless set."),
                        "menu": text("The menu it is in, shown once a button with opens names it."),
                        "opens": text("The menu its click opens in its row, with Back at the end."),
                        "order": { "type": "number", "description": "Its place in the row: lower numbers first (0)." },
                        "key": text("A key that presses it while it is shown, by LÖVE's name (\"b\", \"f6\", \"ctrl+b\"). The player can change it under Controls."),
                        "cost": { "$ref": "#/definitions/cost", "description": "What a click costs, from the commander's resources: { <resource> = amount }. tp is Classic's tactical points. Short, it is refused." },
                        "cooldown": { "type": "number", "minimum": 0, "description": "Seconds of battle before it works again." },
                        "uses": { "type": "integer", "minimum": 1, "description": "How many times it works in a battle." },
                        "target": {
                            "description": "The click waits for another one on the map: \"spot\", \"soldier\" or \"vehicle\", or a table.",
                            "oneOf": [
                                { "enum": TARGETS },
                                { "type": "object", "additionalProperties": false, "required": ["kind"], "properties": {
                                    "kind": { "enum": TARGETS },
                                    "side": { "enum": SIDES, "description": "Whose soldier or vehicle (\"any\"). An enemy counts once he is spotted." },
                                    "reach": { "type": "number", "minimum": 1, "description": "No further than this from one of the selected soldiers, or of the squad when none is; drawn as a circle." },
                                    "radius": { "type": "number", "minimum": 1, "description": "A circle this big round the pointer; only drawn." }
                                } }
                            ]
                        },
                        "ability": text("An [abilities] entry of this file, or another mod's \"<mod id>:<id>\", whose effects the click has. What the button leaves out (name, text, icon, cost, cooldown, uses, the click on the map) is the ability's."),
                        "event": text("An event the click sends: QM.Events.on hears it with the target and the button's id. Start its name with the mod's id."),
                        "sound": text("A game sound played when it is used."),
                        "where": where_block
                    }
                }
            }
        }
    })
}
