//! One key of a mod's TOML file at a time, for QM Engine's inspector: what a table holds,
//! a value written into it or taken out with the rest of the file left as it is, and the key a
//! problem's message is about. Works on the texts the editor holds; nothing here touches a file.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{line_col, to_u32, DiagnosticFix, EngineDiagnostic};
use crate::ops::outline::KeyStep;
use crate::ops::toml_merge::{
    edit_value, merge_table, merge_value, set_item, split_head, with_head, PLAIN,
};
use crate::service::Service;
use qm_schema::faction::vanilla;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;
use std::ops::Range;
use std::sync::LazyLock;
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
    let (head, rest) = split_head(text);
    let mut doc = rest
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
    Ok(with_head(head, &doc.to_string()))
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
        let value = toml_value(value)?;
        if t.contains_key(k) {
            set_item(t, k, &value, &PLAIN);
            return Ok(());
        }
        let mut new = edit_value(&value, &PLAIN);
        // `{ a = 1 }`: the space before the bracket stays before the bracket.
        let last = t.iter_mut().last().and_then(|(_, i)| i.as_value_mut());
        if let Some(d) = last.map(Value::decor_mut) {
            if d.suffix().and_then(|s| s.as_str()) == Some(" ") {
                d.set_suffix("");
                new.decor_mut().set_suffix(" ");
            }
        }
        t.insert(k, Item::Value(new));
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
                    let new = toml_value(value)?;
                    merge_table(entry, new.as_table().ok_or_else(|| no_table(k))?, &PLAIN);
                    Ok(())
                } else {
                    set(entry, after, value)
                }
            }
            Some(Item::Value(Value::Array(a))) => {
                if after.is_empty() {
                    let new = toml_value(value)?;
                    match a.get_mut(n) {
                        Some(old) => merge_value(old, &new, &PLAIN),
                        None => a.push(edit_value(&new, &PLAIN)),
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

fn toml_value(v: &Json) -> QmResult<toml::Value> {
    toml::Value::try_from(v).map_err(|_| invalid("This value can't be written."))
}

// ---- Where a problem is ----

/// The key a check's message is about, and where it is: messages begin with the place, such as
/// `qm.toml: vehicles[0] (tiger).stats.health: ...`. Only what the text really has counts, as
/// deep as the message and the text agree.
fn place(doc: &Table, message: &str) -> Option<(Vec<KeyStep>, Range<usize>)> {
    let mut rest = message.trim_start();
    if let Some(at) = rest.find(".toml") {
        if !rest.get(..at)?.contains([' ', ':']) {
            rest = rest.get(at + 5..)?;
        }
    }
    let rest = rest.trim_start_matches([':', '.', ' ', '[', '`']);
    let mut said = Vec::new();
    // A table's reader ends with where in it the mistake is.
    if let Some((_, under)) = message.trim_end().rsplit_once("\nin `") {
        let under = under.trim_end_matches('`');
        let table = rest.split(": ").next().unwrap_or("");
        said.extend([format!("{table}.{under}"), under.to_string()]);
    }
    said.push(rest.to_string());
    // The checks name a side's keys as if the first [[faction]] block were the top level and the
    // second a table named after its side.
    if doc.get("faction").is_some_and(Item::is_array_of_tables) {
        let once = qm_schema::faction::BLOCK_ONCE_KEYS;
        said = said
            .into_iter()
            .flat_map(|s| {
                let half = ["allied.", "axis."].iter().find_map(|h| s.strip_prefix(h));
                let shared = once.iter().any(|k| s.starts_with(k)).then_some(s.as_str());
                let second = half.or(shared).map(|s| format!("faction[1].{s}"));
                [Some(format!("faction[0].{s}")), second, Some(s)]
            })
            .flatten()
            .collect();
        // What is at the top level comes before a block of the same words.
        said.sort_by_key(|s| s.starts_with("faction["));
    }
    said.iter().find_map(|s| {
        let mut key = Vec::new();
        let mut span = None;
        walk(doc, s, &mut key, &mut span);
        let in_block = s.starts_with("faction[0].") || s.starts_with("faction[1].");
        (!in_block || key.len() > 2).then_some(())?;
        Some((key, span?))
    })
}

/// The part of the file at `key`.
enum Part<'a> {
    Table(&'a dyn TableLike),
    Value(&'a Value),
    Tables(&'a ArrayOfTables),
}

impl<'a> Part<'a> {
    fn of(item: &'a Item) -> Option<Self> {
        match item {
            Item::Table(t) => Some(Part::Table(t)),
            Item::ArrayOfTables(a) => Some(Part::Tables(a)),
            Item::Value(v) => Some(Part::Value(v)),
            Item::None => None,
        }
    }

    fn at(self, key: &[KeyStep]) -> Option<Self> {
        let Some((step, rest)) = key.split_first() else {
            return Some(self);
        };
        let next = match (self, step) {
            (Part::Table(t), KeyStep::Key(k)) => Part::of(t.get(k)?),
            (Part::Value(Value::InlineTable(t)), KeyStep::Key(k)) => {
                Part::of(TableLike::get(t, k)?)
            }
            (Part::Value(Value::Array(a)), KeyStep::Index(i)) => {
                a.get(*i as usize).map(Part::Value)
            }
            (Part::Tables(a), KeyStep::Index(i)) => {
                a.get(*i as usize).map(|t| Part::Table(t as &dyn TableLike))
            }
            _ => None,
        };
        next?.at(rest)
    }

    /// Where `word` is written in it, as a key or, unless it is one, as a text.
    fn find(&self, word: &str, is_key: bool, out: &mut Vec<Range<usize>>) {
        let each = |t: &'a dyn TableLike, out: &mut Vec<Range<usize>>| {
            for (k, item) in t.iter() {
                if k == word {
                    out.extend(t.get_key_value(k).and_then(|(k, _)| k.span()));
                }
                if let Some(part) = Part::of(item) {
                    part.find(word, is_key, out);
                }
            }
        };
        match self {
            Part::Table(t) => each(*t, out),
            Part::Value(Value::InlineTable(t)) => each(t, out),
            Part::Value(Value::Array(a)) => a.iter().for_each(|v| {
                Part::Value(v).find(word, is_key, out);
            }),
            Part::Value(v) if !is_key && v.as_str() == Some(word) => out.extend(v.span()),
            Part::Value(_) => {}
            Part::Tables(a) => a.iter().for_each(|t| each(t, out)),
        }
    }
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
    // `[sound_lines].rain` names a key of the table, as `sound_lines.rain` does.
    let below = rest.strip_prefix("].").or_else(|| rest.strip_prefix('.'));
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

/// A pattern of this file's own.
fn pattern(re: &str) -> regex::Regex {
    #[allow(clippy::expect_used)]
    regex::Regex::new(re).expect("a pattern that reads")
}

/// Points a problem at its key in the file it is in.
pub(crate) fn point_at(d: &mut EngineDiagnostic, text: &str) -> bool {
    static AT_LINE: LazyLock<regex::Regex> =
        LazyLock::new(|| pattern(r"\bat line (\d+),? column (\d+)"));
    if let Some(at) = AT_LINE.captures(&d.message) {
        d.line = at[1].parse().ok();
        d.column = at[2].parse().ok();
        return true;
    }
    let Ok(doc) = Document::parse(text) else {
        return false;
    };
    let Some((key, mut span)) = place(doc.as_table(), &d.message) else {
        return false;
    };
    // The word that is wrong may stand further down in what the message names.
    if let Some(said) = Said::read(&d.message) {
        let mut found = Vec::new();
        if let (Some(word), Some(part)) = (&said.word, Part::Table(doc.as_table()).at(&key)) {
            part.find(word, said.is_key, &mut found);
        }
        if let [one] = found.as_slice() {
            span = one.clone();
        }
    }
    let (line, column) = line_col(text, span.start);
    d.key = key;
    d.line = Some(line);
    d.column = Some(column);
    true
}

// ---- What would put it right ----

/// What a message says is wrong, and what may stand there instead.
struct Said {
    /// The word that is wrong; none when the message leaves it to its place.
    word: Option<String>,
    is_key: bool,
    options: Vec<String>,
    /// The options are the few nearest already, in order.
    nearest: bool,
}

/// `a, b or c` as words; none when one of them is no plain name.
fn words(list: &str) -> Option<Vec<String>> {
    let out: Vec<String> = list
        .split(", ")
        .flat_map(|w| w.split(" or "))
        .map(|w| w.trim().trim_matches(['`', '"', '\'']).to_string())
        .collect();
    let plain = |w: &String| {
        w.contains(|c: char| c.is_ascii_alphanumeric())
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | ':' | '/'))
    };
    out.iter().all(plain).then_some(out)
}

impl Said {
    fn read(message: &str) -> Option<Self> {
        static NEAR: LazyLock<regex::Regex> = LazyLock::new(|| {
            pattern(r#"(?:"([^"]+)"|'([^']+)'|(\S+)) \((?:near|nearest): ([^)]+)\)"#)
        });
        static UNKNOWN: LazyLock<regex::Regex> = LazyLock::new(|| {
            pattern(
                r"unknown (field|variant) `([^`]+)`, expected (?:one of )?((?:`[^`]+`(?:, | or )?)+)",
            )
        });
        static TAKES: LazyLock<regex::Regex> =
            LazyLock::new(|| pattern(r#"unknown key "([^"]+)"\. It takes (.+)\.$"#));
        static WRONG: LazyLock<regex::Regex> = LazyLock::new(|| {
            pattern(r#"(?:"([^"]+)"|'([^']+)') (?:is not |unit; |voice folder; )"#)
        });
        static NOT: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r#", not "([^"]+)"\.?$"#));
        static ONE_OF: LazyLock<regex::Regex> = LazyLock::new(|| {
            pattern(
                r#"[:;] (?:use )?one of:? (.+?)(?:, not "[^"]*"\.?$|, or [^a-z]|, "| \(|; |\. |\.$|$)"#,
            )
        });
        static LISTED: LazyLock<regex::Regex> = LazyLock::new(|| {
            pattern(r"is not one of(?:[^(;.,]* \(([^)]+)\)|:? ([^(;]+?)(?:\. |\.$|$))")
        });
        static ASIDE: LazyLock<regex::Regex> = LazyLock::new(|| pattern(r" \([^)]*\)"));

        let first = |at: &regex::Captures<'_>, groups: &[usize]| {
            groups
                .iter()
                .find_map(|i| at.get(*i))
                .map(|m| m.as_str().to_string())
        };
        if let Some(at) = NEAR.captures(message) {
            return Some(Self {
                word: first(&at, &[1, 2, 3]),
                is_key: false,
                options: words(&at[4])?,
                nearest: true,
            });
        }
        if let Some(at) = UNKNOWN.captures(message) {
            return Some(Self {
                word: first(&at, &[2]),
                is_key: &at[1] == "field",
                options: words(&at[3])?,
                nearest: false,
            });
        }
        if let Some(at) = TAKES.captures(message) {
            return Some(Self {
                word: first(&at, &[1]),
                is_key: true,
                options: words(&at[2])?,
                nearest: false,
            });
        }
        let refused = NOT.captures(message);
        let options = if let Some(at) = ONE_OF.captures(message) {
            words(&at[1])?
        } else if let Some(at) = LISTED.captures(message) {
            let bare = at.get(1).is_none();
            let list = words(&first(&at, &[1, 2])?)?;
            // "is not one of the game's" ends without a list.
            if bare && list.len() < 2 {
                return None;
            }
            list
        } else {
            // `side: "allied" or "axis", not "alied".`: nothing but the choices in between.
            let not = refused.as_ref()?.get(0)?.start();
            let (_, choice) = message.get(..not)?.rsplit_once(": ")?;
            let choice = ASIDE.replace_all(choice.get(choice.find('"')?..)?, "");
            let list = words(&choice)?;
            if choice.matches('"').count() != 2 * list.len() {
                return None;
            }
            list
        };
        let word = refused
            .and_then(|at| first(&at, &[1]))
            .or_else(|| first(&WRONG.captures(message)?, &[1, 2]));
        Some(Self {
            is_key: word.is_none() && message.contains(": not a "),
            word,
            options,
            nearest: false,
        })
    }
}

/// The text of `line` to put `new` in for, and that text with it: a name in its quotes, or a key;
/// none when it is not there exactly once.
fn swap(line: &str, word: &str, new: &str, is_key: bool) -> Option<DiagnosticFix> {
    // What is in a comment is not what the message is about.
    let code = line.split(" #").next().unwrap_or(line);
    let once = |old: &str| code.contains(old) && line.matches(old).count() == 1;
    let fix = |old: String, new: String| once(&old).then_some(DiagnosticFix { old, new });
    if !is_key {
        for q in ['"', '\''] {
            if code.contains(&format!("{q}{word}{q}")) {
                return fix(format!("{q}{word}{q}"), format!("{q}{new}{q}"));
            }
        }
    }
    let part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-');
    let (at, _) = code.match_indices(word).find(|(at, _)| {
        let end = at + word.len();
        !code[..*at].ends_with(part) && !code[end..].starts_with(part)
    })?;
    let after = &code[at + word.len()..];
    let name = after.trim_start_matches(['"', '\'']);
    // With its `=` when the value holds the word too.
    let up_to = |c: char| after.find(c).map_or("", |i| &after[..=i]);
    match name.trim_start().chars().next()? {
        '=' => fix(word.into(), new.into()).or_else(|| {
            fix(
                format!("{word}{}", up_to('=')),
                format!("{new}{}", up_to('=')),
            )
        }),
        '.' | ']' => fix(word.into(), new.into()),
        _ => None,
    }
}

/// What to put on a problem's line to put it right, the likeliest first; none when that is a
/// guess.
pub(crate) fn fixes(d: &EngineDiagnostic, text: &str) -> Vec<DiagnosticFix> {
    const MOST: usize = 3;
    let line = d.line.and_then(|n| text.lines().nth(n as usize - 1));
    let (Some(line), Some(mut said)) = (line, Said::read(&d.message)) else {
        return Vec::new();
    };
    let is_toml = d.path.as_ref().is_some_and(|p| p.ends_with(".toml"));
    let word = said.word.take().or_else(|| {
        let Some(KeyStep::Key(k)) = d.key.last() else {
            return None;
        };
        if said.is_key {
            return Some(k.clone());
        }
        let doc = Document::parse(text).ok()?;
        match Part::Table(doc.as_table()).at(&d.key)? {
            Part::Value(v) => v.as_str().map(str::to_string),
            _ => None,
        }
    });
    let Some(word) = word else { return Vec::new() };
    let low = word.to_lowercase();
    let far = |o: &String| vanilla::edit_distance(&o.to_lowercase(), &low);
    let longest = |o: &String| o.chars().count().max(word.chars().count());
    let mut options = said.options;
    options.retain(|o| *o != word);
    if said.is_key {
        // `lenght` is as far from `height` as from `length`: a slip is seldom in the first letter.
        let rank = |o: &String| (far(o), o.chars().next() != low.chars().next());
        options.sort_by_key(rank);
        options.retain(|o| far(o) <= longest(o) / 3);
        // Two as near as each other: either would be a guess.
        if let [a, b, ..] = options.as_slice() {
            if rank(a) == rank(b) {
                return Vec::new();
            }
        }
        options.truncate(1);
    } else if !said.nearest {
        let few = options.len() <= MOST;
        options.sort_by_key(far);
        options.retain(|o| few || far(o) <= longest(o) / 2);
    }
    options.truncate(MOST);
    options
        .iter()
        .filter_map(|new| swap(line, &word, new, said.is_key))
        .filter(|fix| {
            // A key that is there already would be there twice.
            let after = |l: &str| l.replacen(&fix.old, &fix.new, 1);
            let whole: String = text
                .split_inclusive('\n')
                .enumerate()
                .map(|(i, l)| match Some(to_u32(i + 1)) == d.line {
                    true => after(l),
                    false => l.to_string(),
                })
                .collect();
            !is_toml || whole.parse::<toml::Table>().is_ok()
        })
        .collect()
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
    fn a_list_keeps_its_headers_and_comments() {
        let old = "#:schema a\n# mine\n\n[[vehicles.tiger.turrets]] # first\nid = \"a\"\n\n# The bow gun.\n[[vehicles.tiger.turrets]]\nid = \"b\"\narc = [-20, 20] # narrow\n[vehicles.tiger.turrets.gun]\nrate = 1.0 # slow\n\n[[weapons]]\ntag = \"w\"\n";
        let (a, b) = (
            serde_json::json!({ "id": "a" }),
            serde_json::json!({ "id": "b", "arc": [-20, 30], "gun": { "rate": 1 } }),
        );
        let turned = change(
            old,
            "vehicles.tiger",
            "turrets",
            Some(serde_json::json!([b, a, { "id": "c" }])),
        );
        assert_eq!(
            turned,
            "#:schema a\n# mine\n\n# The bow gun.\n[[vehicles.tiger.turrets]]\nid = \"b\"\narc = [-20, 30] # narrow\n[vehicles.tiger.turrets.gun]\nrate = 1.0 # slow\n[[vehicles.tiger.turrets]] # first\nid = \"a\"\n\n[[vehicles.tiger.turrets]]\nid = \"c\"\n\n[[weapons]]\ntag = \"w\"\n"
        );
        // The first table goes without the file's opening lines.
        let none = change(old, "vehicles", "tiger", None);
        assert_eq!(none, "#:schema a\n# mine\n\n[[weapons]]\ntag = \"w\"\n");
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
            let doc = Document::parse(text).unwrap();
            let (found, span) = place(doc.as_table(), message).unwrap();
            assert_eq!(
                (found, line_col(text, span.start).0),
                (key(path), line),
                "{message}"
            );
        }
        let doc = Document::parse(text).unwrap();
        assert!(place(doc.as_table(), "Patch 'x' (y) had 0 matches").is_none());
    }

    #[test]
    fn a_fix_is_offered_only_where_it_is_sure() {
        let text = "[[faction]]\nreplaces = \"allied\"\n[faction.units.base]\nfoldr = \"foldr\"\n[[faction]]\nreplaces = \"axis\"\n[faction.units.base]\nfolder = \"a\"\nfoldr = \"b\"\n[[weapons]]\ntag = \"a\"\nside = 'alied' # or \"axis\"\nsounds = [\n  \"contct\",\n]\n";
        let found = |message: &str| {
            let mut d = EngineDiagnostic {
                path: Some("faction.toml".into()),
                key: Vec::new(),
                line: None,
                column: None,
                end_line: None,
                end_column: None,
                severity: crate::ops::engine::EngineSeverity::Error,
                message: message.into(),
                feature: None,
                fixes: Vec::new(),
                source: String::new(),
            };
            point_at(&mut d, text);
            let fixes: Vec<(String, String)> = fixes(&d, text)
                .into_iter()
                .map(|f| (f.old, f.new))
                .collect();
            (d.line.unwrap_or(0), fixes)
        };
        let fix = |old: &str, new: &str| (old.to_string(), new.to_string());
        let unknown = "unknown field `foldr`, expected one of `folder`, `frames`\nin ";
        for (message, line, fixes) in [
            // The value holds the word too, and the second block has the right key already.
            (
                format!("faction.toml: {unknown}`units.base`"),
                4,
                vec![fix("foldr =", "folder =")],
            ),
            (
                format!("faction.toml: {unknown}`axis.units.base`"),
                9,
                vec![],
            ),
            (
                "weapons[0] (a).side: \"allied\" or \"axis\", not \"alied\".".into(),
                12,
                vec![fix("'alied'", "'allied'"), fix("'alied'", "'axis'")],
            ),
            (
                "weapons[0].side: one of allied, axis, both, any.".into(),
                12,
                vec![fix("'alied'", "'allied'")],
            ),
            (
                "weapons[0].sounds: the game has no sound contct (nearest: contact, contact1)"
                    .into(),
                14,
                vec![
                    fix("\"contct\"", "\"contact\""),
                    fix("\"contct\"", "\"contact1\""),
                ],
            ),
            (
                "weapons[0].tag: \"a\" is not one of the game's weapons; it needs a mod.".into(),
                11,
                vec![],
            ),
        ] {
            assert_eq!(found(&message), (line, fixes), "{message}");
        }
    }
}
