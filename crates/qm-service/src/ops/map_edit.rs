//! QM Engine's map editor. A map type of the mod's `qm.toml` is read as the editor holds it
//! (JSON) and saved back in place with `toml_edit`: keys left as they were keep their comments
//! and form, changed ones are written anew, dropped ones go; groups and their children stay
//! tables of their own, the rest is written inline. (The editor's panels read the qm.toml
//! schema the interface carries.) Also the pieces a member can be (the game's objects, trees and rocks with their
//! pictures, the mod's images), and the library of saved groups in the launcher's data
//! (`engine/map-groups`), which a mod never refers to: adding one copies it, images and all.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{encode_text, patch_file_of, write_atomic};
use crate::ops::sprite_lineup::SpriteItem;
use crate::ops::studio::with_manifest;
use crate::ops::toml_merge::{set_item, split_head, with_head, PLAIN};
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

/// Where a table sits: a map type, a group container (`groups`, `children`) or a group.
#[derive(Clone, Copy, PartialEq)]
enum Level {
    MapType,
    Groups,
    Group,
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
        };
        let inline = t.get(k).is_some_and(Item::is_value);
        if let (true, toml::Value::Table(nt)) = (as_table && !inline, v) {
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
        // Areas read best one to a header; a list written otherwise in the file stays so.
        if level == Level::MapType && k == "areas" && !t.contains_key(k) {
            t.insert(k, Item::ArrayOfTables(ArrayOfTables::new()));
        }
        set_item(t, k, v, &PLAIN);
    }
}

fn read_text(dir: &Path, name: &str) -> QmResult<Option<(String, bool, bool)>> {
    match std::fs::read(dir.join(name)) {
        Ok(bytes) => {
            let f = crate::ops::engine::decode_text(name, &bytes)?;
            Ok(Some((f.text, f.crlf, f.bom)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(QmError::new(
            ErrorKind::Io,
            format!("{name} could not be read: {e}"),
        )),
    }
}

/// Changes a patch file in place, and writes it when `change` says it did something.
fn edit_file(
    dir: &Path,
    name: &str,
    change: impl FnOnce(&mut DocumentMut) -> bool,
) -> QmResult<bool> {
    let Some((text, crlf, bom)) = read_text(dir, name)? else {
        return Ok(false);
    };
    let (head, rest) = split_head(&text);
    let mut doc = rest
        .parse::<DocumentMut>()
        .map_err(|e| invalid(format!("{name} has a mistake: {}", e.message())))?;
    let changed = change(&mut doc);
    if changed {
        let text = with_head(head, &doc.to_string());
        write_atomic(&dir.join(name), &encode_text(&text, crlf, bom))?;
    }
    Ok(changed)
}

impl Service {
    /// A map type of workspace mod `folder`'s `qm.toml`, as JSON.
    pub fn engine_map_type_get(&self, folder: &str, key: &str) -> QmResult<MapTypeDoc> {
        let dir = self.engine_project_dir(folder)?;
        let name = patch_file_of(&dir, "map_types", key)?;
        let text = read_text(&dir, &name)?.map(|t| t.0).unwrap_or_default();
        let table: toml::Table = toml::from_str(&text)
            .map_err(|e| invalid(format!("{name} has a mistake: {}", e.message())))?;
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
        let name = patch_file_of(&dir, "map_types", key)?;
        let list_file = patch_file_of(&dir, "map", "types")?;
        let (text, crlf, bom) =
            read_text(&dir, &name)?.unwrap_or_else(|| (with_manifest(&dir, ""), true, false));
        let mut doc = text
            .parse::<DocumentMut>()
            .map_err(|e| invalid(format!("{name} has a mistake: {}", e.message())))?;
        if !doc.contains_key("map_types") {
            let mut t = Table::new();
            t.set_implicit(true);
            doc.insert("map_types", Item::Table(t));
        }
        let types = doc["map_types"]
            .as_table_mut()
            .ok_or_else(|| invalid(format!("{name}'s map_types is not a table.")))?;
        if !types.get(key).is_some_and(|i| i.is_table()) {
            types.insert(key, Item::Table(Table::new()));
        }
        let t = types[key]
            .as_table_mut()
            .ok_or_else(|| invalid("not a table"))?;
        merge(t, &new, Level::MapType);
        let mut listed = fight_on && list_file == name && list_in_map(&mut doc, key);
        write_atomic(&dir.join(&name), &encode_text(&doc.to_string(), crlf, bom))?;
        if fight_on && list_file != name {
            listed = edit_file(&dir, &list_file, |doc| list_in_map(doc, key))?;
        }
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
        let name = patch_file_of(&dir, "map_types", key)?;
        let list_file = patch_file_of(&dir, "map", "types")?;
        // Left with none, [map_types], [map] types and then [map] go too, as they were before.
        let gone = edit_file(&dir, &name, |doc| {
            let types = doc.get_mut("map_types").and_then(|m| m.as_table_mut());
            let Some(types) = types.filter(|m| m.contains_key(key)) else {
                return false;
            };
            types.remove(key);
            if types.is_empty() {
                doc.remove("map_types");
            }
            true
        })?;
        if !gone {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!("{name} has no map type {key}."),
            ));
        }
        edit_file(&dir, &list_file, |doc| unlist_in_map(doc, key))?;
        Ok(format!("Took the map type {key} out of {name}."))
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

/// Takes `key` out of `[map] types`; false when it is not in it.
fn unlist_in_map(doc: &mut DocumentMut, key: &str) -> bool {
    let Some(map) = doc.get_mut("map").and_then(|m| m.as_table_mut()) else {
        return false;
    };
    let Some(list) = map.get_mut("types").and_then(|t| t.as_array_mut()) else {
        return false;
    };
    let before = list.len();
    list.retain(|e| {
        e.as_inline_table()
            .and_then(|t| t.get("type"))
            .and_then(|v| v.as_str())
            != Some(key)
    });
    let changed = list.len() != before;
    if changed && list.is_empty() {
        map.remove("types");
        if map.is_empty() {
            doc.remove("map");
        }
    }
    changed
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
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_map_type_keeps_what_was_not_changed() {
        let file = "[woods]\nname = \"Woods\"\nscale = 1.0 # full size\n\n# The village.\n[[woods.areas]]\nname = \"village\"\nfrom = 5000\n\n# The bog.\n[[woods.areas]]\nkind = \"bog\" # wet\nradius = 90\n\n[woods.groups.trees]\ndensity = 4   # for each 1000\nmembers = [ # what grows\n  { tree = 2, weight = 1.0 }, # oak\n  # Tall ones.\n  { tree = 9 }, # pine\n]\n";
        let mut doc = file.parse::<DocumentMut>().unwrap();
        // As the interface sends it: 1 for 1.0. The village goes, the oak and the density change.
        let new = json_to_toml(
            r#"{ "name": "Forest", "scale": 1, "areas": [{ "kind": "bog", "radius": 95 }],
                "groups": { "trees": { "density": 6, "members": [{ "tree": 9 }, { "tree": 2, "weight": 3 }] } } }"#,
        )
        .unwrap();
        merge(
            doc["woods"].as_table_mut().unwrap(),
            new.as_table().unwrap(),
            Level::MapType,
        );
        assert_eq!(
            doc.to_string(),
            "[woods]\nname = \"Forest\"\nscale = 1.0 # full size\n\n# The bog.\n[[woods.areas]]\nkind = \"bog\" # wet\nradius = 95\n\n[woods.groups.trees]\ndensity = 6   # for each 1000\nmembers = [ # what grows\n  # Tall ones.\n  { tree = 9 }, # pine\n  { tree = 2, weight = 3 }, # oak\n]\n"
        );
    }
}
