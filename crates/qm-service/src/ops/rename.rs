//! One name changed everywhere in a mod, for QM Engine: a thing's id, or the path of a file
//! or folder. Works on the texts the editor holds and gives back those that changed; nothing here
//! writes a file.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::decode_text;
use crate::ops::outline::{key_of, named_by, EngineText, Shape, ThingKind, TABLES};
use crate::service::Service;
use qm_schema::structures::STRUCTURES_FILE;
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, InlineTable, Item, Key, Table, TableLike, Value};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineRename {
    /// The files with the new name in them, as they are now.
    pub texts: Vec<EngineText>,
    /// Lua files that have the old name as a text of its own. It may mean something else there,
    /// so they are left alone.
    pub code: Vec<String>,
}

impl Service {
    /// The mod's texts with one of its things under a new id.
    pub fn engine_rename_thing(
        &self,
        folder: &str,
        unsaved: &[EngineText],
        kind: ThingKind,
        id: &str,
        to: &str,
    ) -> QmResult<EngineRename> {
        let to = to.trim();
        if to.is_empty()
            || to
                .chars()
                .any(|c| c.is_whitespace() || "\"'[]{}".contains(c))
        {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                "An id has no spaces, quotes or brackets.",
            ));
        }
        let things = self.engine_outline(folder, unsaved)?.things;
        if things.iter().any(|t| t.kind == kind && t.id == to) {
            return Err(QmError::new(
                ErrorKind::Conflict,
                format!("The mod already has '{to}'."),
            ));
        }
        let mut out = EngineRename {
            texts: Vec::new(),
            code: Vec::new(),
        };
        for t in self.mod_texts(folder, unsaved, &["toml", "lua"])? {
            if t.path.ends_with(".lua") {
                let said = ["\"", "'"].iter().any(|q| {
                    t.text.contains(&format!("{q}{id}{q}")) || t.text.contains(&format!(":{id}{q}"))
                });
                if said {
                    out.code.push(t.path);
                }
            } else if let Some(text) = rename_id(&t.path, &t.text, kind, id, to) {
                out.texts.push(EngineText { path: t.path, text });
            }
        }
        Ok(out)
    }

    /// The mod's texts that name a file or folder, with its new path.
    pub fn engine_rename_path(
        &self,
        folder: &str,
        unsaved: &[EngineText],
        from: &str,
        to: &str,
    ) -> QmResult<Vec<EngineText>> {
        // `shot` stands for shot.wav only while no other file has that name before its ending.
        let alone = !self
            .engine_files(folder)?
            .iter()
            .any(|f| f != from && f != to && stem(f) == stem(from));
        Ok(self
            .mod_texts(folder, unsaved, &["toml", "lua", "json"])?
            .into_iter()
            .filter_map(|t| {
                let text = rename_path(&t.text, from, to, alone);
                (text != t.text).then_some(EngineText { path: t.path, text })
            })
            .collect())
    }

    /// Turns on parts of QuarterMaster for a mod: their names go into `qm_features` of its
    /// `mod.json`. True when the file changed.
    pub fn engine_add_features(&self, folder: &str, features: &[String]) -> QmResult<bool> {
        let dir = self.engine_project_dir(folder)?;
        let mut changed = false;
        for f in features {
            changed |= crate::ops::studio::add_feature(&dir, f)?;
        }
        Ok(changed)
    }

    pub(crate) fn mod_texts(
        &self,
        folder: &str,
        unsaved: &[EngineText],
        kinds: &[&str],
    ) -> QmResult<Vec<EngineText>> {
        let dir = self.engine_project_dir(folder)?;
        Ok(self
            .engine_files(folder)?
            .into_iter()
            .filter(|path| {
                path.rsplit_once('.')
                    .is_some_and(|(_, x)| kinds.iter().any(|k| x.eq_ignore_ascii_case(k)))
            })
            .filter_map(|path| {
                if let Some(t) = unsaved.iter().find(|t| t.path == path) {
                    return Some(t.clone());
                }
                let bytes = std::fs::read(dir.join(&path)).ok()?;
                let text = decode_text(&path, &bytes).ok()?.text;
                Some(EngineText { path, text })
            })
            .collect())
    }
}

struct Rename<'a> {
    kind: ThingKind,
    id: &'a str,
    to: &'a str,
    done: u32,
}

/// The text with the id changed where the thing is and where a key names it; none when it is
/// neither.
fn rename_id(path: &str, text: &str, kind: ThingKind, id: &str, to: &str) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let mut r = Rename {
        kind,
        id,
        to,
        done: 0,
    };
    match path.to_ascii_lowercase().as_str() {
        STRUCTURES_FILE if kind == ThingKind::Structure => r.key(doc.as_table_mut()),
        "config.toml" if kind == ThingKind::Option => {
            for list in ["options", "keybinds"] {
                r.entries(doc.get_mut(list), &["id"]);
            }
        }
        _ => r.defined(doc.as_table_mut()),
    }
    r.table("", doc.as_table_mut());
    (r.done > 0).then(|| doc.to_string())
}

impl Rename<'_> {
    /// Where the thing itself is: a key of its table, or its entry's id.
    fn defined(&mut self, t: &mut Table) {
        for (name, shape, kind) in TABLES {
            if *kind != self.kind {
                continue;
            }
            match (shape, t.get_mut(name)) {
                (Shape::Named | Shape::List(_), Some(Item::Table(sub))) => self.key(sub),
                (Shape::Named, Some(Item::Value(Value::InlineTable(sub)))) => self.inline_key(sub),
                (Shape::List(ids), item) => self.entries(item, ids),
                _ => {}
            }
        }
        // A faction's file has a block for each side, or halves.
        if let Some(Item::ArrayOfTables(a)) = t.get_mut("faction") {
            a.iter_mut().for_each(|b| self.defined(b));
        }
        for half in ["allied", "axis"] {
            if let Some(Item::Table(b)) = t.get_mut(half) {
                self.defined(b);
            }
        }
    }

    /// The ids of a list's entries, `[[key]]` or `key = [{ ... }]`: each under the first of `ids`
    /// it has.
    fn entries(&mut self, list: Option<&mut Item>, ids: &[&str]) {
        let entries: Vec<&mut dyn TableLike> = match list {
            Some(Item::ArrayOfTables(a)) => a.iter_mut().map(|t| t as _).collect(),
            Some(Item::Value(Value::Array(a))) => a
                .iter_mut()
                .filter_map(|v| v.as_inline_table_mut().map(|t| t as _))
                .collect(),
            _ => return,
        };
        for entry in entries {
            let own = ids.iter().find(|k| entry.contains_key(k));
            if let Some(Item::Value(v)) = own.and_then(|k| entry.get_mut(k)) {
                self.text(v);
            }
        }
    }

    fn names(&self, under: &str) -> bool {
        named_by(under).contains(&self.kind)
    }

    /// The text of a value, when it is the id. "<mod id>:<id>" is the same thing.
    fn text(&mut self, v: &mut Value) {
        let Some(s) = v.as_str() else { return };
        let new = if s == self.id {
            self.to.to_string()
        } else if let Some(owner) = s.strip_suffix(self.id).filter(|o| o.ends_with(':')) {
            format!("{owner}{}", self.to)
        } else {
            return;
        };
        let decor = v.decor().clone();
        *v = Value::from(new);
        *v.decor_mut() = decor;
        self.done += 1;
    }

    fn table(&mut self, under: &str, t: &mut Table) {
        if self.names(under) {
            self.key(t);
        }
        for (k, item) in t.iter_mut() {
            let k = k.get().to_string();
            self.item(key_of(under, &k, item.is_str()), item);
        }
    }

    fn item(&mut self, under: &str, item: &mut Item) {
        match item {
            Item::Value(v) => self.value(under, v),
            Item::Table(t) => self.table(under, t),
            Item::ArrayOfTables(a) => a.iter_mut().for_each(|t| self.table("", t)),
            Item::None => {}
        }
    }

    fn value(&mut self, under: &str, v: &mut Value) {
        match v {
            Value::String(_) if self.names(under) => self.text(v),
            Value::Array(a) => a.iter_mut().for_each(|x| self.value(under, x)),
            Value::InlineTable(t) => {
                if self.names(under) {
                    self.inline_key(t);
                }
                for (k, x) in t.iter_mut() {
                    let k = k.get().to_string();
                    self.value(key_of(under, &k, x.is_str()), x);
                }
            }
            _ => {}
        }
    }

    fn renamed(&self, k: &Key) -> Key {
        Key::new(self.to)
            .with_leaf_decor(k.leaf_decor().clone())
            .with_dotted_decor(k.dotted_decor().clone())
    }

    /// The key renamed in its place among the others.
    fn key(&mut self, t: &mut Table) {
        if !t.contains_key(self.id) || t.contains_key(self.to) {
            return;
        }
        let keys: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
        for k in keys {
            let Some((key, item)) = t.remove_entry(&k) else {
                continue;
            };
            let key = if k == self.id {
                self.renamed(&key)
            } else {
                key
            };
            t.insert_formatted(&key, item);
        }
        self.done += 1;
    }

    fn inline_key(&mut self, t: &mut InlineTable) {
        if !t.contains_key(self.id) || t.contains_key(self.to) {
            return;
        }
        let keys: Vec<String> = t.iter().map(|(k, _)| k.to_string()).collect();
        for k in keys {
            let Some((key, v)) = t.remove_entry(&k) else {
                continue;
            };
            let key = if k == self.id {
                self.renamed(&key)
            } else {
                key
            };
            t.insert_formatted(&key, v);
        }
        self.done += 1;
    }
}

/// A path without its ending.
fn stem(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((s, end)) if !end.contains('/') => s,
        _ => path,
    }
}

/// `from` in quotes, or as the start of a longer path, becomes `to`; with `alone`, also without
/// its ending (`"weapons/shot"` for weapons/shot.wav).
fn rename_path(text: &str, from: &str, to: &str, alone: bool) -> String {
    let mut out = text.to_string();
    for q in ["\"", "'"] {
        let mut swap = |a: String, b: String| out = out.replace(&a, &b);
        swap(format!("{q}{from}/"), format!("{q}{to}/"));
        if from.contains(['/', '.']) {
            swap(format!("{q}{from}{q}"), format!("{q}{to}{q}"));
        } else {
            // A plain word can be anything (the mod's id); only here it is the folder.
            swap(
                format!("folder = {q}{from}{q}"),
                format!("folder = {q}{to}{q}"),
            );
        }
        if alone && stem(from) != from && stem(from).contains('/') {
            swap(
                format!("{q}{}{q}", stem(from)),
                format!("{q}{}{q}", stem(to)),
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renames_an_id_where_it_is_and_where_it_is_named() {
        let text = "# keep\n[buffs]\nother = { title = \"long\" }\nlong = { title = \"A\" } # mine\n\n[buffs.long2]\ntitle = \"B\"\n\n[classes.medic]\nbuffs = [\"long\", \"other\"]\n\n[[waves]]\nformation = \"long\"\n";
        let out = rename_id("qm.toml", text, ThingKind::Buff, "long", "tall").unwrap_or_default();
        assert_eq!(
            out,
            text.replace("long = {", "tall = {")
                .replace("[\"long\",", "[\"tall\",")
        );
        assert_eq!(
            rename_id("qm.toml", text, ThingKind::Buff, "none", "x"),
            None
        );
        let gun = "[[weapons]]\ntag = \"a\" # own\nbased_on = \"m1\"\n\n[pools.near]\nadd = { a = 2, m1 = 1 }\n\n[spawn_swap]\ntommy = \"a\"\n";
        assert_eq!(
            rename_id("faction.toml", gun, ThingKind::Weapon, "a", "b").as_deref(),
            Some("[[weapons]]\ntag = \"b\" # own\nbased_on = \"m1\"\n\n[pools.near]\nadd = { b = 2, m1 = 1 }\n\n[spawn_swap]\ntommy = \"b\"\n")
        );
    }

    #[test]
    fn renames_abilities_structures_and_options() {
        let qm = "[abilities.patch_up]\nname = \"Patch up\"\n\n[[hud.buttons]]\nability = \"patch_up\" # the medic's\n";
        assert_eq!(
            rename_id("qm.toml", qm, ThingKind::Ability, "patch_up", "heal").as_deref(),
            Some(qm.replace("patch_up", "heal").as_str())
        );
        let file = "# Mine\n\n# The church.\n[church]\nfloor_cover = 50\n\n[[church.zones]]\nbox = [0, 0, 1, 1]\n\n[barn]\n";
        assert_eq!(
            rename_id(
                "structures.toml",
                file,
                ThingKind::Structure,
                "church",
                "chapel"
            )
            .as_deref(),
            Some(file.replace("[church", "[chapel").as_str())
        );
        let config = "[[options]]\nid = \"value\" # stored\nlabel = \"value\"\n\n[[options]]\nid = \"b\"\nlabel = \"B\"\nshow_if = { id = \"value\", value = true }\n";
        assert_eq!(
            rename_id("config.toml", config, ThingKind::Option, "value", "on").as_deref(),
            Some(config.replace("id = \"value\"", "id = \"on\"").as_str())
        );
    }

    #[test]
    fn a_renamed_path_changes_only_what_names_it() {
        let text = "sound = \"guns/smg\"\ntop = \"guns/smg.wav\"\nid = \"smg\"\n";
        assert_eq!(
            rename_path(text, "guns/smg.wav", "guns/mp.wav", true),
            "sound = \"guns/mp\"\ntop = \"guns/mp.wav\"\nid = \"smg\"\n"
        );
        let json = "{ \"id\": \"night_ops\", \"icon\": \"night_ops/icon.png\" }";
        assert_eq!(
            rename_path(json, "night_ops", "scripts", true),
            "{ \"id\": \"night_ops\", \"icon\": \"scripts/icon.png\" }"
        );
        assert_eq!(
            rename_path("folder = 'art'\nid = 'art'", "art", "looks", true),
            "folder = 'looks'\nid = 'art'"
        );
    }
}
