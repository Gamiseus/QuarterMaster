//! The Vehicles view in action: a vehicle's turrets stepped against target markers by the code
//! the game runs. QuarterMaster's turrets aim through `vehicles_runtime.lua` itself
//! (`QM.Vehicles`: `pick_target`, `can_take`, `step_turrets`), and the game's own turret through
//! copies of the game's turret code in `vehicle_run.lua`, kept the game's by a test. It runs on
//! the game's `lua51.dll`, so it needs the game folder. The mod's turrets go in as data only.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::vehicle_edit::VehicleEdits;
use crate::ops::vehicle_view::VehicleTurret;
use crate::service::Service;
use qm_schema::faction::vanilla;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

const HARNESS: &str = include_str!("vehicle_run.lua");
const MAX_SECONDS: f64 = 10.0;
const MAX_MARKERS: usize = 64;

/// A target marker, in game pixels from the vehicle's middle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TurretMarker {
    /// The turret it is for (`turret`: the game's own); none: one target for all.
    pub of: Option<String>,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TurretRunRequest {
    pub variant: Option<String>,
    /// The hull's angle, and the game turret's from the hull, in degrees.
    pub hull: f64,
    pub turret: f64,
    pub driver: bool,
    pub gunner: bool,
    /// Where each aiming turret starts, degrees from its rest, by id.
    pub turned: BTreeMap<String, f64>,
    pub markers: Vec<TurretMarker>,
    /// The markers are vehicles (else soldiers).
    pub vehicles: bool,
    /// How long to run, in seconds (at most 10).
    pub seconds: f64,
    /// The turrets and overlays as edited and not saved yet.
    pub edits: Option<VehicleEdits>,
    /// Where the last run ended, to carry on from: its clock and its guns.
    pub carry: Option<RunCarry>,
}

/// A gun where a run left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct GunCarry {
    /// Rounds left in its burst.
    pub left: u32,
    /// The clock time it may fire again.
    pub next: f64,
    /// Rounds it has left; none for no limit.
    pub ammo: Option<u32>,
}

/// Where a run ended.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct RunCarry {
    /// The runtime's clock, seconds.
    pub time: f64,
    pub guns: BTreeMap<String, GunCarry>,
}

/// The turrets at one moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TurretRunFrame {
    /// The game turret's angle from the hull, degrees.
    pub turret: f64,
    /// Each turret's turn from its rest, degrees, by id.
    pub turned: BTreeMap<String, f64>,
    /// The marker each turret holds as its target (an index into the request's markers), by id.
    pub targets: BTreeMap<String, u32>,
    /// The turrets whose gun would fire in this frame.
    pub fired: Vec<String>,
    /// Rounds left, by turret, for a gun that carries a number of them.
    pub ammo: BTreeMap<String, u32>,
    /// The game's turret has its marker in its machine gun's cone (the game's
    /// turretConeOfVision: 15 degrees, 5 at a vehicle), with its gunner in.
    pub sights: bool,
    /// The game's main gun is within a degree of its aim, where the game fires it once loaded.
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct TurretRun {
    /// Seconds between frames.
    pub step: f64,
    pub frames: Vec<TurretRunFrame>,
    /// Why a turret does not hold the marker meant for it, or holds its fire, by id.
    pub why: BTreeMap<String, String>,
    /// Why the game's turret does not turn to its marker.
    pub game_why: Option<String>,
    /// What the runtime warned about the mod's turrets.
    pub warnings: Vec<String>,
    /// Where it ended, for the next run to carry on from.
    pub carry: RunCarry,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

/// A JSON value as a Lua literal: data only, every string escaped.
pub(crate) fn lua_literal(v: &Value, out: &mut String) {
    match v {
        Value::Null => out.push_str("nil"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            let f = n.as_f64().unwrap_or(0.0);
            out.push_str(&(if f.is_finite() { f } else { 0.0 }).to_string());
        }
        Value::String(s) => {
            out.push('"');
            for b in s.bytes() {
                match b {
                    b'"' => out.push_str("\\\""),
                    b'\\' => out.push_str("\\\\"),
                    0x20..=0x7e => out.push(b as char),
                    _ => {
                        out.push_str(&format!("\\{b:03}"));
                    }
                }
            }
            out.push('"');
        }
        Value::Array(a) => {
            out.push('{');
            for x in a {
                lua_literal(x, out);
                out.push(',');
            }
            out.push('}');
        }
        Value::Object(m) => {
            out.push('{');
            for (k, x) in m {
                if x.is_null() {
                    continue;
                }
                out.push('[');
                lua_literal(&Value::String(k.clone()), out);
                out.push_str("]=");
                lua_literal(x, out);
                out.push(',');
            }
            out.push('}');
        }
    }
}

/// A turret as the runtime's `turrets` list takes it (degrees, as a mod writes them).
fn runtime_turret(t: &VehicleTurret) -> Value {
    json!({
        "id": t.id,
        "parent": t.parent,
        "offset": t.offset,
        "pivot": t.pivot,
        "facing": t.facing,
        "aims": t.aims,
        "arc": t.arc,
        "turn_rate": t.turn_rate,
        "range": t.range,
        "targets": t.targets,
        "gun": t.gun.as_ref().map(|g| json!({
            "fires": g.fires,
            "muzzle": g.muzzle,
            "cone": g.cone,
            "burst": g.burst,
            "interval": g.interval,
            "reload": g.reload,
            "ammo": g.ammo,
            "crew": g.crew,
            "flame": g.flame,
        })),
    })
}

/// An angle in degrees between -180 and 180.
fn wrap180(d: f64) -> f64 {
    let r = (d + 180.0).rem_euclid(360.0) - 180.0;
    (r * 10_000.0).round() / 10_000.0
}

fn why_text(code: &str, t: &VehicleTurret) -> String {
    match code {
        "range" => format!("Its target is beyond its range ({}).", t.range),
        "kind" => format!("It takes {} only.", t.targets),
        "arc" => "Its target is outside its arc.".into(),
        "cone" => format!(
            "It points with its parent, and its target is outside its gun's cone ({} degrees either side).",
            t.gun.as_ref().map_or(0.0, |g| g.cone)
        ),
        "gunner" => match t.gun.as_ref().map_or("gunner", |g| g.crew.as_str()) {
            "driver" => "Its gun holds its fire: the driver is out.".into(),
            "any" => "Its gun holds its fire: nobody is in.".into(),
            _ => "Its gun holds its fire: the gunner is out.".into(),
        },
        _ => "It holds another target.".into(),
    }
}

/// The run's text (see `vehicle_run.lua`) read into frames.
fn read_run(text: &str, turrets: &[VehicleTurret], step: f64) -> TurretRun {
    let mut run = TurretRun {
        step,
        frames: Vec::new(),
        why: BTreeMap::new(),
        game_why: None,
        warnings: Vec::new(),
        carry: RunCarry::default(),
    };
    let turret_at = |s: &str| {
        s.parse::<usize>()
            .ok()
            .and_then(|i| i.checked_sub(1))
            .and_then(|i| turrets.get(i))
    };
    for line in text.lines() {
        let (kind, rest) = line.split_once(' ').unwrap_or((line, ""));
        let f: Vec<&str> = rest.split(' ').collect();
        match kind {
            "F" => run.frames.push(TurretRunFrame {
                turret: wrap180(f[0].parse().unwrap_or(0.0)),
                turned: BTreeMap::new(),
                targets: BTreeMap::new(),
                fired: Vec::new(),
                ammo: BTreeMap::new(),
                sights: f.get(1) == Some(&"1"),
                locked: f.get(2) == Some(&"1"),
            }),
            "C" => run.carry.time = rest.parse().unwrap_or(0.0),
            "K" if f.len() == 4 => {
                if let Some(t) = turret_at(f[0]) {
                    run.carry.guns.insert(
                        t.id.clone(),
                        GunCarry {
                            left: f[1].parse().unwrap_or(0),
                            next: f[2].parse().unwrap_or(0.0),
                            ammo: f[3].parse::<u32>().ok(),
                        },
                    );
                }
            }
            "T" if f.len() == 5 => {
                let (Some(t), Some(frame)) = (turret_at(f[0]), run.frames.last_mut()) else {
                    continue;
                };
                frame
                    .turned
                    .insert(t.id.clone(), wrap180(f[1].parse().unwrap_or(0.0)));
                if let Ok(m) = f[2].parse::<u32>() {
                    if m > 0 {
                        frame.targets.insert(t.id.clone(), m - 1);
                    }
                }
                if f[3] == "1" {
                    frame.fired.push(t.id.clone());
                }
                if let Ok(a) = f[4].parse::<u32>() {
                    frame.ammo.insert(t.id.clone(), a);
                }
            }
            "R" if f.len() == 2 => {
                if let Some(t) = turret_at(f[0]) {
                    run.why.insert(t.id.clone(), why_text(f[1], t));
                }
            }
            "G" => {
                run.game_why = Some(match rest {
                    "crew" => "The game's turret takes no aim with no driver or gunner in.".into(),
                    "gunner" => {
                        "The game's turret aims at a vehicle only with its gunner in.".into()
                    }
                    _ => "The game's turret does not turn: on this vehicle it needs its gunner in."
                        .into(),
                });
            }
            "W" => run.warnings.push(rest.to_string()),
            _ => {}
        }
    }
    run
}

impl Service {
    /// Runs a vehicle's turrets for `req.seconds` against the markers, from where they are.
    pub fn engine_vehicle_turrets_run(
        &self,
        folder: &str,
        tag: &str,
        req: TurretRunRequest,
    ) -> QmResult<TurretRun> {
        let carry = req.carry.clone().unwrap_or_default();
        let finite = [req.hull, req.turret, req.seconds, carry.time]
            .into_iter()
            .chain(carry.guns.values().map(|g| g.next))
            .chain(req.markers.iter().flat_map(|m| [m.x, m.y]))
            .chain(req.turned.values().copied())
            .all(f64::is_finite);
        if !finite {
            return Err(invalid("The run's numbers must be numbers."));
        }
        if req.markers.len() > MAX_MARKERS {
            return Err(invalid(format!("At most {MAX_MARKERS} markers.")));
        }
        let view = self.engine_vehicle_view(folder, tag, req.variant.clone(), req.edits.clone())?;
        let lua = self.lua_compiler().map_err(|_| {
            QmError::new(
                ErrorKind::NotFound,
                "The turrets run on the game's own Lua (lua51.dll in the game folder). Set the game in Settings, Paths.",
            )
        })?;
        let (speed, armor) = vanilla::vehicle_turret(tag).unwrap_or((0.5, 1));
        let run = json!({
            "tag": tag,
            "side": view.side,
            "game_turret": view.game_turret,
            "turret_speed": speed,
            "armor": armor,
            "hull": req.hull,
            "turret": req.turret,
            "driver": req.driver,
            "gunner": req.gunner,
            "vehicles": req.vehicles,
            "seconds": req.seconds.clamp(1.0 / 30.0, MAX_SECONDS),
            "turned": req.turned,
            "carry": json!({
                "time": carry.time,
                "guns": carry.guns.iter().map(|(id, g)| (id.clone(), json!({ "left": g.left, "next": g.next, "ammo": g.ammo }))).collect::<serde_json::Map<_, _>>(),
            }),
            "markers": req.markers.iter().map(|m| json!({ "of": m.of, "x": m.x, "y": m.y })).collect::<Vec<_>>(),
            "turrets": view.turrets.iter().map(runtime_turret).collect::<Vec<_>>(),
        });
        let (head, tail) = HARNESS.split_once("--RUNTIME--").ok_or_else(|| {
            QmError::new(ErrorKind::Internal, "vehicle_run.lua has no --RUNTIME--")
        })?;
        let mut chunk = String::from("RUN = ");
        lua_literal(&run, &mut chunk);
        chunk.push('\n');
        chunk.push_str(head);
        chunk.push_str(qm_core::patch::loader::VEHICLES_RUNTIME);
        chunk.push('\n');
        chunk.push_str(qm_core::patch::loader::FIRE_RUNTIME);
        chunk.push('\n');
        chunk.push_str(tail);
        let text = lua
            .run_chunk("vehicle_run", &chunk)
            .map_err(|e| {
                QmError::new(ErrorKind::Internal, format!("The turrets' run failed: {e}"))
            })?
            .unwrap_or_default();
        Ok(read_run(&text, &view.turrets, 1.0 / 30.0))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_literal_is_data_with_every_string_escaped() {
        let mut out = String::new();
        lua_literal(
            &json!({ "id": "a\"]] os.exit() --\n\u{e9}", "n": [1.5, -2], "none": null, "on": true }),
            &mut out,
        );
        assert_eq!(
            out,
            r#"{["id"]="a\"]] os.exit() --\010\195\169",["n"]={1.5,-2,},["on"]=true,}"#
        );
    }

    /// Code, as the copies are compared: comments gone, the game's tables named as in the copy,
    /// spaces run together.
    fn norm(lines: &[&str]) -> String {
        lines
            .iter()
            .map(|l| l.split("--").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join(" ")
            .replace("player.deployedVehicles[i]", "veh")
            .replace("player.deployedTroops[tgt]", "tgt")
            .replace("player.deployedVehicles[tgt]", "tgt")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn copy_of(name: &str) -> String {
        let begin = format!("-- game copy: {name} (begin)");
        let end = format!("-- game copy: {name} (end)");
        let lines: Vec<&str> = HARNESS.lines().collect();
        let s = lines.iter().position(|l| *l == begin).unwrap();
        let e = lines.iter().position(|l| *l == end).unwrap();
        norm(&lines[s + 1..e])
    }

    /// The game's turret code in vehicle_run.lua is the game's: turretManned, the aim at a
    /// soldier and at a vehicle (urb_engine.lua) and the turn each frame (ai.lua, vehicleUpdate), read from the
    /// decompile by where each starts and ends.
    #[test]
    fn the_game_copies_match_the_decompile() {
        let dir = qm_schema::dev_decompile!().join("includes");
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
        let (Some(urb), Some(ai)) = (read("urb_engine.lua"), read("ai.lua")) else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        let u: Vec<&str> = urb.lines().collect();
        let s = u
            .iter()
            .position(|l| l.starts_with("function turretManned(veh)"))
            .unwrap();
        let e = s + u[s..].iter().position(|l| l.trim_end() == "end").unwrap();
        assert_eq!(copy_of("turretManned"), norm(&u[s..=e]));
        let s = u
            .iter()
            .position(|l| l.contains("if(veh.turret == 1 and veh.gunner+veh.driver > 0) then"))
            .unwrap();
        let e = s + u[s..]
            .iter()
            .position(|l| l.trim() == "math.deg(veh.turretCurrentAngle)")
            .unwrap();
        assert_eq!(copy_of("aim"), norm(&u[s..=e]));
        let s = u
            .iter()
            .position(|l| l.starts_with("function vehicleVsVehicle(veh,tgt)"))
            .unwrap();
        let s = s + u[s..]
            .iter()
            .position(|l| l.contains("if(veh.turret == 1 and (veh.gunner > 0"))
            .unwrap();
        let e = s + u[s..]
            .iter()
            .position(|l| l.contains("if the angle is right"))
            .unwrap();
        assert_eq!(copy_of("aim vehicle"), norm(&u[s..e]));
        let s = u
            .iter()
            .position(|l| l.starts_with("function turretConeOfVision(watcher, watchee, fov)"))
            .unwrap();
        let e = s + u[s..].iter().position(|l| l.trim_end() == "end").unwrap();
        assert_eq!(copy_of("cone"), norm(&u[s..=e]));
        let s = u
            .iter()
            .position(|l| l.contains("-- if the angle is right and has a main cannon"))
            .unwrap()
            + 1;
        assert_eq!(copy_of("cannon"), norm(&u[s..=s]));
        let a: Vec<&str> = ai.lines().collect();
        let s = a
            .iter()
            .position(|l| l.contains("turret rotation algo"))
            .unwrap()
            + 1;
        let e = s + a[s..]
            .iter()
            .position(|l| l.contains("-- SECONDARY TURRET"))
            .unwrap();
        assert_eq!(copy_of("turn"), norm(&a[s..e]));
    }

    #[test]
    fn angles_wrap_into_one_turn() {
        assert_eq!(wrap180(190.0), -170.0);
        assert_eq!(wrap180(-190.0), 170.0);
        assert_eq!(wrap180(45.0), 45.0);
    }
}
