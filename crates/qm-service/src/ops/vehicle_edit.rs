//! The Vehicles view's editor: a vehicle's turrets and overlays as the mod wrote them, read
//! from the entry each list comes from (the most specific that sets it: the variant shown,
//! the faction's vehicle, then `qm.toml`'s `[vehicles.<tag>]`, its side's, `all`) and written
//! back there. Each turret or overlay read from the file is edited in place, so its comments
//! and the rest of the file stay as they were.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{decode_text, encode_text, patch_tables, root_patch_file, write_atomic};
use crate::ops::studio::{add_feature, check_hash, with_manifest};
use crate::ops::toml_merge::{edit_value, merge_array, merge_headed, put_item, whole, Style};
use crate::service::Service;
use qm_schema::faction::{resolve_overlays, resolve_turrets, vanilla, OverlayDef, TurretDef};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::path::Path;
use toml_edit::{Array, DocumentMut, Item, Table, Value};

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
    /// The hash of the vehicle's files now, for the next save.
    pub hash: String,
}

/// Where a list is written.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Home {
    /// The mod's `[vehicles.<key>]`, and the patch file it is in.
    Qm(String, String),
    /// The faction's vehicle for the tag.
    Faction,
    /// The faction's variant of the tag.
    Variant(String),
}

impl Home {
    /// The file it is in.
    fn file(&self) -> &str {
        match self {
            Home::Qm(_, file) => file,
            _ => "faction.toml",
        }
    }

    /// The entry, as the loader's checks name it.
    pub(crate) fn label(&self, tag: &str) -> String {
        match self {
            Home::Qm(k, file) => format!("{file} [vehicles.{k}]"),
            Home::Faction => format!("faction.toml vehicle {tag}"),
            Home::Variant(v) => format!("faction.toml variant {v}"),
        }
    }

    /// Where a save writes, in plain words.
    pub(crate) fn words(&self, tag: &str) -> String {
        match self {
            Home::Qm(k, file) if k == "all" => {
                format!("{file} [vehicles.all], which every vehicle without its own takes")
            }
            Home::Qm(k, file) if k == "allied" || k == "axis" => {
                format!("{file} [vehicles.{k}], which every {k} vehicle without its own takes")
            }
            Home::Qm(k, file) => format!("{file} [vehicles.{k}]"),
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

/// One hash of the files a vehicle's lists can be in, so that a save sees any change.
pub(crate) fn files_hash(dir: &Path) -> String {
    let mut files = qm_core::patch::loader::dir_patch_files(dir);
    files.push(dir.join("faction.toml"));
    let all: Vec<String> = files
        .iter()
        .map(|f| std::fs::read(f).map_or(String::new(), |b| qm_schema::sha256_hex(&b)))
        .collect();
    qm_schema::sha256_hex(all.join(" ").as_bytes())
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
    let root = root_patch_file(dir);
    // The patch files with vehicles, the one that holds first.
    let mut qm = Vec::new();
    for (file, _) in patch_tables(dir, "vehicles")
        .unwrap_or_default()
        .into_iter()
        .rev()
    {
        match read_doc(dir, &file) {
            Ok(Some((doc, ..))) => qm.push((file, doc)),
            Ok(None) => {}
            Err(e) => notes.push(e.message),
        }
    }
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
        let had = places.len();
        for (file, doc) in &qm {
            let vehicles = doc.get("vehicles").and_then(Item::as_table);
            if let Some(t) = vehicles.and_then(|v| v.get(key)?.as_table()) {
                places.push((Home::Qm(key.to_string(), file.clone()), Some(t)));
            }
        }
        if places.len() == had {
            places.push((Home::Qm(key.to_string(), root.to_string()), None));
        }
    }
    // A list nothing sets is saved to the variant shown, else the faction's vehicle, else
    // qm.toml [vehicles.<tag>].
    let fallback = places
        .iter()
        .find(|(h, t)| t.is_some() || matches!(h, Home::Qm(k, _) if k == tag))
        .map(|(h, _)| h.clone())
        .unwrap_or_else(|| Home::Qm(tag.to_string(), root.to_string()));
    fn pick<T: DeserializeOwned>(
        places: &[(Home, Option<&Table>)],
        key: &str,
        words: &dyn Fn(&Home) -> String,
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
                Err(e) => notes.push(format!("{}: {e}", words(home))),
            }
        }
        Written {
            home: fallback.clone(),
            list: None,
        }
    }
    let words = |h: &Home| h.words(tag);
    let turrets = pick(&places, "turrets", &words, &fallback, &mut notes);
    let overlays = pick(&places, "overlays", &words, &fallback, &mut notes);
    let fixed_gun = places
        .iter()
        .filter_map(|(_, t)| t.as_ref()?.get("fixed_gun")?.as_bool())
        .next()
        .unwrap_or(false);
    (turrets, overlays, fixed_gun, notes)
}

// ---- Writing ----

/// Numbers to three places.
const STYLE: Style = Style {
    num: |v| whole((v * 1000.0).round() / 1000.0),
    order: ORDER,
};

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
    let value = |t: &toml::Table| toml::Value::Table(t.clone());
    match t.get_mut(key) {
        Some(Item::ArrayOfTables(a)) if !items.is_empty() => merge_headed(a, items, &STYLE),
        Some(Item::Value(Value::Array(a))) if !a.is_empty() && !items.is_empty() => {
            let items: Vec<_> = items.iter().map(|(was, t)| (*was, value(t))).collect();
            merge_array(a, &items, &STYLE);
        }
        _ => {
            let mut out = Array::new();
            for (_, new) in items {
                let mut v = edit_value(&value(new), &STYLE);
                v.decor_mut().set_prefix("\n  ");
                out.push_formatted(v);
            }
            if !items.is_empty() {
                out.set_trailing("\n");
                out.set_trailing_comma(true);
            }
            put_item(t, key, Item::Value(Value::Array(out)));
        }
    }
}

/// The table a list is written to, made in qm.toml when it is not there yet.
fn home_table<'a>(
    doc: &'a mut DocumentMut,
    home: &Home,
    tag: &str,
    file: &str,
) -> Result<&'a mut Table, String> {
    match home {
        Home::Qm(key, _) => {
            let root = doc.as_table_mut();
            if !root.contains_key("vehicles") {
                let mut v = Table::new();
                v.set_implicit(true);
                root.insert("vehicles", Item::Table(v));
            }
            let vehicles = root
                .get_mut("vehicles")
                .and_then(Item::as_table_mut)
                .ok_or_else(|| format!("{file}'s vehicles is not a table [vehicles.<tag>]."))?;
            if !vehicles.contains_key(key) {
                vehicles.insert(key, Item::Table(Table::new()));
            }
            vehicles
                .get_mut(key)
                .and_then(Item::as_table_mut)
                .ok_or_else(|| format!("{file}'s vehicles.{key} is not a table."))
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
    /// Writes a vehicle's edited turrets and overlays back where each list came from. `Conflict`
    /// when one of its files changed since `expected_hash`.
    pub fn engine_vehicle_save(
        &self,
        folder: &str,
        tag: &str,
        variant: Option<String>,
        edits: VehicleEdits,
        expected_hash: Option<&str>,
    ) -> QmResult<VehicleSaved> {
        self.ensure_no_install()?;
        let side = vanilla::vehicle_side(tag)
            .ok_or_else(|| invalid(format!("'{tag}' is not a game vehicle.")))?;
        let dir = self.engine_project_dir(folder)?;
        let root = root_patch_file(&dir);
        check_hash(
            &files_hash(&dir),
            expected_hash,
            &format!("{root} or faction.toml"),
        )?;
        patch_tables(&dir, "vehicles").map_err(invalid)?;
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
        let files: std::collections::BTreeSet<&str> = lists.iter().map(|l| l.home.file()).collect();
        for file in files {
            let mine: Vec<&ToWrite> = lists.iter().filter(|l| l.home.file() == file).collect();
            let (mut doc, crlf, bom) = match read_doc(&dir, file)? {
                Some(d) => d,
                None if file == root => {
                    let new = with_manifest(&dir, "").parse::<DocumentMut>();
                    (new.map_err(|e| invalid(e.to_string()))?, true, false)
                }
                None => return Err(invalid("The mod has no faction.toml.")),
            };
            for l in mine {
                let t = home_table(&mut doc, &l.home, tag, file).map_err(invalid)?;
                write_list(t, l.key, &l.items);
                written.push(format!("{} to {}", l.key, l.home.words(tag)));
                if !l.items.is_empty() {
                    features.push(l.feature);
                }
                if matches!(l.home, Home::Qm(..)) {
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
        Ok(VehicleSaved {
            message,
            warnings,
            hash: files_hash(&dir),
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_turrets_own_tables_stay_with_it() {
        let file = "[vehicles.tiger]\n\n# Bow.\n[[vehicles.tiger.turrets]]\nid = \"bow\"\n\n# Its gun.\n[vehicles.tiger.turrets.gun]\nburst = [3, 6] # short\n\n# Cupola.\n[[vehicles.tiger.turrets]]\nid = \"cupola\"\n\n[vehicles.panther]\nfixed_gun = true\n";
        let mut doc = file.parse::<DocumentMut>().unwrap();
        let new = |t: &str| toml::from_str::<toml::Table>(t).unwrap();
        let items = [
            (Some(1), new("id = \"cupola\"")),
            (Some(0), new("id = \"bow\"\ngun = { burst = [3, 8] }")),
        ];
        let t = doc["vehicles"]["tiger"].as_table_mut().unwrap();
        write_list(t, "turrets", &items);
        assert_eq!(
            doc.to_string(),
            "[vehicles.tiger]\n\n# Cupola.\n[[vehicles.tiger.turrets]]\nid = \"cupola\"\n\n# Bow.\n[[vehicles.tiger.turrets]]\nid = \"bow\"\n\n# Its gun.\n[vehicles.tiger.turrets.gun]\nburst = [3, 8] # short\n\n[vehicles.panther]\nfixed_gun = true\n"
        );
    }
}
