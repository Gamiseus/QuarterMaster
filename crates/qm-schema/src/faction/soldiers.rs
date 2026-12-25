//! `[soldiers.<unit>]`: what a unit's soldiers are made with. Shared by `qm.toml` and a faction;
//! `QM.Soldiers` reads it.

use crate::faction::vanilla;
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The numbers a soldier has: the key, and what it is.
pub const SOLDIER_STATS: &[(&str, &str)] = &[
    ("health", "Health, his most and what he starts with"),
    ("skill", "Skill"),
    ("speed", "Speed"),
    ("morale", "Morale as he arrives; his most goes up with it"),
    ("detect_range", "How far he sees the enemy, in pixels"),
    ("mine_detect_range", "How far he sees mines, in pixels"),
    ("hth_damage", "Damage in hand-to-hand"),
];

/// `[soldiers.<unit>]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SoldierDef {
    /// The number itself, whatever the game gives him.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub stats: BTreeMap<String, f64>,
    /// Times the game's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scale: BTreeMap<String, f64>,
    /// On top of that; below 0 takes away.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub add: BTreeMap<String, f64>,
    /// The gun he arrives with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
    /// Only this side's soldiers of the unit; a faction's own unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
}

/// `[soldiers]`, checked: a wrong value is left out, as the game leaves it.
pub fn check_soldiers(
    label: &str,
    defs: &BTreeMap<String, SoldierDef>,
    own_weapon: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, SoldierDef> {
    let units: Vec<&str> = vanilla::ALL_VARIANTS
        .iter()
        .copied()
        .filter(|u| !vanilla::CREW_UNITS.contains(u))
        .collect();
    let mut out = BTreeMap::new();
    for (unit, d) in defs {
        let at = format!("{label}.{unit}");
        let mut d = d.clone();
        if !units.contains(&unit.as_str()) {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: \"{unit}\" is not one of the game's units ({}); it does nothing unless a mod makes soldiers with that tag.",
                units.join(", ")
            )));
        }
        for (name, table, low, high) in [
            ("stats", &mut d.stats, 0.0, 100_000.0),
            ("scale", &mut d.scale, 0.0, 100.0),
            ("add", &mut d.add, -100_000.0, 100_000.0),
        ] {
            table.retain(|key, v| {
                if !SOLDIER_STATS.iter().any(|(k, _)| k == key) {
                    let keys: Vec<&str> = SOLDIER_STATS.iter().map(|(k, _)| *k).collect();
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.{name}.{key}: not one of {}.",
                        keys.join(", ")
                    )));
                    return false;
                }
                let low = if name == "stats" && key == "health" {
                    1.0
                } else {
                    low
                };
                if !(low..=high).contains(v) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.{name}.{key}: a number from {low} to {high}, not {v}."
                    )));
                    return false;
                }
                true
            });
        }
        if let Some(gun) = d
            .weapon
            .as_ref()
            .filter(|g| !vanilla::is_weapon(g) && !own_weapon(g))
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}.weapon: \"{gun}\" is not one of the game's weapons; he gets a K98 unless a mod adds it."
            )));
        }
        if let Some(side) = d
            .side
            .as_ref()
            .filter(|s| !["allied", "axis"].contains(&s.as_str()))
        {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.side: \"allied\" or \"axis\", not \"{side}\"."
            )));
            continue;
        }
        if d.stats.is_empty() && d.scale.is_empty() && d.add.is_empty() && d.weapon.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: no stats, scale, add or weapon, so it does nothing."
            )));
            continue;
        }
        out.insert(unit.clone(), d);
    }
    out
}

/// The JSON Schema of `[soldiers]`, in `qm.toml` and in a faction.
pub fn soldiers_schema() -> serde_json::Value {
    let table = |what: &str, low: f64, high: f64| {
        let keys: serde_json::Map<String, serde_json::Value> = SOLDIER_STATS
            .iter()
            .map(|(k, about)| {
                let v = serde_json::json!({ "type": "number", "minimum": low, "maximum": high, "description": format!("{about}.") });
                (k.to_string(), v)
            })
            .collect();
        serde_json::json!({ "type": "object", "additionalProperties": false, "description": what, "properties": keys })
    };
    serde_json::json!({
        "type": "object",
        "description": "What a unit's soldiers are made with, for any mod, by unit (base for a side's plain soldiers, sarge, para, officer, ss ...): health, skill, speed, morale, sight, hand-to-hand and the gun. Needs \"soldiers\" in qm_features. See the modding wiki's Events, saves and the AI page: https://gamiseus.github.io/wiki/events-saves-and-the-ai/",
        "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
        "additionalProperties": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "stats": table("The number itself, whatever the game gives him.", 0.0, 100_000.0),
                "scale": table("Times the game's number.", 0.0, 100.0),
                "add": table("Added to the game's number, after scale; below 0 takes away.", -100_000.0, 100_000.0),
                "weapon": { "type": "string", "description": "The gun he arrives with (a weapon's tag). A class he takes later brings its own." },
                "side": { "enum": ["allied", "axis"], "description": "Only this side's soldiers of the unit. In faction.toml the faction's own side unless set." }
            }
        }
    })
}
