//! `structures.toml`: the parts of a structure (a building, a bunker, a map object, any image
//! the game draws on the map), keyed by the image it is drawn with. Each zone is a shape in the
//! picture's own frame (the game's pixels at size 10, centred on the image) that blocks sight,
//! movement or both, or is ground a soldier stands on for cover or penetration resistance
//! (so a zone that blocks movement never gives cover: the cover is drawn beside it, where the
//! soldier stands, as the game lays its own cover beside a dragon's tooth). QuarterMaster matches the profiles to
//! what is on the map (`structures_runtime.lua`); a mod's own file at the mod's root, any kind
//! of mod, not part of a faction.

use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The file a mod's structure profiles live in, at the mod's root.
pub const STRUCTURES_FILE: &str = "structures.toml";

/// The feature a mod lists for `structures.toml` and `QM.Structures` (2.4.0).
pub const STRUCTURES_FEATURE: &str = "structures";

/// Zone presets: (kind, sight passes, movement passes).
pub const ZONE_KINDS: &[(&str, bool, bool)] = &[
    ("wall", false, false),
    ("window", true, false),
    ("door", true, true),
    ("closed_door", false, true),
    ("opening", true, true),
    ("obstacle", true, false),
    ("cover", true, true),
];

/// Which shooters a zone's cover holds against.
pub const ZONE_FACINGS: &[&str] = &["all", "out", "in", "left", "right"];

/// The states a zone holds in.
pub const STRUCTURE_STATES: &[&str] = &["standing", "fortified", "destroyed"];

/// The most zones one profile takes.
pub const MOST_ZONES: usize = 200;

/// A line's thickness unless set, in the game's pixels.
pub const DEFAULT_THICKNESS: f64 = 8.0;

/// One state, or several.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum States {
    One(String),
    Many(Vec<String>),
}

impl States {
    pub fn list(&self) -> Vec<&str> {
        match self {
            States::One(s) => vec![s.as_str()],
            States::Many(v) => v.iter().map(String::as_str).collect(),
        }
    }
}

/// A building's floor cover: one value, or one per state.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum FloorCover {
    Value(f64),
    PerState {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        standing: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fortified: Option<f64>,
    },
}

/// One zone of a profile.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ZoneDef {
    /// A name to tell it by (the Mod Engine lists it; Lua gets it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// A preset: wall, window, door, closed_door, opening, obstacle or cover (the default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// A segment from one point to another, `thickness` wide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<[[f64; 2]; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    /// A box: [x1, y1, x2, y2].
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub r#box: Option<[f64; 4]>,
    /// A circle: [x, y, radius].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub circle: Option<[f64; 3]>,
    /// A polygon: three or more points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poly: Option<Vec<[f64; 2]>>,
    /// true: sight passes; false: it is blocked. Wins over the kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sight: Option<bool>,
    /// true: soldiers can pass; false: they can't. Wins over the kind.
    #[serde(default, rename = "move", skip_serializing_if = "Option::is_none")]
    pub r#move: Option<bool>,
    /// Cover for a soldier standing in it, 0 to 100; only where soldiers can stand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<f64>,
    /// Which shooters the cover holds against: all, out, in, left or right.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub facing: Option<String>,
    /// Taken off the shooter's penetration for a soldier standing in it, 0 to 100.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resist: Option<f64>,
    /// The states it holds in; standing and fortified unless set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<States>,
}

impl ZoneDef {
    /// (sight passes, movement passes), the kind's unless set.
    pub fn passes(&self) -> (bool, bool) {
        let kind = self.kind.as_deref().unwrap_or("cover");
        let (s, m) = ZONE_KINDS
            .iter()
            .find(|(k, _, _)| *k == kind)
            .map(|(_, s, m)| (*s, *m))
            .unwrap_or((true, true));
        (self.sight.unwrap_or(s), self.r#move.unwrap_or(m))
    }

    /// The shapes it has: line, box, circle, poly.
    fn shapes(&self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if self.line.is_some() {
            out.push("line");
        }
        if self.r#box.is_some() {
            out.push("box");
        }
        if self.circle.is_some() {
            out.push("circle");
        }
        if self.poly.is_some() {
            out.push("poly");
        }
        out
    }
}

/// One profile: `[<key>]` in `structures.toml`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StructureDef {
    /// A building's floors' cover: one value, or `{ standing, fortified }`; fortified, at least
    /// 75 unless given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor_cover: Option<FloorCover>,
    /// Its zones; the first that holds a soldier decides the soldier's cover.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<ZoneDef>,
}

/// Whether a key names a file of the mod (an image file's extension) rather than an image of
/// the game.
pub fn is_file_key(key: &str) -> bool {
    let l = key.to_ascii_lowercase();
    crate::faction::vanilla::IMAGE_EXTS
        .iter()
        .any(|e| l.ends_with(&format!(".{e}")))
}

/// Whether a key names another mod's file (`<mod id>:<file>`).
pub fn is_other_mod_key(key: &str) -> bool {
    key.split_once(':')
        .is_some_and(|(m, f)| !m.is_empty() && is_file_key(f))
}

/// Whether the game draws something with this key: an image, or a building's `<key>_floor`.
pub fn is_game_key(key: &str) -> bool {
    use crate::faction::vanilla::is_image;
    is_image(key) || is_image(&format!("{key}_floor"))
}

fn finite(v: f64) -> bool {
    v.is_finite()
}

fn in_range(v: f64) -> bool {
    v.is_finite() && (0.0..=100.0).contains(&v)
}

/// The profiles of one `structures.toml` (or `define`), checked: those without an error, as
/// written. A key that is neither the game's image nor a file is a warning (another mod may
/// add the image), with the game's nearest names.
pub fn check_structures(
    label: &str,
    defs: &BTreeMap<String, StructureDef>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, StructureDef> {
    let mut out = BTreeMap::new();
    for (key, def) in defs {
        let at = format!("{label}.{key}");
        let before = diags.len();
        if key.trim().is_empty() {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: a profile needs the name of the image it is for"
            )));
            continue;
        }
        if !is_file_key(key) && !is_other_mod_key(key) && !is_game_key(key) {
            // Buildings by their base name first (the game loads <name>_floor), then images.
            let mut near: Vec<String> =
                crate::faction::vanilla::near_images(&format!("{key}_floor"))
                    .into_iter()
                    .filter_map(|n| n.strip_suffix("_floor").map(str::to_string))
                    .collect();
            for n in crate::faction::vanilla::near_images(key) {
                if near.len() < 5 && !near.iter().any(|x| x == n) {
                    near.push(n.to_string());
                }
            }
            let hint = if near.is_empty() {
                String::new()
            } else {
                format!(" (nearest: {})", near.join(", "))
            };
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: the game has no image or building '{key}'{hint}; the profile only matches if a mod adds it"
            )));
        }
        if let Some(fc) = &def.floor_cover {
            let vals: Vec<f64> = match fc {
                FloorCover::Value(v) => vec![*v],
                FloorCover::PerState {
                    standing,
                    fortified,
                } => standing.iter().chain(fortified.iter()).copied().collect(),
            };
            if vals.iter().any(|v| !in_range(*v)) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.floor_cover: a value from 0 to 100"
                )));
            }
            if !is_game_key(key) || crate::faction::vanilla::is_image(key) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.floor_cover: only a building has floors (the game draws <name>_floor); left unused here"
                )));
            }
        }
        if def.zones.is_empty() && def.floor_cover.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: no zones and no floor_cover; the profile does nothing"
            )));
        }
        if def.zones.len() > MOST_ZONES {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: {} zones; at most {MOST_ZONES}",
                def.zones.len()
            )));
        }
        for (i, z) in def.zones.iter().enumerate() {
            check_zone(&format!("{at}.zones[{i}]"), z, diags);
        }
        let has_error = diags[before..]
            .iter()
            .any(|d| d.severity == crate::manifest::DiagnosticSeverity::Error);
        if !has_error {
            out.insert(key.clone(), def.clone());
        }
    }
    out
}

/// A `structures.toml` text read and checked: the profiles without an error, and every finding.
/// Each profile is read on its own, so one mistake leaves out only its profile.
pub fn read_structures(text: &str) -> (BTreeMap<String, StructureDef>, Vec<ManifestDiagnostic>) {
    let mut diags = Vec::new();
    let table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(e) => {
            diags.push(ManifestDiagnostic::error(format!(
                "{STRUCTURES_FILE}: can't be read ({}); its profiles are left out",
                e.to_string().trim()
            )));
            return (BTreeMap::new(), diags);
        }
    };
    let mut defs = BTreeMap::new();
    for (key, v) in table {
        match v.try_into::<StructureDef>() {
            Ok(d) => {
                defs.insert(key, d);
            }
            Err(e) => diags.push(ManifestDiagnostic::error(format!(
                "{STRUCTURES_FILE}.{key}: can't be read ({}); the profile is left out",
                e.to_string().trim()
            ))),
        }
    }
    let kept = check_structures(STRUCTURES_FILE, &defs, &mut diags);
    (kept, diags)
}

/// The findings of a mod folder's `structures.toml`, with keys naming a file of the mod that
/// is not there. Empty when the mod has none.
pub fn check_structures_dir(mod_dir: &std::path::Path) -> Vec<ManifestDiagnostic> {
    let Ok(text) = std::fs::read_to_string(mod_dir.join(STRUCTURES_FILE)) else {
        return Vec::new();
    };
    let (kept, mut diags) = read_structures(&text);
    for key in kept.keys() {
        if is_file_key(key) && !is_other_mod_key(key) {
            let rel = key.replace('\\', "/");
            if rel.split('/').any(|c| c == "..") || !mod_dir.join(&rel).is_file() {
                diags.push(ManifestDiagnostic::error(format!(
                    "{STRUCTURES_FILE}.{key}: there is no file {rel} in the mod"
                )));
            }
        }
    }
    diags
}

fn check_zone(at: &str, z: &ZoneDef, diags: &mut Vec<ManifestDiagnostic>) {
    let err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(format!("{at}: {m}")))
    };
    let shapes = z.shapes();
    match shapes.len() {
        0 => err(
            diags,
            "no shape; give one of line, box, circle or poly".into(),
        ),
        1 => {}
        _ => err(
            diags,
            format!("one shape only, not {}", shapes.join(" and ")),
        ),
    }
    if let Some([a, b]) = &z.line {
        if !a.iter().chain(b.iter()).all(|v| finite(*v)) {
            err(diags, "line: numbers only".into());
        } else if a == b {
            err(diags, "line: its two points are the same".into());
        }
    }
    if let Some(t) = z.thickness {
        if z.line.is_none() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: thickness is for a line; left unused"
            )));
        }
        if !(t.is_finite() && t > 0.0 && t <= 200.0) {
            err(diags, "thickness: above 0 and at most 200".into());
        }
    }
    if let Some(b) = &z.r#box {
        if !b.iter().all(|v| finite(*v)) || b[0] == b[2] || b[1] == b[3] {
            err(diags, "box: [x1, y1, x2, y2], two different corners".into());
        }
    }
    if let Some([_, _, r]) = z.circle {
        if !(r.is_finite() && r > 0.0) || !z.circle.unwrap().iter().all(|v| finite(*v)) {
            err(diags, "circle: [x, y, radius], a radius above 0".into());
        }
    }
    if let Some(p) = &z.poly {
        if p.len() < 3 || !p.iter().flatten().all(|v| finite(*v)) {
            err(diags, "poly: three or more points".into());
        } else if p.len() > 64 {
            err(diags, "poly: at most 64 points".into());
        }
    }
    if let Some(k) = &z.kind {
        if !ZONE_KINDS.iter().any(|(n, _, _)| n == k) {
            let names: Vec<&str> = ZONE_KINDS.iter().map(|(n, _, _)| *n).collect();
            err(
                diags,
                format!("kind '{k}' is not one of {}", names.join(", ")),
            );
        }
    }
    if let Some(c) = z.cover {
        if !in_range(c) {
            err(diags, "cover: a value from 0 to 100".into());
        }
    }
    if let Some(r) = z.resist {
        if !in_range(r) {
            err(diags, "resist: a value from 0 to 100".into());
        }
    }
    if let Some(f) = &z.facing {
        if !ZONE_FACINGS.contains(&f.as_str()) {
            err(
                diags,
                format!("facing '{f}' is not one of {}", ZONE_FACINGS.join(", ")),
            );
        } else if (f == "left" || f == "right") && z.line.is_none() {
            err(
                diags,
                format!("facing '{f}' is a side of a line; this zone has no line"),
            );
        }
        if z.cover.unwrap_or(0.0) <= 0.0 {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: facing is for cover; this zone gives none"
            )));
        }
    }
    if let Some(w) = &z.when {
        let list = w.list();
        if list.is_empty() {
            err(diags, "when: at least one state".into());
        }
        for s in list {
            if !STRUCTURE_STATES.contains(&s) {
                err(
                    diags,
                    format!("when: '{s}' is not one of {}", STRUCTURE_STATES.join(", ")),
                );
            }
        }
    }
    let kind = z.kind.as_deref().unwrap_or("cover");
    if kind == "cover" && (z.sight.is_some() || z.r#move.is_some()) {
        err(
            diags,
            "a cover zone is ground a soldier stands on, so sight and movement always pass it; draw the object that gives the cover as its own zone (obstacle, wall) and leave sight and move off this one".into(),
        );
    }
    let (sight, mv) = z.passes();
    if !mv && (z.cover.unwrap_or(0.0) > 0.0 || z.resist.unwrap_or(0.0) > 0.0) {
        err(
            diags,
            "soldiers can't stand in a zone that blocks movement, so it can't give cover or resist; put them on a cover zone beside it, where a soldier stands".into(),
        );
    }
    if mv && z.cover.unwrap_or(0.0) <= 0.0 && z.resist.unwrap_or(0.0) > 0.0 {
        diags.push(ManifestDiagnostic::warning(format!(
            "{at}: resist does nothing without cover; give the zone a cover too"
        )));
    }
    if sight && mv && z.cover.unwrap_or(0.0) <= 0.0 && z.resist.unwrap_or(0.0) <= 0.0 {
        // Doors and openings say where the way in is, for a mod that reads them.
        if !matches!(kind, "door" | "opening" | "window") {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: lets sight and movement pass and gives no cover or resist; it does nothing"
            )));
        }
    }
}

/// The JSON schema of `structures.toml`, for editors.
pub fn structures_schema() -> serde_json::Value {
    let num = |d: &str| serde_json::json!({ "type": "number", "description": d });
    let point = serde_json::json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 });
    let states = serde_json::json!({ "type": "string", "enum": STRUCTURE_STATES });
    let kinds: Vec<&str> = ZONE_KINDS.iter().map(|(k, _, _)| *k).collect();
    let zone = serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "description": "One part of the structure: exactly one shape (line, box, circle or poly), in the picture's frame (the game's pixels at size 10, centred on the image).",
        "properties": {
            "name": { "type": "string", "description": "A name to tell the zone by." },
            "kind": { "type": "string", "enum": kinds, "description": "wall: blocks sight and movement. window: sight passes, movement doesn't. door: both pass (sight = false closes it). closed_door: movement passes, sight doesn't. opening: both pass. obstacle: a low object (a pew, sandbags, a crate); sight passes, movement doesn't. cover (the default): ground a soldier stands on for cover, drawn beside the object that gives it; sight and movement always pass." },
            "line": { "type": "array", "items": point, "minItems": 2, "maxItems": 2, "description": "A segment: [[x1, y1], [x2, y2]], thickness wide." },
            "thickness": num("A line's width, in the game's pixels (8 unless set)."),
            "box": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "A box: [x1, y1, x2, y2]." },
            "circle": { "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3, "description": "A circle: [x, y, radius]." },
            "poly": { "type": "array", "items": point, "minItems": 3, "description": "A polygon: three or more [x, y] points." },
            "sight": { "type": "boolean", "description": "true: sight passes; false: it is blocked. Wins over the kind; not for a cover zone, which sight always passes." },
            "move": { "type": "boolean", "description": "true: soldiers can pass; false: they can't. Wins over the kind; not for a cover zone, which soldiers always walk. QuarterMaster only reports it; a mod that moves soldiers enforces it." },
            "cover": num("Cover for a soldier standing in the zone, 0 to 100, as the game's cover areas: the first zone that holds the soldier decides, in the order written. Once the structure is fortified, a zone that also holds while it stands gives at least 75, as the game does. Only on a zone soldiers can stand in: draw it beside the object that gives the cover, not over it."),
            "facing": { "type": "string", "enum": ZONE_FACINGS, "description": "Which shooters the cover holds against: all (the default), out or in (from the structure's middle), left or right of a line (from its first point to its second)." },
            "resist": num("Taken off the shooter's penetration for a soldier standing in the zone, 0 to 100: cover behind a thick wall holds against rounds that go through sandbags. It does nothing without the zone's own cover. Only on a zone soldiers can stand in."),
            "when": { "oneOf": [states.clone(), { "type": "array", "items": states }], "description": "The states the zone holds in: standing, fortified, destroyed (the wreck the game leaves). standing and fortified unless set. For cover of its own once fortified, give a zone for standing and one for fortified." }
        }
    });
    let profile = serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "description": "A profile for the structure drawn with this image: a building's base name (church), a map object's image (sandBags, ruins1, church_destroyed), a file of the mod (\"art/hut.png\") or another mod's (\"other_mod:art/hut.png\").",
        "properties": {
            "floor_cover": {
                "oneOf": [
                    { "type": "number" },
                    { "type": "object", "additionalProperties": false, "properties": { "standing": num("Standing."), "fortified": num("Fortified.") } }
                ],
                "description": "A building's floors' cover, 0 to 100: one value, or { standing, fortified }. Fortified, at least 75 unless a value is given for it."
            },
            "zones": { "type": "array", "items": zone, "description": "The structure's parts; the first that holds a soldier decides the soldier's cover." }
        }
    });
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$id": "https://gamiseus.github.io/schemas/structures.schema.json",
        "title": "structures.toml",
        "description": "Walls, windows, doors and cover zones for the structures a mod knows, keyed by the image each is drawn with. Needs \"structures\" in qm_features. See the modding wiki's Structures page: https://gamiseus.github.io/wiki/structures/",
        "type": "object",
        "additionalProperties": profile
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> BTreeMap<String, StructureDef> {
        toml::from_str(s).unwrap()
    }

    fn errors(d: &[ManifestDiagnostic]) -> Vec<String> {
        d.iter()
            .filter(|x| x.severity == crate::manifest::DiagnosticSeverity::Error)
            .map(|x| x.message.clone())
            .collect()
    }

    #[test]
    fn a_profile_with_every_shape_is_kept() {
        let defs = parse(
            r#"
[church]
floor_cover = { standing = 50, fortified = 75 }
[[church.zones]]
kind = "wall"
line = [[-283, -110], [417, -110]]
thickness = 10
[[church.zones]]
kind = "window"
line = [[-100, -110], [-60, -110]]
[[church.zones]]
line = [[-100, -90], [-60, -90]]
thickness = 30
cover = 60
facing = "out"
[[church.zones]]
kind = "obstacle"
box = [0, 0, 40, 20]
[[church.zones]]
kind = "door"
box = [200, 150, 240, 166]
[[church.zones]]
cover = 70
resist = 20
circle = [300, -60, 30]
when = ["standing", "fortified"]
[[church.zones]]
cover = 20
poly = [[0, 0], [40, 0], [20, 30]]
when = "destroyed"
"#,
        );
        let mut d = Vec::new();
        let kept = check_structures("structures.toml", &defs, &mut d);
        assert!(errors(&d).is_empty(), "{d:?}");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(kept.len(), 1);
        let z = &kept["church"].zones;
        assert_eq!(z[0].passes(), (false, false));
        assert_eq!(z[1].passes(), (true, false));
        // resist alone.
        let mut d = Vec::new();
        check_structures(
            "structures.toml",
            &parse("[[barn.zones]]\nresist = 20\nbox = [0, 0, 40, 40]\n"),
            &mut d,
        );
        assert!(
            d.len() == 1 && d[0].message.contains("resist does nothing without cover"),
            "{d:?}"
        );
        assert_eq!(z[2].passes(), (true, true));
        assert_eq!(z[3].passes(), (true, false));
    }

    #[test]
    fn cover_is_only_where_a_soldier_stands() {
        let defs = parse(
            r#"
[barn]
[[barn.zones]]
kind = "wall"
line = [[0, 0], [100, 0]]
cover = 50
[[barn.zones]]
kind = "obstacle"
box = [0, 0, 10, 10]
resist = 10
[[barn.zones]]
box = [0, 0, 10, 10]
cover = 40
move = false

[tent]
[[tent.zones]]
cover = 40
box = [0, 0, 10, 10]
sight = true

[mausoleum]
[[mausoleum.zones]]
kind = "door"
line = [[0, 0], [10, 0]]
cover = 30
[[mausoleum.zones]]
kind = "obstacle"
box = [20, 0, 30, 10]
[[mausoleum.zones]]
line = [[20, 15], [30, 15]]
thickness = 10
cover = 60
facing = "left"
"#,
        );
        let mut d = Vec::new();
        let kept = check_structures("structures.toml", &defs, &mut d);
        let e = errors(&d);
        assert_eq!(
            e.iter().filter(|m| m.contains("blocks movement")).count(),
            3,
            "{e:?}"
        );
        assert!(e
            .iter()
            .any(|m| m.starts_with("structures.toml.barn.zones[2]")
                && m.contains("a cover zone is ground")));
        assert!(e
            .iter()
            .any(|m| m.starts_with("structures.toml.tent.zones[0]")
                && m.contains("a cover zone is ground")));
        assert!(!kept.contains_key("barn") && !kept.contains_key("tent"));
        assert!(kept.contains_key("mausoleum"), "{d:?}");
    }

    #[test]
    fn mistakes_are_reported_and_the_profile_left_out() {
        let defs = parse(
            r#"
[churhc]
[[churhc.zones]]
kind = "gate"
line = [[0, 0], [0, 0]]
box = [0, 0, 10, 10]
cover = 120
facing = "left"
when = "burning"

[smallHouse]
[[smallHouse.zones]]
kind = "opening"
box = [0, 0, 10, 10]
"#,
        );
        let mut d = Vec::new();
        let kept = check_structures("structures.toml", &defs, &mut d);
        let e = errors(&d).join("\n");
        for want in [
            "one shape only",
            "kind 'gate'",
            "its two points are the same",
            "cover: a value from 0 to 100",
            "when: 'burning'",
        ] {
            assert!(e.contains(want), "{want}: {e}");
        }
        assert!(d
            .iter()
            .any(|x| x.message.contains("no image or building 'churhc'")
                && x.message.contains("church")));
        assert!(!kept.contains_key("churhc"));
        assert!(kept.contains_key("smallHouse"));
    }

    #[test]
    fn keys_for_files_and_other_mods_are_not_checked_against_the_game() {
        assert!(is_file_key("art/hut.png"));
        assert!(is_other_mod_key("other_mod:art/hut.png"));
        assert!(is_game_key("church"));
        assert!(is_game_key("sandBags"));
        assert!(!is_game_key("church2"));
        let defs = parse(
            "[\"art/hut.png\"]\n[[\"art/hut.png\".zones]]\nkind = \"wall\"\nbox = [0, 0, 10, 10]\n",
        );
        let mut d = Vec::new();
        check_structures("structures.toml", &defs, &mut d);
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn the_schema_names_every_kind_and_facing() {
        let s = structures_schema().to_string();
        for (k, _, _) in ZONE_KINDS {
            assert!(s.contains(k));
        }
        for f in ZONE_FACINGS {
            assert!(s.contains(f));
        }
    }

    #[test]
    fn a_file_reads_profile_by_profile_and_names_missing_files() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(STRUCTURES_FILE),
            "[church]
floor_cover = 50
[[church.zones]]
kind = \"wall\"
line = [[0, 0], [10, 0]]

[[sandBags.zones]]
shape = \"box\"

[[\"art/gone.png\".zones]]
cover = 20
box = [0, 0, 5, 5]
",
        )
        .unwrap();
        let (kept, d) =
            read_structures(&std::fs::read_to_string(dir.path().join(STRUCTURES_FILE)).unwrap());
        assert!(kept.contains_key("church") && !kept.contains_key("sandBags"));
        assert!(
            errors(&d)
                .iter()
                .any(|e| e.starts_with("structures.toml.sandBags:")),
            "{d:?}"
        );
        let all = check_structures_dir(dir.path());
        assert!(
            errors(&all)
                .iter()
                .any(|e| e.contains("no file art/gone.png")),
            "{all:?}"
        );
        let (none, bad) = read_structures(
            "[church
",
        );
        assert!(none.is_empty() && errors(&bad).len() == 1);
        assert!(check_structures_dir(&dir.path().join("nothing")).is_empty());
    }
}
