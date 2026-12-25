#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::vanilla_assets::{VanillaAsset, VanillaAssetListing};
use qm_service::net::NetPolicy;
use qm_service::ops::sprite_lineup::{SpritePlace, SpriteSaveRequest, SpriteTarget};
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::{Service, VanillaFiles};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;

/// A PNG header of `w` x `h` (enough for the size readers).
fn png(w: u32, h: u32) -> Vec<u8> {
    let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(b"\x08\x06\0\0\0rest");
    b
}

const MAIN: &str = "allied_fire = love.graphics.newImage(\"sprites/allied_fire.png\")\n\
top_m1 = love.graphics.newImage (\"sprites/top_m1.png\")\n\
for z = 1, 2 do\n  _G[\"germRank\"..z] = love.graphics.newImage(\"sprites/germRank\"..z..\".png\")\nend\n";

/// A game with four images, a workspace with a patch mod and a faction mod.
fn ctx() -> (support::Fixture, Service, PathBuf) {
    let fx = support::Fixture::new();
    let images = [
        ("sprites/allied_fire.png", (60, 30)),
        ("sprites/top_m1.png", (40, 12)),
        ("sprites/germRank1.png", (10, 10)),
        ("sprites/germRank2.png", (10, 10)),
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
    let files: HashMap<String, String> = [("main.lua".to_string(), MAIN.to_string())].into();
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "t".into(),
            info: None,
            files,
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
        "Art/mod.json",
        br#"{"id": "art", "name": "Art", "version": "1.0.0"}"#,
    );
    write("Art/assets/sprites/allied_fire.png", &png(64, 40));
    write("Art/assets/sprites/brand_new.png", &png(8, 8));
    write("Art/notes/sketch.png", &png(5, 5));
    write(
        "Reds/mod.json",
        br#"{"id": "reds", "name": "Reds", "version": "1.0.0"}"#,
    );
    write(
        "Reds/faction.toml",
        b"schema = 1\nid = \"reds\"\nname = \"Reds\"\nreplaces = \"allied\"\n\n[units.base]\nframes = { fire = \"art/fire.png\" }\n\n[sprites]\ntop_m1 = \"art/rifle.png\"\n\n[classes.rifle]\nicon = \"art/badge.png\"\n",
    );
    write("Reds/art/fire.png", &png(70, 35));
    write("Reds/art/rifle.png", &png(44, 14));
    write("Reds/art/badge.png", &png(32, 32));
    (fx, svc, ws)
}

fn place(x: f64, y: f64, w: f64, h: f64) -> SpritePlace {
    SpritePlace {
        x,
        y,
        width: w,
        height: h,
        rotate: 0.0,
        flip_x: false,
        flip_y: false,
    }
}

#[test]
fn an_asset_is_lined_up_with_the_image_it_replaces_and_saved_into_qm_toml() {
    let (_fx, svc, ws) = ctx();
    let uses = svc
        .engine_sprite_uses("Art", "assets/sprites/allied_fire.png")
        .unwrap();
    assert_eq!(uses.uses.len(), 1, "{uses:?}");
    let u = &uses.uses[0];
    assert_eq!(
        (u.global.as_str(), u.target),
        ("allied_fire", SpriteTarget::Qm)
    );
    let original = u.original.as_ref().expect("the game's image");
    assert_eq!(
        (original.sprite.path.as_str(), original.width),
        ("sprites/allied_fire.png", 60)
    );
    assert_eq!(
        (u.box_width, u.box_height),
        (60.0, 30.0),
        "the original's size"
    );
    assert!(
        !u.placed && u.place == place(0.0, 0.0, 60.0, 30.0),
        "no place: the whole box"
    );

    // Saved: only what differs. The mod has no qm.toml yet; it is made with a manifest.
    let saved = svc
        .engine_sprite_save(
            "Art",
            SpriteSaveRequest {
                global: "allied_fire".into(),
                target: SpriteTarget::Qm,
                place: SpritePlace {
                    rotate: 5.0,
                    ..place(-2.0, -5.0, 64.0, 40.0)
                },
                box_width: 60.0,
                box_height: 30.0,
            },
        )
        .unwrap();
    assert_eq!(saved.file, "qm.toml");
    assert_eq!(
        saved.written,
        "[sprites.allied_fire]\noffset = [-2, -5]\ndraw_size = [64, 40]\nrotate = 5"
    );
    assert_eq!(saved.feature_added.as_deref(), Some("sprite_transforms"));
    assert!(
        saved
            .message
            .contains("moved 2 pixels left and 5 pixels up"),
        "{}",
        saved.message
    );
    let qm = fs::read_to_string(ws.join("Art/qm.toml")).unwrap();
    assert!(qm.starts_with("[manifest]\nversion = \"1.0.0\""), "{qm}");
    let manifest = fs::read_to_string(ws.join("Art/mod.json")).unwrap();
    assert!(manifest.contains("\"sprite_transforms\""), "{manifest}");
    // The file reads as a patch file, with the rule the loader takes.
    let parsed: qm_core::patch::PatchFile = toml::from_str(&qm).unwrap();
    let rule = parsed.sprites.get("allied_fire").expect("the rule");
    assert_eq!(
        (rule.offset, rule.draw_size, rule.rotate),
        (Some([-2.0, -5.0]), Some([64.0, 40.0]), Some(5.0))
    );

    // Read back as the place.
    let again = svc
        .engine_sprite_uses("Art", "assets/sprites/allied_fire.png")
        .unwrap();
    let u = &again.uses[0];
    assert!(u.placed);
    assert_eq!(
        u.place,
        SpritePlace {
            rotate: 5.0,
            ..place(-2.0, -5.0, 64.0, 40.0)
        }
    );

    // A size the user set by hand stays; Reset takes the place out and leaves it.
    let with_size = qm.replace(
        "[sprites.allied_fire]\n",
        "[sprites.allied_fire]\nsize = [62, 31]\n",
    );
    fs::write(ws.join("Art/qm.toml"), &with_size).unwrap();
    let u = svc
        .engine_sprite_uses("Art", "assets/sprites/allied_fire.png")
        .unwrap()
        .uses
        .remove(0);
    assert_eq!(
        (u.box_width, u.size_rule.as_deref()),
        (62.0, Some("size = [62, 31]"))
    );
    let reset = svc
        .engine_sprite_save(
            "Art",
            SpriteSaveRequest {
                global: "allied_fire".into(),
                target: SpriteTarget::Qm,
                place: place(0.0, 0.0, 62.0, 31.0),
                box_width: 62.0,
                box_height: 31.0,
            },
        )
        .unwrap();
    assert_eq!(reset.written, "[sprites.allied_fire]\nsize = [62, 31]");
    assert!(reset.message.contains("no place"), "{}", reset.message);
    // And with no size either, the entry and the table go.
    fs::write(ws.join("Art/qm.toml"), &qm).unwrap();
    svc.engine_sprite_save(
        "Art",
        SpriteSaveRequest {
            global: "allied_fire".into(),
            target: SpriteTarget::Qm,
            place: place(0.0, 0.0, 60.0, 30.0),
            box_width: 60.0,
            box_height: 30.0,
        },
    )
    .unwrap();
    let left = fs::read_to_string(ws.join("Art/qm.toml")).unwrap();
    assert!(!left.contains("sprites"), "{left}");
}
