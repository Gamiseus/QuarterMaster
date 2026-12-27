//! The game's own things and their values by kind, under the keys a mod writes them with: what
//! QM Engine's inspector shows beside a mod's value.
//!
//! Numbers that stand in the game's Lua are read from the player's own game, so there is no copy
//! of them to keep in step. What the game works out as it runs has its lowest value and a note.

use crate::ops::engine::to_u32;
use crate::ops::outline::{side_name, ThingKind};
use crate::service::Service;
use qm_schema::faction::{vanilla, Side};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

/// Why a value is not the whole story.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum GameNote {
    /// This much and more: with the player's squad, the difficulty and the days gone by.
    Grows,
    /// Rolled between the two numbers each time.
    Rolled,
    /// Another number in Trench, Classic or the Campaign.
    ByMode,
    /// Drawn from a weapon pool or by dice.
    Drawn,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct GameValue {
    pub value: Value,
    pub note: Option<GameNote>,
}

/// One of the game's things.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct GameThing {
    pub id: String,
    pub name: Option<String>,
    /// What it is, where its name doesn't say it all.
    pub about: Option<String>,
    pub side: Option<String>,
    /// Its values by a mod's key for them, dotted (`stats.damage`).
    pub values: BTreeMap<String, GameValue>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct GameThings {
    pub things: Vec<GameThing>,
    /// False while the game's files are not read: values that stand in them are missing.
    pub game_read: bool,
}

impl GameThing {
    fn new(id: &str) -> Self {
        Self {
            id: id.to_string(),
            name: None,
            about: None,
            side: None,
            values: BTreeMap::new(),
        }
    }

    fn set(&mut self, key: &str, value: Value) {
        self.noted(key, value, None);
    }

    fn noted(&mut self, key: &str, value: Value, note: Option<GameNote>) {
        self.values
            .insert(key.to_string(), GameValue { value, note });
    }

    /// A text of the game's that is "Name, what it does" or "Name: what it does".
    fn name_and_text(&mut self, text: Option<&str>, split: char, key: &str) {
        let Some(text) = text else { return };
        let (name, rest) = text.split_once(split).unwrap_or((text, ""));
        self.name = Some(name.trim().to_string());
        self.set("name", json!(name.trim()));
        if !rest.trim().is_empty() {
            self.set(key, json!(rest.trim()));
        }
    }
}

impl Service {
    /// The game's things of this kind with their values; none for a kind it has no list of.
    pub fn engine_game_things(&self, kind: ThingKind) -> Arc<GameThings> {
        let vanilla = self.vanilla_files();
        let key = vanilla.as_ref().map_or(String::new(), |v| {
            v.info
                .as_ref()
                .map_or_else(|| v.game_version.clone(), |i| i.exe_sha256.clone())
        });
        if let Some(found) = self.engine_state().values.get(&(kind, key.clone())) {
            return found.clone();
        }
        let empty = HashMap::new();
        let files = vanilla.as_ref().map_or(&empty, |v| &v.files);
        let out = Arc::new(GameThings {
            things: things_of(kind, &GameLua::new(files)),
            game_read: vanilla.is_some(),
        });
        self.engine_state_mut()
            .values
            .insert((kind, key), out.clone());
        out
    }
}

// ---- Reading the game's Lua ----

struct GameLua<'a> {
    files: &'a HashMap<String, String>,
    texts: HashMap<&'a str, String>,
}

impl<'a> GameLua<'a> {
    fn new(files: &'a HashMap<String, String>) -> Self {
        let mut lua = Self {
            files,
            texts: HashMap::new(),
        };
        for line in lua.file("localisation.lua").lines() {
            if let Some((name, v)) = line.split_once('=') {
                if let Some((v, rest)) = lua_text(v.trim_start()) {
                    let rest = rest.trim();
                    if rest.is_empty() || rest.starts_with("--") {
                        lua.texts.insert(name.trim(), v);
                    }
                }
            }
        }
        lua
    }

    fn file(&self, name: &str) -> &'a str {
        let tail = format!("/{name}");
        self.files
            .iter()
            .find(|(p, _)| p.as_str() == name || p.replace('\\', "/").ends_with(&tail))
            .map_or("", |(_, t)| t.as_str())
    }

    fn text(&self, name: &str) -> Option<&str> {
        self.texts.get(name).map(String::as_str)
    }

    /// The table written after the first `start` in a file.
    fn table(&self, file: &str, start: &str) -> Value {
        let text = self.file(file);
        text.find(start)
            .and_then(|at| text.get(at + start.len()..))
            .and_then(|t| Literal::new(t).value())
            .unwrap_or(Value::Null)
    }

    /// The lines of a function that starts at the edge of a line, wherever it is.
    fn function(&self, name: &str) -> &'a str {
        let head = format!("function {name}(");
        let mut names: Vec<&String> = self.files.keys().collect();
        names.sort();
        for text in names.iter().filter_map(|n| self.files.get(*n)) {
            let mut from = 0;
            while let Some(at) = text.get(from..).and_then(|t| t.find(&head)) {
                let start = from + at;
                let before = text.get(..start).unwrap_or("");
                let before = before.strip_suffix("local ").unwrap_or(before);
                if before.is_empty() || before.ends_with('\n') {
                    let body = text.get(start..).unwrap_or("");
                    let len = body.find("\nend").unwrap_or(body.len());
                    return body.get(..len).unwrap_or("");
                }
                from = start + head.len();
            }
        }
        ""
    }
}

/// The text in quotes that `s` begins with, as Lua reads it, and what stands after it.
fn lua_text(s: &str) -> Option<(String, &str)> {
    let quote = s.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let mut out = String::new();
    let mut letters = s.char_indices().skip(1);
    while let Some((at, c)) = letters.next() {
        match c {
            '\\' => match letters.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                c => out.push(c),
            },
            c if c == quote => return Some((out, s.get(at + 1..)?)),
            c => out.push(c),
        }
    }
    None
}

/// A Lua literal: a number, a text, a switch, or a table of them.
struct Literal<'a> {
    s: &'a str,
}

impl<'a> Literal<'a> {
    fn new(s: &'a str) -> Self {
        Self { s }
    }

    fn skip(&mut self) {
        loop {
            self.s = self.s.trim_start();
            let Some(rest) = self.s.strip_prefix("--") else {
                return;
            };
            self.s = rest.find('\n').and_then(|n| rest.get(n..)).unwrap_or("");
        }
    }

    fn eat(&mut self, c: char) -> bool {
        self.skip();
        match self.s.strip_prefix(c) {
            Some(rest) => {
                self.s = rest;
                true
            }
            None => false,
        }
    }

    fn word(&mut self) -> &'a str {
        let end = self
            .s
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-')))
            .unwrap_or(self.s.len());
        let (w, rest) = self.s.split_at(end);
        self.s = rest;
        w
    }

    fn value(&mut self) -> Option<Value> {
        self.skip();
        if self.eat('{') {
            return self.table();
        }
        if self.s.starts_with(['"', '\'']) {
            let (text, rest) = lua_text(self.s)?;
            self.s = rest;
            return Some(json!(text));
        }
        match self.word() {
            "true" => Some(json!(true)),
            "false" => Some(json!(false)),
            w => number(w),
        }
    }

    fn table(&mut self) -> Option<Value> {
        let mut list = Vec::new();
        let mut map = serde_json::Map::new();
        while !self.eat('}') {
            let before = self.s;
            let key = if self.eat('[') {
                let k = self.value()?;
                self.eat(']');
                Some(k.as_str().map_or_else(|| k.to_string(), str::to_string))
            } else {
                let w = self.word();
                (!w.is_empty()).then(|| w.to_string())
            };
            match key.filter(|_| self.eat('=')) {
                Some(k) => {
                    map.insert(k, self.value()?);
                }
                None => {
                    self.s = before;
                    list.push(self.value()?);
                }
            }
            if !self.eat(',') {
                self.eat(';');
            }
        }
        Some(if map.is_empty() {
            Value::Array(list)
        } else {
            Value::Object(map)
        })
    }
}

/// A number as the file has it: `10` stays whole.
fn number(w: &str) -> Option<Value> {
    if let Ok(i) = w.parse::<i64>() {
        return Some(json!(i));
    }
    w.parse::<f64>()
        .ok()
        .filter(|f| f.is_finite())
        .map(|f| json!(f))
}

/// `....field = <literal>` lines of a function: the field and what is written.
fn assignments(body: &str) -> impl Iterator<Item = (&str, &str)> {
    body.lines().filter_map(|line| {
        let line = line.split("--").next().unwrap_or("").trim();
        let (left, right) = line.split_once('=')?;
        let field = left.trim_end().rsplit_once('.')?.1;
        (!right.starts_with('=')).then_some((field, right.trim()))
    })
}

/// The number a field is set to, `randNbr(n)` as from 1 to n; the first one that is one, with
/// a note when the function sets another later.
fn field_value(body: &str, field: &str) -> Option<GameValue> {
    let mut found: Option<GameValue> = None;
    for (_, right) in assignments(body).filter(|(f, _)| *f == field) {
        let rolled = right
            .strip_prefix("randNbr(")
            .and_then(|r| r.strip_suffix(')'))
            .and_then(|n| n.parse::<i64>().ok());
        let v = match (number(right), rolled) {
            (Some(n), _) => GameValue {
                value: n,
                note: None,
            },
            (None, Some(n)) => GameValue {
                value: json!([1, n]),
                note: Some(GameNote::Rolled),
            },
            _ => {
                if let Some(f) = &mut found {
                    f.note = Some(GameNote::ByMode);
                }
                continue;
            }
        };
        match &mut found {
            None => found = Some(v),
            Some(f) if f.value != v.value => f.note = Some(GameNote::ByMode),
            Some(_) => {}
        }
    }
    found
}

// ---- By kind ----

/// The numbers of an explosion: a mod's key, the game's field.
const EXPLOSION_FIELDS: &[(&str, &str)] = &[
    ("size", "size"),
    ("at_radius", "atRadius"),
    ("at_damage", "atDamage"),
    ("blast_radius", "blastRadius"),
    ("blast_damage", "blastDamage"),
    ("demo_radius", "demoRadius"),
    ("frag_radius", "fragRadius"),
    ("frag_damage", "fragDamage"),
    ("morale_hit", "moraleHit"),
    ("stun_range", "stunRange"),
    ("stun_time", "stunTime"),
];

/// A class's `bonus`: a mod's key and the game's field.
const CLASS_BONUS: &[(&str, &str)] = &[
    ("speed", "speed"),
    ("skill", "skill"),
    ("max_health", "maxHealth"),
    ("hth_damage", "hthDamage"),
    ("detect_range", "detectRange"),
    ("mine_detect_range", "mineDetectRange"),
];

fn things_of(kind: ThingKind, lua: &GameLua<'_>) -> Vec<GameThing> {
    let plain = |names: &[&str]| names.iter().map(|n| GameThing::new(n)).collect::<Vec<_>>();
    match kind {
        ThingKind::Weapon => weapons(lua),
        ThingKind::Vehicle => vehicles(lua),
        ThingKind::Explosion => explosions(lua),
        ThingKind::Class => classes(lua),
        ThingKind::Skill => skills(lua),
        ThingKind::Soldier => units(|unit, side, t| {
            t.set("frames", json!(vanilla::frames(side, unit)));
        }),
        ThingKind::SoldierNumbers => tagged(units(soldier_numbers)),
        ThingKind::Body => tagged(units(|_, _, t| {
            for (k, v) in [
                ("hit_chance", 1),
                ("cover_scale", 1),
                ("radius", 0),
                ("click", 25),
                ("ring", 1),
                ("obstruction", 1),
            ] {
                t.set(k, json!(v));
            }
        })),
        ThingKind::Buff => buffs(),
        ThingKind::Pool => pools(lua),
        ThingKind::Perk => numbered(lua, vanilla::GAME_PERKS, |t, n| {
            let text = lua.text(&format!("perkText{n}"));
            t.name_and_text(text, ':', "text");
        }),
        ThingKind::Ability => numbered(lua, vanilla::GAME_ABILITIES, |t, n| {
            if let Some(name) = lua.text(&format!("skillText_{n}")) {
                t.name = Some(name.to_string());
                t.set("name", json!(name));
            }
            if let Some(text) = lua.text(&format!("playerSkillText_{n}")) {
                let text = text.split_once(':').map_or(text, |(_, t)| t);
                t.set("text", json!(text.trim()));
            }
        }),
        ThingKind::Condition => numbered(lua, vanilla::GAME_CONDITIONS, |t, n| {
            if let Some(title) = lua.text(&format!("conditionTitle_{n}")) {
                t.name = Some(title.to_string());
                t.set("title", json!(title));
            }
            if let Some(text) = lua.text(&format!("conditionText_{n}")) {
                t.set("text", json!(text));
            }
        }),
        ThingKind::Ranks => {
            let mut t = GameThing::new("");
            t.set(
                "soldier",
                json!(["Private", "Private First Class", "Corporal", "Sergeant"]),
            );
            t.set(
                "officer",
                json!(["Second Lieutenant", "First Lieutenant", "Captain", "Major"]),
            );
            t.set("recruit", json!("Recruit"));
            t.set("cadet", json!("Cadet"));
            t.set("promotion_skill", json!([5, 10, 15]));
            vec![t]
        }
        ThingKind::Launcher => plain(vanilla::GAME_LAUNCHERS),
        ThingKind::Ordnance => vanilla::GAME_ORDNANCE
            .iter()
            .map(|(id, kinds, what)| {
                let mut t = GameThing::new(id);
                t.name = Some(short_name(what));
                t.about = Some(what.to_string());
                t.set("kind", json!(kinds));
                t
            })
            .collect(),
        ThingKind::GameMode => plain(vanilla::MODES),
        ThingKind::MapObjects => vanilla::GAME_OBJECTS
            .iter()
            .map(|o| GameThing::new(o.name))
            .collect(),
        ThingKind::Sound => vanilla::game_sounds()
            .iter()
            .map(|s| GameThing::new(s.name))
            .collect(),
        ThingKind::Text => {
            let mut names: Vec<_> = lua.texts.iter().collect();
            names.sort();
            names
                .into_iter()
                .map(|(name, text)| {
                    let mut t = GameThing::new(name);
                    t.set("", json!(text));
                    t
                })
                .collect()
        }
        _ => Vec::new(),
    }
}

fn units(fill: impl Fn(&str, Side, &mut GameThing)) -> Vec<GameThing> {
    let mut out = Vec::new();
    for side in [Side::Allied, Side::Axis] {
        for (unit, _) in vanilla::variants(side) {
            let mut t = GameThing::new(unit);
            t.side = Some(side_name(side).to_string());
            fill(unit, side, &mut t);
            out.push(t);
        }
    }
    out
}

/// Those the game has a tag for, which is what `[soldiers]` and `[bodies]` go by: `tank_crew` is
/// only a look.
fn tagged(mut units: Vec<GameThing>) -> Vec<GameThing> {
    units.retain(|t| !vanilla::CREW_UNITS.contains(&t.id.as_str()));
    units
}

/// A list the game numbers from 1.
fn numbered(
    _lua: &GameLua<'_>,
    names: &[&str],
    fill: impl Fn(&mut GameThing, u32),
) -> Vec<GameThing> {
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let mut t = GameThing::new(name);
            t.set("weight", json!(1));
            fill(&mut t, to_u32(i + 1));
            t
        })
        .collect()
}

/// What a unit's soldiers are made with (createAlliedSoldier, createGrunt, createFrenchy,
/// createPara and deploySarge in urb_engine.lua; spawnAxisTroops and the makers of ai.lua).
fn soldier_numbers(unit: &str, side: Side, t: &mut GameThing) {
    use GameNote::{ByMode, Drawn, Grows, Rolled};
    let allied = side == Side::Allied;
    let (health, skill, morale): ((i64, _), (Value, _), (i64, _)) = match (side, unit) {
        (Side::Allied, "sarge") => ((125, None), (json!(35), Some(Grows)), (30, None)),
        (Side::Allied, "para") => (
            (100, Some(ByMode)),
            (json!(40), Some(Grows)),
            (100, Some(ByMode)),
        ),
        (Side::Allied, "french") => (
            (75, Some(ByMode)),
            (json!(15), Some(ByMode)),
            (35, Some(ByMode)),
        ),
        (Side::Allied, "grunt") => (
            (100, Some(ByMode)),
            (json!([21, 45]), Some(Rolled)),
            (50, None),
        ),
        (Side::Allied, _) => ((100, None), (json!(30), None), (30, None)),
        (Side::Axis, "fj") => (
            (75, Some(Grows)),
            (json!(11), Some(Grows)),
            (75, Some(Grows)),
        ),
        (Side::Axis, "feld") => (
            (150, Some(Grows)),
            (json!(6), Some(Grows)),
            (75, Some(Grows)),
        ),
        (Side::Axis, "luft") => (
            (75, Some(Grows)),
            (json!(5), Some(Grows)),
            (50, Some(Grows)),
        ),
        (Side::Axis, "ss") => (
            (95, Some(Grows)),
            (json!(16), Some(Grows)),
            (95, Some(Grows)),
        ),
        (Side::Axis, "volks") => (
            (25, Some(Grows)),
            (json!(6), Some(Grows)),
            (25, Some(Grows)),
        ),
        (Side::Axis, "officer") => ((50, Some(Grows)), (json!(6), Some(Grows)), (100, None)),
        (Side::Axis, _) => (
            (50, Some(Grows)),
            (json!(6), Some(Grows)),
            (50, Some(Grows)),
        ),
    };
    let speed = match (side, unit) {
        (Side::Axis, "luft") => (75, None),
        (Side::Axis, "jager") => (95, None),
        (Side::Axis, "feld") | (Side::Allied, _) => (85, None),
        _ => (85, Some(ByMode)),
    };
    t.noted("stats.health", json!(health.0), health.1);
    t.noted("stats.skill", skill.0, skill.1);
    t.noted("stats.speed", json!(speed.0), speed.1);
    t.noted("stats.morale", json!(morale.0), morale.1);
    t.set("stats.detect_range", json!(1000));
    t.set(
        "stats.mine_detect_range",
        json!(if allied { 200 } else { 300 }),
    );
    t.set("stats.hth_damage", json!(100));
    let weapon = match (side, unit) {
        (Side::Allied, "sarge") => ("tommy", None),
        (Side::Allied, _) => ("m1", Some(Drawn)),
        (Side::Axis, "jager") => ("g33", None),
        (Side::Axis, _) => ("k98", Some(Drawn)),
    };
    t.noted("weapon", json!(weapon.0), weapon.1);
}

fn weapons(lua: &GameLua<'_>) -> Vec<GameThing> {
    let numbers = lua.table("weapons.lua", "Weapons.definitions =");
    let names = lua.table("weaponNames.lua", "return ");
    vanilla::WEAPONS
        .iter()
        .map(|(tag, _)| {
            let mut t = GameThing::new(tag);
            t.name = names.get(tag).and_then(Value::as_str).map(str::to_string);
            if let Some(n) = t.name.clone() {
                t.set("name", json!(n));
            }
            if let Some(text) = lua.text(&format!("weaponText_{tag}")) {
                t.set("description", json!(text));
            }
            if let Some(d) = numbers.get(tag).and_then(Value::as_object) {
                for (k, v) in d {
                    match k.as_str() {
                        "sound" => t.set("sound", v.clone()),
                        "magSprite" => t.set("mag_sprite", v.clone()),
                        "jammed" | "tag" => {}
                        k => t.set(&format!("stats.{k}"), v.clone()),
                    }
                }
                for (k, v) in [("stats.class", json!("")), ("stats.rgCapable", json!(0))] {
                    if !t.values.contains_key(k) {
                        t.set(k, v);
                    }
                }
            }
            t.set("top_sprite", json!(format!("top_{tag}")));
            t.set("side_sprite", json!(format!("side_{tag}")));
            t.set("reload_time", json!(5.7));
            if let Ok(Value::Object(b)) = serde_json::to_value(vanilla::game_behaviour(tag)) {
                for (k, v) in b {
                    t.set(&k, v);
                }
            }
            t
        })
        .collect()
}

fn vehicles(lua: &GameLua<'_>) -> Vec<GameThing> {
    let mut out = Vec::new();
    for side in [Side::Allied, Side::Axis] {
        for tag in vanilla::vehicles(side) {
            let mut t = GameThing::new(tag);
            t.side = Some(side_name(side).to_string());
            // A boxed one takes the settings of the one in it.
            let spawner = vanilla::vehicle_spawn(tag.trim_end_matches("Boxed"));
            let mut body = spawner.map_or("", |(f, _)| lua.function(f));
            if field_value(body, "health").is_none() && body.contains("spawnMobileArty(") {
                body = lua.function("spawnMobileArty");
            }
            for (name, field, _) in vanilla::VEHICLE_STATS {
                if let Some(v) = field_value(body, field) {
                    t.values.insert(format!("stats.{name}"), v);
                }
            }
            if !body.is_empty() {
                // standarize and vehicleHitBySmallArms, by tag.
                let at_dam = match *tag {
                    "sherman" | "churchill" => 125,
                    "tiger" | "panther" => 150,
                    "m10" | "m5" | "pak88" => 175,
                    _ => 75,
                };
                t.set("stats.at_dam", json!(at_dam));
                let kill = if *tag == "goliath" { 25 } else { 0 };
                t.set("stats.small_arms_kill", json!(kill));
                t.set("stats.crew_hit", json!(25));
            }
            let deflect = vanilla::GAME_DEFLECT.iter().find(|(d, _)| d == tag);
            t.set("deflect", json!(deflect.map_or(0.0, |(_, n)| *n)));
            out.push(t);
        }
    }
    out
}

fn explosions(lua: &GameLua<'_>) -> Vec<GameThing> {
    let body = lua.function("createExplosion");
    let mut out: Vec<GameThing> = vanilla::EXPLOSION_PRESETS
        .iter()
        .map(|(name, tag)| {
            let mut t = GameThing::new(name);
            t.name = Some(tag.to_string());
            t
        })
        .collect();
    // One branch for each tag: `if(tag == "mineExplosion") then`.
    let mut branches: Vec<(&str, &str)> = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find("if(tag == \"") {
        rest = rest.get(at + 11..).unwrap_or("");
        let tag = rest.split('"').next().unwrap_or("");
        let end = rest.find("if(tag == \"").unwrap_or(rest.len());
        branches.push((tag, rest.get(..end).unwrap_or("")));
    }
    for (tag, text) in branches {
        if field_value(text, "fragRadius").is_none() {
            continue;
        }
        let i = match out.iter().position(|t| t.name.as_deref() == Some(tag)) {
            Some(i) => i,
            None => {
                out.push(GameThing::new(tag));
                out.len() - 1
            }
        };
        for (key, field) in EXPLOSION_FIELDS {
            // Written twice in two of them: the last one holds.
            let last = assignments(text).filter(|(f, _)| f == field).last();
            if let Some(n) = last.and_then(|(_, v)| number(v)) {
                out[i].set(key, n);
            }
        }
        let crater = text
            .split("createCrater(")
            .nth(1)
            .and_then(|c| c.split_once(')'))
            .and_then(|(c, _)| c.rsplit_once(','))
            .and_then(|(_, n)| number(n.trim()));
        if let Some(n) = crater {
            out[i].set("crater", n);
        }
    }
    out
}

/// The class in `player.unlock.<class>[n] = "<tag>"`, the place in the list and the tag.
fn unlock_line(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim().strip_prefix("player.unlock.")?;
    let (class, rest) = rest.split_once('[')?;
    let tag = rest.split_once('"')?.1.split_once('"')?.0;
    Some((class, tag))
}

fn classes(lua: &GameLua<'_>) -> Vec<GameThing> {
    let engine = lua.file("urb_engine.lua");
    let picks = lua.function("specClick");
    vanilla::SPECS
        .iter()
        .map(|(class, text)| {
            let mut t = GameThing::new(class);
            t.side = Some("allied".to_string());
            t.name_and_text(lua.text(text), ',', "description");
            let unlocks: Vec<&str> = engine
                .lines()
                .filter_map(unlock_line)
                .filter(|(c, _)| c == class)
                .map(|(_, tag)| tag)
                .take(3)
                .collect();
            if unlocks.len() == 3 {
                t.set("unlocks", json!(unlocks));
            }
            let head = format!("if(spec == \"{class}\") then");
            let branch = picks.split(&head).nth(1).unwrap_or("");
            let end = branch.find("elseif(spec ==").unwrap_or(branch.len());
            let branch = branch.get(..end).unwrap_or("");
            if let Some(gun) = branch
                .split("weaponCreator(")
                .nth(1)
                .and_then(|w| w.split('"').nth(1))
            {
                t.set("start_weapon", json!(gun));
            }
            for (key, field) in CLASS_BONUS {
                for (_, right) in assignments(branch).filter(|(f, _)| f == field) {
                    let words: Vec<&str> = right.split_whitespace().collect();
                    if let [.., op, n] = words.as_slice() {
                        match (*op, number(n)) {
                            ("+", Some(n)) => t.set(&format!("bonus.{key}"), n),
                            ("*", Some(n)) => t.set(&format!("bonus.{key}"), n),
                            ("-", Some(n)) => {
                                let less = n.as_i64().map_or(Value::Null, |n| json!(-n));
                                t.set(&format!("bonus.{key}"), less);
                            }
                            _ => {}
                        }
                    }
                }
            }
            let texts: Vec<&str> = (1..=3)
                .filter_map(|n| lua.text(&format!("{class}_skillText_{n}")))
                .collect();
            if texts.len() == 3 {
                t.set("skills", json!(texts));
            }
            t.set("icon", json!(format!("spec_{class}")));
            t
        })
        .collect()
}

/// The 36 skill buttons, `<class>:<slot>`, with the seconds each waits after use.
fn skills(lua: &GameLua<'_>) -> Vec<GameThing> {
    // The clicks go by class, then by button: `spec == "rifle"`, `skill == 1`.
    let mut waits: HashMap<String, Value> = HashMap::new();
    let (mut class, mut slot) = (String::new(), String::new());
    for line in lua.function("skillClick").lines() {
        if let Some(c) = line.split("spec == \"").nth(1) {
            class = c.split('"').next().unwrap_or("").to_string();
            slot.clear();
        } else if let Some(n) = line.split("(skill == ").nth(1) {
            slot = n.chars().take_while(char::is_ascii_digit).collect();
        }
        if let Some((field, right)) = assignments(line).next() {
            if field == format!("skill{slot}Timer") {
                if let Some(n) = number(right) {
                    waits.entry(format!("{class}:{slot}")).or_insert(n);
                }
            }
        }
    }
    let mut out = Vec::new();
    for (class, _) in vanilla::SPECS {
        for slot in 1..=3 {
            let mut t = GameThing::new(&format!("{class}:{slot}"));
            t.side = Some("allied".to_string());
            t.name_and_text(
                lua.text(&format!("{class}_skillText_{slot}")),
                ',',
                "description",
            );
            t.set("icon", json!(format!("{class}_skill_{slot}")));
            t.set("unlock", json!(slot));
            if let Some(n) = waits.remove(&t.id) {
                t.set("cooldown", n);
            }
            out.push(t);
        }
    }
    out
}

fn buffs() -> Vec<GameThing> {
    let text = include_str!("../../../qm-core/src/patch/buffs_runtime.lua");
    let table = text
        .split("B.GAME =")
        .nth(1)
        .and_then(|t| Literal::new(t).value())
        .unwrap_or_default();
    vanilla::GAME_BUFFS
        .iter()
        .map(|name| {
            let mut t = GameThing::new(name);
            for (k, v) in table
                .get(name)
                .and_then(Value::as_object)
                .into_iter()
                .flatten()
            {
                t.set(k, v.clone());
            }
            t
        })
        .collect()
}

/// "the frag (each side's own)" as a name: "Frag".
fn short_name(what: &str) -> String {
    let s = what.split(" (").next().unwrap_or(what);
    let s = ["the ", "a "]
        .iter()
        .find_map(|a| s.strip_prefix(a))
        .unwrap_or(s);
    let mut letters = s.chars();
    letters
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(letters).collect())
}

fn pools(lua: &GameLua<'_>) -> Vec<GameThing> {
    let text = include_str!("../../../qm-core/src/patch/pools_runtime.lua");
    let table = text
        .split("P.WEAPON =")
        .nth(1)
        .and_then(|t| Literal::new(t).value())
        .unwrap_or_default();
    let mut out: Vec<GameThing> = Vec::new();
    for (name, what) in vanilla::POOLS.iter().chain(vanilla::ITEM_POOLS) {
        let mut t = GameThing::new(name);
        t.about = Some(what.to_string());
        let list = match *name {
            "loot" => lua.table("main.lua", "lootTable = "),
            "ammo_loot" => lua.table("main.lua", "ammoLoot = "),
            _ => table
                .get(name)
                .and_then(|p| p.get("list"))
                .cloned()
                .unwrap_or_default(),
        };
        if list.is_array() {
            t.set("only", list);
        }
        out.push(t);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads the game's sources beside the repository; without them there is nothing to check.
    #[test]
    fn reads_the_games_own_numbers() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../decompile_1.0a");
        let mut files = HashMap::new();
        for name in [
            "main.lua",
            "includes/weapons.lua",
            "includes/weaponNames.lua",
            "includes/localisation.lua",
            "includes/urb_engine.lua",
            "includes/mnb2.lua",
        ] {
            let Ok(text) = std::fs::read_to_string(format!("{root}/{name}")) else {
                return;
            };
            files.insert(name.to_string(), text.replace("\r\n", "\n"));
        }
        let lua = GameLua::new(&files);
        let get = |kind, id: &str, key: &str| {
            things_of(kind, &lua)
                .into_iter()
                .find(|t| t.id == id)
                .and_then(|t| t.values.get(key).map(|v| v.value.clone()))
        };
        for (kind, id, key, value) in [
            (ThingKind::Weapon, "tommy", "stats.damage", json!(110)),
            (ThingKind::Weapon, "k98", "name", json!("K98 rifle")),
            (
                ThingKind::Vehicle,
                "tiger",
                "stats.turret_speed",
                json!(0.19),
            ),
            (ThingKind::Vehicle, "sherman", "stats.smoke", json!([1, 4])),
            (ThingKind::Vehicle, "priest", "stats.health", json!(200)),
            (ThingKind::Vehicle, "bofor", "stats.health", json!(120)),
            (ThingKind::Explosion, "frag", "crater", json!(5)),
            (
                ThingKind::Explosion,
                "tigerExplosion",
                "at_damage",
                json!(200),
            ),
            (ThingKind::Class, "gunner", "bonus.speed", json!(-10)),
            (ThingKind::Class, "commando", "start_weapon", json!("sten")),
            (ThingKind::Skill, "rifle:1", "cooldown", json!(180)),
            (ThingKind::Buff, "charge", "damage_resist", json!(20)),
            (
                ThingKind::Text,
                "noSkillTrench",
                "",
                json!("Unit slot empty. \n Win games to gain more units."),
            ),
            (
                ThingKind::Condition,
                "rainy_day",
                "title",
                json!("RAINY DAY"),
            ),
        ] {
            assert_eq!(get(kind, id, key), Some(value), "{id}.{key}");
        }
        let abilities = things_of(ThingKind::Ability, &lua);
        assert_eq!(abilities[1].name.as_deref(), Some("Spirit of the 29th"));
        // Nothing is left without its numbers.
        for (kind, key, but) in [
            (ThingKind::Weapon, "stats.damage", 0),
            (ThingKind::Vehicle, "stats.health", 0),
            (ThingKind::Explosion, "frag_radius", 0),
            (ThingKind::Class, "unlocks", 0),
            (ThingKind::Perk, "name", 0),
            (ThingKind::Ability, "name", 0),
            (ThingKind::Condition, "text", 0),
            (ThingKind::Pool, "only", 1),
        ] {
            let all = things_of(kind, &lua);
            let bare: Vec<&str> = all
                .iter()
                .filter(|t| !t.values.contains_key(key))
                .map(|t| t.id.as_str())
                .collect();
            assert!(
                !all.is_empty() && bare.len() == but,
                "{kind:?} {key}: {bare:?}"
            );
        }
        assert_eq!(things_of(ThingKind::Explosion, &lua).len(), 39);
        // A name is there once, but for the plain soldiers of each side: QM Engine keys its rows by it.
        for kind in [
            ThingKind::Weapon,
            ThingKind::Vehicle,
            ThingKind::Explosion,
            ThingKind::Class,
            ThingKind::Skill,
            ThingKind::Soldier,
            ThingKind::SoldierNumbers,
            ThingKind::Body,
            ThingKind::Buff,
            ThingKind::Pool,
            ThingKind::Perk,
            ThingKind::Ability,
            ThingKind::Condition,
            ThingKind::Launcher,
            ThingKind::Ordnance,
            ThingKind::GameMode,
            ThingKind::MapObjects,
            ThingKind::Sound,
            ThingKind::Text,
        ] {
            let mut seen = std::collections::HashSet::new();
            let twice: Vec<String> = things_of(kind, &lua)
                .into_iter()
                .filter(|t| !seen.insert(t.id.clone()))
                .map(|t| t.id)
                .collect();
            let units = matches!(
                kind,
                ThingKind::Soldier | ThingKind::SoldierNumbers | ThingKind::Body
            );
            let expected: &[&str] = if units { &["base"] } else { &[] };
            assert_eq!(twice, expected, "{kind:?}");
        }
    }
}
