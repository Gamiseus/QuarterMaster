//! `[[waves]]`: the enemy's soldiers and vehicles, by Classic wave number and by where in the
//! Campaign. Each entry adds to the game's own, or takes the place of its regular soldiers and
//! vehicles (`mode = "replace"`), with the enemy's units made as the game makes them (SS,
//! Fallschirmjäger, Volkssturm and the rest) and its vehicles spawned by the game's own
//! functions. Shared by `qm.toml` and an Axis-side faction.

use super::campaign::{resolve_where, ResolvedWhere, Where};
use super::{vanilla, Side};
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// The classes an enemy soldier can be given, as the game gives them in its waves.
pub const WAVE_CLASSES: &[&str] = &["gunner", "sniper"];

/// The ways an entry joins the game's own soldiers and vehicles.
pub const WAVE_MODES: &[&str] = &["add", "replace"];

/// A number, or `[min, max]`: drawn each time, both included.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum WaveCount {
    One(i64),
    Range([i64; 2]),
}

/// One `[[waves]]` entry as written.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaveDef {
    /// Classic's waves it comes in: a wave's number, or `[from, to]`.
    pub wave: Option<WaveCount>,
    /// The Campaign's battles it comes in.
    pub r#where: Option<Where>,
    #[serde(default)]
    pub units: Vec<WaveUnitDef>,
    #[serde(default)]
    pub vehicles: Vec<WaveVehicleDef>,
    /// `add` (the default) or `replace`.
    pub mode: Option<String>,
    /// The chance in 100 that it comes, each wave or battle it may (100 unless set).
    pub chance: Option<f64>,
    /// A formation its soldiers come in and keep (`QM.Formations`).
    pub formation: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WaveUnitDef {
    /// One of the enemy's units (`base`, `ss`, `fj` ...).
    pub unit: String,
    pub count: Option<WaveCount>,
    /// `gunner` or `sniper`, with the game's weapon for it unless `weapon` is set.
    pub class: Option<String>,
    /// A weapon's tag.
    pub weapon: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WaveVehicleDef {
    /// An enemy vehicle's tag.
    pub tag: String,
    pub count: Option<WaveCount>,
}

/// An entry, checked: counts as `[min, max]`, units by the name the game tags them with.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedWave {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wave: Option<[u32; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#where: Option<ResolvedWhere>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<ResolvedWaveUnit>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub vehicles: Vec<ResolvedWaveVehicle>,
    pub mode: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub formation: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedWaveUnit {
    pub unit: String,
    pub count: [u32; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weapon: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedWaveVehicle {
    pub tag: String,
    pub count: [u32; 2],
}

/// A count, checked: `[min, max]` with 0 <= min <= max and max of 1 or more.
fn count(
    label: &str,
    c: Option<WaveCount>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<[u32; 2]> {
    let [lo, hi] = match c {
        None => return Some([1, 1]),
        Some(WaveCount::One(n)) => [n, n],
        Some(WaveCount::Range(r)) => r,
    };
    if lo < 0 || hi < lo || hi < 1 {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}: a number of 1 or more, or [min, max] with 0 <= min <= max and max of 1 or more."
        )));
        return None;
    }
    if hi > 100 {
        diags.push(ManifestDiagnostic::warning(format!(
            "{label}: more than 100 at once slows the game down."
        )));
    }
    Some([lo as u32, hi.min(i64::from(u32::MAX)) as u32])
}

/// Vehicles of `[[waves]]` the game puts at a place it is given: a wave has none for them.
pub fn check_wave_places(waves: &[WaveDef], diags: &mut Vec<ManifestDiagnostic>) {
    for (i, w) in waves.iter().enumerate() {
        for (j, v) in w.vehicles.iter().enumerate() {
            if vanilla::vehicle_side(&v.tag) == Some(Side::Axis)
                && vanilla::vehicle_spawn(&v.tag).is_some_and(|(_, xy)| xy)
            {
                diags.push(ManifestDiagnostic::warning(format!(
                    "waves[{i}].vehicles[{j}].tag: \"{}\" needs a place and a wave gives none, so it stands in the map's top left corner. Send it with QM.Waves.spawn and an x and y.",
                    v.tag
                )));
            }
        }
    }
}

/// Checks `[[waves]]`. None when an entry has an error. `known`: the weapons the faction itself
/// makes, besides the game's.
pub fn resolve_waves(
    label: &str,
    waves: &[WaveDef],
    known: Option<&BTreeSet<String>>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Option<Vec<ResolvedWave>> {
    let mut ok = true;
    let mut out = Vec::new();
    let units: Vec<&str> = vanilla::variants(Side::Axis)
        .iter()
        .map(|(v, _)| *v)
        .collect();
    for (i, w) in waves.iter().enumerate() {
        let at = format!("{label}[{i}]");
        let before = diags.len();
        let wave = match w.wave {
            None => None,
            Some(c) => {
                let [from, to] = match c {
                    WaveCount::One(n) => [n, n],
                    WaveCount::Range(r) => r,
                };
                if from < 1 || to < from {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.wave: a wave's number (1 is the first), or [from, to] with 1 <= from <= to."
                    )));
                    None
                } else {
                    Some([from as u32, to.min(i64::from(u32::MAX)) as u32])
                }
            }
        };
        let r#where = w
            .r#where
            .as_ref()
            .and_then(|x| resolve_where(&format!("{at}.where"), x, diags));
        let mut rs = Vec::new();
        for (j, u) in w.units.iter().enumerate() {
            let ul = format!("{at}.units[{j}]");
            if !units.contains(&u.unit.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{ul}.unit: \"{}\" is not one of the enemy's units ({}).",
                    u.unit,
                    units.join(", ")
                )));
            }
            if let Some(c) = &u.class {
                if !WAVE_CLASSES.contains(&c.as_str()) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{ul}.class: one of {} (the classes the game gives its own).",
                        WAVE_CLASSES.join(", ")
                    )));
                }
            }
            if let Some(g) = &u.weapon {
                if g.trim().is_empty() {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{ul}.weapon: empty; leave it out for the game's."
                    )));
                } else if !vanilla::is_weapon(g) && !known.is_some_and(|k| k.contains(g)) {
                    diags.push(ManifestDiagnostic::warning(format!(
                        "{ul}.weapon: \"{g}\" is not one of the game's weapons; a soldier keeps the game's unless a mod adds it."
                    )));
                }
            }
            if let Some(c) = count(&format!("{ul}.count"), u.count, diags) {
                rs.push(ResolvedWaveUnit {
                    unit: u.unit.clone(),
                    count: c,
                    class: u.class.clone(),
                    weapon: u.weapon.clone().filter(|g| !g.trim().is_empty()),
                });
            }
        }
        let mut vs = Vec::new();
        for (j, v) in w.vehicles.iter().enumerate() {
            let vl = format!("{at}.vehicles[{j}]");
            if vanilla::vehicle_spawn(&v.tag).is_none() {
                diags.push(ManifestDiagnostic::error(format!(
                    "{vl}.tag: \"{}\" is not a vehicle the game spawns.",
                    v.tag
                )));
            } else if vanilla::vehicle_side(&v.tag) != Some(Side::Axis) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{vl}.tag: \"{}\" is the player's side's; waves are the enemy's.",
                    v.tag
                )));
            }
            if let Some(c) = count(&format!("{vl}.count"), v.count, diags) {
                vs.push(ResolvedWaveVehicle {
                    tag: v.tag.clone(),
                    count: c,
                });
            }
        }
        let mode = w.mode.clone().unwrap_or_else(|| "add".into());
        if !WAVE_MODES.contains(&mode.as_str()) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.mode: add (to the game's own) or replace (in place of its regular soldiers and vehicles)."
            )));
        }
        if w.chance
            .is_some_and(|c| !c.is_finite() || !(0.0..=100.0).contains(&c))
        {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.chance: from 0 to 100."
            )));
        }
        if w.units.is_empty() && w.vehicles.is_empty() {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: has no units and no vehicles, so it does nothing."
            )));
        }
        if mode == "replace"
            && w.units.is_empty()
            && !w.vehicles.is_empty()
            && (w.r#where.is_some() || w.wave.is_none())
        {
            diags.push(ManifestDiagnostic::warning(format!(
                "{at}: replace with only vehicles leaves nothing of the game's out in the Campaign, where its vehicles come from the map and the battle's conditions; there its vehicles are added."
            )));
        }
        if diags[before..]
            .iter()
            .any(|d| d.severity == crate::manifest::DiagnosticSeverity::Error)
        {
            ok = false;
            continue;
        }
        out.push(ResolvedWave {
            wave,
            r#where,
            units: rs,
            vehicles: vs,
            mode,
            chance: w.chance,
            formation: w.formation.clone(),
        });
    }
    ok.then_some(out)
}
