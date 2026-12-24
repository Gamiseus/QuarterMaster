//! The Mod Engine's Vehicles view: a game vehicle put together as the game draws it with a
//! workspace mod on. The game's images in its drawing order (`drawFiles.lua`: body, driver,
//! turret, passengers, gunner), each the mod's file or the game's at the size and place the
//! mod's rules give it; then the mod's turrets and overlays (`vehicles_runtime.lua`), each
//! with what it sits on, its offset, pivot, arc and range, settled as QuarterMaster does: the
//! most specific entry that sets `turrets` or `overlays` gives the vehicle all of its own
//! (a variant's, else the faction's vehicle, else `qm.toml`'s tag, side, then `all`).

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::sprite_lineup::{ShownImage, SpriteItem};
use crate::ops::vehicle_edit::{written_lists, VehicleEdits};
use crate::service::Service;
use qm_schema::faction::{
    resolve_overlays, resolve_turrets, vanilla, FlameDef, OverlayDef, Side, TurretDef, VehicleTweak,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A game vehicle the view can show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct VehicleChoice {
    pub tag: String,
    /// `allied` or `axis`.
    pub side: String,
    /// The mod changes its images, turrets or overlays.
    pub changed: bool,
}

/// One of the game's images of the vehicle, as it is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehiclePart {
    /// The part: `Body`, `Driver`, `Turret`, `Module1`, `Gunner`.
    pub part: String,
    /// What it turns with: `body` or `turret`.
    pub turns: String,
    /// When the game draws it: `always`, or while the `driver`, the `gunner` or the
    /// `passengers` are in.
    pub when: String,
    pub shown: ShownImage,
}

/// A gun on a turret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleGun {
    /// The ordnance it fires; none for a machine gun.
    pub fires: Option<String>,
    /// From the turret's pivot, in the turret's frame: where the rounds leave.
    pub muzzle: [f64; 2],
    /// Degrees off its target it still fires at.
    pub cone: f64,
    /// As the mod sets them; unset, the runtime's defaults.
    pub burst: Option<[u32; 2]>,
    pub interval: Option<f64>,
    pub reload: Option<f64>,
    pub ammo: Option<u32>,
    /// Whose place has to be manned for it to fire: gunner, driver, any or none.
    pub crew: String,
    /// A flamethrower: what a puff reaches, as the mod sets it.
    pub flame: Option<FlameDef>,
}

/// A turret of the mod's, with the keys it takes from its parent filled in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleTurret {
    pub id: String,
    /// `body`, `turret` (the game's) or another turret's id.
    pub parent: String,
    pub image: Option<SpriteItem>,
    /// The size it is shown at, in game pixels (its file's unless set).
    pub size: Option<[f64; 2]>,
    pub offset: [f64; 2],
    pub pivot: [f64; 2],
    /// Degrees from its parent's front it rests at.
    pub facing: f64,
    /// `parent` or `target`.
    pub aims: String,
    /// Degrees either side of its rest it may turn within, clockwise; none: all the way round.
    pub arc: Option<[f64; 2]>,
    /// Degrees a second.
    pub turn_rate: f64,
    pub range: f64,
    pub targets: String,
    pub layer: String,
    pub when: String,
    pub gun: Option<VehicleGun>,
}

/// An overlay of the mod's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleOverlay {
    pub image: Option<SpriteItem>,
    pub file: String,
    pub size: Option<[f64; 2]>,
    pub offset: [f64; 2],
    pub pivot: [f64; 2],
    /// `body`, `turret` or `target`.
    pub follows: String,
    pub layer: String,
    pub when: String,
    pub spin: f64,
    pub range: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct VehicleView {
    pub tag: String,
    pub side: String,
    /// The variant shown, and the variants the mod gives the vehicle.
    pub variant: Option<String>,
    pub variants: Vec<String>,
    /// The game turns and draws a turret of its own (`<tag>Turret`).
    pub game_turret: bool,
    /// The game's images, in the order it draws them.
    pub parts: Vec<VehiclePart>,
    /// The mod's turrets, parents first.
    pub turrets: Vec<VehicleTurret>,
    pub overlays: Vec<VehicleOverlay>,
    /// Where the turrets and overlays come from, in plain words; none when nothing sets them.
    pub turrets_from: Option<String>,
    pub overlays_from: Option<String>,
    /// The turrets and overlays as the mod writes them (edited, when the view was asked with
    /// edits), in the file's order: what the editor changes.
    pub turret_defs: Vec<TurretDef>,
    pub overlay_defs: Vec<OverlayDef>,
    /// Where a save writes each list, in plain words.
    pub turrets_saves_to: String,
    pub overlays_saves_to: String,
    /// Where `fires` leaves the main gun, from the middle of the vehicle, in its turret's frame.
    pub muzzle: Option<[f64; 2]>,
    /// What to know, in plain words.
    pub notes: Vec<String>,
}

fn not_found(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::NotFound, msg)
}

/// The game vehicle tags of a side.
fn side_of(tag: &str) -> Option<Side> {
    vanilla::vehicle_side(tag)
}

/// The turrets with what they take from their parents filled in, parents first; one whose
/// parent is not there is left out with a note (as the runtime leaves it out).
fn settle_turrets(
    defs: &[TurretDef],
    image: &dyn Fn(&str) -> Option<SpriteItem>,
    notes: &mut Vec<String>,
) -> Vec<VehicleTurret> {
    struct Up {
        layer: String,
        range: f64,
        targets: String,
    }
    let mut placed: BTreeMap<String, Up> = BTreeMap::new();
    for root in ["body", "turret"] {
        placed.insert(
            root.to_string(),
            Up {
                layer: format!("above_{root}"),
                range: 600.0,
                targets: "any".into(),
            },
        );
    }
    let mut pending: Vec<&TurretDef> = defs.iter().collect();
    let mut out = Vec::new();
    loop {
        let before = pending.len();
        pending.retain(|t| {
            let parent = t.parent.clone().unwrap_or_else(|| "body".into());
            let Some(p) = placed.get(&parent) else {
                return true;
            };
            let arc = t.arc.map(|[a, b]| [a.min(b), a.max(b)]);
            let v = VehicleTurret {
                id: t.id.clone(),
                parent,
                image: t.file.as_deref().and_then(image),
                size: t.size,
                offset: t.offset.unwrap_or([0.0, 0.0]),
                pivot: t.pivot.unwrap_or([0.0, 0.0]),
                facing: t.facing.unwrap_or(0.0),
                aims: t.aims.clone().unwrap_or_else(|| "parent".into()),
                arc,
                turn_rate: t.turn_rate.unwrap_or(120.0),
                range: t.range.unwrap_or(p.range),
                targets: t.targets.clone().unwrap_or_else(|| p.targets.clone()),
                layer: t.layer.clone().unwrap_or_else(|| p.layer.clone()),
                when: t.when.clone().unwrap_or_else(|| "always".into()),
                gun: t.gun.as_ref().map(|g| VehicleGun {
                    fires: g.fires.clone().filter(|f| !f.is_empty()),
                    muzzle: g.muzzle.unwrap_or([0.0, 0.0]),
                    cone: g.cone.unwrap_or(10.0),
                    burst: g.burst,
                    interval: g.interval,
                    reload: g.reload,
                    ammo: g.ammo,
                    crew: g.crew.clone().unwrap_or_else(|| "gunner".into()),
                    flame: g.flame.clone(),
                }),
            };
            placed.insert(
                v.id.clone(),
                Up {
                    layer: v.layer.clone(),
                    range: v.range,
                    targets: v.targets.clone(),
                },
            );
            out.push(v);
            false
        });
        if pending.len() == before {
            break;
        }
    }
    for t in pending {
        notes.push(format!(
            "Turret {} sits on {}, which is not body, turret or another of its turrets, so the game leaves it out.",
            t.id,
            t.parent.as_deref().unwrap_or("body")
        ));
    }
    out
}

/// The mod's body and turret pictures shown at two scales: a turret drawn on a larger canvas, for
/// its barrel, shrinks with it. A turret at half the body's resolution or less, or twice and more,
/// is taken as meant.
fn scale_note(parts: &[VehiclePart]) -> Option<String> {
    let of = |name: &str| {
        let s = &parts.iter().find(|p| p.part == name)?.shown;
        let (w, h) = (f64::from(s.image.width), f64::from(s.image.height));
        (s.from != "game" && w > 0.0 && h > 0.0).then_some((s, w, h, s.place.width / w))
    };
    let (body, bw, bh, body_scale) = of("Body")?;
    let (turret, w, h, scale) = of("Turret")?;
    let ratio = scale / body_scale;
    if (ratio - 1.0).abs() < 0.03 || !(0.6..=1.6).contains(&ratio) {
        return None;
    }
    let one = |n: f64| (n * 10.0).round() / 10.0;
    let (dw, dh) = (w * body_scale, h * body_scale);
    Some(format!(
        "The turret's picture is drawn at {}% of its pixels and the body's at {}%, so they are not to one scale. A picture is fitted to the game's box for it, whatever the size of its file: the turret's is {w} x {h}, the body's {bw} x {bh}. Draw both on canvases of one size, or put {} = {{ offset = [{}, {}], draw_size = [{}, {}] }} under [sprites] in {}.",
        (scale * 100.0).round(),
        (body_scale * 100.0).round(),
        turret.global,
        one((turret.box_width - dw) / 2.0),
        one((turret.box_height - dh) / 2.0),
        one(dw),
        one(dh),
        if turret.from == "assets" && body.from == "assets" { "qm.toml" } else { "faction.toml" },
    ))
}

fn overlay_of(o: &OverlayDef, image: &dyn Fn(&str) -> Option<SpriteItem>) -> VehicleOverlay {
    VehicleOverlay {
        image: image(&o.file),
        file: o.file.clone(),
        size: o.size,
        offset: o.offset.unwrap_or([0.0, 0.0]),
        pivot: o.pivot.unwrap_or([0.0, 0.0]),
        follows: o.follows.clone().unwrap_or_else(|| "body".into()),
        layer: o.layer.clone().unwrap_or_else(|| "above_body".into()),
        when: o.when.clone().unwrap_or_else(|| "always".into()),
        spin: o.spin.unwrap_or(0.0),
        range: o.range.unwrap_or(600.0),
    }
}

/// `qm.toml`'s `[vehicles]`, or why it could not be read.
fn qm_vehicles(dir: &std::path::Path) -> Result<BTreeMap<String, VehicleTweak>, String> {
    let Ok(text) = std::fs::read_to_string(dir.join("qm.toml")) else {
        return Ok(BTreeMap::new());
    };
    let table: toml::Table = toml::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("qm.toml does not read: {}", e.message()))?;
    match table.get("vehicles") {
        None => Ok(BTreeMap::new()),
        Some(v) => v.clone().try_into().map_err(|e: toml::de::Error| {
            format!("qm.toml's [vehicles] has a mistake: {}", e.message())
        }),
    }
}

impl Service {
    /// The game's vehicles, and which of them the mod changes.
    pub fn engine_vehicle_list(&self, folder: &str) -> QmResult<Vec<VehicleChoice>> {
        let dir = self.engine_project_dir(folder)?;
        let map = self.mod_image_map(folder)?;
        let tweaks = qm_vehicles(&dir).unwrap_or_default();
        let faction_tags: Vec<String> = map
            .faction
            .iter()
            .flat_map(|r| r.halves())
            .flat_map(|f| {
                f.vehicles
                    .iter()
                    .map(|v| v.tag.clone())
                    .chain(f.vehicle_variants.iter().map(|v| v.of.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut out = Vec::new();
        for side in [Side::Allied, Side::Axis] {
            for tag in vanilla::vehicles(side) {
                let images = ["Body", "Turret", "Driver", "Gunner", "Module1"]
                    .iter()
                    .any(|p| map.sets(&format!("{tag}{p}")));
                let changed = images
                    || faction_tags.iter().any(|t| t == tag)
                    || tweaks
                        .get(*tag)
                        .is_some_and(|t| t.turrets.is_some() || t.overlays.is_some());
                out.push(VehicleChoice {
                    tag: tag.to_string(),
                    side: side.as_str().to_string(),
                    changed,
                });
            }
        }
        Ok(out)
    }

    /// A vehicle put together as the game draws it with the mod on, as its `variant` (or
    /// itself, with none); with `edits`, its turrets and overlays as edited, not yet saved.
    pub fn engine_vehicle_view(
        &self,
        folder: &str,
        tag: &str,
        variant: Option<String>,
        edits: Option<VehicleEdits>,
    ) -> QmResult<VehicleView> {
        let side =
            side_of(tag).ok_or_else(|| not_found(format!("'{tag}' is not a game vehicle.")))?;
        let dir = self.engine_project_dir(folder)?;
        let map = self.mod_image_map(folder)?;
        let mut notes: Vec<String> = Vec::new();
        let image = |file: &str| self.workspace_item(folder, file);

        // The faction's vehicle and its variants for this tag.
        let halves: Vec<&qm_schema::faction::ResolvedFaction> =
            map.faction.iter().flat_map(|r| r.halves()).collect();
        if map.faction.as_ref().is_some_and(|r| r.has_errors()) {
            notes.push(
                "faction.toml has a mistake, so its vehicles are not shown. Check it in Files."
                    .into(),
            );
        }
        let fveh = halves
            .iter()
            .flat_map(|f| f.vehicles.iter())
            .find(|v| v.tag == tag);
        let variants: Vec<&qm_schema::faction::ResolvedVehicleVariant> = halves
            .iter()
            .flat_map(|f| f.vehicle_variants.iter())
            .filter(|v| v.of == tag)
            .collect();
        let var = variant
            .as_deref()
            .and_then(|id| variants.iter().find(|v| v.id == id).copied());
        if variant.is_some() && var.is_none() {
            notes.push(format!(
                "The mod gives {tag} no variant {}; the vehicle is shown as itself.",
                variant.as_deref().unwrap_or("")
            ));
        }

        // The game's images, in its drawing order.
        let (game_turret, driver, gunner) = vanilla::vehicle_draw(tag).unwrap_or((
            self.game_image_of(&format!("{tag}Turret")).is_some(),
            false,
            false,
        ));
        let driver_turns = if tag == "pak88" { "turret" } else { "body" };
        let mut order: Vec<(&str, &str, &str)> = vec![("Body", "body", "always")];
        if driver {
            order.push(("Driver", driver_turns, "driver"));
        }
        // A gun fixed in the hull: the turret's image, and those in it, turn with the body.
        let (turrets, overlays, fixed_gun, read_notes) =
            written_lists(&dir, tag, side.as_str(), var.map(|v| v.id.as_str()));
        let fixed_gun = vanilla::TURRET_GUN_VEHICLES.contains(&tag) && fixed_gun;
        if game_turret {
            order.push(("Turret", "turret", "always"));
        }
        order.push(("Module1", "body", "passengers"));
        if gunner {
            order.push(("Gunner", "turret", "gunner"));
        }
        if driver && matches!(tag, "greyHound" | "bofor" | "m10") {
            order.push(("Driver", "turret", "driver"));
        }
        if fixed_gun {
            for o in &mut order {
                o.1 = "body";
            }
        }
        let game_turret = game_turret && !fixed_gun;
        let mut parts = Vec::new();
        for (part, turns, when) in order {
            let global = format!("{tag}{part}");
            // A variant's own picture for the part, in the box and the place of the vehicle's own
            // (vehicles_runtime.lua, fit).
            let own = var.and_then(|v| v.parts.get(part)).and_then(|f| image(f));
            let shown = match (own, self.shown_image(&map, &global)) {
                (Some(item), Some(mut s)) => {
                    s.image = item;
                    s.from = "variant".into();
                    Some(s)
                }
                (_, s) => s,
            };
            if let Some(shown) = shown {
                parts.push(VehiclePart {
                    part: part.to_string(),
                    turns: turns.to_string(),
                    when: when.to_string(),
                    shown,
                });
            } else if part == "Body" {
                notes.push(format!(
                    "The game has no image {global}, and the mod gives none."
                ));
            }
        }
        notes.extend(scale_note(&parts));
        if tag == "halfTrack" {
            notes.push("The half-track's second gun (halfTrackSecondTurret, when the game gives it one) is not shown here.".into());
        }
        if self.game_image_of(&format!("{tag}Body")).is_none() {
            notes.push("The game's files are not read yet (set the game in Settings), so its images cannot be shown.".into());
        }

        // Turrets and overlays: the most specific entry that sets them, as written, or as edited.
        let tweaks = match qm_vehicles(&dir) {
            Ok(t) => t,
            Err(e) => {
                notes.push(e);
                BTreeMap::new()
            }
        };
        notes.extend(read_notes);
        let edits = edits.unwrap_or_default();
        let turrets_from = turrets.list.as_ref().map(|_| turrets.home.words(tag));
        let overlays_from = overlays.list.as_ref().map(|_| overlays.home.words(tag));
        let turret_defs: Vec<TurretDef> = match edits.turrets {
            Some(l) => l.into_iter().map(|e| e.def).collect(),
            None => turrets.list.unwrap_or_default(),
        };
        let overlay_defs: Vec<OverlayDef> = match edits.overlays {
            Some(l) => l.into_iter().map(|e| e.def).collect(),
            None => overlays.list.unwrap_or_default(),
        };
        // Checked as the loader checks them: what has a mistake is left out, and said.
        let mut diags = Vec::new();
        let good_turrets: Vec<TurretDef> =
            resolve_turrets(&turrets.home.label(tag), &turret_defs, &mut diags)
                .into_iter()
                .map(|(_, t)| t)
                .collect();
        let good_overlays: Vec<OverlayDef> =
            resolve_overlays(&overlays.home.label(tag), &overlay_defs, &mut diags)
                .into_iter()
                .map(|(_, o)| OverlayDef {
                    file: o.file,
                    size: o.size,
                    offset: o.offset,
                    pivot: o.pivot,
                    spin: o.spin,
                    follows: o.follows,
                    layer: o.layer,
                    when: o.when,
                    gun: o.gun,
                    flash: o.flash,
                    range: o.range,
                    turn_rate: o.turn_rate,
                })
                .collect();
        notes.extend(diags.into_iter().map(|d| d.message));
        let muzzle = var
            .and_then(|v| v.muzzle)
            .or_else(|| fveh.and_then(|v| v.muzzle))
            .or_else(|| {
                ["all", side.as_str(), tag]
                    .iter()
                    .rev()
                    .find_map(|k| tweaks.get(*k).and_then(|t| t.muzzle))
            });
        let turret_list = settle_turrets(&good_turrets, &image, &mut notes);
        let overlay_list: Vec<VehicleOverlay> = good_overlays
            .iter()
            .map(|o| overlay_of(o, &image))
            .collect();
        for t in &turret_list {
            if t.image.is_none() {
                if let Some(f) = good_turrets
                    .iter()
                    .find(|d| d.id == t.id)
                    .and_then(|d| d.file.as_deref())
                {
                    notes.push(format!("Turret {}: no image {f} in the mod.", t.id));
                }
            }
        }
        for o in &overlay_list {
            if o.image.is_none() {
                notes.push(format!("Overlay {}: no such image in the mod.", o.file));
            }
        }
        if fixed_gun {
            notes.push(format!("The main gun is fixed in the hull (fixed_gun): {tag} turns all of itself to its target."));
        }
        if !game_turret && turret_list.iter().any(|t| t.parent == "turret") {
            notes.push(format!(
                "{tag} has no turret in the game, so a turret on \"turret\" sits on the body."
            ));
        }
        Ok(VehicleView {
            tag: tag.to_string(),
            side: side.as_str().to_string(),
            variant: var.map(|v| v.id.clone()),
            variants: variants.iter().map(|v| v.id.clone()).collect(),
            game_turret,
            parts,
            turrets: turret_list,
            overlays: overlay_list,
            turrets_from,
            overlays_from,
            turret_defs,
            overlay_defs,
            turrets_saves_to: turrets.home.words(tag),
            overlays_saves_to: overlays.home.words(tag),
            muzzle,
            notes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn def(id: &str, parent: Option<&str>) -> TurretDef {
        TurretDef {
            id: id.into(),
            parent: parent.map(String::from),
            ..TurretDef::default()
        }
    }

    /// Parents first, a child taking its parent's range, targets and layer; one whose parent
    /// is not there is left out with a note.
    #[test]
    fn turrets_settle_as_the_runtime_settles_them() {
        let mut gun = def("mg", Some("cupola"));
        gun.arc = Some([40.0, -30.0]);
        let mut cupola = def("cupola", Some("turret"));
        cupola.range = Some(700.0);
        cupola.targets = Some("soldiers".into());
        let mut notes = Vec::new();
        let out = settle_turrets(
            &[gun, cupola, def("lost", Some("nowhere")), def("bow", None)],
            &|_| None,
            &mut notes,
        );
        let ids: Vec<&str> = out.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["cupola", "bow", "mg"]);
        let mg = &out[2];
        assert_eq!(
            (mg.range, mg.targets.as_str(), mg.layer.as_str()),
            (700.0, "soldiers", "above_turret")
        );
        assert_eq!(mg.arc, Some([-30.0, 40.0]), "the arc as from, to");
        assert_eq!(
            (out[1].layer.as_str(), out[1].range, out[1].aims.as_str()),
            ("above_body", 600.0, "parent")
        );
        assert_eq!(notes.len(), 1);
        assert!(
            notes[0].contains("Turret lost sits on nowhere"),
            "{notes:?}"
        );
    }
}
