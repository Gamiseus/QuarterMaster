//! The Mod Engine's map editor. A map type of the mod's `qm.toml` is read as the editor holds it
//! (JSON) and saved back in place with `toml_edit`: keys left as they were keep their comments
//! and form, changed ones are written anew, dropped ones go; groups and their children stay
//! tables of their own, the rest is written inline. (The editor's panels read the qm.toml
//! schema the interface carries.) Also the pieces a member can be (the game's objects, trees and rocks with their
//! pictures, the mod's images), and the library of saved groups in the launcher's data
//! (`engine/map-groups`), which a mod never refers to: adding one copies it, images and all.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{encode_text, write_atomic};
use crate::ops::sprite_lineup::SpriteItem;
use crate::Service;
use qm_schema::faction::maps::MapTypeDef;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table};

/// A map type as the editor holds it, for the preview before it is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapTypeEdit {
    /// Its key in `[map_types]`.
    pub key: String,
    /// Its table, as JSON.
    pub json: String,
}

/// A map type read from the mod's `qm.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapTypeDoc {
    pub key: String,
    /// Its table as JSON (`{}` when the file has none of that key).
    pub json: String,
    pub in_file: bool,
}

/// What saving a map type did.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapTypeSaved {
    pub message: String,
    pub warnings: Vec<String>,
}

/// A piece a group member can be: a game object, tree or rock, or one of the mod's images.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapPieceChoice {
    /// What the member names: an object's name, a tree's or rock's number, an image's path.
    pub name: String,
    /// `object`, `tree`, `rock` or `image`.
    pub kind: String,
    /// For an object: the game's list it goes in (placeables, deco, buildings, ...).
    pub list: String,
    pub picture: Option<SpriteItem>,
}

/// A saved group in the library.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapLibraryGroup {
    pub name: String,
    /// The group's table, as JSON.
    pub json: String,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

fn plain_name(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The editor's JSON as TOML: nulls dropped (TOML has none).
pub(crate) fn json_to_toml(json: &str) -> QmResult<toml::Value> {
    fn strip(v: serde_json::Value) -> Option<serde_json::Value> {
        match v {
            serde_json::Value::Null => None,
            serde_json::Value::Array(a) => Some(serde_json::Value::Array(
                a.into_iter().filter_map(strip).collect(),
            )),
            serde_json::Value::Object(o) => Some(serde_json::Value::Object(
                o.into_iter()
                    .filter_map(|(k, v)| strip(v).map(|v| (k, v)))
                    .collect(),
            )),
            other => Some(other),
        }
    }
    let v: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| invalid(format!("The map type can't be read: {e}")))?;
    let v = strip(v).unwrap_or(serde_json::Value::Object(Default::default()));
    toml::Value::try_from(v).map_err(|e| invalid(format!("The map type can't be written: {e}")))
}

/// A value written inline, as a key's value.
fn inline(v: &toml::Value) -> toml_edit::Value {
    match v {
        toml::Value::String(s) => s.as_str().into(),
        toml::Value::Integer(i) => (*i).into(),
        toml::Value::Float(f) => (*f).into(),
        toml::Value::Boolean(b) => (*b).into(),
        toml::Value::Datetime(d) => d.to_string().into(),
        toml::Value::Array(a) => {
            let mut out = toml_edit::Array::new();
            for x in a {
                out.push(inline(x));
            }
            toml_edit::Value::Array(out)
        }
        toml::Value::Table(t) => {
            let mut out = InlineTable::new();
            for (k, x) in t {
                out.insert(k, inline(x));
            }
            toml_edit::Value::InlineTable(out)
        }
    }
}

/// What an item holds, to tell whether a key changed.
fn value_of(item: &Item) -> Option<toml::Value> {
    let text = match item {
        Item::Value(v) => format!("v = {v}"),
        Item::Table(t) => {
            let mut d = DocumentMut::new();
            d.insert("v", Item::Table(t.clone()));
            d.to_string()
        }
        Item::ArrayOfTables(a) => {
            let mut d = DocumentMut::new();
            d.insert("v", Item::ArrayOfTables(a.clone()));
            d.to_string()
        }
        Item::None => return None,
    };
    toml::from_str::<toml::Table>(&text)
        .ok()
        .and_then(|mut t| t.remove("v"))
}

/// Where a table sits: a map type, a group container (`groups`, `children`), a group, or a
/// headed list's entry.
#[derive(Clone, Copy, PartialEq)]
enum Level {
    MapType,
    Groups,
    Group,
    Row,
}

/// `new` into `t`: unchanged keys stay as written, changed ones are written anew, the rest go.
fn merge(t: &mut Table, new: &toml::Table, level: Level) {
    let gone: Vec<String> = t
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !new.contains_key(k))
        .collect();
    for k in gone {
        t.remove(&k);
    }
    for (k, v) in new {
        let as_table = match level {
            Level::MapType => k == "groups",
            Level::Groups => true,
            Level::Group => k == "children",
            Level::Row => false,
        };
        if let (true, toml::Value::Table(nt)) = (as_table, v) {
            let inner = match level {
                Level::Groups => Level::Group,
                _ => Level::Groups,
            };
            if !t.get(k).is_some_and(|i| i.is_table()) {
                let mut fresh = Table::new();
                // `groups` and `children` hold only tables: no header of their own.
                fresh.set_implicit(inner == Level::Group);
                t.insert(k, Item::Table(fresh));
            }
            if let Some(child) = t.get_mut(k).and_then(|i| i.as_table_mut()) {
                merge(child, nt, inner);
            }
            continue;
        }
        if t.get(k).and_then(value_of).as_ref() == Some(v) {
            continue;
        }
        // Areas read best one to a header; a list written so in the file stays so.
        let headed = matches!(t.get(k), Some(Item::ArrayOfTables(_)))
            || (level == Level::MapType && k == "areas");
        if let (true, Some(rows)) = (headed, tables(v)) {
            let was = match t.remove(k) {
                Some(Item::ArrayOfTables(a)) => a,
                _ => ArrayOfTables::new(),
            };
            let mut out = ArrayOfTables::new();
            for (i, row) in rows.into_iter().enumerate() {
                // Each keeps its comments and what of it did not change.
                let mut one = was.get(i).cloned().unwrap_or_default();
                merge(&mut one, row, Level::Row);
                out.push(one);
            }
            t.insert(k, Item::ArrayOfTables(out));
            continue;
        }
        t.insert(k, Item::Value(inline(v)));
    }
}

/// A list of tables, one at least.
fn tables(v: &toml::Value) -> Option<Vec<&toml::Table>> {
    let rows = v.as_array()?;
    (!rows.is_empty())
        .then(|| rows.iter().map(|r| r.as_table()).collect())
        .flatten()
}

fn read_text(path: &Path) -> QmResult<Option<(String, bool, bool)>> {
    match std::fs::read(path) {
        Ok(bytes) => {
            let f = crate::ops::engine::decode_text("qm.toml", &bytes)?;
            Ok(Some((f.text, f.crlf, f.bom)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(QmError::new(
            ErrorKind::Io,
            format!("qm.toml could not be read: {e}"),
        )),
    }
}

impl Service {
    /// A map type of workspace mod `folder`'s `qm.toml`, as JSON.
    pub fn engine_map_type_get(&self, folder: &str, key: &str) -> QmResult<MapTypeDoc> {
        let dir = self.engine_project_dir(folder)?;
        let text = read_text(&dir.join("qm.toml"))?
            .map(|t| t.0)
            .unwrap_or_default();
        let table: toml::Table = toml::from_str(&text)
            .map_err(|e| invalid(format!("qm.toml has a mistake: {}", e.message())))?;
        let found = table.get("map_types").and_then(|m| m.get(key)).cloned();
        let json = match &found {
            Some(v) => serde_json::to_string(v)
                .map_err(|e| invalid(format!("The map type can't be read: {e}")))?,
            None => "{}".into(),
        };
        Ok(MapTypeDoc {
            key: key.to_string(),
            json,
            in_file: found.is_some(),
        })
    }

    /// Writes map type `key` of workspace mod `folder` into its `qm.toml`, after the check;
    /// with `fight_on`, also lists it in `[map] types` (weight 1) when it isn't there yet.
    pub fn engine_map_type_save(
        &self,
        folder: &str,
        key: &str,
        json: &str,
        fight_on: bool,
    ) -> QmResult<MapTypeSaved> {
        self.ensure_no_install()?;
        if !plain_name(key) {
            return Err(invalid("A map type's key is letters, digits and _."));
        }
        let value = json_to_toml(json)?;
        let toml::Value::Table(new) = value.clone() else {
            return Err(invalid("A map type is a table."));
        };
        let def: MapTypeDef = value
            .try_into()
            .map_err(|e| invalid(format!("Not saved: {e}")))?;
        let dir = self.engine_project_dir(folder)?;
        let exists =
            |rel: &str| !rel.split(['/', '\\']).any(|c| c == "..") && dir.join(rel).is_file();
        let mut diags = Vec::new();
        qm_schema::faction::maps::check_map_type(
            &format!("map_types.{key}"),
            &def,
            &exists,
            &mut diags,
        );
        let mut errors = Vec::new();
        let mut warnings = Vec::new();
        for d in diags {
            if d.severity == qm_schema::DiagnosticSeverity::Error {
                errors.push(d.message);
            } else {
                warnings.push(d.message);
            }
        }
        if !errors.is_empty() {
            return Err(invalid(format!("Not saved: {}", errors.join(" "))));
        }
        let path = dir.join("qm.toml");
        let (text, crlf, bom) = read_text(&path)?.unwrap_or_else(|| (String::new(), true, false));
        let mut doc = text
            .parse::<DocumentMut>()
            .map_err(|e| invalid(format!("qm.toml has a mistake: {}", e.message())))?;
        if !doc.contains_key("map_types") {
            let mut t = Table::new();
            t.set_implicit(true);
            doc.insert("map_types", Item::Table(t));
        }
        let types = doc["map_types"]
            .as_table_mut()
            .ok_or_else(|| invalid("qm.toml's map_types is not a table."))?;
        if !types.get(key).is_some_and(|i| i.is_table()) {
            types.insert(key, Item::Table(Table::new()));
        }
        let t = types[key]
            .as_table_mut()
            .ok_or_else(|| invalid("not a table"))?;
        merge(t, &new, Level::MapType);
        let listed = fight_on && list_in_map(&mut doc, key);
        write_atomic(&path, &encode_text(&doc.to_string(), crlf, bom))?;
        let mut added = Vec::new();
        for f in qm_schema::faction::maps::map_type_features(&def) {
            if crate::ops::studio::add_feature(&dir, f)? {
                added.push(format!("\"{f}\""));
            }
        }
        let mut message = format!("Saved the map type {key}.");
        if listed {
            message.push_str(" [map] types lists it, so Classic battles are fought on it.");
        }
        if !added.is_empty() {
            message.push_str(&format!(" mod.json now lists {}.", added.join(" and ")));
        }
        Ok(MapTypeSaved { message, warnings })
    }

    /// Takes map type `key` out of workspace mod `folder`'s `qm.toml`, and out of `[map] types`.
    pub fn engine_map_type_delete(&self, folder: &str, key: &str) -> QmResult<String> {
        self.ensure_no_install()?;
        if !plain_name(key) {
            return Err(invalid("A map type's key is letters, digits and _."));
        }
        let dir = self.engine_project_dir(folder)?;
        let path = dir.join("qm.toml");
        let Some((text, crlf, bom)) = read_text(&path)? else {
            return Err(QmError::new(ErrorKind::NotFound, "The mod has no qm.toml."));
        };
        let mut doc = text
            .parse::<DocumentMut>()
            .map_err(|e| invalid(format!("qm.toml has a mistake: {}", e.message())))?;
        let gone = doc
            .get_mut("map_types")
            .and_then(|m| m.as_table_mut())
            .and_then(|m| m.remove(key))
            .is_some();
        if !gone {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!("qm.toml has no map type {key}."),
            ));
        }
        // Left with none, [map_types], [map] types and then [map] go too, as they were before.
        if doc
            .get("map_types")
            .and_then(|m| m.as_table())
            .is_some_and(|m| m.is_empty())
        {
            doc.remove("map_types");
        }
        if let Some(map) = doc.get_mut("map").and_then(|m| m.as_table_mut()) {
            let mut emptied = false;
            if let Some(list) = map.get_mut("types").and_then(|t| t.as_array_mut()) {
                let before = list.len();
                list.retain(|e| {
                    e.as_inline_table()
                        .and_then(|t| t.get("type"))
                        .and_then(|v| v.as_str())
                        != Some(key)
                });
                emptied = list.is_empty() && before > 0;
            }
            if emptied {
                map.remove("types");
            }
            if emptied && map.is_empty() {
                doc.remove("map");
            }
        }
        write_atomic(&path, &encode_text(&doc.to_string(), crlf, bom))?;
        Ok(format!("Took the map type {key} out of qm.toml."))
    }

    /// The pieces a group member can be: the game's map objects with their first image, its
    /// trees (1 to 10) and rocks (1 to 5), and workspace mod `folder`'s own images.
    pub fn engine_map_catalogue(&self, folder: &str) -> QmResult<Vec<MapPieceChoice>> {
        let dir = self.engine_project_dir(folder)?;
        let mut out = Vec::new();
        for o in qm_schema::faction::vanilla::GAME_OBJECTS {
            let first = o.images.first().copied();
            let picture = first.and_then(|i| {
                if o.list == "buildings" {
                    self.game_image_of(&format!("{i}_floor"))
                        .or_else(|| self.game_image_of(i))
                } else {
                    self.game_image_of(i)
                }
            });
            out.push(MapPieceChoice {
                name: o.name.to_string(),
                kind: "object".into(),
                list: o.list.to_string(),
                picture,
            });
        }
        for n in 1..=10 {
            out.push(MapPieceChoice {
                name: n.to_string(),
                kind: "tree".into(),
                list: "forest".into(),
                picture: self.game_image_of(&format!("tree{n}")),
            });
        }
        for n in 1..=5 {
            out.push(MapPieceChoice {
                name: n.to_string(),
                kind: "rock".into(),
                list: "rocks".into(),
                picture: self.game_image_of(&format!("rock{n}")),
            });
        }
        let mut files = Vec::new();
        collect_images(&dir, &dir, &mut files);
        files.sort();
        for rel in files {
            out.push(MapPieceChoice {
                picture: self.workspace_item(folder, &rel),
                name: rel,
                kind: "image".into(),
                list: String::new(),
            });
        }
        Ok(out)
    }

    fn map_library_dir(&self) -> PathBuf {
        self.paths().root_dir.join("engine").join("map-groups")
    }

    /// The library of saved groups.
    pub fn engine_map_library(&self) -> QmResult<Vec<MapLibraryGroup>> {
        let dir = self.map_library_dir();
        let mut out = Vec::new();
        let Ok(read) = std::fs::read_dir(&dir) else {
            return Ok(out);
        };
        let mut names: Vec<String> = read
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension().and_then(|x| x.to_str()) == Some("toml"))
                    .then(|| p.file_stem()?.to_str().map(str::to_string))
                    .flatten()
            })
            .collect();
        names.sort();
        for name in names {
            let text =
                std::fs::read_to_string(dir.join(format!("{name}.toml"))).unwrap_or_default();
            if let Ok(v) = toml::from_str::<toml::Table>(&text) {
                out.push(MapLibraryGroup {
                    name,
                    json: serde_json::to_string(&v).unwrap_or_else(|_| "{}".into()),
                });
            }
        }
        Ok(out)
    }

    /// Saves group `json` of workspace mod `folder` to the library as `name`, with copies of
    /// the mod's images it names (under `<name>/`), so it holds without the mod.
    pub fn engine_map_library_save(
        &self,
        folder: &str,
        name: &str,
        json: &str,
    ) -> QmResult<String> {
        if !plain_name(name) {
            return Err(invalid("A saved group's name is letters, digits and _."));
        }
        let dir = self.engine_project_dir(folder)?;
        let mut value = json_to_toml(json)?;
        let lib = self.map_library_dir();
        let files = lib.join(name);
        let mut copied = 0;
        rewrite_images(&mut value, &mut |rel: &str| {
            let from = dir.join(rel);
            if rel.split(['/', '\\']).any(|c| c == "..") || !from.is_file() {
                return None;
            }
            let to = files.join(rel);
            std::fs::create_dir_all(to.parent()?).ok()?;
            std::fs::copy(&from, &to).ok()?;
            copied += 1;
            Some(rel.to_string())
        });
        std::fs::create_dir_all(&lib).map_err(|e| {
            QmError::new(ErrorKind::Io, format!("The library can't be written: {e}"))
        })?;
        let text = toml::to_string(&value)
            .map_err(|e| invalid(format!("The group can't be written: {e}")))?;
        write_atomic(&lib.join(format!("{name}.toml")), text.as_bytes())?;
        Ok(if copied > 0 {
            format!("Saved {name} to your groups, with {copied} of the mod's images.")
        } else {
            format!("Saved {name} to your groups.")
        })
    }

    /// Group `name` of the library for workspace mod `folder`: its images copied into the
    /// mod's `map/<name>/`, and the group (JSON) naming them there.
    pub fn engine_map_library_take(&self, folder: &str, name: &str) -> QmResult<String> {
        self.ensure_no_install()?;
        if !plain_name(name) {
            return Err(invalid("A saved group's name is letters, digits and _."));
        }
        let dir = self.engine_project_dir(folder)?;
        let lib = self.map_library_dir();
        let text = std::fs::read_to_string(lib.join(format!("{name}.toml"))).map_err(|_| {
            QmError::new(
                ErrorKind::NotFound,
                format!("There is no saved group {name}."),
            )
        })?;
        let mut value: toml::Value = toml::from_str::<toml::Table>(&text)
            .map(toml::Value::Table)
            .map_err(|e| {
                invalid(format!(
                    "The saved group {name} has a mistake: {}",
                    e.message()
                ))
            })?;
        let files = lib.join(name);
        rewrite_images(&mut value, &mut |rel: &str| {
            let from = files.join(rel);
            if rel.split(['/', '\\']).any(|c| c == "..") || !from.is_file() {
                return None;
            }
            let new_rel = format!("map/{name}/{rel}");
            let to = dir.join(&new_rel);
            std::fs::create_dir_all(to.parent()?).ok()?;
            std::fs::copy(&from, &to).ok()?;
            Some(new_rel)
        });
        serde_json::to_string(&value).map_err(|e| invalid(format!("The group can't be read: {e}")))
    }
}

/// `{ type = key, weight = 1 }` added to `[map] types` unless it lists `key`; true if added.
fn list_in_map(doc: &mut DocumentMut, key: &str) -> bool {
    if !doc.contains_key("map") {
        doc.insert("map", Item::Table(Table::new()));
    }
    let Some(map) = doc["map"].as_table_mut() else {
        return false;
    };
    if !map.contains_key("types") {
        map.insert(
            "types",
            Item::Value(toml_edit::Value::Array(toml_edit::Array::new())),
        );
    }
    let Some(list) = map["types"].as_array_mut() else {
        return false;
    };
    let has = list.iter().any(|e| {
        e.as_inline_table()
            .and_then(|t| t.get("type"))
            .and_then(|v| v.as_str())
            == Some(key)
    });
    if has {
        return false;
    }
    let mut entry = InlineTable::new();
    entry.insert("type", key.into());
    entry.insert("weight", 1i64.into());
    list.push(entry);
    true
}

/// The mod's image files under `dir` (its `.png` and the like), as paths from `root`.
fn collect_images(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    for e in read.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" || name == "target" {
            continue;
        }
        if p.is_dir() {
            if out.len() < 2000 {
                collect_images(root, &p, out);
            }
        } else if qm_schema::faction::maps::is_image_file(&name) {
            if let Ok(rel) = p.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
}

/// Every image file a group names (`image`, `destroyed`, a look's, a prefab piece's), each
/// passed to `f`; where it answers a path, the group names that instead.
fn rewrite_images(v: &mut toml::Value, f: &mut dyn FnMut(&str) -> Option<String>) {
    match v {
        toml::Value::Table(t) => {
            for (k, x) in t.iter_mut() {
                if k == "image" || k == "destroyed" {
                    if let toml::Value::String(s) = x {
                        if qm_schema::faction::maps::is_image_file(s) {
                            if let Some(n) = f(&s.replace('\\', "/")) {
                                *s = n;
                            }
                        }
                    }
                } else {
                    rewrite_images(x, f);
                }
            }
        }
        toml::Value::Array(a) => {
            for x in a {
                rewrite_images(x, f);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// Saving keeps what didn't change as written, comments too, and writes groups as tables.
    #[test]
    fn a_saved_map_type_keeps_its_comments() {
        let text = "# the mod\n[map_types.woods]\nlength = 9000   # long\ntrees = 40\n\n[map_types.woods.groups.pines]\nmembers = [{ tree = 9 }]\ncount = 50 # many\n";
        let mut doc: DocumentMut = text.parse().unwrap();
        let new: toml::Table = toml::from_str(
            "length = 9000\nrocks = 5\n[groups.pines]\nmembers = [{ tree = 9 }]\ncount = 60\n[groups.oaks]\nmembers = [{ tree = 2 }]\narea = { from = 1000 }\n",
        )
        .unwrap();
        let t = doc["map_types"]["woods"].as_table_mut().unwrap();
        merge(t, &new, Level::MapType);
        let out = doc.to_string();
        assert!(out.contains("length = 9000   # long"), "{out}");
        assert!(!out.contains("trees = 40"), "{out}");
        assert!(out.contains("rocks = 5"), "{out}");
        assert!(out.contains("[map_types.woods.groups.pines]"), "{out}");
        assert!(out.contains("count = 60"), "{out}");
        assert!(out.contains("[map_types.woods.groups.oaks]"), "{out}");
        assert!(out.contains("area = { from = 1000 }"), "{out}");
        assert!(!out.contains("[map_types.woods.groups]\n"), "{out}");
        let again: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(
            again["map_types"]["woods"]["groups"]["oaks"]["members"][0]["tree"].as_integer(),
            Some(2)
        );
    }

    /// Areas are written one to a header, before the groups' tables or after them; one that did
    /// not change keeps its comments; a list with a header of its own stays so; none left, the
    /// key goes.
    #[test]
    fn areas_are_written_under_headers() {
        let text = "[map_types.woods]\nlength = 9000\n\n# the farm\n[[map_types.woods.areas]]\nname = \"farm\" # held\nfrom = 100\n\n[map_types.woods.groups.pines]\nmembers = [{ tree = 9 }]\n\n[[map_types.woods.fixed]]\nobject = \"barn\"\nx = 10\ny = 20\n";
        let mut doc: DocumentMut = text.parse().unwrap();
        let mut new: toml::Table = toml::from_str(
            "length = 9000\nareas = [{ name = \"farm\", from = 150, zone = { owner = \"axis\" } }, { x = 5, y = 6, radius = 7 }]\n\
             fixed = [{ object = \"barn\", x = 30, y = 20 }]\n[groups.pines]\nmembers = [{ tree = 9 }]\n",
        )
        .unwrap();
        let t = doc["map_types"]["woods"].as_table_mut().unwrap();
        merge(t, &new, Level::MapType);
        let out = doc.to_string();
        assert_eq!(out.matches("[[map_types.woods.areas]]").count(), 2, "{out}");
        assert_eq!(out.matches("[[map_types.woods.fixed]]").count(), 1, "{out}");
        for keep in [
            "# the farm",
            "name = \"farm\" # held",
            "zone = { owner = \"axis\" }",
            "x = 30",
        ] {
            assert!(out.contains(keep), "{keep}: {out}");
        }
        let again: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(
            again["map_types"]["woods"].as_table().unwrap(),
            &new,
            "{out}"
        );
        new.remove("areas");
        let t = doc["map_types"]["woods"].as_table_mut().unwrap();
        merge(t, &new, Level::MapType);
        assert!(!doc.to_string().contains("areas"));
    }

    /// The editor's nulls are dropped; a library group's images are rewritten.
    #[test]
    fn json_and_images() {
        let v = json_to_toml(
            r#"{"count": 3, "spacing": null, "members": [{"image": "art/a.png", "weight": null}]}"#,
        )
        .unwrap();
        assert!(v.get("spacing").is_none() && v["members"][0].get("weight").is_none());
        let mut v = v;
        rewrite_images(&mut v, &mut |p| Some(format!("map/lib/{p}")));
        assert_eq!(v["members"][0]["image"].as_str(), Some("map/lib/art/a.png"));
    }
}
