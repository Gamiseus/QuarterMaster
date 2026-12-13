//! The Mod Engine's map preview: a whole battle map as the game builds and draws it. The game's
//! own Lua (its cached sources) builds the map with one of its map builders, a Classic map by
//! number, or a workspace mod's map type through QuarterMaster's runtimes, with the mod's data
//! tables applied as the loader hands them to the game; then the game's own `drawState0` draws
//! it, and every draw is recorded (`map_preview.lua`, on the game's `lua51.dll`). The view
//! replays the draws with each image as the game shows it with the mod on.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::sprite_lineup::{SpriteItem, SpritePlace};
use crate::ops::vehicle_run::lua_literal;
use crate::service::Service;
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

const HARNESS: &str = include_str!("map_preview.lua");

/// The Campaign's sectors in order: QuarterMaster's key (`QM.Where`, what `[campaign]`'s
/// `where = { sectors = [...] }` takes), the game's name (`sectorTell`), and the first and last
/// step of the Campaign it is built for (`generateBiome`, by `player.gainz`). Every
/// step of a sector is built the same (measured: one seed, any step of the sector, the same
/// draws), so a sector is built as its last step, with all its progress switched on (the
/// anti-tank guns from step 6, for one).
pub const CAMPAIGN_SECTORS: &[(&str, &str, u32, u32)] = &[
    ("omaha_beach", "Omaha Beach", 1, 1),
    ("aure_valley", "Aure Valley", 2, 4),
    ("hedgerows", "Hedgerows", 5, 24),
    ("st_lo", "St-Lo", 25, 47),
    ("vire", "Vire", 48, 61),
    ("operation_luttich", "Operation Lüttich", 62, 67),
    ("outskirts_of_brest", "Outskirts of Brest", 68, 84),
    ("brest_fortress", "Brest Fortress", 85, 104),
    ("siegfried_line", "Siegfried Line", 105, 107),
    ("aachen", "Aachen", 108, 136),
    ("hurtgen_forest", "Hürtgen Forest", 137, 162),
    ("rhine", "Rhine", 163, 184),
    ("ardenne", "Ardenne", 185, 215),
    ("roer", "Roer", 216, 231),
    ("cologne_plain", "Cologne Plain", 232, 261),
    ("munchen_gladbach", "München-Gladbach", 262, 267),
    ("heart_of_germany", "Heart of Germany", 268, 329),
    ("elbe_river", "Elbe River", 330, 332),
];

/// The game's events, by their `specialEvent` (the battles `mapReset` builds for each when the
/// Classic mode's event is on, `mnb2SubGame` 99), with a name from the game's own description of
/// each (`specialEventTxt_<event>`).
pub const GAME_EVENTS: &[(&str, &str)] = &[
    ("Brest", "Brest"),
    ("HoG", "Heart of Germany"),
    ("Aachen", "Aachen"),
    ("Xmas", "Christmas around Bastogne"),
    ("Cologne", "Cologne"),
    ("Outskirt", "Hill 103, outskirts of Brest"),
    ("Halloween", "Moongrave"),
    ("Remembrance", "Remembrance Day Offensive"),
];

/// What builds the map: `sector` (a sector of the Campaign, `name` its key in
/// `CAMPAIGN_SECTORS`), `classic` (a battle of the Classic mode: `battle`, or `trench` for the
/// advanced trench mode), `event` (one of the game's events, `name` its `specialEvent`, as in
/// `GAME_EVENTS`) or `type` (a map type of the mod, `name` its full id `mod:key`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapGenerator {
    pub kind: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapGeneratorChoice {
    pub generator: MapGenerator,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapGenerators {
    /// The Campaign's sectors in order, the Classic mode's battles, then the game's events.
    pub game: Vec<MapGeneratorChoice>,
    /// The mod's map types.
    pub types: Vec<MapGeneratorChoice>,
    /// Why no map can be built (the game not set); none when it can.
    pub why_not: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapPreviewRequest {
    pub generator: MapGenerator,
    pub seed: i64,
    /// Draw what a battle keeps hidden until it is spotted (enemy soldiers and vehicles, mines,
    /// crates not found yet).
    pub reveal: bool,
}

/// An image the draws use, as the game shows it with the mod on: the picture drawn in the box
/// the game's code sees, at its place in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapImage {
    pub id: u32,
    pub global: Option<String>,
    /// The picture; none when it can't be read (it is left out).
    pub picture: Option<SpriteItem>,
    pub box_width: f64,
    pub box_height: f64,
    pub place: Option<SpritePlace>,
    /// Where it comes from: `game`, `assets`, `faction` or `map` (a map type's own file).
    pub from: String,
}

/// One draw of the game's: image `image`'s box (0..box_width, 0..box_height) under the matrix
/// `m` (x' = a x + c y + e, y' = b x + d y + f), tinted by `color` (0 to 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapDraw {
    pub image: u32,
    pub m: [f64; 6],
    pub color: [f64; 4],
    /// Drawn adding light (the game's "add" blend).
    pub add: bool,
    /// The part of the image drawn, in its box: x, y, width, height.
    pub quad: Option<[f64; 4]>,
}

/// A shape the game draws on the map: `rectangle` (x, y, w, h), `circle` (x, y, r), `ellipse`
/// (x, y, rx, ry), `line` or `polygon` (x1, y1, x2, y2, ...), under `m`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapShape {
    pub kind: String,
    pub fill: bool,
    pub m: [f64; 6],
    pub color: [f64; 4],
    pub nums: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapOverlay {
    pub image: u32,
    pub alpha: f64,
}

/// How many of each list the map holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapCount {
    pub list: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapPreview {
    /// Where the battle ends (`player.endLine`); the map is drawn to past it.
    pub end_line: f64,
    pub images: Vec<MapImage>,
    /// The game's draws in its order, then its shapes; the backdrop under each screen first.
    pub draws: Vec<MapDraw>,
    pub shapes: Vec<MapShape>,
    /// The backdrop the game draws under each 1280 by 720 screen (its `bg`).
    pub backdrop: Option<u32>,
    /// The night the game lays over each screen of a night battle (its `nightSky`), at this
    /// alpha (0 to 1).
    pub night: Option<MapOverlay>,
    pub counts: Vec<MapCount>,
    /// What the game's code or QuarterMaster warned about while it built and drew the map.
    pub warnings: Vec<String>,
    /// Why the build or the drawing stopped short.
    pub errors: Vec<String>,
    /// The map type QuarterMaster built it with (`mod:key`), when a mod's `[campaign]` or
    /// `[map]` put one in place of the game's map.
    pub map_type: Option<String>,
}

fn not_found(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::NotFound, msg)
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

fn nums(f: &[&str]) -> Vec<f64> {
    f.iter().map(|x| x.parse().unwrap_or(0.0)).collect()
}

fn six(v: &[f64]) -> [f64; 6] {
    [v[0], v[1], v[2], v[3], v[4], v[5]]
}

fn four(v: &[f64]) -> [f64; 4] {
    [v[0], v[1], v[2], v[3]]
}

/// The lines the harness returns, read; images as (id, global, path).
#[allow(clippy::type_complexity)]
fn read_lines(text: &str) -> (Vec<(u32, Option<String>, Option<String>)>, MapPreview) {
    let mut images = Vec::new();
    let mut p = MapPreview {
        end_line: 12600.0,
        images: Vec::new(),
        draws: Vec::new(),
        shapes: Vec::new(),
        backdrop: None,
        night: None,
        counts: Vec::new(),
        warnings: Vec::new(),
        errors: Vec::new(),
        map_type: None,
    };
    let opt = |s: &str| (s != "-").then(|| s.to_string());
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "I" if f.len() == 4 => {
                if let Ok(id) = f[1].parse() {
                    images.push((id, opt(f[2]), opt(f[3])));
                }
            }
            "D" if f.len() >= 13 => {
                let v = nums(&f[2..12]);
                p.draws.push(MapDraw {
                    image: f[1].parse().unwrap_or(0),
                    m: six(&v[0..6]),
                    color: four(&v[6..10]),
                    add: f[12] == "1",
                    quad: (f.len() >= 17).then(|| four(&nums(&f[13..17]))),
                });
            }
            "S" if f.len() >= 13 => {
                let v = nums(&f[3..]);
                p.shapes.push(MapShape {
                    kind: f[1].to_string(),
                    fill: f[2] == "1",
                    m: six(&v[0..6]),
                    color: four(&v[6..10]),
                    nums: v[10..].to_vec(),
                });
            }
            "B" if f.len() == 2 => p.backdrop = f[1].parse().ok(),
            "O" if f.len() == 3 => {
                p.night = f[1].parse().ok().map(|image| MapOverlay {
                    image,
                    alpha: f[2].parse().unwrap_or(1.0),
                })
            }
            "L" if f.len() == 2 => p.end_line = f[1].parse().unwrap_or(12600.0),
            "T" if f.len() == 2 => p.map_type = Some(f[1].to_string()),
            "N" if f.len() == 3 => p.counts.push(MapCount {
                list: f[1].to_string(),
                count: f[2].parse().unwrap_or(0),
            }),
            "W" if f.len() >= 2 => {
                let w = f[1..].join(" ");
                if !p.warnings.contains(&w) && p.warnings.len() < 50 {
                    p.warnings.push(w);
                }
            }
            "E" if f.len() >= 2 => p.errors.push(f[1..].join(" ")),
            _ => {}
        }
    }
    (images, p)
}

impl Service {
    /// What the preview can build for workspace mod `folder`: the game's builders and the
    /// mod's map types.
    pub fn engine_map_generators(&self, folder: &str) -> QmResult<MapGenerators> {
        let dir = self.engine_project_dir(folder)?;
        let mut game: Vec<MapGeneratorChoice> = CAMPAIGN_SECTORS
            .iter()
            .map(|(key, name, first, last)| MapGeneratorChoice {
                generator: MapGenerator {
                    kind: "sector".into(),
                    name: key.to_string(),
                },
                label: if first == last {
                    format!("{name} (Campaign, step {first})")
                } else {
                    format!("{name} (Campaign, steps {first} to {last})")
                },
            })
            .collect();
        for (name, label) in [
            ("battle", "Classic battle"),
            ("trench", "Advanced trench mode (Classic)"),
        ] {
            game.push(MapGeneratorChoice {
                generator: MapGenerator {
                    kind: "classic".into(),
                    name: name.into(),
                },
                label: label.into(),
            });
        }
        for (name, label) in GAME_EVENTS {
            game.push(MapGeneratorChoice {
                generator: MapGenerator {
                    kind: "event".into(),
                    name: name.to_string(),
                },
                label: format!("{label} (event)"),
            });
        }
        let text = std::fs::read_to_string(dir.join("qm.toml")).unwrap_or_default();
        let mod_id = qm_schema::ModManifest::from_path(&dir.join("mod.json"))
            .map(|m| m.id)
            .unwrap_or_else(|_| folder.to_lowercase());
        let view = crate::ops::map_types::sketch_map_types(&text, 1, &|_| true);
        let types = view
            .types
            .into_iter()
            .map(|t| MapGeneratorChoice {
                generator: MapGenerator {
                    kind: "type".into(),
                    name: format!("{mod_id}:{}", t.key),
                },
                label: t.name,
            })
            .collect();
        let why_not = match (self.vanilla_files(), self.lua_compiler()) {
            (Some(v), Ok(_)) if v.info.is_some() => None,
            (_, Err(_)) => Some("The preview runs the game's own Lua (lua51.dll in the game folder). Set the game in Settings, Paths.".into()),
            _ => Some("The game's files are not read yet. Set the game in Settings, Paths.".into()),
        };
        Ok(MapGenerators {
            game,
            types,
            why_not,
        })
    }

    /// A whole battle map of workspace mod `folder`, built and drawn by the game's code.
    pub fn engine_map_preview(&self, folder: &str, req: MapPreviewRequest) -> QmResult<MapPreview> {
        let dir = self.engine_project_dir(folder)?;
        let kind = req.generator.kind.as_str();
        let name = req.generator.name.as_str();
        let sector = CAMPAIGN_SECTORS.iter().find(|(k, _, _, _)| *k == name);
        let known = match kind {
            "classic" => name == "battle" || name == "trench",
            "event" => GAME_EVENTS.iter().any(|(e, _)| *e == name),
            "sector" => sector.is_some(),
            "type" => !name.is_empty() && !name.contains(['\n', '\r']),
            _ => false,
        };
        if !known {
            return Err(invalid(format!(
                "'{name}' is not a map builder the preview knows."
            )));
        }
        let vanilla = self
            .vanilla_files()
            .and_then(|v| v.info.clone().map(|i| (v, i)))
            .ok_or_else(|| {
                not_found("The game's files are not read yet. Set the game in Settings, Paths.")
            })?;
        let (vanilla, info) = vanilla;
        let lua = self.lua_compiler().map_err(|_| {
            not_found("The preview runs the game's own Lua (lua51.dll in the game folder). Set the game in Settings, Paths.")
        })?;
        // What the loader says about the mod at large is the check's to say (Check mod).
        let (data, _) = qm_core::patch::loader::mod_data_lua(&dir)
            .map_err(|e| invalid(format!("The mod's files can't be read: {e:#}")))?;

        // The game's images: each global at the size the mod shows it at; each file by its path.
        let map = self.mod_image_map(folder)?;
        let mut images = Map::new();
        for global in self.game_image_globals() {
            let shown = if map.sets(&global) {
                self.shown_image(&map, &global)
                    .map(|s| (s.box_width, s.box_height, s.image.sprite.path.clone()))
            } else {
                self.game_image_of(&global)
                    .map(|i| (f64::from(i.width), f64::from(i.height), i.sprite.path))
            };
            if let Some((w, h, path)) = shown {
                images.insert(global, json!([w.max(1.0), h.max(1.0), path]));
            }
        }
        let mut paths = Map::new();
        if let Some(listing) = vanilla.listing.as_deref() {
            for a in listing.assets() {
                if let (Some(w), Some(h)) = (a.width, a.height) {
                    paths.insert(a.path.to_ascii_lowercase(), json!([w, h, a.path]));
                }
            }
        }
        let runtimes: Vec<Value> = qm_core::patch::loader::MAP_RUNTIMES
            .iter()
            .map(|(n, src)| json!([n, src]))
            .collect();
        let run = json!({
            "game": info.cache_dir.to_string_lossy().replace('\\', "/"),
            "images": images,
            "paths": paths,
            "gen": { "kind": kind, "name": name },
            "seed": req.seed,
            "gainz": sector.map_or(1, |(_, _, _, last)| *last),
            "reveal": req.reveal,
            "data": data,
            "runtimes": runtimes,
        });
        let mut chunk = String::from("RUN = ");
        lua_literal(&run, &mut chunk);
        chunk.push('\n');
        chunk.push_str(HARNESS);
        let text = lua
            .run_chunk("map_preview", &chunk)
            .map_err(|e| QmError::new(ErrorKind::Internal, format!("The map preview failed: {e}")))?
            .unwrap_or_default();
        let (used, mut preview) = read_lines(&text);

        // Each image as the game shows it with the mod on.
        let dir_text = dir
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        for (id, global, path) in used {
            let mut img = MapImage {
                id,
                global: global.clone(),
                picture: None,
                box_width: 0.0,
                box_height: 0.0,
                place: None,
                from: "game".into(),
            };
            let shown = global
                .as_deref()
                .and_then(|g| self.shown_image(&map, g))
                .or_else(|| {
                    let p = path.as_deref()?;
                    if p.contains(':') || p.starts_with('/') {
                        return None;
                    }
                    let g = self.game_globals_of(p).into_iter().next()?;
                    self.shown_image(&map, &g)
                });
            if let Some(s) = shown {
                img.box_width = s.box_width;
                img.box_height = s.box_height;
                img.place = Some(s.place);
                img.from = s.from;
                img.picture = Some(s.image);
            } else if let Some(p) = path.as_deref() {
                let full = p.replace('\\', "/");
                if let Some(rel) = full
                    .to_ascii_lowercase()
                    .strip_prefix(&format!("{dir_text}/"))
                    .map(|_| full[dir_text.len() + 1..].to_string())
                {
                    if let Some(item) = self.workspace_item(folder, &rel) {
                        img.box_width = f64::from(item.width);
                        img.box_height = f64::from(item.height);
                        img.from = "map".into();
                        img.picture = Some(item);
                    }
                } else if !full.contains(':') {
                    let item = self.game_item(&full);
                    img.box_width = f64::from(item.width);
                    img.box_height = f64::from(item.height);
                    img.picture = Some(item);
                }
            }
            preview.images.push(img);
        }
        Ok(preview)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// The sectors are the game's: its names and where each starts, in sectorTell.
    #[test]
    fn the_sectors_are_the_games() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        let Ok(urb) = std::fs::read_to_string(dir.join("includes/mnb2.lua")) else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        let s = urb.find("\nfunction sectorTell()").expect("sectorTell");
        let e = urb[s + 1..].find("\nend").expect("its end") + s + 1;
        let body: Vec<&str> = urb[s..e]
            .lines()
            .filter(|l| !l.trim_start().starts_with("--"))
            .collect();
        let bound = regex::Regex::new(r"player\.gainz\s*(==|<)\s*(\d+)").unwrap();
        let name = regex::Regex::new(r#"return "([^"]+)""#).unwrap();
        // (name, first map) as the game writes them.
        let mut game: Vec<(String, u32)> = Vec::new();
        let mut first = 1;
        let mut pending: Option<u32> = None;
        for l in body {
            if let Some(c) = bound.captures(l) {
                let n: u32 = c[2].parse().unwrap();
                pending = Some(first);
                first = if &c[1] == "==" { n + 1 } else { n };
            } else if let (Some(c), Some(f)) = (name.captures(l), pending.take()) {
                game.push((c[1].to_string(), f));
            }
        }
        let ours: Vec<(String, u32)> = CAMPAIGN_SECTORS
            .iter()
            .map(|(_, n, f, _)| (n.to_string(), *f))
            .collect();
        assert_eq!(ours, game);
        for w in CAMPAIGN_SECTORS.windows(2) {
            assert_eq!(
                w[0].3 + 1,
                w[1].2,
                "{} ends where {} starts",
                w[0].1,
                w[1].1
            );
        }
        assert_eq!(CAMPAIGN_SECTORS.last().map(|s| s.3), Some(332));
    }

    /// The events are the ones mapReset builds (all but chaos, a random Classic map), each with
    /// the game's own description.
    #[test]
    fn the_events_are_the_games() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../decompile");
        let read = |f: &str| std::fs::read_to_string(dir.join(f)).ok();
        let (Some(urb), Some(loc)) = (
            read("includes/urb_engine.lua"),
            read("includes/localisation.lua"),
        ) else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        let s = urb.find("\nfunction mapReset()").expect("mapReset");
        let e = urb[s + 1..].find("\nend").expect("its end") + s + 1;
        let re = regex::Regex::new(r#"specialEvent == "([A-Za-z]+)""#).unwrap();
        let mut built: Vec<String> = re
            .captures_iter(&urb[s..e])
            .map(|c| c[1].to_string())
            .filter(|e| e != "chaos" && e != "rush")
            .collect();
        built.sort();
        built.dedup();
        let mut ours: Vec<String> = GAME_EVENTS.iter().map(|(e, _)| e.to_string()).collect();
        ours.sort();
        assert_eq!(ours, built);
        for (e, _) in GAME_EVENTS {
            assert!(
                loc.contains(&format!("specialEventTxt_{e}")),
                "{e} is described"
            );
        }
    }

    /// The keys and maps are QM.Where's, the ones [campaign] names sectors by.
    #[test]
    fn the_sector_keys_are_qm_wheres() {
        let src = qm_core::patch::loader::MAP_RUNTIMES
            .iter()
            .find(|(n, _)| *n == "where")
            .map(|(_, s)| *s)
            .unwrap();
        let re = regex::Regex::new(r#"\{ "([a-z_]+)", (\d+), (\d+|nil) \}"#).unwrap();
        let theirs: Vec<(String, u32, Option<u32>)> = re
            .captures_iter(src)
            .map(|c| (c[1].to_string(), c[2].parse().unwrap(), c[3].parse().ok()))
            .collect();
        let ours: Vec<(String, u32, Option<u32>)> = CAMPAIGN_SECTORS
            .iter()
            .map(|(k, _, f, l)| (k.to_string(), *f, Some(*l)))
            .chain([("berlin".to_string(), 333, None)])
            .collect();
        assert_eq!(ours, theirs);
    }

    #[test]
    fn the_lines_are_read() {
        let (imgs, p) = read_lines(
            "I\t1\tbg\tsprites/bg.png\nI\t2\t-\tC:/m/a.png\nB\t1\nD\t2\t1\t0\t0\t1\t10\t20\t1\t1\t1\t0.5\t0\nD\t2\t1\t0\t0\t1\t0\t0\t1\t1\t1\t1\t1\t0\t0\t8\t8\nS\trectangle\t1\t1\t0\t0\t1\t0\t0\t0\t0\t0\t1\t5\t6\t7\t8\nL\t9000\nN\tbuildings\t4\nW\tx\nE\ty",
        );
        assert_eq!(imgs[1], (2, None, Some("C:/m/a.png".into())));
        assert_eq!(p.backdrop, Some(1));
        assert_eq!(p.draws[0].m, [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]);
        assert_eq!(p.draws[0].color[3], 0.5);
        assert!(p.draws[1].add && p.draws[1].quad == Some([0.0, 0.0, 8.0, 8.0]));
        assert_eq!(p.shapes[0].nums, vec![5.0, 6.0, 7.0, 8.0]);
        assert_eq!((p.end_line, p.counts[0].count), (9000.0, 4));
        assert_eq!((p.warnings.len(), p.errors.len()), (1, 1));
    }
}
