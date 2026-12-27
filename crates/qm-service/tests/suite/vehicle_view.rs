#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::vanilla_assets::{VanillaAsset, VanillaAssetListing};
use qm_service::net::NetPolicy;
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
