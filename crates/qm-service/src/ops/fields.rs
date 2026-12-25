//! One key of a mod's TOML file at a time, for QM Engine's inspector: what a table holds,
//! a value written into it or taken out with the rest of the file left as it is, and the key a
//! problem's message is about. Works on the texts the editor holds; nothing here touches a file.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{line_col, to_u32, EngineDiagnostic};
use crate::ops::outline::KeyStep;
use crate::service::Service;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::ops::Range;
use toml_edit::{
    Array, ArrayOfTables, Document, DocumentMut, InlineTable, Item, Table, TableLike, Value,
};

/// A key to set, below the thing it belongs to; `None` takes it out, and the game's value holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct FieldEdit {
    pub key: Vec<KeyStep>,
    pub value: Option<Json>,
}

/// What is changed in one thing of a file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct FieldChange {
    pub thing: Vec<KeyStep>,
    pub edits: Vec<FieldEdit>,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

impl Service {
    /// What the table at `key` in a TOML text holds; null when there is none.
    pub fn engine_field_values(&self, text: &str, key: &[KeyStep]) -> QmResult<Json> {
        let table: toml::Table = text
            .parse()
            .map_err(|e: toml::de::Error| invalid(e.message().trim_end().to_string()))?;
        let mut at = &toml::Value::Table(table);
        for step in key {
            let next = match step {
                KeyStep::Key(k) => at.get(k),
                KeyStep::Index(i) => at.get(*i as usize),
            };
            let Some(next) = next else {
                return Ok(Json::Null);
            };
            at = next;
        }
        Ok(serde_json::to_value(at).unwrap_or(Json::Null))
    }

    /// The line `key` is written on, or that of the last table on the way to it that is there.
    pub fn engine_field_line(&self, text: &str, key: &[KeyStep]) -> Option<u32> {
        let doc = Document::parse(text).ok()?;
        let mut line = None;
        find(doc.as_table(), key, &mut line);
        line.map(|at| line_col(text, at).0)
    }

    /// The text with things changed, one after another: a thing is made when the file has none, and
    /// taken out when nothing is left in it. The rest of the text stays as it is.
    pub fn engine_field_edits(&self, text: &str, changes: &[FieldChange]) -> QmResult<String> {
        edit(text, changes)
    }
}

fn edit(text: &str, changes: &[FieldChange]) -> QmResult<String> {
    let mut doc = text
        .parse::<DocumentMut>()
        .map_err(|e| invalid(e.message().trim_end().to_string()))?;
    let bare = doc.as_table().is_empty();
    if bare {
        doc = DocumentMut::new();
    }
    for (thing, e) in changes
        .iter()
        .flat_map(|c| c.edits.iter().map(|e| (&c.thing, e)))
    {
        match &e.value {
            Some(v) => {
                let t = table_for(doc.as_table_mut(), thing)?;
                set(t, &e.key, v)?;
            }
            None => {
                take_out(doc.as_table_mut(), thing, &e.key);
            }
        }
    }
    // Comments with no table under them belong to the end of a file; new tables go below them.
    if bare && !text.trim().is_empty() {
        return Ok(format!("{}\n\n{doc}", text.trim_end()));
    }
    Ok(doc.to_string())
}

fn no_table(k: &str) -> QmError {
    invalid(format!("'{k}' is not a table in this file."))
}

/// The table at `path`, made with its header when it is not there. A place one past a list's
/// end adds an entry.
fn table_for<'a>(mut t: &'a mut Table, path: &[KeyStep]) -> QmResult<&'a mut dyn TableLike> {
    let mut i = 0;
    while let Some(step) = path.get(i) {
        let KeyStep::Key(k) = step else {
            return Err(invalid("A place in a list needs the list's name."));
        };
        let last = i + 1 == path.len();
        if let Some(KeyStep::Index(n)) = path.get(i + 1) {
            let n = *n as usize;
            let item = t
                .entry(k)
                .or_insert_with(|| Item::ArrayOfTables(ArrayOfTables::new()));
            let last = i + 2 == path.len();
            match item {
                Item::ArrayOfTables(a) => {
                    if n == a.len() {
                        a.push(Table::new());
                    }
                    t = a.get_mut(n).ok_or_else(|| no_table(k))?;
                }
                Item::Value(Value::Array(a)) if last => {
                    return a
                        .get_mut(n)
                        .and_then(Value::as_inline_table_mut)
                        .map(|t| t as &mut dyn TableLike)
                        .ok_or_else(|| no_table(k));
                }
                _ => return Err(no_table(k)),
            }
            i += 2;
            continue;
        }
        let item = t.entry(k).or_insert_with(|| {
            let mut new = Table::new();
            // `[vehicles.tiger]` needs no `[vehicles]` above it.
            new.set_implicit(!last);
            Item::Table(new)
        });
        if last {
            return item.as_table_like_mut().ok_or_else(|| no_table(k));
        }
        if !item.is_table() {
            // `vehicles = { tiger = { ... } }`: the rest of the way is inline.
            let rest = path.get(i + 1..).unwrap_or(&[]);
            return inline_for(item, rest);
        }
        t = item.as_table_mut().ok_or_else(|| no_table(k))?;
        i += 1;
    }
    Ok(t)
}

fn inline_for<'a>(item: &'a mut Item, path: &[KeyStep]) -> QmResult<&'a mut dyn TableLike> {
    let t = item
        .as_table_like_mut()
        .ok_or_else(|| invalid("This key is not a table in this file."))?;
    match path {
        [] => Ok(t),
        [KeyStep::Key(k), rest @ ..] => {
            let next = t
                .entry(k)
                .or_insert(Item::Value(Value::InlineTable(InlineTable::new())));
            inline_for(next, rest)
        }
        _ => Err(invalid("This key is not a table in this file.")),
    }
}

/// Sets `key` in a table; tables on the way that are not there are written inline.
fn set(t: &mut dyn TableLike, key: &[KeyStep], value: &Json) -> QmResult<()> {
    let (KeyStep::Key(k), rest) = key.split_first().ok_or_else(|| invalid("No key to set."))?
    else {
        return Err(invalid("A place in a list needs the list's name."));
    };
    if rest.is_empty() {
        let mut new = toml_value(value).ok_or_else(|| invalid("This value can't be written."))?;
        match t.get_mut(k).and_then(Item::as_value_mut) {
            Some(old) => {
                let decor = old.decor().clone();
                *old = new;
                *old.decor_mut() = decor;
            }
            None => {
                // `{ a = 1 }`: the space before the bracket stays before the bracket.
                let last = t.iter_mut().last().and_then(|(_, i)| i.as_value_mut());
                if let Some(d) = last.map(Value::decor_mut) {
                    if d.suffix().and_then(|s| s.as_str()) == Some(" ") {
                        d.set_suffix("");
                        new.decor_mut().set_suffix(" ");
                    }
                }
                t.insert(k, Item::Value(new));
            }
        }
        return Ok(());
    }
    if let Some(KeyStep::Index(n)) = rest.first() {
        let n = *n as usize;
        let after = rest.get(1..).unwrap_or(&[]);
        if !t.contains_key(k) {
            t.insert(k, Item::Value(Value::Array(Array::new())));
        }
        return match t.get_mut(k) {
            Some(Item::ArrayOfTables(a)) => {
                if n == a.len() {
                    a.push(Table::new());
                }
                let entry = a.get_mut(n).ok_or_else(|| no_table(k))?;
                if after.is_empty() {
                    let new = value.as_object().ok_or_else(|| no_table(k))?;
                    entry.clear();
                    for (k, v) in new {
                        set(entry, &[KeyStep::Key(k.clone())], v)?;
                    }
                    Ok(())
                } else {
                    set(entry, after, value)
                }
            }
            Some(Item::Value(Value::Array(a))) => {
                if after.is_empty() {
                    let new =
                        toml_value(value).ok_or_else(|| invalid("This value can't be written."))?;
                    if n < a.len() {
                        a.replace(n, new);
                    } else {
                        a.push(new);
                    }
                    return Ok(());
                }
                if n == a.len() {
                    a.push(Value::InlineTable(InlineTable::new()));
                }
                let entry = a
                    .get_mut(n)
                    .and_then(Value::as_inline_table_mut)
                    .ok_or_else(|| no_table(k))?;
                set(entry, after, value)
            }
            _ => Err(no_table(k)),
        };
    }
    let next = t
        .entry(k)
        .or_insert(Item::Value(Value::InlineTable(InlineTable::new())));
    set(
        next.as_table_like_mut().ok_or_else(|| no_table(k))?,
        rest,
        value,
    )
}

/// Takes `thing` + `key` out, and every table on the way that has nothing left. An entry of a
/// list stays, so that the others keep their places.
fn take_out(t: &mut dyn TableLike, thing: &[KeyStep], key: &[KeyStep]) {
    let path: Vec<KeyStep> = thing.iter().chain(key).cloned().collect();
    remove(t, &path);
}

fn remove(t: &mut dyn TableLike, path: &[KeyStep]) {
    let Some((KeyStep::Key(k), rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        t.remove(k);
        return;
    }
    let gone = match (t.get_mut(k), rest.first()) {
        (Some(Item::ArrayOfTables(a)), Some(KeyStep::Index(n))) => {
            if rest.len() == 1 {
                a.remove(*n as usize);
            } else if let Some(entry) = a.get_mut(*n as usize) {
                remove(entry, rest.get(1..).unwrap_or(&[]));
            }
            a.is_empty()
        }
        (Some(Item::Value(Value::Array(a))), Some(KeyStep::Index(n))) => {
            let n = *n as usize;
            if rest.len() == 1 {
                if n < a.len() {
                    a.remove(n);
                }
            } else if let Some(entry) = a.get_mut(n).and_then(Value::as_inline_table_mut) {
                remove(entry, rest.get(1..).unwrap_or(&[]));
            }
            a.is_empty()
        }
        (Some(item), Some(KeyStep::Key(_))) => match item.as_table_like_mut() {
            Some(sub) => {
                remove(sub, rest);
                sub.is_empty()
            }
            None => false,
        },
        _ => false,
    };
    if gone {
        t.remove(k);
    }
}

/// A JSON value as TOML: whole numbers without a point, objects inline.
fn toml_value(v: &Json) -> Option<Value> {
    Some(match v {
        Json::Null => return None,
        Json::Bool(b) => (*b).into(),
        Json::String(s) => s.as_str().into(),
        Json::Number(n) => match (n.as_i64(), n.as_f64()) {
            (Some(i), _) => i.into(),
            (None, Some(f)) if f.fract() == 0.0 && f.abs() < 1e15 => (f as i64).into(),
            (None, Some(f)) => f.into(),
            _ => return None,
        },
        Json::Array(a) => {
            let mut out = Array::new();
            for x in a {
                out.push(toml_value(x)?);
            }
            Value::Array(out)
        }
        Json::Object(m) => {
            let mut out = InlineTable::new();
            for (k, x) in m {
                out.insert(k, toml_value(x)?);
            }
            Value::InlineTable(out)
        }
    })
}

// ---- Where a problem is ----

/// The key a check's message is about, and where it is: messages begin with the place, such as
/// `qm.toml: vehicles[0] (tiger).stats.health: ...`. Only what the text really has counts, as
/// deep as the message and the text agree.
pub(crate) fn place(text: &str, message: &str) -> Option<(Vec<KeyStep>, Range<usize>)> {
    let doc = Document::parse(text).ok()?;
    let mut rest = message.trim_start();
    if let Some(at) = rest.find(".toml") {
        if !rest.get(..at)?.contains([' ', ':']) {
            rest = rest.get(at + 5..)?;
        }
    }
    let rest = rest.trim_start_matches([':', '.', ' ', '[', '`']);
    let mut key = Vec::new();
    let mut span = None;
    walk(doc.as_table(), rest, &mut key, &mut span);
    Some((key, span?))
}

/// Where `key` starts, as far as the text has it.
fn find(t: &dyn TableLike, key: &[KeyStep], at: &mut Option<usize>) {
    let Some((KeyStep::Key(k), rest)) = key.split_first() else {
        return;
    };
    let Some((own, item)) = t.get_key_value(k) else {
        return;
    };
    let span = match item {
        Item::Table(sub) => sub.span().or_else(|| own.span()),
        _ => own.span(),
    };
    *at = span.map(|s| s.start).or(*at);
    match (item, rest.first()) {
        (Item::ArrayOfTables(a), Some(KeyStep::Index(n))) => {
            if let Some(entry) = a.get(*n as usize) {
                *at = entry.span().map(|s| s.start).or(*at);
                find(entry, rest.get(1..).unwrap_or(&[]), at);
            }
        }
        (Item::Value(Value::Array(a)), Some(KeyStep::Index(n))) => {
            if let Some(v) = a.get(*n as usize) {
                *at = v.span().map(|s| s.start).or(*at);
                if let Some(e) = v.as_inline_table() {
                    find(e, rest.get(1..).unwrap_or(&[]), at);
                }
            }
        }
        (item, Some(_)) => {
            if let Some(sub) = item.as_table_like() {
                find(sub, rest, at);
            }
        }
        _ => {}
    }
}

fn walk(t: &dyn TableLike, rest: &str, key: &mut Vec<KeyStep>, span: &mut Option<Range<usize>>) {
    // Keys may hold dots, so the longest one that the message goes on from.
    let next = t
        .iter()
        .filter(|(k, _)| {
            rest.strip_prefix(k).is_some_and(|after| {
                after.is_empty()
                    || after.starts_with(['.', ':', '[', ']', '`'])
                    || after.starts_with(" (")
            })
        })
        .max_by_key(|(k, _)| k.len());
    let Some((k, item)) = next else { return };
    let mut rest = rest.get(k.len()..).unwrap_or("");
    key.push(KeyStep::Key(k.to_string()));
    let own = t.get_key_value(k).and_then(|(k, _)| k.span());
    *span = match item {
        Item::Table(sub) => sub.span().or(own),
        _ => own,
    }
    .or(span.take());
    let index = rest.strip_prefix('[').and_then(|r| {
        let (n, after) = r.split_once(']')?;
        Some((n.parse::<usize>().ok()?, after))
    });
    if let Some((_, after)) = index {
        rest = after;
    }
    let mut label = None;
    if let Some((l, after)) = rest.strip_prefix(" (").and_then(|r| r.split_once(')')) {
        label = Some(l);
        rest = after;
    }
    let named = |e: &dyn TableLike| {
        label.is_some_and(|l| {
            ["id", "tag", "reskin", "replaces", "name"]
                .iter()
                .any(|k| e.get(k).and_then(Item::as_str) == Some(l))
        })
    };
    let below = rest.strip_prefix('.');
    match item {
        Item::ArrayOfTables(a) => {
            let i = index
                .map(|(n, _)| n)
                .or_else(|| a.iter().position(|e| named(e)));
            let Some((i, entry)) = i.and_then(|i| Some((i, a.get(i)?))) else {
                return;
            };
            key.push(KeyStep::Index(to_u32(i)));
            *span = entry.span().or(span.take());
            if let Some(r) = below {
                walk(entry, r, key, span);
            }
        }
        Item::Value(Value::Array(a)) => {
            let i = index.map(|(n, _)| n).or_else(|| {
                a.iter()
                    .position(|v| v.as_inline_table().is_some_and(|e| named(e)))
            });
            let Some((i, v)) = i.and_then(|i| Some((i, a.get(i)?))) else {
                return;
            };
            key.push(KeyStep::Index(to_u32(i)));
            *span = v.span().or(span.take());
            if let (Some(r), Some(e)) = (below, v.as_inline_table()) {
                walk(e, r, key, span);
            }
        }
        item => {
            if let (Some(r), Some(sub)) = (below, item.as_table_like()) {
                walk(sub, r, key, span);
            }
        }
    }
}

/// Points a problem at its key in the file it is in.
pub(crate) fn point_at(d: &mut EngineDiagnostic, text: &str) -> bool {
    let Some((key, span)) = place(text, &d.message) else {
        return false;
    };
    let (line, column) = line_col(text, span.start);
    d.key = key;
    d.line = Some(line);
    d.column = Some(column);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(path: &str) -> Vec<KeyStep> {
        path.split('.')
            .map(|s| match s.parse() {
                Ok(n) => KeyStep::Index(n),
                Err(_) => KeyStep::Key(s.to_string()),
            })
            .collect()
    }

    fn change(text: &str, thing: &str, field: &str, value: Option<Json>) -> String {
        let edits = vec![FieldEdit {
            key: key(field),
            value,
        }];
        let thing = key(thing);
        edit(text, &[FieldChange { thing, edits }]).unwrap()
    }

    #[test]
    fn writes_and_takes_out_one_key() {
        let old = "# mine\n[vehicles.tiger]\nstats = { health = 500 } # tough\n\n[[weapons]]\ntag = \"a\"\n";
        let set = change(
            old,
            "vehicles.tiger",
            "stats.armor",
            Some(serde_json::json!(2.0)),
        );
        assert_eq!(
            set,
            old.replace("{ health = 500 }", "{ health = 500, armor = 2 }")
        );
        assert_eq!(
            change(&set, "vehicles.tiger", "stats.armor", None)
                .matches("armor")
                .count(),
            0
        );
        // The last key takes its tables with it, and nothing else.
        let none = change(old, "vehicles.tiger", "stats.health", None);
        assert!(
            !none.contains("tiger") && none.contains("[[weapons]]"),
            "{none}"
        );
        // New things get a header of their own.
        let new = change("", "soldiers.ss", "add.health", Some(serde_json::json!(25)));
        assert_eq!(new, "[soldiers.ss]\nadd = { health = 25 }\n");
        let new = change(
            "#:schema a\n",
            "soldiers.ss",
            "health",
            Some(serde_json::json!(25)),
        );
        assert_eq!(new, "#:schema a\n\n[soldiers.ss]\nhealth = 25\n");
        let two = change(old, "weapons.1", "tag", Some(serde_json::json!("b")));
        assert!(
            two.ends_with("[[weapons]]\ntag = \"a\"\n\n[[weapons]]\ntag = \"b\"\n"),
            "{two}"
        );
    }

    #[test]
    fn a_message_points_at_its_key() {
        let text = "[[weapons]]\ntag = \"a\"\n\n[[weapons]]\ntag = \"b\"\n[weapons.stats]\ndamage = -1\n\n[bodies]\nsarge = { ring = 90 }\n";
        for (message, path, line) in [
            (
                "faction.toml: weapons[1] (b).stats.damage can't be negative.",
                "weapons.1.stats",
                6,
            ),
            ("weapons (b).tag: no", "weapons.1.tag", 5),
            (
                "qm.toml: bodies.sarge.ring: a number from 0.2 to 10, not 90.",
                "bodies.sarge.ring",
                10,
            ),
            ("qm.toml [bodies]: nothing", "bodies", 9),
        ] {
            let (found, span) = place(text, message).unwrap();
            assert_eq!(
                (found, line_col(text, span.start).0),
                (key(path), line),
                "{message}"
            );
        }
        assert!(place(text, "Patch 'x' (y) had 0 matches").is_none());
    }
}
