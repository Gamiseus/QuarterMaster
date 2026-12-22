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

/// The map editor: a map type edited and not saved is what the preview builds; saved, it is in
/// qm.toml, read back the same; the pieces a member can be come with the game's pictures.
#[test]
fn the_editor_previews_saves_and_reads_back() {
    let Some((_fx, svc)) = ctx() else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let gens = svc.engine_map_generators("Maps").unwrap();
    let g = gens
        .types
        .iter()
        .find(|t| t.generator.name.ends_with(":old_town"))
        .expect("old_town")
        .generator
        .clone();
    let doc = svc.engine_map_type_get("Maps", "old_town").unwrap();
    assert!(
        doc.in_file && doc.json.contains("\"length\":10000"),
        "{}",
        doc.json
    );
    let mut v: serde_json::Value = serde_json::from_str(&doc.json).unwrap();
    v["groups"] = serde_json::json!({ "bales": { "members": [{ "object": "hayBale" }], "count": 7, "spacing": null } });
    let edit = qm_service::ops::map_edit::MapTypeEdit {
        key: "old_town".into(),
        json: v.to_string(),
    };
    let hay = |p: &qm_service::ops::map_preview::MapPreview| {
        p.groups
            .iter()
            .find(|r| r.group.ends_with(":bales"))
            .map(|r| r.placed)
    };
    let before = svc
        .engine_map_preview(
            "Maps",
            MapPreviewRequest {
                generator: g.clone(),
                seed: 2,
                reveal: false,
                edit: None,
            },
        )
        .unwrap();
    assert_eq!(hay(&before), None);
    let edited = svc
        .engine_map_preview(
            "Maps",
            MapPreviewRequest {
                generator: g.clone(),
                seed: 2,
                reveal: false,
                edit: Some(edit.clone()),
            },
        )
        .unwrap();
    assert!(edited.errors.is_empty(), "{:?}", edited.errors);
    assert_eq!(hay(&edited), Some(7), "the edit built: {:?}", edited.groups);
    let saved = svc
        .engine_map_type_save("Maps", "old_town", &edit.json, false)
        .unwrap();
    assert!(saved.message.contains("old_town"), "{saved:?}");
    let again = svc.engine_map_type_get("Maps", "old_town").unwrap();
    let back: serde_json::Value = serde_json::from_str(&again.json).unwrap();
    assert_eq!(back["groups"]["bales"]["count"], 7);
    assert_eq!(back["length"], 10000);
    let file = fs::read_to_string(
        _fx.paths
            .load_settings()
            .workspace_mods_dir
            .unwrap()
            .join("Maps/qm.toml"),
    )
    .unwrap();
    assert!(file.contains("[map_types.old_town.groups.bales]"), "{file}");
    assert!(
        file.contains("# the game's maps are 12600"),
        "its comments kept: {file}"
    );
    let built = svc
        .engine_map_preview(
            "Maps",
            MapPreviewRequest {
                generator: g,
                seed: 2,
                reveal: false,
                edit: None,
            },
        )
        .unwrap();
    assert_eq!(hay(&built), Some(7), "saved: built from the file");
    // A painted mask (black on the left, white on the right): the group's pieces only where
    // it is white.
    {
        use std::io::Write;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&[0, 0, 255]).unwrap();
        let idat = z.finish().unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
        for (name, data) in [
            (&b"IHDR"[..], vec![0, 0, 0, 2, 0, 0, 0, 1, 8, 0, 0, 0, 0]),
            (&b"IDAT"[..], idat),
            (&b"IEND"[..], vec![]),
        ] {
            png.extend_from_slice(&(data.len() as u32).to_be_bytes());
            png.extend_from_slice(name);
            png.extend_from_slice(&data);
            png.extend_from_slice(&[0, 0, 0, 0]);
        }
        let mods = _fx.paths.load_settings().workspace_mods_dir.unwrap();
        fs::create_dir_all(mods.join("Maps/map")).unwrap();
        fs::write(mods.join("Maps/map/mask.png"), png).unwrap();
        let mut v: serde_json::Value =
            serde_json::from_str(&svc.engine_map_type_get("Maps", "old_town").unwrap().json)
                .unwrap();
        v["groups"]["painted"] = serde_json::json!({ "members": [{ "image": "dirt1", "as": "decal" }], "count": 25, "spacing": 30, "overlap": true, "area": { "from": 2000, "to": 4000 }, "mask": "map/mask.png" });
        let p = svc
            .engine_map_preview(
                "Maps",
                MapPreviewRequest {
                    generator: gens
                        .types
                        .iter()
                        .find(|t| t.generator.name.ends_with(":old_town"))
                        .unwrap()
                        .generator
                        .clone(),
                    seed: 4,
                    reveal: false,
                    edit: Some(qm_service::ops::map_edit::MapTypeEdit {
                        key: "old_town".into(),
                        json: v.to_string(),
                    }),
                },
            )
            .unwrap();
        let painted: Vec<_> = p
            .pieces
            .iter()
            .filter(|x| x.group.ends_with(":painted"))
            .collect();
        assert_eq!(painted.len(), 25, "{:?}", p.groups);
        assert!(
            painted.iter().all(|x| (x.bx[0] + x.bx[2]) / 2.0 >= 3000.0),
            "all on the white half: {painted:?}"
        );
    }
    // A new map type, fought on; then taken out again.
    let made = svc
        .engine_map_type_save(
            "Maps",
            "fresh_fields",
            r#"{"name":"Fresh fields","length":6000}"#,
            true,
        )
        .unwrap();
    assert!(made.message.contains("[map] types lists it"), "{made:?}");
    let qm = _fx
        .paths
        .load_settings()
        .workspace_mods_dir
        .unwrap()
        .join("Maps/qm.toml");
    let text = fs::read_to_string(&qm).unwrap();
    assert!(
        text.contains("[map_types.fresh_fields]")
            && text.contains("{ type = \"fresh_fields\", weight = 1 }"),
        "{text}"
    );
    assert!(svc
        .engine_map_generators("Maps")
        .unwrap()
        .types
        .iter()
        .any(|t| t.generator.name.ends_with(":fresh_fields")));
    svc.engine_map_type_delete("Maps", "fresh_fields").unwrap();
    assert!(!fs::read_to_string(&qm).unwrap().contains("fresh_fields"));
    let pieces = svc.engine_map_catalogue("Maps").unwrap();
    let barn = pieces.iter().find(|p| p.name == "barn").expect("barn");
    assert!(barn.picture.is_some() && barn.list == "buildings");
    assert_eq!(pieces.iter().filter(|p| p.kind == "tree").count(), 10);
    assert!(pieces
        .iter()
        .filter(|p| p.kind == "tree")
        .all(|p| p.picture.is_some()));
}

/// Map types of the old keys build as they did: the `map-types` template's and one that uses
/// every old key at least once, for eight seeds, each draw's image and place hashed and held
/// against `old_maps.golden` (written again with QM_UPDATE_GOLDENS=1).
#[test]
fn old_map_types_build_the_same() {
    let Some((_fx, svc)) = ctx_with("map-types", &["mod.json", "qm.toml"]) else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let wsdir = _fx.paths.load_settings().workspace_mods_dir.unwrap();
    let every = r#"
[map_types.every_key]
length = 9000
start = "hedgerow"
background = "mudBg"
ground = { spots = 40, mud = 5, leaves = 200, flowers = 30, plants = 30 }
roads = [{ kind = "dirt", count = 2, from = 1000, to = 6000 }, { kind = "cobble", along = true, rows = [500], from = 6500, to = 9000 }]
buildings = [
  { object = "barn", count = 2, layout = "scatter", from = 1500, to = 4000 },
  { object = ["smallHouse", "tinyHouse"], count = 6, layout = "rows", rows = [200, 520], from = 4200, to = 6200, gap = 40, vacant = 20 },
  { object = "cityBlock", count = 6, layout = "blocks", from = 6500, street = "cobble", street_width = 120, cross_streets = true, section = 1 },
]
rooftops = { chance = 100, on = ["cityBlock"], object = "sandBags", buff = "highGround" }
trees = 30
rocks = 15
hedges = 4
objects = [{ object = "crate", count = 6, on_roads = false }, { object = "car", count = 2, on_roads = true }]
"#;
    let path = wsdir.join("Maps/qm.toml");
    let mut text = fs::read_to_string(&path).unwrap();
    let at = text.find("\n[map]").unwrap() + 1;
    text.insert_str(at, &format!("{every}\n"));
    fs::write(&path, text).unwrap();
    let gens = svc.engine_map_generators("Maps").unwrap();
    let mut lines = Vec::new();
    for name in ["old_town", "market_town", "every_key"] {
        let g = gens
            .types
            .iter()
            .find(|t| {
                t.generator.name.ends_with(name) || t.generator.name.contains(&format!(":{name}"))
            })
            .unwrap_or_else(|| {
                panic!(
                    "{name}: {:?} {:?}",
                    gens.why_not,
                    gens.types
                        .iter()
                        .map(|t| &t.generator.name)
                        .collect::<Vec<_>>()
                )
            })
            .generator
            .clone();
        for seed in 1..=8 {
            let p = svc
                .engine_map_preview(
                    "Maps",
                    MapPreviewRequest {
                        generator: g.clone(),
                        seed,
                        reveal: false,
                        edit: None,
                    },
                )
                .unwrap();
            assert!(p.errors.is_empty(), "{name} {seed}: {:?}", p.errors);
            // Each draw's image and place, sorted: the map's pieces, whatever order they draw in
            // (the game draws a rooftop's pieces after the roofs, through QuarterMaster's hook).
            let mut drawn: Vec<String> = p
                .draws
                .iter()
                .map(|d| {
                    let img = p.images.iter().find(|i| i.id == d.image);
                    let what = img
                        .and_then(|i| i.global.clone())
                        .or_else(|| {
                            img.and_then(|i| i.picture.as_ref().map(|x| x.sprite.path.clone()))
                        })
                        .unwrap_or_default();
                    let m: Vec<String> = d.m.iter().map(|v| format!("{v:.3}")).collect();
                    format!("{what} {}\n", m.join(" "))
                })
                .collect();
            drawn.sort();
            let mut h = <sha2::Sha256 as sha2::Digest>::new();
            for line in &drawn {
                sha2::Digest::update(&mut h, line.as_bytes());
            }
            lines.push(format!(
                "{name} {seed} {} {:x}",
                p.draws.len(),
                sha2::Digest::finalize(h)
            ));
        }
    }
    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/old_maps.golden");
    let got = lines.join("\n") + "\n";
    if std::env::var("QM_UPDATE_GOLDENS").is_ok() {
        fs::create_dir_all(golden.parent().unwrap()).unwrap();
        fs::write(&golden, &got).unwrap();
        return;
    }
    let want =
        fs::read_to_string(&golden).expect("old_maps.golden (QM_UPDATE_GOLDENS=1 writes it)");
    for (w, g) in want.lines().zip(got.lines()) {
        assert_eq!(w, g, "an old map type builds differently");
    }
    assert_eq!(want.lines().count(), got.lines().count());
}

/// The game's pieces that build themselves (river, crater, bigWater) and QuarterMaster's tomb,
/// barbed wire and minefield land where a group asks, on the game's own code; a
/// river span gets its bridge where a road crosses it.
#[test]
fn the_games_builders_land_where_asked() {
    let Some((_fx, svc)) = ctx_with("map-groups", &["mod.json"]) else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let wsdir = _fx.paths.load_settings().workspace_mods_dir.unwrap();
    let one = |name: &str, object: &str, x: u32, y: u32| {
        format!(
            "[map_types.example_builders.groups.{name}]\nmembers = [{{ object = \"{object}\" }}]\ncount = 1\noverlap = true\narea = {{ from = {x}, to = {}, top = {y}, bottom = {} }}\n\n",
            x + 2,
            y + 2
        )
    };
    let toml = format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[map_types.example_builders]\nlength = 6000\n\n\
         [map_types.example_builders.groups.creek]\nspan = \"across\"\nriver = true\narea = {{ from = 3000, to = 3000 }}\nbridge = \"deck\"\nmembers = [{{ id = \"deck\", image = \"hayBale\", as = \"decal\" }}]\n\n\
         [map_types.example_builders.groups.lane]\nspan = \"along\"\nroad = true\narea = {{ top = 360, bottom = 360 }}\n\n{}{}{}{}{}\
         [map]\ntypes = [{{ type = \"example_builders\" }}]\n",
        one("holes", "crater", 1500, 359),
        one("pond", "bigWater", 4500, 359),
        one("wire", "barbWire", 2000, 600),
        one("graves", "tomb", 5000, 300),
        one("mines", "minefield", 1200, 200),
    ) + "[map_types.example_builders.groups.houses]\nmembers = [{ object = \"magdeburgHouse\" }]\ncount = 1\noverlap = true\narea = { from = 5500, to = 5502, top = 600, bottom = 602 }\n\n\
         [map_types.example_builders.groups.track]\nspan = \"across\"\nroad = \"rail\"\narea = { from = 2500, to = 2500 }\n\n\
         [map_types.example_builders.groups.posts]\nmembers = [{ object = \"crate\", garrison = { units = [{ unit = \"base\" }] } }]\ncount = 1\noverlap = true\narea = { from = 700, to = 702, top = 100, bottom = 102 }\n\n\
         [[map_types.example_builders.areas]]\nfrom = 3500\nto = 3900\ntop = 100\nbottom = 300\nkind = \"impassable\"\nobstacle = true\nmargin = 12\n\n\
         [[map_types.example_builders.areas]]\nx = 5200\ny = 200\nradius = 90\nzone = {}\n\n\
         [[map_types.example_builders.roads]]\nkind = \"dirt\"\nfrom = 4100\nto = 4101\n";
    fs::write(wsdir.join("Maps/qm.toml"), toml).unwrap();
    let gens = svc.engine_map_generators("Maps").unwrap();
    let g = gens
        .types
        .iter()
        .find(|t| t.generator.name.contains("example_builders"))
        .expect("the map type")
        .generator
        .clone();
    let p = svc
        .engine_map_preview(
            "Maps",
            MapPreviewRequest {
                generator: g,
                seed: 3,
                reveal: false,
                edit: None,
            },
        )
        .unwrap();
    assert!(p.errors.is_empty(), "{:?}", p.errors);
    assert!(
        !p.warnings
            .iter()
            .any(|w| w.contains("made nothing") || w.contains("has no")),
        "{:?}",
        p.warnings
    );
    // Where each game image is drawn: the middle of its box under the draw's transform.
    let at = |global: &str| -> Vec<(f64, f64)> {
        let ids: Vec<(u32, f64, f64)> = p
            .images
            .iter()
            .filter(|i| i.global.as_deref() == Some(global))
            .map(|i| (i.id, i.box_width, i.box_height))
            .collect();
        p.draws
            .iter()
            .filter_map(|d| {
                let (_, w, h) = ids.iter().find(|(id, ..)| *id == d.image)?;
                let m = d.m;
                Some((
                    m[0] * w / 2.0 + m[2] * h / 2.0 + m[4],
                    m[1] * w / 2.0 + m[3] * h / 2.0 + m[5],
                ))
            })
            .collect()
    };
    let near = |global: &str, x: f64, y: f64, reach: f64| {
        let spots = at(global);
        assert!(
            spots
                .iter()
                .any(|(a, b)| (a - x).abs() <= reach && (b - y).abs() <= reach),
            "{global} near {x},{y}: {spots:?}"
        );
    };
    near("river", 3000.0, 360.0, 400.0);
    near("crater", 1501.0, 360.0, 2.0);
    near("bigWater", 4501.0, 360.0, 2.0);
    near("barbWire", 2001.0, 601.0, 2.0);
    near("hayBale", 3000.0, 360.0, 1.0);
    near("magdeburgHouse_floor", 5501.0, 601.0, 30.0);
    near("railTop", 2500.0, 360.0, 60.0);
    // The areas drawn on it, by their place in the list; its own road by its entry; what a
    // piece starts with the battle.
    let a: Vec<_> = p.areas.iter().filter(|a| a.index.is_some()).collect();
    assert_eq!(a.len(), 2, "{:?}", p.areas);
    assert!(a[0].obstacle && a[0].margin == 12.0 && !a[0].circle);
    assert_eq!(a[0].nums, [3500.0, 100.0, 3900.0, 300.0]);
    assert!(a[1].circle && !a[1].obstacle && a[1].index == Some(1));
    let road = p
        .pieces
        .iter()
        .find_map(|q| q.entry.as_ref().map(|e| (e, q.bx)));
    let (e, bx) = road.expect("the type's road");
    assert!(e.list == "roads" && e.index == 0 && bx[0] < 4101.0 && bx[2] > 4100.0);
    assert!(p
        .carried
        .iter()
        .any(|c| c.key == "garrison" && (c.x - 701.0).abs() <= 2.0));
    assert!(
        ["tomb1", "tomb2", "tomb3"].iter().any(|t| at(t)
            .iter()
            .any(|(x, y)| (x - 5001.0).abs() <= 2.0 && (y - 301.0).abs() <= 2.0)),
        "a tomb where asked"
    );
}

/// A map type's groups build on the game's own code: the trees, rocks, decals and objects each
/// group puts down are drawn, the same seed gives the same map, and no group runs out of room
/// or time.
#[test]
fn map_groups_build_on_the_games_code() {
    let Some((_fx, svc)) = ctx_with("map-groups", &["mod.json", "qm.toml", "map/bush.png"]) else {
        eprintln!("the game's cache or lua51.dll not found; skipped");
        return;
    };
    let gens = svc.engine_map_generators("Maps").unwrap();
    assert!(gens.why_not.is_none(), "{:?}", gens.why_not);
    let g = gens
        .types
        .iter()
        .find(|t| t.generator.name.contains("example_woods"))
        .unwrap_or_else(|| {
            panic!(
                "the woods: {:?}",
                gens.types
                    .iter()
                    .map(|t| &t.generator.name)
                    .collect::<Vec<_>>()
            )
        })
        .generator
        .clone();
    let mut first = None;
    for seed in [1, 2, 3, 1234, 99999] {
        let t = std::time::Instant::now();
        let p = svc
            .engine_map_preview(
                "Maps",
                MapPreviewRequest {
                    generator: g.clone(),
                    seed,
                    reveal: false,
                    edit: None,
                },
            )
            .unwrap();
        let count = |l: &str| p.counts.iter().find(|c| c.list == l).map_or(0, |c| c.count);
        eprintln!(
            "seed {seed}: {:?} ms; forest {}, rocks {}, deco {}, placeables {}; groups {:?}; warnings {:?}",
            t.elapsed().as_millis(),
            count("forest"),
            count("rocks"),
            count("deco"),
            count("placeables"),
            p.groups.iter().map(|g| (g.group.rsplit(':').next().unwrap_or(""), g.ms)).collect::<Vec<_>>(),
            p.warnings
        );
        assert!(p.errors.is_empty(), "seed {seed}: {:?}", p.errors);
        assert_eq!(p.map_type.as_deref(), Some("example_mod:example_woods"));
        assert!(
            count("forest") >= 100,
            "seed {seed}: the woods' trees: {}",
            count("forest")
        );
        assert!(count("rocks") > 0, "seed {seed}: the oaks' rocks");
        assert!(
            p.groups
                .iter()
                .any(|g| g.group.ends_with(":trees") && g.placed == 120),
            "seed {seed}: the groups' report: {:?}",
            p.groups
        );
        assert!(
            !p.warnings.iter().any(|w| w.contains("time ran out")),
            "seed {seed}: {:?}",
            p.warnings
        );
        let unread = p.images.iter().filter(|i| i.picture.is_none()).count();
        assert_eq!(unread, 0, "seed {seed}: every image read");
        // The bushes, the mod's own image on decals, drawn as that image (QuarterMaster's hooks).
        let bush = p
            .images
            .iter()
            .find(|i| {
                i.picture
                    .as_ref()
                    .is_some_and(|x| x.sprite.path.ends_with("bush.png"))
            })
            .map(|i| i.id);
        assert!(
            bush.is_some_and(|id| p.draws.iter().any(|d| d.image == id)),
            "seed {seed}: the bushes drawn"
        );
        if seed == 1 {
            first = Some(p.draws.iter().map(|d| (d.image, d.m)).collect::<Vec<_>>());
        }
    }
    let again = svc
        .engine_map_preview(
            "Maps",
            MapPreviewRequest {
                generator: g,
                seed: 1,
                reveal: false,
                edit: None,
            },
        )
        .unwrap();
    // Every draw where it was, as every co-op player's game builds it from the same seed.
    assert_eq!(
        Some(
            again
                .draws
                .iter()
                .map(|d| (d.image, d.m))
                .collect::<Vec<_>>()
        ),
        first,
        "the same seed, the same map"
    );
    // The village: road spans and houses along the high street, through the game's builders.
    let v = gens
        .types
        .iter()
        .find(|t| t.generator.name.contains("example_village"))
        .expect("the village")
        .generator
        .clone();
    for seed in [1, 2, 3, 1234, 99999] {
        let p = svc
            .engine_map_preview(
                "Maps",
                MapPreviewRequest {
                    generator: v.clone(),
                    seed,
                    reveal: false,
                    edit: None,
                },
            )
            .unwrap();
        let count = |l: &str| p.counts.iter().find(|c| c.list == l).map_or(0, |c| c.count);
        eprintln!(
            "village seed {seed}: road {}, buildings {}; warnings {:?}",
            count("road"),
            count("buildings"),
            p.warnings
        );
        assert!(p.errors.is_empty(), "village seed {seed}: {:?}", p.errors);
        assert!(
            count("road") >= 3,
            "village seed {seed}: two lanes and the high street"
        );
        assert!(
            count("buildings") >= 10,
            "village seed {seed}: houses: {}",
            count("buildings")
        );
        let unread = p.images.iter().filter(|i| i.picture.is_none()).count();
        assert_eq!(unread, 0, "village seed {seed}: every image read");
    }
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
                    edit: None,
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
        // The ground the battle has there: the Campaign's by its step, a map type's own or
        // the first step's.
        let ground = p
            .images
            .iter()
            .find(|i| Some(i.id) == p.backdrop)
            .and_then(|i| i.picture.as_ref())
            .map(|s| s.sprite.path.clone())
            .unwrap_or_else(|| panic!("{}: the ground", g.name));
        let own = match g.name.as_str() {
            "hedgerows" | "st_lo" | "heart_of_germany" | "elbe_river" => Some("bg"),
            "vire" => Some("bgBrest"),
            "outskirts_of_brest" => Some("bgBrestActual"),
            "hurtgen_forest" => Some("mudBg"),
            "ardenne" | "Xmas" => Some("bgSnow"),
            "cologne_plain" => Some("bgCologne"),
            "magdeburg_corridor" => Some("bgMagdeburg"),
            _ => None,
        };
        if let Some(own) = own {
            assert_eq!(ground, format!("sprites/{own}.png"), "{}", g.name);
        }
        assert!(
            !p.warnings
                .iter()
                .any(|w| w.contains("love.load") || w.contains("nothing in this")),
            "{}: {:?}",
            g.name,
            p.warnings
        );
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
        // Each builds what the game builds on its days: the Elbe's town has no Magdeburg houses.
        if ["heart_of_germany", "magdeburg_corridor", "elbe_river"].contains(&g.name.as_str()) {
            let houses = p.images.iter().any(|i| {
                i.global
                    .as_deref()
                    .is_some_and(|n| n.starts_with("magdeburgHouse"))
            });
            assert_eq!(houses, g.name == "magdeburg_corridor", "{}", g.name);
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
                        edit: None,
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
