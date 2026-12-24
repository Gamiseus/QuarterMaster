//! `[map_types.<id>]`: kinds of battle map built from the game's own pieces (ground spots and
//! mud, roads, buildings in a layout, rooftops, trees, rocks, hedges, objects), and the plan
//! that says where the roads, buildings and rooftops go. The plan is the same, number for
//! number, as `maps_runtime.lua`'s `QM.Maps.plan`: the Mod Engine draws its preview from this
//! one and the game builds from that one, from the same seed.

use super::ground::{MapAreaDef, MapGarrison, MapObjective, MapSpawns, MapZone};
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
    ("magdeburgHouse", 240, 200, true),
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

/// The kinds of road: the game's dirt road, cobbled road and railway.
pub const MAP_ROADS: &[&str] = &["dirt", "cobble", "rail"];

/// The game's backgrounds (the image drawn under the whole map).
pub const MAP_BACKGROUNDS: &[&str] = &[
    "bg",
    "mudBg",
    "bgSnow",
    "bgCologne",
    "bgMagdeburg",
    "bgBrest",
    "bgBrestActual",
];

/// The game's map length (`player.endLine`).
pub const MAP_LENGTH: i64 = 12600;

/// The shortest and longest map a type may ask for.
pub const MAP_LENGTH_RANGE: (i64, i64) = (3000, 65535);
/// The game's maps are 720 high; a map type may be taller, up to the byte limit, for a mod
/// that moves the camera and the interface down the map.
pub const MAP_HEIGHT: i64 = 720;
pub const MAP_HEIGHT_RANGE: (i64, i64) = (720, 65535);

/// A map type's height: its own (720 to 65535), else the game's.
pub fn height_of(t: &MapTypeDef) -> i64 {
    t.height
        .unwrap_or(MAP_HEIGHT)
        .clamp(MAP_HEIGHT_RANGE.0, MAP_HEIGHT_RANGE.1)
}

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

/// For a 720-high strip; a taller map holds more in proportion.
fn cap(what: &str, length: i64, height: i64) -> i64 {
    let per = MAP_CAPS
        .iter()
        .find(|c| c.0 == what)
        .map(|c| c.1)
        .unwrap_or(0);
    per * length * height / (1000 * MAP_HEIGHT)
}

/// One map type as written.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapTypeDef {
    /// Its name in the Mod Engine and messages (its key unless set).
    pub name: Option<String>,
    /// The map's length in game pixels (the game's: 12600); a Campaign battle's own modifier
    /// still stretches it.
    pub length: Option<i64>,
    /// The map's height in game pixels (the game's: 720); a battle uses more of it with
    /// `tall_maps`.
    pub height: Option<i64>,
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
    /// Groups of objects, trees, rocks and decals put down by rules, after the keys above.
    #[serde(default)]
    pub groups: BTreeMap<String, MapGroupDef>,
    /// Pieces put down where given, before the groups (which keep off them).
    #[serde(default)]
    pub fixed: Vec<MapFixed>,
    /// Areas drawn on the map: boxes and circles, with what they do in battle.
    #[serde(default)]
    pub areas: Vec<MapAreaDef>,
}

/// A range: `{ average, min, max }`, or one number (the average).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapSpan {
    One(f64),
    Range {
        #[serde(default)]
        average: Option<f64>,
        #[serde(default)]
        min: Option<f64>,
        #[serde(default)]
        max: Option<f64>,
    },
}

/// `{ min, max }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapMinMax {
    pub min: Option<f64>,
    pub max: Option<f64>,
}

/// Where on the map a group may go: x from the map's start, y from its top.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapArea {
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
}

/// A near-rule: toward (weight above 0) or away from (below 0) another group of the map type,
/// or the map's roads, buildings, objects, trees or rocks.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapNear {
    pub group: String,
    pub weight: Option<f64>,
    pub range: Option<f64>,
}

/// A group's rotation: `"random"`, degrees, or `{ face = "<group>" }`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapRotation {
    Degrees(f64),
    Word(String),
    Face { face: String },
}

/// `overlap`: true, or the kinds a group's members may meet.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapOverlap {
    All(bool),
    Kinds(Vec<String>),
}

/// A count of children for each parent: one number, or `{ min, max }`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapPerParent {
    One(i64),
    Range { min: Option<i64>, max: Option<i64> },
}

/// Density from noise: patches `size` across, none below `threshold` (0 to 1).
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapNoise {
    pub size: Option<f64>,
    pub threshold: Option<f64>,
    pub weight: Option<f64>,
}

/// Clumps: `count` centres, members within `radius` of one.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapClumps {
    pub count: Option<i64>,
    pub radius: Option<f64>,
}

/// One member of a group: a game object, a tree or rock of the game's, or an image.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapMember {
    /// Its name for rules and buffs (`"<mod id>:<id>"` in `held_by.objects`); its place unless set.
    pub id: Option<String>,
    pub object: Option<String>,
    pub tree: Option<i64>,
    pub rock: Option<i64>,
    /// A file in the mod, or a game image's name.
    pub image: Option<String>,
    /// What an image is: `"object"` (the default), `"tree"` or `"decal"`.
    #[serde(rename = "as")]
    pub as_: Option<String>,
    pub weight: Option<f64>,
    pub cover: Option<super::PlaceCover>,
    pub destroyed: Option<String>,
    pub rotation: Option<f64>,
    pub size: Option<f64>,
    pub side: Option<String>,
    /// A tree's reach for sight, in pixels (the game's for its type unless set).
    pub radius: Option<f64>,
    pub r#where: Option<super::campaign::Where>,
    /// A child's member: only round parents of these member ids.
    pub parents: Option<Vec<String>>,
    /// Buffs held by this member's pieces only.
    #[serde(default)]
    pub buffs: Vec<String>,
    /// Pieces put down together at their offsets, turned as one, in place of one piece.
    pub prefab: Option<Vec<MapPrefabPiece>>,
    /// Put down destroyed or burnt by chance, over its group's state.
    pub state: Option<MapState>,
    /// What it sets off when destroyed in battle.
    pub on_destroyed: Option<MapOnDestroyed>,
    /// The light it gives at night, as a fire of that size.
    pub light: Option<MapLight>,
    /// Where it draws: ground, flat, standing or over (its kind's unless given).
    pub layer: Option<String>,
    /// A ground picture repeated over this size.
    pub tile: Option<MapTile>,
    /// A ground picture's edges faded: over this many pixels, or "round".
    pub blend: Option<MapBlend>,
    /// Other looks, one picked as each piece goes down.
    #[serde(default)]
    pub looks: Vec<MapLook>,
    /// What each piece starts with the battle (`ground`), also listed by `QM.Maps.with`.
    pub spawns: Option<MapSpawns>,
    pub garrison: Option<MapGarrison>,
    pub zone: Option<MapZone>,
    pub objective: Option<MapObjective>,
}

/// `on_destroyed = { explosion, fire, spawn, buff }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapOnDestroyed {
    pub explosion: Option<String>,
    pub fire: Option<f64>,
    pub spawn: Option<String>,
    pub buff: Option<String>,
}

/// `tile = { width, height }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapTile {
    pub width: Option<f64>,
    pub height: Option<f64>,
}

/// `blend = <pixels>` or `"round"`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapBlend {
    Pixels(f64),
    Kind(String),
}

/// A fixed placement: a member (or a prefab) at `x`, `y`, turned `rotation`, at `scale`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
pub struct MapFixed {
    pub x: f64,
    pub y: f64,
    pub rotation: Option<f64>,
    pub scale: Option<f64>,
    /// A slot filled by one of this group's members, by their weights, in place of a piece of its own.
    pub group: Option<String>,
    /// The chance in 100 that it goes down.
    pub chance: Option<f64>,
    /// Moved up to this many pixels from x, y.
    pub spread: Option<f64>,
    /// Turned up to this many degrees either way.
    pub rotation_jitter: Option<f64>,
    /// A set the editor files it under; nothing in the game reads it.
    pub set: Option<String>,
    /// Its name, for links.
    pub name: Option<String>,
    pub link: Option<MapLink>,
    #[serde(flatten)]
    pub member: MapMember,
}

/// `link = { to, side, gap, offset, rotation, pick }`: put beside another placement's piece.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLink {
    pub to: String,
    pub side: Option<String>,
    pub gap: Option<f64>,
    pub offset: Option<f64>,
    pub rotation: Option<f64>,
    pub pick: Option<String>,
}

pub const MAP_LINK_SIDES: &[&str] = &["right", "left", "above", "below"];
pub const MAP_LINK_PICKS: &[&str] = &["any", "same", "different"];

/// A member's other look: `{ image, destroyed, where, snow, factions, weight }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLook {
    pub image: String,
    pub destroyed: Option<String>,
    pub r#where: Option<super::campaign::Where>,
    pub snow: Option<bool>,
    #[serde(default)]
    pub factions: Vec<String>,
    pub weight: Option<f64>,
}

/// `light = { size }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLight {
    pub size: f64,
}

/// `state = { destroyed, burnt, rubble }`: chances in 100, and a group put round the destroyed.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapState {
    pub destroyed: Option<f64>,
    pub burnt: Option<f64>,
    pub rubble: Option<MapRubble>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapRubble {
    pub group: String,
    pub radius: Option<f64>,
}

/// `shelling = { radius, destroyed, scorch }`: round each of the group's holes.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapShelling {
    pub radius: Option<f64>,
    pub destroyed: Option<f64>,
    pub scorch: Option<f64>,
}

/// One piece of a prefab: what a member is, at `dx`, `dy` from the prefab's spot.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapPrefabPiece {
    pub object: Option<String>,
    pub tree: Option<i64>,
    pub rock: Option<i64>,
    pub image: Option<String>,
    #[serde(rename = "as")]
    pub as_: Option<String>,
    pub dx: Option<f64>,
    pub dy: Option<f64>,
    pub rotation: Option<f64>,
    pub size: Option<f64>,
    pub cover: Option<super::PlaceCover>,
    pub destroyed: Option<String>,
    pub side: Option<String>,
}

/// `[map_types.<id>.groups.<name>]`: members put down by rules.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapGroupDef {
    #[serde(default)]
    pub members: Vec<MapMember>,
    pub count: Option<i64>,
    /// The chance in 100 that the group is on a map at all, rolled for each seed.
    pub chance: Option<f64>,
    /// The chance in 100 that each of its places is left empty.
    pub vacant: Option<f64>,
    /// A rooftop on its buildings that have a roof, as the map type's rooftops.
    pub rooftops: Option<MapRooftops>,
    /// Per 1000 of the map's length.
    pub density: Option<f64>,
    pub area: Option<MapArea>,
    pub spacing: Option<MapSpan>,
    pub scale: Option<MapSpan>,
    pub rotation: Option<MapRotation>,
    pub rotation_jitter: Option<f64>,
    pub edge_distance: Option<MapMinMax>,
    pub end_distance: Option<MapMinMax>,
    pub edge_weight: Option<f64>,
    pub centre_weight: Option<f64>,
    pub start_weight: Option<f64>,
    pub end_weight: Option<f64>,
    pub middle_weight: Option<f64>,
    pub falloff: Option<String>,
    pub keep_start_clear: Option<f64>,
    #[serde(default)]
    pub near: Vec<MapNear>,
    pub noise: Option<MapNoise>,
    pub clumps: Option<MapClumps>,
    pub overlap: Option<MapOverlap>,
    pub pad: Option<f64>,
    pub priority: Option<f64>,
    pub r#where: Option<super::campaign::Where>,
    #[serde(default)]
    pub buffs: Vec<String>,
    pub per_parent: Option<MapPerParent>,
    pub parent_distance: Option<MapMinMax>,
    pub on_parent: Option<bool>,
    #[serde(default)]
    pub children: BTreeMap<String, MapGroupDef>,
    /// Each member leaves an area of this kind, with buffs held by whoever is inside it.
    pub mark: Option<MapMark>,
    /// `"across"` (top to bottom) or `"along"` (start to far end): lines laid from pieces.
    pub span: Option<String>,
    pub span_by: Option<String>,
    pub span_from: Option<String>,
    pub span_bounds: Option<String>,
    pub span_fit: Option<String>,
    pub pieces: Option<MapPieces>,
    /// A span that is a road of the game's: true (dirt) or one of [`MAP_ROADS`].
    pub road: Option<MapRoadKind>,
    pub width: Option<f64>,
    /// The member put where this road span meets another: one for every shape, or one each.
    pub junction: Option<MapJunction>,
    /// Crossings closer than this along the road are one junction (200).
    pub junction_spacing: Option<f64>,
    /// A square this wide kept clear round each junction.
    pub junction_clear: Option<f64>,
    /// How much the line wanders, 0 (straight) to 10.
    pub curve: Option<f64>,
    /// Where the line starts: a distance along its run, or a span group it starts at.
    pub span_start: Option<MapSpanEnd>,
    /// Where the line ends: a distance along its run, or a span group it ends at.
    pub span_end: Option<MapSpanEnd>,
    /// Members set along a span group's sides.
    pub along: Option<MapAlong>,
    /// A line of pieces round each member of another group.
    pub line: Option<MapLine>,
    /// A span that is a river: water along it, bridges or fords where roads cross.
    pub river: Option<bool>,
    /// The member put where a road crosses this river span.
    pub bridge: Option<String>,
    /// The chance in 100 that a crossing is a ford (no bridge; the water stays).
    pub ford_chance: Option<f64>,
    /// Its members put down destroyed or burnt by chance; rubble round the destroyed.
    pub state: Option<MapState>,
    /// Shell holes: round each, what stands destroyed or scorched by chance.
    pub shelling: Option<MapShelling>,
    /// Hills: high ground round each piece, slopes that slow those walking up.
    pub hill: Option<MapHill>,
    /// A child group's rules for parents of one member, by that member's id.
    #[serde(default)]
    pub by_parent: BTreeMap<String, MapByParent>,
    /// A shape the group is held to, as the area holds it.
    pub shape: Option<MapShape>,
    /// Spots from a grid or rows, in place of scattered ones.
    pub pattern: Option<MapPattern>,
    /// A painted picture over the area: its brightness is the density.
    pub mask: Option<String>,
}

/// `by_parent = { "<member id>" = { on_parent, parent_distance, per_parent, pattern, ... } }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapByParent {
    pub on_parent: Option<bool>,
    pub parent_distance: Option<MapMinMax>,
    pub per_parent: Option<MapPerParent>,
    pub pattern: Option<String>,
    pub pattern_radius: Option<f64>,
    pub pattern_count: Option<i64>,
    #[serde(default)]
    pub members: Vec<String>,
}

/// `shape = { kind, ... }`: rect, ellipse, polygon, blob or band.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapShape {
    pub kind: String,
    pub x0: Option<f64>,
    pub y0: Option<f64>,
    pub x1: Option<f64>,
    pub y1: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub rx: Option<f64>,
    pub ry: Option<f64>,
    pub radius: Option<f64>,
    pub roughness: Option<f64>,
    #[serde(default)]
    pub points: Vec<[f64; 2]>,
    pub group: Option<String>,
    pub width: Option<f64>,
}

/// `pattern = { kind, spacing = [dx, dy], jitter, angle }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapPattern {
    pub kind: String,
    pub spacing: Option<MapPatternSpacing>,
    pub jitter: Option<f64>,
    pub angle: Option<f64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapPatternSpacing {
    One(f64),
    Two([f64; 2]),
}

/// `hill = { radius, crest, buff }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapHill {
    pub radius: Option<f64>,
    pub crest: Option<f64>,
    pub buff: Option<String>,
    /// Its crest blocks sight across it for those not on it.
    pub ridge: Option<bool>,
}

/// `line = { around, pad, pieces, tower_every, gap, joins, piece_length }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLine {
    pub around: Option<String>,
    /// Along a shape's edge (rect, ellipse, polygon), in place of round a group.
    pub shape: Option<MapShape>,
    pub pad: Option<f64>,
    pub pieces: Option<MapLinePieces>,
    pub tower_every: Option<i64>,
    pub gap: Option<f64>,
    #[serde(default)]
    pub joins: Vec<String>,
    pub piece_length: Option<f64>,
}

/// A line's pieces by member id.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapLinePieces {
    pub straight: Option<String>,
    pub corner: Option<String>,
    pub tower: Option<String>,
    pub gate: Option<String>,
    pub ending: Option<String>,
}

/// `fill = "one" | "fill" | <n>`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapFill {
    Rows(i64),
    Kind(String),
}

/// `no_room = "<how>"` or a list of them.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapNoRoom {
    One(String),
    Many(Vec<String>),
}

/// A span's pieces by member id: the first, the ones between, the last.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapPieces {
    pub start: Option<String>,
    pub middle: Option<String>,
    pub ending: Option<String>,
    /// Laid over each bend of more than 8 degrees.
    pub bend: Option<String>,
}

/// `junction = "<id>"`, or `{ cross, t, l }`: the piece where roads cross, where one ends at
/// the other, and where both end.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapJunction {
    One(String),
    Shapes(MapJunctionShapes),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapJunctionShapes {
    pub cross: Option<String>,
    pub t: Option<String>,
    pub l: Option<String>,
}

/// `span_start` / `span_end`: a distance along the line's run, or a span group's name.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapSpanEnd {
    At(f64),
    Group(String),
}

/// `road = true | "dirt" | "cobble" | "rail"`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum MapRoadKind {
    Yes(bool),
    Kind(String),
}

/// `along = { group, side, setback, gap }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapAlong {
    pub group: String,
    pub side: Option<String>,
    pub setback: Option<MapMinMax>,
    pub gap: Option<f64>,
    pub fill: Option<MapFill>,
    pub align: Option<String>,
    pub no_room: Option<MapNoRoom>,
    pub shift_max: Option<f64>,
}

/// `mark = { kind, radius, effects, obstacle, margin }`: an area round each member (its box
/// unless radius is given), listed for Lua by kind; effects are buffs held by the soldiers
/// inside one; with `obstacle` it also goes on `QM.Obstacles`, `margin` px kept clear round it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapMark {
    pub kind: Option<String>,
    pub radius: Option<f64>,
    #[serde(default)]
    pub effects: Vec<String>,
    pub obstacle: Option<bool>,
    pub margin: Option<f64>,
}

/// The kinds a group's `overlap` names.
/// Above about this many pieces a map type's groups lay, the check notes that every piece is
/// kept in the save.
pub const MAP_GROUP_PIECES_WARN: f64 = 4000.0;

pub const MAP_OVERLAP_KINDS: &[&str] = &["road", "building", "object", "tree", "rock", "water"];

/// Names a near-rule knows without a group of that name: the map's own pieces.
pub const MAP_NEAR_KINDS: &[&str] = &["roads", "buildings", "objects", "trees", "rocks"];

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
    /// The chance in 100 that a building's place is left an empty lot.
    pub vacant: Option<i64>,
}

/// Rooftops: a spot on a building with a roof where whoever stands holds the high ground.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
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

/// A road: its middle and length. One down the map (the game's) is at half the map's height and
/// as long as it is high (y 360 and 720 long on the game's maps).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PlannedRoad {
    pub kind: String,
    pub x: i64,
    pub y: i64,
    pub length: i64,
    pub along: bool,
}

impl PlannedRoad {
    fn down(kind: &str, x: i64, h: i64) -> Self {
        PlannedRoad {
            kind: kind.into(),
            x,
            y: half(h),
            length: h,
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
    let h_map = height_of(t);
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
                        let y = 120 + r.roll(h_map - 239) - 1;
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
                        out.roads.push(PlannedRoad::down(kind, x, h_map));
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
                    vec![half(half(h_map)), h_map - half(half(h_map))]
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
                    let n = ((h_map - 80 + sw).div_euclid(l + sw)).max(1);
                    let top = 40 + half(h_map - 80 - (n * l + (n - 1) * sw));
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
                            out.roads
                                .push(PlannedRoad::down(street, x0 + w + half(sw), h_map));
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
                        let cy = 40 + half(kl) + r.roll((h_map - 79 - kl).max(1)) - 1;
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

/// Whether `v` names an image file (by its extension), not a game image's name.
pub fn is_image_file(v: &str) -> bool {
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
    fn group_files(groups: &BTreeMap<String, MapGroupDef>, out: &mut Vec<String>) {
        for g in groups.values() {
            for m in &g.members {
                for v in [&m.image, &m.destroyed].into_iter().flatten() {
                    if is_image_file(v) {
                        out.push(v.replace('\\', "/"));
                    }
                }
                for piece in m.prefab.iter().flatten() {
                    for v in [&piece.image, &piece.destroyed].into_iter().flatten() {
                        if is_image_file(v) {
                            out.push(v.replace('\\', "/"));
                        }
                    }
                }
                for lk in &m.looks {
                    for v in std::iter::once(&lk.image).chain(lk.destroyed.as_ref()) {
                        if is_image_file(v) {
                            out.push(v.replace('\\', "/"));
                        }
                    }
                }
            }
            if let Some(m) = &g.mask {
                if is_image_file(m) {
                    out.push(m.replace('\\', "/"));
                }
            }
            if let Some(img) = g.rooftops.as_ref().and_then(|r| r.image.as_ref()) {
                if is_image_file(img) {
                    out.push(img.replace('\\', "/"));
                }
            }
            group_files(&g.children, out);
        }
    }
    group_files(&t.groups, &mut out);
    let fixed = MapGroupDef {
        members: t.fixed.iter().map(|f| f.member.clone()).collect(),
        ..MapGroupDef::default()
    };
    group_files(
        &[("fixed".to_string(), fixed)].into_iter().collect(),
        &mut out,
    );
    out
}

/// The groups a member names for its rubble or spawns when destroyed: placed round destroyed
/// pieces, as children are.
fn member_wrecks<'a>(m: &'a MapMember, out: &mut Vec<&'a str>) {
    out.extend(
        (m.state.as_ref())
            .and_then(|s| s.rubble.as_ref())
            .map(|r| r.group.as_str()),
    );
    out.extend(m.on_destroyed.as_ref().and_then(|od| od.spawn.as_deref()));
}

fn round_wrecks<'a>(groups: &'a BTreeMap<String, MapGroupDef>, out: &mut Vec<&'a str>) {
    for g in groups.values() {
        out.extend(
            (g.state.as_ref())
                .and_then(|s| s.rubble.as_ref())
                .map(|r| r.group.as_str()),
        );
        for m in &g.members {
            member_wrecks(m, out);
        }
        round_wrecks(&g.children, out);
    }
}

/// Members of a group along a line that can't stand there. The map type still loads: they are
/// put down as crates.
fn check_along_members(
    at: &str,
    groups: &BTreeMap<String, MapGroupDef>,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    for (name, g) in groups {
        let at = format!("{at}.{name}");
        for (i, m) in g.members.iter().enumerate() {
            let flat = matches!(m.layer.as_deref(), Some("ground" | "flat" | "over"))
                || (m.layer.is_none()
                    && matches!(m.as_.as_deref(), Some("tree" | "decal" | "ground")));
            if g.along.is_some()
                && (m.tree.is_some() || m.rock.is_some() || m.prefab.is_some() || flat)
            {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.members[{i}]: only an object, or an image that stands as one, goes along a line. Put a tree, a rock, a decal or a prefab in a group of its own, with near to keep it by the line."
                )));
            }
        }
        check_along_members(&format!("{at}.children"), &g.children, diags);
    }
}

/// A map type's groups, checked: names, members, numbers and the groups near-rules name.
#[allow(clippy::too_many_arguments)]
fn check_groups(
    at: &str,
    groups: &BTreeMap<String, MapGroupDef>,
    names: &[String],
    exists: &dyn Fn(&str) -> bool,
    child: bool,
    depth: usize,
    height: f64,
    round_wrecks: &[&str],
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
    };
    let warn = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::warning(m));
    };
    for (name, g) in groups {
        let at = format!("{at}.{name}");
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            err(
                diags,
                format!("{at}: a group's name is letters, digits and _."),
            );
        }
        // A road or river span, and shelling, have the game's piece unless given members.
        let default_piece = (g.span.is_some() && (g.road.is_some() || g.river == Some(true)))
            || g.shelling.is_some()
            || g.hill.is_some();
        if g.members.is_empty() && !default_piece {
            err(
                diags,
                format!("{at}.members: give at least one member (an object, tree, rock or image)."),
            );
        }
        let mut ids = Vec::new();
        for (i, m) in g.members.iter().enumerate() {
            let mat = format!("{at}.members[{i}]");
            let given = [m.object.is_some(), m.tree.is_some(), m.rock.is_some()]
                .iter()
                .filter(|b| **b)
                .count();
            if given > 1 {
                err(diags, format!("{mat}: one of object, tree or rock."));
            }
            if let Some(pieces) = &m.prefab {
                if given > 0 || m.image.is_some() {
                    err(diags, format!("{mat}: a prefab's pieces are its objects, trees, rocks and images; give them there."));
                }
                if pieces.is_empty() {
                    err(diags, format!("{mat}.prefab: give at least one piece."));
                }
                for (j, piece) in pieces.iter().enumerate() {
                    let pat = format!("{mat}.prefab[{j}]");
                    let n = [
                        piece.object.is_some(),
                        piece.tree.is_some(),
                        piece.rock.is_some(),
                        piece.image.is_some(),
                    ]
                    .iter()
                    .filter(|b| **b)
                    .count();
                    if n != 1 {
                        err(diags, format!("{pat}: one of object, tree, rock or image."));
                    }
                    if let Some(o) = &piece.object {
                        if vanilla::game_object(o).is_none() {
                            err(
                                diags,
                                format!(
                                    "{pat}.object: \"{o}\" is not one of the game's map objects."
                                ),
                            );
                        }
                    }
                    if piece.tree.is_some_and(|t| !(1..=10).contains(&t)) {
                        err(diags, format!("{pat}.tree: 1 to 10."));
                    }
                    if piece.rock.is_some_and(|t| !(1..=5).contains(&t)) {
                        err(diags, format!("{pat}.rock: 1 to 5."));
                    }
                    if let Some(a) = &piece.as_ {
                        if !["object", "tree", "decal"].contains(&a.as_str()) {
                            err(
                                diags,
                                format!("{pat}.as: \"{a}\" is object, tree or decal."),
                            );
                        }
                    }
                    for v in [&piece.image, &piece.destroyed].into_iter().flatten() {
                        if is_image_file(v) {
                            let rel = v.replace('\\', "/");
                            if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                                err(diags, format!("{pat}: there is no file {rel} in the mod."));
                            }
                        }
                    }
                }
            } else if given == 0 && m.image.is_none() {
                err(
                    diags,
                    format!(
                        "{mat}: give an object, a tree (1 to 10), a rock (1 to 5) or an image."
                    ),
                );
            }
            if let Some(o) = &m.object {
                if vanilla::game_object(o).is_none() {
                    err(
                        diags,
                        format!("{mat}.object: \"{o}\" is not one of the game's map objects."),
                    );
                }
            }
            if let Some(n) = m.tree {
                if !(1..=10).contains(&n) {
                    err(
                        diags,
                        format!("{mat}.tree: {n} is not one of the game's trees; 1 to 10."),
                    );
                }
            }
            if let Some(n) = m.rock {
                if !(1..=5).contains(&n) {
                    err(
                        diags,
                        format!("{mat}.rock: {n} is not one of the game's rocks; 1 to 5."),
                    );
                }
            }
            if let Some(a) = &m.as_ {
                if !["object", "tree", "decal", "ground"].contains(&a.as_str()) {
                    err(
                        diags,
                        format!("{mat}.as: \"{a}\" is object, tree, decal or ground."),
                    );
                }
                if m.image.is_none() {
                    warn(
                        diags,
                        format!("{mat}.as: only an image member is drawn as something else."),
                    );
                }
            }
            if m.weight.is_some_and(|w| !(0.0..=1000.0).contains(&w)) {
                err(diags, format!("{mat}.weight: 0 to 1000."));
            }
            super::ground::check_carried(
                &mat,
                m.zone.as_ref(),
                m.spawns.as_ref(),
                m.garrison.as_ref(),
                m.objective.as_ref(),
                Some(m.object.as_deref()),
                diags,
            );
            if let Some(s) = &m.side {
                if s != "allied" && s != "axis" {
                    err(diags, format!("{mat}.side: \"allied\" or \"axis\"."));
                }
            }
            for v in [&m.image, &m.destroyed].into_iter().flatten() {
                if is_image_file(v) {
                    let rel = v.replace('\\', "/");
                    if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                        err(diags, format!("{mat}: there is no file {rel} in the mod."));
                    }
                }
            }
            if (m.tile.is_some() || m.blend.is_some())
                && !(m.layer.as_deref() == Some("ground") || m.as_.as_deref() == Some("ground"))
            {
                warn(
                    diags,
                    format!(
                        "{mat}: tile and blend are for a ground picture (layer or as \"ground\")."
                    ),
                );
            }
            match &m.blend {
                Some(MapBlend::Kind(k)) if k != "round" => {
                    err(
                        diags,
                        format!("{mat}.blend: a number of pixels, or \"round\"."),
                    );
                }
                Some(MapBlend::Pixels(n)) if *n < 0.0 => {
                    err(
                        diags,
                        format!("{mat}.blend: a number of pixels, or \"round\"."),
                    );
                }
                _ => {}
            }
            if let Some(l) = &m.layer {
                if !["ground", "flat", "standing", "over"].contains(&l.as_str()) {
                    err(
                        diags,
                        format!("{mat}.layer: ground, flat, standing or over."),
                    );
                }
            }
            for (j, lk) in m.looks.iter().enumerate() {
                let lat = format!("{mat}.looks[{j}]");
                for v in std::iter::once(&lk.image).chain(lk.destroyed.as_ref()) {
                    if is_image_file(v) {
                        let rel = v.replace('\\', "/");
                        if rel.split('/').any(|c| c == "..") || !exists(&rel) {
                            err(diags, format!("{lat}: there is no file {rel} in the mod."));
                        }
                    }
                }
                if lk.weight.is_some_and(|w| !(0.0..=1000.0).contains(&w)) {
                    err(diags, format!("{lat}.weight: 0 to 1000."));
                }
            }
            if let Some(id) = &m.id {
                if ids.contains(id) {
                    err(
                        diags,
                        format!("{mat}.id: \"{id}\" is another member's too."),
                    );
                }
                ids.push(id.clone());
            }
            if m.parents.is_some() && !child {
                warn(
                    diags,
                    format!("{mat}.parents: only a child group's members have parents."),
                );
            }
        }
        let positive = |v: Option<f64>, what: &str, diags: &mut Vec<ManifestDiagnostic>| {
            if v.is_some_and(|n| !n.is_finite() || n < 0.0) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.{what}: 0 or more."
                )));
            }
        };
        if g.count.is_some_and(|n| n < 0) {
            err(diags, format!("{at}.count: 0 or more."));
        }
        if g.count.is_some() && g.density.is_some() {
            warn(
                diags,
                format!("{at}: count and density both given; count is used."),
            );
        }
        positive(g.density, "density", diags);
        positive(g.rotation_jitter, "rotation_jitter", diags);
        positive(g.keep_start_clear, "keep_start_clear", diags);
        positive(g.pad, "pad", diags);
        for (what, s) in [("spacing", &g.spacing), ("scale", &g.scale)] {
            match s {
                Some(MapSpan::One(n)) if *n <= 0.0 => {
                    err(diags, format!("{at}.{what}: more than 0."))
                }
                Some(MapSpan::Range { average, min, max }) => {
                    if [average, min, max]
                        .iter()
                        .any(|v| v.is_some_and(|n| n <= 0.0))
                    {
                        err(
                            diags,
                            format!("{at}.{what}: average, min and max are more than 0."),
                        );
                    }
                    if let (Some(lo), Some(hi)) = (min, max) {
                        if lo > hi {
                            err(diags, format!("{at}.{what}: min is more than max."));
                        }
                    }
                }
                _ => {}
            }
        }
        for (what, w) in [
            ("edge_weight", g.edge_weight),
            ("centre_weight", g.centre_weight),
            ("start_weight", g.start_weight),
            ("end_weight", g.end_weight),
            ("middle_weight", g.middle_weight),
        ] {
            if w.is_some_and(|n| !(-10.0..=10.0).contains(&n)) {
                err(diags, format!("{at}.{what}: -10 to 10."));
            }
        }
        if let Some(f) = &g.falloff {
            if f != "smooth" && f != "linear" {
                err(diags, format!("{at}.falloff: \"smooth\" or \"linear\"."));
            }
        }
        for (what, mm) in [
            ("edge_distance", &g.edge_distance),
            ("end_distance", &g.end_distance),
            ("parent_distance", &g.parent_distance),
        ] {
            if let Some(MapMinMax {
                min: Some(lo),
                max: Some(hi),
            }) = mm
            {
                if lo > hi {
                    err(diags, format!("{at}.{what}: min is more than max."));
                }
            }
        }
        for (i, n) in g.near.iter().enumerate() {
            if !names.contains(&n.group) && !MAP_NEAR_KINDS.contains(&n.group.as_str()) {
                err(
                    diags,
                    format!(
                        "{at}.near[{i}].group: \"{}\" is no group of this map type, nor one of {}.",
                        n.group,
                        MAP_NEAR_KINDS.join(", ")
                    ),
                );
            }
            if &n.group == name {
                err(diags, format!("{at}.near[{i}]: a group's own spacing keeps its members apart; near names other groups."));
            }
            if n.weight.is_some_and(|w| !(-10.0..=10.0).contains(&w)) {
                err(diags, format!("{at}.near[{i}].weight: -10 to 10."));
            }
            if n.range.is_some_and(|r| r <= 0.0) {
                err(diags, format!("{at}.near[{i}].range: more than 0."));
            }
        }
        if let Some(MapRotation::Word(w)) = &g.rotation {
            if w != "random" {
                err(
                    diags,
                    format!("{at}.rotation: \"random\", degrees, or {{ face = \"<group>\" }}."),
                );
            }
        }
        if let Some(MapRotation::Face { face }) = &g.rotation {
            if !names.contains(face) && !MAP_NEAR_KINDS.contains(&face.as_str()) {
                err(
                    diags,
                    format!("{at}.rotation.face: \"{face}\" is no group of this map type."),
                );
            }
        }
        if let Some(MapOverlap::Kinds(k)) = &g.overlap {
            for kind in k {
                if !MAP_OVERLAP_KINDS.contains(&kind.as_str()) {
                    err(
                        diags,
                        format!(
                            "{at}.overlap: \"{kind}\" is not one of {}.",
                            MAP_OVERLAP_KINDS.join(", ")
                        ),
                    );
                }
            }
        }
        if let Some(n) = &g.noise {
            if n.threshold.is_some_and(|t| !(0.0..=1.0).contains(&t)) {
                err(diags, format!("{at}.noise.threshold: 0 to 1."));
            }
            if n.size.is_some_and(|s| s <= 0.0) {
                err(diags, format!("{at}.noise.size: more than 0."));
            }
        }
        if let Some(c) = &g.clumps {
            if c.count.is_some_and(|n| n < 1) || c.radius.is_some_and(|r| r <= 0.0) {
                err(
                    diags,
                    format!("{at}.clumps: count 1 or more, radius more than 0."),
                );
            }
        }
        if let Some(w) = &g.r#where {
            let _ = super::campaign::resolve_where(&format!("{at}.where"), w, diags);
        }
        let one_of = |v: &Option<String>,
                      what: &str,
                      allowed: &[&str],
                      diags: &mut Vec<ManifestDiagnostic>| {
            if let Some(s) = v {
                if !allowed.contains(&s.as_str()) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.{what}: \"{s}\" is not one of {}.",
                        allowed.join(", ")
                    )));
                }
            }
        };
        one_of(&g.span, "span", &["across", "along"], diags);
        one_of(&g.span_by, "span_by", &["repeat", "scale"], diags);
        one_of(
            &g.span_from,
            "span_from",
            &["top", "bottom", "start", "end", "centre"],
            diags,
        );
        one_of(
            &g.span_bounds,
            "span_bounds",
            &["inside", "overflow"],
            diags,
        );
        one_of(&g.span_fit, "span_fit", &["edges", "scale"], diags);
        if let Some(MapRoadKind::Kind(k)) = &g.road {
            if !MAP_ROADS.contains(&k.as_str()) {
                err(
                    diags,
                    format!("{at}.road: true, \"{}\".", MAP_ROADS.join("\", \"")),
                );
            }
        }
        let spanning = g.span.is_some();
        if !spanning
            && (g.span_by.is_some()
                || g.span_from.is_some()
                || g.span_bounds.is_some()
                || g.span_fit.is_some()
                || g.pieces.is_some()
                || g.road.is_some()
                || g.junction.is_some()
                || g.junction_spacing.is_some()
                || g.junction_clear.is_some()
                || g.curve.is_some()
                || g.span_start.is_some()
                || g.span_end.is_some()
                || g.river.is_some()
                || g.bridge.is_some()
                || g.ford_chance.is_some())
        {
            warn(diags, format!("{at}: span_by, span_from, span_bounds, span_fit, pieces, road, junction, junction_spacing, junction_clear, curve, span_start, span_end, river, bridge and ford_chance are for a group with span."));
        }
        if g.river == Some(true) && g.road.is_some() {
            err(
                diags,
                format!("{at}: a span is a road or a river, not both."),
            );
        }
        if (g.bridge.is_some() || g.ford_chance.is_some()) && g.river != Some(true) {
            warn(
                diags,
                format!("{at}: bridge and ford_chance are for a river span (river = true)."),
            );
        }
        if g.ford_chance.is_some_and(|c| !(0.0..=100.0).contains(&c)) {
            err(diags, format!("{at}.ford_chance: 0 to 100."));
        }
        if g.curve.is_some_and(|c| !(0.0..=10.0).contains(&c)) {
            err(diags, format!("{at}.curve: 0 (straight) to 10."));
        }
        for (what, v) in [
            ("junction_spacing", g.junction_spacing),
            ("junction_clear", g.junction_clear),
        ] {
            if v.is_some_and(|v| v < 0.0) {
                err(diags, format!("{at}.{what}: 0 or more."));
            }
        }
        for (what, v) in [("span_start", &g.span_start), ("span_end", &g.span_end)] {
            match v {
                Some(MapSpanEnd::At(n)) if *n < 0.0 => {
                    err(
                        diags,
                        format!("{at}.{what}: a distance of 0 or more, or a span group."),
                    );
                }
                Some(MapSpanEnd::Group(n)) if !names.contains(n) => {
                    err(
                        diags,
                        format!("{at}.{what}: \"{n}\" is no group of this map type."),
                    );
                }
                _ => {}
            }
        }
        if let (Some(MapSpanEnd::At(a)), Some(MapSpanEnd::At(b))) = (&g.span_start, &g.span_end) {
            if b <= a {
                err(diags, format!("{at}.span_end: past span_start."));
            }
        }
        if spanning && g.members.is_empty() && g.road.is_none() && g.river != Some(true) {
            err(
                diags,
                format!("{at}.members: a span that is not a road needs pieces."),
            );
        }
        let ids: Vec<String> = g
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| m.id.clone().unwrap_or_else(|| (i + 1).to_string()))
            .collect();
        let mut named = Vec::new();
        match &g.junction {
            Some(MapJunction::One(id)) => named.push(("junction", Some(id))),
            Some(MapJunction::Shapes(s)) => {
                named.push(("junction.cross", s.cross.as_ref()));
                named.push(("junction.t", s.t.as_ref()));
                named.push(("junction.l", s.l.as_ref()));
            }
            None => {}
        }
        if let Some(pc) = &g.pieces {
            named.push(("pieces.start", pc.start.as_ref()));
            named.push(("pieces.middle", pc.middle.as_ref()));
            named.push(("pieces.ending", pc.ending.as_ref()));
            named.push(("pieces.bend", pc.bend.as_ref()));
        }
        named.push(("bridge", g.bridge.as_ref()));
        for (what, id) in named {
            if let Some(id) = id {
                if !ids.contains(id) {
                    err(
                        diags,
                        format!("{at}.{what}: \"{id}\" is none of the group's member ids."),
                    );
                }
            }
        }
        if let Some(al) = &g.along {
            if !names.contains(&al.group) {
                err(
                    diags,
                    format!(
                        "{at}.along.group: \"{}\" is no group of this map type.",
                        al.group
                    ),
                );
            }
            if let Some(s) = &al.side {
                if !["both", "left", "right"].contains(&s.as_str()) {
                    err(diags, format!("{at}.along.side: both, left or right."));
                }
            }
            match &al.fill {
                Some(MapFill::Rows(n)) if *n < 1 => {
                    err(
                        diags,
                        format!("{at}.along.fill: \"one\", \"fill\" or a number from 1."),
                    );
                }
                Some(MapFill::Kind(k)) if k != "one" && k != "fill" => {
                    err(
                        diags,
                        format!("{at}.along.fill: \"one\", \"fill\" or a number from 1."),
                    );
                }
                _ => {}
            }
            if let Some(a) = &al.align {
                if !["near", "centre", "far"].contains(&a.as_str()) {
                    err(diags, format!("{at}.along.align: near, centre or far."));
                }
            }
            let hows: Vec<&String> = match &al.no_room {
                Some(MapNoRoom::One(h)) => vec![h],
                Some(MapNoRoom::Many(v)) => v.iter().collect(),
                None => Vec::new(),
            };
            for h in hows {
                if !["shift", "smaller", "widen", "skip"].contains(&h.as_str()) {
                    err(
                        diags,
                        format!(
                            "{at}.along.no_room: \"{h}\" is not shift, smaller, widen or skip."
                        ),
                    );
                }
            }
            if spanning {
                err(
                    diags,
                    format!("{at}: a group is a span or along one, not both."),
                );
            }
        }
        let check_state = |st: &MapState, at: &str, diags: &mut Vec<ManifestDiagnostic>| {
            for (what, v) in [("destroyed", st.destroyed), ("burnt", st.burnt)] {
                if v.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.state.{what}: 0 to 100."
                    )));
                }
            }
            if let Some(rb) = &st.rubble {
                if !names.contains(&rb.group) {
                    diags.push(ManifestDiagnostic::error(format!(
                        "{at}.state.rubble.group: \"{}\" is no group of this map type.",
                        rb.group
                    )));
                }
            }
        };
        if let Some(st) = &g.state {
            check_state(st, &at, diags);
        }
        for (i, m) in g.members.iter().enumerate() {
            let mat = format!("{at}.members[{i}]");
            if let Some(st) = &m.state {
                check_state(st, &mat, diags);
            }
            if let Some(od) = &m.on_destroyed {
                if od.fire.is_some_and(|f| f <= 0.0) {
                    err(diags, format!("{mat}.on_destroyed.fire: more than 0."));
                }
                if let Some(s) = &od.spawn {
                    if !names.contains(s) {
                        err(
                            diags,
                            format!(
                                "{mat}.on_destroyed.spawn: \"{s}\" is no group of this map type."
                            ),
                        );
                    }
                }
            }
            if m.light.as_ref().is_some_and(|l| l.size <= 0.0) {
                err(diags, format!("{mat}.light.size: more than 0."));
            }
        }
        if let Some(sh) = &g.shelling {
            for (what, v) in [("destroyed", sh.destroyed), ("scorch", sh.scorch)] {
                if v.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
                    err(diags, format!("{at}.shelling.{what}: 0 to 100."));
                }
            }
            if spanning || g.along.is_some() || g.line.is_some() {
                err(
                    diags,
                    format!(
                        "{at}: shelling is a group of holes of its own, not a span, along or line."
                    ),
                );
            }
        }
        if let Some(h) = &g.hill {
            if h.radius.is_some_and(|r| r <= 0.0) {
                err(diags, format!("{at}.hill.radius: more than 0."));
            }
            if let (Some(c), r) = (h.crest, h.radius.unwrap_or(200.0)) {
                if !(0.0..=r).contains(&c) {
                    err(diags, format!("{at}.hill.crest: 0 to its radius."));
                }
            }
            if spanning || g.along.is_some() || g.line.is_some() || g.shelling.is_some() {
                err(
                    diags,
                    format!(
                        "{at}: a hill is a group of its own, not a span, along, line or shelling."
                    ),
                );
            }
        }
        let check_shape = |sh: &MapShape, at: &str, diags: &mut Vec<ManifestDiagnostic>| {
            let kinds = ["rect", "ellipse", "polygon", "blob", "band"];
            if !kinds.contains(&sh.kind.as_str()) {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.kind: rect, ellipse, polygon, blob or band."
                )));
            }
            if sh.kind == "polygon" && sh.points.len() < 3 {
                diags.push(ManifestDiagnostic::error(format!(
                    "{at}.points: a polygon needs three or more."
                )));
            }
            if sh.kind == "band" {
                match &sh.group {
                    Some(gn) if names.contains(gn) => {}
                    Some(gn) => diags.push(ManifestDiagnostic::error(format!(
                        "{at}.group: \"{gn}\" is no group of this map type."
                    ))),
                    None => diags.push(ManifestDiagnostic::error(format!(
                        "{at}.group: a band follows a span group's lines; name it."
                    ))),
                }
            }
        };
        if let Some(sh) = &g.shape {
            check_shape(sh, &format!("{at}.shape"), diags);
        }
        if let Some(pt) = &g.pattern {
            if !["grid", "rows", "staggered"].contains(&pt.kind.as_str()) {
                err(
                    diags,
                    format!("{at}.pattern.kind: grid, rows or staggered."),
                );
            }
        }
        if let Some(m) = &g.mask {
            let rel = m.replace('\\', "/");
            if !is_image_file(&rel) || rel.split('/').any(|c| c == "..") || !exists(&rel) {
                err(
                    diags,
                    format!("{at}.mask: there is no picture {rel} in the mod."),
                );
            }
        }
        if !g.by_parent.is_empty() && !child {
            warn(
                diags,
                format!("{at}.by_parent: for a child group, by its parent's member ids."),
            );
        }
        for (pid, bp) in &g.by_parent {
            if let Some(p) = &bp.pattern {
                if !["ring", "cluster", "scatter", "line"].contains(&p.as_str()) {
                    err(
                        diags,
                        format!("{at}.by_parent.{pid}.pattern: ring, cluster, scatter or line."),
                    );
                }
            }
            for id in &bp.members {
                if !ids.contains(id) {
                    err(diags, format!("{at}.by_parent.{pid}.members: \"{id}\" is none of the group's member ids."));
                }
            }
        }
        if let Some(ln) = &g.line {
            match (&ln.around, &ln.shape) {
                (Some(a), None) if !names.contains(a) => {
                    err(
                        diags,
                        format!("{at}.line.around: \"{a}\" is no group of this map type."),
                    );
                }
                (Some(_), Some(_)) | (None, None) => {
                    err(diags, format!("{at}.line: round a group (around) or along a shape (shape), one of them."));
                }
                (None, Some(sh)) => check_shape(sh, &format!("{at}.line.shape"), diags),
                _ => {}
            }
            for j in &ln.joins {
                if !names.contains(j) {
                    err(
                        diags,
                        format!("{at}.line.joins: \"{j}\" is no group of this map type."),
                    );
                }
            }
            if ln.tower_every.is_some_and(|n| n < 1) {
                err(diags, format!("{at}.line.tower_every: 1 or more."));
            }
            if spanning || g.along.is_some() {
                err(
                    diags,
                    format!("{at}: a group is a span, along one, or a line, one of them."),
                );
            }
            if g.members.is_empty() {
                err(diags, format!("{at}.members: a line needs its pieces."));
            }
            if let Some(pc) = &ln.pieces {
                for (what, id) in [
                    ("straight", &pc.straight),
                    ("corner", &pc.corner),
                    ("tower", &pc.tower),
                    ("gate", &pc.gate),
                    ("ending", &pc.ending),
                ] {
                    if let Some(id) = id {
                        if !ids.contains(id) {
                            err(diags, format!("{at}.line.pieces.{what}: \"{id}\" is none of the group's member ids."));
                        }
                    }
                }
            }
        }
        if let Some(mk) = &g.mark {
            if mk.radius.is_some_and(|r| r <= 0.0) {
                err(diags, format!("{at}.mark.radius: more than 0."));
            }
            if mk.kind.as_deref().is_some_and(|k| k.trim().is_empty()) {
                err(
                    diags,
                    format!("{at}.mark.kind: a name (\"impassable\", \"water\" or your own)."),
                );
            }
            if mk.margin.is_some_and(|m| m < 0.0 || !m.is_finite()) {
                err(diags, format!("{at}.mark.margin: 0 or more pixels."));
            }
            if mk.margin.is_some() && mk.obstacle != Some(true) {
                warn(
                    diags,
                    format!("{at}.mark.margin: only for an obstacle; add obstacle = true or take it out."),
                );
            }
        }
        if !child
            && !round_wrecks.contains(&name.as_str())
            && (g.per_parent.is_some() || g.parent_distance.is_some() || g.on_parent.is_some())
        {
            warn(
                diags,
                format!("{at}: per_parent, parent_distance and on_parent are for a child group."),
            );
        }
        // Rules nothing can meet.
        if let Some(a) = &g.area {
            if matches!((a.from, a.to), (Some(f), Some(t)) if f > t)
                || matches!((a.top, a.bottom), (Some(t), Some(b)) if t > b)
            {
                err(
                    diags,
                    format!("{at}.area: from is past to, or top below bottom: no room."),
                );
            }
            let spacing = match &g.spacing {
                Some(MapSpan::One(s)) => Some(*s),
                Some(MapSpan::Range { min, average, .. }) => min.or(*average),
                None => None,
            };
            let w = a.to.unwrap_or(f64::MAX) - a.from.unwrap_or(0.0);
            let h = a.bottom.unwrap_or(height) - a.top.unwrap_or(0.0);
            if let (Some(s), Some(n)) = (spacing, g.count) {
                if n > 1 && s > w.hypot(h) {
                    warn(diags, format!("{at}: spacing {s} is wider than its area: no more than one of its count of {n} fits."));
                }
            }
        }
        if g.edge_distance
            .as_ref()
            .and_then(|e| e.min)
            .is_some_and(|m| m >= height / 2.0)
        {
            warn(diags, format!("{at}.edge_distance.min: from both the top and the bottom edges, at {} or more it leaves no room on a map {height} high.", height / 2.0));
        }
        for (k, v) in [("chance", g.chance), ("vacant", g.vacant)] {
            if v.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
                err(diags, format!("{at}.{k}: a chance in 100, 0 to 100."));
            }
        }
        if g.chance == Some(0.0) {
            warn(
                diags,
                format!("{at}.chance: 0, so the group is never on the map."),
            );
        }
        if let Some(rt) = &g.rooftops {
            check_rooftops(&format!("{at}.rooftops"), rt, exists, diags);
            if !g.members.iter().any(|m| {
                m.object
                    .as_deref()
                    .and_then(vanilla::game_object)
                    .is_some_and(|o| o.list == "buildings")
            }) {
                warn(
                    diags,
                    format!("{at}.rooftops: the group puts down no buildings, so no rooftops."),
                );
            }
        }
        if g.count == Some(0) && !g.children.is_empty() {
            warn(diags, format!("{at}.children: the group puts down none (count 0), so its children have no parents."));
        }
        let all_trees = !g.members.is_empty()
            && g.members
                .iter()
                .all(|m| m.tree.is_some() || m.as_.as_deref() == Some("tree"));
        for (cname, c) in &g.children {
            let over_trees = matches!(&c.overlap, Some(MapOverlap::All(true)))
                || matches!(&c.overlap, Some(MapOverlap::Kinds(k)) if k.iter().any(|k| k == "tree"));
            if all_trees && c.on_parent == Some(true) && !over_trees {
                warn(diags, format!("{at}.children.{cname}: on_parent puts them on each tree's trunk, where nothing goes unless overlap names \"tree\"."));
            }
        }
        if depth >= 4 && !g.children.is_empty() {
            warn(diags, format!("{at}.children: groups four deep are hard to read; the editor shows them as a tree."));
        }
        let mut inner: Vec<String> = names.to_vec();
        inner.extend(g.children.keys().cloned());
        check_groups(
            &format!("{at}.children"),
            &g.children,
            &inner,
            exists,
            true,
            depth + 1,
            height,
            round_wrecks,
            diags,
        );
    }
}

/// A rooftops table (a map type's, or a group's): its chance, buildings, what stands there.
fn check_rooftops(
    at: &str,
    rt: &MapRooftops,
    exists: &dyn Fn(&str) -> bool,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let err = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::error(m));
    };
    let warn = |diags: &mut Vec<ManifestDiagnostic>, m: String| {
        diags.push(ManifestDiagnostic::warning(m));
    };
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
    let _ = check_place_entry(at, &as_place, PlaceOn::Map, diags);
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

/// The features a mod lists for what a map type uses.
pub fn map_type_features(t: &MapTypeDef) -> Vec<&'static str> {
    #[derive(Default)]
    struct Used {
        obstacle: bool,
        zone: bool,
        spawns: bool,
        objective: bool,
    }
    fn member(m: &MapMember, u: &mut Used) {
        u.zone |= m.zone.is_some();
        u.spawns |= m.spawns.is_some();
        u.objective |= m.objective.is_some();
    }
    fn groups(all: &BTreeMap<String, MapGroupDef>, u: &mut Used) {
        for g in all.values() {
            u.obstacle |= g.mark.as_ref().is_some_and(|m| m.obstacle == Some(true));
            g.members.iter().for_each(|m| member(m, u));
            groups(&g.children, u);
        }
    }
    let mut u = Used::default();
    groups(&t.groups, &mut u);
    t.fixed.iter().for_each(|f| member(&f.member, &mut u));
    for a in &t.areas {
        u.obstacle |= a.obstacle == Some(true);
        u.zone |= a.zone.is_some();
        u.spawns |= a.spawns.is_some();
        u.objective |= a.objective.is_some();
    }
    let mut out = vec![vanilla::MAP_TYPES_FEATURE];
    for (used, feature) in [
        (
            !(t.groups.is_empty() && t.fixed.is_empty() && t.areas.is_empty()),
            vanilla::MAP_GROUPS_FEATURE,
        ),
        (u.obstacle, vanilla::OBSTACLES_FEATURE),
        (u.zone, vanilla::ZONES_FEATURE),
        (u.spawns, vanilla::SPAWN_ZONES_FEATURE),
        (u.objective, vanilla::OBJECTIVES_FEATURE),
    ] {
        if used {
            out.push(feature);
        }
    }
    out
}

/// One map type, checked; `at` names it in the messages and `exists` says whether a file is
/// in the mod. False when it has an error that leaves it out.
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
    let height = height_of(t);
    if let Some(h) = t.height {
        if h < MAP_HEIGHT_RANGE.0 || h > MAP_HEIGHT_RANGE.1 {
            err(
                diags,
                format!(
                    "{at}.height: {} to {} (the game's maps are {MAP_HEIGHT}).",
                    MAP_HEIGHT_RANGE.0, MAP_HEIGHT_RANGE.1
                ),
            );
        }
    }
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
        } else if n > cap(what, length, height) {
            warn(
                diags,
                format!(
                    "{label}: {n} is more than a map {length} long holds; {} are put down.",
                    cap(what, length, height)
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
            if !(80..=height - 80).contains(y) {
                err(
                    diags,
                    format!(
                        "{at}.rows[{j}]: 80 to {}, so the road (160 wide) stays on the map.",
                        height - 80
                    ),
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
            if *y - l / 2 < 0 || *y + l / 2 > height {
                warn(
                    diags,
                    format!(
                        "{at}.rows[{j}]: a {} ({l} long) at y {y} runs off the map (0 to {height}).",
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
        check_rooftops(&format!("{at}.rooftops"), rt, exists, diags);
    }
    // The streets between blocks are roads too.
    let streets = (t.buildings.iter())
        .any(|b| b.layout.as_deref() == Some("blocks") && b.street.as_deref() != Some("none"));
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
        if o.on_roads == Some(true) && t.roads.is_empty() && !streets {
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
    super::ground::check_areas(at, &t.areas, length as f64, height as f64, diags);
    let mut wrecks = Vec::new();
    round_wrecks(&t.groups, &mut wrecks);
    for f in &t.fixed {
        member_wrecks(&f.member, &mut wrecks);
    }
    if !t.fixed.is_empty() {
        fn all_groups(groups: &BTreeMap<String, MapGroupDef>, out: &mut Vec<String>) {
            for (n, g) in groups {
                out.push(n.clone());
                all_groups(&g.children, out);
            }
        }
        let mut group_names = Vec::new();
        all_groups(&t.groups, &mut group_names);
        // Each checked as a member is; its place on the map.
        // A slot a group fills has no piece of its own: its group's members are checked there.
        let own: Vec<usize> = (0..t.fixed.len())
            .filter(|i| t.fixed[*i].group.is_none())
            .collect();
        let g = MapGroupDef {
            members: own.iter().map(|i| t.fixed[*i].member.clone()).collect(),
            ..MapGroupDef::default()
        };
        let one: BTreeMap<String, MapGroupDef> = [("fixed".to_string(), g)].into_iter().collect();
        let from = diags.len();
        check_groups(
            at,
            &one,
            &group_names,
            exists,
            false,
            1,
            height as f64,
            &wrecks,
            diags,
        );
        for d in &mut diags[from..] {
            // Back to each placement's own index in fixed.
            for (k, i) in own.iter().enumerate().rev() {
                let was = format!(".fixed.members[{k}]");
                if d.message.contains(&was) {
                    d.message = d.message.replace(&was, &format!(".fixed[{i}]"));
                    break;
                }
            }
        }
        let names: Vec<&str> = t.fixed.iter().filter_map(|f| f.name.as_deref()).collect();
        for (i, f) in t.fixed.iter().enumerate() {
            if f.y < 0.0 || f.y > height as f64 || f.x < 0.0 || f.x > length as f64 {
                warn(
                    diags,
                    format!(
                        "{at}.fixed[{i}]: {}, {} is off the map ({length} long, {height} high).",
                        f.x, f.y
                    ),
                );
            }
            if let Some(g) = &f.group {
                if !group_names.iter().any(|n| n == g) {
                    err(
                        diags,
                        format!("{at}.fixed[{i}].group: \"{g}\" is not a group of this map type."),
                    );
                }
                let m = &f.member;
                if m.object.is_some()
                    || m.tree.is_some()
                    || m.rock.is_some()
                    || m.image.is_some()
                    || m.prefab.is_some()
                {
                    warn(
                        diags,
                        format!("{at}.fixed[{i}]: group fills it, so its own piece is not used."),
                    );
                }
            }
            if f.chance.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
                err(
                    diags,
                    format!("{at}.fixed[{i}].chance: a chance in 100, 0 to 100."),
                );
            }
            if f.spread.is_some_and(|v| v < 0.0) {
                err(diags, format!("{at}.fixed[{i}].spread: 0 or more pixels."));
            }
            if let Some(n) = &f.name {
                if names.iter().filter(|x| *x == n).count() > 1 {
                    err(
                        diags,
                        format!("{at}.fixed[{i}].name: \"{n}\" names another placement too."),
                    );
                }
            }
            if let Some(l) = &f.link {
                if !names.contains(&l.to.as_str()) {
                    err(
                        diags,
                        format!(
                            "{at}.fixed[{i}].link.to: no placement is named \"{}\".",
                            l.to
                        ),
                    );
                } else if f.name.as_deref() == Some(l.to.as_str()) {
                    err(
                        diags,
                        format!("{at}.fixed[{i}].link.to: a placement can't be linked to itself."),
                    );
                }
                if let Some(s) = &l.side {
                    if !MAP_LINK_SIDES.contains(&s.as_str()) {
                        err(
                            diags,
                            format!(
                                "{at}.fixed[{i}].link.side: one of {}.",
                                MAP_LINK_SIDES.join(", ")
                            ),
                        );
                    }
                }
                if let Some(s) = &l.pick {
                    if !MAP_LINK_PICKS.contains(&s.as_str()) {
                        err(
                            diags,
                            format!(
                                "{at}.fixed[{i}].link.pick: one of {}.",
                                MAP_LINK_PICKS.join(", ")
                            ),
                        );
                    }
                    if s != "any" && f.group.is_none() {
                        warn(diags, format!("{at}.fixed[{i}].link.pick: \"{s}\" picks among a group's members; this placement fills no group."));
                    }
                }
            }
        }
    }
    if !t.groups.is_empty() {
        // Every group's name, children's too, for the near-rules.
        fn all_names(groups: &BTreeMap<String, MapGroupDef>, out: &mut Vec<String>) {
            for (n, g) in groups {
                out.push(n.clone());
                all_names(&g.children, out);
            }
        }
        let mut names = Vec::new();
        all_names(&t.groups, &mut names);
        check_groups(
            &format!("{at}.groups"),
            &t.groups,
            &names,
            exists,
            false,
            1,
            height as f64,
            &wrecks,
            diags,
        ); // Every piece is kept in the save: about how many a battle on it lays.
        fn pieces(groups: &BTreeMap<String, MapGroupDef>, parents: f64, length: f64) -> f64 {
            groups
                .values()
                .map(|g| {
                    let own = if parents > 0.0 {
                        let per = match &g.per_parent {
                            Some(MapPerParent::One(n)) => *n as f64,
                            Some(MapPerParent::Range { min, max }) => {
                                (min.unwrap_or(1) + max.unwrap_or(1)) as f64 / 2.0
                            }
                            None => 1.0,
                        };
                        parents * per
                    } else if let Some(c) = g.count {
                        c as f64
                    } else if let Some(d) = g.density {
                        d * length / 1000.0
                    } else {
                        0.0
                    };
                    own + pieces(&g.children, own, length)
                })
                .sum()
        }
        let n = pieces(&t.groups, 0.0, t.length.unwrap_or(12600) as f64);
        if n > MAP_GROUP_PIECES_WARN {
            warn(
                diags,
                format!("{at}.groups: about {} pieces on a map; every one is kept in the save, which grows with them.", n.round() as i64),
            );
        }
    }
    if objects > cap("objects", length, height) {
        warn(
            diags,
            format!(
                "{at}.objects: {objects} objects are more than a map {length} long holds; {} are put down.",
                cap("objects", length, height)
            ),
        );
    }
    let ok = !diags[before..]
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);
    check_along_members(&format!("{at}.groups"), &t.groups, diags);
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
            "map_types.x.length: 3000 to 65535",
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

    /// Streets between blocks are roads for on_roads.
    #[test]
    fn objects_stand_on_the_streets_of_blocks() {
        for (street, warned) in [("", false), (", street = \"none\"", true)] {
            let t = ty(&format!("buildings = [{{ object = \"barn\", layout = \"blocks\", count = 4{street} }}]\nobjects = [{{ object = \"car\", on_roads = true }}]\n"));
            let mut d = Vec::new();
            check_map_type("m", &t, &|_| true, &mut d);
            assert_eq!(
                d.iter().any(|d| d.message.contains("no roads")),
                warned,
                "{street}: {d:?}"
            );
        }
    }

    /// What can't stand along a line is an error; the map type is kept.
    #[test]
    fn only_objects_stand_along_a_line() {
        let t = ty(r#"
[groups.lane]
span = "along"
road = true
[groups.houses]
along = { group = "lane" }
members = [{ object = "barn" }, { image = "crate1" }, { tree = 3 }, { rock = 1 }, { image = "dirt1", as = "decal" }, { image = "bg1", layer = "ground" }, { prefab = [{ rock = 1 }] }]
"#);
        let mut d = Vec::new();
        assert!(check_map_type("m", &t, &|_| true, &mut d), "{d:?}");
        let at: Vec<&str> = d
            .iter()
            .filter(|d| d.severity == DiagnosticSeverity::Error)
            .map(|d| d.message.split(':').next().unwrap())
            .collect();
        let want: Vec<String> = (2..7)
            .map(|i| format!("m.groups.houses.members[{i}]"))
            .collect();
        assert_eq!(at, want, "{d:?}");
    }

    /// A fixed placement names the map type's groups for its rubble and what it spawns; they go
    /// round its wreck as children do.
    #[test]
    fn a_fixed_placement_names_groups() {
        let t = ty(r#"
fixed = [{ object = "car", x = 900, y = 300, state = { destroyed = 50, rubble = { group = "bits" } }, on_destroyed = { spawn = "junk" } }, { object = "car", x = 1900, y = 300, on_destroyed = { spawn = "none_such" } }]
[groups.bits]
members = [{ rock = 1 }]
per_parent = 3
[groups.junk]
members = [{ rock = 2 }]
per_parent = 3
"#);
        let mut d = Vec::new();
        check_map_type("m", &t, &|_| true, &mut d);
        let all: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
        assert_eq!(
            all,
            ["m.fixed[1].on_destroyed.spawn: \"none_such\" is no group of this map type."]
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

    #[test]
    fn groups_are_checked() {
        let t: MapTypeDef = toml::from_str(
            r#"
[groups.trees]
members = [{ id = "oak", tree = 2, weight = 3 }, { image = "map/pine.png", as = "tree" }]
count = 60
spacing = { min = 70, max = 140 }
scale = { average = 1, min = 0.8, max = 1.2 }
near = [{ group = "roads", weight = -10, range = 150 }]
buffs = ["example_mod:woods"]
[groups.trees.children.undergrowth]
members = [{ rock = 2, parents = ["oak"] }]
per_parent = { min = 1, max = 2 }
parent_distance = { min = 30, max = 70 }
[groups.banks]
members = [{ image = "dirt2", as = "decal" }]
edge_weight = 8
centre_weight = -8
rotation = { face = "trees" }
"#,
        )
        .unwrap();
        let mut d = Vec::new();
        assert!(
            check_map_type("t", &t, &|f| f == "map/pine.png", &mut d),
            "{d:?}"
        );
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(map_type_files(&t), vec!["map/pine.png".to_string()]);
        let bad: MapTypeDef = toml::from_str(
            r#"
[groups.bad-name]
members = [{ tree = 12 }, { object = "spaceship" }, { tree = 1, rock = 1 }, {}]
spacing = { min = 90, max = 40 }
edge_weight = 11
near = [{ group = "lake", weight = 3 }]
overlap = ["lava"]
falloff = "steep"
per_parent = 2
[groups.loop]
members = [{ rock = 6, id = "a" }, { rock = 1, id = "a" }]
near = [{ group = "loop" }]
[groups.lane]
span = "sideways"
road = "tarmac"
junction = "square"
[groups.alley]
span = "across"
road = true
curve = 12
span_start = "nowhere"
span_end = -5
junction = { cross = "x", t = "tee" }
pieces = { bend = "elbow" }
members = [{ id = "x", as = "decal", image = "dirt1" }]
[groups.fence]
line = { around = "nowhere", joins = ["elsewhere"], tower_every = 0, pieces = { gate = "door" } }
members = [{ id = "post", object = "fence" }]
along = { group = "lane", fill = 0, align = "middle", no_room = ["shift", "squeeze"] }
[groups.creek]
span = "across"
river = true
road = true
ford_chance = 120
bridge = "plank"
[groups.ruin]
members = [{ object = "barn", state = { burnt = 150 }, on_destroyed = { fire = 0, spawn = "smoke" }, light = { size = -1 }, layer = "sky", looks = [{ image = "art/snowy_barn.png", weight = -2 }] }]
state = { destroyed = -1, rubble = { group = "dust" } }
shelling = { scorch = 101 }
hill = { radius = 100, crest = 150 }
span = "across"
[groups.yard]
members = [{ object = "barn", prefab = [{ object = "spaceship", dx = 10 }, { tree = 1, rock = 1 }] }, { prefab = [] }]
[groups.shops]
members = [{ object = "smallHouse" }]
along = { group = "nowhere", side = "up" }
span_by = "scale"
"#,
        )
        .unwrap();
        let mut d = Vec::new();
        assert!(!check_map_type("t", &bad, &|_| false, &mut d));
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "t.groups.bad-name: a group's name is letters, digits and _.",
            "t.groups.bad-name.members[0].tree: 12 is not one of the game's trees",
            "t.groups.bad-name.members[1].object: \"spaceship\" is not one of the game's map objects.",
            "t.groups.bad-name.members[2]: one of object, tree or rock.",
            "t.groups.bad-name.members[3]: give an object",
            "t.groups.bad-name.spacing: min is more than max.",
            "t.groups.bad-name.edge_weight: -10 to 10.",
            "t.groups.bad-name.near[0].group: \"lake\" is no group of this map type",
            "t.groups.bad-name.overlap: \"lava\" is not one of",
            "t.groups.bad-name.falloff:",
            "t.groups.bad-name: per_parent, parent_distance and on_parent are for a child group.",
            "t.groups.loop.members[0].rock: 6 is not one of the game's rocks",
            "t.groups.loop.members[1].id: \"a\" is another member's too.",
            "t.groups.loop.near[0]: a group's own spacing",
            "t.groups.lane.span: \"sideways\" is not one of across, along.",
            "t.groups.lane.road: true, \"dirt\", \"cobble\", \"rail\".",
            "t.groups.lane.junction: \"square\" is none of the group's member ids.",
            "t.groups.shops.along.group: \"nowhere\" is no group of this map type.",
            "t.groups.shops.along.side: both, left or right.",
            "t.groups.shops: span_by, span_from",
            "t.groups.alley.curve: 0 (straight) to 10.",
            "t.groups.alley.span_start: \"nowhere\" is no group of this map type.",
            "t.groups.alley.span_end: a distance of 0 or more, or a span group.",
            "t.groups.alley.junction.t: \"tee\" is none of the group's member ids.",
            "t.groups.alley.pieces.bend: \"elbow\" is none of the group's member ids.",
            "t.groups.fence.line.around: \"nowhere\" is no group of this map type.",
            "t.groups.fence.line.joins: \"elsewhere\" is no group of this map type.",
            "t.groups.fence.line.tower_every: 1 or more.",
            "t.groups.fence: a group is a span, along one, or a line, one of them.",
            "t.groups.fence.line.pieces.gate: \"door\" is none of the group's member ids.",
            "t.groups.fence.along.fill: \"one\", \"fill\" or a number from 1.",
            "t.groups.fence.along.align: near, centre or far.",
            "t.groups.fence.along.no_room: \"squeeze\" is not shift, smaller, widen or skip.",
            "t.groups.creek: a span is a road or a river, not both.",
            "t.groups.creek.ford_chance: 0 to 100.",
            "t.groups.creek.bridge: \"plank\" is none of the group's member ids.",
            "t.groups.ruin.state.destroyed: 0 to 100.",
            "t.groups.ruin.state.rubble.group: \"dust\" is no group of this map type.",
            "t.groups.ruin.members[0].state.burnt: 0 to 100.",
            "t.groups.ruin.members[0].on_destroyed.fire: more than 0.",
            "t.groups.ruin.members[0].on_destroyed.spawn: \"smoke\" is no group of this map type.",
            "t.groups.ruin.members[0].light.size: more than 0.",
            "t.groups.ruin.members[0].layer: ground, flat, standing or over.",
            "t.groups.ruin.members[0].looks[0]: there is no file art/snowy_barn.png in the mod.",
            "t.groups.ruin.members[0].looks[0].weight: 0 to 1000.",
            "t.groups.ruin.shelling.scorch: 0 to 100.",
            "t.groups.ruin: shelling is a group of holes of its own, not a span, along or line.",
            "t.groups.ruin.hill.crest: 0 to its radius.",
            "t.groups.ruin: a hill is a group of its own, not a span, along, line or shelling.",
            "t.groups.yard.members[0]: a prefab's pieces are its objects",
            "t.groups.yard.members[0].prefab[0].object: \"spaceship\" is not one of the game's map objects.",
            "t.groups.yard.members[0].prefab[1]: one of object, tree, rock or image.",
            "t.groups.yard.members[1].prefab: give at least one piece.",
        ] {
            assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
        }
    }

    /// A map type that lays thousands of pieces: the check notes the save grows with them.
    #[test]
    fn many_pieces_are_noted() {
        let t: MapTypeDef = toml::from_str(
            r#"
length = 9000
[groups.trees]
members = [{ tree = 3 }]
density = 400
[groups.trees.children.bushes]
members = [{ tree = 9 }]
per_parent = { min = 1, max = 3 }
"#,
        )
        .unwrap();
        let mut diags = Vec::new();
        check_map_type("t", &t, &|_| true, &mut diags);
        assert!(
            diags
                .iter()
                .any(|d| d.message.contains("about 10800 pieces")),
            "{diags:?}"
        );
    }

    /// Fixed placements are checked as members are, and their places.
    #[test]
    fn fixed_placements_are_checked() {
        let t: MapTypeDef = toml::from_str(
            r#"
length = 5000
fixed = [{ object = "spaceship", x = 100, y = 100 }, { tree = 3, x = 6000, y = 300 }, { rock = 2, x = 50, y = 50, rotation = 90 }]
"#,
        )
        .unwrap();
        assert_eq!(t.fixed[2].member.rock, Some(2));
        let mut diags = Vec::new();
        check_map_type("t", &t, &|_| true, &mut diags);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        for want in [
            "t.fixed[0].object: \"spaceship\" is not one of the game's map objects.",
            "t.fixed[1]: 6000, 300 is off the map",
        ] {
            assert!(text.iter().any(|m| m.starts_with(want)), "{want}: {text:?}");
        }
        assert_eq!(
            text.iter().filter(|m| m.contains("fixed[2]")).count(),
            0,
            "{text:?}"
        );
    }

    /// A taller map: its height checked, the plan's roads down it as long as it is high, rows
    /// and placements held to it, and its caps grown with it.
    #[test]
    fn a_taller_map_is_planned_and_checked_to_its_height() {
        let t: MapTypeDef = toml::from_str(
            r#"
length = 5000
height = 2160
roads = [{ count = 1 }, { along = true, rows = [2000] }]
trees = 500
fixed = [{ object = "crate", x = 100, y = 2100 }]
"#,
        )
        .unwrap();
        let laid = plan(&t, 7, None);
        let down = laid.roads.iter().find(|r| !r.along).unwrap();
        assert_eq!((down.y, down.length), (1080, 2160));
        let mut diags = Vec::new();
        check_map_type("t", &t, &|_| true, &mut diags);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        // 200 trees per 5000 long at 720 high, three times as many at 2160.
        assert!(
            !text
                .iter()
                .any(|m| m.contains("rows[0]") || m.contains("fixed[0]") || m.contains("t.trees")),
            "{text:?}"
        );
        let low: MapTypeDef =
            toml::from_str("height = 500\nroads = [{ along = true, rows = [700] }]").unwrap();
        let mut diags = Vec::new();
        check_map_type("t", &low, &|_| true, &mut diags);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        for want in ["t.height: 720 to 65535", "t.roads[0].rows[0]: 80 to 640"] {
            assert!(text.iter().any(|m| m.starts_with(want)), "{want}: {text:?}");
        }
        // 720 high (unset) plans as it always has.
        let same: MapTypeDef = toml::from_str("roads = [{ count = 2 }]").unwrap();
        let with: MapTypeDef = toml::from_str("height = 720\nroads = [{ count = 2 }]").unwrap();
        assert_eq!(plan(&same, 3, None).roads, plan(&with, 3, None).roads);
    }

    /// A group's chance, vacant places and rooftops; hand placements filled by a group, linked.
    #[test]
    fn group_chances_and_hand_placements_are_checked() {
        let t: MapTypeDef = toml::from_str(
            r#"
fixed = [
  { group = "houses", x = 2000, y = 300, name = "first", chance = 80, spread = 40 },
  { group = "houses", x = 2400, y = 300, link = { to = "first", side = "right", gap = 30, pick = "different" } },
  { group = "nothing", x = 3000, y = 300, link = { to = "nobody", side = "up" } },
  { object = "crate", x = 3200, y = 300, name = "first", chance = 120, link = { to = "first", pick = "same" } },
]
[groups.houses]
count = 0
chance = 50
vacant = 150
members = [{ object = "smallHouse" }, { object = "tinyHouse", weight = 2 }]
rooftops = { chance = 60, object = "brickStack" }
[groups.crates]
members = [{ object = "crate" }]
rooftops = { chance = 50 }
"#,
        )
        .unwrap();
        assert_eq!(t.fixed[0].group.as_deref(), Some("houses"));
        assert_eq!(
            t.fixed[1].link.as_ref().unwrap().pick.as_deref(),
            Some("different")
        );
        let mut diags = Vec::new();
        check_map_type("t", &t, &|_| true, &mut diags);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        for want in [
            "t.groups.houses.vacant: a chance in 100",
            "t.groups.crates.rooftops: the group puts down no buildings",
            "t.fixed[2].group: \"nothing\" is not a group of this map type.",
            "t.fixed[2].link.to: no placement is named \"nobody\".",
            "t.fixed[2].link.side: one of right, left, above, below.",
            "t.fixed[3].chance: a chance in 100",
            "t.fixed[3].name: \"first\" names another placement too.",
            "t.fixed[3].link.to: a placement can't be linked to itself.",
            "t.fixed[3].link.pick: \"same\" picks among a group's members",
        ] {
            assert!(text.iter().any(|m| m.starts_with(want)), "{want}: {text:?}");
        }
        assert!(
            !text
                .iter()
                .any(|m| (m.starts_with("t.fixed[0]") && !m.contains(".name:"))
                    || m.starts_with("t.fixed[1]")
                    || m.contains("groups.houses.chance")),
            "{text:?}"
        );
    }

    /// Rules nothing can meet are noted.
    #[test]
    fn rules_nothing_meets_are_noted() {
        let t: MapTypeDef = toml::from_str(
            r#"
[groups.squeezed]
members = [{ object = "hayBale" }]
count = 5
spacing = 500
area = { from = 1000, to = 1100, top = 300, bottom = 350 }
[groups.backwards]
members = [{ object = "hayBale" }]
area = { from = 2000, to = 1000 }
edge_distance = { min = 400 }
[groups.shaped]
members = [{ object = "hayBale" }]
shape = { kind = "star" }
pattern = { kind = "spiral" }
mask = "map/nowhere.png"
by_parent = { oak = { pattern = "zigzag" } }
line = { around = "none", shape = { kind = "polygon", points = [[0, 0], [1, 1]] } }
[groups.none]
members = [{ tree = 3 }]
count = 0
[groups.none.children.mushrooms]
members = [{ object = "prop" }]
on_parent = true
"#,
        )
        .unwrap();
        let mut diags = Vec::new();
        check_map_type("t", &t, &|_| true, &mut diags);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        for want in [
            "t.groups.squeezed: spacing 500 is wider than its area",
            "t.groups.backwards.area: from is past to",
            "t.groups.backwards.edge_distance.min: from both the top and the bottom edges",
            "t.groups.none.children: the group puts down none",
            "t.groups.shaped.shape.kind: rect, ellipse, polygon, blob or band.",
            "t.groups.shaped.pattern.kind: grid, rows or staggered.",
            "t.groups.shaped.by_parent: for a child group",
            "t.groups.shaped.by_parent.oak.pattern: ring, cluster, scatter or line.",
            "t.groups.shaped.line: round a group (around) or along a shape (shape), one of them.",
            "t.groups.none.children.mushrooms: on_parent puts them on each tree's trunk",
        ] {
            assert!(text.iter().any(|m| m.starts_with(want)), "{want}: {text:?}");
        }
    }
}
