//! `[resources.<id>]`: amounts a mod names, kept for each soldier or for the commander (a
//! night-vision battery, stamina, command points). Skills, commander abilities and weapons cost
//! them (`cost = { <id> = n }`), and buffs drain them while held (`drain = { <id> = n }`, a
//! second). Shared by `qm.toml` and a faction.

use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a resource is shown: a bar, or not at all.
pub const RESOURCE_SHOWN: &[&str] = &["bar", "none"];

/// Whose a resource is: each soldier's, or the commander's (one amount for the player).
pub const RESOURCE_SCOPES: &[&str] = &["soldier", "commander"];

/// The sides a resource can be kept to.
pub const RESOURCE_SIDES: &[&str] = &["allied", "axis"];

/// The most resources one file defines (each soldier's bar is a line under him).
pub const MOST_RESOURCES: usize = 8;

/// `[resources.<id>]`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ResourceDef {
    /// The name shown ("<label> too low"); the key unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// The most there can be (100 unless set).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    /// How much a soldier (or the commander) starts a battle with: max unless set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    /// Added each second (below 0, taken away).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regen: Option<f64>,
    /// "bar" (the default) or "none".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shown: Option<String>,
    /// The bar's colour: [r, g, b], each 0 to 255.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<Vec<f64>>,
    /// "soldier" (the default) or "commander".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// A soldier resource: kept by the soldiers of this side only ("allied" or "axis").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// A soldier resource: kept by soldiers of these classes only (the game's `spec`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classes: Option<Vec<String>>,
    /// A soldier resource: kept by soldiers of these units only (`"base"` for a side's own).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub units: Option<Vec<String>>,
}

impl ResourceDef {
    /// "soldier" or "commander".
    pub fn scope(&self) -> &str {
        self.scope.as_deref().unwrap_or("soldier")
    }
}

/// A resource's id: letters, digits and underscores.
fn is_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !s.starts_with(|c: char| c.is_ascii_digit())
}

/// `[resources]`, checked: the ones without an error, as they were written.
pub fn check_resources(
    label: &str,
    defs: &BTreeMap<String, ResourceDef>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, ResourceDef> {
    let mut out = BTreeMap::new();
    if defs.len() > MOST_RESOURCES {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: {} resources; a soldier's bars are drawn one under another, so more than {MOST_RESOURCES} crowd the screen.",
            defs.len()
        )));
    }
    for (id, d) in defs {
        let at = format!("{label}.{id}");
        let mut ok = true;
        if !is_id(id) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: a resource's id uses only letters, digits and underscores, and doesn't start with a digit."
            )));
            ok = false;
        }
        let max = d.max.unwrap_or(100.0);
        if !max.is_finite() || max <= 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.max: a number more than 0."
            )));
            ok = false;
        }
        if let Some(s) = d.start {
            if s < 0.0 || s > max {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.start = {s}: outside 0 to max ({max}); it starts at {}.",
                    s.clamp(0.0, max.max(0.0))
                )));
            }
        }
        if let Some(shown) = &d.shown {
            if !RESOURCE_SHOWN.contains(&shown.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.shown: \"bar\" or \"none\", not \"{shown}\"."
                )));
                ok = false;
            }
        }
        if let Some(scope) = &d.scope {
            if !RESOURCE_SCOPES.contains(&scope.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.scope: \"soldier\" or \"commander\", not \"{scope}\"."
                )));
                ok = false;
            }
        }
        if let Some(c) = &d.colour {
            if c.len() != 3 || c.iter().any(|v| !(0.0..=255.0).contains(v)) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.colour: [r, g, b], each 0 to 255."
                )));
                ok = false;
            }
        }
        if let Some(side) = &d.side {
            if !RESOURCE_SIDES.contains(&side.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.side: \"allied\" or \"axis\", not \"{side}\"."
                )));
                ok = false;
            }
        }
        for (key, list) in [("classes", &d.classes), ("units", &d.units)] {
            if list.as_ref().is_some_and(|l| l.is_empty()) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.{key} is empty: no soldier keeps the resource."
                )));
            }
        }
        if d.scope() == "commander"
            && (d.side.is_some() || d.classes.is_some() || d.units.is_some())
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: side, classes and units pick the soldiers who keep a soldier resource; the commander's is the player's alone, so they do nothing here."
            )));
        }
        if d.regen == Some(0.0) {
            diags.push(ManifestDiagnostic::info(format!(
                "{at}.regen = 0 is the default: it comes back only through Lua (QM.Resources.give)."
            )));
        }
        if ok {
            out.insert(id.clone(), d.clone());
        }
    }
    out
}

/// What a cost is on, for the scope its resources need: a soldier's (a skill, a weapon, a
/// buff's drain) or the commander's (an ability).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CostOn {
    Soldier,
    Commander,
}

impl CostOn {
    fn scope(self) -> &'static str {
        match self {
            CostOn::Soldier => "soldier",
            CostOn::Commander => "commander",
        }
    }
}

/// A `cost` (or `drain`), checked against the file's own resources: each amount more than 0,
/// each resource of the right scope. A name the file doesn't define is a warning (another mod's,
/// or one its Lua defines). Returns the cost with the bad entries left out, and the names of the
/// file's own resources prefixed with `owner:` when given.
pub fn check_cost(
    at: &str,
    cost: &BTreeMap<String, f64>,
    on: CostOn,
    own: &BTreeMap<String, ResourceDef>,
    owner: Option<&str>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    if cost.is_empty() {
        diags.push(ManifestDiagnostic::warning(format!(
            "{at} is empty: it costs nothing."
        )));
    }
    for (name, n) in cost {
        if !n.is_finite() || *n <= 0.0 {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.{name}: an amount more than 0."
            )));
            continue;
        }
        // Written in full: `<mod id>:<key>`, this file's own.
        if name
            .split_once(':')
            .is_some_and(|(id, key)| own.contains_key(key) && owner.is_none_or(|o| o == id))
        {
            out.insert(name.clone(), *n);
            continue;
        }
        match own.get(name) {
            Some(d) if d.scope() != on.scope() => {
                diags.push(ManifestDiagnostic::error(if on.scope() == "commander" {
                    format!("{at}.{name}: the resource is the soldier's (scope = \"soldier\"); this is paid from the commander's, so it needs a resource with scope = \"commander\".")
                } else {
                    format!("{at}.{name}: the resource is the commander's (scope = \"commander\"); this is paid from the soldier's, so it needs a resource with scope = \"soldier\".")
                }));
            }
            Some(_) => {
                let full = match owner {
                    Some(o) => format!("{o}:{name}"),
                    None => name.clone(),
                };
                out.insert(full, *n);
            }
            None => {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.{name}: not a [resources] key of this file; it has to be one another mod or the mod's Lua defines, or it costs nothing."
                )));
                out.insert(name.clone(), *n);
            }
        }
    }
    out
}

/// The JSON Schema of `[resources]`, shared by the faction file and `qm.toml`.
pub fn resources_schema(description: &str) -> serde_json::Value {
    let list = |d: &str| serde_json::json!({ "type": "array", "items": { "type": "string" }, "description": d });
    serde_json::json!({
        "type": "object",
        "description": description,
        "propertyNames": { "pattern": "^[A-Za-z_][A-Za-z0-9_]*$" },
        "additionalProperties": {
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "label": { "type": "string", "description": "The name shown (\"<label> too low\"); the key unless set." },
                "max": { "type": "number", "exclusiveMinimum": 0, "description": "The most there can be (100 unless set)." },
                "start": { "type": "number", "minimum": 0, "description": "How much a soldier, or the commander, starts a battle with: max unless set." },
                "regen": { "type": "number", "description": "Added each second; below 0, taken away." },
                "shown": { "enum": RESOURCE_SHOWN, "description": "\"bar\" (the default): under each soldier the player controls and over his health in the row of faces, the commander's above the abilities; \"none\": not drawn." },
                "colour": { "type": "array", "items": { "type": "number", "minimum": 0, "maximum": 255 }, "minItems": 3, "maxItems": 3, "description": "The bar's colour: [r, g, b], each 0 to 255." },
                "scope": { "enum": RESOURCE_SCOPES, "description": "\"soldier\" (the default): each soldier keeps his own; \"commander\": one amount, the player's, which abilities cost." },
                "side": { "enum": RESOURCE_SIDES, "description": "A soldier resource: kept by the soldiers of this side only." },
                "classes": list("A soldier resource: kept by soldiers of these classes only (the game's spec: \"\" for a rifleman, \"sniper\", \"medic\" ...)."),
                "units": list("A soldier resource: kept by soldiers of these units only (\"base\" for a side's own soldiers).")
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn res(toml: &str) -> BTreeMap<String, ResourceDef> {
        toml::from_str(toml).unwrap()
    }

    #[test]
    fn checks_resources_and_costs() {
        let defs = res(r#"
[battery]
max = 60
regen = -0.5
colour = [120, 255, 120]
classes = ["sniper"]

[command]
scope = "commander"
max = 10
start = 2
regen = 0.05

[bad]
max = 0
shown = "dial"
"#);
        let mut diags = Vec::new();
        let ok = check_resources("resources", &defs, &mut diags);
        assert_eq!(ok.keys().collect::<Vec<_>>(), ["battery", "command"]);
        assert!(diags
            .iter()
            .any(|d| d.message.contains("resources.bad.max")));
        assert!(diags
            .iter()
            .any(|d| d.message.contains("resources.bad.shown")));

        let mut diags = Vec::new();
        let cost: BTreeMap<String, f64> =
            [("battery".to_string(), 2.0), ("other".to_string(), 1.0)].into();
        let c = check_cost(
            "skills[0].cost",
            &cost,
            CostOn::Soldier,
            &ok,
            Some("f"),
            &mut diags,
        );
        assert_eq!(c.get("f:battery"), Some(&2.0));
        assert_eq!(c.get("other"), Some(&1.0));
        assert!(diags
            .iter()
            .any(|d| d.message.contains("other: not a [resources] key")));

        let mut diags = Vec::new();
        let cost: BTreeMap<String, f64> =
            [("battery".to_string(), 2.0), ("command".to_string(), -1.0)].into();
        let c = check_cost(
            "abilities.x.cost",
            &cost,
            CostOn::Commander,
            &ok,
            None,
            &mut diags,
        );
        assert!(c.is_empty());
        let full = [("example_mod:command".to_string(), 1.0)].into();
        let mut quiet = Vec::new();
        check_cost("x", &full, CostOn::Commander, &ok, None, &mut quiet);
        assert!(quiet.is_empty(), "a full id is this file's too: {quiet:?}");
        assert!(diags
            .iter()
            .any(|d| d.message.contains("scope = \"commander\"")));
        assert!(diags.iter().any(|d| d.message.contains("more than 0")));
    }
}
