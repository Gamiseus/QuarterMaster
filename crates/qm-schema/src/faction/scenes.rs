//! `[scenes.<key>]`: a place between battles, a picture to pick from or a map to walk on.
//! `QM.Scenes` reads it (`scenes_runtime.lua`, `scenes_map_runtime.lua`).

use crate::faction::bodies::Names;
use crate::manifest::ManifestDiagnostic;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

type At = [f64; 2];
type Box4 = [f64; 4];

/// What a spot, a person, a choice, an item or a fight's end does: the same keys on each.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Action {
    pub talk: Option<String>,
    pub panel: Option<String>,
    pub open: Option<String>,
    pub go: Option<String>,
    pub back: Option<bool>,
    #[serde(rename = "move")]
    pub to_place: Option<Place>,
    pub say: Option<Names>,
    pub set: Option<Names>,
    pub clear: Option<Names>,
    #[serde(default)]
    pub price: BTreeMap<String, f64>,
    #[serde(default)]
    pub give: BTreeMap<String, f64>,
    pub play: Option<String>,
    pub fight: Option<String>,
    pub battle: Option<toml::Value>,
    pub run: Option<String>,
    pub when: Option<Names>,
    pub needs: Option<Names>,
    pub locked: Option<String>,
}
const ACTION: &[&str] = &[
    "talk", "panel", "open", "go", "back", "move", "say", "set", "clear", "price", "give", "play",
    "fight", "battle", "run", "when", "needs", "locked",
];

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum Place {
    Id(String),
    At(At),
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Spot {
    pub id: Option<String>,
    pub at: Option<At>,
    #[serde(rename = "box")]
    pub area: Option<Box4>,
    pub points: Option<Vec<At>>,
    pub object: Option<String>,
    pub image: Option<String>,
    #[serde(flatten)]
    pub act: Action,
}
const SPOT: &[&str] = &[
    "id", "name", "text", "at", "r", "box", "points", "label", "zoom", "into", "stand", "reach",
    "blocks", "object", "image", "size", "rotation", "cover",
];

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Person {
    pub id: Option<String>,
    pub at: Option<At>,
    pub side: Option<String>,
    pub squad: Option<u32>,
    pub does: Option<String>,
    pub route: Option<Vec<At>>,
    #[serde(rename = "with")]
    pub partner: Option<String>,
    #[serde(rename = "loop")]
    pub around: Option<String>,
    #[serde(flatten)]
    pub act: Action,
}
const PERSON: &[&str] = &[
    "id", "name", "text", "at", "face", "side", "unit", "class", "look", "weapon", "armed",
    "squad", "health", "speed", "does", "pose", "route", "loop", "pause", "with", "says", "reach",
];
const FOE: &[&str] = &["count", "spread"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub image: String,
    pub depth: Option<f64>,
    pub at: Option<At>,
    pub scale: Option<f64>,
    pub alpha: Option<f64>,
    pub drift: Option<At>,
    pub when: Option<Names>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Camera {
    pub at: Option<At>,
    pub zoom: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub wheel: Option<bool>,
    pub pan: Option<bool>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Room {
    pub id: Option<String>,
    #[serde(rename = "box")]
    pub area: Box4,
    pub at: Option<At>,
    pub dark: Option<toml::Value>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Choice {
    pub text: Option<String>,
    pub to: Option<String>,
    #[serde(flatten)]
    pub act: Action,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Talk {
    #[serde(default)]
    pub choices: Vec<Choice>,
    #[serde(flatten)]
    pub act: Action,
}
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Item {
    #[serde(flatten)]
    pub act: Action,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Panel {
    pub title: Option<String>,
    pub text: Option<String>,
    pub show: Option<String>,
    #[serde(default)]
    pub items: Vec<Item>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub w: Option<f64>,
    pub h: Option<f64>,
}
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fight {
    #[serde(default)]
    pub foes: Vec<Person>,
    pub won: Option<Action>,
    pub lost: Option<Action>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum You {
    One(Box<Person>),
    Group(Vec<Person>),
}

/// `[scenes.<key>]`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneDef {
    pub title: Option<String>,
    pub overlay: Option<bool>,
    pub pause: Option<bool>,
    pub dim: Option<f64>,
    pub back: Option<bool>,
    pub before: Option<String>,
    pub when: Option<Names>,
    pub music: Option<String>,
    pub sound: Option<String>,
    #[serde(default)]
    pub layers: Vec<Layer>,
    pub size: Option<At>,
    pub camera: Option<Camera>,
    pub map: Option<String>,
    pub floor: Option<String>,
    pub scale: Option<f64>,
    pub seed: Option<i64>,
    pub you: Option<You>,
    #[serde(default)]
    pub people: Vec<Person>,
    #[serde(default)]
    pub spots: Vec<Spot>,
    #[serde(default)]
    pub rooms: Vec<Room>,
    #[serde(default)]
    pub walls: Vec<Box4>,
    #[serde(default)]
    pub allow: Vec<String>,
    #[serde(default)]
    pub talks: BTreeMap<String, Talk>,
    #[serde(default)]
    pub panels: BTreeMap<String, Panel>,
    #[serde(default)]
    pub fights: BTreeMap<String, Fight>,
}

/// What the check knows of the mod beside its scenes.
#[derive(Debug, Default)]
pub struct Around {
    /// The mod's id, which its own scenes may be named with.
    pub mod_id: String,
    /// The map types the mod's qm.toml has, by key.
    pub map_types: BTreeSet<String>,
    /// The commander's resources the mod's qm.toml has, by key, and whether each is kept between battles.
    pub resources: BTreeMap<String, bool>,
    /// The mod has Lua, which may add scenes, map types and resources of its own.
    pub lua: bool,
}

struct Check<'a> {
    diags: &'a mut Vec<ManifestDiagnostic>,
    around: &'a Around,
    scenes: Vec<&'a str>,
}

fn one_of(names: impl IntoIterator<Item = impl AsRef<str>>) -> String {
    let list: Vec<String> = names.into_iter().map(|n| n.as_ref().to_string()).collect();
    if list.is_empty() {
        "it has none".to_string()
    } else {
        format!("it has {}", list.join(", "))
    }
}

impl Check<'_> {
    fn error(&mut self, text: String) {
        self.diags.push(ManifestDiagnostic::error(text));
    }
    fn warning(&mut self, text: String) {
        self.diags.push(ManifestDiagnostic::warning(text));
    }

    fn scene(&mut self, at: &str, id: &str) {
        let own = match id.split_once(':') {
            Some((owner, key)) if owner == self.around.mod_id => key,
            Some(_) => return,
            None => id,
        };
        if !self.scenes.contains(&own) && !self.around.lua {
            let known = one_of(&self.scenes);
            self.error(format!(
                "{at}: the mod has no scene \"{own}\" ([scenes]: {known})."
            ));
        }
    }

    fn action(&mut self, at: &str, a: &Action, d: &SceneDef) {
        for (key, name, known) in [
            ("talk", &a.talk, d.talks.keys().collect::<Vec<_>>()),
            ("panel", &a.panel, d.panels.keys().collect()),
            ("fight", &a.fight, d.fights.keys().collect()),
        ] {
            if let Some(n) = name.as_ref().filter(|n| !known.contains(n)) {
                let known = one_of(known);
                self.error(format!(
                    "{at}.{key}: the scene has no {key}s.{n} ({known})."
                ));
            }
        }
        for (key, id) in [("open", &a.open), ("go", &a.go)] {
            if let Some(id) = id {
                self.scene(&format!("{at}.{key}"), id);
            }
        }
        if let Some(Place::Id(to)) = &a.to_place {
            let known: Vec<&String> = d
                .spots
                .iter()
                .filter_map(|s| s.id.as_ref())
                .chain(d.rooms.iter().filter_map(|r| r.id.as_ref()))
                .collect();
            if !known.contains(&to) {
                let known = one_of(known);
                self.error(format!(
                    "{at}.move: the scene has no spot or room with the id \"{to}\" ({known})."
                ));
            }
        }
        for (name, n) in &a.price {
            match self.around.resources.get(name.as_str()) {
                None if !self.around.lua => self.error(format!(
                    "{at}.price: \"{name}\" is not one of the commander's resources in [resources] (scope = \"commander\")."
                )),
                Some(false) => self.warning(format!(
                    "{at}.price: \"{name}\" starts anew at each battle. Add keep = true to [resources.{name}] for one that is saved up and spent between battles."
                )),
                _ => {}
            }
            if *n < 0.0 {
                self.error(format!(
                    "{at}.price: 0 or more, not {n}. To hand some out write give."
                ));
            }
        }
        if let Some(b) = &a.battle {
            let ok = match b {
                toml::Value::Boolean(b) => *b,
                toml::Value::String(_) | toml::Value::Table(_) => true,
                _ => false,
            };
            if !ok {
                self.error(format!(
                    "{at}.battle: \"campaign\" (the next battle), \"briefing\" (its page), the name of a Lua function that gives a battle, or a table for the mod's game mode."
                ));
            }
        }
        for names in [&a.when, &a.needs].into_iter().flatten() {
            self.conditions(at, names);
        }
    }

    fn conditions(&mut self, at: &str, names: &Names) {
        let list = match names {
            Names::One(n) => std::slice::from_ref(n),
            Names::Many(l) => l.as_slice(),
        };
        for n in list {
            let bare = n.trim_start_matches('!');
            if bare.contains('(') && !bare.ends_with("()") || bare.trim().is_empty() {
                self.error(format!(
                    "{at}: \"{n}\" is not a condition. Write a flag's name (\"has_key\"), \"!has_key\" for one that is not set, or a Lua function as \"ExampleMod.has_key()\"."
                ));
            }
        }
    }

    fn keys(&mut self, at: &str, table: Option<&toml::Value>, known: &[&[&str]]) {
        let Some(t) = table.and_then(|t| t.as_table()) else {
            return;
        };
        for key in t.keys() {
            if !known.iter().any(|k| k.contains(&key.as_str())) {
                let list: Vec<&str> = known.iter().flat_map(|k| k.iter().copied()).collect();
                self.error(format!(
                    "{at}: unknown key \"{key}\". It takes {}.",
                    list.join(", ")
                ));
            }
        }
    }

    fn person(&mut self, at: &str, p: &Person, d: &SceneDef, raw: Option<&toml::Value>, foe: bool) {
        self.keys(at, raw, &[PERSON, ACTION, if foe { FOE } else { &[] }]);
        if p.at.is_none() && !(p.route.is_some() && !foe) {
            self.error(format!("{at}: needs at = [x, y], a place on the map."));
        }
        if let Some(does) = p.does.as_ref().filter(|x| !DOES.contains(&x.as_str())) {
            self.error(format!(
                "{at}.does: one of {}, not \"{does}\".",
                DOES.join(", ")
            ));
        }
        if p.does.as_deref() == Some("walk") && p.route.is_none() {
            self.error(format!(
                "{at}: does = \"walk\" needs route = [[x, y], ...]."
            ));
        }
        if let Some(s) = p
            .side
            .as_ref()
            .filter(|s| !["allied", "axis"].contains(&s.as_str()))
        {
            self.error(format!("{at}.side: \"allied\" or \"axis\", not \"{s}\"."));
        }
        if let Some(l) = p
            .around
            .as_ref()
            .filter(|l| !["round", "back"].contains(&l.as_str()))
        {
            self.error(format!("{at}.loop: \"round\" or \"back\", not \"{l}\"."));
        }
        if p.squad == Some(0) {
            self.error(format!(
                "{at}.squad: which of the player's soldiers, from 1."
            ));
        }
        if let Some(w) = &p.partner {
            let known: Vec<&String> = d.people.iter().filter_map(|p| p.id.as_ref()).collect();
            if w != "you" && !known.contains(&w) {
                let known = one_of(known);
                self.error(format!(
                    "{at}.with: nobody in the scene has the id \"{w}\" ({known})."
                ));
            }
        }
        self.action(at, &p.act, d);
    }
}

/// What a person can do (`scenes_map_runtime.lua`'s `M.DOES`).
pub const DOES: &[&str] = &["stand", "sit", "lie", "work", "walk", "talk"];

/// `[scenes]`, checked.
pub fn check_scenes(label: &str, table: &toml::Value, around: &Around) -> Vec<ManifestDiagnostic> {
    let mut diags = Vec::new();
    let Some(scenes) = table.as_table() else {
        return vec![ManifestDiagnostic::error(format!(
            "{label}: a table of scenes, each [scenes.<key>]."
        ))];
    };
    let mut c = Check {
        diags: &mut diags,
        around,
        scenes: scenes.keys().map(String::as_str).collect(),
    };
    for (key, raw) in scenes {
        let at = format!("{label}.{key}");
        let d: SceneDef = match raw.clone().try_into() {
            Ok(d) => d,
            Err(e) => {
                c.error(format!("{at}: {}", e.to_string().trim_end()));
                continue;
            }
        };
        let is_map = d.map.is_some() || d.floor.is_some();
        if let Some(m) = &d.map {
            let own = m.strip_prefix(&format!("{}:", around.mod_id)).unwrap_or(m);
            if !m.contains(':') && !around.map_types.contains(own) && !around.lua {
                c.error(format!(
                    "{at}.map: the mod has no map type \"{m}\" ([map_types]: {}).",
                    one_of(&around.map_types)
                ));
            }
        }
        if !is_map {
            for (key, there) in [
                ("you", d.you.is_some()),
                ("people", !d.people.is_empty()),
                ("rooms", !d.rooms.is_empty()),
                ("walls", !d.walls.is_empty()),
                ("fights", !d.fights.is_empty()),
                ("allow", !d.allow.is_empty()),
            ] {
                if there {
                    c.error(format!("{at}.{key}: only on a map. Add map = \"<a map type>\" or floor = \"<a picture>\"."));
                }
            }
            if d.layers.is_empty() && !around.lua && d.overlay != Some(true) {
                c.warning(format!("{at}: no layers, map or floor, so it is black. Add layers = [{{ image = \"art/picture.png\" }}]."));
            }
        } else if !d.layers.is_empty() {
            c.error(format!("{at}.layers: a scene has layers or a map, not both. A picture to walk on is floor."));
        }
        if is_map && d.overlay == Some(true) {
            c.error(format!("{at}.overlay: a map can't lie over another scene; leave map and floor out of an overlay."));
        }
        if let Some(b) = d.before.as_ref().filter(|b| *b != "briefing") {
            c.error(format!("{at}.before: \"briefing\" (it opens where the Campaign's briefing would), not \"{b}\"."));
        }
        for a in d
            .allow
            .iter()
            .filter(|a| !["shooting", "orders"].contains(&a.as_str()))
        {
            c.error(format!(
                "{at}.allow: \"shooting\" or \"orders\", not \"{a}\"."
            ));
        }
        if let Some(w) = &d.when {
            c.conditions(&format!("{at}.when"), w);
        }
        let entry = |list: &str, i: usize| raw.get(list).and_then(|l| l.get(i));
        for (i, s) in d.spots.iter().enumerate() {
            let at = format!("{at}.spots[{}]", i + 1);
            c.keys(&at, entry("spots", i), &[SPOT, ACTION]);
            if s.at.is_none() && s.area.is_none() && s.points.is_none() {
                c.error(format!("{at}: needs a place: at = [x, y] (and r), box = [x0, y0, x1, y1] or points = [[x, y], ...]."));
            }
            if s.points.as_ref().is_some_and(|p| p.len() < 3) {
                c.error(format!("{at}.points: three corners or more."));
            }
            if s.object.is_some() && !is_map {
                c.error(format!(
                    "{at}.object: only on a map; on a picture add a layer."
                ));
            }
            if s.image.is_some() && s.object.is_none() {
                c.error(format!("{at}.image: the look of an object. Add object = \"crate\" (or another of the game's), or on a picture a layer."));
            }
            c.action(&at, &s.act, &d);
        }
        for (i, p) in d.people.iter().enumerate() {
            c.person(
                &format!("{at}.people[{}]", i + 1),
                p,
                &d,
                entry("people", i),
                false,
            );
        }
        match &d.you {
            Some(You::One(p)) => c.person(&format!("{at}.you"), p, &d, raw.get("you"), false),
            Some(You::Group(list)) => {
                for (i, p) in list.iter().enumerate() {
                    c.person(
                        &format!("{at}.you[{}]", i + 1),
                        p,
                        &d,
                        entry("you", i),
                        false,
                    );
                }
            }
            None => {}
        }
        for (name, t) in &d.talks {
            let at = format!("{at}.talks.{name}");
            let raw = raw.get("talks").and_then(|t| t.get(name));
            c.keys(&at, raw, &[&["name", "text", "choices"], ACTION]);
            c.action(&at, &t.act, &d);
            for (i, choice) in t.choices.iter().enumerate() {
                let at = format!("{at}.choices[{}]", i + 1);
                let raw = raw.and_then(|t| t.get("choices")).and_then(|l| l.get(i));
                c.keys(&at, raw, &[&["text", "tip", "to"], ACTION]);
                if choice.text.is_none() {
                    c.error(format!("{at}: needs text, what the player reads."));
                }
                if let Some(to) = choice.to.as_ref().filter(|to| !d.talks.contains_key(*to)) {
                    c.error(format!(
                        "{at}.to: the scene has no talks.{to} ({}).",
                        one_of(d.talks.keys())
                    ));
                }
                c.action(&at, &choice.act, &d);
            }
        }
        for (name, p) in &d.panels {
            let at = format!("{at}.panels.{name}");
            for (i, item) in p.items.iter().enumerate() {
                let at = format!("{at}.items[{}]", i + 1);
                let raw = raw
                    .get("panels")
                    .and_then(|t| t.get(name))
                    .and_then(|t| t.get("items"))
                    .and_then(|l| l.get(i));
                c.keys(
                    &at,
                    raw,
                    &[&["id", "name", "text", "left", "sold", "done"], ACTION],
                );
                if raw.and_then(|r| r.get("name")).is_none() {
                    c.error(format!("{at}: needs name, what the player reads."));
                }
                c.action(&at, &item.act, &d);
            }
        }
        for (name, f) in &d.fights {
            let at = format!("{at}.fights.{name}");
            let raw = raw.get("fights").and_then(|t| t.get(name));
            if f.foes.is_empty() {
                c.error(format!(
                    "{at}: needs foes, a list of people as in people, each with at."
                ));
            }
            for (i, p) in f.foes.iter().enumerate() {
                let raw = raw.and_then(|t| t.get("foes")).and_then(|l| l.get(i));
                c.person(&format!("{at}.foes[{}]", i + 1), p, &d, raw, true);
            }
            for (end, a) in [("won", &f.won), ("lost", &f.lost)] {
                if let Some(a) = a {
                    c.keys(
                        &format!("{at}.{end}"),
                        raw.and_then(|t| t.get(end)),
                        &[ACTION],
                    );
                    c.action(&format!("{at}.{end}"), a, &d);
                }
            }
        }
    }
    diags
}

/// Every key's own schema, by the table it is in (`scenes_keys.json`).
const KEYS: &str = include_str!("scenes_keys.json");

/// The JSON Schema of `[scenes]` in `qm.toml`.
pub fn scenes_schema() -> serde_json::Value {
    use serde_json::{json, Map, Value};
    let keys: Map<String, Value> = serde_json::from_str(KEYS).unwrap_or_default();
    // A table with the keys of these sections, and `inner` put into the ones that hold tables.
    let object = |sections: &[&str], inner: Vec<(&str, Value)>| {
        let mut props: Map<String, Value> = sections
            .iter()
            .filter_map(|s| keys.get(*s)?.as_object())
            .flat_map(|m| m.clone())
            .collect();
        for (key, shape) in inner {
            if let (Some(p), Some(shape)) = (
                props.get_mut(key).and_then(|p| p.as_object_mut()),
                shape.as_object(),
            ) {
                p.extend(shape.clone());
            }
        }
        json!({ "type": "object", "additionalProperties": false, "properties": props })
    };
    let list = |of: Value| json!({ "type": "array", "items": of });
    let table = |of: Value| json!({ "type": "object", "additionalProperties": of });
    let person = object(&["person", "action"], vec![]);
    let done = object(&["action"], vec![]);
    let foe = object(&["person", "foe", "action"], vec![]);
    let choice = object(&["choice", "action"], vec![]);
    let item = object(&["item", "action"], vec![]);
    let talk = object(&["talk", "action"], vec![("choices", list(choice))]);
    let panel = object(&["panel"], vec![("items", list(item))]);
    let fight = object(
        &["fight"],
        vec![("foes", list(foe)), ("won", done.clone()), ("lost", done)],
    );
    let scene = object(
        &["scene"],
        vec![
            ("layers", list(object(&["layer"], vec![]))),
            ("camera", object(&["camera"], vec![])),
            ("you", json!({ "oneOf": [person, list(person.clone())] })),
            ("people", list(person.clone())),
            ("spots", list(object(&["spot", "action"], vec![]))),
            ("rooms", list(object(&["room"], vec![]))),
            ("talks", table(talk)),
            ("panels", table(panel)),
            ("fights", table(fight)),
        ],
    );
    json!({
        "type": "object",
        "description": "Scenes, by name: places between battles, a picture to pick from or a map to walk on. Needs \"scenes\" in qm_features. See the modding wiki's Scenes page: https://gamiseus.github.io/wiki/scenes/",
        "propertyNames": { "pattern": "^[A-Za-z0-9_]+$" },
        "additionalProperties": scene
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r##"
[hub]
title = "The camp"
map = "yard"
music = "music/camp.ogg"
you = { at = [300, 360], name = "Miller" }
people = [
  { id = "smith", name = "Smith", at = [600, 300], does = "work", talk = "hello", says = ["Cold today."] },
  { squad = 1, at = [700, 300], does = "talk", with = "smith" },
  { route = [[100, 100], [400, 100]], loop = "back" },
]
spots = [
  { id = "gate", name = "Gate", box = [900, 300, 940, 420], needs = "pass", blocks = true, open = "chart" },
  { name = "Crates", at = [500, 500], object = "crate", panel = "shop" },
  { name = "Truck", at = [100, 600], when = ["pass", "!gone", "ExampleMod.ready()"], battle = "campaign" },
]
[hub.talks.hello]
text = ["Morning.", "What will it be?"]
choices = [{ text = "The pass", price = { money = 5 }, set = "pass", to = "hello" }, { text = "Nothing" }]
[hub.panels.shop]
title = "Stores"
items = [{ name = "Rations", price = { money = 2 }, left = 3, run = "ExampleMod.rations" }]
[hub.fights.raid]
foes = [{ at = [1200, 300], count = 3 }]
won = { set = "safe" }

[chart]
layers = [{ image = "art/stars.png", depth = 0.2, drift = [4, 0] }, { image = "art/chart.png" }]
spots = [{ name = "Town", points = [[0, 0], [90, 0], [90, 80]], zoom = true }]
"##;

    fn around() -> Around {
        Around {
            mod_id: "example_mod".into(),
            map_types: ["yard".to_string()].into(),
            resources: [("money".to_string(), true), ("tp".to_string(), false)].into(),
            lua: false,
        }
    }

    #[test]
    fn a_good_scene_passes() {
        let t: toml::Value = toml::from_str(GOOD).unwrap();
        let d = check_scenes("scenes", &t, &around());
        assert!(d.is_empty(), "{d:?}");
    }
}
