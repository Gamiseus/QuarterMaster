//! `[map_types.<id>]`: kinds of battle map built from the game's own pieces (ground spots and
//! mud, roads, buildings in a layout, rooftops, trees, rocks, hedges, objects), and the plan
//! that says where the roads, buildings and rooftops go. The plan is the same, number for
//! number, as `maps_runtime.lua`'s `QM.Maps.plan`: the Mod Engine draws its preview from this
//! one and the game builds from that one, from the same seed.

use super::{check_place_entry, vanilla, PlaceDef, PlaceOn, SpriteEntry};
use crate::manifest::{DiagnosticSeverity, ManifestDiagnostic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A map's snow (`QM.Maps.snow`): `true` (snowy ground, snow falling, no grass or mud
/// patches), `"patchy"` (the same with the map's patches and mud left on) or `false` (no snow).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snow {
    On,
    Patchy,
    Off,
}

impl Snow {
    /// Whether snow falls (`true` or `"patchy"`).
    pub fn falls(self) -> bool {
        self != Snow::Off
    }
}

impl<'de> Deserialize<'de> for Snow {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = Snow;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("true, false or \"patchy\"")
            }
            fn visit_bool<E>(self, v: bool) -> Result<Snow, E> {
                Ok(if v { Snow::On } else { Snow::Off })
            }
            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Snow, E> {
                match v {
                    "patchy" => Ok(Snow::Patchy),
                    _ => Err(E::invalid_value(serde::de::Unexpected::Str(v), &self)),
                }
            }
        }
        d.deserialize_any(V)
    }
}

impl Serialize for Snow {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Snow::On => s.serialize_bool(true),
            Snow::Off => s.serialize_bool(false),
            Snow::Patchy => s.serialize_str("patchy"),
        }
    }
}

/// The buildings a map type lays out: width and length of their floors (the box the layout
/// keeps clear) and whether they have a roof (rooftops go only on those), measured in the game.
/// A building the game turns at random keeps the square either way fits in. The same table is
/// `QM.Maps.FOOT`.
pub const MAP_BUILDINGS: &[(&str, i64, i64, bool)] = &[
    ("church", 870, 300, true),
    ("bigHouse", 280, 260, true),
    ("barn", 330, 330, true),
    ("farmHouse", 440, 440, true),
    ("smallHouse", 260, 180, true),
    ("tinyHouse", 140, 140, true),
    ("manor", 440, 660, true),
    ("workshop", 260, 180, true),
    ("tent", 130, 130, true),
    ("woodBunker", 70, 180, true),
    ("concreteBunker", 100, 180, true),
    ("ruins", 240, 240, false),
    ("ruinedTower", 200, 200, false),
    ("germanBuilding", 320, 490, true),
    ("mediumGermanBuilding", 430, 430, true),
    ("cityBlock", 585, 585, true),
    ("boxCar", 90, 300, true),
];

/// A building of [`MAP_BUILDINGS`] by name: width, length, roof.
pub fn map_building(name: &str) -> Option<(i64, i64, bool)> {
    MAP_BUILDINGS
        .iter()
        .find(|b| b.0 == name)
        .map(|b| (b.1, b.2, b.3))
}

/// How a `buildings` entry is laid out.
pub const MAP_LAYOUTS: &[&str] = &["scatter", "rows", "blocks"];

/// The kinds of road: the game's dirt road and cobbled road.
pub const MAP_ROADS: &[&str] = &["dirt", "cobble"];

/// The game's backgrounds (the image drawn under the whole map).
pub const MAP_BACKGROUNDS: &[&str] = &[
    "bg",
    "mudBg",
    "bgSnow",
    "bgCologne",
    "bgBrest",
    "bgBrestActual",
];

/// The game's map length (`player.endLine`).
pub const MAP_LENGTH: i64 = 12600;

/// The shortest and longest map a type may ask for.
pub const MAP_LENGTH_RANGE: (i64, i64) = (3000, 40000);

/// Per 1000 px of map, the most of each scatter the game puts down (its own loops never give
/// up, so a full map would hang): `QM.Maps.CAPS`.
pub const MAP_CAPS: &[(&str, i64)] = &[
    ("trees", 40),
    ("rocks", 10),
    ("hedges", 2),
    ("leaves", 150),
    ("flowers", 60),
    ("plants", 60),
    ("mud", 4),
    ("spots", 20),
    ("objects", 40),
];

fn cap(what: &str, length: i64) -> i64 {
    let per = MAP_CAPS
        .iter()
        .find(|c| c.0 == what)
        .map(|c| c.1)
        .unwrap_or(0);
    per * length / 1000
}

/// One map type as written.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapTypeDef {
    /// Its name in the Mod Engine and messages.
    pub name: Option<String>,
    /// The map's length in game pixels (the game's: 12600); a Campaign battle's own modifier
    /// still stretches it.
    pub length: Option<i64>,
    /// One of the game's map builders run first (its river, beach or trenches), before the
    /// type lays its own pieces.
    pub start: Option<String>,
    /// One of the game's backgrounds ([`MAP_BACKGROUNDS`]); the step's own unless set.
    pub background: Option<String>,
    /// The map's snow ([`Snow`]); the battle's own unless set.
    pub snow: Option<Snow>,
    /// Images held while this is the map: a game image's name, and a file or a table.
    #[serde(default)]
    pub sprites: BTreeMap<String, SpriteEntry>,
    #[serde(default)]
    pub ground: MapGround,
    #[serde(default)]
    pub roads: Vec<MapRoad>,
    #[serde(default)]
    pub buildings: Vec<MapBuildings>,
    pub rooftops: Option<MapRooftops>,
    pub trees: Option<i64>,
    pub rocks: Option<i64>,
    pub hedges: Option<i64>,
    /// Objects scattered over the map, as `[map] place` entries without `at`.
    #[serde(default)]
    pub objects: Vec<PlaceDef>,
}

/// What lies on the ground: patches of the game's ground images, mud, leaves, flowers, plants.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapGround {
    pub spots: Option<i64>,
    pub mud: Option<i64>,
    pub leaves: Option<i64>,
    pub flowers: Option<i64>,
    pub plants: Option<i64>,
}

/// Roads down the map (top to bottom, as the game's), at random x between `from` and `to`; with
/// `along`, roads along the map from `from` to `to`, at the `rows` heights or random ones.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapRoad {
    pub kind: Option<String>,
    pub count: Option<i64>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub along: bool,
    /// along: the height of each road (the map is 720 high).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<i64>,
}

/// One building, or a list of them, one picked for each place.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum MapBuildingObject {
    One(String),
    Many(Vec<String>),
}

impl Default for MapBuildingObject {
    fn default() -> Self {
        MapBuildingObject::One(String::new())
    }
}

impl MapBuildingObject {
    pub fn names(&self) -> Vec<&str> {
        match self {
            MapBuildingObject::One(s) => vec![s.as_str()],
            MapBuildingObject::Many(v) => v.iter().map(String::as_str).collect(),
        }
    }

    /// The names as written: `smallHouse`, or `smallHouse, tinyHouse`.
    pub fn label(&self) -> String {
        self.names().join(", ")
    }
}

/// Buildings of one kind (or a few, mixed), laid out between `from` and `to`.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapBuildings {
    pub object: MapBuildingObject,
    pub count: Option<i64>,
    pub layout: Option<String>,
    pub from: Option<i64>,
    pub to: Option<i64>,
    /// Space kept between buildings (rows: along the row; scatter: all round; blocks: between the
    /// columns of a section, and at most 10 from other buildings, so 0 puts them wall to wall).
    pub gap: Option<i64>,
    /// rows: the y of each row; blocks: the y of each row of blocks.
    #[serde(default)]
    pub rows: Vec<i64>,
    /// blocks: the road between columns, `dirt`, `cobble` or `none`.
    pub street: Option<String>,
    pub street_width: Option<i64>,
    /// blocks: streets along the map between the rows of blocks, crossing those down it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cross_streets: bool,
    /// blocks: how many columns of buildings stand side by side, `gap` apart, before a street.
    pub section: Option<i64>,
    /// rows and blocks: the chance in 100 that a building's place is left an empty lot.
    pub vacant: Option<i64>,
}

/// Rooftops: a spot on a building with a roof where whoever stands holds the high ground.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapRooftops {
    /// Each building with a roof has a rooftop at this chance in 100 (50).
    pub chance: Option<i64>,
    /// Only these buildings.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<String>,
    /// What stands there: one of the game's map objects (sandbags unless an image is given).
    pub object: Option<String>,
    /// An image for it: a file in the mod or a game image's name.
    pub image: Option<String>,
    pub size: Option<f64>,
    pub rotation: Option<f64>,
    pub cover: Option<super::PlaceCover>,
    /// The buff held there: a buff's name, or false for none (the game's `highGround`).
    pub buff: Option<RooftopBuff>,
    /// How near it a soldier holds the buff (80).
    pub radius: Option<f64>,
}

/// A rooftop's buff: a name, or `false`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum RooftopBuff {
    Off(bool),
    Name(String),
}

/// `[map] types`: one of Classic's maps and its weight; `type = "game"` is the game's field.
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct MapTypePick {
    pub r#type: String,
    pub weight: Option<f64>,
}

// The plan ---------------------------------------------------------------------------------

/// The Park-Miller generator: `s = s * 48271 mod (2^31 - 1)`; a roll of 1..=n is `1 + s mod n`.
/// Exact in Lua's numbers too, so both draw the same.
pub struct MapRng(i64);

impl MapRng {
    pub fn new(seed: i64) -> Self {
        let mut s = seed.rem_euclid(2_147_483_647);
        if s <= 0 {
            s += 2_147_483_646;
        }
        MapRng(s)
    }

    pub fn roll(&mut self, n: i64) -> i64 {
        self.0 = (self.0 * 48271) % 2_147_483_647;
        1 + self.0 % n.max(1)
    }
}

fn half(n: i64) -> i64 {
    n.div_euclid(2)
}

/// The road image's length: a road along the map is at least this long (`QM.Maps.ALONG_MIN`).
pub const MAP_ALONG_MIN: i64 = 1186;
/// How far a street between blocks runs on to meet a road along the map at its height.
pub const MAP_JOIN: i64 = 600;

/// A road: its middle and length. One down the map (the game's) is at y 360 and 720 long.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedRoad {
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub length: i64,
    pub along: bool,
}

impl PlannedRoad {
    fn down(kind: &str, x: i64) -> Self {
        PlannedRoad {
            kind: kind.into(),
            x,
            y: 360,
            length: 720,
            along: false,
        }
    }
}

/// A spot: where two roads cross, an empty lot's middle and size.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedSpot {
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub l: i64,
}

/// A building's middle and the size of its floors.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedBuilding {
    pub object: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub l: i64,
}

/// Where the roads, buildings and rooftops go.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MapPlan {
    pub length: i64,
    pub roads: Vec<PlannedRoad>,
    pub buildings: Vec<PlannedBuilding>,
    /// Indexes into `buildings`.
    pub rooftops: Vec<usize>,
    /// Where a road along the map crosses one down it (`w` and `l` 0).
    pub crossings: Vec<PlannedSpot>,
    /// Empty lots, where a building could have stood.
    pub lots: Vec<PlannedSpot>,
    /// Buildings asked for that did not fit.
    pub dropped: i64,
}

/// The plan of a map type for a seed and a map length (the type's own, or the game's, unless
/// given). `QM.Maps.plan` in Lua, step for step.
pub fn plan(t: &MapTypeDef, seed: i64, length: Option<i64>) -> MapPlan {
    let mut r = MapRng::new(seed);
    let l_map = length.or(t.length).unwrap_or(MAP_LENGTH);
    let mut out = MapPlan {
        length: l_map,
        ..Default::default()
    };
    let mut rects: Vec<[i64; 4]> = Vec::new();
    // A road's image is 160 across, its middle at x (or y).
    fn hits(
        rects: &[[i64; 4]],
        roads: &[PlannedRoad],
        b: [i64; 4],
        pad: i64,
        road_pad: Option<i64>,
    ) -> bool {
        let [x0, y0, x1, y1] = b;
        rects
            .iter()
            .any(|r| x0 < r[2] + pad && x1 > r[0] - pad && y0 < r[3] + pad && y1 > r[1] - pad)
            || {
                // gap is room between buildings; roads keep at most the default 60 clear (a
                // block's street is exactly as wide as its road).
                let pad = road_pad.unwrap_or(pad.min(60));
                roads.iter().any(|r| {
                    if r.along {
                        let a = r.x - half(r.length);
                        y0 < r.y + 80 + pad
                            && y1 > r.y - 80 - pad
                            && x0 < a + r.length + pad
                            && x1 > a - pad
                    } else {
                        x0 < r.x + 80 + pad && x1 > r.x - 80 - pad
                    }
                })
            }
    }
    fn along(roads: &mut Vec<PlannedRoad>, kind: &str, mut x0: i64, mut x1: i64, y: i64) {
        if x1 - x0 < MAP_ALONG_MIN {
            let m = half(x0 + x1);
            x0 = m - half(MAP_ALONG_MIN);
            x1 = x0 + MAP_ALONG_MIN;
        }
        roads.push(PlannedRoad {
            kind: kind.into(),
            x: half(x0 + x1),
            y,
            length: x1 - x0,
            along: true,
        });
    }
    for e in &t.roads {
        let kind = e.kind.as_deref().unwrap_or("dirt");
        if e.along {
            let a = e.from.unwrap_or(0);
            let mut b = e.to.unwrap_or(l_map);
            if b <= a {
                b = a + 1;
            }
            let n = e.count.unwrap_or(if e.rows.is_empty() {
                1
            } else {
                e.rows.len() as i64
            });
            for i in 0..n.max(0) {
                if e.rows.is_empty() {
                    for _ in 0..30 {
                        let y = 120 + r.roll(481) - 1;
                        let clear = out.roads.iter().all(|o| {
                            !(o.along
                                && (o.y - y).abs() < 200
                                && a < o.x + half(o.length)
                                && b > o.x - half(o.length))
                        });
                        if clear {
                            along(&mut out.roads, kind, a, b, y);
                            break;
                        }
                    }
                } else {
                    let y = e.rows[(i as usize) % e.rows.len()];
                    along(&mut out.roads, kind, a, b, y);
                }
            }
        } else {
            let a = e.from.unwrap_or(700);
            let mut b = e.to.unwrap_or(l_map - 300);
            if b <= a {
                b = a + 1;
            }
            for _ in 0..e.count.unwrap_or(1).max(0) {
                for _ in 0..30 {
                    let x = a + r.roll(b - a + 1) - 1;
                    if out.roads.iter().all(|o| o.along || (o.x - x).abs() >= 300) {
                        out.roads.push(PlannedRoad::down(kind, x));
                        break;
                    }
                }
            }
        }
    }
    for e in &t.buildings {
        let kinds: Vec<(&str, i64, i64)> = e
            .object
            .names()
            .into_iter()
            .filter_map(|o| map_building(o).map(|(w, l, _)| (o, w, l)))
            .collect();
        if kinds.is_empty() {
            continue;
        }
        let count = e.count.unwrap_or(1);
        if count <= 0 {
            continue;
        }
        // The largest of them: a block's grid, and how far a row is kept.
        let w = kinds.iter().map(|k| k.1).max().unwrap_or(0);
        let l = kinds.iter().map(|k| k.2).max().unwrap_or(0);
        let pick = |r: &mut MapRng| -> (&str, i64, i64) {
            if kinds.len() == 1 {
                kinds[0]
            } else {
                kinds[(r.roll(kinds.len() as i64) - 1) as usize]
            }
        };
        let a = e.from.unwrap_or(700);
        let b = e.to.unwrap_or(l_map - 300);
        let gap = e.gap.unwrap_or(60);
        let vacant = e.vacant.unwrap_or(0);
        // A building, or at the vacant chance an empty lot in its place.
        let put = |rects: &mut Vec<[i64; 4]>,
                   out: &mut MapPlan,
                   r: &mut MapRng,
                   (object, w, l): (&str, i64, i64),
                   x0: i64,
                   y0: i64| {
            rects.push([x0, y0, x0 + w, y0 + l]);
            if vacant > 0 && r.roll(100) <= vacant {
                out.lots.push(PlannedSpot {
                    x: x0 + half(w),
                    y: y0 + half(l),
                    w,
                    l,
                });
            } else {
                out.buildings.push(PlannedBuilding {
                    object: object.to_string(),
                    x: x0 + half(w),
                    y: y0 + half(l),
                    w,
                    l,
                });
            }
        };
        match e.layout.as_deref().unwrap_or("scatter") {
            "rows" => {
                let ys: Vec<i64> = if e.rows.is_empty() {
                    vec![180, 540]
                } else {
                    e.rows.clone()
                };
                let mut cur = vec![a; ys.len()];
                for k in 0..count {
                    let i = (k as usize) % ys.len();
                    let o = pick(&mut r);
                    let (kw, kl) = (o.1, o.2);
                    let y0 = ys[i] - half(kl);
                    let mut done = false;
                    while cur[i] + kw <= b {
                        let x0 = cur[i];
                        if !hits(&rects, &out.roads, [x0, y0, x0 + kw, y0 + kl], 10, None) {
                            put(&mut rects, &mut out, &mut r, o, x0, y0);
                            cur[i] = x0 + kw + gap + r.roll(41) - 1;
                            done = true;
                            break;
                        }
                        cur[i] += 40;
                    }
                    if !done {
                        out.dropped += 1;
                    }
                }
            }
            "blocks" => {
                let street = e.street.as_deref().unwrap_or("cobble");
                let sw = e
                    .street_width
                    .unwrap_or(if street == "none" { 80 } else { 160 });
                let section = e.section.unwrap_or(1).max(1);
                let ys: Vec<i64> = if e.rows.is_empty() {
                    let n = ((640 + sw).div_euclid(l + sw)).max(1);
                    let top = 40 + half(640 - (n * l + (n - 1) * sw));
                    (0..n).map(|r| top + r * (l + sw) + half(l)).collect()
                } else {
                    e.rows.clone()
                };
                // Each building in the middle of its place across, and set toward the street
                // between its row and the next (the top row's to the bottom of its place, the
                // bottom row's to the top).
                let ytop = ys.iter().copied().min().unwrap_or(0);
                let ybot = ys.iter().copied().max().unwrap_or(0);
                // 10 kept clear of other buildings, or less with a smaller gap: 0 puts them
                // wall to wall.
                let clear = gap.clamp(0, 10);
                let (mut k, mut col, mut cur, mut last) = (0i64, 0i64, a, None);
                while k < count {
                    let x0 = cur;
                    if x0 + w > b {
                        break;
                    }
                    for y in &ys {
                        if k >= count {
                            break;
                        }
                        let o = pick(&mut r);
                        let (kw, kl) = (o.1, o.2);
                        let top = y - half(l);
                        let y0 = if ys.len() > 1 && *y == ytop {
                            top + l - kl
                        } else if ys.len() > 1 && *y == ybot {
                            top
                        } else {
                            y - half(kl)
                        };
                        let bx = x0 + half(w - kw);
                        if hits(
                            &rects,
                            &out.roads,
                            [bx, y0, bx + kw, y0 + kl],
                            clear,
                            Some(0),
                        ) {
                            out.dropped += 1;
                        } else {
                            put(&mut rects, &mut out, &mut r, o, bx, y0);
                        }
                        k += 1;
                    }
                    last = Some(x0 + w);
                    col += 1;
                    if col % section == 0 {
                        if k < count && street != "none" {
                            out.roads.push(PlannedRoad::down(street, x0 + w + half(sw)));
                        }
                        cur = x0 + w + sw;
                    } else {
                        cur = x0 + w + gap;
                    }
                }
                out.dropped += count - k;
                // Streets along the map between the rows of blocks, crossing those down it.
                if let (true, false, Some(last)) = (e.cross_streets, street == "none", last) {
                    let mut sorted = ys.clone();
                    sorted.sort();
                    for p in sorted.windows(2) {
                        let y = half(p[0] + p[1]);
                        let (mut x0, mut x1) = (a - half(sw), last + half(sw));
                        // It runs on to meet a road along the map at its height that ends or
                        // starts close by, when no building or lot stands between.
                        for rd in out.roads.iter().filter(|rd| rd.along && rd.y == y) {
                            let s = rd.x - half(rd.length);
                            let e = s + rd.length;
                            if e < x0
                                && x0 - e <= MAP_JOIN
                                && !hits(&rects, &[], [e, y - 80, x0, y + 80], 0, None)
                            {
                                x0 = e;
                            }
                            if s > x1
                                && s - x1 <= MAP_JOIN
                                && !hits(&rects, &[], [x1, y - 80, s, y + 80], 0, None)
                            {
                                x1 = s;
                            }
                        }
                        along(&mut out.roads, street, x0, x1, y);
                    }
                }
            }
            _ => {
                for _ in 0..count {
                    let mut done = false;
                    let o = pick(&mut r);
                    let (kw, kl) = (o.1, o.2);
                    for _ in 0..40 {
                        let cx = a + half(kw) + r.roll((b - a - kw + 1).max(1)) - 1;
                        let cy = 40 + half(kl) + r.roll((641 - kl).max(1)) - 1;
                        let (x0, y0) = (cx - half(kw), cy - half(kl));
                        if !hits(&rects, &out.roads, [x0, y0, x0 + kw, y0 + kl], gap, None) {
                            put(&mut rects, &mut out, &mut r, o, x0, y0);
                            done = true;
                            break;
                        }
                    }
                    if !done {
                        out.dropped += 1;
                    }
                }
            }
        }
    }
    if let Some(rt) = &t.rooftops {
        let chance = rt.chance.unwrap_or(50);
        for (i, b) in out.buildings.iter().enumerate() {
            let roof = map_building(&b.object).is_some_and(|f| f.2);
            if roof && (rt.on.is_empty() || rt.on.contains(&b.object)) && r.roll(100) <= chance {
                out.rooftops.push(i);
            }
        }
    }
    for a in out.roads.iter().filter(|a| a.along) {
        let x0 = a.x - half(a.length);
        for d in out.roads.iter().filter(|d| !d.along) {
            if d.x >= x0 && d.x <= x0 + a.length {
                out.crossings.push(PlannedSpot {
                    x: d.x,
                    y: a.y,
                    w: 0,
                    l: 0,
                });
            }
        }
    }
    out
}

// The check ----------------------------------------------------------------------------------

/// The seeds the check plans with, to warn of buildings that often do not fit.
const CHECK_SEEDS: [i64; 5] = [1, 2, 3, 4, 5];

fn is_image_file(v: &str) -> bool {
    let l = v.to_ascii_lowercase();
    vanilla::IMAGE_EXTS
        .iter()
        .any(|e| l.ends_with(&format!(".{e}")))
}

/// Every file a map type names (its sprites, objects' and rooftops' images), relative to the
/// mod folder.
pub fn map_type_files(t: &MapTypeDef) -> Vec<String> {
    let mut out: Vec<String> = t
        .sprites
        .values()
        .filter_map(|s| s.file())
        .map(|f| f.replace('\\', "/"))
        .collect();
    for o in &t.objects {
        for v in [&o.image, &o.destroyed].into_iter().flatten() {
            if is_image_file(v) {
                out.push(v.replace('\\', "/"));
            }
        }
    }
    if let Some(img) = t.rooftops.as_ref().and_then(|r| r.image.as_ref()) {
        if is_image_file(img) {
            out.push(img.replace('\\', "/"));
        }
    }
    out
}

/// One map type, checked; `at` names it in the messages and `exists` says whether a file is
/// in the mod. False when it has an error (it is left out).
pub fn check_map_type(
    at: &str,
    t: &MapTypeDef,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> bool {
    let before = diags.len();
    let err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
    };
    let warn = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::warning(m));
    };
    let length = t.length.unwrap_or(MAP_LENGTH);
    if let Some(l) = t.length {
        if l < MAP_LENGTH_RANGE.0 || l > MAP_LENGTH_RANGE.1 {
            err(
                diags,
                format!(
                    "{at}.length: {} to {} (the game's maps are {MAP_LENGTH}).",
                    MAP_LENGTH_RANGE.0, MAP_LENGTH_RANGE.1
                ),
            );
        }
    }
    if let Some(s) = &t.start {
        if vanilla::map_builder(s).is_none() {
            err(
                diags,
                format!(
                    "{at}.start: \"{s}\" is not one of the game's map builders ({}).",
                    vanilla::MAP_BUILDERS
                        .iter()
                        .map(|b| b.0)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
        }
    }
    if let Some(b) = &t.background {
        if !MAP_BACKGROUNDS.contains(&b.as_str()) {
            err(
                diags,
                format!(
                    "{at}.background: one of the game's backgrounds ({}); a new one is sprites.bg = \"<file>\".",
                    MAP_BACKGROUNDS.join(", ")
                ),
            );
        }
        if t.sprites.contains_key("bg") {
            warn(
                diags,
                format!("{at}.background: sprites.bg is drawn instead; background is left out."),
            );
        }
    }
    let _ = super::resolve_held_sprites(at, "the map", &t.sprites, diags);
    for (name, s) in &t.sprites {
        if let Some(f) = s.file() {
            let rel = f.replace('\\', "/");
            if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                err(
                    diags,
                    format!("{at}.sprites.{name}: there is no file {rel} in the mod."),
                );
            }
        }
    }
    // Scatter counts against what a map this long holds.
    let count = |what: &str, label: String, n: Option<i64>, diags: &mut Vec<_>| {
        let Some(n) = n else { return };
        if n < 0 {
            err(diags, format!("{label}: 0 or more."));
        } else if n > cap(what, length) {
            warn(
                diags,
                format!(
                    "{label}: {n} is more than a map {length} long holds; {} are put down.",
                    cap(what, length)
                ),
            );
        }
    };
    count("trees", format!("{at}.trees"), t.trees, diags);
    count("rocks", format!("{at}.rocks"), t.rocks, diags);
    count("hedges", format!("{at}.hedges"), t.hedges, diags);
    let g = &t.ground;
    count("spots", format!("{at}.ground.spots"), g.spots, diags);
    count("mud", format!("{at}.ground.mud"), g.mud, diags);
    count("leaves", format!("{at}.ground.leaves"), g.leaves, diags);
    count("flowers", format!("{at}.ground.flowers"), g.flowers, diags);
    count("plants", format!("{at}.ground.plants"), g.plants, diags);
    let in_map = |v: i64| (0..=length + 200).contains(&v);
    for (i, r) in t.roads.iter().enumerate() {
        let at = format!("{at}.roads[{i}]");
        if let Some(k) = &r.kind {
            if !MAP_ROADS.contains(&k.as_str()) {
                err(diags, format!("{at}.kind: {}.", MAP_ROADS.join(" or ")));
            }
        }
        if r.count.is_some_and(|c| !(0..=20).contains(&c)) {
            err(diags, format!("{at}.count: 0 to 20."));
        }
        for (k, v) in [("from", r.from), ("to", r.to)] {
            if v.is_some_and(|v| !in_map(v)) {
                err(
                    diags,
                    format!("{at}.{k}: on the map, 0 to {}.", length + 200),
                );
            }
        }
        if !r.rows.is_empty() && !r.along {
            warn(
                diags,
                format!("{at}.rows: is for a road along the map (along = true)."),
            );
        }
        for (j, y) in r.rows.iter().enumerate() {
            if !(80..=640).contains(y) {
                err(
                    diags,
                    format!("{at}.rows[{j}]: 80 to 640, so the road (160 wide) stays on the map."),
                );
            }
        }
    }
    let mut buildings = 0;
    for (i, b) in t.buildings.iter().enumerate() {
        let at = format!("{at}.buildings[{i}]");
        let names = b.object.names();
        let unknown: Vec<&str> = names
            .iter()
            .copied()
            .filter(|o| map_building(o).is_none())
            .collect();
        if names.is_empty() || !unknown.is_empty() {
            let what = if names.is_empty() {
                "an empty list".to_string()
            } else {
                unknown
                    .iter()
                    .map(|o| format!("\"{o}\""))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            err(
                diags,
                format!(
                    "{at}.object: {what} is not one of the buildings a map type lays out ({}).",
                    MAP_BUILDINGS
                        .iter()
                        .map(|b| b.0)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            );
            continue;
        }
        // The largest of them, as the plan keeps room.
        let w = names
            .iter()
            .filter_map(|o| map_building(o))
            .map(|f| f.0)
            .max()
            .unwrap_or(0);
        let l = names
            .iter()
            .filter_map(|o| map_building(o))
            .map(|f| f.1)
            .max()
            .unwrap_or(0);
        let layout = b.layout.as_deref().unwrap_or("scatter");
        if !MAP_LAYOUTS.contains(&layout) {
            err(
                diags,
                format!("{at}.layout: one of {}.", MAP_LAYOUTS.join(", ")),
            );
        }
        let n = b.count.unwrap_or(1);
        if n < 1 {
            err(diags, format!("{at}.count: at least 1."));
        }
        buildings += n.max(0);
        for (k, v) in [("from", b.from), ("to", b.to)] {
            if v.is_some_and(|v| !in_map(v)) {
                err(
                    diags,
                    format!("{at}.{k}: on the map, 0 to {}.", length + 200),
                );
            }
        }
        if b.from.unwrap_or(700) + w > b.to.unwrap_or(length - 300) {
            err(
                diags,
                format!(
                    "{at}: from and to leave less room than one {} ({w} wide).",
                    b.object.label()
                ),
            );
        }
        if b.gap.is_some_and(|g| g < 0) {
            err(diags, format!("{at}.gap: 0 or more."));
        }
        for (j, y) in b.rows.iter().enumerate() {
            if *y - l / 2 < 0 || *y + l / 2 > 720 {
                warn(
                    diags,
                    format!(
                        "{at}.rows[{j}]: a {} ({l} long) at y {y} runs off the map (0 to 720).",
                        b.object.label()
                    ),
                );
            }
        }
        if !b.rows.is_empty() && layout == "scatter" {
            warn(
                diags,
                format!("{at}.rows: is for rows and blocks; scatter is anywhere."),
            );
        }
        if let Some(s) = &b.street {
            if !["dirt", "cobble", "none"].contains(&s.as_str()) {
                err(diags, format!("{at}.street: dirt, cobble or none."));
            }
        }
        if (b.street.is_some() || b.street_width.is_some()) && layout != "blocks" {
            warn(diags, format!("{at}.street: is for blocks."));
        }
        if (b.cross_streets || b.section.is_some()) && layout != "blocks" {
            warn(
                diags,
                format!("{at}: cross_streets and section are for blocks."),
            );
        }
        if b.cross_streets && b.street.as_deref() == Some("none") {
            warn(
                diags,
                format!("{at}.cross_streets: there is no street (street = \"none\")."),
            );
        }
        if b.section.is_some_and(|n| n < 1) {
            err(diags, format!("{at}.section: at least 1."));
        }
        if b.vacant.is_some_and(|v| !(0..=100).contains(&v)) {
            err(diags, format!("{at}.vacant: 0 to 100."));
        }
        if let Some(sw) = b.street_width {
            let road = b.street.as_deref() != Some("none");
            if sw < 0 || (road && sw < 120) {
                err(
                    diags,
                    format!(
                        "{at}.street_width: at least 120 with a street between (its road is 90 wide), 0 or more without."
                    ),
                );
            }
        }
    }
    if buildings > 0 && buildings * 1000 / length > 12 {
        warn(
            diags,
            format!("{at}.buildings: {buildings} buildings are a lot for a map {length} long."),
        );
    }
    if let Some(rt) = &t.rooftops {
        let at = format!("{at}.rooftops");
        if rt.chance.is_some_and(|c| !(0..=100).contains(&c)) {
            err(diags, format!("{at}.chance: 0 to 100."));
        }
        for o in &rt.on {
            match map_building(o) {
                None => err(
                    diags,
                    format!("{at}.on: \"{o}\" is not one of the buildings a map type lays out."),
                ),
                Some((_, _, false)) => warn(
                    diags,
                    format!("{at}.on: a {o} has no roof; it gets no rooftop."),
                ),
                _ => {}
            }
        }
        // What stands there, checked as a place entry would be.
        let as_place = PlaceDef {
            object: Some(rt.object.clone().unwrap_or_else(|| {
                if rt.image.is_some() {
                    "prop"
                } else {
                    "sandBags"
                }
                .into()
            })),
            image: rt.image.clone(),
            size: rt.size,
            rotation: rt.rotation,
            cover: rt.cover.clone(),
            ..Default::default()
        };
        let _ = check_place_entry(&at, &as_place, PlaceOn::Map, diags);
        if rt
            .object
            .as_deref()
            .and_then(vanilla::game_object)
            .is_some_and(|g| g.list == "buildings")
        {
            err(
                diags,
                format!("{at}.object: a rooftop stands on a building; it can't be one."),
            );
        }
        if let Some(img) = rt.image.as_ref().filter(|i| is_image_file(i)) {
            let rel = img.replace('\\', "/");
            if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                err(
                    diags,
                    format!("{at}.image: there is no file {rel} in the mod."),
                );
            }
        }
        if let Some(RooftopBuff::Off(true)) = &rt.buff {
            err(
                diags,
                format!("{at}.buff: a buff's name, or false for none."),
            );
        }
        if rt.radius.is_some_and(|r| !r.is_finite() || r <= 0.0) {
            err(diags, format!("{at}.radius: more than 0."));
        }
    }
    let mut objects = 0i64;
    for (i, o) in t.objects.iter().enumerate() {
        let at = format!("{at}.objects[{i}]");
        if o.at.is_some() || o.r#where.is_some() || o.spread.is_some() || o.line {
            err(
                diags,
                format!("{at}: a map type scatters its objects; at, where, spread and line are for [map] place."),
            );
        }
        let _ = check_place_entry(&at, o, PlaceOn::Map, diags);
        if o.on_roads == Some(true) && t.roads.is_empty() {
            warn(
                diags,
                format!("{at}.on_roads: this map type has no roads; these objects are left out."),
            );
        }
        for v in [&o.image, &o.destroyed].into_iter().flatten() {
            if is_image_file(v) {
                let rel = v.replace('\\', "/");
                if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                    err(diags, format!("{at}: there is no file {rel} in the mod."));
                }
            }
        }
        objects += i64::from(o.count.unwrap_or(1));
    }
    if objects > cap("objects", length) {
        warn(
            diags,
            format!(
                "{at}.objects: {objects} objects are more than a map {length} long holds; {} are put down.",
                cap("objects", length)
            ),
        );
    }
    let ok = !diags[before..]
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    if ok && buildings > 0 {
        let worst = CHECK_SEEDS
            .iter()
            .map(|s| plan(t, *s, None).dropped)
            .max()
            .unwrap_or(0);
        if worst > 0 {
            warn(
                diags,
                format!(
                    "{at}.buildings: only {} of {buildings} fit on some maps; make the map longer, give them more room (from, to) or fewer.",
                    buildings - worst
                ),
            );
        }
    }
    ok
}

/// `[map_types]`, checked: the keys of the types without errors.
pub fn check_map_types(
    label: &str,
    types: &BTreeMap<String, MapTypeDef>,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) -> Vec<String> {
    let mut ok = Vec::new();
    for (key, t) in types {
        let at = format!("{label}.{key}");
        if !super::is_identifier(key) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: a key of letters, digits and _."
            )));
            continue;
        }
        if check_map_type(&at, t, exists, diags) {
            ok.push(key.clone());
        }
    }
    ok
}

/// `[map] types`, checked against the file's own `[map_types]` keys (`types`); a name with a
/// colon is another mod's.
pub fn check_map_picks(
    label: &str,
    picks: &[MapTypePick],
    types: &[String],
    diags: &mut Vec<ManifestDiagnostic>,
) {
    for (i, p) in picks.iter().enumerate() {
        let at = format!("{label}.types[{i}]");
        if p.r#type != "game" && !p.r#type.contains(':') && !types.contains(&p.r#type) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.type: \"{}\" is not a key of [map_types]; \"game\" is the game's own field, and another mod's map type is \"<mod id>:<key>\".",
                p.r#type
            )));
        }
        if p.weight.is_some_and(|w| !w.is_finite() || w < 0.0) {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}.weight: 0 or more."
            )));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ty(s: &str) -> MapTypeDef {
        toml::from_str(s).unwrap()
    }

    #[test]
    fn rng_is_park_miller() {
        let mut r = MapRng::new(1);
        // The minimal standard's sequence with 48271: 48271, 182605794, 1291394886 ...
        r.roll(i64::MAX);
        assert_eq!(r.0, 48271);
        r.roll(i64::MAX);
        assert_eq!(r.0, 182_605_794);
        r.roll(i64::MAX);
        assert_eq!(r.0, 1_291_394_886);
        assert_eq!(MapRng::new(0).0, 2_147_483_646);
    }

    #[test]
    fn plans_are_repeatable_and_keep_clear() {
        let t = ty(r#"
length = 9000
roads = [{ kind = "cobble", count = 2 }]
buildings = [
  { object = "smallHouse", count = 6, layout = "rows" },
  { object = "germanBuilding", count = 4, layout = "blocks", from = 5000, street = "dirt" },
  { object = "tent", count = 5 },
]
rooftops = { chance = 100 }
"#);
        let a = plan(&t, 7, None);
        assert_eq!(a, plan(&t, 7, None));
        assert_ne!(a, plan(&t, 8, None));
        assert_eq!(a.length, 9000);
        assert!(a.roads.len() >= 2, "{a:?}");
        // No two buildings overlap.
        for (i, p) in a.buildings.iter().enumerate() {
            for q in &a.buildings[i + 1..] {
                let apart =
                    (p.x - q.x).abs() * 2 >= p.w + q.w || (p.y - q.y).abs() * 2 >= p.l + q.l;
                assert!(apart, "{p:?} {q:?}");
            }
        }
        // Every building with a roof has a rooftop at chance 100.
        assert_eq!(a.rooftops.len(), a.buildings.len());
    }

    #[test]
    fn streets_cross_and_lots_stay_empty() {
        let t = ty(r#"
length = 9000
roads = [{ kind = "cobble", along = true, rows = [360], from = 0, to = 1500 }]
buildings = [
  { object = "smallHouse", count = 12, layout = "blocks", from = 2000, cross_streets = true, section = 2 },
  { object = "tinyHouse", count = 10, layout = "rows", from = 6000, vacant = 100 },
]
"#);
        let a = plan(&t, 3, None);
        // Two rows of houses (180 long, 160 between): a street between them, the length of
        // the blocks, and one down the map after every second column.
        let along: Vec<_> = a.roads.iter().filter(|r| r.along).collect();
        assert_eq!(along.len(), 2, "{:?}", a.roads);
        assert_eq!(along[0].y, 360);
        assert_eq!(along[0].length, 1500);
        let down = a.roads.iter().filter(|r| !r.along).count();
        assert_eq!(down, 2, "{:?}", a.roads);
        // Each street down the blocks crosses the one along them; the short one far off misses.
        assert_eq!(a.crossings.len(), 2, "{:?}", a.crossings);
        assert!(a.crossings.iter().all(|c| c.y == along[1].y));
        // No house stands on a street along the map.
        for b in &a.buildings {
            for r in &along {
                assert!(
                    (b.y - r.y).abs() * 2 >= b.l + 160 || (b.x - r.x).abs() * 2 >= b.w + r.length,
                    "{b:?} {r:?}"
                );
            }
        }
        // vacant = 100: every place of the second entry is an empty lot.
        assert_eq!(a.lots.len(), 10);
        assert!(a.buildings.iter().all(|b| b.object == "smallHouse"));
        // A road along the map shorter than its image is drawn the image's length.
        let short = ty(
            "roads = [{ along = true, rows = [200], from = 1000, to = 1100 }]
",
        );
        assert_eq!(plan(&short, 1, None).roads[0].length, MAP_ALONG_MIN);
        // A street between blocks runs on to meet a road along the map at its height.
        let joined = ty(r#"
length = 9000
roads = [{ along = true, rows = [360], from = 0, to = 2000 }, { along = true, rows = [360], from = 4300, to = 8000 }]
buildings = [{ object = "smallHouse", count = 8, layout = "blocks", from = 2200, to = 5400, cross_streets = true }]
"#);
        let j = plan(&joined, 1, None);
        let street = j.roads.iter().rfind(|r| r.along).unwrap();
        assert_eq!(street.x - half(street.length), 2000, "{:?}", j.roads);
        assert_eq!(
            street.x - half(street.length) + street.length,
            4300,
            "{:?}",
            j.roads
        );
        // gap is room between buildings: a wide one still lets them stand beside a road.
        let wide = ty(r#"length = 6000
roads = [{ along = true, rows = [360] }]
buildings = [{ object = "tinyHouse", count = 4, gap = 400 }]
"#);
        assert_eq!(plan(&wide, 1, None).dropped, 0);
    }

    #[test]
    fn blocks_with_no_gap_stand_wall_to_wall() {
        let grid = |gap: i64| {
            ty(&format!(
                r#"buildings = [{{ object = "workshop", count = 9, layout = "blocks", rows = [90, 270, 450], from = 300, to = 1080, section = 3, gap = {gap}, street = "none" }}]"#
            ))
        };
        let a = plan(&grid(0), 1, None);
        assert_eq!(a.dropped, 0, "{a:?}");
        let mut at: Vec<_> = a.buildings.iter().map(|b| (b.x, b.y)).collect();
        at.sort();
        let want: Vec<_> = [430, 690, 950]
            .into_iter()
            .flat_map(|x| [90, 270, 450].map(|y| (x, y)))
            .collect();
        assert_eq!(at, want, "260 by 180 each, touching across and along");
        // gap = 10: 10 kept clear, so the middle row (touching both others) is left out, and the
        // third column no longer fits before `to`: 3 + 2 dropped.
        assert_eq!(plan(&grid(10), 1, None).dropped, 5);
    }

    #[test]
    fn the_check_names_what_is_wrong() {
        let t = ty(r#"
length = 100
start = "moon"
background = "sky"
trees = 100000
roads = [{ along = true, rows = [700] }]
buildings = [{ object = "castle" }, { object = "barn", layout = "zigzag" }, { object = "barn", vacant = 150, section = 0, layout = "blocks" }]
rooftops = { chance = 200, on = ["ruins"] }
objects = [{ object = "car", at = "start" }]
"#);
        let mut d = Vec::new();
        assert!(!check_map_type("map_types.x", &t, &|_| true, &mut d));
        let all: Vec<String> = d.iter().map(|d| d.message.clone()).collect();
        for want in [
            "map_types.x.length: 3000 to 40000",
            "map_types.x.start: \"moon\"",
            "map_types.x.background:",
            "map_types.x.trees: 100000 is more than",
            "buildings[0].object: \"castle\"",
            "buildings[1].layout:",
            "rooftops.chance: 0 to 100",
            "roads[0].rows[0]: 80 to 640",
            "buildings[2].vacant: 0 to 100",
            "buildings[2].section: at least 1",
            "rooftops.on: a ruins has no roof",
            "objects[0]: a map type scatters",
        ] {
            assert!(all.iter().any(|m| m.contains(want)), "{want}: {all:?}");
        }
        let good = ty("buildings = [{ object = \"church\", count = 2 }]\n");
        let mut d = Vec::new();
        assert!(check_map_type("m", &good, &|_| true, &mut d), "{d:?}");
        // Too many to fit.
        let full = ty("length = 3000\nbuildings = [{ object = \"manor\", count = 9 }]\n");
        let mut d = Vec::new();
        check_map_type("m", &full, &|_| true, &mut d);
        assert!(
            d.iter().any(|d| d.message.contains("fit on some maps")),
            "{d:?}"
        );
    }

    #[test]
    fn picks_name_a_type() {
        let mut d = Vec::new();
        let picks: Vec<MapTypePick> = vec![
            MapTypePick {
                r#type: "alleys".into(),
                weight: Some(2.0),
            },
            MapTypePick {
                r#type: "game".into(),
                weight: None,
            },
            MapTypePick {
                r#type: "other:fields".into(),
                weight: None,
            },
            MapTypePick {
                r#type: "nope".into(),
                weight: Some(-1.0),
            },
        ];
        check_map_picks("map", &picks, &["alleys".into()], &mut d);
        assert_eq!(d.len(), 2, "{d:?}");
    }
}
