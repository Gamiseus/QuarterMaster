//! `[bodies.<unit>]`: a unit's size in play, how easily its soldiers are hit and what cover does
//! for them. Shared by `qm.toml` and a faction; `QM.Bodies` reads it.

use crate::faction::vanilla;
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A name, or a list of names.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Names {
    One(String),
    Many(Vec<String>),
}

/// `[bodies.<unit>]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BodyDef {
    /// Times the chance that a shot aimed at him hits (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hit_chance: Option<f64>,
    /// Times what cover does for him against shots and blasts (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cover_scale: Option<f64>,
    /// Blasts, mines, fire and gas are measured from this far round his middle (0).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// The side of the square he is hovered and clicked in (25); 0: he can't be clicked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub click: Option<f64>,
    /// Times the size of his selection and panic circles (1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ring: Option<f64>,
    /// Only this side's soldiers of the unit; a faction's own unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// Only its soldiers of this class, or of these.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<Names>,
}

/// The units a soldier can be told by: `tank_crew` is a look, not a tag of the game's.
fn units() -> Vec<&'static str> {
    vanilla::ALL_VARIANTS
        .iter()
        .copied()
        .filter(|u| !vanilla::CREW_UNITS.contains(u))
        .collect()
}

/// `[bodies]`, checked: a wrong value is left out, as the game leaves it.
pub fn check_bodies(
    label: &str,
    defs: &BTreeMap<String, BodyDef>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, BodyDef> {
    let units = units();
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
        for (key, value, low, high) in [
            ("hit_chance", &mut d.hit_chance, 0.0, 10.0),
            ("cover_scale", &mut d.cover_scale, 0.0, 5.0),
            ("radius", &mut d.radius, 0.0, 300.0),
            ("click", &mut d.click, 10.0, 400.0),
            ("ring", &mut d.ring, 0.2, 10.0),
        ] {
            let Some(v) = *value else { continue };
            if !(low..=high).contains(&v) && !(key == "click" && v == 0.0) {
                let or_none = if key == "click" { ", or 0" } else { "" };
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.{key}: a number from {low} to {high}{or_none}, not {v}."
                )));
                *value = None;
            }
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
        if [d.hit_chance, d.cover_scale, d.radius, d.click, d.ring]
            .iter()
            .all(Option::is_none)
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: no hit_chance, cover_scale, radius, click or ring, so it does nothing."
            )));
            continue;
        }
        out.insert(unit.clone(), d);
    }
    out
}

/// The JSON Schema of `[bodies]` in `qm.toml`; faction.schema.json has the same entry.
pub fn bodies_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "description": "A unit's size in play, for any mod, by unit (base for a side's plain soldiers, sarge, para, officer, ss ...): how easily its soldiers are hit, what cover does for them, and how far blasts, clicks and circles reach round them. Needs \"bodies\" in qm_features. See the modding wiki's Events, saves and the AI page: https://gamiseus.github.io/wiki/events-saves-and-the-ai/",
        "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
        "additionalProperties": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "hit_chance": { "type": "number", "minimum": 0, "maximum": 10, "description": "Times the chance that a shot aimed at him hits (1)." },
                "cover_scale": { "type": "number", "minimum": 0, "maximum": 5, "description": "Times what cover does for him against shots and blasts (1): 0.1 is a tenth, 1.5 half again." },
                "radius": { "type": "number", "minimum": 0, "maximum": 300, "description": "Blasts, mines, fire and gas are measured from this many pixels round his middle (0)." },
                "click": { "type": "number", "anyOf": [{ "const": 0 }, { "minimum": 10, "maximum": 400 }], "description": "The side of the square he is hovered and clicked in, in pixels (25). 0: he can't be clicked." },
                "ring": { "type": "number", "minimum": 0.2, "maximum": 10, "description": "Times the size of his selection and panic circles (1)." },
                "side": { "enum": ["allied", "axis"], "description": "Only this side's soldiers of the unit. In faction.toml the faction's own side unless set." },
                "class": { "oneOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }], "description": "Only its soldiers of this class, or of these (the game's spec: rifle, gunner, sniper, medic ...)." }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_bodies() {
        let defs: BTreeMap<String, BodyDef> = toml::from_str(
            r#"
[sarge]
hit_chance = 1.3
radius = 6
class = ["rifle", "gunner"]

[base]
side = "axis"
click = 0
ring = 40

[officer]
click = 5

[ss]
side = "red"
radius = 1

[giant]
radius = 50
"#,
        )
        .unwrap();
        let mut diags = Vec::new();
        let kept = check_bodies("bodies", &defs, &mut diags);
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["base", "giant", "sarge"]);
        assert_eq!(kept["sarge"], defs["sarge"]);
        assert_eq!((kept["base"].click, kept["base"].ring), (Some(0.0), None));
        for want in [
            "bodies.base.ring: a number from 0.2 to 10, not 40",
            "bodies.officer.click: a number from 10 to 400, or 0, not 5",
            "bodies.officer: no hit_chance",
            "bodies.ss.side",
            "bodies.giant: \"giant\" is not one of the game's units",
        ] {
            assert!(
                diags.iter().any(|d| d.message.contains(want)),
                "{want}: {diags:?}"
            );
        }
        assert_eq!(diags.len(), 5);
        assert!(toml::from_str::<BTreeMap<String, BodyDef>>("[sarge]\nsize = 2\n").is_err());
    }

    /// The editor's schema of a faction holds the same table as `qm.toml`'s.
    #[test]
    fn both_schemas_have_the_same_bodies() {
        let faction: serde_json::Value =
            serde_json::from_str(crate::faction::FACTION_JSON_SCHEMA).unwrap();
        assert_eq!(
            faction["properties"]["bodies"]["additionalProperties"],
            bodies_schema()["additionalProperties"]
        );
    }
}
