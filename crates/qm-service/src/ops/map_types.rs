//! The Mod Engine's Maps view: each `[map_types]` entry of a workspace mod's `qm.toml`,
//! checked, with where its roads, buildings and rooftops go for a seed. The plan is
//! qm-schema's, the same, number for number, as the one the game builds from
//! (`QM.Maps.plan`), so the sketch is the map the seed gives in game; the trees, rocks and
//! objects are the game's scatter and are shown by count.

use crate::error::QmResult;
use crate::service::Service;
use qm_schema::faction::maps::{self, MapTypeDef};
use qm_schema::manifest::DiagnosticSeverity;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A road of the sketch: its kind, its middle and its length; one down the map (the game's)
/// is 720 long at y 360, one along the map runs left to right.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapSketchRoad {
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub length: i64,
    pub along: bool,
}

/// An empty lot of the sketch: its middle and size.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapSketchLot {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub l: i64,
}

/// A building of the sketch: its middle, the size of its floors, and whether a rooftop is on it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapSketchBuilding {
    pub object: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub l: i64,
    pub rooftop: bool,
}

/// A finding of the check on a map type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapSketchNote {
    pub error: bool,
    pub message: String,
}

/// One map type, planned for a seed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapSketch {
    pub key: String,
    pub name: String,
    pub length: i64,
    pub background: Option<String>,
    pub start: Option<String>,
    pub snow: Option<bool>,
    pub roads: Vec<MapSketchRoad>,
    pub buildings: Vec<MapSketchBuilding>,
    pub lots: Vec<MapSketchLot>,
    /// Where roads along the map cross roads down it.
    pub crossings: i64,
    /// Buildings asked for that did not fit with this seed.
    pub dropped: i64,
    /// The game's scatter, by count (capped as the game puts them down).
    pub trees: i64,
    pub rocks: i64,
    pub hedges: i64,
    pub objects: i64,
    pub notes: Vec<MapSketchNote>,
}

/// The mod's map types for a seed; `error` when `[map_types]` can't be read.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapTypesView {
    pub seed: i64,
    pub types: Vec<MapSketch>,
    pub error: Option<String>,
}

fn capped(what: &str, n: Option<i64>, length: i64) -> i64 {
    let per = maps::MAP_CAPS
        .iter()
        .find(|c| c.0 == what)
        .map(|c| c.1)
        .unwrap_or(0);
    n.unwrap_or(0).clamp(0, per * length / 1000)
}

/// Every map type of a `qm.toml`'s text, planned for `seed`; `exists` says whether a file is in
/// the mod.
pub fn sketch_map_types(text: &str, seed: i64, exists: &dyn Fn(&str) -> bool) -> MapTypesView {
    let mut view = MapTypesView {
        seed,
        types: Vec::new(),
        error: None,
    };
    let value: toml::Value = match toml::from_str(text) {
        Ok(v) => v,
        Err(e) => {
            view.error = Some(format!("qm.toml can't be read: {}", e.message()));
            return view;
        }
    };
    let Some(raw) = value.get("map_types").cloned() else {
        return view;
    };
    let types: BTreeMap<String, MapTypeDef> = match raw.try_into() {
        Ok(t) => t,
        Err(e) => {
            view.error = Some(format!("[map_types]: {}", e.to_string().trim_end()));
            return view;
        }
    };
    for (key, t) in &types {
        let mut diags = Vec::new();
        maps::check_map_type(&format!("map_types.{key}"), t, exists, &mut diags);
        let plan = maps::plan(t, seed, None);
        let length = plan.length;
        let buildings = plan
            .buildings
            .iter()
            .enumerate()
            .map(|(i, b)| MapSketchBuilding {
                object: b.object.clone(),
                x: b.x,
                y: b.y,
                w: b.w,
                l: b.l,
                rooftop: plan.rooftops.contains(&i),
            })
            .collect();
        let objects: i64 = t
            .objects
            .iter()
            .map(|o| i64::from(o.count.unwrap_or(1)))
            .sum();
        view.types.push(MapSketch {
            key: key.clone(),
            name: t.name.clone().unwrap_or_else(|| key.clone()),
            length,
            background: t.background.clone(),
            start: t.start.clone(),
            snow: t.snow.map(|s| s.falls()),
            roads: plan
                .roads
                .iter()
                .map(|r| MapSketchRoad {
                    kind: r.kind.clone(),
                    x: r.x,
                    y: r.y,
                    length: r.length,
                    along: r.along,
                })
                .collect(),
            buildings,
            lots: plan
                .lots
                .iter()
                .map(|l| MapSketchLot {
                    x: l.x,
                    y: l.y,
                    w: l.w,
                    l: l.l,
                })
                .collect(),
            crossings: plan.crossings.len() as i64,
            dropped: plan.dropped,
            trees: capped("trees", t.trees, length),
            rocks: capped("rocks", t.rocks, length),
            hedges: capped("hedges", t.hedges, length),
            objects: capped("objects", Some(objects), length),
            notes: diags
                .into_iter()
                .map(|d| MapSketchNote {
                    error: d.severity == DiagnosticSeverity::Error,
                    message: d.message,
                })
                .collect(),
        });
    }
    view
}

impl Service {
    /// The workspace mod's map types, planned for `seed`.
    pub fn engine_map_types(&self, folder: &str, seed: i64) -> QmResult<MapTypesView> {
        let dir = self.engine_project_dir(folder)?;
        let text = std::fs::read_to_string(dir.join("qm.toml")).unwrap_or_default();
        let exists = |rel: &str| !rel.split('/').any(|c| c == "..") && dir.join(rel).is_file();
        Ok(sketch_map_types(&text, seed, &exists))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sketches_each_type_for_a_seed() {
        let text = r#"
[map_types.alleys]
name = "Old City alleys"
length = 9000
roads = [{ kind = "cobble", count = 2 }]
buildings = [{ object = "germanBuilding", count = 6, layout = "blocks", from = 4000 }]
rooftops = { chance = 100 }
trees = 99999
objects = [{ object = "car", count = 3 }]

[map_types.bad]
buildings = [{ object = "castle" }]
"#;
        let v = sketch_map_types(text, 42, &|_| true);
        assert!(v.error.is_none());
        assert_eq!(v.types.len(), 2);
        let a = &v.types[0];
        assert_eq!(
            (a.key.as_str(), a.name.as_str(), a.length),
            ("alleys", "Old City alleys", 9000)
        );
        assert_eq!(a.buildings.len() as i64 + a.dropped, 6);
        assert!(a.buildings.iter().all(|b| b.rooftop));
        assert_eq!((a.trees, a.objects), (360, 3));
        assert_eq!(
            v,
            sketch_map_types(text, 42, &|_| true),
            "the same seed, the same sketch"
        );
        assert!(v.types[1]
            .notes
            .iter()
            .any(|n| n.error && n.message.contains("castle")));
        assert!(sketch_map_types("[map_types]\nx = 3\n", 1, &|_| true)
            .error
            .is_some());
    }
}
