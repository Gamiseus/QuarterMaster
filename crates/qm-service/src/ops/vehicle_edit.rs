//! The Vehicles view's editor: a vehicle's turrets and overlays as the mod wrote them, read
//! from the entry each list comes from (the most specific that sets it: the variant shown,
//! the faction's vehicle, then `qm.toml`'s `[vehicles.<tag>]`, its side's, `all`) and written
//! back there. Each turret or overlay read from the file is edited in place, so its comments
//! and the rest of the file stay as they were.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{decode_text, encode_text, write_atomic};
use crate::ops::studio::add_feature;
use crate::service::Service;
use qm_schema::faction::{resolve_overlays, resolve_turrets, vanilla, OverlayDef, TurretDef};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

/// A turret as edited: its place in the list read from the file (none: a new one).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TurretEdit {
    pub was: Option<u32>,
    pub def: TurretDef,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct OverlayEdit {
    pub was: Option<u32>,
    pub def: OverlayDef,
}

/// The lists as edited, in the order they are written; none: as the file has it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleEdits {
    pub turrets: Option<Vec<TurretEdit>>,
    pub overlays: Option<Vec<OverlayEdit>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleSaved {
    pub message: String,
    pub warnings: Vec<String>,
}

/// Where a list is written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Home {
    /// `qm.toml` `[vehicles.<key>]`.
    Qm(String),
    /// The faction's vehicle for the tag.
    Faction,
    /// The faction's variant of the tag.
    Variant(String),
}

impl Home {
    fn file(&self) -> &'static str {
        match self {
            Home::Qm(_) => "qm.toml",
            _ => "faction.toml",
        }
    }

    /// The entry, as the loader's checks name it.
    pub(crate) fn label(&self, tag: &str) -> String {
        match self {
            Home::Qm(k) => format!("qm.toml [vehicles.{k}]"),
            Home::Faction => format!("faction.toml vehicle {tag}"),
            Home::Variant(v) => format!("faction.toml variant {v}"),
        }
    }

    /// Where a save writes, in plain words.
    pub(crate) fn words(&self, tag: &str) -> String {
        match self {
            Home::Qm(k) if k == "all" => {
                "qm.toml [vehicles.all], which every vehicle without its own takes".into()
            }
            Home::Qm(k) if k == "allied" || k == "axis" => {
                format!("qm.toml [vehicles.{k}], which every {k} vehicle without its own takes")
            }
            Home::Qm(k) => format!("qm.toml [vehicles.{k}]"),
            Home::Faction => format!("faction.toml, its vehicle {tag}"),
            Home::Variant(v) => format!("faction.toml, its variant {v}"),
        }
    }
}

/// A list as written, and where it is saved. `list` is none when nothing sets it.
pub(crate) struct Written<T> {
    pub home: Home,
    pub list: Option<Vec<T>>,
}

/// A table path in a document: keys and array places.
#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Key(String),
    Idx(usize),
}

fn table_at<'a>(t: &'a Table, path: &[Seg]) -> Option<&'a Table> {
    match path {
        [] => Some(t),
        [Seg::Key(k), Seg::Idx(i), rest @ ..] if t.get(k)?.is_array_of_tables() => {
            table_at(t.get(k)?.as_array_of_tables()?.get(*i)?, rest)
        }
        [Seg::Key(k), rest @ ..] => table_at(t.get(k)?.as_table()?, rest),
        _ => None,
    }
}

fn table_at_mut<'a>(t: &'a mut Table, path: &[Seg]) -> Option<&'a mut Table> {
    match path {
        [] => Some(t),
        [Seg::Key(k), Seg::Idx(i), rest @ ..] if t.get(k)?.is_array_of_tables() => {
            table_at_mut(t.get_mut(k)?.as_array_of_tables_mut()?.get_mut(*i)?, rest)
        }
        [Seg::Key(k), rest @ ..] => table_at_mut(t.get_mut(k)?.as_table_mut()?, rest),
        _ => None,
    }
}

/// The `[[<list>]]` entries anywhere in the document (top level, a side's table, a
/// `[[faction]]` block) that `hit` picks.
// shortcut: entries written as inline tables (vehicles = [{ ... }]) are not found; upgrade if
// a mod writes its faction's vehicles that way.
fn entries(doc: &DocumentMut, list: &str, hit: &dyn Fn(&Table) -> bool) -> Vec<Vec<Seg>> {
    fn walk(
        t: &Table,
        path: &[Seg],
        list: &str,
        hit: &dyn Fn(&Table) -> bool,
        out: &mut Vec<Vec<Seg>>,
    ) {
        for (k, item) in t.iter() {
            let mut p = path.to_vec();
            p.push(Seg::Key(k.to_string()));
            match item {
                Item::ArrayOfTables(a) => {
                    for (i, sub) in a.iter().enumerate() {
                        let mut q = p.clone();
                        q.push(Seg::Idx(i));
                        if k == list {
                            if hit(sub) {
                                out.push(q);
                            }
                        } else {
                            walk(sub, &q, list, hit, out);
                        }
                    }
                }
                Item::Table(sub) => walk(sub, &p, list, hit, out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(doc.as_table(), &[], list, hit, &mut out);
    out
}

fn str_is(t: &Table, key: &str, want: &str) -> bool {
    t.get(key).and_then(Item::as_str) == Some(want)
}

/// The path to the faction's entry for the tag (a variant's with `variant`), or why it is
/// not one place.
fn faction_entry(
    doc: &DocumentMut,
    tag: &str,
    variant: Option<&str>,
) -> Result<Option<Vec<Seg>>, String> {
    let found = match variant {
        Some(v) => entries(doc, "vehicle_variants", &|t| {
            str_is(t, "of", tag) && str_is(t, "id", v)
        }),
        None => entries(doc, "vehicles", &|t| str_is(t, "reskin", tag)),
    };
    match found.len() {
        0 => Ok(None),
        1 => Ok(found.into_iter().next()),
        _ => Err(format!(
            "faction.toml has {} entries for {}, so the editor cannot tell which to change.",
            found.len(),
            variant.unwrap_or(tag)
        )),
    }
}

#[derive(Deserialize)]
struct Wrap<T> {
    v: T,
}

/// A list key of a table, as written: none when it is not there.
fn list_in<T: DeserializeOwned>(t: &Table, key: &str) -> Result<Option<Vec<T>>, String> {
    let text = match t.get(key) {
        None => return Ok(None),
        Some(Item::Value(v)) => v.to_string(),
        Some(Item::ArrayOfTables(a)) => a.clone().into_array().to_string(),
        Some(_) => return Err(format!("{key} is not a list")),
    };
    toml::from_str::<Wrap<Vec<T>>>(&format!("v = {text}"))
        .map(|w| Some(w.v))
        .map_err(|e| format!("{key} has a mistake: {}", e.message()))
}

fn read_doc(dir: &Path, file: &str) -> QmResult<Option<(DocumentMut, bool, bool)>> {
    let bytes = match std::fs::read(dir.join(file)) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(QmError::new(
                ErrorKind::Io,
                format!("{file} could not be read: {e}"),
            ))
        }
    };
    let f = decode_text(file, &bytes)?;
    let doc = f.text.parse::<DocumentMut>().map_err(|e| {
        QmError::new(
            ErrorKind::InvalidInput,
            format!("{file} has a mistake: {}", e.message()),
        )
    })?;
    Ok(Some((doc, f.crlf, f.bom)))
}

/// A vehicle's turret and overlay lists as the mod wrote them, each with where it is saved,
/// whether its main gun is fixed in the hull, and what could not be read.
pub(crate) fn written_lists(
    dir: &Path,
    tag: &str,
    side: &str,
    variant: Option<&str>,
) -> (Written<TurretDef>, Written<OverlayDef>, bool, Vec<String>) {
    let mut notes = Vec::new();
    let qm = read_doc(dir, "qm.toml").unwrap_or_else(|e| {
        notes.push(e.message);
        None
    });
    let faction = read_doc(dir, "faction.toml").unwrap_or_else(|e| {
        notes.push(e.message);
        None
    });
    let mut entry = |v: Option<&str>| -> Option<Vec<Seg>> {
        let (doc, ..) = faction.as_ref()?;
        faction_entry(doc, tag, v).unwrap_or_else(|e| {
            notes.push(e);
            None
        })
    };
    let var_path = variant.and_then(|v| entry(Some(v)));
    let veh_path = entry(None);
    // Each place in order, most specific first: (home, the table there).
    let mut places: Vec<(Home, Option<&Table>)> = Vec::new();
    if let (Some(v), Some(p)) = (variant, &var_path) {
        places.push((
            Home::Variant(v.to_string()),
            faction
                .as_ref()
                .and_then(|(d, ..)| table_at(d.as_table(), p)),
        ));
    }
    if let Some(p) = &veh_path {
        places.push((
            Home::Faction,
            faction
                .as_ref()
                .and_then(|(d, ..)| table_at(d.as_table(), p)),
        ));
    }
    for key in [tag, side, "all"] {
        let t = qm
            .as_ref()
            .and_then(|(d, ..)| d.get("vehicles")?.as_table()?.get(key)?.as_table());
        places.push((Home::Qm(key.to_string()), t));
    }
    // A list nothing sets is saved to the variant shown, else the faction's vehicle, else
    // qm.toml [vehicles.<tag>].
    let fallback = places
        .iter()
        .find(|(h, t)| t.is_some() || matches!(h, Home::Qm(k) if k == tag))
        .map(|(h, _)| h.clone())
        .unwrap_or_else(|| Home::Qm(tag.to_string()));
    fn pick<T: DeserializeOwned>(
        places: &[(Home, Option<&Table>)],
        key: &str,
        tag: &str,
        fallback: &Home,
        notes: &mut Vec<String>,
    ) -> Written<T> {
        for (home, t) in places {
            let Some(t) = t else { continue };
            match list_in::<T>(t, key) {
                Ok(Some(list)) => {
                    return Written {
                        home: home.clone(),
                        list: Some(list),
                    }
                }
                Ok(None) => {}
                Err(e) => notes.push(format!("{}: {e}", home.words(tag))),
            }
        }
        Written {
            home: fallback.clone(),
            list: None,
        }
    }
    let turrets = pick(&places, "turrets", tag, &fallback, &mut notes);
    let overlays = pick(&places, "overlays", tag, &fallback, &mut notes);
    let fixed_gun = places
        .iter()
        .filter_map(|(_, t)| t.as_ref()?.get("fixed_gun")?.as_bool())
        .next()
        .unwrap_or(false);
    (turrets, overlays, fixed_gun, notes)
}

// ---- Writing ----

/// A number as the file would have it: whole numbers without a point.
fn num(v: f64) -> Value {
    let r = (v * 1000.0).round() / 1000.0;
    if r.fract() == 0.0 && r.abs() < 1e15 {
        Value::from(r as i64)
    } else {
        Value::from(r)
    }
}

fn edit_value(v: &toml::Value) -> Value {
    match v {
        toml::Value::String(s) => Value::from(s.as_str()),
        toml::Value::Integer(i) => Value::from(*i),
        toml::Value::Float(f) => num(*f),
        toml::Value::Boolean(b) => Value::from(*b),
        toml::Value::Datetime(d) => Value::from(d.to_string().as_str()),
        toml::Value::Array(a) => {
            let mut out = Array::new();
            for x in a {
                out.push(edit_value(x));
            }
            Value::Array(out)
        }
        toml::Value::Table(t) => {
            let mut out = InlineTable::new();
            for (k, x) in ordered(t) {
                out.insert(k, edit_value(x));
            }
            Value::InlineTable(out)
        }
    }
}

/// The order keys are written in, as the wiki and templates write them (turrets, overlays,
/// guns); another key goes after.
const ORDER: &[&str] = &[
    "id",
    "parent",
    "file",
    "size",
    "offset",
    "pivot",
    "facing",
    "spin",
    "follows",
    "aims",
    "arc",
    "turn_rate",
    "range",
    "targets",
    "layer",
    "when",
    "gun",
    "flash",
    "fires",
    "damage",
    "burst",
    "interval",
    "reload",
    "ammo",
    "muzzle",
    "cone",
    "sound",
    "crew",
    "flame",
];

fn ordered(t: &toml::Table) -> Vec<(&String, &toml::Value)> {
    let mut out: Vec<(&String, &toml::Value)> = t.iter().collect();
    out.sort_by_key(|(k, _)| ORDER.iter().position(|o| o == k).unwrap_or(ORDER.len()));
    out
}

/// The same value, a whole float and an integer alike.
fn same(a: &toml::Value, b: &toml::Value) -> bool {
    use toml::Value::*;
    match (a, b) {
        (Integer(x), Float(y)) | (Float(y), Integer(x)) => (*x as f64 - y).abs() < 1e-9,
        (Float(x), Float(y)) => (x - y).abs() < 1e-9,
        (Array(x), Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        (Table(x), Table(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

fn read_value(v: &Value) -> Option<toml::Value> {
    toml::from_str::<Wrap<toml::Value>>(&format!("v = {}", v.to_string().trim()))
        .ok()
        .map(|w| w.v)
}

/// An inline table made to hold `new`: keys it no longer has taken out, changed ones set in
/// their place, new ones added at the end; a key left as it was keeps its writing.
fn merge_inline(it: &mut InlineTable, new: &toml::Table) {
    let gone: Vec<String> = it
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !new.contains_key(k))
        .collect();
    let mut reshaped = !gone.is_empty();
    for k in gone {
        it.remove(&k);
    }
    for (k, v) in ordered(new) {
        match (it.get_mut(k), v) {
            (Some(Value::InlineTable(sub)), toml::Value::Table(nt)) => merge_inline(sub, nt),
            (Some(old), v) => {
                if !read_value(old).is_some_and(|o| same(&o, v)) {
                    let decor = old.decor().clone();
                    *old = edit_value(v);
                    *old.decor_mut() = decor;
                }
            }
            (None, v) => {
                it.insert(k, edit_value(v));
                reshaped = true;
            }
        }
    }
    // Keys added or taken out: spaced as the rest of the file writes them.
    if reshaped {
        it.fmt();
    }
}

/// The same for a table written as `[[...]]`.
fn merge_table(t: &mut Table, new: &toml::Table) {
    let gone: Vec<String> = t
        .iter()
        .map(|(k, _)| k.to_string())
        .filter(|k| !new.contains_key(k))
        .collect();
    for k in gone {
        t.remove(&k);
    }
    for (k, v) in ordered(new) {
        match (t.get_mut(k), v) {
            (Some(Item::Value(Value::InlineTable(sub))), toml::Value::Table(nt)) => {
                merge_inline(sub, nt)
            }
            (Some(Item::Value(old)), v) => {
                if !read_value(old).is_some_and(|o| same(&o, v)) {
                    let decor = old.decor().clone();
                    *old = edit_value(v);
                    *old.decor_mut() = decor;
                }
            }
            _ => {
                t.insert(k, Item::Value(edit_value(v)));
            }
        }
    }
}

fn as_table<T: Serialize>(def: &T) -> QmResult<toml::Table> {
    match toml::Value::try_from(def) {
        Ok(toml::Value::Table(t)) => Ok(t),
        _ => Err(QmError::new(
            ErrorKind::Internal,
            "An entry could not be written as TOML.",
        )),
    }
}

/// Writes `key` (`turrets` or `overlays`) into the table as `items`: (its place in the list
/// read, what it holds now), in order.
fn write_list(t: &mut Table, key: &str, items: &[(Option<usize>, toml::Table)]) {
    match t.get_mut(key) {
        Some(Item::ArrayOfTables(aot)) if !items.is_empty() => {
            let old: Vec<Table> = aot.iter().cloned().collect();
            // The file writes tables in the order of their places: each takes the next of the
            // old places, and one more the last, so all stay under the same entry.
            let mut places: Vec<isize> = old.iter().filter_map(Table::position).collect();
            places.sort_unstable();
            let mut out = ArrayOfTables::new();
            for (n, (was, new)) in items.iter().enumerate() {
                let mut table = was.and_then(|i| old.get(i).cloned()).unwrap_or_default();
                merge_table(&mut table, new);
                table.set_position(places.get(n).or(places.last()).copied());
                out.push(table);
            }
            *aot = out;
        }
        Some(Item::Value(Value::Array(arr))) => {
            let old: Vec<Value> = arr.iter().cloned().collect();
            let lines = old.is_empty()
                || old.iter().any(|v| {
                    v.decor()
                        .prefix()
                        .and_then(|p| p.as_str())
                        .is_some_and(|p| p.contains('\n'))
                });
            let mut out = Array::new();
            for (was, new) in items {
                let mut it = match was.and_then(|i| old.get(i)) {
                    Some(Value::InlineTable(it)) => it.clone(),
                    _ => InlineTable::new(),
                };
                let fresh = it.is_empty();
                merge_inline(&mut it, new);
                let mut v = Value::InlineTable(it);
                if fresh {
                    v.decor_mut().set_prefix(if lines { "\n  " } else { " " });
                } else if let Some(Value::InlineTable(o)) = was.and_then(|i| old.get(i)) {
                    *v.decor_mut() = o.decor().clone();
                }
                out.push_formatted(v);
            }
            if items.is_empty() {
                out.set_trailing("");
                out.set_trailing_comma(false);
            } else if old.is_empty() {
                out.set_trailing("\n");
                out.set_trailing_comma(true);
            } else {
                out.set_trailing(arr.trailing().as_str().unwrap_or(""));
                out.set_trailing_comma(arr.trailing_comma());
            }
            *out.decor_mut() = arr.decor().clone();
            *arr = out;
        }
        _ => {
            let mut out = Array::new();
            for (_, new) in items {
                let mut it = InlineTable::new();
                merge_inline(&mut it, new);
                let mut v = Value::InlineTable(it);
                v.decor_mut().set_prefix("\n  ");
                out.push_formatted(v);
            }
            if !items.is_empty() {
                out.set_trailing("\n");
                out.set_trailing_comma(true);
            }
            t.insert(key, Item::Value(Value::Array(out)));
        }
    }
}

/// The table a list is written to, made in qm.toml when it is not there yet.
fn home_table<'a>(
    doc: &'a mut DocumentMut,
    home: &Home,
    tag: &str,
) -> Result<&'a mut Table, String> {
    match home {
        Home::Qm(key) => {
            let root = doc.as_table_mut();
            if !root.contains_key("vehicles") {
                let mut v = Table::new();
                v.set_implicit(true);
                root.insert("vehicles", Item::Table(v));
            }
            let vehicles = root
                .get_mut("vehicles")
                .and_then(Item::as_table_mut)
                .ok_or("qm.toml's vehicles is not a table [vehicles.<tag>].")?;
            if !vehicles.contains_key(key) {
                vehicles.insert(key, Item::Table(Table::new()));
            }
            vehicles
                .get_mut(key)
                .and_then(Item::as_table_mut)
                .ok_or_else(|| format!("qm.toml's vehicles.{key} is not a table."))
        }
        Home::Faction | Home::Variant(_) => {
            let v = match home {
                Home::Variant(v) => Some(v.as_str()),
                _ => None,
            };
            let path = faction_entry(doc, tag, v)?
                .ok_or_else(|| format!("faction.toml has no entry for {}.", v.unwrap_or(tag)))?;
            table_at_mut(doc.as_table_mut(), &path)
                .ok_or_else(|| "faction.toml's entry could not be found again.".into())
        }
    }
}

/// A list to write: where, its key, its items (their places in the list read, and what each
/// holds now), and the feature it needs.
struct ToWrite<'a> {
    home: Home,
    key: &'a str,
    items: Vec<(Option<usize>, toml::Table)>,
    feature: &'a str,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

impl Service {
    /// Writes a vehicle's edited turrets and overlays back where each list came from.
    pub fn engine_vehicle_save(
        &self,
        folder: &str,
        tag: &str,
        variant: Option<String>,
        edits: VehicleEdits,
    ) -> QmResult<VehicleSaved> {
        self.ensure_no_install()?;
        let side = vanilla::vehicle_side(tag)
            .ok_or_else(|| invalid(format!("'{tag}' is not a game vehicle.")))?;
        let dir = self.engine_project_dir(folder)?;
        let (turrets, overlays, _, _) = written_lists(&dir, tag, side.as_str(), variant.as_deref());
        let mut warnings = Vec::new();
        let mut errors = Vec::new();
        let mut diags = Vec::new();
        let mut lists: Vec<ToWrite> = Vec::new();
        if let Some(list) = &edits.turrets {
            let defs: Vec<TurretDef> = list.iter().map(|e| e.def.clone()).collect();
            resolve_turrets(&turrets.home.label(tag), &defs, &mut diags);
            let mut items = Vec::new();
            for e in list {
                items.push((e.was.map(|w| w as usize), as_table(&e.def)?));
            }
            lists.push(ToWrite {
                home: turrets.home.clone(),
                key: "turrets",
                items,
                feature: "vehicle_turrets",
            });
        }
        if let Some(list) = &edits.overlays {
            let defs: Vec<OverlayDef> = list.iter().map(|e| e.def.clone()).collect();
            resolve_overlays(&overlays.home.label(tag), &defs, &mut diags);
            let mut items = Vec::new();
            for e in list {
                items.push((e.was.map(|w| w as usize), as_table(&e.def)?));
            }
            lists.push(ToWrite {
                home: overlays.home.clone(),
                key: "overlays",
                items,
                feature: "vehicle_overlays",
            });
        }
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
        let mut written = Vec::new();
        let mut features = Vec::new();
        for file in ["qm.toml", "faction.toml"] {
            let mine: Vec<&ToWrite> = lists.iter().filter(|l| l.home.file() == file).collect();
            if mine.is_empty() {
                continue;
            }
            let (mut doc, crlf, bom) = match read_doc(&dir, file)? {
                Some(d) => d,
                None if file == "qm.toml" => (DocumentMut::new(), true, false),
                None => return Err(invalid("The mod has no faction.toml.")),
            };
            for l in mine {
                let t = home_table(&mut doc, &l.home, tag).map_err(invalid)?;
                write_list(t, l.key, &l.items);
                written.push(format!("{} to {}", l.key, l.home.words(tag)));
                if !l.items.is_empty() {
                    features.push(l.feature);
                }
                if matches!(l.home, Home::Qm(_)) {
                    features.push("vehicles");
                }
            }
            write_atomic(&dir.join(file), &encode_text(&doc.to_string(), crlf, bom))?;
        }
        let mut message = if written.is_empty() {
            "Nothing to save.".to_string()
        } else {
            format!("Saved the {}.", written.join(" and the "))
        };
        features.sort_unstable();
        features.dedup();
        let mut added = Vec::new();
        for f in features {
            if add_feature(&dir, f)? {
                added.push(format!("\"{f}\""));
            }
        }
        if !added.is_empty() {
            message.push_str(&format!(
                " Added {} to mod.json, so a QuarterMaster too old to draw them skips the mod.",
                added.join(" and ")
            ));
        }
        Ok(VehicleSaved { message, warnings })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const FACTION: &str = r#"[[faction]]
side = "allied"

[[faction.vehicles]]
reskin = "sherman"
turrets = [
  # The cupola.
  { id = "cmdr", parent = "turret", offset = [-27, -14], aims = "target", range = 900 },
  # Its gun.
  { id = "mg", parent = "cmdr", gun = { burst = [4, 8], muzzle = [9, 61] } },
]

[[faction.vehicle_variants]]
of = "sherman"
id = "worn"
turrets = []
"#;

    fn items(defs: &[(Option<usize>, TurretDef)]) -> Vec<(Option<usize>, toml::Table)> {
        defs.iter()
            .map(|(w, d)| (*w, as_table(d).unwrap()))
            .collect()
    }

    fn read(doc: &DocumentMut, path: &[Seg]) -> Vec<TurretDef> {
        list_in(table_at(doc.as_table(), path).unwrap(), "turrets")
            .unwrap()
            .unwrap()
    }

    /// The faction's entry is found inside a [[faction]] block; a changed key is set in place,
    /// an untouched turret keeps its comment and writing, and a new one goes at the end.
    #[test]
    fn a_turret_list_is_edited_in_place() {
        let mut doc = FACTION.parse::<DocumentMut>().unwrap();
        let path = faction_entry(&doc, "sherman", None).unwrap().unwrap();
        let mut defs = read(&doc, &path);
        assert_eq!(defs.len(), 2);
        defs[0].arc = Some([-90.0, 45.5]);
        defs[0].range = None;
        let new = TurretDef {
            id: "bow".into(),
            offset: Some([20.0, 58.0]),
            ..TurretDef::default()
        };
        let t = table_at_mut(doc.as_table_mut(), &path).unwrap();
        write_list(
            t,
            "turrets",
            &items(&[
                (Some(0), defs[0].clone()),
                (Some(1), defs[1].clone()),
                (None, new),
            ]),
        );
        let text = doc.to_string();
        assert!(
            text.contains("  # The cupola.\n  { id = \"cmdr\", parent = \"turret\", offset = [-27, -14], aims = \"target\", arc = [-90, 45.5] },"),
            "{text}"
        );
        assert!(
            text.contains("  # Its gun.\n  { id = \"mg\", parent = \"cmdr\", gun = { burst = [4, 8], muzzle = [9, 61] } },"),
            "{text}"
        );
        assert!(
            text.contains("  { id = \"bow\", offset = [20, 58] },\n]"),
            "{text}"
        );
        let doc2 = text.parse::<DocumentMut>().unwrap();
        let back = read(&doc2, &path);
        assert_eq!(back[0].arc, Some([-90.0, 45.5]));
        assert_eq!(back[2].id, "bow");
        // The variant's empty list takes a first turret on lines of its own.
        let vpath = faction_entry(&doc2, "sherman", Some("worn"))
            .unwrap()
            .unwrap();
        let mut doc3 = doc2.clone();
        write_list(
            table_at_mut(doc3.as_table_mut(), &vpath).unwrap(),
            "turrets",
            &items(&[(None, back[0].clone())]),
        );
        assert!(
            doc3.to_string().contains("turrets = [\n  { id = \"cmdr\""),
            "{}",
            doc3
        );
    }

    /// Reordered and one taken out: the order written is the order given.
    #[test]
    fn turrets_reorder_and_go() {
        let mut doc = FACTION.parse::<DocumentMut>().unwrap();
        let path = faction_entry(&doc, "sherman", None).unwrap().unwrap();
        let defs = read(&doc, &path);
        let t = table_at_mut(doc.as_table_mut(), &path).unwrap();
        write_list(t, "turrets", &items(&[(Some(1), defs[1].clone())]));
        let text = doc.to_string();
        assert!(!text.contains("cmdr\", parent"), "{text}");
        assert!(text.contains("# Its gun."), "{text}");
    }

    /// In qm.toml a table [vehicles.<tag>] is made for a vehicle that has none.
    #[test]
    fn qm_toml_takes_a_new_vehicle_table() {
        let mut doc = "[manifest]\nversion = \"1.0.0\"\n"
            .parse::<DocumentMut>()
            .unwrap();
        let t = home_table(&mut doc, &Home::Qm("puma".into()), "puma").unwrap();
        let def = TurretDef {
            id: "launcher".into(),
            parent: Some("turret".into()),
            ..TurretDef::default()
        };
        write_list(t, "turrets", &items(&[(None, def)]));
        let text = doc.to_string();
        assert!(
            text.contains(
                "[vehicles.puma]\nturrets = [\n  { id = \"launcher\", parent = \"turret\" },\n]"
            ),
            "{text}"
        );
        assert!(!text.contains("[vehicles]\n"), "{text}");
    }

    /// Turrets written as [[...turrets]] tables: a new one goes under the same vehicle, not
    /// at the end of the file, where it would belong to another.
    #[test]
    fn a_new_table_turret_stays_under_its_vehicle() {
        let mut doc = "[vehicles.puma]\n\n[[vehicles.puma.turrets]]\nid = \"a\"\n\n[[vehicles.puma.turrets]]\nid = \"b\" # the second\n\n[vehicles.jeep]\ndeflect = 10\n"
            .parse::<DocumentMut>()
            .unwrap();
        let t = home_table(&mut doc, &Home::Qm("puma".into()), "puma").unwrap();
        let def = |id: &str| TurretDef {
            id: id.into(),
            ..TurretDef::default()
        };
        write_list(
            t,
            "turrets",
            &items(&[(Some(1), def("b")), (None, def("c")), (Some(0), def("a"))]),
        );
        let text = doc.to_string();
        let at = |s: &str| text.find(s).unwrap_or(usize::MAX);
        assert!(at("id = \"b\" # the second") < at("id = \"c\""), "{text}");
        assert!(at("id = \"c\"") < at("[vehicles.jeep]"), "{text}");
        let back: toml::Table = toml::from_str(&text).unwrap();
        let ids: Vec<&str> = back["vehicles"]["puma"]["turrets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, ["b", "c", "a"]);
    }

    /// Two entries for one vehicle: the editor says so rather than guess.
    #[test]
    fn two_entries_for_one_vehicle_are_refused() {
        let doc = format!(
            "{FACTION}\n[[faction]]\nside = \"axis\"\n[[faction.vehicles]]\nreskin = \"sherman\"\n"
        )
        .parse::<DocumentMut>()
        .unwrap();
        assert!(faction_entry(&doc, "sherman", None).is_err());
    }
}
