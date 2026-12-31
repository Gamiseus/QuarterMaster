#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::vanilla_assets::{VanillaAsset, VanillaAssetListing};
use qm_service::net::NetPolicy;
use qm_service::ops::crater::CraterSaveRequest;
use qm_service::ops::debris::{DebrisSaveRequest, DebrisSize};
use qm_service::ops::wreck::WreckSaveRequest;
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service, VanillaFiles};
use std::collections::HashMap;
use std::fs;
use std::sync::Arc;

/// A whole (tiny) PNG of `w` x `h`, base64: the header is what the save checks.
fn png_b64(w: u32, h: u32) -> String {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(b"\x08\x06\0\0\0rest");
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if c.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    format!("data:image/png;base64,{out}")
}

fn ctx() -> (support::Fixture, Service, std::path::PathBuf) {
    let fx = support::Fixture::new();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    let asset = |p: &str, w: u32, h: u32| VanillaAsset {
        path: p.to_string(),
        size: 40,
        width: Some(w),
        height: Some(h),
    };
    let listing = VanillaAssetListing::new(vec![
        asset("sprites/shermanBody.png", 200, 400),
        asset("sprites/sherman_debris1.png", 77, 64),
        asset("sprites/sherman_debris2.png", 95, 21),
        asset("sprites/panzer4_debris1.png", 55, 25),
        asset("sprites/m5_debris_1.png", 30, 20),
        asset("sprites/m5_debris_2.png", 31, 21),
        asset("sprites/sherman_husk.png", 90, 160),
        asset("sprites/churchill_husk.png", 80, 150),
        asset("sprites/churchillBody.png", 70, 140),
        asset("sprites/churchillTurret.png", 40, 60),
        asset("sprites/tiger_husk.png", 120, 220),
        asset("sprites/crater.png", 201, 192),
    ]);
    let main = "-- game
shermanBody = love.graphics.newImage(\"sprites/shermanBody.png\")
sherman_debris1 = love.graphics.newImage(\"sprites/sherman_debris1.png\")
sherman_debris2 = love.graphics.newImage(\"sprites/sherman_debris2.png\")
panzer4_debris1 = love.graphics.newImage(\"sprites/panzer4_debris1.png\")
for z=1, 2, 1 do
  _G[\"m5_debris\"..z] = love.graphics.newImage(\"sprites/m5_debris_\"..z..\".png\")
end
sherman_husk = love.graphics.newImage(\"sprites/sherman_husk.png\")
churchill_husk = love.graphics.newImage(\"sprites/churchill_husk.png\")
churchillBody = love.graphics.newImage(\"sprites/churchillBody.png\")
churchillTurret = love.graphics.newImage(\"sprites/churchillTurret.png\")
tiger_husk = love.graphics.newImage(\"sprites/tiger_husk.png\")
crater = love.graphics.newImage(\"sprites/crater.png\")
";
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files: HashMap::from([("main.lua".to_string(), main.to_string())]),
            assets: None,
            listing: Some(Arc::new(listing)),
        },
    );
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    fs::create_dir_all(ws.join("Art")).unwrap();
    fs::write(
        ws.join("Art/mod.json"),
        br#"{"id": "art", "name": "Art", "version": "1.0.0"}"#,
    )
    .unwrap();
    (fx, svc, ws)
}

#[test]
fn the_games_debris_sizes_and_the_pieces_saved() {
    let (_fx, svc, ws) = ctx();
    let info = svc.engine_debris_info("sherman").unwrap();
    assert_eq!(
        info.pieces,
        vec![
            DebrisSize {
                width: 77,
                height: 64
            },
            DebrisSize {
                width: 95,
                height: 21
            }
        ]
    );
    assert_eq!(
        info.body,
        Some(DebrisSize {
            width: 200,
            height: 400
        })
    );
    assert_eq!(info.vehicles, vec!["sherman", "m5", "panzer4"]);
    assert_eq!(info.files, "sprites/sherman_debris");
    // Found by the game's names: the m5's pieces are sprites/m5_debris_1.png ...
    let m5 = svc.engine_debris_info("m5").unwrap();
    assert_eq!(m5.pieces.len(), 2);
    assert_eq!(m5.files, "sprites/m5_debris_");
    let none = svc.engine_debris_info("jeep").unwrap_err();
    assert_eq!(none.kind, ErrorKind::NotFound);

    let saved = svc
        .engine_debris_save(
            "Art",
            DebrisSaveRequest {
                prefix: "vehicles/t34/debris".into(),
                pieces: vec![png_b64(10, 10), png_b64(12, 8)],
                tag: "sherman".into(),
            },
        )
        .unwrap();
    assert_eq!(
        saved.files,
        vec!["vehicles/t34/debris1.png", "vehicles/t34/debris2.png"]
    );
    assert!(saved.message.contains("debris = \"vehicles/t34/debris\""));
    assert!(
        saved
            .message
            .contains("name them assets/sprites/sherman_debris1.png"),
        "{}",
        saved.message
    );
    assert!(!saved.message.contains("older"), "{}", saved.message);
    assert!(fs::read(ws.join("Art/vehicles/t34/debris2.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));

    // Fewer pieces over an earlier save: the older ones stay and are named.
    let fewer = svc
        .engine_debris_save(
            "Art",
            DebrisSaveRequest {
                prefix: "vehicles/t34/debris".into(),
                pieces: vec![png_b64(10, 10)],
                tag: "sherman".into(),
            },
        )
        .unwrap();
    assert!(
        fewer
            .message
            .contains("1 older files of this name stay (vehicles/t34/debris2.png)"),
        "{}",
        fewer.message
    );
    // Under assets/: the game's names replace its pieces, any other name is a new image.
    let save_as = |prefix: &str, tag: &str| {
        svc.engine_debris_save(
            "Art",
            DebrisSaveRequest {
                prefix: prefix.into(),
                pieces: vec![png_b64(10, 10)],
                tag: tag.into(),
            },
        )
        .unwrap()
        .message
    };
    let game = save_as("assets/sprites/sherman_debris", "sherman");
    assert!(
        game.contains("They replace the game's sherman pieces"),
        "{game}"
    );
    let m5_game = save_as("assets/sprites/m5_debris_", "m5");
    assert!(
        m5_game.contains("replace the game's m5 pieces"),
        "{m5_game}"
    );
    let new = save_as("assets/sprites/debris", "m5");
    assert!(
        new.contains("also loaded as a new image")
            && new.contains("name them assets/sprites/m5_debris_1.png"),
        "{new}"
    );

    for (prefix, pieces) in [
        ("../outside/debris", vec![png_b64(4, 4)]),
        ("vehicles/", vec![png_b64(4, 4)]),
        ("vehicles/x", vec!["bm90IGEgcG5n".to_string()]),
        ("vehicles/x", vec![]),
    ] {
        let e = svc
            .engine_debris_save(
                "Art",
                DebrisSaveRequest {
                    prefix: prefix.into(),
                    pieces,
                    tag: String::new(),
                },
            )
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{prefix}: {}", e.message);
    }
}

#[test]
fn the_games_wreck_and_the_wreck_saved() {
    let (_fx, svc, ws) = ctx();
    let info = svc.engine_wreck_info("churchill").unwrap();
    assert_eq!(info.left, "sherman_husk");
    assert_eq!(
        (
            info.husk.sprite.path.as_str(),
            info.husk.width,
            info.husk.height
        ),
        ("sprites/churchill_husk.png", 80, 150),
        "its own husk's box"
    );
    assert_eq!(info.body.as_ref().map(|b| b.width), Some(70));
    assert_eq!(info.turret.as_ref().map(|t| t.height), Some(60));
    assert_eq!(info.vehicles, vec!["sherman", "churchill", "tiger"]);
    let tiger = svc.engine_wreck_info("tiger").unwrap();
    assert_eq!((tiger.left.as_str(), tiger.husk.width), ("tiger_husk", 120));
    assert!(tiger.body.is_none() && tiger.turret.is_none());
    for tag in ["goliath", "jeep", "nothing"] {
        let e = svc.engine_wreck_info(tag).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound, "{tag}");
    }

    let saved = svc
        .engine_wreck_save(
            "Art",
            WreckSaveRequest {
                path: "vehicles/churchill/wreck".into(),
                image: png_b64(80, 150),
                tag: "churchill".into(),
            },
        )
        .unwrap();
    assert_eq!(saved.file, "vehicles/churchill/wreck.png");
    assert!(saved
        .message
        .contains("husk = \"vehicles/churchill/wreck.png\""));
    assert!(saved
        .message
        .contains("[vehicles.churchill] wreck = \"vehicles/churchill/wreck.png\""));
    assert!(fs::read(ws.join("Art/vehicles/churchill/wreck.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    // Under assets/: the game's wreck file replaces it, any other name is a new image.
    let wreck_as = |path: &str, tag: &str| {
        svc.engine_wreck_save(
            "Art",
            WreckSaveRequest {
                path: path.into(),
                image: png_b64(80, 150),
                tag: tag.into(),
            },
        )
        .unwrap()
        .message
    };
    let game = wreck_as("assets/sprites/tiger_husk.png", "tiger");
    assert!(game.contains("It replaces the game's tiger_husk"), "{game}");
    let shared = wreck_as("assets/sprites/sherman_husk.png", "churchill");
    assert!(
        shared.contains("It replaces the game's sherman_husk"),
        "{shared}"
    );
    let new = wreck_as("assets/sprites/wreck.png", "tiger");
    assert!(new.contains("also loaded as a new image"), "{new}");
    for (path, image) in [
        ("../outside/wreck.png", png_b64(4, 4)),
        ("vehicles/", png_b64(4, 4)),
        ("vehicles/x.png", "bm90IGEgcG5n".to_string()),
    ] {
        let e = svc
            .engine_wreck_save(
                "Art",
                WreckSaveRequest {
                    path: path.into(),
                    image,
                    tag: "churchill".into(),
                },
            )
            .unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{path}: {}", e.message);
    }
}

/// The crater maker: the game's craters it can draw for (only those the game has), and the
/// save, whose message says whether the file replaces the game's crater or how to make it.
#[test]
fn the_games_craters_and_the_crater_saved() {
    let (_fx, svc, ws) = ctx();
    let info = svc.engine_crater_info().unwrap();
    let craters: Vec<(&str, u32, u32)> = info
        .craters
        .iter()
        .map(|c| (c.global.as_str(), c.item.width, c.item.height))
        .collect();
    assert_eq!(craters, [("crater", 201, 192)]);

    let save = |path: &str, image: String| {
        svc.engine_crater_save(
            "Art",
            CraterSaveRequest {
                path: path.into(),
                image,
                global: "crater".into(),
            },
        )
    };
    let saved = save("assets/sprites/crater", png_b64(402, 384)).unwrap();
    assert_eq!(saved.file, "assets/sprites/crater.png");
    assert!(
        saved.message.contains("replaces the game's crater"),
        "{}",
        saved.message
    );
    assert!(fs::read(ws.join("Art/assets/sprites/crater.png"))
        .unwrap()
        .starts_with(b"\x89PNG"));
    let other = save("art/big_crater.png", png_b64(402, 384)).unwrap();
    assert!(
        other
            .message
            .contains("save it as assets/sprites/crater.png, or name it in a faction's [sprites]"),
        "{}",
        other.message
    );
    for (path, image) in [
        ("../outside/crater.png", png_b64(4, 4)),
        ("", png_b64(4, 4)),
        ("assets/sprites/crater.png", "bm90IGEgcG5n".to_string()),
    ] {
        let e = save(path, image).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{path}: {}", e.message);
    }
}
