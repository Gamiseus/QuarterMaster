//! Ground that is held and where the enemy comes from: what a map type's areas and its groups'
//! pieces can carry (`zone`, `spawns`, `garrison`, `objective`), the areas drawn on a map type
//! (`[[map_types.<id>.areas]]`), and `qm.toml`'s `[[spawn_zones]]`. `zones_runtime.lua` runs them.

use super::campaign::{resolve_where, Where};
use super::waves::{resolve_waves, WaveDef, WaveUnitDef, WaveVehicleDef};
use super::{vanilla, ObjectiveDef, ObjectiveTarget, PlaceAt, PlaceDef};
use crate::manifest::{DiagnosticSeverity, ManifestDiagnostic};
use serde::{Deserialize, Serialize};

/// Who holds a zone at the start.
pub const ZONE_SIDES: &[&str] = &["axis", "allied"];

/// What a spawned group is told to do.
pub const SPAWN_ORDERS: &[&str] = &["hold", "attack", "patrol"];
/// How a group with a patrol meets the enemy (`QM.AI.CONTACT`), and how its spots go round.
pub const ORDER_CONTACTS: &[&str] = &["engage", "hold", "fall_back", "ignore"];
pub const ORDER_LOOPS: &[&str] = &["round", "back"];

/// `orders`: one of `SPAWN_ORDERS`, or a patrol in full.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum GroupOrders {
    Name(String),
    Patrol(Box<PatrolOrders>),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PatrolOrders {
    pub patrol: Option<PatrolSpots>,
    pub r#loop: Option<String>,
    pub pause: Option<f64>,
    pub contact: Option<String>,
    pub calm: Option<f64>,
    pub hear: Option<f64>,
    pub retreat: Option<f64>,
    pub morale: Option<f64>,
    pub sight: Option<SightOrders>,
    pub track: Option<TrackOrders>,
}

/// `sight`: true, an angle, or `{ angle, near, alert, hear }` (`QM.AI.sight`).
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum SightOrders {
    On(bool),
    Angle(f64),
    How(SightHow),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SightHow {
    pub angle: Option<f64>,
    pub near: Option<f64>,
    pub alert: Option<f64>,
    pub hear: Option<f64>,
}

/// `track`: true, or how near a print he has to come, in pixels.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum TrackOrders {
    On(bool),
    Reach(f64),
}

/// How many spots of its own area, or the spots.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum PatrolSpots {
    Count(i64),
    Spots(Vec<[f64; 2]>),
}

/// `retake`: true, how many go, or `{ count, delay, within }`.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Retake {
    On(bool),
    Count(i64),
    How(RetakeHow),
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RetakeHow {
    pub count: Option<i64>,
    pub delay: Option<f64>,
    pub within: Option<f64>,
}

fn check_orders(at: &str, o: &GroupOrders, diags: &mut Vec<ManifestDiagnostic>) {
    let p = match o {
        GroupOrders::Name(n) => {
            if !SPAWN_ORDERS.contains(&n.as_str()) {
                error(
                    diags,
                    format!(
                        "{at}.orders: {}, or a table with a patrol; the game's own AI when left out.",
                        SPAWN_ORDERS.join(", ")
                    ),
                );
            }
            return;
        }
        GroupOrders::Patrol(p) => p,
    };
    match &p.patrol {
        Some(PatrolSpots::Count(n)) if !(2..=12).contains(n) => {
            error(diags, format!("{at}.orders.patrol: 2 to 12 spots."))
        }
        Some(PatrolSpots::Spots(s)) if s.len() < 2 => error(
            diags,
            format!("{at}.orders.patrol: two spots or more, each [x, y]."),
        ),
        _ => {}
    }
    for (k, v, all) in [
        ("loop", &p.r#loop, ORDER_LOOPS),
        ("contact", &p.contact, ORDER_CONTACTS),
    ] {
        if v.as_ref().is_some_and(|v| !all.contains(&v.as_str())) {
            error(diags, format!("{at}.orders.{k}: {}.", all.join(", ")));
        }
    }
    for (k, v) in [
        ("pause", p.pause),
        ("calm", p.calm),
        ("hear", p.hear),
        ("morale", p.morale),
    ] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            error(diags, format!("{at}.orders.{k}: 0 or more."));
        }
    }
    if p.retreat.is_some_and(|v| !(0.0..=100.0).contains(&v)) {
        error(
            diags,
            format!("{at}.orders.retreat: health in 100, 0 to 100."),
        );
    }
    let how = match &p.sight {
        Some(SightOrders::Angle(a)) => SightHow {
            angle: Some(*a),
            ..SightHow::default()
        },
        Some(SightOrders::How(h)) => h.clone(),
        _ => SightHow::default(),
    };
    if how.angle.is_some_and(|v| !(10.0..=360.0).contains(&v)) {
        error(
            diags,
            format!("{at}.orders.sight: an angle of 10 to 360 degrees."),
        );
    }
    let track = match &p.track {
        Some(TrackOrders::Reach(v)) => Some(*v),
        _ => None,
    };
    for (k, v) in [
        ("sight.near", how.near),
        ("sight.alert", how.alert),
        ("sight.hear", how.hear),
        ("track", track),
    ] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            error(diags, format!("{at}.orders.{k}: 0 or more."));
        }
    }
}

/// `side`, and for the player's side its own units and classes, as an ability's reinforcements.
fn check_group(
    at: &str,
    side: Option<&str>,
    units: &[WaveUnitDef],
    vehicles: &[WaveVehicleDef],
    diags: &mut Vec<ManifestDiagnostic>,
) {
    match side {
        None | Some("axis") => return check_units(at, units, vehicles, diags),
        Some("allied") => {}
        Some(_) => return error(diags, format!("{at}.side: {}.", ZONE_SIDES.join(" or "))),
    }
    if units.is_empty() && vehicles.is_empty() {
        error(
            diags,
            format!("{at}: no units and no vehicles, so nobody comes."),
        );
    }
    for (i, u) in units.iter().enumerate() {
        if vanilla::spawn_tag(super::Side::Allied, &u.unit).is_none() {
            error(
                diags,
                format!(
                    "{at}.units[{i}].unit: \"{}\" is not a unit of the player's side ({}).",
                    u.unit,
                    vanilla::spawn_units(super::Side::Allied).join(", ")
                ),
            );
        }
        if let Some(c) = u.class.as_ref().filter(|c| !vanilla::is_spec(c)) {
            let all: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
            error(
                diags,
                format!(
                    "{at}.units[{i}].class: \"{c}\" is not a class ({}).",
                    all.join(", ")
                ),
            );
        }
    }
    for (i, v) in vehicles.iter().enumerate() {
        let what = if vanilla::vehicle_spawn(&v.tag).is_none() {
            "is not a vehicle the game spawns, so none comes"
        } else if vanilla::vehicle_side(&v.tag) == Some(super::Side::Allied) {
            continue;
        } else {
            "is the enemy's and comes as an enemy"
        };
        let mut own = vanilla::vehicles(super::Side::Allied).to_vec();
        own.retain(|t| vanilla::vehicle_spawn(t).is_some());
        warn(
            diags,
            format!(
                "{at}.vehicles[{i}].tag: \"{}\" {what}. The player's side has {}.",
                v.tag,
                own.join(", ")
            ),
        );
    }
}

/// `zone = { name, owner, take, need, radius, show, taken_text, lost_text }`.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapZone {
    pub name: Option<String>,
    pub owner: Option<String>,
    pub take: Option<f64>,
    pub need: Option<i64>,
    pub radius: Option<f64>,
    pub show: Option<bool>,
    pub taken_text: Option<String>,
    pub lost_text: Option<String>,
    pub retake: Option<Retake>,
}

/// `garrison = { units, vehicles, radius, hold }`: who stands there as the battle starts.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapGarrison {
    #[serde(default)]
    pub units: Vec<WaveUnitDef>,
    #[serde(default)]
    pub vehicles: Vec<WaveVehicleDef>,
    pub radius: Option<f64>,
    pub hold: Option<bool>,
    pub orders: Option<GroupOrders>,
    pub side: Option<String>,
}

/// `spawns = { units, vehicles, every, ... }`: enemy groups that come out of it.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapSpawns {
    #[serde(default)]
    pub units: Vec<WaveUnitDef>,
    #[serde(default)]
    pub vehicles: Vec<WaveVehicleDef>,
    pub radius: Option<f64>,
    /// Seconds between groups, and before the first (every unless set).
    pub every: Option<f64>,
    pub first: Option<f64>,
    pub max_alive: Option<i64>,
    pub total: Option<i64>,
    pub chance: Option<f64>,
    /// None of the squad within this many pixels.
    pub clear: Option<f64>,
    pub unseen: Option<bool>,
    pub off_screen: Option<bool>,
    pub orders: Option<GroupOrders>,
    /// Whose soldiers they are: the enemy's (axis) unless set.
    pub side: Option<String>,
    /// Only while that side holds this zone.
    pub zone: Option<String>,
}

/// `objective = { kind, ... }`: a condition's objective, at the piece or in the area.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapObjective {
    pub kind: String,
    pub id: Option<String>,
    pub title: Option<String>,
    pub radius: Option<f64>,
    pub minutes: Option<f64>,
    pub seconds: Option<f64>,
    pub reward: Option<f64>,
    pub fail: Option<f64>,
    pub text: Option<String>,
    pub met_text: Option<String>,
    pub failed_text: Option<String>,
    pub from: Option<PlaceAt>,
    pub unit: Option<String>,
    pub vehicle: Option<String>,
    pub name: Option<String>,
}

/// One of a map type's `areas`: a box by its sides, or a circle.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MapAreaDef {
    pub name: Option<String>,
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub radius: Option<f64>,
    pub kind: Option<String>,
    #[serde(default)]
    pub effects: Vec<String>,
    pub obstacle: Option<bool>,
    pub margin: Option<f64>,
    pub chance: Option<f64>,
    pub r#where: Option<Where>,
    pub zone: Option<MapZone>,
    pub spawns: Option<MapSpawns>,
    pub garrison: Option<MapGarrison>,
    pub objective: Option<MapObjective>,
}

/// One `[[spawn_zones]]` entry: an area and `spawns`' keys.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpawnZoneDef {
    pub id: Option<String>,
    pub area: Option<SpawnArea>,
    pub r#where: Option<Where>,
    #[serde(default)]
    pub units: Vec<WaveUnitDef>,
    #[serde(default)]
    pub vehicles: Vec<WaveVehicleDef>,
    pub every: Option<f64>,
    pub first: Option<f64>,
    pub max_alive: Option<i64>,
    pub total: Option<i64>,
    pub chance: Option<f64>,
    pub clear: Option<f64>,
    pub unseen: Option<bool>,
    pub off_screen: Option<bool>,
    pub orders: Option<GroupOrders>,
    pub side: Option<String>,
    pub zone: Option<String>,
}

/// A spawn zone's `area`: a box by its sides, or a circle.
#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SpawnArea {
    pub from: Option<f64>,
    pub to: Option<f64>,
    pub top: Option<f64>,
    pub bottom: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub radius: Option<f64>,
}

fn error(diags: &mut Vec<ManifestDiagnostic>, m: String) {
    diags.push(ManifestDiagnostic::error(m));
}

fn warn(diags: &mut Vec<ManifestDiagnostic>, m: String) {
    diags.push(ManifestDiagnostic::warning(m));
}

fn more_than_0(at: &str, key: &str, v: Option<f64>, diags: &mut Vec<ManifestDiagnostic>) {
    if v.is_some_and(|v| !v.is_finite() || v <= 0.0) {
        error(diags, format!("{at}.{key}: more than 0."));
    }
}

/// Units and vehicles, checked as a wave's.
fn check_units(
    at: &str,
    units: &[WaveUnitDef],
    vehicles: &[WaveVehicleDef],
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let from = diags.len();
    let wave = WaveDef {
        units: units.to_vec(),
        vehicles: vehicles.to_vec(),
        ..WaveDef::default()
    };
    let _ = resolve_waves(at, &[wave], None, diags);
    let numbered = format!("{at}[0]");
    for d in &mut diags[from..] {
        d.message = d.message.replace(&numbered, at);
    }
}

/// A box's sides, or a circle's middle and radius: which it is, and that it is somewhere.
#[allow(clippy::too_many_arguments)]
fn check_sides(
    at: &str,
    a: &SpawnArea,
    length: f64,
    height: f64,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    let circle = a.radius.is_some() || a.x.is_some() || a.y.is_some();
    let sides = [a.from, a.to, a.top, a.bottom];
    if circle {
        if a.x.is_none() || a.y.is_none() || a.radius.is_none() {
            error(
                diags,
                format!("{at}: a circle needs x, y and radius; a box from, to, top and bottom."),
            );
        } else if sides.iter().any(|v| v.is_some()) {
            warn(
                diags,
                format!("{at}: both a circle and a box's sides; the circle is used."),
            );
        }
        more_than_0(at, "radius", a.radius, diags);
        return;
    }
    let (x0, x1) = (a.from.unwrap_or(0.0), a.to.unwrap_or(length));
    let (y0, y1) = (a.top.unwrap_or(0.0), a.bottom.unwrap_or(height));
    if x1 <= x0 {
        error(diags, format!("{at}: to must be more than from."));
    }
    if y1 <= y0 {
        error(diags, format!("{at}: bottom must be more than top."));
    }
    if x0 > length || y0 > height {
        warn(
            diags,
            format!("{at}: off the map ({length} long, {height} high)."),
        );
    }
}

fn check_zone(at: &str, z: &MapZone, diags: &mut Vec<ManifestDiagnostic>) {
    let (count, delay, within) = match &z.retake {
        Some(Retake::Count(n)) => (Some(*n), None, None),
        Some(Retake::How(h)) => (h.count, h.delay, h.within),
        _ => (None, None, None),
    };
    if count.is_some_and(|n| n < 1) {
        error(diags, format!("{at}.retake: 1 soldier or more."));
    }
    more_than_0(&format!("{at}.retake"), "delay", delay, diags);
    more_than_0(&format!("{at}.retake"), "within", within, diags);
    let at = format!("{at}.zone");
    if let Some(o) = &z.owner {
        if !ZONE_SIDES.contains(&o.as_str()) {
            error(
                diags,
                format!("{at}.owner: axis or allied; nobody's when left out."),
            );
        }
    }
    more_than_0(&at, "take", z.take, diags);
    more_than_0(&at, "radius", z.radius, diags);
    if z.need.is_some_and(|n| n < 1) {
        error(diags, format!("{at}.need: 1 or more soldiers."));
    }
}

fn check_spawns(at: &str, s: &MapSpawns, diags: &mut Vec<ManifestDiagnostic>) {
    check_group(at, s.side.as_deref(), &s.units, &s.vehicles, diags);
    more_than_0(at, "every", s.every, diags);
    more_than_0(at, "radius", s.radius, diags);
    for (k, v) in [("first", s.first), ("clear", s.clear)] {
        if v.is_some_and(|v| !v.is_finite() || v < 0.0) {
            error(diags, format!("{at}.{k}: 0 or more."));
        }
    }
    for (k, v) in [("max_alive", s.max_alive), ("total", s.total)] {
        if v.is_some_and(|v| v < 1) {
            error(diags, format!("{at}.{k}: 1 or more."));
        }
    }
    if s.max_alive.is_some_and(|n| n > 60) {
        warn(
            diags,
            format!("{at}.max_alive: more than 60 at once from one zone slows the game down."),
        );
    }
    if s.chance.is_some_and(|c| !(0.0..=100.0).contains(&c)) {
        error(diags, format!("{at}.chance: a chance in 100, 0 to 100."));
    }
    if let Some(o) = &s.orders {
        check_orders(at, o, diags);
    }
}

/// An objective at a piece (its member's object) or, with `piece` none, in an area.
fn check_objective(
    at: &str,
    o: &MapObjective,
    piece: Option<Option<&str>>,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    if o.kind == "destroy" && piece.is_none() {
        error(diags, format!("{at}.objective.kind: destroy is for a group's member or a placement, the piece to destroy; an area has none."));
        return;
    }
    let target = match (o.kind.as_str(), piece) {
        ("timer", _) => None,
        ("destroy", Some(object)) => Some(ObjectiveTarget::Object(Box::new(PlaceDef {
            object: Some(object.unwrap_or("prop").to_string()),
            ..PlaceDef::default()
        }))),
        _ => Some(ObjectiveTarget::Point([0.0, 0.0])),
    };
    let def = ObjectiveDef {
        kind: o.kind.clone(),
        target,
        radius: o.radius,
        minutes: o.minutes,
        seconds: o.seconds,
        reward: o.reward,
        fail: o.fail,
        text: o.text.clone(),
        met_text: o.met_text.clone(),
        failed_text: o.failed_text.clone(),
        from: o.from.clone(),
        unit: o.unit.clone(),
        vehicle: o.vehicle.clone(),
        name: o.name.clone(),
    };
    super::check_objective(at, &def, diags);
}

/// What a piece or an area carries, checked. `piece`: the member's object, none for an area.
pub(super) fn check_carried(
    at: &str,
    zone: Option<&MapZone>,
    spawns: Option<&MapSpawns>,
    garrison: Option<&MapGarrison>,
    objective: Option<&MapObjective>,
    piece: Option<Option<&str>>,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    if let Some(z) = zone {
        check_zone(at, z, diags);
    }
    if let Some(s) = spawns {
        check_spawns(&format!("{at}.spawns"), s, diags);
    }
    if let Some(g) = garrison {
        let at = format!("{at}.garrison");
        check_group(&at, g.side.as_deref(), &g.units, &g.vehicles, diags);
        if let Some(o) = &g.orders {
            check_orders(&at, o, diags);
        }
        more_than_0(&at, "radius", g.radius, diags);
    }
    if let Some(o) = objective {
        check_objective(at, o, piece, diags);
    }
}

/// A map type's areas, checked.
pub(super) fn check_areas(
    at: &str,
    areas: &[MapAreaDef],
    length: f64,
    height: f64,
    diags: &mut Vec<ManifestDiagnostic>,
) {
    for (i, a) in areas.iter().enumerate() {
        let at = format!("{at}.areas[{i}]");
        let shape = SpawnArea {
            from: a.from,
            to: a.to,
            top: a.top,
            bottom: a.bottom,
            x: a.x,
            y: a.y,
            radius: a.radius,
        };
        check_sides(&at, &shape, length, height, diags);
        if let Some(n) = &a.name {
            if areas[..i].iter().any(|b| b.name.as_ref() == Some(n)) {
                error(diags, format!("{at}.name: \"{n}\" names another area too."));
            }
        }
        if a.chance.is_some_and(|c| !(0.0..=100.0).contains(&c)) {
            error(diags, format!("{at}.chance: a chance in 100, 0 to 100."));
        }
        if a.margin.is_some_and(|m| m < 0.0) {
            error(diags, format!("{at}.margin: 0 or more pixels."));
        }
        if a.margin.is_some() && a.obstacle != Some(true) {
            warn(diags, format!("{at}.margin: only with obstacle = true."));
        }
        if let Some(w) = &a.r#where {
            let _ = resolve_where(&format!("{at}.where"), w, diags);
        }
        check_carried(
            &at,
            a.zone.as_ref(),
            a.spawns.as_ref(),
            a.garrison.as_ref(),
            a.objective.as_ref(),
            None,
            diags,
        );
        if let Some(z) = a.spawns.as_ref().and_then(|s| s.zone.as_ref()) {
            if !areas
                .iter()
                .any(|b| b.zone.is_some() && b.name.as_ref() == Some(z))
            {
                warn(diags, format!("{at}.spawns.zone: no area named \"{z}\" with a zone here; a zone made in Lua must have that id, or nothing comes."));
            }
        }
    }
}

/// `qm.toml`'s `[[spawn_zones]]`, checked; false when one has an error.
pub fn check_spawn_zones(list: &[SpawnZoneDef], diags: &mut Vec<ManifestDiagnostic>) -> bool {
    let from = diags.len();
    for (i, z) in list.iter().enumerate() {
        let at = format!("spawn_zones[{i}]");
        if let Some(a) = &z.area {
            check_sides(&format!("{at}.area"), a, 65535.0, 65535.0, diags);
        }
        if let Some(id) = &z.id {
            if list[..i].iter().any(|b| b.id.as_ref() == Some(id)) {
                error(
                    diags,
                    format!("{at}.id: \"{id}\" is another spawn zone's too."),
                );
            }
        }
        if let Some(w) = &z.r#where {
            let _ = resolve_where(&format!("{at}.where"), w, diags);
        }
        let s = MapSpawns {
            units: z.units.clone(),
            vehicles: z.vehicles.clone(),
            radius: None,
            every: z.every,
            first: z.first,
            max_alive: z.max_alive,
            total: z.total,
            chance: z.chance,
            clear: z.clear,
            unseen: z.unseen,
            off_screen: z.off_screen,
            orders: z.orders.clone(),
            side: z.side.clone(),
            zone: z.zone.clone(),
        };
        check_spawns(&at, &s, diags);
    }
    !diags[from..]
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error)
}

/// The schema of units and vehicles, as a wave's.
fn units_schema(props: &mut serde_json::Map<String, serde_json::Value>) {
    let mut units: Vec<&str> = vanilla::variants(super::Side::Axis)
        .iter()
        .map(|(v, _)| *v)
        .collect();
    for u in vanilla::spawn_units(super::Side::Allied) {
        if !units.contains(&u) {
            units.push(u);
        }
    }
    let classes: Vec<&str> = vanilla::SPECS.iter().map(|(k, _)| *k).collect();
    let count = serde_json::json!({ "oneOf": [{ "type": "integer", "minimum": 1 }, { "type": "array", "items": { "type": "integer", "minimum": 0 }, "minItems": 2, "maxItems": 2 }], "description": "How many: a number, or [min, max] drawn each time (1)." });
    props.insert("units".into(), serde_json::json!({ "type": "array", "description": "The soldiers: each a unit, how many, and a class or weapon if not the unit's own.", "items": {
        "type": "object", "additionalProperties": false, "required": ["unit"], "properties": {
            "unit": { "enum": units, "description": "One of the enemy's units, or with side = \"allied\" of the player's side." },
            "count": count.clone(),
            "class": { "enum": classes, "description": "For the enemy gunner or sniper, with the game's weapon for it unless weapon is set; with side = \"allied\" any class." },
            "weapon": { "type": "string", "description": "A weapon's tag, in place of the unit's own." } } } }));
    props.insert("vehicles".into(), serde_json::json!({ "type": "array", "description": "The vehicles: each a tag and how many.", "items": {
        "type": "object", "additionalProperties": false, "required": ["tag"], "properties": {
            "tag": { "type": "string", "description": "A vehicle's tag of their side, such as panzer." }, "count": count } } }));
}

fn side_schema() -> serde_json::Value {
    serde_json::json!({ "enum": ZONE_SIDES, "description": "Whose soldiers they are: axis (the enemy's, the default) or allied (the player's side, led by the AI, with that side's units and classes)." })
}

fn orders_schema() -> serde_json::Value {
    serde_json::json!({ "oneOf": [
        { "enum": SPAWN_ORDERS },
        { "type": "object", "additionalProperties": false, "properties": {
            "patrol": { "oneOf": [{ "type": "integer", "minimum": 2, "maximum": 12 }, { "type": "array", "minItems": 2, "items": { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 } }], "description": "The spots they walk between: each [x, y] in pixels along and down the map, or how many spots of their own area (4)." },
            "loop": { "enum": ORDER_LOOPS, "description": "round (from the last spot on to the first, the default) or back (there and back)." },
            "pause": { "type": "number", "minimum": 0, "description": "Seconds they stop at each spot (3)." },
            "contact": { "enum": ORDER_CONTACTS, "description": "On meeting an enemy: engage (the game's own AI has them until it is over, the default), hold (they stand and fight), fall_back (they make room first) or ignore." },
            "calm": { "type": "number", "minimum": 0, "description": "Seconds without an enemy before they go on with the patrol (6)." },
            "hear": { "type": "number", "minimum": 0, "description": "They go and look at the enemy's shots, and at any explosion, within this many pixels (unset: they don't)." },
            "retreat": { "type": "number", "minimum": 0, "maximum": 100, "description": "A soldier with less health than this, in 100, goes back to where he came in and stays (unset: he doesn't)." },
            "morale": { "type": "number", "minimum": 0, "description": "The same for one whose morale falls below this." },
            "sight": { "oneOf": [{ "type": "boolean" }, { "type": "number", "minimum": 10, "maximum": 360 }, { "type": "object", "additionalProperties": false, "properties": {
                "angle": { "type": "number", "minimum": 10, "maximum": 360, "description": "How wide they see, in degrees (110)." },
                "near": { "type": "number", "minimum": 0, "description": "Pixels within which they notice anyone, behind them too (60)." },
                "alert": { "type": "number", "minimum": 0, "description": "Seconds they look all round after a fight, a wound or a shot near by (8)." },
                "hear": { "type": "number", "minimum": 0, "description": "How near a shot has to be for that, in pixels (500)." } } }], "description": "The soldiers see only what is ahead of them: true, how wide in degrees, or a table. Unset, all round, as in the game." },
            "track": { "oneOf": [{ "type": "boolean" }, { "type": "number", "minimum": 0 }], "description": "They follow the enemy's prints they come on (QM.AI.tracks makes them): true (within 60 pixels) or how near." } } }
    ], "description": "hold (stay where they came in, fighting), attack (go to the nearest enemy), patrol (walk between spots of their own area together), or a table with a patrol in full. Left out, the game's own AI has them." })
}

fn spawns_props() -> serde_json::Map<String, serde_json::Value> {
    let mut props = serde_json::Map::new();
    units_schema(&mut props);
    let mut put = |k: &str, v: serde_json::Value| {
        props.insert(k.into(), v);
    };
    put(
        "every",
        serde_json::json!({ "type": "number", "exclusiveMinimum": 0, "description": "Seconds between groups (45)." }),
    );
    put(
        "first",
        serde_json::json!({ "type": "number", "minimum": 0, "description": "Seconds into the battle before the first (every's)." }),
    );
    put(
        "max_alive",
        serde_json::json!({ "type": "integer", "minimum": 1, "description": "The most of its soldiers and vehicles alive at once; a group is cut to fit (8)." }),
    );
    put(
        "total",
        serde_json::json!({ "type": "integer", "minimum": 1, "description": "The most it sends in a battle (no limit)." }),
    );
    put(
        "chance",
        serde_json::json!({ "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that a group comes each time it is due (100)." }),
    );
    put(
        "clear",
        serde_json::json!({ "type": "number", "minimum": 0, "description": "Nothing comes within this many pixels of a soldier of the squad (600)." }),
    );
    put(
        "unseen",
        serde_json::json!({ "type": "boolean", "description": "Only where no soldier of the squad has a clear line of sight within 1500 pixels." }),
    );
    put(
        "off_screen",
        serde_json::json!({ "type": "boolean", "description": "Only off the screen as the player has it." }),
    );
    put("orders", orders_schema());
    put("side", side_schema());
    put(
        "zone",
        serde_json::json!({ "type": "string", "description": "Only while their side holds this zone: an area's name, or a zone's id in Lua. Beside a zone of its own, that one." }),
    );
    props
}

/// The map type's and qm.toml's schema definitions: `map_zone`, `map_spawns`, `map_garrison`,
/// `map_objective` and `spawn_zone`.
pub(crate) fn schema_defs(
    objective: &serde_json::Value,
    where_block: serde_json::Value,
) -> Vec<(&'static str, serde_json::Value)> {
    let radius = |what: &str| serde_json::json!({ "type": "number", "exclusiveMinimum": 0, "description": format!("On a piece: {what} within this many pixels of it (150). An area uses its own shape.") });
    let mut spawns = spawns_props();
    spawns.insert("radius".into(), radius("they come in"));
    let mut garrison = serde_json::Map::new();
    units_schema(&mut garrison);
    garrison.insert("radius".into(), radius("they stand"));
    garrison.insert("side".into(), side_schema());
    garrison.insert("orders".into(), orders_schema());
    garrison.insert("hold".into(), serde_json::json!({ "type": "boolean", "description": "They stay where they are, still fighting (true); false leaves them to the game's own AI." }));
    let mut own = spawns_props();
    own.insert("id".into(), serde_json::json!({ "type": "string", "description": "Its name: \"<mod id>:<id>\" in Lua. Its place in the list unless set." }));
    own.insert("where".into(), where_block);
    own.insert("area".into(), serde_json::json!({ "type": "object", "additionalProperties": false, "description": "Where they come in: a box by its sides, from and to along the map, top and bottom down from the top edge (a side left out is the map's own edge), or a circle, x, y and radius. The whole map unless set.", "properties": {
        "from": { "type": "number", "description": "Where its left side is, in pixels along the map (0)." },
        "to": { "type": "number", "description": "Where its right side is (the far end unless set)." },
        "top": { "type": "number", "description": "Where its top side is, in pixels down from the top edge (0)." },
        "bottom": { "type": "number", "description": "Where its bottom side is (the bottom edge unless set)." },
        "x": { "type": "number", "description": "A circle's middle, pixels along the map." },
        "y": { "type": "number", "description": "A circle's middle, pixels down from the top edge." },
        "radius": { "type": "number", "exclusiveMinimum": 0, "description": "A circle's radius." } } }));
    // A condition's objective, without the target: that is the piece or the area.
    let mut o = objective.clone();
    if let Some(m) = o.as_object_mut() {
        m.insert("description".into(), "What the squad has to do here: a battle condition's objective with this piece or area as its target, begun as the battle starts. The battle's XP is multiplied by reward (2) when it is met and by fail (0) when it is not. On a group's member it is at one of its pieces. Needs \"objectives\" in qm_features.".into());
        if let Some(props) = m.get_mut("properties").and_then(|p| p.as_object_mut()) {
            props.remove("target");
            props.insert("id".into(), serde_json::json!({ "type": "string", "description": "Its id in Lua (QM.Objectives.get); the area's name unless set." }));
            props.insert("title".into(), serde_json::json!({ "type": "string", "description": "Its name in the lines on screen; the area's name unless set." }));
            props.insert("radius".into(), radius("it counts"));
        }
    }
    vec![
        (
            "map_zone",
            serde_json::json!({ "type": "object", "additionalProperties": false, "description": "Ground a side holds: the side alone in it with enough soldiers takes it. Its edge and name are drawn in its owner's colour, and zone_taken(id, side, was) is sent when it changes hands. {} is enough: nobody's at the start. Needs \"zones\" in qm_features.", "properties": {
            "name": { "type": "string", "description": "What it is called on the map and on screen; the area's name unless set." },
            "owner": { "enum": ZONE_SIDES, "description": "Who holds it at the start (nobody unless set)." },
            "take": { "type": "number", "exclusiveMinimum": 0, "description": "Seconds a side has to be alone in it to take it (15)." },
            "need": { "type": "integer", "minimum": 1, "description": "How many of its soldiers that takes (1)." },
            "radius": radius("its ground is"),
            "show": { "type": "boolean", "description": "Drawn on the map, with a line on screen when the player's side takes or loses it (true)." },
            "taken_text": { "type": "string", "description": "The line on screen when the squad's side takes it (its name and \"taken\")." },
            "lost_text": { "type": "string", "description": "The line on screen when the squad's side loses it (its name and \"lost\")." },
            "retake": { "oneOf": [{ "type": "boolean" }, { "type": "integer", "minimum": 1 }, { "type": "object", "additionalProperties": false, "properties": {
                "count": { "type": "integer", "minimum": 1, "description": "How many are on their way at once (4)." },
                "delay": { "type": "number", "exclusiveMinimum": 0, "description": "Seconds after it is lost before they go, and between tries (20)." },
                "within": { "type": "number", "exclusiveMinimum": 0, "description": "Only soldiers within this many pixels go (2500)." } } }], "description": "The side it began with (the enemy when nobody had it) sends AI-led soldiers already on the map to win it back whenever it does not hold it: true, how many, or how. zone_retake(id, side, count) is sent as they go." } } }),
        ),
        (
            "map_spawns",
            serde_json::json!({ "type": "object", "additionalProperties": false, "description": "Enemy groups that come out of it while the battle goes on: a piece's stop when it is destroyed, and beside a zone they come only while their side holds it. zone_spawned(id, soldiers, vehicles) is sent for each. Needs \"spawn_zones\" in qm_features.", "properties": spawns }),
        ),
        (
            "map_garrison",
            serde_json::json!({ "type": "object", "additionalProperties": false, "description": "The enemy's soldiers and vehicles there as the battle starts.", "properties": garrison }),
        ),
        ("map_objective", o),
        (
            "spawn_zone",
            serde_json::json!({ "type": "object", "additionalProperties": false, "properties": own }),
        ),
    ]
}

/// The schema of a map type's `areas`.
pub(crate) fn areas_schema(where_block: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "type": "array", "description": "Areas drawn on the map: a box by its sides (from and to along the map, top and bottom down from the top edge; a side left out is the map's own edge) or a circle (x, y, radius). Each is listed for Lua by kind (QM.Maps.areas) and can slow or help whoever is inside (effects), be walked round (obstacle), be fought over (zone), send out enemy groups (spawns), start with soldiers in it (garrison) or be the squad's objective. Needs \"map_groups\" in qm_features.", "items": {
        "type": "object", "additionalProperties": false, "properties": {
            "name": { "type": "string", "description": "Its name: its zone's and objective's id, and what the map editor calls it." },
            "from": { "type": "number", "description": "A box: where its left side is, in pixels along the map from the squad's start (0)." },
            "to": { "type": "number", "description": "A box: where its right side is, in pixels along the map (the far end unless set)." },
            "top": { "type": "number", "description": "A box: where its top side is, in pixels down from the top edge (0)." },
            "bottom": { "type": "number", "description": "A box: where its bottom side is, in pixels down from the top edge (the bottom edge unless set)." },
            "x": { "type": "number", "description": "A circle: its middle, in pixels along the map." },
            "y": { "type": "number", "description": "A circle: its middle, in pixels down from the top edge." },
            "radius": { "type": "number", "exclusiveMinimum": 0, "description": "A circle: how far it reaches from its middle, in pixels." },
            "kind": { "type": "string", "description": "What it is, for Lua (QM.Maps.areas): impassable, water, or a name of your own (area unless set)." },
            "effects": { "type": "array", "items": { "type": "string" }, "description": "Buffs held by the soldiers inside." },
            "obstacle": { "type": "boolean", "description": "true: the game's steering takes soldiers round it as it does round a fire (QM.Obstacles). Needs obstacles in qm_features." },
            "margin": { "type": "number", "minimum": 0, "description": "With obstacle: how far round the area soldiers keep clear, in pixels (0)." },
            "chance": { "type": "number", "minimum": 0, "maximum": 100, "description": "The chance in 100 that it is on a map at all, rolled for each seed (100)." },
            "where": where_block,
            "zone": { "$ref": "#/definitions/map_zone" },
            "spawns": { "$ref": "#/definitions/map_spawns" },
            "garrison": { "$ref": "#/definitions/map_garrison" },
            "objective": { "$ref": "#/definitions/map_objective" } } } })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn areas(toml: &str) -> Vec<String> {
        #[derive(Deserialize)]
        struct T {
            areas: Vec<MapAreaDef>,
        }
        let t: T = toml::from_str(toml).unwrap();
        let mut d = Vec::new();
        check_areas("t", &t.areas, 12600.0, 720.0, &mut d);
        d.into_iter().map(|d| d.message).collect()
    }

    #[test]
    fn areas_are_checked_with_what_they_carry() {
        let good = areas(
            "[[areas]]\nname = \"village\"\nfrom = 4000\nto = 5200\nzone = { owner = \"axis\" }\n\
             spawns = { units = [{ unit = \"base\", count = [2, 4] }], every = 30 }\n\
             garrison = { units = [{ unit = \"ss\", count = 3 }] }\n\
             objective = { kind = \"hold\", seconds = 60 }\n\
             [[areas]]\nx = 900\ny = 300\nradius = 80\nobstacle = true\nmargin = 10\n\
             spawns = { units = [{ unit = \"base\" }], zone = \"village\" }\n",
        );
        assert!(good.is_empty(), "{good:?}");
        let bad = areas(
            "[[areas]]\nfrom = 500\nto = 400\nzone = { owner = \"red\", take = 0 }\n\
             [[areas]]\nx = 5\nmargin = 4\nobjective = { kind = \"destroy\" }\n\
             [[areas]]\nname = \"a\"\nspawns = { units = [{ unit = \"para\" }], orders = \"run\", zone = \"b\", max_alive = 0 }\n\
             [[areas]]\nname = \"a\"\ngarrison = {}\n",
        );
        for want in [
            "t.areas[0]: to must be more than from",
            "t.areas[0].zone.owner",
            "t.areas[0].zone.take: more than 0",
            "t.areas[1]: a circle needs x, y and radius",
            "t.areas[1].margin: only with obstacle",
            "t.areas[1].objective.kind: destroy is for",
            "t.areas[2].spawns.units[0].unit: \"para\"",
            "t.areas[2].spawns.orders: hold, attack, patrol",
            "t.areas[2].spawns.max_alive: 1 or more",
            "t.areas[2].spawns.zone: no area named \"b\"",
            "t.areas[3].name: \"a\" names another",
            "t.areas[3].garrison: has no units",
        ] {
            assert!(bad.iter().any(|m| m.contains(want)), "{want}: {bad:#?}");
        }
    }

    #[test]
    fn orders_sides_and_retake_are_checked() {
        let good = areas(
            "[[areas]]\nname = \"a\"\nzone = { retake = true }\nspawns = { side = \"allied\", units = [{ unit = \"para\", class = \"medic\" }], orders = \"patrol\" }\n\
             [[areas]]\nname = \"b\"\nzone = { retake = { count = 3, delay = 10 } }\ngarrison = { units = [{ unit = \"ss\" }], orders = { patrol = [[1, 2], [3, 4]], loop = \"back\", contact = \"hold\", hear = 500, retreat = 30, sight = { angle = 90, near = 40 }, track = true } }\n",
        );
        assert!(good.is_empty(), "{good:?}");
        let bad = areas(
            "[[areas]]\nname = \"a\"\nzone = { retake = 0 }\nspawns = { side = \"allied\", units = [{ unit = \"ss\" }], orders = { patrol = 1, contact = \"run\", sight = 5, track = -1 } }\n",
        )
        .join("\n");
        for want in [
            "retake: 1 soldier or more",
            "\"ss\" is not a unit of the player's side",
            "patrol: 2 to 12 spots",
            "contact: engage, hold",
            "sight: an angle of 10 to 360",
            "track: 0 or more",
        ] {
            assert!(bad.contains(want), "{want}: {bad}");
        }
        let cars = areas(
            "[[areas]]\nname = \"a\"\nspawns = { side = \"allied\", vehicles = [{ tag = \"sherman\" }, { tag = \"shermann\" }, { tag = \"tiger\" }] }\n",
        );
        assert_eq!(cars.len(), 2, "{cars:?}");
        assert!(cars[0].contains("vehicles[1].tag: \"shermann\" is not a vehicle"));
        assert!(cars[1].contains("vehicles[2].tag: \"tiger\" is the enemy's"));
    }

    #[test]
    fn spawn_zones_are_checked() {
        #[derive(Deserialize)]
        struct T {
            spawn_zones: Vec<SpawnZoneDef>,
        }
        let t: T = toml::from_str(
            "[[spawn_zones]]\nid = \"a\"\narea = { from = 9000, top = 100, bottom = 400 }\nunits = [{ unit = \"base\", count = 4 }]\n\
             [[spawn_zones]]\nid = \"a\"\narea = { radius = 5 }\nchance = 200\n",
        )
        .unwrap();
        let mut d = Vec::new();
        assert!(
            check_spawn_zones(&t.spawn_zones[..1], &mut d) && d.is_empty(),
            "{d:?}"
        );
        assert!(!check_spawn_zones(&t.spawn_zones, &mut d));
        for want in [
            "[1].area: a circle needs",
            "[1].id: \"a\"",
            "[1].chance",
            "[1]: has no units",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
    }
}
