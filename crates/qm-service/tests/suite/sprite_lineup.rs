#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_manager::vanilla_assets::{VanillaAsset, VanillaAssetListing};
use qm_service::net::NetPolicy;
use qm_service::ops::sprite_lineup::{
    SpritePlace, SpriteRef, SpriteSaveRequest, SpriteSource, SpriteTarget,
};
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service, VanillaFiles};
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
fn shelves_and_catalogs_list_the_images() {
    let (_fx, svc, _ws) = ctx();
    let shelves = svc.engine_sprite_shelves("Art").unwrap();
    assert_eq!(shelves[0].owner, "Art", "this mod first");
    assert_eq!(shelves[1].source, SpriteSource::Game);
    assert!(shelves.iter().any(|s| s.owner == "Reds"));
    let mine = svc
        .engine_sprite_catalog(SpriteSource::Workspace, "Art")
        .unwrap();
    let paths: Vec<&str> = mine.items.iter().map(|i| i.sprite.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "assets/sprites/allied_fire.png",
            "assets/sprites/brand_new.png",
            "notes/sketch.png"
        ]
    );
    assert_eq!((mine.items[0].width, mine.items[0].height), (64, 40));
    let game = svc.engine_sprite_catalog(SpriteSource::Game, "").unwrap();
    assert_eq!(game.items.len(), 4);
    assert!(game
        .items
        .iter()
        .any(|i| i.name == "top_m1" && i.width == 40));
    assert!(svc
        .engine_sprite_catalog(SpriteSource::Workspace, "../Art")
        .is_err());
}

#[test]
fn images_come_as_data_urls() {
    let (_fx, svc, _ws) = ctx();
    let game = svc
        .engine_sprite_image(&SpriteRef {
            source: SpriteSource::Game,
            owner: String::new(),
            path: "sprites/top_m1.png".into(),
        })
        .unwrap();
    assert!(
        game.starts_with("data:image/png;base64,iVBORw0KGgo"),
        "{game}"
    );
    let mine = svc
        .engine_sprite_image(&SpriteRef {
            source: SpriteSource::Workspace,
            owner: "Art".into(),
            path: "assets/sprites/allied_fire.png".into(),
        })
        .unwrap();
    assert!(mine.starts_with("data:image/png;base64,"));
    let bad = svc
        .engine_sprite_image(&SpriteRef {
            source: SpriteSource::Workspace,
            owner: "Art".into(),
            path: "../Reds/art/fire.png".into(),
        })
        .unwrap_err();
    assert_eq!(bad.kind, ErrorKind::InvalidInput);
    let missing = svc
        .engine_sprite_image(&SpriteRef {
            source: SpriteSource::Game,
            owner: String::new(),
            path: "sprites/none.png".into(),
        })
        .unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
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

#[test]
fn a_new_image_and_a_file_the_game_does_not_load() {
    let (_fx, svc, _ws) = ctx();
    let new = svc
        .engine_sprite_uses("Art", "assets/sprites/brand_new.png")
        .unwrap();
    assert_eq!(new.uses.len(), 1);
    assert!(new.uses[0].original.is_none());
    assert_eq!(
        (new.uses[0].global.as_str(), new.uses[0].box_width),
        ("brand_new", 8.0)
    );
    assert!(new
        .note
        .as_deref()
        .unwrap_or("")
        .contains("added as a new image"));
    let loose = svc.engine_sprite_uses("Art", "notes/sketch.png").unwrap();
    assert!(loose.uses.is_empty());
    assert!(loose
        .note
        .as_deref()
        .unwrap_or("")
        .contains("does not load this file"));
}

/// The second `[[faction]]` block's images and a vehicle variant's are the faction's too;
/// a variant's debris gets the debris note, not "the game does not load this file".
#[test]
fn a_second_half_and_a_variants_images_are_the_factions() {
    let (_fx, svc, ws) = ctx();
    let write = |rel: &str, bytes: &[u8]| {
        let p = ws.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap();
    };
    write(
        "Both/mod.json",
        br#"{"id": "both", "name": "Both", "version": "1.0.0"}"#,
    );
    write(
        "Both/faction.toml",
        b"schema = 1\n\n[[faction]]\nid = \"example_war\"\nname = \"Example War\"\nreplaces = \"allied\"\n\n[[faction.vehicle_variants]]\nof = \"sherman\"\nid = \"late_tank\"\nbody = \"art/late_body.png\"\ndebris = \"art/late_debris\"\n\n[[faction]]\nid = \"example_war_axis\"\nname = \"Example War Axis\"\nreplaces = \"axis\"\n\n[[faction.vehicles]]\nreskin = \"panzer4\"\nbody = \"art/axis_body.png\"\n",
    );
    write("Both/art/late_body.png", &png(80, 160));
    write("Both/art/late_debris1.png", &png(10, 10));
    write("Both/art/axis_body.png", &png(90, 170));

    let axis = svc.engine_sprite_uses("Both", "art/axis_body.png").unwrap();
    assert_eq!(
        axis.uses
            .iter()
            .map(|u| u.global.as_str())
            .collect::<Vec<_>>(),
        ["panzer4Body"],
        "{axis:?}"
    );
    let body = svc.engine_sprite_uses("Both", "art/late_body.png").unwrap();
    assert_eq!(
        body.uses
            .iter()
            .map(|u| u.global.as_str())
            .collect::<Vec<_>>(),
        ["shermanBody"],
        "{body:?}"
    );
    let debris = svc
        .engine_sprite_uses("Both", "art/late_debris1.png")
        .unwrap();
    let note = debris.note.unwrap_or_default();
    assert!(
        note.contains("vehicle debris") && !note.contains("does not load"),
        "{note}"
    );
}

#[test]
fn a_faction_image_is_saved_into_its_sprites_entry() {
    let (_fx, svc, ws) = ctx();
    let badge = svc.engine_sprite_uses("Reds", "art/badge.png").unwrap();
    assert_eq!(badge.uses.len(), 1, "{badge:?}");
    assert_eq!(badge.uses[0].global, "spec_rifle", "a class badge");
    let fire = svc.engine_sprite_uses("Reds", "art/fire.png").unwrap();
    // The units the faction leaves out wear its base frame too.
    let globals: Vec<&str> = fire.uses.iter().map(|u| u.global.as_str()).collect();
    assert_eq!(
        globals,
        [
            "allied_fire",
            "french_fire",
            "grunt_fire",
            "para_fire",
            "sarge_fire"
        ],
        "{fire:?}"
    );
    let u = &fire.uses[0];
    assert_eq!(
        (u.global.as_str(), u.target),
        ("allied_fire", SpriteTarget::Faction)
    );
    assert_eq!(u.box_width, 60.0);

    // A frame: a place alone in [sprites].
    let saved = svc
        .engine_sprite_save(
            "Reds",
            SpriteSaveRequest {
                global: "allied_fire".into(),
                target: SpriteTarget::Faction,
                place: SpritePlace {
                    flip_x: true,
                    ..place(1.0, 0.0, 60.0, 30.0)
                },
                box_width: 60.0,
                box_height: 30.0,
            },
        )
        .unwrap();
    assert_eq!(
        saved.written,
        "[sprites]\nallied_fire = { offset = [1, 0], flip = \"x\" }"
    );
    assert_eq!(saved.feature_added.as_deref(), Some("faction_sprite_sizes"));

    // A [sprites] file name becomes a table with the file, and back.
    let p = SpritePlace {
        rotate: -90.0,
        ..place(0.0, 0.0, 40.0, 12.0)
    };
    let saved = svc
        .engine_sprite_save(
            "Reds",
            SpriteSaveRequest {
                global: "top_m1".into(),
                target: SpriteTarget::Faction,
                place: p,
                box_width: 40.0,
                box_height: 12.0,
            },
        )
        .unwrap();
    assert_eq!(
        saved.written,
        "[sprites]\ntop_m1 = { file = \"art/rifle.png\", rotate = -90 }"
    );
    let text = fs::read_to_string(ws.join("Reds/faction.toml")).unwrap();
    let report = qm_schema::faction::check_faction(&text, &ws.join("Reds"));
    let f = report.faction.expect("the faction still checks");
    assert_eq!(
        f.sprites.get("top_m1").map(String::as_str),
        Some("art/rifle.png")
    );
    assert_eq!(
        f.sprite_sizes.get("top_m1").and_then(|s| s.rotate),
        Some(-90.0)
    );
    assert_eq!(
        f.sprite_sizes
            .get("allied_fire")
            .and_then(|s| s.flip.clone())
            .as_deref(),
        Some("x")
    );

    svc.engine_sprite_save(
        "Reds",
        SpriteSaveRequest {
            global: "top_m1".into(),
            target: SpriteTarget::Faction,
            place: place(0.0, 0.0, 40.0, 12.0),
            box_width: 40.0,
            box_height: 12.0,
        },
    )
    .unwrap();
    let text = fs::read_to_string(ws.join("Reds/faction.toml")).unwrap();
    assert!(text.contains("top_m1 = \"art/rifle.png\""), "{text}");
    assert!(
        text.contains("[units.base]\nframes = { fire = \"art/fire.png\" }"),
        "the rest is kept: {text}"
    );
}
