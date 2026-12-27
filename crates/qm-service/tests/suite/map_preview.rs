#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The map preview on the real game: its Lua and images from `game/mnb.exe` and its
//! `lua51.dll`, in a `game/` folder next to the repository. Skipped when they are not there.
//! With QM_MAP_OUT set, each preview is written there as JSON, for a look.
use crate::support;
use qm_manager::vanilla_assets::VanillaAssetListing;
use qm_service::net::NetPolicy;
use qm_service::ops::map_preview::MapPreviewRequest;
use qm_service::testing::{self, FakeProbe, RecordingSink};
use qm_service::{Service, VanillaFiles};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn ws() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn lua_files(dir: &Path, rel: &str, out: &mut HashMap<String, String>) {
    for e in fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        let name = format!("{rel}{}", e.file_name().to_string_lossy());
        if p.is_dir() {
            lua_files(&p, &format!("{name}/"), out);
        } else if name.ends_with(".lua") {
            out.insert(
                name,
                String::from_utf8_lossy(&fs::read(&p).unwrap()).into_owned(),
            );
        }
    }
}

fn ctx() -> Option<(support::Fixture, Service)> {
    ctx_with("map-types", &["mod.json", "qm.toml"])
}

fn ctx_with(template: &str, files_of: &[&str]) -> Option<(support::Fixture, Service)> {
    let dll = qm_schema::dev_game!().join("lua51.dll");
    let exe = qm_schema::dev_game!().join("mnb.exe");
    if !dll.is_file() || !exe.is_file() {
        return None;
    }
    let fx = support::Fixture::new();
    // The game's Lua and its images listing, read from its archive into this test's own folder.
    let info = fx.paths.ensure_vanilla_cache(&exe).ok()?;
    fs::copy(&dll, fx.game_dir.join("lua51.dll")).unwrap();
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    let mut files = HashMap::new();
    lua_files(&info.cache_dir, "", &mut files);
    let listing = VanillaAssetListing::load_or_build(&info).map(Arc::new);
    testing::seed_vanilla(
        &svc,
        VanillaFiles {
            game_version: "test".into(),
            info: Some(info),
            files,
            assets: None,
            listing,
        },
    );
    let wsdir = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let tpl = ws().join("Quartermaster/templates").join(template);
    let m = wsdir.join("Maps");
    fs::create_dir_all(&m).unwrap();
    for f in files_of {
        if let Some(dir) = m.join(f).parent() {
            fs::create_dir_all(dir).unwrap();
        }
        fs::copy(tpl.join(f), m.join(f)).unwrap();
    }
    Some((fx, svc))
}

/// One of the game's battles and a mod's map type build and draw on the game's own code.
#[test]
fn maps_build_and_draw_on_the_games_code() {
    let Some((_fx, svc)) = ctx() else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let gens = svc.engine_map_generators("Maps").unwrap();
    assert!(gens.why_not.is_none(), "{:?}", gens.why_not);
    let game = gens
        .game
        .iter()
        .find(|c| c.generator.name == "hedgerows")
        .expect("the hedgerows");
    for g in [game.generator.clone(), gens.types[0].generator.clone()] {
        let p = svc
            .engine_map_preview(
                "Maps",
                MapPreviewRequest {
                    generator: g.clone(),
                    seed: 1234,
                    reveal: false,
                    edit: None,
                },
            )
            .unwrap();
        assert!(p.errors.is_empty(), "{}: {:?}", g.name, p.errors);
        assert!(p.draws.len() > 50, "{}: {} draws", g.name, p.draws.len());
        let unread: Vec<_> = p.images.iter().filter(|i| i.picture.is_none()).collect();
        assert!(unread.is_empty(), "{}: {:?}", g.name, unread);
    }
}
