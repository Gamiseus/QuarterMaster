//! The Mod Engine's Structures view (2.4.0): the profiles of a mod's `structures.toml`, the
//! picture each is drawn on (a building's floor image, a map object's image, a file of a mod),
//! the floors the game lays under a building, and saving a profile back into the file with its
//! comments and the rest of the file kept.
//!
//! The view sends a profile with its zones in order; a zone read from the file carries its
//! place there (`origin`), so its table is edited in place and keeps its comments, wherever
//! the zone has moved to.
use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::engine::{decode_text, encode_text, write_atomic};
use crate::ops::sprite_lineup::{SpriteRef, SpriteSource};
use crate::ops::studio::add_feature;
use crate::service::Service;
use qm_schema::structures::{
    check_structures, is_file_key, is_other_mod_key, FloorCover, States, StructureDef, ZoneDef,
    STRUCTURES_FEATURE, STRUCTURES_FILE,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

/// The keys of a zone, in the order they are written.
const ZONE_KEYS: [&str; 13] = [
    "name",
    "kind",
    "line",
    "box",
    "circle",
    "poly",
    "thickness",
    "sight",
    "move",
    "cover",
    "facing",
    "resist",
    "when",
];

/// One zone as the view edits it: its shape as points (a line's two ends, a box's two
/// corners, a circle's middle, a polygon's corners), in the picture's frame.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureZone {
    pub name: Option<String>,
    /// wall, window, door, closed_door, opening, obstacle, cover; None is cover.
    pub kind: Option<String>,
    /// line, box, circle or poly.
    pub shape: String,
    pub points: Vec<[f64; 2]>,
    /// A circle's radius.
    pub radius: Option<f64>,
    /// A line's width.
    pub thickness: Option<f64>,
    pub sight: Option<bool>,
    #[serde(rename = "move")]
    pub moves: Option<bool>,
    pub cover: Option<f64>,
    pub facing: Option<String>,
    pub resist: Option<f64>,
    /// The states it holds in; empty is standing and fortified.
    pub when: Vec<String>,
    /// Its place among the profile's zones in the file when it was read; None for a new one.
    pub origin: Option<u32>,
}

/// A profile as the view edits it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureProfile {
    pub key: String,
    /// A building's floors' cover while standing, and fortified (at least 75 unless given).
    pub floor_standing: Option<f64>,
    pub floor_fortified: Option<f64>,
    pub zones: Vec<StructureZone>,
}

/// One floor area the game lays for a building, from its middle: a box from (x, y) `width`
/// by `length`, or a circle of `radius` round (x, y).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureFloor {
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub length: f64,
    pub radius: f64,
    pub cover: f64,
}

/// A profile of the mod's file, for the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureEntry {
    pub key: String,
    pub zones: u32,
    /// Why it cannot be read, when it can't.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructuresList {
    /// The mod has a `structures.toml`.
    pub exists: bool,
    pub entries: Vec<StructureEntry>,
    /// The game's buildings (the base names of its `<name>_floor` images).
    pub buildings: Vec<String>,
    /// Why the file could not be read, when it couldn't.
    pub problem: Option<String>,
}

/// A structure opened in the view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureOpened {
    pub key: String,
    /// building, game_image, mod_file or other_mod_file.
    pub what: String,
    /// The picture the zones are drawn on; None when it could not be found.
    pub image: Option<SpriteRef>,
    pub width: u32,
    pub height: u32,
    /// A building's fortified floor image, and the wreck it leaves, each with its own size: the
    /// game draws a wreck centred on the object, and QuarterMaster centres a fortified floor of
    /// another size on the building (the game alone draws it about the plain floor's middle).
    pub fortified_image: Option<SpriteRef>,
    pub fortified_width: u32,
    pub fortified_height: u32,
    pub destroyed_image: Option<SpriteRef>,
    pub destroyed_width: u32,
    pub destroyed_height: u32,
    /// The wreck's own key (`church_destroyed`), which takes its own profile when it has one.
    pub destroyed_key: Option<String>,
    /// The game's floors under a building.
    pub floors: Vec<StructureFloor>,
    /// The profile as saved, or empty.
    pub profile: StructureProfile,
    /// The mod's file has a profile for it.
    pub saved: bool,
    /// Why the saved profile could not be read (Save then replaces it).
    pub problem: Option<String>,
    /// What to know about the picture, in plain words.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureSaveRequest {
    pub key: String,
    /// None takes the profile out of the file.
    pub profile: Option<StructureProfile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct StructureSaved {
    /// The profile's lines as they are now in the file; empty when it was taken out.
    pub written: String,
    pub message: String,
    pub warnings: Vec<String>,
    pub feature_added: Option<String>,
    /// The profile read back, its zones with their new places; None when taken out.
    pub profile: Option<StructureProfile>,
}

impl Service {
    /// The profiles of a workspace mod's `structures.toml`, and the game's buildings.
    pub fn engine_structures(&self, folder: &str) -> QmResult<StructuresList> {
        let dir = self.engine_project_dir(folder)?;
        let mut out = StructuresList {
            exists: false,
            entries: Vec::new(),
            buildings: self.game_buildings(),
            problem: None,
        };
        let Some((text, _, _)) = read_file(&dir)? else {
            return Ok(out);
        };
        out.exists = true;
        match text.parse::<toml::Table>() {
            Ok(table) => {
                for (key, v) in table {
                    let zones = v
                        .get("zones")
                        .and_then(|z| z.as_array())
                        .map_or(0, |a| a.len() as u32);
                    let problem = v
                        .try_into::<StructureDef>()
                        .err()
                        .map(|e| e.to_string().trim().to_string());
                    out.entries.push(StructureEntry {
                        key,
                        zones,
                        problem,
                    });
                }
            }
            Err(e) => out.problem = Some(e.to_string().trim().to_string()),
        }
        Ok(out)
    }

    /// The profile key of an image: a building's base name for its floor image, a game
    /// image's global, a file of this mod by its path, another mod's as `<mod id>:<path>`.
    pub fn engine_structure_key(&self, folder: &str, sprite: &SpriteRef) -> QmResult<String> {
        match sprite.source {
            SpriteSource::Game => {
                let globals = self.game_globals_of(&sprite.path);
                if let Some(b) = globals.iter().find_map(|g| g.strip_suffix("_floor")) {
                    return Ok(b.to_string());
                }
                globals.into_iter().next().ok_or_else(|| {
                    invalid(format!(
                        "The game does not load {} as an image of its own.",
                        sprite.path
                    ))
                })
            }
            SpriteSource::Workspace if sprite.owner == folder => Ok(sprite.path.clone()),
            SpriteSource::Workspace => {
                let dir = self.engine_project_dir(&sprite.owner)?;
                let id = mod_id_of(&dir).unwrap_or_else(|| sprite.owner.clone());
                Ok(format!("{id}:{}", sprite.path))
            }
            SpriteSource::Library => Ok(format!("{}:{}", sprite.owner, sprite.path)),
        }
    }

    /// A structure to edit: its picture, the game's floors under it, its saved profile.
    pub fn engine_structure_open(&self, folder: &str, key: &str) -> QmResult<StructureOpened> {
        let dir = self.engine_project_dir(folder)?;
        let key = key.trim();
        if key.is_empty() || key.contains(['\n', '\r']) {
            return Err(invalid(
                "A structure needs the name of the image it is for.",
            ));
        }
        let mut out = StructureOpened {
            key: key.to_string(),
            what: String::new(),
            image: None,
            width: 0,
            height: 0,
            fortified_image: None,
            fortified_width: 0,
            fortified_height: 0,
            destroyed_image: None,
            destroyed_width: 0,
            destroyed_height: 0,
            destroyed_key: None,
            floors: Vec::new(),
            profile: StructureProfile {
                key: key.to_string(),
                ..Default::default()
            },
            saved: false,
            problem: None,
            note: None,
        };
        if is_file_key(key) && !is_other_mod_key(key) {
            out.what = "mod_file".into();
            let rel = key.replace('\\', "/");
            if !rel.split('/').any(|c| c == "..") && dir.join(&rel).is_file() {
                out.image = Some(SpriteRef {
                    source: SpriteSource::Workspace,
                    owner: folder.to_string(),
                    path: rel.clone(),
                });
                if let Some((w, h)) = qm_manager::vanilla_assets::png_size_of_file(&dir.join(&rel))
                {
                    out.width = w;
                    out.height = h;
                }
                out.note = Some("Shown at the file's own size: the zones are in its pixels, centred on it, as the game draws it at size 10.".into());
            } else {
                out.note = Some(format!("This mod has no file {rel}."));
            }
        } else if let Some((id, path)) = key.split_once(':').filter(|_| is_other_mod_key(key)) {
            out.what = "other_mod_file".into();
            match self.other_mod_image(id, path) {
                Some((r, w, h)) => {
                    out.image = Some(r);
                    out.width = w;
                    out.height = h;
                }
                None => {
                    out.note = Some(format!(
                        "No mod '{id}' with {path} in the workspace or the library."
                    ))
                }
            }
        } else if let Some(floor) = self.game_image_of(&format!("{key}_floor")) {
            out.what = "building".into();
            out.width = floor.width;
            out.height = floor.height;
            out.image = Some(floor.sprite);
            if let Some(i) = self.game_image_of(&format!("fortified_{key}_floor")) {
                out.fortified_width = i.width;
                out.fortified_height = i.height;
                out.fortified_image = Some(i.sprite);
            }
            let wreck = format!("{key}_destroyed");
            if let Some(i) = self.game_image_of(&wreck) {
                out.destroyed_width = i.width;
                out.destroyed_height = i.height;
                out.destroyed_image = Some(i.sprite);
                out.destroyed_key = Some(wreck);
            }
            out.floors = self
                .vanilla_files()
                .map(|v| game_floors(&v.files).remove(key).unwrap_or_default())
                .unwrap_or_default();
        } else if let Some(img) = self.game_image_of(key) {
            out.what = "game_image".into();
            out.width = img.width;
            out.height = img.height;
            out.image = Some(img.sprite);
            for wreck in [format!("{key}_destroyed"), format!("{key}Destroyed")] {
                if let Some(i) = self.game_image_of(&wreck) {
                    out.destroyed_width = i.width;
                    out.destroyed_height = i.height;
                    out.destroyed_image = Some(i.sprite);
                    out.destroyed_key = Some(wreck);
                    break;
                }
            }
        } else {
            out.what = "game_image".into();
            out.note = Some(if self.vanilla_files().is_none() {
                "The game's files are not read yet, so its picture cannot be shown. Set the game in Settings, Paths.".to_string()
            } else {
                format!("The game has no image or building '{key}'. Another mod may add it.")
            });
        }
        if let Some((text, _, _)) = read_file(&dir)? {
            let table: toml::Table = text.parse().map_err(|e: toml::de::Error| {
                invalid(format!(
                    "{STRUCTURES_FILE} has a mistake, so it cannot be edited here: {}",
                    e.message()
                ))
            })?;
            if let Some(v) = table.get(key) {
                out.saved = true;
                match v.clone().try_into::<StructureDef>() {
                    Ok(def) => out.profile = profile_of(key, &def),
                    Err(e) => out.problem = Some(e.to_string().trim().to_string()),
                }
            }
        }
        Ok(out)
    }

    /// Saves one profile into the mod's `structures.toml` (made when it has none), or takes it
    /// out, and lists the feature in `mod.json`.
    pub fn engine_structure_save(
        &self,
        folder: &str,
        req: StructureSaveRequest,
    ) -> QmResult<StructureSaved> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let key = req.key.trim().to_string();
        if key.is_empty() || key.contains(['\n', '\r']) {
            return Err(invalid(
                "A structure needs the name of the image it is for.",
            ));
        }
        let mut warnings = Vec::new();
        let def = match &req.profile {
            Some(p) => {
                let def = def_of(p)?;
                let mut diags = Vec::new();
                let one = BTreeMap::from([(key.clone(), def.clone())]);
                let kept = check_structures(STRUCTURES_FILE, &one, &mut diags);
                if kept.is_empty() {
                    let errs: Vec<String> = diags
                        .iter()
                        .filter(|d| d.severity == qm_schema::DiagnosticSeverity::Error)
                        .map(|d| d.message.clone())
                        .collect();
                    return Err(invalid(format!(
                        "The profile was not saved: {}",
                        errs.join("; ")
                    )));
                }
                warnings = diags.into_iter().map(|d| d.message).collect();
                Some(def)
            }
            None => None,
        };
        let path = dir.join(STRUCTURES_FILE);
        let (text, crlf, bom) = match read_file(&dir)? {
            Some(t) => t,
            None if def.is_none() => {
                return Ok(StructureSaved {
                    written: String::new(),
                    message: format!("[{key}] is not in {STRUCTURES_FILE}."),
                    warnings,
                    feature_added: None,
                    profile: None,
                })
            }
            None => (String::new(), false, false),
        };
        let mut doc = text.parse::<DocumentMut>().map_err(|e| {
            invalid(format!(
                "{STRUCTURES_FILE} has a mistake, so the profile cannot be saved into it: {}",
                e.message()
            ))
        })?;
        let origins: Vec<Option<u32>> = req
            .profile
            .as_ref()
            .map(|p| p.zones.iter().map(|z| z.origin).collect())
            .unwrap_or_default();
        let written = match &def {
            Some(d) => write_profile(&mut doc, &key, d, &origins),
            None => {
                doc.remove(&key);
                String::new()
            }
        };
        write_atomic(&path, &encode_text(&doc.to_string(), crlf, bom))?;
        let feature_added = if def.is_some() {
            add_feature(&dir, STRUCTURES_FEATURE)?.then(|| STRUCTURES_FEATURE.to_string())
        } else {
            None
        };
        let mut message = match &def {
            Some(d) if d.zones.len() == 1 => format!("Saved [{key}] to {STRUCTURES_FILE}: 1 zone."),
            Some(d) => format!(
                "Saved [{key}] to {STRUCTURES_FILE}: {} zones.",
                d.zones.len()
            ),
            None => format!("Took [{key}] out of {STRUCTURES_FILE}."),
        };
        if let Some(f) = &feature_added {
            message.push_str(&format!(
                " Added \"{f}\" to mod.json, so a QuarterMaster too old to read the profiles skips the mod."
            ));
        }
        Ok(StructureSaved {
            written,
            message,
            warnings,
            feature_added,
            profile: def.as_ref().map(|d| profile_of(&key, d)),
        })
    }

    /// The game's buildings: the base names of its `<name>_floor` images, but not the
    /// fortified ones.
    fn game_buildings(&self) -> Vec<String> {
        let mut out: Vec<String> = self
            .game_image_globals()
            .into_iter()
            .filter_map(|g| g.strip_suffix("_floor").map(str::to_string))
            .filter(|b| !b.starts_with("fortified_") && !b.is_empty())
            .collect();
        out.sort_by_key(|b| b.to_ascii_lowercase());
        out.dedup();
        out
    }

    /// Another mod's image by its id: a library mod's, else a workspace mod's.
    fn other_mod_image(&self, id: &str, path: &str) -> Option<(SpriteRef, u32, u32)> {
        let rel = path.replace('\\', "/");
        if rel.split('/').any(|c| c == "..") {
            return None;
        }
        let size = |p: &Path| qm_manager::vanilla_assets::png_size_of_file(p).unwrap_or((0, 0));
        if let Some(m) = self
            .paths()
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == id && !m.is_workspace_linked)
        {
            let file = m.install_path.join(&rel);
            if file.is_file() {
                let (w, h) = size(&file);
                return Some((
                    SpriteRef {
                        source: SpriteSource::Library,
                        owner: id.to_string(),
                        path: rel,
                    },
                    w,
                    h,
                ));
            }
        }
        let ws = self.engine_workspace().ok()?;
        for e in std::fs::read_dir(&ws).ok()?.flatten() {
            let d = e.path();
            if d.is_dir() && mod_id_of(&d).as_deref() == Some(id) && d.join(&rel).is_file() {
                let (w, h) = size(&d.join(&rel));
                return Some((
                    SpriteRef {
                        source: SpriteSource::Workspace,
                        owner: e.file_name().to_string_lossy().into_owned(),
                        path: rel,
                    },
                    w,
                    h,
                ));
            }
        }
        None
    }
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg.into())
}

fn mod_id_of(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("mod.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v.get("id")?.as_str().map(str::to_string)
}

/// The mod's `structures.toml`: text, line endings, byte order mark; None when it has none.
fn read_file(dir: &Path) -> QmResult<Option<(String, bool, bool)>> {
    match std::fs::read(dir.join(STRUCTURES_FILE)) {
        Ok(bytes) => {
            let f = decode_text(STRUCTURES_FILE, &bytes)?;
            Ok(Some((f.text, f.crlf, f.bom)))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(QmError::new(
            ErrorKind::Io,
            format!("{STRUCTURES_FILE} could not be read: {e}"),
        )),
    }
}

/// The view's form of a profile, its zones numbered by their place in the file.
pub fn profile_of(key: &str, def: &StructureDef) -> StructureProfile {
    let (floor_standing, floor_fortified) = match &def.floor_cover {
        Some(FloorCover::Value(v)) => (Some(*v), None),
        Some(FloorCover::PerState {
            standing,
            fortified,
        }) => (*standing, *fortified),
        None => (None, None),
    };
    StructureProfile {
        key: key.to_string(),
        floor_standing,
        floor_fortified,
        zones: def
            .zones
            .iter()
            .enumerate()
            .map(|(i, z)| zone_of(z, Some(i as u32)))
            .collect(),
    }
}

fn zone_of(z: &ZoneDef, origin: Option<u32>) -> StructureZone {
    let (shape, points, radius) = if let Some([a, b]) = z.line {
        ("line", vec![a, b], None)
    } else if let Some([x1, y1, x2, y2]) = z.r#box {
        ("box", vec![[x1, y1], [x2, y2]], None)
    } else if let Some([x, y, r]) = z.circle {
        ("circle", vec![[x, y]], Some(r))
    } else if let Some(p) = &z.poly {
        ("poly", p.clone(), None)
    } else {
        ("box", Vec::new(), None)
    };
    StructureZone {
        name: z.name.clone(),
        kind: z.kind.clone(),
        shape: shape.to_string(),
        points,
        radius,
        thickness: z.thickness,
        sight: z.sight,
        moves: z.r#move,
        cover: z.cover,
        facing: z.facing.clone(),
        resist: z.resist,
        when: z
            .when
            .as_ref()
            .map(|w| w.list().into_iter().map(str::to_string).collect())
            .unwrap_or_default(),
        origin,
    }
}

/// The file's form of a profile from the view's.
pub fn def_of(p: &StructureProfile) -> QmResult<StructureDef> {
    let floor_cover = match (p.floor_standing, p.floor_fortified) {
        (None, None) => None,
        (Some(a), None) => Some(FloorCover::Value(a)),
        (standing, fortified) => Some(FloorCover::PerState {
            standing,
            fortified,
        }),
    };
    let mut zones = Vec::new();
    for (i, z) in p.zones.iter().enumerate() {
        let bad = || {
            invalid(format!(
                "Zone {} has a {} without its points.",
                i + 1,
                z.shape
            ))
        };
        let mut d = ZoneDef {
            name: z.name.clone().filter(|n| !n.trim().is_empty()),
            kind: z.kind.clone().filter(|k| !k.is_empty()),
            thickness: z.thickness,
            sight: z.sight,
            r#move: z.moves,
            cover: z.cover,
            facing: z.facing.clone().filter(|f| !f.is_empty()),
            resist: z.resist,
            when: match z.when.len() {
                0 => None,
                1 => Some(States::One(z.when[0].clone())),
                _ => Some(States::Many(z.when.clone())),
            },
            ..Default::default()
        };
        match z.shape.as_str() {
            "line" => {
                let [a, b] = z.points.get(..2).ok_or_else(bad)? else {
                    return Err(bad());
                };
                d.line = Some([*a, *b]);
            }
            "box" => {
                let [a, b] = z.points.get(..2).ok_or_else(bad)? else {
                    return Err(bad());
                };
                d.r#box = Some([
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[0].max(b[0]),
                    a[1].max(b[1]),
                ]);
            }
            "circle" => {
                let c = z.points.first().ok_or_else(bad)?;
                d.circle = Some([c[0], c[1], z.radius.ok_or_else(bad)?]);
            }
            "poly" => d.poly = Some(z.points.clone()),
            other => return Err(invalid(format!("'{other}' is not a shape."))),
        }
        if d.line.is_none() {
            d.thickness = None;
        }
        zones.push(d);
    }
    Ok(StructureDef { floor_cover, zones })
}

/// A number as written: whole numbers without `.0`, others to two places.
fn num(v: f64) -> Value {
    let r = (v * 100.0).round() / 100.0;
    if r.fract() == 0.0 && r.abs() < 1e15 {
        Value::from(r as i64)
    } else {
        Value::from(r)
    }
}

fn nums(vs: &[f64]) -> Value {
    let mut a = Array::new();
    for v in vs {
        a.push(num(*v));
    }
    Value::Array(a)
}

fn points(ps: &[[f64; 2]]) -> Value {
    let mut a = Array::new();
    for p in ps {
        a.push(nums(p));
    }
    Value::Array(a)
}

/// A zone's keys and values, in the order they are written.
fn zone_values(z: &ZoneDef) -> Vec<(&'static str, Value)> {
    let mut out: Vec<(&'static str, Value)> = Vec::new();
    if let Some(n) = &z.name {
        out.push(("name", Value::from(n.as_str())));
    }
    if let Some(k) = &z.kind {
        out.push(("kind", Value::from(k.as_str())));
    }
    if let Some(l) = &z.line {
        out.push(("line", points(l)));
    }
    if let Some(b) = &z.r#box {
        out.push(("box", nums(b)));
    }
    if let Some(c) = &z.circle {
        out.push(("circle", nums(c)));
    }
    if let Some(p) = &z.poly {
        out.push(("poly", points(p)));
    }
    if let Some(t) = z.thickness {
        out.push(("thickness", num(t)));
    }
    if let Some(s) = z.sight {
        out.push(("sight", Value::from(s)));
    }
    if let Some(m) = z.r#move {
        out.push(("move", Value::from(m)));
    }
    if let Some(c) = z.cover {
        out.push(("cover", num(c)));
    }
    if let Some(f) = &z.facing {
        out.push(("facing", Value::from(f.as_str())));
    }
    if let Some(r) = z.resist {
        out.push(("resist", num(r)));
    }
    match &z.when {
        Some(States::One(s)) => out.push(("when", Value::from(s.as_str()))),
        Some(States::Many(v)) => {
            let mut a = Array::new();
            for s in v {
                a.push(s.as_str());
            }
            out.push(("when", Value::Array(a)));
        }
        None => {}
    }
    out
}

/// Whether two values are the same, numbers by value (10 is 10.0).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y.iter()).all(|(p, q)| same(p, q))
        }
        (Value::String(x), Value::String(y)) => x.value() == y.value(),
        (Value::Boolean(x), Value::Boolean(y)) => x.value() == y.value(),
        _ => match (as_f64(a), as_f64(b)) {
            (Some(x), Some(y)) => x == y,
            _ => false,
        },
    }
}

fn as_f64(v: &Value) -> Option<f64> {
    v.as_float().or_else(|| v.as_integer().map(|i| i as f64))
}

/// Sets `key = value` in a table, keeping a value that is the same and the old one's comments.
fn set_kept(t: &mut Table, key: &str, value: Value) {
    match t.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) if same(old, &value) => {}
        Some(old) => {
            let decor = old.decor().clone();
            let mut v = value;
            *v.decor_mut() = decor;
            *old = v;
        }
        None => {
            t.insert(key, Item::Value(value));
        }
    }
}

/// A table path in the document: keys and array places.
#[derive(Debug, Clone, PartialEq)]
enum Seg {
    Key(String),
    Idx(usize),
}

/// Every table in the document with its place, in the order written.
fn tables_in(doc: &DocumentMut) -> Vec<Vec<Seg>> {
    fn walk(t: &Table, path: &[Seg], out: &mut Vec<(isize, usize, Vec<Seg>)>) {
        for (k, item) in t.iter() {
            let mut p = path.to_vec();
            p.push(Seg::Key(k.to_string()));
            match item {
                Item::Table(sub) => {
                    let n = out.len();
                    out.push((sub.position().unwrap_or(isize::MAX), n, p.clone()));
                    walk(sub, &p, out);
                }
                Item::ArrayOfTables(a) => {
                    for (i, sub) in a.iter().enumerate() {
                        let mut q = p.clone();
                        q.push(Seg::Idx(i));
                        let n = out.len();
                        out.push((sub.position().unwrap_or(isize::MAX), n, q.clone()));
                        walk(sub, &q, out);
                    }
                }
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(doc.as_table(), &[], &mut out);
    out.sort_by_key(|(pos, n, _)| (*pos, *n));
    out.into_iter().map(|(_, _, p)| p).collect()
}

fn table_at<'a>(doc: &'a mut DocumentMut, path: &[Seg]) -> Option<&'a mut Table> {
    let mut t: &mut Table = doc.as_table_mut();
    let mut i = 0;
    while i < path.len() {
        let Seg::Key(k) = &path[i] else { return None };
        match t.get_mut(k)? {
            Item::Table(sub) => {
                t = sub;
                i += 1;
            }
            Item::ArrayOfTables(a) => {
                let Some(Seg::Idx(n)) = path.get(i + 1) else {
                    return None;
                };
                t = a.get_mut(*n)?;
                i += 2;
            }
            _ => return None,
        }
    }
    Some(t)
}

/// Writes profile `key` into the document: its zones read from the file (`origins`) edited in
/// place, new ones added, the rest taken out, all where the profile was. Returns its lines.
fn write_profile(
    doc: &mut DocumentMut,
    key: &str,
    def: &StructureDef,
    origins: &[Option<u32>],
) -> String {
    let before = tables_in(doc);
    let at = before
        .iter()
        .position(|p| p.first() == Some(&Seg::Key(key.to_string())));
    if !doc.get(key).is_some_and(Item::is_table) {
        doc.insert(key, Item::Table(Table::new()));
    }
    let Some(profile) = doc.get_mut(key).and_then(Item::as_table_mut) else {
        return String::new();
    };
    // floor_cover.
    match &def.floor_cover {
        None => {
            profile.remove("floor_cover");
        }
        // `{ standing = 40 }` says the same as 40, and stays as the author wrote it.
        Some(FloorCover::Value(v)) => match profile
            .get_mut("floor_cover")
            .and_then(Item::as_inline_table_mut)
            .filter(|t| t.len() == 1 && t.contains_key("standing"))
        {
            Some(t) => {
                if t.get("standing").is_none_or(|old| !same(old, &num(*v))) {
                    t.insert("standing", num(*v));
                }
            }
            None => set_kept(profile, "floor_cover", num(*v)),
        },
        Some(FloorCover::PerState {
            standing,
            fortified,
        }) => {
            let mut t = toml_edit::InlineTable::new();
            if let Some(s) = standing {
                t.insert("standing", num(*s));
            }
            if let Some(f) = fortified {
                t.insert("fortified", num(*f));
            }
            set_kept(profile, "floor_cover", Value::InlineTable(t));
        }
    }
    // Zones: the old tables by their place, edited in the new order.
    let mut old: Vec<Option<Table>> = match profile.remove("zones") {
        Some(Item::ArrayOfTables(a)) => a.into_iter().map(Some).collect(),
        _ => Vec::new(),
    };
    let mut aot = ArrayOfTables::new();
    for (i, z) in def.zones.iter().enumerate() {
        let from = origins
            .get(i)
            .copied()
            .flatten()
            .and_then(|o| old.get_mut(o as usize))
            .and_then(Option::take);
        let mut t = from.unwrap_or_default();
        let values = zone_values(z);
        for k in ZONE_KEYS {
            if !values.iter().any(|(n, _)| *n == k) {
                t.remove(k);
            }
        }
        for (k, v) in values {
            set_kept(&mut t, k, v);
        }
        aot.push(t);
    }
    // A profile of zones only is written as its [[key.zones]] alone. The comments above its
    // [key] line (and, for the first profile, the file's opening lines) move to its first zone.
    let implicit = profile.get("floor_cover").is_none() && !aot.is_empty();
    if implicit && !profile.is_implicit() {
        let head = profile
            .decor()
            .prefix()
            .and_then(|p| p.as_str())
            .unwrap_or("")
            .to_string();
        if !head.trim().is_empty() {
            if let Some(first) = aot.get_mut(0) {
                let own = first
                    .decor()
                    .prefix()
                    .and_then(|p| p.as_str())
                    .unwrap_or("")
                    .to_string();
                first.decor_mut().set_prefix(format!("{head}{own}"));
            }
        }
    }
    if !aot.is_empty() {
        profile.insert("zones", Item::ArrayOfTables(aot));
    }
    profile.set_implicit(implicit);
    // Places: the profile's tables where its first one was, in order; the rest as they were.
    let mine = |p: &Vec<Seg>| p.first() == Some(&Seg::Key(key.to_string()));
    let mut order: Vec<Vec<Seg>> = before.iter().filter(|p| !mine(p)).cloned().collect();
    // In the new order: the profile's table, then its zones as listed.
    let mut new_mine: Vec<Vec<Seg>> = vec![vec![Seg::Key(key.to_string())]];
    for i in 0..def.zones.len() {
        new_mine.push(vec![
            Seg::Key(key.to_string()),
            Seg::Key("zones".to_string()),
            Seg::Idx(i),
        ]);
    }
    let insert_at = match at {
        Some(i) => before[..i].iter().filter(|p| !mine(p)).count(),
        None => order.len(),
    };
    for (n, p) in new_mine.into_iter().enumerate() {
        order.insert(insert_at + n, p);
    }
    for (pos, p) in order.iter().enumerate() {
        if let Some(t) = table_at(doc, p) {
            t.set_position(Some(pos as isize));
        }
    }
    // The profile's lines, as a file of its own.
    let mut alone = DocumentMut::new();
    if let Some(item) = doc.get(key) {
        alone.insert(key, item.clone());
    }
    let text = alone.to_string();
    // Only the comments right above the profile, not the file's opening ones.
    let lines: Vec<&str> = text.lines().collect();
    let first = lines
        .iter()
        .position(|l| {
            let t = l.trim();
            !t.is_empty() && !t.starts_with('#')
        })
        .unwrap_or(0);
    let from = lines[..first]
        .iter()
        .rposition(|l| l.trim().is_empty())
        .map_or(0, |i| i + 1);
    lines[from..].join("\n").trim().to_string()
}

/// The floors the game lays for each building, read from its map code: after
/// `player.buildings[#player.buildings].name = "<name>"`, each `player.groundType` entry whose
/// x and y are the building's plus a number. The first building of a name wins.
pub fn game_floors(files: &HashMap<String, String>) -> BTreeMap<String, Vec<StructureFloor>> {
    let mut paths: Vec<&String> = files.keys().filter(|p| p.ends_with(".lua")).collect();
    paths.sort();
    let mut out: BTreeMap<String, Vec<StructureFloor>> = BTreeMap::new();
    for path in paths {
        let text = &files[path];
        if !text.contains("player.buildings[#player.buildings].name") {
            continue;
        }
        let mut building: Option<String> = None;
        let mut floors: Vec<StructureFloor> = Vec::new();
        let mut cur: Option<(StructureFloor, bool, bool)> = None;
        let finish = |building: &Option<String>,
                      floors: &mut Vec<StructureFloor>,
                      out: &mut BTreeMap<String, Vec<StructureFloor>>| {
            if let Some(b) = building {
                if !floors.is_empty() && !out.contains_key(b) {
                    out.insert(b.clone(), std::mem::take(floors));
                }
            }
            floors.clear();
        };
        for line in text.lines() {
            let t = line.trim();
            let new_floor = t.starts_with("player.groundType[#player.groundType+1]")
                || t.starts_with("player.groundType[#player.groundType + 1]");
            let ends = t.starts_with("function ")
                || t.starts_with("player.buildings[#player.buildings+1]")
                || t.starts_with("player.buildings[#player.buildings + 1]");
            if new_floor || ends {
                if let Some((f, hx, hy)) = cur.take() {
                    if hx && hy {
                        floors.push(f);
                    }
                }
            }
            if ends {
                finish(&building, &mut floors, &mut out);
                building = None;
            }
            if let Some(rest) = t.strip_prefix("player.buildings[#player.buildings].name") {
                let name = rest
                    .trim_start()
                    .trim_start_matches('=')
                    .trim()
                    .trim_matches('"');
                if !name.is_empty() && !name.contains(['.', ' ']) {
                    finish(&building, &mut floors, &mut out);
                    building = Some(name.to_string());
                }
                continue;
            }
            if building.is_none() {
                continue;
            }
            if new_floor {
                cur = Some((
                    StructureFloor {
                        name: String::new(),
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        length: 0.0,
                        radius: 0.0,
                        cover: 0.0,
                    },
                    false,
                    false,
                ));
                continue;
            }
            let Some((f, hx, hy)) = cur.as_mut() else {
                continue;
            };
            let Some(rest) = t.strip_prefix("player.groundType[#player.groundType].") else {
                continue;
            };
            let Some((field, value)) = rest.split_once('=') else {
                continue;
            };
            let field = field.trim();
            let value = value.trim();
            let plain = value.parse::<f64>().ok();
            match field {
                "name" => f.name = value.trim_matches('"').to_string(),
                "x" | "y" => {
                    let prefix = format!("player.buildings[#player.buildings].{field}");
                    if let Some(off) = value.strip_prefix(&prefix).map(|r| r.replace(' ', "")) {
                        let d = if off.is_empty() {
                            Some(0.0)
                        } else {
                            off.parse::<f64>().ok()
                        };
                        if let Some(d) = d {
                            if field == "x" {
                                f.x = d;
                                *hx = true;
                            } else {
                                f.y = d;
                                *hy = true;
                            }
                        }
                    }
                }
                "width" => f.width = plain.unwrap_or(0.0),
                "length" => f.length = plain.unwrap_or(0.0),
                "radius" => f.radius = plain.unwrap_or(0.0),
                "cover" => f.cover = plain.unwrap_or(0.0),
                _ => {}
            }
        }
        if let Some((f, hx, hy)) = cur.take() {
            if hx && hy {
                floors.push(f);
            }
        }
        finish(&building, &mut floors, &mut out);
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    const FILE: &str = "# Profiles of the game's buildings.\n\n# The church.\n[church]\nfloor_cover = 50 # all round\n\n# North wall.\n[[church.zones]]\nkind = \"wall\"\nline = [[-283, -110], [417, -110]]\nthickness = 10\n\n# Under a window.\n[[church.zones]]\nline = [[-100, -90], [-60, -90]]\nthickness = 30\ncover = 60 # good\n\n[sandBags]\n[[sandBags.zones]]\ncover = 45\nbox = [-10, 10, 10, 30]\n";

    fn round(doc: &str, key: &str, f: impl FnOnce(&mut StructureProfile)) -> (String, String) {
        let table: toml::Table = doc.parse().unwrap();
        let def: StructureDef = table[key].clone().try_into().unwrap();
        let mut p = profile_of(key, &def);
        f(&mut p);
        let mut d = doc.parse::<DocumentMut>().unwrap();
        let origins: Vec<Option<u32>> = p.zones.iter().map(|z| z.origin).collect();
        let written = write_profile(&mut d, key, &def_of(&p).unwrap(), &origins);
        (d.to_string(), written)
    }

    #[test]
    fn an_unchanged_profile_writes_the_same_file() {
        let (out, _) = round(FILE, "church", |_| {});
        assert_eq!(out, FILE);
    }

    /// One value is the standing cover: fortified is a value of its own, and what the author
    /// wrote as a table stays one.
    #[test]
    fn floor_cover_reads_and_writes_as_the_game_takes_it() {
        let (out, _) = round(FILE, "church", |p| {
            assert_eq!((p.floor_standing, p.floor_fortified), (Some(50.0), None));
            p.floor_fortified = Some(50.0);
        });
        assert!(
            out.contains("floor_cover = { standing = 50, fortified = 50 } # all round"),
            "{out}"
        );
        let table = FILE.replace("floor_cover = 50", "floor_cover = { standing = 50 }");
        assert_eq!(round(&table, "church", |_| {}).0, table);
        let (out, _) = round(&table, "church", |p| p.floor_standing = Some(60.0));
        assert!(
            out.contains("floor_cover = { standing = 60 } # all round"),
            "{out}"
        );
    }

    #[test]
    fn zones_keep_their_comments_when_moved_and_edited() {
        let (out, written) = round(FILE, "church", |p| {
            p.zones.swap(0, 1);
            p.zones[0].cover = Some(70.0);
            p.zones.push(StructureZone {
                kind: Some("door".into()),
                shape: "line".into(),
                points: vec![[100.0, 166.0], [140.0, 166.0]],
                ..Default::default()
            });
        });
        let window = out.find("# Under a window.").unwrap();
        let wall = out.find("# North wall.").unwrap();
        let door = out.find("kind = \"door\"").unwrap();
        let bags = out.find("[sandBags]").unwrap();
        assert!(window < wall && wall < door && door < bags, "{out}");
        assert!(out.contains("cover = 70 # good"), "{out}");
        assert!(out.contains("floor_cover = 50 # all round"), "{out}");
        assert!(written.starts_with("# The church.\n[church]"), "{written}");
        assert!(!written.contains("sandBags"));
        assert!(toml::from_str::<toml::Table>(&out).is_ok());
    }

    #[test]
    fn removing_zones_and_floor_cover_leaves_zones_alone_or_an_empty_profile() {
        let (out, _) = round(FILE, "church", |p| {
            p.zones.remove(0);
            p.floor_standing = None;
            p.floor_fortified = None;
        });
        assert!(
            !out.contains("North wall") && !out.contains("floor_cover"),
            "{out}"
        );
        assert!(
            out.contains("[[church.zones]]") && !out.contains("[church]\n"),
            "{out}"
        );
        // The comments above [church], the file's opening line among them, are kept.
        assert!(
            out.starts_with("# Profiles of the game's buildings.\n\n# The church.\n"),
            "{out}"
        );
        assert!(toml::from_str::<toml::Table>(&out).is_ok());
        let (out, _) = round(FILE, "sandBags", |p| p.zones.clear());
        assert!(
            out.contains("[sandBags]") && !out.contains("sandBags.zones"),
            "{out}"
        );
    }

    #[test]
    fn a_new_profile_goes_at_the_end_with_a_quoted_key() {
        let mut d = FILE.parse::<DocumentMut>().unwrap();
        let p = StructureProfile {
            key: "art/hut.png".into(),
            floor_standing: Some(40.0),
            floor_fortified: Some(70.0),
            zones: vec![StructureZone {
                shape: "circle".into(),
                points: vec![[0.0, 0.0]],
                radius: Some(30.5),
                cover: Some(20.0),
                when: vec!["destroyed".into()],
                ..Default::default()
            }],
        };
        write_profile(&mut d, "art/hut.png", &def_of(&p).unwrap(), &[None]);
        let out = d.to_string();
        let t: toml::Table = out.parse().unwrap();
        let def: StructureDef = t["art/hut.png"].clone().try_into().unwrap();
        assert_eq!(profile_of("art/hut.png", &def).zones[0].radius, Some(30.5));
        assert!(out.find("[\"art/hut.png\"]").unwrap() > out.find("[sandBags]").unwrap());
        assert!(
            out.contains("floor_cover = { standing = 40, fortified = 70 }"),
            "{out}"
        );
        assert!(out.contains("when = \"destroyed\""), "{out}");
    }

    #[test]
    fn floors_are_read_from_the_map_code() {
        let code = "function createChurch()\n  player.buildings[#player.buildings+1] = {}\n  player.buildings[#player.buildings].name = \"church\"\n  player.groundType[#player.groundType+1] = {}\n  player.groundType[#player.groundType].name = \"wood\"\n  player.groundType[#player.groundType].x = player.buildings[#player.buildings].x -283\n  player.groundType[#player.groundType].y = player.buildings[#player.buildings].y - 110\n  player.groundType[#player.groundType].radius = 0\n  player.groundType[#player.groundType].width = 700\n  player.groundType[#player.groundType].length = 276\n  player.groundType[#player.groundType].cover = 50\n  player.groundType[#player.groundType+1] = {}\n  player.groundType[#player.groundType].x = player.buildings[#player.buildings].x - 300\n  player.groundType[#player.groundType].y = player.buildings[#player.buildings].y\n  player.groundType[#player.groundType].radius = 150\n  player.groundType[#player.groundType].cover = 50\nend\nfunction other()\n  player.groundType[#player.groundType+1] = {}\n  player.groundType[#player.groundType].x = 5\nend\n";
        let files = HashMap::from([("includes/mapBuild.lua".to_string(), code.to_string())]);
        let f = game_floors(&files);
        let church = &f["church"];
        assert_eq!(church.len(), 2);
        assert_eq!(
            (church[0].x, church[0].y, church[0].width, church[0].length),
            (-283.0, -110.0, 700.0, 276.0)
        );
        assert_eq!(
            (church[1].x, church[1].y, church[1].radius),
            (-300.0, 0.0, 150.0)
        );
        assert_eq!(f.len(), 1);
    }
}
