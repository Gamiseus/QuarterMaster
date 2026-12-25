//! One name changed everywhere in a mod, for QM Engine: a thing's id, or the path of a file
//! or folder. Works on the texts the editor holds and gives back those that changed; nothing here
//! writes a file.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::decode_text;
use crate::ops::outline::{key_of, named_by, EngineText, Shape, ThingKind, TABLES};
use crate::service::Service;
use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, InlineTable, Item, Key, Table, Value};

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
            } else if let Some(text) = rename_id(&t.text, kind, id, to) {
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
        Ok(self
            .mod_texts(folder, unsaved, &["toml", "lua", "json"])?
            .into_iter()
            .filter_map(|t| {
                let text = rename_path(&t.text, from, to);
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
            .engine_tree(folder)?
            .entries
            .into_iter()
            .filter(|e| {
                !e.folder
                    && e.path
                        .rsplit_once('.')
                        .is_some_and(|(_, x)| kinds.iter().any(|k| x.eq_ignore_ascii_case(k)))
            })
            .filter_map(|e| {
                if let Some(t) = unsaved.iter().find(|t| t.path == e.path) {
                    return Some(t.clone());
                }
                let bytes = std::fs::read(dir.join(&e.path)).ok()?;
                let text = decode_text(&e.path, &bytes).ok()?.text;
                Some(EngineText { path: e.path, text })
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
fn rename_id(text: &str, kind: ThingKind, id: &str, to: &str) -> Option<String> {
    let mut doc = text.parse::<DocumentMut>().ok()?;
    let mut r = Rename {
        kind,
        id,
        to,
        done: 0,
    };
    r.defined(doc.as_table_mut());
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
                (Shape::List(ids), Some(Item::ArrayOfTables(a))) => {
                    for entry in a.iter_mut() {
                        let own = ids.iter().find(|k| entry.contains_key(k));
                        if let Some(Item::Value(v)) = own.and_then(|k| entry.get_mut(k)) {
                            self.text(v);
                        }
                    }
                }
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

/// `from` as a whole text in quotes, or as the start of a longer path, becomes `to`.
fn rename_path(text: &str, from: &str, to: &str) -> String {
    let mut out = text.to_string();
    for q in ["\"", "'"] {
        for end in [q, "/"] {
            out = out.replace(&format!("{q}{from}{end}"), &format!("{q}{to}{end}"));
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
        let out = rename_id(text, ThingKind::Buff, "long", "tall").unwrap_or_default();
        assert_eq!(
            out,
            text.replace("long = {", "tall = {")
                .replace("[\"long\",", "[\"tall\",")
        );
        assert_eq!(rename_id(text, ThingKind::Buff, "none", "x"), None);
        let gun = "[[weapons]]\ntag = \"a\" # own\nbased_on = \"m1\"\n\n[pools.near]\nadd = { a = 2, m1 = 1 }\n\n[spawn_swap]\ntommy = \"a\"\n";
        assert_eq!(
            rename_id(gun, ThingKind::Weapon, "a", "b").as_deref(),
            Some("[[weapons]]\ntag = \"b\" # own\nbased_on = \"m1\"\n\n[pools.near]\nadd = { b = 2, m1 = 1 }\n\n[spawn_swap]\ntommy = \"b\"\n")
        );
    }
}
