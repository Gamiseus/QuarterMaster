//! `[formations.<name>]` in `qm.toml`: patterns of places soldiers take and keep
//! (`QM.Formations`), and `formation` on waves, spawn zones and garrisons.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::vanilla;
use crate::manifest::ManifestDiagnostic;

/// The shapes there without a pattern of one's own.
pub const SHAPES: &[&str] = &[
    "line",
    "file",
    "column",
    "wedge",
    "vee",
    "echelon_left",
    "echelon_right",
];
/// What more men than places do.
pub const OVERFLOW: &[&str] = &["last_row", "whole"];

/// `[formations.<name>]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FormationDef {
    /// One of `SHAPES`, for as many men as there are.
    pub shape: Option<String>,
    /// The pattern, a row a string, the front first.
    pub slots: Option<Vec<String>>,
    /// A letter of `slots` -> who stands there.
    #[serde(default)]
    pub roles: BTreeMap<String, Role>,
    pub spacing: Option<Spacing>,
    pub overflow: Option<String>,
    /// Times what men close together take off their aim.
    pub obstruction: Option<f64>,
}

/// `any`, `leader`, a class or unit, or a list of them.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Role {
    One(String),
    Of(Vec<String>),
}

/// Pixels both ways, or `[across, deep]`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Spacing {
    Both(f64),
    Each([f64; 2]),
}

pub fn check_formations(
    label: &str,
    defs: &BTreeMap<String, FormationDef>,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let classes: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
    for (name, d) in defs {
        let at = format!("{label}.{name}");
        let mut err = |m: String| diags.push(ManifestDiagnostic::error(m));
        let mut letters: Vec<char> = Vec::new();
        match (&d.shape, &d.slots) {
            (Some(_), Some(_)) => err(format!("{at}: shape or slots, not both.")),
            (None, None) => err(format!(
                "{at}: needs slots, the pattern in rows of text, or shape ({}).",
                SHAPES.join(", ")
            )),
            (Some(s), None) if !SHAPES.contains(&s.as_str()) => err(format!(
                "{at}.shape: \"{s}\" is not one of {}.",
                SHAPES.join(", ")
            )),
            (Some(_), None) => {}
            (None, Some(rows)) => {
                if rows.iter().any(|r| !r.is_ascii()) {
                    err(format!(
                        "{at}.slots: plain letters, and \".\" or a space where nobody stands."
                    ));
                }
                letters = rows
                    .iter()
                    .flat_map(|r| r.chars())
                    .filter(|c| !matches!(c, '.' | ' '))
                    .collect();
                if letters.is_empty() {
                    err(format!("{at}.slots: no place in it."));
                }
            }
        }
        let mut leaders = 0;
        for (letter, role) in &d.roles {
            let mut chars = letter.chars();
            let c = chars.next();
            if c.is_none() || chars.next().is_some() || matches!(c, Some('.' | ' ')) {
                err(format!(
                    "{at}.roles.{letter}: a role goes with one letter of slots."
                ));
                continue;
            }
            let n = letters.iter().filter(|l| Some(**l) == c).count();
            if n == 0 {
                err(format!("{at}.roles.{letter}: slots has no {letter}."));
            }
            let words = match role {
                Role::One(w) => std::slice::from_ref(w),
                Role::Of(list) => list.as_slice(),
            };
            for w in words {
                if w == "leader" && matches!(role, Role::One(_)) {
                    leaders += n;
                } else if !(w == "any" && matches!(role, Role::One(_)))
                    && !vanilla::is_spec(w)
                    && !vanilla::ALL_VARIANTS.contains(&w.as_str())
                {
                    err(format!(
                        "{at}.roles.{letter}: \"{w}\" is not any, leader, a class ({}) or a unit.",
                        classes.join(", ")
                    ));
                }
            }
        }
        if leaders > 1 {
            err(format!(
                "{at}.roles: one place for the leader, not {leaders}."
            ));
        }
        let gap = |v: f64| (5.0..=1000.0).contains(&v);
        let ok = match &d.spacing {
            None => true,
            Some(Spacing::Both(v)) => gap(*v),
            Some(Spacing::Each(v)) => v.iter().all(|v| gap(*v)),
        };
        if !ok {
            err(format!(
                "{at}.spacing: pixels from 5 to 1000, or [across, deep]."
            ));
        }
        if let Some(o) = d
            .overflow
            .as_ref()
            .filter(|o| !OVERFLOW.contains(&o.as_str()))
        {
            err(format!(
                "{at}.overflow: \"{o}\" is not one of {}.",
                OVERFLOW.join(", ")
            ));
        }
        if d.obstruction.is_some_and(|v| !(0.0..=5.0).contains(&v)) {
            err(format!("{at}.obstruction: 0 to 5."));
        }
    }
}

/// The JSON Schema of `[formations]`.
pub fn formations_schema() -> serde_json::Value {
    let gap = serde_json::json!({ "type": "number", "minimum": 5, "maximum": 1000 });
    serde_json::json!({
        "type": "object",
        "description": "Patterns of places soldiers take, turn with their leader and keep as they go, for any mod: QM.Formations.form gives one to some men, and formation on a wave, a spawn zone or a garrison to a group. Needs \"formations\" in qm_features. See the modding wiki's Events, saves and the AI page: https://gamiseus.github.io/wiki/events-saves-and-the-ai/",
        "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
        "additionalProperties": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "shape": { "enum": SHAPES, "description": "One of the shapes there already, for as many men as there are, with a spacing of its own." },
                "slots": { "type": "array", "items": { "type": "string" }, "minItems": 1, "description": "The pattern in rows of text, the front first: a letter is a place, \".\" or a space none." },
                "roles": { "type": "object", "propertyNames": { "pattern": "^[^. ]$" }, "additionalProperties": { "oneOf": [{ "type": "string" }, { "type": "array", "items": { "type": "string" } }] }, "description": "A letter of slots -> who stands there: any (a letter without a role), leader, a class (gunner, medic ...), a unit, or a list of them." },
                "spacing": { "oneOf": [gap.clone(), { "type": "array", "items": gap, "minItems": 2, "maxItems": 2 }], "description": "Pixels between two places, or [across, deep] (40)." },
                "overflow": { "enum": OVERFLOW, "description": "More men than places: last_row (further rows as the last one, the default) or whole (the whole pattern again, behind)." },
                "obstruction": { "type": "number", "minimum": 0, "maximum": 5, "description": "Times what men this close together take off each other's aim (1); 0: nothing." }
            }
        }
    })
}

/// `formation` on a group that comes in one.
pub fn formation_key_schema() -> serde_json::Value {
    serde_json::json!({ "type": "string", "description": "The soldiers come in this formation and keep it: line, file, column, wedge, vee, echelon_left, echelon_right, or one of [formations]. Needs \"formations\" in qm_features." })
}
