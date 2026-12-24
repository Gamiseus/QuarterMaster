#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::vanilla_assets::{VanillaAsset, VanillaAssetListing};
use qm_schema::faction::TurretDef;
use qm_service::net::NetPolicy;
use qm_service::ops::vehicle_edit::{TurretEdit, VehicleEdits};
use qm_service::ops::vehicle_run::{TurretMarker, TurretRunRequest};
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::{Service, VanillaFiles};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::sync::Arc;

fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(b"\x08\x06\0\0\0rest");
    b
}

const MAIN: &str = "shermanBody = love.graphics.newImage(\"sprites/shermanBody.png\")\n\
shermanTurret = love.graphics.newImage(\"sprites/shermanTurret.png\")\n\
jeepBody = love.graphics.newImage(\"sprites/jeepBody.png\")\n\
jeepDriver = love.graphics.newImage(\"sprites/jeepDriver.png\")\n\
jeepTurret = love.graphics.newImage(\"sprites/jeepTurret.png\")\n\
jeepGunner = love.graphics.newImage(\"sprites/jeepGunner.png\")\n";

const QM: &str = r#"[manifest]
version = "1.0.0"

[sprites.shermanTurret]
offset = [5, 0]

[vehicles.all]
overlays = [{ file = "vehicles/dust.png", when = "moving", offset = [0, -110] }]

[vehicles.sherman]
turrets = [
  { id = "cupola_mg", parent = "cupola", file = "vehicles/cupola_mg.png", pivot = [0, -10], gun = { muzzle = [0, 24] } },
  { id = "cupola", parent = "turret", file = "vehicles/cupola.png", offset = [15, -20], aims = "target", arc = [-120, 120], range = 700, targets = "soldiers" },
  { id = "bow_mg", offset = [20, 58], aims = "target", arc = [-25, 25] },
  { id = "lost", parent = "nowhere" },
]
"#;

fn ctx() -> (support::Fixture, Service) {
    let fx = support::Fixture::new();
    let images = [
        ("sprites/shermanBody.png", (250, 250)),
        ("sprites/shermanTurret.png", (250, 250)),
        ("sprites/jeepBody.png", (104, 183)),
        ("sprites/jeepDriver.png", (40, 40)),
        ("sprites/jeepTurret.png", (200, 200)),
        ("sprites/jeepGunner.png", (40, 40)),
    ];
    let file = fs::File::create(&fx.game_exe).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("main.lua", opts).unwrap();
    zip.write_all(MAIN.as_bytes()).unwrap();
    for (p, (w, h)) in images {
        zip.start_file(p, opts).unwrap();
        zip.write_all(&png(w, h)).unwrap();
    }
    zip.finish().unwrap();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    let listing = VanillaAssetListing::new(
        images
            .iter()
            .map(|(p, (w, h))| VanillaAsset {
                path: p.to_string(),
                size: 40,
                width: Some(*w),
                height: Some(*h),
            })
            .collect(),
    );
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files: [("main.lua".to_string(), MAIN.to_string())]
                .into_iter()
                .collect::<HashMap<_, _>>(),
            assets: None,
            listing: Some(Arc::new(listing)),
        },
    );
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let write = |rel: &str, bytes: &[u8]| {
        let p = ws.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    };
    write(
        "Tanks/mod.json",
        br#"{"id": "tanks", "name": "Tanks", "version": "1.0.0"}"#,
    );
    write("Tanks/qm.toml", QM.as_bytes());
    write("Tanks/assets/sprites/shermanTurret.png", &png(500, 500));
    write("Tanks/vehicles/cupola.png", &png(40, 40));
    write("Tanks/vehicles/cupola_mg.png", &png(12, 40));
    (fx, svc)
}

/// A vehicle as the game draws it with the mod on: the game's images in its order, the
/// mod's replacement in the game's box at its place, the mod's turrets settled parents first
/// with what they take from their parents, and the overlays of the broadest entry that sets
/// them.
#[test]
fn a_vehicle_is_put_together_as_the_game_draws_it() {
    let (_fx, svc) = ctx();
    let list = svc.engine_vehicle_list("Tanks").unwrap();
    let changed = |t: &str| list.iter().find(|v| v.tag == t).unwrap().changed;
    assert!(changed("sherman") && !changed("tiger"));

    let v = svc
        .engine_vehicle_view("Tanks", "sherman", None, None)
        .unwrap();
    let parts: Vec<(&str, &str, &str)> = v
        .parts
        .iter()
        .map(|p| (p.part.as_str(), p.turns.as_str(), p.shown.from.as_str()))
        .collect();
    assert_eq!(
        parts,
        [("Body", "body", "game"), ("Turret", "turret", "assets")]
    );
    let turret = &v.parts[1].shown;
    assert_eq!(
        (turret.box_width, turret.box_height),
        (250.0, 250.0),
        "the replacement keeps the game's box"
    );
    assert_eq!(
        (turret.image.width, turret.place.x, turret.place.width),
        (500, 5.0, 250.0)
    );

    let ids: Vec<&str> = v.turrets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["cupola", "bow_mg", "cupola_mg"]);
    assert_eq!(
        v.turrets_from.as_deref(),
        Some("qm.toml [vehicles.sherman]")
    );
    let mg = &v.turrets[2];
    assert_eq!(
        (mg.range, mg.targets.as_str(), mg.layer.as_str()),
        (700.0, "soldiers", "above_turret")
    );
    assert_eq!(mg.gun.as_ref().map(|g| g.muzzle), Some([0.0, 24.0]));
    assert_eq!(
        mg.image.as_ref().map(|i| (i.width, i.height)),
        Some((12, 40))
    );
    assert_eq!(v.turrets[0].arc, Some([-120.0, 120.0]));
    assert!(v
        .overlays_from
        .as_deref()
        .is_some_and(|f| f.starts_with("qm.toml [vehicles.all], which every vehicle")));
    assert!(
        v.notes.iter().any(|n| n
            .starts_with("qm.toml [vehicles.sherman].turrets[3].parent: \"nowhere\" is not body")),
        "{:?}",
        v.notes
    );
    assert!(
        v.notes
            .iter()
            .any(|n| n.contains("Overlay vehicles/dust.png")),
        "{:?}",
        v.notes
    );

    // The jeep draws its driver and gunner while they are in, the gunner with the turret.
    let j = svc
        .engine_vehicle_view("Tanks", "jeep", None, None)
        .unwrap();
    let parts: Vec<(&str, &str, &str)> = j
        .parts
        .iter()
        .map(|p| (p.part.as_str(), p.turns.as_str(), p.when.as_str()))
        .collect();
    assert_eq!(
        parts,
        [
            ("Body", "body", "always"),
            ("Driver", "body", "driver"),
            ("Turret", "turret", "always"),
            ("Gunner", "turret", "gunner")
        ]
    );
    assert!(j.turrets.is_empty() && j.turrets_from.is_none());
    assert!(svc
        .engine_vehicle_view("Tanks", "zeppelin", None, None)
        .is_err());
}

const FACTION: &str = r#"schema = 1

[[faction]]
id = "example_army"
name = "Example Army"
replaces = "allied"
side_name = "Example"

[[faction.vehicles]]
reskin = "sherman"
body = "v/body.png"
turrets = [{ id = "cmdr", parent = "turret", offset = [-27, -14], aims = "target", range = 900 }]

[[faction.vehicle_variants]]
of = "sherman"
id = "late"
body = "v/late_body.png"
turrets = [{ id = "late_mg", offset = [0, 20], aims = "target", arc = [-45, 45] }]
"#;

/// A faction mod's vehicle: its own pictures and turrets from faction.toml (over qm.toml's),
/// and each variant with its own picture in the game's box and its own turrets.
#[test]
fn a_faction_vehicle_and_its_variants_are_put_together() {
    let (fx, svc) = ctx();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let write = |rel: &str, bytes: &[u8]| {
        let p = ws.join("Tanks").join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    };
    write("faction.toml", FACTION.as_bytes());
    write("v/body.png", &png(250, 250));
    write("v/late_body.png", &png(300, 300));

    let v = svc
        .engine_vehicle_view("Tanks", "sherman", None, None)
        .unwrap();
    assert!(
        !v.notes
            .iter()
            .any(|n| n.contains("faction.toml has a mistake")),
        "{:?}",
        v.notes
    );
    assert_eq!(v.parts[0].shown.from, "faction");
    assert_eq!(
        v.turrets_from.as_deref(),
        Some("faction.toml, its vehicle sherman")
    );
    let ids: Vec<&str> = v.turrets.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(
        ids,
        ["cmdr"],
        "faction.toml's turrets stand in for qm.toml's"
    );
    assert_eq!(v.turrets[0].range, 900.0);
    assert_eq!(v.variants, ["late"]);
    assert_eq!(v.variant, None);

    let late = svc
        .engine_vehicle_view("Tanks", "sherman", Some("late".into()), None)
        .unwrap();
    assert_eq!(late.variant.as_deref(), Some("late"));
    let body = &late.parts[0].shown;
    assert_eq!(body.from, "variant");
    assert_eq!(
        (body.image.width, body.place.width, body.box_width),
        (300, 250.0, 250.0),
        "a variant's picture is drawn in the game's box"
    );
    assert_eq!(
        late.turrets_from.as_deref(),
        Some("faction.toml, its variant late")
    );
    assert_eq!(late.turrets[0].id, "late_mg");
    assert_eq!(late.turrets[0].arc, Some([-45.0, 45.0]));

    // A place the faction gives the turret, the game's or the vehicle's own, is the variant's
    // turret's too, as in the game. Its larger canvas is said, with the line that evens it out.
    let faction = FACTION.replace(
        "id = \"late\"\n",
        "id = \"late\"\nturret = \"v/late_turret.png\"\n",
    );
    write("v/late_turret.png", &png(350, 350));
    write("faction.toml", faction.as_bytes());
    let view = || {
        svc.engine_vehicle_view("Tanks", "sherman", Some("late".into()), None)
            .unwrap()
    };
    let note = |v: &qm_service::ops::vehicle_view::VehicleView| {
        v.notes.iter().find(|n| n.contains("one scale")).cloned()
    };
    assert_eq!(view().parts[1].shown.from, "variant");
    let said = note(&view()).unwrap();
    let line = "shermanTurret = { offset = [-20.8, -20.8], draw_size = [291.7, 291.7] }";
    assert!(
        said.contains("at 71% of its pixels and the body's at 83%") && said.contains(line),
        "{said}"
    );
    write(
        "faction.toml",
        faction
            .replace(
                "\n[[faction]]\n",
                &format!("\n[sprites]\n{line}\n\n[[faction]]\n"),
            )
            .as_bytes(),
    );
    let v = view();
    let turret = &v.parts[1].shown;
    assert_eq!(
        (turret.place.x, turret.place.width, turret.box_width),
        (-20.8, 291.7, 250.0),
        "{:?}",
        v.notes
    );
    assert_eq!(note(&v), None);

    let none = svc
        .engine_vehicle_view("Tanks", "sherman", Some("nope".into()), None)
        .unwrap();
    assert_eq!(none.variant, None);
    assert!(
        none.notes.iter().any(|n| n.contains("no variant nope")),
        "{:?}",
        none.notes
    );
}

/// The ctx with the game's lua51.dll in its game folder; None when it is not on this machine.
fn ctx_with_lua() -> Option<(support::Fixture, Service)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let dll = [
        qm_schema::dev_game!().join("lua51.dll"),
        root.join("../../game/lua51.dll"),
    ]
    .into_iter()
    .find(|p| p.is_file())?;
    let (fx, svc) = ctx();
    fs::copy(dll, fx.game_dir.join("lua51.dll")).unwrap();
    Some((fx, svc))
}

fn marker(of: Option<&str>, x: f64, y: f64) -> TurretMarker {
    TurretMarker {
        of: of.map(String::from),
        x,
        y,
    }
}

fn request(markers: Vec<TurretMarker>) -> TurretRunRequest {
    TurretRunRequest {
        variant: None,
        hull: 0.0,
        turret: 0.0,
        driver: true,
        gunner: true,
        turned: Default::default(),
        markers,
        vehicles: false,
        seconds: 3.0,
        edits: None,
        carry: None,
    }
}

fn near(a: f64, b: f64, what: &str) {
    assert!((a - b).abs() < 0.05, "{what}: {a} is not {b}");
}

/// One marker per turret, run by vehicles_runtime.lua and the game's own turret code on the
/// game's LuaJIT: the cupola turns to its marker at its turn rate, the bow gun refuses one
/// outside its arc and stays at rest, the cupola's gun fires once the cupola points at its
/// target, and the game's turret turns at the Sherman's speed the way the game turns it (the
/// short way round).
#[test]
fn turrets_run_against_their_markers_as_the_game_runs_them() {
    let Some((_fx, svc)) = ctx_with_lua() else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    let markers = vec![
        marker(Some("cupola"), 315.0, 280.0),
        marker(Some("bow_mg"), 20.0, -300.0),
        marker(Some("cupola_mg"), 315.0, 280.0),
    ];
    let run = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", request(markers.clone()))
        .unwrap();
    assert_eq!(run.frames.len(), 90);
    assert!(run.warnings.is_empty(), "{:?}", run.warnings);
    let first = &run.frames[0];
    near(
        first.turned["cupola"],
        -4.0,
        "120 degrees a second, one frame",
    );
    let last = run.frames.last().unwrap();
    near(last.turned["cupola"], -45.0, "the cupola on its marker");
    assert_eq!(last.targets.get("cupola"), Some(&0));
    near(last.turned["bow_mg"], 0.0, "the bow gun at rest");
    assert!(!last.targets.contains_key("bow_mg"));
    assert_eq!(run.why["bow_mg"], "Its target is outside its arc.");
    near(last.turret, 0.0, "the game's turret has no marker");
    assert!(run
        .frames
        .iter()
        .any(|f| f.fired.contains(&"cupola_mg".to_string())));
    assert!(
        !run.frames[..5]
            .iter()
            .any(|f| f.fired.contains(&"cupola_mg".to_string())),
        "not before the cupola points at it"
    );

    // From where it stopped, with the gunner out and a marker for the game's turret: the gun
    // holds its fire, and the Sherman's turret still turns (the game's turretManned: an
    // armoured turret works all the time), at its speed, the short way round.
    let mut markers = markers;
    markers.push(marker(Some("turret"), 300.0, 0.0));
    let mut req = request(markers);
    req.gunner = false;
    req.turned.insert("cupola".into(), last.turned["cupola"]);
    let run = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", req)
        .unwrap();
    assert!(
        (run.frames[0].turned["cupola"] + 45.0).abs() < 1.0,
        "it starts where it was: {}",
        run.frames[0].turned["cupola"]
    );
    assert!(run.frames.iter().all(|f| f.fired.is_empty()));
    assert_eq!(
        run.why["cupola_mg"],
        "Its gun holds its fire: the gunner is out."
    );
    near(
        run.frames[0].turret,
        -0.798,
        "0.418 radians a second, one frame",
    );
    near(
        run.frames.last().unwrap().turret,
        -71.85,
        "three seconds, the short way round to its aim 94 degrees off",
    );
    assert!(run.game_why.is_none());

    // One shared target, a vehicle: the soldiers-only cupola does not take it.
    let mut req = request(vec![marker(None, 315.0, 280.0)]);
    req.vehicles = true;
    let run = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", req)
        .unwrap();
    assert_eq!(run.why["cupola"], "It takes soldiers only.");
    assert!(run.game_why.is_none());

    // The game's turret aims at a vehicle with the gunner in only (at a soldier the driver
    // will do), and its main gun locks on one to its left, never on one to its right.
    let at = |x: f64, gunner: bool| {
        let mut req = request(vec![marker(Some("turret"), x, 0.0)]);
        req.vehicles = true;
        req.gunner = gunner;
        req.seconds = 5.0;
        svc.engine_vehicle_turrets_run("Tanks", "sherman", req)
            .unwrap()
    };
    let run = at(-300.0, false);
    near(run.frames.last().unwrap().turret, 0.0, "no gunner, no aim");
    assert_eq!(
        run.game_why.as_deref(),
        Some("The game's turret aims at a vehicle only with its gunner in.")
    );
    let left = at(-300.0, true);
    near(left.frames.last().unwrap().turret, 85.94, "turned left");
    assert!(left.frames.last().unwrap().locked && left.game_why.is_none());
    let right = at(300.0, true);
    near(right.frames.last().unwrap().turret, -94.06, "turned right");
    assert!(!right.frames.iter().any(|f| f.locked));
}

/// Without the game's Lua the run is refused with what to do.
#[test]
fn a_run_needs_the_games_lua() {
    let (_fx, svc) = ctx();
    let e = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", request(Vec::new()))
        .unwrap_err();
    assert!(e.message.contains("lua51.dll"), "{}", e.message);
}

fn edits_of(v: &qm_service::ops::vehicle_view::VehicleView) -> VehicleEdits {
    VehicleEdits {
        turrets: Some(
            v.turret_defs
                .iter()
                .enumerate()
                .map(|(i, d)| TurretEdit {
                    was: Some(i as u32),
                    def: d.clone(),
                })
                .collect(),
        ),
        overlays: None,
    }
}

/// Edits show in the view before they are saved; a save writes each list back where it came
/// from, keeps the rest of the file, and lists the features; an edit with a mistake is not
/// written.
#[test]
fn edited_turrets_show_first_and_save_where_they_came_from() {
    let (fx, svc) = ctx();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let v = svc
        .engine_vehicle_view("Tanks", "sherman", None, None)
        .unwrap();
    assert_eq!(v.turret_defs.len(), 4, "as written, the lost one too");
    assert_eq!(v.turrets_saves_to, "qm.toml [vehicles.sherman]");
    assert!(v.overlays_saves_to.starts_with("qm.toml [vehicles.all]"));
    let mut edits = edits_of(&v);
    let list = edits.turrets.as_mut().unwrap();
    list.retain(|e| e.def.id != "lost");
    list[1].def.arc = Some([-60.0, 60.0]);
    list.push(TurretEdit {
        was: None,
        def: TurretDef {
            id: "aa".into(),
            parent: Some("turret".into()),
            offset: Some([-30.0, 10.0]),
            ..TurretDef::default()
        },
    });
    let shown = svc
        .engine_vehicle_view("Tanks", "sherman", None, Some(edits.clone()))
        .unwrap();
    let cupola = shown.turrets.iter().find(|t| t.id == "cupola").unwrap();
    assert_eq!(cupola.arc, Some([-60.0, 60.0]));
    assert!(shown.turrets.iter().any(|t| t.id == "aa"));
    let before = fs::read_to_string(ws.join("Tanks/qm.toml")).unwrap();
    assert!(!before.contains("\"aa\""), "not saved yet");

    let saved = svc
        .engine_vehicle_save("Tanks", "sherman", None, edits.clone())
        .unwrap();
    assert!(
        saved.message.contains("qm.toml [vehicles.sherman]"),
        "{}",
        saved.message
    );
    let after = fs::read_to_string(ws.join("Tanks/qm.toml")).unwrap();
    assert!(
        after.contains("[sprites.shermanTurret]\noffset = [5, 0]"),
        "{after}"
    );
    assert!(after.contains("arc = [-60, 60]"), "{after}");
    assert!(
        after.contains("{ id = \"aa\", parent = \"turret\", offset = [-30, 10] }"),
        "{after}"
    );
    assert!(!after.contains("\"lost\""), "{after}");
    let manifest = fs::read_to_string(ws.join("Tanks/mod.json")).unwrap();
    assert!(manifest.contains("vehicle_turrets"), "{manifest}");
    let again = svc
        .engine_vehicle_view("Tanks", "sherman", None, None)
        .unwrap();
    assert_eq!(again.turret_defs.len(), 4);
    assert_eq!(again.turrets.len(), 4, "{:?}", again.notes);

    // An id the loader refuses: nothing written.
    let mut bad = edits;
    bad.turrets.as_mut().unwrap()[0].def.id = "has space".into();
    let e = svc
        .engine_vehicle_save("Tanks", "sherman", None, bad)
        .unwrap_err();
    assert!(e.message.starts_with("Not saved:"), "{}", e.message);
    assert_eq!(fs::read_to_string(ws.join("Tanks/qm.toml")).unwrap(), after);
}

/// A run carries on from where the last ended (its clock and its guns' rounds), with the
/// edits not yet saved; and the game's turret says when its marker is in its sights and its
/// main gun has locked on, by the game's own checks.
#[test]
fn a_run_carries_on_and_the_game_turret_locks_on() {
    let Some((_fx, svc)) = ctx_with_lua() else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    let v = svc
        .engine_vehicle_view("Tanks", "sherman", None, None)
        .unwrap();
    let mut edits = edits_of(&v);
    for e in edits.turrets.as_mut().unwrap() {
        if e.def.id == "cupola_mg" {
            e.def.gun.as_mut().unwrap().ammo = Some(40);
        }
    }
    let markers = vec![
        marker(Some("cupola"), 315.0, 280.0),
        marker(Some("turret"), 300.0, 0.0),
    ];
    let mut req = request(markers);
    req.turret = 264.0;
    req.edits = Some(edits);
    let first = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", req.clone())
        .unwrap();
    let end = first.frames.last().unwrap();
    let left = end.ammo["cupola_mg"];
    assert!(left < 40, "it fired: {left}");
    assert!((first.carry.time - 3.0).abs() < 0.01);
    assert_eq!(first.carry.guns["cupola_mg"].ammo, Some(left));
    assert!(end.locked && end.sights, "on the game's checks");
    assert!(!first.frames[0].locked, "not before it has turned");

    req.carry = Some(first.carry.clone());
    req.turret = end.turret;
    req.turned = end.turned.clone();
    let second = svc
        .engine_vehicle_turrets_run("Tanks", "sherman", req)
        .unwrap();
    assert!(
        second.frames[0].ammo["cupola_mg"] <= left,
        "its rounds carried on"
    );
    assert!(second.frames.last().unwrap().ammo["cupola_mg"] < left);
    assert!((second.carry.time - 6.0).abs() < 0.01);
}
