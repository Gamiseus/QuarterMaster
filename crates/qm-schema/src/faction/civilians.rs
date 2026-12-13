//! `[[civilians]]`: people of neither side on the battle map. Each entry is a group: how many
//! come (`count`), in which Campaign battles (`where`), where they start (`spawn`), how they are
//! drawn (`looks`, each a folder of frames), and what hurting them costs (`penalty`). Some can
//! be enemy fighters hidden among them (`hidden`). Shared by `qm.toml` and a faction.

use super::campaign::{resolve_where, ResolvedWhere, Where};
use super::waves::WAVE_CLASSES;
use super::{vanilla, Side};
use crate::manifest::{DiagnosticSeverity, ManifestDiagnostic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A civilian's frames, by name: the game's soldier frames of the same names (each shown at that
/// frame's size), and `scared` (shown at idle's). `idle` is required; the others fall back, and
/// `deadBBQ` and `buringMan1`-`4` to the soldiers' own.
pub const CIVILIAN_FRAMES: &[&str] = &[
    "idle",
    "scared",
    "pinned",
    "dead",
    "deadBBQ",
    "buringMan1",
    "buringMan2",
    "buringMan3",
    "buringMan4",
];

/// Where a group starts.
pub const CIVILIAN_SPAWNS: &[&str] = &["houses", "anywhere"];

/// A number, or `[min, max]`: drawn each battle, both included.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum CivilianCount {
    One(i64),
    Range([i64; 2]),
}

/// One `[[civilians]]` entry as written.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CiviliansDef {
    /// How many, each battle: a number or `[min, max]` (8 unless set).
    pub count: Option<CivilianCount>,
    /// The chance in 100 that the group comes, each battle it may (100).
    pub chance: Option<f64>,
    /// The Campaign's battles they are in; every battle unless set.
    pub r#where: Option<Where>,
    /// `houses` (in and around the map's buildings, the default) or `anywhere`.
    pub spawn: Option<String>,
    #[serde(default)]
    pub looks: Vec<CivilianLookDef>,
    /// Walking speed in game pixels a second (30, the game's own neutrals'); they run at three
    /// times this when scared.
    pub speed: Option<f64>,
    /// Health (100).
    pub health: Option<f64>,
    /// The chance in 100 that a missed shot passing close to one hits it (30).
    pub stray: Option<f64>,
    /// How big they are drawn against the game's soldiers: 1 unless set (0.8 for children).
    pub scale: Option<f64>,
    /// What killing one costs the soldier who did it.
    pub penalty: Option<PenaltyDef>,
    /// Enemy fighters hidden among them.
    pub hidden: Option<HiddenDef>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CivilianLookDef {
    /// The look's name, unique in its entry (the event handlers get it).
    pub id: String,
    /// How often this look is picked against the others (1).
    pub weight: Option<f64>,
    /// A folder of frames named as a unit's: `idle.png`, `scared.png`, `pinned.png`,
    /// `dead.png`, and `deadBBQ.png` and `buringMan1.png`-`4` if not the soldiers' own.
    pub folder: Option<String>,
    /// Single frames from anywhere in the mod, ahead of the folder's.
    #[serde(default)]
    pub frames: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PenaltyDef {
    /// Experience taken from the soldier who kills one.
    pub xp: Option<i64>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenDef {
    /// One of the enemy's units (`base`, `volks` ...): what the fighter is once he shows himself.
    pub unit: Option<String>,
    /// `gunner` or `sniper`.
    pub class: Option<String>,
    /// The chance in 100 that each civilian of the group is a fighter.
    pub chance: Option<f64>,
    /// How close one of the player's soldiers comes before he may show himself (250).
    pub range: Option<f64>,
}

/// An entry, checked: frames as files relative to the mod folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedCivilians {
    pub count: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<ResolvedWhere>,
    pub spawn: String,
    pub looks: Vec<ResolvedLook>,
    pub speed: f64,
    pub health: f64,
    pub stray: f64,
    pub scale: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub penalty_xp: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hidden: Option<ResolvedHidden>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedLook {
    pub id: String,
    pub weight: f64,
    /// Frame name -> its file.
    pub files: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedHidden {
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    pub chance: f64,
    pub range: f64,
}

fn norm(raw: &str) -> String {
    raw.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .trim_end_matches('/')
        .to_string()
}

fn bad_path(rel: &str) -> bool {
    rel.is_empty() || rel.starts_with('/') || rel.contains(':') || rel.split('/').any(|c| c == "..")
}

fn ext_ok(rel: &str) -> bool {
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    rel.contains('.') && vanilla::IMAGE_EXTS.contains(&ext.as_str())
}

/// Every file `[[civilians]]` could name: its looks' frames and their folders' candidates. A
/// zipped mod's are taken out of the zip before they are looked for.
pub fn civilian_files(list: &[CiviliansDef]) -> Vec<String> {
    let mut out = Vec::new();
    for d in list {
        for l in &d.looks {
            out.extend(l.frames.values().map(|x| norm(x)));
            if let Some(folder) = &l.folder {
                let folder = norm(folder);
                for frame in CIVILIAN_FRAMES {
                    out.push(format!("{folder}/{frame}.png"));
                }
            }
        }
    }
    out
}

/// One look's frames: the named ones, then the folder's. `exists` says whether a file
/// (relative to the mod folder) is there.
fn look_frames(
    at: &str,
    l: &CivilianLookDef,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    for (name, raw) in &l.frames {
        if !CIVILIAN_FRAMES.contains(&name.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.frames.{name}: a civilian's frames are {}.",
                CIVILIAN_FRAMES.join(", ")
            )));
            continue;
        }
        let rel = norm(raw);
        if bad_path(&rel) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.frames.{name}: \"{raw}\" must be a path inside the mod folder (no drive letters, no leading slash, no \"..\")."
            )));
        } else if !ext_ok(&rel) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.frames.{name}: \"{rel}\" must be one of: {}.",
                vanilla::IMAGE_EXTS.join(", ")
            )));
        } else if !exists(&rel) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.frames.{name}: file \"{rel}\" not found in the mod folder."
            )));
        } else {
            files.insert(name.clone(), rel);
        }
    }
    if let Some(raw) = &l.folder {
        let folder = norm(raw);
        if bad_path(&folder) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.folder: \"{raw}\" must be a path inside the mod folder (no drive letters, no leading slash, no \"..\")."
            )));
        } else {
            let mut found_any = false;
            for frame in CIVILIAN_FRAMES {
                let file = format!("{folder}/{frame}.png");
                if exists(&file) {
                    found_any = true;
                    files.entry(frame.to_string()).or_insert(file);
                }
            }
            if !found_any {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.folder: no frames in \"{folder}\" (idle.png, scared.png, pinned.png, dead.png ...)."
                )));
            }
        }
    }
    files
}

/// Checks `[[civilians]]`. None when an entry has an error. `exists` says whether a file
/// (relative to the mod folder) is there.
pub fn resolve_civilians(
    label: &str,
    list: &[CiviliansDef],
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<Vec<ResolvedCivilians>> {
    let mut ok = true;
    let mut out = Vec::new();
    let units: Vec<&str> = vanilla::variants(Side::Axis)
        .iter()
        .map(|(v, _)| *v)
        .collect();
    for (i, d) in list.iter().enumerate() {
        let at = format!("{label}[{i}]");
        let before = diags.len();
        let count = match d.count {
            None => [8, 8],
            Some(c) => {
                let [lo, hi] = match c {
                    CivilianCount::One(n) => [n, n],
                    CivilianCount::Range(r) => r,
                };
                if lo < 0 || hi < lo || hi < 1 {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.count: a number of 1 or more, or [min, max] with 0 <= min <= max and max of 1 or more."
                    )));
                    [0, 0]
                } else {
                    if hi > 60 {
                        diags.push(ManifestDiagnostic::warning(format!(
                            "{at}.count: more than 60 on one map slows the game down."
                        )));
                    }
                    [lo as u32, hi.min(i64::from(u32::MAX)) as u32]
                }
            }
        };
        let r#where = d
            .r#where
            .as_ref()
            .and_then(|x| resolve_where(&format!("{at}.where"), x, diags));
        let spawn = d.spawn.clone().unwrap_or_else(|| "houses".into());
        if !CIVILIAN_SPAWNS.contains(&spawn.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.spawn: houses (in and around the map's buildings) or anywhere."
            )));
        }
        let num = |key: &str,
                   v: Option<f64>,
                   lo: f64,
                   hi: f64,
                   def: f64,
                   diags: &mut Vec<ManifestDiagnostic>| {
            match v {
                None => def,
                Some(x) if x.is_finite() && x >= lo && x <= hi => x,
                Some(_) => {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.{key}: from {lo} to {hi}."
                    )));
                    def
                }
            }
        };
        let speed = num("speed", d.speed, 1.0, 500.0, 30.0, diags);
        let health = num("health", d.health, 1.0, 10000.0, 100.0, diags);
        let stray = num("stray", d.stray, 0.0, 100.0, 30.0, diags);
        let chance = d
            .chance
            .map(|c| num("chance", Some(c), 0.0, 100.0, 100.0, diags));
        let scale = num("scale", d.scale, 0.05, 4.0, 1.0, diags);
        let penalty_xp = match d.penalty.as_ref().and_then(|p| p.xp) {
            Some(x) if x < 0 => {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.penalty.xp: 0 or more: the experience taken away."
                )));
                None
            }
            x => x,
        };
        let hidden = d.hidden.as_ref().map(|h| {
            let unit = h.unit.clone().unwrap_or_else(|| "base".into());
            if !units.contains(&unit.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.hidden.unit: \"{unit}\" is not one of the enemy's units ({}).",
                    units.join(", ")
                )));
            }
            if let Some(c) = &h.class {
                if !WAVE_CLASSES.contains(&c.as_str()) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.hidden.class: one of {} (the classes the game gives its own).",
                        WAVE_CLASSES.join(", ")
                    )));
                }
            }
            let chance = num("hidden.chance", h.chance, 0.0, 100.0, 0.0, diags);
            if h.chance.is_none() {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}.hidden: has no chance, so no civilian is a fighter."
                )));
            }
            let range = num("hidden.range", h.range, 1.0, 3000.0, 250.0, diags);
            ResolvedHidden {
                unit,
                class: h.class.clone(),
                chance,
                range,
            }
        });
        let mut looks = Vec::new();
        if d.looks.is_empty() {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.looks: at least one look ({{ id, folder }}): civilians need frames to be drawn."
            )));
        }
        let mut seen = Vec::new();
        for (j, l) in d.looks.iter().enumerate() {
            let la = format!("{at}.looks[{j}]");
            if l.id.trim().is_empty() {
                diags.push(ManifestDiagnostic::error(format!("{la}.id: empty.")));
            } else if seen.contains(&l.id) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{la}.id: \"{}\" is used twice in this entry.",
                    l.id
                )));
            }
            seen.push(l.id.clone());
            let weight = match l.weight {
                None => 1.0,
                Some(w) if w.is_finite() && w >= 0.0 => w,
                Some(_) => {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{la}.weight: 0 or more."
                    )));
                    1.0
                }
            };
            if l.folder.is_none() && l.frames.is_empty() {
                diags.push(ManifestDiagnostic::error(format!(
                    "{la}: needs a folder of frames, or frames."
                )));
                continue;
            }
            let files = look_frames(&la, l, exists, diags);
            if !files.contains_key("idle") {
                diags.push(ManifestDiagnostic::error(format!(
                    "{la}: has no idle frame (idle.png in its folder, or frames.idle)."
                )));
            } else {
                // They walk in idle, as the game's soldiers do; pinned is for those who drop.
                for (frame, falls) in [("scared", "idle"), ("dead", "idle, lying down")] {
                    if !files.contains_key(frame) {
                        diags.push(ManifestDiagnostic::warning(format!(
                            "{la}: has no {frame} frame; it is drawn with its {falls} frame."
                        )));
                    }
                }
            }
            looks.push(ResolvedLook {
                id: l.id.clone(),
                weight,
                files,
            });
        }
        if diags[before..]
            .iter()
            .any(|d| d.severity == DiagnosticSeverity::Error)
        {
            ok = false;
            continue;
        }
        out.push(ResolvedCivilians {
            count,
            chance,
            r#where,
            spawn,
            looks,
            speed,
            health,
            stray,
            scale,
            penalty_xp,
            hidden,
        });
    }
    ok.then_some(out)
}
