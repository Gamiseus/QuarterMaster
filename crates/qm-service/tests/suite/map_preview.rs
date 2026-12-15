#![allow(clippy::unwrap_used, clippy::expect_used)]
//! The map preview on the real game: its Lua and images from `game/mnb.exe` and its
//! `lua51.dll`, in a `game/` folder next to the repository. Skipped when they are not there.
//! With QM_MAP_OUT set, each preview is written there as JSON, for a look.
use crate::support;
use qm_manager::vanilla_assets::VanillaAssetListing;
use qm_service::net::NetPolicy;
use qm_service::ops::map_preview::{MapGenerator, MapPreviewRequest};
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
    let dll = ws().join("game/lua51.dll");
    let exe = ws().join("game/mnb.exe");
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
    let tpl = ws().join("Quartermaster/templates/map-types");
    let m = wsdir.join("Maps");
    fs::create_dir_all(&m).unwrap();
    for f in ["mod.json", "qm.toml"] {
        fs::copy(tpl.join(f), m.join(f)).unwrap();
    }
    Some((fx, svc))
}

/// Each sector of the Campaign, the Classic mode's battles, the game's events and a mod's map
/// type build and draw on the game's own code: the ground, its tiles, the buildings' floors and roofs, the
/// objects, each image known as the game shows it.
#[test]
fn maps_build_and_draw_on_the_games_code() {
    let Some((_fx, svc)) = ctx() else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let gens = svc.engine_map_generators("Maps").unwrap();
    assert!(gens.why_not.is_none(), "{:?}", gens.why_not);
    assert!(!gens.types.is_empty(), "the template's map types");
    let out = std::env::var("QM_MAP_OUT").ok();
    let mut picks: Vec<MapGenerator> = gens.game.iter().map(|c| c.generator.clone()).collect();
    picks.push(gens.types[0].generator.clone());
    for g in picks {
        let t = std::time::Instant::now();
        let p = svc
            .engine_map_preview(
                "Maps",
                MapPreviewRequest {
                    generator: g.clone(),
                    seed: 1234,
                    reveal: false,
                },
            )
            .unwrap();
        let counts: Vec<String> = p
            .counts
            .iter()
            .map(|c| format!("{} {}", c.list, c.count))
            .collect();
        eprintln!(
            "{:>22}: {:?}, {} draws, {} shapes, {} images ({} unread), {:?} ms; {}; errors {:?}; warnings {}",
            g.name,
            p.map_type,
            p.draws.len(),
            p.shapes.len(),
            p.images.len(),
            p.images.iter().filter(|i| i.picture.is_none()).count(),
            t.elapsed().as_millis(),
            counts.join(", "),
            p.errors,
            p.warnings.len()
        );
        if let Some(dir) = &out {
            let file = format!("{dir}/{}.json", g.name.replace(':', "_"));
            fs::write(file, serde_json::to_string(&p).unwrap()).unwrap();
        }
        assert!(p.errors.is_empty(), "{}: {:?}", g.name, p.errors);
        assert!(
            p.shapes.iter().all(|s| s.nums[0] < 100_000.0),
            "{}: no interface shapes",
            g.name
        );
        assert!(p.backdrop.is_some(), "{}: the ground", g.name);
        assert!(p.draws.len() > 50, "{}: {} draws", g.name, p.draws.len());
        let unread: Vec<&qm_service::ops::map_preview::MapImage> =
            p.images.iter().filter(|i| i.picture.is_none()).collect();
        assert!(unread.is_empty(), "{}: {:?}", g.name, unread);
        // The template's [campaign] puts its old_town in Aachen: the mod's map, said.
        if g.name == "aachen" {
            assert_eq!(p.map_type.as_deref(), Some("example_mod:old_town"));
        }
        if g.name == "hedgerows" {
            assert_eq!(p.map_type, None, "the game's own");
            assert!(p.night.is_none(), "a day battle");
        }
        if g.name == "Halloween" {
            assert!(p.night.is_some(), "Moongrave is a night battle");
        }
        // What a battle hides until spotted, drawn when asked for: more draws, none fewer.
        let hidden = p
            .counts
            .iter()
            .find(|c| c.list == "hidden")
            .map_or(0, |c| c.count);
        if hidden > 0 {
            let shown = svc
                .engine_map_preview(
                    "Maps",
                    MapPreviewRequest {
                        generator: g.clone(),
                        seed: 1234,
                        reveal: true,
                    },
                )
                .unwrap();
            assert!(shown.errors.is_empty(), "{}: {:?}", g.name, shown.errors);
            // The game draws an enemy soldier unspotted at no alpha: seen counts what shows.
            let seen = |q: &qm_service::ops::map_preview::MapPreview| {
                q.draws.iter().filter(|d| d.color[3] > 0.0).count()
            };
            eprintln!(
                "    hidden {hidden}: {} seen against {}",
                seen(&shown),
                seen(&p)
            );
            assert!(seen(&shown) > seen(&p), "{}: the hidden drawn", g.name);
        }
    }
}
