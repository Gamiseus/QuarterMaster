//! QM Engine's Outline: everything a workspace mod adds to the game or changes in it,
//! wherever it is written, with the lines it has and what it names. Texts the editor has not
//! saved yet are read in place of the files.
//!
//! A thing is found by its place in the file: [`TABLES`] says which top-level key holds what.
//! What a thing means, and whether it is right, stays with the loader's own checks.

use crate::error::QmResult;
use crate::ops::engine::{decode_text, is_patch_file, line_col, to_u32};
use crate::ops::studio::{StudioForm, StudioPatchKind, StudioPatchRef};
use crate::service::Service;
use qm_core::patch::loader::classify_asset_relative_path;
use qm_schema::faction::{vanilla, Side, FACTION_FILE};
use qm_schema::structures::STRUCTURES_FILE;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use toml_edit::{Document, Item, Table, TableLike, Value};

/// What a thing is.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, specta::Type,
)]
#[serde(rename_all = "snake_case")]
pub enum ThingKind {
    Mod,
    Patch,
    Override,
    AssetChoice,
    Faction,
    /// A unit of the game's soldiers: how it looks.
    Soldier,
    /// A unit of the game's soldiers: its numbers.
    SoldierNumbers,
    Class,
    Skill,
    Ranks,
    Names,
    Voices,
    Intro,
    StandardIssue,
    WeaponSwap,
    Launcher,
    Weapon,
    WeaponKind,
    Vehicle,
    VehicleVariant,
    Ordnance,
    Explosion,
    MapType,
    MapObjects,
    SpawnZone,
    Zone,
    Campaign,
    Condition,
    Wave,
    Civilians,
    Formation,
    Ability,
    Perk,
    Buff,
    Resource,
    Pool,
    Body,
    Hud,
    GameMode,
    Scene,
    Structure,
    Sprite,
    Sound,
    Text,
    Font,
    Option,
    Code,
    Particle,
    Decal,
    Ribbon,
}

/// A step into a file's tables: a key, or a place in a list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(untagged)]
pub enum KeyStep {
    Index(u32),
    Key(String),
}

/// A thing of this mod's that another one names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, specta::Type)]
pub struct ThingRef {
    pub kind: ThingKind,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct EngineThing {
    pub kind: ThingKind,
    /// How the mod names it; empty for a thing that has no id (a wave, a civilians group).
    pub id: String,
    /// The name players see, where it has one.
    pub name: Option<String>,
    pub file: String,
    /// Its place in a TOML file; empty for a file of its own and for one made by code.
    pub key: Vec<KeyStep>,
    /// 1-based; both 0 for a picture, a sound or a font.
    pub line: u32,
    pub end_line: u32,
    /// The game's thing it changes; none for a new one.
    pub replaces: Option<String>,
    /// What it starts from or belongs to, as written: a patch's game file, a weapon's
    /// `based_on`, a variant's vehicle, an option's type.
    pub of: Option<String>,
    /// The side it is for, where the file says so.
    pub side: Option<String>,
    /// How many parts it has: a unit's variants, a structure's zones, texts in a language file.
    pub count: Option<u32>,
    /// Set for a patch: where the patch editor finds it.
    pub patch: Option<StudioPatchRef>,
    /// Made by code while the game runs, by a call at `line`.
    pub by_code: bool,
    /// Things of this mod it names.
    pub uses: Vec<ThingRef>,
    /// Files of this mod it names.
    pub files: Vec<String>,
}

/// What a Lua file does that the Outline can't list as a thing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineCode {
    pub file: String,
    /// The events it listens to, in the order written.
    pub events: Vec<String>,
    /// The parts of `QM` it uses.
    pub uses: Vec<String>,
    /// How many things it makes whose id is worked out while the game runs.
    pub unnamed: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct EngineOutline {
    pub things: Vec<EngineThing>,
    pub code: Vec<EngineCode>,
    /// Files that can't be read as they are now (a TOML error): their things are missing.
    pub unread: Vec<String>,
}

/// A file as the editor holds it, not saved yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineText {
    pub path: String,
    pub text: String,
}

#[derive(Clone, Copy)]
pub(crate) enum Shape {
    /// `[key.<id>]`: one thing per key.
    Named,
    /// `[[key]]`: one thing per entry, its id under the first of these keys it has.
    List(&'static [&'static str]),
    /// The whole table is one thing.
    One,
}

const NO_ID: &[&str] = &[];

/// Which top-level table holds which things, in `qm.toml`, `qm/*.toml` and `faction.toml`.
pub(crate) const TABLES: &[(&str, Shape, ThingKind)] = &[
    ("manifest", Shape::One, ThingKind::Mod),
    ("overrides", Shape::List(&["patch"]), ThingKind::Override),
    (
        "asset_choices",
        Shape::List(&["key"]),
        ThingKind::AssetChoice,
    ),
    ("units", Shape::Named, ThingKind::Soldier),
    ("soldiers", Shape::Named, ThingKind::SoldierNumbers),
    ("classes", Shape::Named, ThingKind::Class),
    ("skills", Shape::List(NO_ID), ThingKind::Skill),
    ("ranks", Shape::One, ThingKind::Ranks),
    ("names", Shape::One, ThingKind::Names),
    ("voices", Shape::One, ThingKind::Voices),
    ("intro", Shape::One, ThingKind::Intro),
    ("standard_issue", Shape::One, ThingKind::StandardIssue),
    ("spawn_swap", Shape::One, ThingKind::WeaponSwap),
    ("launchers", Shape::Named, ThingKind::Launcher),
    (
        "weapons",
        Shape::List(&["tag", "reskin"]),
        ThingKind::Weapon,
    ),
    ("weapon_kinds", Shape::Named, ThingKind::WeaponKind),
    ("vehicles", Shape::List(&["reskin"]), ThingKind::Vehicle),
    (
        "vehicle_variants",
        Shape::List(&["id"]),
        ThingKind::VehicleVariant,
    ),
    (
        "ordnance",
        Shape::List(&["id", "replaces", "reskin"]),
        ThingKind::Ordnance,
    ),
    (
        "explosions",
        Shape::List(&["id", "replaces"]),
        ThingKind::Explosion,
    ),
    ("map_types", Shape::Named, ThingKind::MapType),
    ("map", Shape::One, ThingKind::MapObjects),
    ("spawn_zones", Shape::List(&["id"]), ThingKind::SpawnZone),
    ("campaign", Shape::One, ThingKind::Campaign),
    ("conditions", Shape::Named, ThingKind::Condition),
    ("waves", Shape::List(NO_ID), ThingKind::Wave),
    ("civilians", Shape::List(NO_ID), ThingKind::Civilians),
    ("formations", Shape::Named, ThingKind::Formation),
    ("abilities", Shape::Named, ThingKind::Ability),
    ("perks", Shape::Named, ThingKind::Perk),
    ("buffs", Shape::Named, ThingKind::Buff),
    ("resources", Shape::Named, ThingKind::Resource),
    ("pools", Shape::Named, ThingKind::Pool),
    ("bodies", Shape::Named, ThingKind::Body),
    ("hud", Shape::One, ThingKind::Hud),
    ("game_modes", Shape::List(&["id"]), ThingKind::GameMode),
    ("scenes", Shape::Named, ThingKind::Scene),
    ("sprites", Shape::Named, ThingKind::Sprite),
    ("sounds", Shape::Named, ThingKind::Sound),
    ("sound_lines", Shape::Named, ThingKind::Sound),
    ("strings", Shape::One, ThingKind::Text),
    ("text", Shape::One, ThingKind::Text),
    ("hooks", Shape::One, ThingKind::Code),
];

/// The parts of `QM` whose calls make or change things, and what of.
const CODE: &[(&str, ThingKind)] = &[
    ("Abilities", ThingKind::Ability),
    ("Bodies", ThingKind::Body),
    ("Buffs", ThingKind::Buff),
    ("Civilians", ThingKind::Civilians),
    ("Conditions", ThingKind::Condition),
    ("Decals", ThingKind::Decal),
    ("Explosions", ThingKind::Explosion),
    ("Formations", ThingKind::Formation),
    ("Maps", ThingKind::MapType),
    ("Mode", ThingKind::GameMode),
    ("Ordnance", ThingKind::Ordnance),
    ("Particles", ThingKind::Particle),
    ("Perks", ThingKind::Perk),
    ("Resources", ThingKind::Resource),
    ("Ribbons", ThingKind::Ribbon),
    ("Scenes", ThingKind::Scene),
    ("Skills", ThingKind::Skill),
    ("Spawns", ThingKind::SpawnZone),
    ("Structures", ThingKind::Structure),
    ("Vehicles", ThingKind::Vehicle),
    ("Weapons", ThingKind::Weapon),
    ("Zones", ThingKind::Zone),
];

/// The things a value under this key can name.
pub(crate) fn named_by(key: &str) -> &'static [ThingKind] {
    use ThingKind::*;
    match key {
        "ability" => &[Ability],
        "buff" | "buffs" | "effects" => &[Buff],
        "explosion" | "vehicle_burst" => &[Explosion],
        "fires" | "ordnance" | "drops" => &[Ordnance],
        "kind" => &[WeaponKind],
        "like" => &[WeaponKind, Buff, Condition, Weapon],
        "based_on" => &[Weapon, Explosion],
        "weapon" | "start_weapon" | "unlocks" | "default" | "keep" | "spawn_swap" => &[Weapon],
        "add" | "remove" | "only" | "weights" => &[Weapon],
        "unit" | "units" | "copy_from" => &[Soldier, SoldierNumbers],
        "class" | "classes" => &[Class],
        "vehicle" | "vehicles" | "swap" | "vehicle_swap" | "of" | "tag" => {
            &[Vehicle, VehicleVariant]
        }
        "formation" => &[Formation],
        "cost" | "price" | "drain" | "show" | "resource" => &[Resource],
        "builder" | "types" | "map" | "map_type" => &[MapType],
        "scene" | "go" | "open" | "first" => &[Scene],
        "zone" => &[SpawnZone, Zone],
        "hold" => &[Launcher],
        "object" | "members" | "structure" => &[Structure],
        "condition" | "not_with" => &[Condition],
        "submenu" | "option_id" => &[Option],
        _ => &[],
    }
}

/// The key a value counts as under: a swap's own name for each of its values
/// (`spawn_swap = { m1 = "my_gun" }`), a class's weapon in `standard_issue.classes`, the option
/// a `show_if` looks at.
pub(crate) fn key_of<'a>(under: &'a str, key: &'a str, is_text: bool) -> &'a str {
    match under {
        "spawn_swap" | "vehicle_swap" => under,
        "classes" if is_text => "weapon",
        "show_if" | "locked_if" if key == "id" => "option_id",
        _ => key,
    }
}

/// Whether the game has a thing of this kind under this name.
fn game_has(kind: ThingKind, id: &str) -> bool {
    match kind {
        ThingKind::Soldier | ThingKind::SoldierNumbers | ThingKind::Body => {
            vanilla::ALL_VARIANTS.contains(&id)
        }
        ThingKind::Class => vanilla::is_spec(id),
        ThingKind::Launcher => vanilla::GAME_LAUNCHERS.contains(&id),
        ThingKind::Weapon => vanilla::is_weapon(id),
        ThingKind::Vehicle => {
            vanilla::vehicle_side(id).is_some() || matches!(id, "all" | "allied" | "axis")
        }
        ThingKind::Condition => vanilla::game_condition(id).is_some(),
        ThingKind::Ability => vanilla::game_ability(id).is_some(),
        ThingKind::Perk => vanilla::game_perk(id).is_some(),
        ThingKind::Pool => vanilla::is_pool(id) || vanilla::is_item_pool(id),
        ThingKind::Sprite => vanilla::is_image(id),
        ThingKind::Sound => vanilla::is_game_sound(id),
        _ => false,
    }
}

impl Service {
    /// Everything the mod adds or changes. `unsaved`: files as the editor holds them.
    pub fn engine_outline(&self, folder: &str, unsaved: &[EngineText]) -> QmResult<EngineOutline> {
        let dir = self.engine_project_dir(folder)?;
        let files = self.engine_files(folder)?;
        let read = |path: &str| -> Option<String> {
            if let Some(t) = unsaved.iter().find(|t| t.path.eq_ignore_ascii_case(path)) {
                return Some(t.text.clone());
            }
            let bytes = std::fs::read(dir.join(path)).ok()?;
            decode_text(path, &bytes).ok().map(|f| f.text)
        };
        let globals = |path: &str| -> Option<String> {
            // The game's own path for it, whose image it stands in for.
            self.game_globals_of(path).into_iter().next()
        };
        Ok(outline_of(&files, &read, &globals))
    }
}

/// The outline of a mod with these files.
pub(crate) fn outline_of(
    files: &[String],
    read: &dyn Fn(&str) -> Option<String>,
    game_image: &dyn Fn(&str) -> Option<String>,
) -> EngineOutline {
    let mut out = EngineOutline {
        things: Vec::new(),
        code: Vec::new(),
        unread: Vec::new(),
    };
    // Names found in each thing, matched against the mod's own once all of them are known.
    let mut names: Vec<Vec<(String, String)>> = Vec::new();
    for path in files {
        let lower = path.to_ascii_lowercase();
        let is_toml = lower.ends_with(".toml");
        if is_patch_file(&lower)
            || lower == FACTION_FILE
            || lower == STRUCTURES_FILE
            || lower == "config.toml"
        {
            let Some(text) = read(path) else { continue };
            let Ok(doc) = Document::parse(text) else {
                out.unread.push(path.clone());
                continue;
            };
            let mut file = TomlFile::new(path, &doc);
            match lower.as_str() {
                STRUCTURES_FILE => file.named(doc.as_table(), &[], ThingKind::Structure),
                "config.toml" => file.options(doc.as_table()),
                FACTION_FILE => file.faction(doc.as_table()),
                _ => {
                    file.patches(doc.as_table());
                    file.tables(doc.as_table(), &[], None);
                }
            }
            out.things.append(&mut file.things);
            names.append(&mut file.names);
        } else if is_toml {
            continue;
        } else if lower == "mod.json" {
            if let Some(text) = read(path) {
                out.things.push(manifest_thing(path, &text));
                names.push(Vec::new());
            }
        } else if lower.starts_with("languages/") && lower.ends_with(".json") {
            if let Some(text) = read(path) {
                let count =
                    serde_json::from_str::<serde_json::Map<String, serde_json::Value>>(&text)
                        .map(|m| to_u32(m.len()))
                        .ok();
                let stem = path.rsplit('/').next().unwrap_or(path);
                let mut t = file_thing(ThingKind::Text, path, stem.trim_end_matches(".json"));
                t.end_line = to_u32(text.lines().count().max(1));
                t.line = 1;
                t.count = count;
                out.things.push(t);
                names.push(Vec::new());
            }
        } else if lower.ends_with(".lua") {
            if let Some(text) = read(path) {
                let (code, mut things, mut n) = read_lua(path, &text);
                out.code.push(code);
                out.things.append(&mut things);
                names.append(&mut n);
            }
        } else if let Some(asset) = classify_asset_relative_path(path) {
            let kind = match asset.category.as_str() {
                "sounds" | "sounds/vo" | "music" => ThingKind::Sound,
                "fonts" => ThingKind::Font,
                "text" => ThingKind::Text,
                _ => ThingKind::Sprite,
            };
            let stem = path.rsplit('/').next().unwrap_or(path);
            let stem = stem.rsplit_once('.').map_or(stem, |(s, _)| s);
            let mut t = file_thing(kind, path, stem);
            t.replaces = match kind {
                ThingKind::Sprite => {
                    game_image(path).or_else(|| vanilla::is_image(stem).then(|| stem.to_string()))
                }
                ThingKind::Sound => vanilla::is_game_sound(stem).then(|| stem.to_string()),
                _ => None,
            };
            out.things.push(t);
            names.push(Vec::new());
        }
    }
    link(&mut out.things, &names, files);
    out
}

/// Fills `uses` and `files` from the names each thing holds.
fn link(things: &mut [EngineThing], names: &[Vec<(String, String)>], files: &[String]) {
    let mut own: BTreeMap<String, BTreeSet<ThingKind>> = BTreeMap::new();
    for t in things.iter().filter(|t| !t.id.is_empty()) {
        own.entry(t.id.clone()).or_default().insert(t.kind);
    }
    let lower: Vec<String> = files.iter().map(|f| f.to_ascii_lowercase()).collect();
    for (t, names) in things.iter_mut().zip(names) {
        let mut uses = BTreeSet::new();
        let mut used_files = BTreeSet::new();
        for (key, value) in names {
            // "<mod id>:<id>" names the same thing from Lua.
            let short = value.rsplit_once(':').map_or(value.as_str(), |(_, s)| s);
            for id in [value.as_str(), short] {
                let Some(kinds) = own.get(id) else { continue };
                for k in named_by(key) {
                    if kinds.contains(k) && !(*k == t.kind && id == t.id) {
                        uses.insert(ThingRef {
                            kind: *k,
                            id: id.to_string(),
                        });
                    }
                }
            }
            files_named(value, files, &lower, &mut used_files);
        }
        used_files.remove(&t.file);
        t.uses = uses.into_iter().collect();
        t.files.extend(used_files);
        t.files.dedup();
    }
}

/// The files `value` names: one file, a folder's, or a numbered set by its prefix.
fn files_named(value: &str, files: &[String], lower: &[String], out: &mut BTreeSet<String>) {
    let v = value.trim_start_matches("./").replace('\\', "/");
    let v = v.trim_end_matches('/').to_ascii_lowercase();
    if v.len() < 3 || !v.contains(['/', '.']) || v.contains(['\n', '*']) {
        return;
    }
    let folder = format!("{v}/");
    for (f, l) in files.iter().zip(lower) {
        let numbered = || {
            l.rsplit_once('.').is_some_and(|(stem, _)| {
                v.contains('/') && stem.trim_end_matches(|c: char| c.is_ascii_digit()) == v
            })
        };
        if *l == v || l.starts_with(&folder) || numbered() {
            out.insert(f.clone());
        }
    }
}

fn file_thing(kind: ThingKind, file: &str, id: &str) -> EngineThing {
    EngineThing {
        kind,
        id: id.to_string(),
        name: None,
        file: file.to_string(),
        key: Vec::new(),
        line: 0,
        end_line: 0,
        replaces: None,
        of: None,
        side: None,
        count: None,
        patch: None,
        by_code: false,
        uses: Vec::new(),
        files: Vec::new(),
    }
}

fn manifest_thing(path: &str, text: &str) -> EngineThing {
    let v: serde_json::Value = serde_json::from_str(text).unwrap_or_default();
    let get = |k: &str| v.get(k).and_then(|x| x.as_str()).map(str::to_string);
    let mut t = file_thing(ThingKind::Mod, path, &get("id").unwrap_or_default());
    t.name = get("name");
    t.of = get("version");
    t.line = 1;
    t.end_line = to_u32(text.lines().count().max(1));
    t
}

/// One TOML file being read: where its tables start, and the things found.
struct TomlFile<'a> {
    path: &'a str,
    text: &'a str,
    /// Each `[table]` and `[[entry]]` line: where it starts and what it opens, in order.
    headers: Vec<(usize, Vec<KeyStep>)>,
    things: Vec<EngineThing>,
    names: Vec<Vec<(String, String)>>,
}

/// The entries of a list of tables, written either way, with where one written on a line starts.
fn entries_of(item: Option<&Item>) -> Vec<(&dyn TableLike, Option<usize>)> {
    match item {
        Some(Item::ArrayOfTables(a)) => a.iter().map(|t| (t as &dyn TableLike, None)).collect(),
        Some(Item::Value(Value::Array(a))) => a
            .iter()
            .filter_map(|v| {
                let t = v.as_inline_table()?;
                Some((t as &dyn TableLike, v.span().map(|s| s.start)))
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn own_table(t: &dyn TableLike) -> Table {
    t.iter().map(|(k, v)| (k.to_string(), v.clone())).collect()
}

fn key(s: &str) -> KeyStep {
    KeyStep::Key(s.to_string())
}

fn below(path: &[KeyStep], step: KeyStep) -> Vec<KeyStep> {
    let mut p = path.to_vec();
    p.push(step);
    p
}

fn headers_in(t: &Table, path: &[KeyStep], out: &mut Vec<(usize, Vec<KeyStep>)>) {
    for (k, item) in t.iter() {
        let p = below(path, key(k));
        match item {
            Item::Table(sub) => {
                if let Some(s) = sub
                    .span()
                    .filter(|_| !sub.is_implicit() && !sub.is_dotted())
                {
                    out.push((s.start, p.clone()));
                }
                headers_in(sub, &p, out);
            }
            Item::ArrayOfTables(a) => {
                for (i, sub) in a.iter().enumerate() {
                    let q = below(&p, KeyStep::Index(to_u32(i)));
                    if let Some(s) = sub.span() {
                        out.push((s.start, q.clone()));
                    }
                    headers_in(sub, &q, out);
                }
            }
            _ => {}
        }
    }
}

/// Where the last value written in `item` ends.
fn last_byte(item: &Item) -> usize {
    match item {
        Item::Value(v) => v.span().map_or(0, |s| s.end),
        Item::Table(t) => t.iter().map(|(_, i)| last_byte(i)).max().unwrap_or(0),
        Item::ArrayOfTables(a) => a
            .iter()
            .flat_map(|t| t.iter().map(|(_, i)| last_byte(i)))
            .max()
            .unwrap_or(0),
        Item::None => 0,
    }
}

fn str_of<'a>(t: &'a dyn TableLike, k: &str) -> Option<&'a str> {
    t.get(k).and_then(Item::as_str)
}

/// Every text in `item` with the key it is under. A key of a table inside one counts as text
/// under that table's key (`cost = { supplies = 2 }`: `cost`, `supplies`).
fn collect_names(under: &str, item: &Item, out: &mut Vec<(String, String)>) {
    fn value(under: &str, v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::String(s) => out.push((under.to_string(), s.value().clone())),
            Value::Array(a) => a.iter().for_each(|x| value(under, x, out)),
            Value::InlineTable(t) => {
                for (k, x) in t.iter() {
                    out.push((under.to_string(), k.to_string()));
                    value(key_of(under, k, x.is_str()), x, out);
                }
            }
            _ => {}
        }
    }
    match item {
        Item::Value(v) => value(under, v, out),
        Item::Table(t) => {
            for (k, i) in t.iter() {
                out.push((under.to_string(), k.to_string()));
                collect_names(key_of(under, k, i.is_str()), i, out);
            }
        }
        Item::ArrayOfTables(a) => {
            for t in a.iter() {
                for (k, i) in t.iter() {
                    collect_names(k, i, out);
                }
            }
        }
        Item::None => {}
    }
}

impl<'a> TomlFile<'a> {
    fn new(path: &'a str, doc: &'a Document<String>) -> Self {
        let mut headers = Vec::new();
        headers_in(doc.as_table(), &[], &mut headers);
        headers.sort_by_key(|(at, _)| *at);
        Self {
            path,
            text: doc.raw(),
            headers,
            things: Vec::new(),
            names: Vec::new(),
        }
    }

    /// The first and last line of what is at `path`: its tables, else its `key = value`.
    fn lines(&self, path: &[KeyStep], key_at: Option<usize>, item: &Item) -> (u32, u32) {
        let first = self.headers.iter().position(|(_, p)| p.starts_with(path));
        let (start, end) = match first {
            Some(i) => {
                let next = self.headers[i..].iter().find(|(_, p)| !p.starts_with(path));
                let until = next.map_or(self.text.len(), |(at, _)| *at);
                // Not the blank lines and comments above the next table.
                let body = self.text.get(self.headers[i].0..until).unwrap_or("");
                let mut len = 0;
                let mut at = 0;
                for line in body.split_inclusive('\n') {
                    at += line.len();
                    let t = line.trim();
                    if !t.is_empty() && !t.starts_with('#') {
                        len = at - (line.len() - line.trim_end().len());
                    }
                }
                (self.headers[i].0, self.headers[i].0 + len)
            }
            None => {
                let end = last_byte(item);
                let start = key_at.unwrap_or(end);
                (start, end.max(start))
            }
        };
        (
            line_col(self.text, start).0,
            line_col(self.text, end.max(start)).0,
        )
    }

    fn add(
        &mut self,
        kind: ThingKind,
        id: &str,
        path: Vec<KeyStep>,
        key_at: Option<usize>,
        item: &Item,
    ) -> &mut EngineThing {
        let (line, end_line) = self.lines(&path, key_at, item);
        let mut t = file_thing(kind, self.path, id);
        t.line = line;
        t.end_line = end_line;
        t.replaces = (!id.is_empty() && game_has(kind, id)).then(|| id.to_string());
        if let Some(table) = item.as_table_like() {
            t.name = ["name", "title", "label"]
                .iter()
                .find_map(|k| str_of(table, k))
                .map(str::to_string);
            t.of = ["based_on", "of", "like"]
                .iter()
                .find_map(|k| str_of(table, k))
                .map(str::to_string);
            t.side = str_of(table, "side").map(str::to_string);
            t.count = count_of(kind, table);
        }
        let mut names = Vec::new();
        let under = match path.last() {
            Some(KeyStep::Key(k)) => k.as_str(),
            _ => "",
        };
        collect_names(under, item, &mut names);
        t.key = path;
        self.names.push(names);
        self.things.push(t);
        let last = self.things.len() - 1;
        &mut self.things[last]
    }

    /// One thing for each key of `t` that holds a table or a value.
    fn named(&mut self, t: &dyn TableLike, path: &[KeyStep], kind: ThingKind) {
        for (k, item) in t.iter() {
            let at = t.get_key_value(k).and_then(|(k, _)| k.span());
            let p = below(path, key(k));
            self.add(kind, k, p, at.map(|s| s.start), item);
        }
    }

    /// The things under the tables of [`TABLES`] in `t`.
    fn tables(&mut self, t: &Table, path: &[KeyStep], side: Option<&str>) {
        let from = self.things.len();
        for (name, shape, kind) in TABLES {
            let Some((k, item)) = t.get_key_value(name) else {
                continue;
            };
            let at = k.span().map(|s| s.start);
            let p = below(path, key(name));
            // `[vehicles.<tag>]` in qm.toml, `[[vehicles]]` in faction.toml.
            let shape = match (shape, item) {
                (Shape::List(_), Item::Table(_)) => Shape::Named,
                (Shape::List(_), Item::Value(v)) if v.is_inline_table() => Shape::Named,
                (s, _) => *s,
            };
            match shape {
                Shape::Named => {
                    if let Some(sub) = item.as_table_like() {
                        self.named(sub, &p, *kind);
                    }
                }
                Shape::One => {
                    self.add(*kind, "", p, at, item);
                }
                Shape::List(ids) => self.list(item, &p, at, ids, *kind),
            }
        }
        for t in &mut self.things[from..] {
            t.side = t.side.take().or_else(|| side.map(str::to_string));
        }
    }

    fn list(
        &mut self,
        item: &Item,
        path: &[KeyStep],
        at: Option<usize>,
        ids: &[&str],
        kind: ThingKind,
    ) {
        // `[[key]]` entries, or `key = [{ ... }]`.
        let entries: Vec<(Item, Option<usize>)> = match item {
            Item::ArrayOfTables(a) => a
                .iter()
                .map(|t| (Item::Table(t.clone()), t.span().map(|s| s.start)))
                .collect(),
            Item::Value(Value::Array(a)) => a
                .iter()
                .map(|v| (Item::Value(v.clone()), v.span().map(|s| s.start).or(at)))
                .collect(),
            _ => return,
        };
        for (i, (entry, at)) in entries.iter().enumerate() {
            let Some(t) = entry.as_table_like() else {
                continue;
            };
            let found = ids.iter().find_map(|k| Some((*k, str_of(t, k)?)));
            let id = match (kind, found) {
                // A class's skill button goes by its class and slot.
                (ThingKind::Skill, _) => {
                    let slot = t.get("slot").and_then(Item::as_integer);
                    match (str_of(t, "class"), slot) {
                        (Some(c), Some(n)) => format!("{c}:{n}"),
                        (Some(c), None) => c.to_string(),
                        _ => String::new(),
                    }
                }
                (_, Some((_, id))) => id.to_string(),
                _ => String::new(),
            };
            let p = below(path, KeyStep::Index(to_u32(i)));
            let replaces = match kind {
                ThingKind::Skill => id
                    .rsplit_once(':')
                    .filter(|(_, n)| matches!(*n, "1" | "2" | "3"))
                    .map(|_| id.clone()),
                // A weapon with a tag of its own is new, whatever it is based on.
                ThingKind::Weapon | ThingKind::Vehicle => str_of(t, "reskin").map(str::to_string),
                _ => str_of(t, "replaces").map(str::to_string),
            };
            let by_replaces = found.is_some_and(|(k, _)| k == "replaces");
            let thing = self.add(kind, &id, p, *at, entry);
            thing.replaces = replaces.or_else(|| by_replaces.then(|| id.clone()));
        }
    }

    fn patches(&mut self, t: &Table) {
        let patch = |form, kind, index| StudioPatchRef {
            file: self.path.to_string(),
            form,
            kind,
            index: to_u32(index),
        };
        let mut found = Vec::new();
        // Patch Studio changes the ones with a header; one written on a line is changed in the file.
        for (i, (entry, start)) in entries_of(t.get("patches")).into_iter().enumerate() {
            for kind in StudioPatchKind::ALL {
                let item = entry.get(kind.key());
                let Some(body) = item.and_then(Item::as_table_like) else {
                    continue;
                };
                let p = vec![key("patches"), KeyStep::Index(to_u32(i))];
                let headed = start.is_none() && item.is_some_and(Item::is_table);
                let at = headed.then(|| patch(StudioForm::Long, kind, i));
                found.push((p, own_table(body), start, at));
            }
        }
        for kind in StudioPatchKind::ALL {
            for (i, (body, start)) in entries_of(t.get(kind.key())).into_iter().enumerate() {
                let p = vec![key(kind.key()), KeyStep::Index(to_u32(i))];
                let at = start.is_none().then(|| patch(StudioForm::Short, kind, i));
                found.push((p, own_table(body), start, at));
            }
        }
        for (p, body, start, at) in found {
            let id = str_of(&body, "id").unwrap_or("").to_string();
            let target = match body.get("target") {
                Some(Item::Value(Value::Array(a))) => {
                    a.get(0).and_then(Value::as_str).map(str::to_string)
                }
                Some(i) => i.as_str().map(str::to_string),
                None => None,
            };
            let thing = self.add(ThingKind::Patch, &id, p, start, &Item::Table(body));
            thing.of = target;
            thing.patch = at;
        }
    }

    fn options(&mut self, t: &Table) {
        for list in ["options", "keybinds"] {
            if let Some(item) = t.get(list) {
                self.list(item, &[key(list)], None, &["id"], ThingKind::Option);
            }
        }
        for thing in &mut self.things {
            let [KeyStep::Key(list), KeyStep::Index(i)] = thing.key.as_slice() else {
                continue;
            };
            thing.of = if list == "keybinds" {
                Some("keybind".to_string())
            } else {
                t.get(list)
                    .and_then(Item::as_array_of_tables)
                    .and_then(|a| a.get(*i as usize))
                    .and_then(|o| str_of(o, "type"))
                    .map(str::to_string)
            };
        }
    }

    fn faction(&mut self, root: &Table) {
        // One side in the whole file, a block for each side, or the older halves.
        let blocks = root.get("faction").and_then(Item::as_array_of_tables);
        if let Some(blocks) = blocks {
            for (i, b) in blocks.iter().enumerate() {
                let p = vec![key("faction"), KeyStep::Index(to_u32(i))];
                self.faction_block(b, p, None);
            }
        } else if root.contains_key("id") || root.contains_key("replaces") {
            let side = str_of(root, "replaces").map(str::to_string);
            let first = self.headers.first().map_or(self.text.len(), |(at, _)| *at);
            let head = self.text.get(..first).unwrap_or("").trim_end();
            let mut t = file_thing(
                ThingKind::Faction,
                self.path,
                str_of(root, "id").unwrap_or(""),
            );
            t.name = str_of(root, "name").map(str::to_string);
            t.line = 1;
            t.end_line = line_col(self.text, head.len()).0;
            t.replaces = side.clone();
            t.side = side.clone();
            self.things.push(t);
            self.names.push(Vec::new());
            for half in ["allied", "axis"] {
                if let Some(t) = root.get(half).and_then(Item::as_table) {
                    self.faction_block(t, vec![key(half)], Some(half));
                }
            }
            self.tables(root, &[], side.as_deref());
            return;
        }
        // What both blocks share.
        self.tables(root, &[], None);
    }

    fn faction_block(&mut self, t: &Table, path: Vec<KeyStep>, half: Option<&str>) {
        let side = str_of(t, "replaces").or(half).map(str::to_string);
        let mut own = t.clone();
        // Its own keys only: the tables inside are things of their own.
        for (name, _, _) in TABLES {
            own.remove(name);
        }
        let id = str_of(t, "id").or(half).unwrap_or("").to_string();
        let thing = self.add(
            ThingKind::Faction,
            &id,
            path.clone(),
            None,
            &Item::Table(own),
        );
        thing.replaces = side.clone();
        thing.side = side.clone();
        self.tables(t, &path, side.as_deref());
    }
}

/// How many parts a thing has, where a number says something about it.
fn count_of(kind: ThingKind, t: &dyn TableLike) -> Option<u32> {
    let len = |k: &str| {
        let item = t.get(k)?;
        match item {
            Item::ArrayOfTables(a) => Some(a.len()),
            Item::Table(x) => Some(x.len()),
            Item::Value(Value::Array(a)) => Some(a.len()),
            Item::Value(Value::InlineTable(x)) => Some(x.len()),
            _ => None,
        }
    };
    let n = match kind {
        ThingKind::Soldier => len("variants"),
        ThingKind::Vehicle | ThingKind::VehicleVariant => len("turrets"),
        ThingKind::Structure => len("zones"),
        ThingKind::MapType => len("groups"),
        ThingKind::Wave => len("units"),
        ThingKind::Civilians => len("looks"),
        ThingKind::Pool => len("add"),
        ThingKind::Hud => len("buttons"),
        ThingKind::Campaign => len("maps"),
        ThingKind::MapObjects => len("objects").or_else(|| len("place")),
        ThingKind::Sound => len("files"),
        ThingKind::Text | ThingKind::WeaponSwap => Some(t.len()),
        _ => None,
    };
    n.map(to_u32)
}

// ---- Lua ----

/// A `QM.<part>.<call>(...)` in a Lua file.
struct QmCall {
    part: String,
    call: String,
    line: u32,
    end_line: u32,
    /// The first argument when it is a text, a name with a text in this file, or a table
    /// with an `id`.
    id: Option<String>,
    /// The texts written among its arguments, with the key each is given to.
    names: Vec<(String, String)>,
}

/// What one token of Lua is; comments and blanks are left out.
#[derive(Debug, PartialEq)]
enum Tok<'a> {
    Name(&'a str),
    Text(String),
    Mark(char),
}

/// The tokens of a Lua file with the line each is on.
fn lua_tokens(text: &str) -> Vec<(Tok<'_>, u32)> {
    let b = text.as_bytes();
    // `[[`, `[==[`: the bytes of the opening bracket.
    let long = |i: usize| -> Option<usize> {
        let mut n = i + 1;
        while b.get(n) == Some(&b'=') {
            n += 1;
        }
        (b.get(i) == Some(&b'[') && b.get(n) == Some(&b'[')).then_some(n - i + 1)
    };
    let close = |i: usize, open: usize| -> (usize, usize) {
        let end = format!("]{}]", "=".repeat(open - 2));
        match text.get(i + open..).and_then(|r| r.find(&end)) {
            Some(n) => (i + open + n, i + open + n + end.len()),
            None => (text.len(), text.len()),
        }
    };
    let mut out = Vec::new();
    let mut line = 1;
    let mut i = 0;
    while let Some(&c) = b.get(i) {
        let from = i;
        match c {
            b'-' if b.get(i + 1) == Some(&b'-') => {
                i = match long(i + 2) {
                    Some(open) => close(i + 2, open).1,
                    None => text
                        .get(i..)
                        .and_then(|r| r.find('\n'))
                        .map_or(text.len(), |n| i + n),
                };
            }
            b'[' if long(i).is_some() => {
                let open = long(i).unwrap_or(2);
                let (end, next) = close(i, open);
                let t = text.get(i + open..end).unwrap_or("").to_string();
                out.push((Tok::Text(t), line));
                i = next;
            }
            b'"' | b'\'' => {
                let mut t = Vec::new();
                i += 1;
                while let Some(&d) = b.get(i) {
                    i += 1;
                    match d {
                        b'\\' => {
                            t.extend(b.get(i));
                            i += 1;
                        }
                        b'\n' => break,
                        _ if d == c => break,
                        _ => t.push(d),
                    }
                }
                out.push((Tok::Text(String::from_utf8_lossy(&t).into_owned()), line));
            }
            _ if c.is_ascii_alphanumeric() || c == b'_' => {
                while b
                    .get(i)
                    .is_some_and(|d| d.is_ascii_alphanumeric() || *d == b'_')
                {
                    i += 1;
                }
                out.push((Tok::Name(text.get(from..i).unwrap_or("")), line));
            }
            _ => {
                if !c.is_ascii_whitespace() && c.is_ascii() {
                    out.push((Tok::Mark(c as char), line));
                }
                i += 1;
            }
        }
        i = i.min(text.len());
        line += to_u32(b[from..i].iter().filter(|x| **x == b'\n').count());
    }
    out
}

fn qm_calls(text: &str) -> Vec<QmCall> {
    let toks = lua_tokens(text);
    let mark = |i: usize, c: char| toks.get(i).is_some_and(|(t, _)| *t == Tok::Mark(c));
    let name = |i: usize| match toks.get(i) {
        Some((Tok::Name(n), _)) => Some(*n),
        _ => None,
    };
    let string = |i: usize| match toks.get(i) {
        Some((Tok::Text(s), _)) => Some(s.as_str()),
        _ => None,
    };
    // `local MODE = "..."`, for a call that names it.
    let mut constants: BTreeMap<&str, &str> = BTreeMap::new();
    for i in 0..toks.len() {
        if name(i) == Some("local") && mark(i + 2, '=') {
            if let (Some(n), Some(s)) = (name(i + 1), string(i + 3)) {
                constants.insert(n, s);
            }
        }
    }
    let mut out = Vec::new();
    for i in 0..toks.len() {
        if name(i) != Some("QM") || !mark(i + 1, '.') || !mark(i + 3, '.') || !mark(i + 5, '(') {
            continue;
        }
        let (Some(part), Some(call)) = (name(i + 2), name(i + 4)) else {
            continue;
        };
        let mut depth = 0;
        let mut end = i + 5;
        let mut names = Vec::new();
        let mut in_table = None;
        for j in i + 5..toks.len() {
            match &toks[j].0 {
                Tok::Mark('(' | '{' | '[') => depth += 1,
                Tok::Mark(')' | '}' | ']') => depth -= 1,
                Tok::Text(s) => {
                    let k = if mark(j - 1, '=') {
                        name(j - 2).unwrap_or("")
                    } else {
                        ""
                    };
                    if k == "id" && depth == 2 && in_table.is_none() && mark(i + 6, '{') {
                        in_table = Some(s.clone());
                    }
                    names.push((k.to_string(), s.clone()));
                }
                _ => {}
            }
            end = j;
            if depth == 0 {
                break;
            }
        }
        let id = string(i + 6)
            .map(str::to_string)
            .or_else(|| {
                name(i + 6)
                    .and_then(|n| constants.get(n))
                    .map(|s| s.to_string())
            })
            .or(in_table);
        out.push(QmCall {
            part: part.to_string(),
            call: call.to_string(),
            line: toks[i].1,
            end_line: toks[end].1,
            id,
            names,
        });
    }
    out
}

type Names = Vec<(String, String)>;

fn read_lua(path: &str, text: &str) -> (EngineCode, Vec<EngineThing>, Vec<Names>) {
    let mut code = EngineCode {
        file: path.to_string(),
        events: Vec::new(),
        uses: Vec::new(),
        unnamed: 0,
    };
    let stem = path.rsplit('/').next().unwrap_or(path);
    let mut whole = file_thing(ThingKind::Code, path, stem);
    whole.line = 1;
    whole.end_line = to_u32(text.lines().count().max(1));
    let mut whole_names = Vec::new();
    let mut things = Vec::new();
    let mut names: Vec<Names> = Vec::new();
    for c in qm_calls(text) {
        if !code.uses.contains(&c.part) {
            code.uses.push(c.part.clone());
        }
        if c.part == "Events" && c.call == "on" {
            code.events.extend(c.id.clone());
        }
        let kind = CODE.iter().find(|(p, _)| *p == c.part).map(|(_, k)| *k);
        let makes = matches!(
            c.call.as_str(),
            "define" | "register" | "add" | "set" | "kind" | "variant"
        );
        let Some(kind) = kind.filter(|_| makes) else {
            whole_names.extend(c.names);
            continue;
        };
        let kind = match (c.part.as_str(), c.call.as_str()) {
            ("Weapons", "kind") => ThingKind::WeaponKind,
            ("Vehicles", "variant") => ThingKind::VehicleVariant,
            _ => kind,
        };
        let mut id = c.id.clone();
        let mut of = None;
        if kind == ThingKind::VehicleVariant {
            // (tag, id, keys): the id is the second text.
            of = id.take();
            id = c
                .names
                .get(1)
                .filter(|(k, _)| k.is_empty())
                .map(|(_, s)| s.clone());
        } else if kind == ThingKind::Skill {
            id = c
                .names
                .iter()
                .find(|(k, _)| k == "class")
                .map(|(_, s)| s.clone());
        }
        let Some(id) = id else {
            code.unnamed += 1;
            whole_names.extend(c.names);
            continue;
        };
        let mut t = file_thing(kind, path, &id);
        t.name = c
            .names
            .iter()
            .find(|(k, _)| matches!(k.as_str(), "name" | "title"))
            .map(|(_, s)| s.clone());
        t.of = of;
        t.replaces = game_has(kind, &id).then(|| id.clone());
        t.line = c.line;
        t.end_line = c.end_line;
        t.by_code = true;
        things.push(t);
        names.push(c.names);
    }
    // The file itself, first: it names what the rest of it names.
    for (t, _) in lua_tokens(text) {
        if let Tok::Text(s) = t {
            if s.contains(['/', '.']) {
                whole_names.push((String::new(), s));
            }
        }
    }
    things.insert(0, whole);
    names.insert(0, whole_names);
    (code, things, names)
}

/// The side of the game's thing, as files write it.
pub(crate) fn side_name(side: Side) -> &'static str {
    match side {
        Side::Allied => "allied",
        Side::Axis => "axis",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outline(files: &[(&str, &str)]) -> EngineOutline {
        let names: Vec<String> = files.iter().map(|(p, _)| p.to_string()).collect();
        let read = |p: &str| {
            files
                .iter()
                .find(|(n, _)| *n == p)
                .map(|(_, t)| t.to_string())
        };
        outline_of(&names, &read, &|_| None)
    }

    #[test]
    fn lists_things_with_their_lines_and_links() {
        let qm = "# header\n[manifest]\nname = \"X\"\n\n# the gun\n[[weapons]]\ntag = \"long_gun\"\nbased_on = \"m1\"\ntop_sprite = \"art/long.png\"\nkind = \"quiet\"\n\n[weapons.stats]\ndamage = 90\n\n# next\n[weapon_kinds]\nquiet = { suppressed = true }\n\n[vehicles.tiger.stats]\nhealth = 500\n\n[[pattern]]\nid = \"p1\"\ntarget = \"main.lua\"\npattern = \"a\"\npayload = \"[weapons]\"\n";
        let lua = "local MODE = \"example_mod:night\"\n-- QM.Buffs.define(\"no\")\nQM.Mode.define(MODE, {\n  title = \"Night\",\n})\nQM.Buffs.define(name_of(1), {})\nQM.Events.on(\"soldier_spawned\", f)\n";
        let o = outline(&[
            ("qm.toml", qm),
            ("main.lua", lua),
            ("art/long.png", ""),
            ("faction.toml", "[[faction]]\nid = \"a\"\nreplaces = \"axis\"\n[faction.units.ss]\nfolder = \"art\"\n"),
        ]);
        assert!(o.unread.is_empty());
        let find = |k: ThingKind, id: &str| {
            o.things
                .iter()
                .find(|t| t.kind == k && t.id == id)
                .unwrap_or_else(|| panic!("no {k:?} {id}: {:#?}", o.things))
        };
        let gun = find(ThingKind::Weapon, "long_gun");
        assert_eq!((gun.line, gun.end_line), (6, 13));
        assert_eq!(
            (gun.replaces.as_deref(), gun.of.as_deref()),
            (None, Some("m1"))
        );
        assert_eq!(gun.files, ["art/long.png"]);
        assert_eq!(gun.uses[0].kind, ThingKind::WeaponKind);
        let quiet = find(ThingKind::WeaponKind, "quiet");
        assert_eq!((quiet.line, quiet.end_line), (17, 17));
        let tiger = find(ThingKind::Vehicle, "tiger");
        assert_eq!((tiger.line, tiger.replaces.as_deref()), (19, Some("tiger")));
        assert_eq!(find(ThingKind::Patch, "p1").of.as_deref(), Some("main.lua"));
        let ss = find(ThingKind::Soldier, "ss");
        assert_eq!((ss.side.as_deref(), ss.line), (Some("axis"), 4));
        let mode = find(ThingKind::GameMode, "example_mod:night");
        assert_eq!((mode.line, mode.end_line, mode.by_code), (3, 5, true));
        assert_eq!(
            (o.code[0].unnamed, o.code[0].events.as_slice()),
            (1, &["soldier_spawned".to_string()][..])
        );
    }
}
