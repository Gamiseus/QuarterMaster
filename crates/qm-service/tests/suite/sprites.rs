#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_service::net::NetPolicy;
use qm_service::ops::sprites::SpriteKind;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service};
use std::io::Write;
use std::sync::Arc;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nfake-image-bytes";

fn ctx() -> (support::Fixture, Service) {
    let fx = support::Fixture::new();
    // A game payload with one ribbon, one award and the localisation file.
    let file = std::fs::File::create(&fx.game_exe).unwrap();
    let mut zip = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("main.lua", opts).unwrap();
    zip.write_all(b"gameVersion = \"0.5.3b\"\n").unwrap();
    zip.start_file("sprites/rib4.png", opts).unwrap();
    zip.write_all(PNG).unwrap();
    zip.start_file("sprites/award7.png", opts).unwrap();
    zip.write_all(PNG).unwrap();
    zip.start_file("includes/localisation.lua", opts).unwrap();
    zip.write_all(b"ribName_4 = \"Butcher\"\nribDesc_4 = \"Gib 250 enemies\"\n")
        .unwrap();
    zip.finish().unwrap();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    (fx, svc)
}

#[test]
fn sprite_from_love_payload() {
    let (_fx, svc) = ctx();
    let url = svc.game_sprite_get(SpriteKind::Ribbon, 4).unwrap();
    assert!(url.starts_with("data:image/png;base64,iVBORw0KGg"), "{url}");
    assert!(svc.game_sprite_get(SpriteKind::Award, 7).is_ok());
    // Cached: the same answer without reading the archive again.
    assert_eq!(svc.game_sprite_get(SpriteKind::Ribbon, 4).unwrap(), url);
}

#[test]
fn missing_sprite_not_found() {
    let (_fx, svc) = ctx();
    assert_eq!(
        svc.game_sprite_get(SpriteKind::Ribbon, 999)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
}

#[test]
fn ribbon_names_come_from_the_game() {
    let (_fx, svc) = ctx();
    let ribbons = svc.game_ribbons_get().unwrap();
    assert_eq!(ribbons.len(), 1);
    assert_eq!(ribbons[0].id, 4);
    assert_eq!(ribbons[0].name, "Butcher");
    assert_eq!(ribbons[0].description, "Gib 250 enemies");
}

#[test]
fn unpacked_game_folder_is_read_too() {
    let fx = support::Fixture::new();
    let dir = fx.game_dir.join("sprites");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("rib9.png"), PNG).unwrap();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    assert!(svc.game_sprite_get(SpriteKind::Ribbon, 9).is_ok());
}
