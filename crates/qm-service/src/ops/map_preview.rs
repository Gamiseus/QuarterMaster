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
/// `where = { sectors = [...] }` takes), the game's name, and the first and last
/// step of the Campaign it is built for (`generateBiome`, by `player.gainz`). A sector is
/// built as its last step, with all its progress switched on. Its map type is the same at every
/// step, but some things go by the step: the anti-tank guns `mapReset` adds from step 6, the
/// ground of Vire from 50, and the mud and snow of the Hurtgen Forest and the Ardenne from the
/// sector's third step (`bcChecks.lua`).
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
    ("heart_of_germany", "Heart of Germany", 268, 299),
    ("magdeburg_corridor", "Magdeburg Corridor", 300, 319),
    ("elbe_river", "Elbe River", 320, 332),
];

/// The game's special events, by their `specialEvent` (the battles `mapReset` builds for each
/// when Classic's special event is played, `mnb2SubGame` 99), with a name from the game's own
/// description of each (`specialEventTxt_<event>`).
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
/// `CAMPAIGN_SECTORS`), `classic` (a Classic battle: `battle`, or `trench` for Trench mode),
/// `event` (one of the game's special events, `name` its `specialEvent`, as in `GAME_EVENTS`)
/// or `type` (a map type of the mod, `name` its full id `mod:key`).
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
    /// A map type as the editor holds it, built in place of the file's (not saved yet).
    #[serde(default)]
    pub edit: Option<crate::ops::map_edit::MapTypeEdit>,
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

/// One group of a map type: what it wanted, put down, left out for want of room, and its time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapGroupReport {
    pub group: String,
    pub wanted: u32,
    pub placed: u32,
    pub short: u32,
    pub ms: u32,
    /// Why the rest found no room: edge, rules, spacing, room or time.
    pub why: Option<String>,
}

/// A piece a map type's group put down: its group, member and box (`x0, y0, x1, y1`); a fixed
/// placement's index in `fixed`; or one the type's own `roads`, `buildings` or `objects` put
/// down, by its entry (no group then).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapPieceMark {
    pub group: String,
    pub member: String,
    pub bx: [f64; 4],
    pub fixed: Option<u32>,
    pub entry: Option<MapEntryRef>,
}

/// An entry of a map type's own list: `roads`, `buildings` or `objects`, and its index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapEntryRef {
    pub list: String,
    pub index: u32,
}

/// A piece with something that starts with the battle: `zone`, `spawns`, `garrison` or
/// `objective`, and where it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapCarried {
    pub key: String,
    pub x: f64,
    pub y: f64,
}

/// Where roads meet: x, y and the shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapCrossing {
    pub x: f64,
    pub y: f64,
    pub shape: String,
}

/// An area a group marked, or one drawn on the map type (`index` in its `areas`): a circle
/// (`x, y, r`) or a box (`x0, y0, x1, y1`) in `nums`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapAreaMark {
    pub kind: String,
    pub circle: bool,
    pub nums: Vec<f64>,
    /// Soldiers are taken round it, `margin` pixels clear.
    pub obstacle: bool,
    pub margin: f64,
    pub index: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct MapPreview {
    /// Where the battle ends (`player.endLine`); the map is drawn to past it.
    pub end_line: f64,
    /// The map's height (`QM.Maps.size()`): 720, or a map type's own.
    pub height: f64,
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
    /// The map type's groups, in the order they were put down.
    pub groups: Vec<MapGroupReport>,
    /// The areas its groups marked.
    pub areas: Vec<MapAreaMark>,
    /// Where each of a map type's groups put its pieces.
    #[serde(default)]
    pub pieces: Vec<MapPieceMark>,
    /// Where roads meet, and rivers are crossed: x, y and the shape (cross, T, L, bridge, ford).
    #[serde(default)]
    pub crossings: Vec<MapCrossing>,
    /// Pieces that start something with the battle.
    #[serde(default)]
    pub carried: Vec<MapCarried>,
    /// The fires and lamps that light the night: x, y and the game's fire size.
    #[serde(default)]
    pub lights: Vec<[f64; 3]>,
    /// How far each aura held by an object reaches: x, y and its radius.
    #[serde(default)]
    pub auras: Vec<[f64; 3]>,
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
/// An image the drawing used: its id, global, path and the size it is shown at.
type UsedImage = (u32, Option<String>, Option<String>, Option<(f64, f64)>);

fn read_lines(text: &str) -> (Vec<UsedImage>, MapPreview) {
    let mut images = Vec::new();
    let mut p = MapPreview {
        end_line: 12600.0,
        height: 720.0,
        images: Vec::new(),
        draws: Vec::new(),
        shapes: Vec::new(),
        backdrop: None,
        night: None,
        counts: Vec::new(),
        warnings: Vec::new(),
        errors: Vec::new(),
        map_type: None,
        groups: Vec::new(),
        areas: Vec::new(),
        pieces: Vec::new(),
        crossings: Vec::new(),
        carried: Vec::new(),
        lights: Vec::new(),
        auras: Vec::new(),
    };
    let opt = |s: &str| (s != "-").then(|| s.to_string());
    for line in text.lines() {
        let f: Vec<&str> = line.split('\t').collect();
        match f[0] {
            "I" if f.len() == 4 || f.len() == 6 => {
                if let Ok(id) = f[1].parse() {
                    let shown = (f.len() == 6)
                        .then(|| (f[4].parse::<f64>().ok(), f[5].parse::<f64>().ok()))
                        .and_then(|(w, h)| Some((w?, h?)))
                        .filter(|(w, h)| *w > 0.0 && *h > 0.0);
                    images.push((id, opt(f[2]), opt(f[3]), shown));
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
            "H" if f.len() == 2 => p.height = f[1].parse().unwrap_or(720.0),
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
            "G" if f.len() == 6 || f.len() == 7 => {
                let n = |s: &str| s.parse::<f64>().map_or(0, |v| v.max(0.0) as u32);
                p.groups.push(MapGroupReport {
                    group: f[1].to_string(),
                    wanted: n(f[2]),
                    placed: n(f[3]),
                    short: n(f[4]),
                    ms: n(f[5]),
                    why: f.get(6).filter(|w| **w != "-").map(|w| w.to_string()),
                });
            }
            "C" if f.len() == 4 && p.crossings.len() < 500 => {
                if let (Ok(x), Ok(y)) = (f[1].parse(), f[2].parse()) {
                    p.crossings.push(MapCrossing {
                        x,
                        y,
                        shape: f[3].to_string(),
                    });
                }
            }
            "L" | "R" if f.len() == 4 => {
                let n: Vec<f64> = f[1..4].iter().filter_map(|v| v.parse().ok()).collect();
                if n.len() == 3 {
                    let list = if f[0] == "L" {
                        &mut p.lights
                    } else {
                        &mut p.auras
                    };
                    if list.len() < 1500 {
                        list.push([n[0], n[1], n[2]]);
                    }
                }
            }
            "P" if f.len() == 8 && p.pieces.len() < 6000 => {
                let n: Vec<f64> = f[3..7].iter().filter_map(|v| v.parse().ok()).collect();
                if n.len() == 4 {
                    p.pieces.push(MapPieceMark {
                        group: f[1].to_string(),
                        member: f[2].to_string(),
                        bx: [n[0], n[1], n[2], n[3]],
                        fixed: f[7].parse::<u32>().ok().and_then(|i| i.checked_sub(1)),
                        entry: None,
                    });
                }
            }
            "Y" if f.len() == 7 && p.pieces.len() < 9000 => {
                p.pieces.push(MapPieceMark {
                    group: String::new(),
                    member: String::new(),
                    bx: four(&nums(&f[3..7])),
                    fixed: None,
                    entry: f[2].parse().ok().map(|index| MapEntryRef {
                        list: f[1].to_string(),
                        index,
                    }),
                });
            }
            "K" if f.len() == 4 && p.carried.len() < 2000 => p.carried.push(MapCarried {
                key: f[1].to_string(),
                x: f[2].parse().unwrap_or(0.0),
                y: f[3].parse().unwrap_or(0.0),
            }),
            "A" if f.len() >= 9 && p.areas.len() < 2000 => p.areas.push(MapAreaMark {
                kind: f[1].to_string(),
                circle: f[2] == "c",
                obstacle: f[3] == "1",
                margin: f[4].parse().unwrap_or(0.0),
                index: f[5].parse().ok(),
                nums: nums(&f[6..]),
            }),
            _ => {}
        }
    }
    (images, p)
}

/// A PNG's brightness (0 to 255 a pixel, its alpha taken in), 256 across at most: 8-bit grey,
/// grey and alpha, RGB, RGBA or palette, not interlaced; None for any other.
pub(crate) fn png_brightness(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    use std::io::Read;
    if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let (mut w, mut h, mut depth, mut kind, mut laced) = (0usize, 0usize, 0u8, 0u8, 0u8);
    let (mut idat, mut palette, mut trns) = (Vec::new(), Vec::new(), Vec::new());
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().ok()?) as usize;
        let name = &bytes[pos + 4..pos + 8];
        let data = bytes.get(pos + 8..pos + 8 + len)?;
        match name {
            b"IHDR" if len >= 13 => {
                w = u32::from_be_bytes(data[0..4].try_into().ok()?) as usize;
                h = u32::from_be_bytes(data[4..8].try_into().ok()?) as usize;
                depth = data[8];
                kind = data[9];
                laced = data[12];
            }
            b"PLTE" => palette = data.chunks(3).map(|c| c.to_vec()).collect::<Vec<_>>(),
            b"tRNS" => trns = data.to_vec(),
            b"IDAT" => idat.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        pos += 12 + len;
    }
    let ch = match kind {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        6 => 4,
        _ => return None,
    };
    if depth != 8 || laced != 0 || w == 0 || h == 0 || w > 16384 || h > 16384 {
        return None;
    }
    let mut raw = Vec::new();
    flate2::read::ZlibDecoder::new(&idat[..])
        .read_to_end(&mut raw)
        .ok()?;
    let stride = w * ch;
    if raw.len() < (stride + 1) * h {
        return None;
    }
    let mut prev = vec![0u8; stride];
    let mut cur = vec![0u8; stride];
    let mut lum = vec![0u8; w * h];
    for row in 0..h {
        let line = &raw[row * (stride + 1)..(row + 1) * (stride + 1)];
        let filter = line[0];
        for i in 0..stride {
            let a = if i >= ch { cur[i - ch] } else { 0 };
            let b = prev[i];
            let c = if i >= ch { prev[i - ch] } else { 0 };
            let x = line[i + 1];
            cur[i] = match filter {
                0 => x,
                1 => x.wrapping_add(a),
                2 => x.wrapping_add(b),
                3 => x.wrapping_add(((u16::from(a) + u16::from(b)) / 2) as u8),
                4 => {
                    let p = i16::from(a) + i16::from(b) - i16::from(c);
                    let (pa, pb, pc) = (
                        (p - i16::from(a)).abs(),
                        (p - i16::from(b)).abs(),
                        (p - i16::from(c)).abs(),
                    );
                    x.wrapping_add(if pa <= pb && pa <= pc {
                        a
                    } else if pb <= pc {
                        b
                    } else {
                        c
                    })
                }
                _ => return None,
            };
        }
        for col in 0..w {
            let px = &cur[col * ch..col * ch + ch];
            let (v, alpha) = match kind {
                0 => (u32::from(px[0]), 255),
                4 => (u32::from(px[0]), u32::from(px[1])),
                2 => (
                    (u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2])) / 3,
                    255,
                ),
                6 => (
                    (u32::from(px[0]) + u32::from(px[1]) + u32::from(px[2])) / 3,
                    u32::from(px[3]),
                ),
                _ => {
                    let i = usize::from(px[0]);
                    let rgb = palette.get(i)?;
                    let v = rgb.iter().map(|x| u32::from(*x)).sum::<u32>() / 3;
                    (v, trns.get(i).map_or(255, |t| u32::from(*t)))
                }
            };
            lum[row * w + col] = (v * alpha / 255) as u8;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let k = w.div_ceil(256).max(1);
    let (w2, h2) = ((w / k).max(1), (h / k).max(1));
    let mut out = Vec::with_capacity(w2 * h2);
    for j in 0..h2 {
        for i in 0..w2 {
            out.push(lum[(j * k).min(h - 1) * w + (i * k).min(w - 1)]);
        }
    }
    Some((w2 as u32, h2 as u32, out))
}

/// The masks a mod's map types name (`mask` on any group or child), by their path in the mod,
/// with their brightness as hex, for the harness (`QM_MASKS`).
fn mask_table(dir: &std::path::Path, text: &str, edit: Option<&toml::Value>) -> Map<String, Value> {
    fn walk(groups: &toml::Table, out: &mut Vec<String>) {
        for g in groups.values() {
            if let Some(m) = g.get("mask").and_then(|v| v.as_str()) {
                out.push(m.replace('\\', "/"));
            }
            if let Some(k) = g.get("children").and_then(|c| c.as_table()) {
                walk(k, out);
            }
        }
    }
    let mut rels = Vec::new();
    if let Ok(t) = toml::from_str::<toml::Table>(text) {
        for mt in t
            .get("map_types")
            .and_then(|m| m.as_table())
            .into_iter()
            .flat_map(|m| m.values())
        {
            if let Some(g) = mt.get("groups").and_then(|g| g.as_table()) {
                walk(g, &mut rels);
            }
        }
    }
    if let Some(g) = edit
        .and_then(|e| e.get("groups"))
        .and_then(|g| g.as_table())
    {
        walk(g, &mut rels);
    }
    let mut out = Map::new();
    for rel in rels {
        if rel.split('/').any(|c| c == "..") {
            continue;
        }
        let file = dir.join(&rel);
        let Some((w, h, data)) = std::fs::read(&file).ok().and_then(|b| png_brightness(&b)) else {
            continue;
        };
        let hex: String = data.iter().map(|b| format!("{b:02x}")).collect();
        out.insert(rel, json!({ "w": w, "h": h, "hex": hex }));
    }
    out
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
            ("trench", "Trench mode (Classic)"),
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
                label: format!("{label} (special event)"),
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
        let (mut data, _) = qm_core::patch::loader::mod_data_lua(&dir)
            .map_err(|e| invalid(format!("The mod's files can't be read: {e:#}")))?;
        // The editor's map type, after the file's: the same checks and image paths, in its place.
        let mut edit_notes = Vec::new();
        let edited = match &req.edit {
            Some(e) => Some(crate::ops::map_edit::json_to_toml(&e.json)?),
            None => None,
        };
        let masks = mask_table(
            &dir,
            &std::fs::read_to_string(dir.join("qm.toml")).unwrap_or_default(),
            edited.as_ref(),
        );
        if let Some(edit) = &req.edit {
            let value = crate::ops::map_edit::json_to_toml(&edit.json)?;
            let mut types = toml::Table::new();
            types.insert(edit.key.clone(), value);
            let tables: std::collections::BTreeMap<String, toml::Value> =
                [("map_types".to_string(), toml::Value::Table(types))]
                    .into_iter()
                    .collect();
            let (payload, notes) = qm_core::patch::loader::edited_data_lua(&dir, tables);
            if let Some(pl) = payload {
                data = Some(match data {
                    Some(d) => format!("{d}\n{pl}"),
                    None => pl,
                });
            }
            edit_notes = notes;
        }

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
        // The game's drawing with QuarterMaster's map hooks, as a mod with placed objects or map
        // types gets it: a placed object, decal or tree of a mod's own image drawn as that image.
        let draw_files = std::fs::read_to_string(info.cache_dir.join("includes/drawFiles.lua"))
            .ok()
            .map(|mut text| {
                for (_, _, pattern, payload, _) in qm_core::patch::map::SITES {
                    if let Ok(re) = regex::Regex::new(pattern) {
                        text = re.replace_all(&text, payload).into_owned();
                    }
                }
                text
            });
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
            "draw_files": draw_files,
            "masks": masks,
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
        preview.warnings.extend(edit_notes);

        // Each image as the game shows it with the mod on.
        let dir_text = dir
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        for (id, global, path, shown_size) in used {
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
                        // As shown: a mod's image matched to a game image's size keeps it.
                        let (w, h) =
                            shown_size.unwrap_or((f64::from(item.width), f64::from(item.height)));
                        img.box_width = w;
                        img.box_height = h;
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

    /// The sectors are the game's: where each starts, as `sectorTell2` and `zoneNbrTell` split
    /// the steps, each built by one builder (`generateBiome`), the one `MAP_BUILDERS` names from
    /// its first step. (`sectorTell`, the mixed-case names, has no Magdeburg corridor.)
    #[test]
    fn the_sectors_are_the_games() {
        let dir = qm_schema::dev_decompile!();
        let read = |f: &str| {
            std::fs::read(dir.join("includes").join(f))
                .map(|b| String::from_utf8_lossy(&b).replace("\r\n", "\n"))
        };
        let (Ok(urb), Ok(build)) = (read("urb_engine.lua"), read("mapBuild.lua")) else {
            eprintln!("decompile/ not found; skipped");
            return;
        };
        let bound = regex::Regex::new(r"(?:player\.gainz|foo)\s*(==|<)\s*(\d+)").unwrap();
        // (what the branch gives, its first step), by the first line `value` matches after it.
        let split = |src: &str, name: &str, value: &str| -> Vec<(String, u32)> {
            let s = src.find(&format!("\nfunction {name}()")).expect(name) + 1;
            let e = src[s..].find("\nend").expect("its end") + s;
            // generateBiome first picks its step (foo), which the bounds would read too.
            let s = src[s..e].find("shuffledMap = foo").map_or(s, |p| s + p);
            let value = regex::Regex::new(value).unwrap();
            let (mut out, mut first, mut pending) = (Vec::new(), 1, None);
            for l in src[s..e].lines() {
                if l.trim_start().starts_with("--") {
                    continue;
                }
                if let Some(c) = bound.captures(l) {
                    let n: u32 = c[2].parse().unwrap();
                    pending = Some(first);
                    first = if &c[1] == "==" { n + 1 } else { n };
                } else if let (Some(c), Some(f)) = (value.captures(l), pending) {
                    out.push((c[1].to_string(), f));
                    pending = None;
                }
            }
            out
        };
        let ours: Vec<u32> = CAMPAIGN_SECTORS.iter().map(|s| s.2).collect();
        for (name, value) in [
            ("sectorTell2", r#"return "([^"]+)""#),
            ("zoneNbrTell", r"return (\d+)"),
        ] {
            let game: Vec<u32> = split(&urb, name, value).iter().map(|g| g.1).collect();
            assert_eq!(ours, game, "{name}");
        }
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

        let builds = split(&build, "generateBiome", r"\b(create\w+)\(\)");
        let builder = |step: u32| {
            let at = builds.iter().rposition(|b| b.1 <= step).unwrap();
            builds[at].0.as_str()
        };
        for (key, _, first, last) in CAMPAIGN_SECTORS {
            for step in [*first, *last] {
                assert!(
                    qm_schema::faction::vanilla::MAP_BUILDERS
                        .iter()
                        .any(|b| b.1 == builder(step)),
                    "{key}: {} at step {step}",
                    builder(step)
                );
            }
        }
        for (name, f, first) in qm_schema::faction::vanilla::MAP_BUILDERS {
            assert_eq!(&builder(*first), f, "{name}");
            assert!(
                *first == 1 || builder(first - 1) != *f,
                "{name} starts at {first}"
            );
        }
    }

    /// The events are the ones mapReset builds (all but chaos, a random Classic map), each with
    /// the game's own description.
    #[test]
    fn the_events_are_the_games() {
        let dir = qm_schema::dev_decompile!();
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

    /// A PNG of `kind` (0 grey, 2 RGB, 3 palette) from rows of (filter, bytes).
    fn png(
        w: u32,
        h: u32,
        kind: u8,
        rows: &[(u8, Vec<u8>)],
        extra: &[(&[u8; 4], Vec<u8>)],
    ) -> Vec<u8> {
        use std::io::Write;
        let chunk = |out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]| {
            out.extend_from_slice(&(data.len() as u32).to_be_bytes());
            out.extend_from_slice(name);
            out.extend_from_slice(data);
            out.extend_from_slice(&[0, 0, 0, 0]);
        };
        let mut raw = Vec::new();
        for (f, r) in rows {
            raw.push(*f);
            raw.extend_from_slice(r);
        }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        z.write_all(&raw).unwrap();
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&w.to_be_bytes());
        ihdr.extend_from_slice(&h.to_be_bytes());
        ihdr.extend_from_slice(&[8, kind, 0, 0, 0]);
        chunk(&mut out, b"IHDR", &ihdr);
        for (n, d) in extra {
            chunk(&mut out, n, d);
        }
        chunk(&mut out, b"IDAT", &z.finish().unwrap());
        chunk(&mut out, b"IEND", &[]);
        out
    }

    /// A mask's brightness: grey with the Sub and Up filters, RGB averaged, a palette's colours
    /// and its see-through entry.
    #[test]
    fn masks_are_read() {
        let g = png(3, 2, 0, &[(1, vec![10, 5, 5]), (2, vec![1, 1, 1])], &[]);
        assert_eq!(
            png_brightness(&g),
            Some((3, 2, vec![10, 15, 20, 11, 16, 21]))
        );
        let rgb = png(1, 1, 2, &[(0, vec![30, 60, 90])], &[]);
        assert_eq!(png_brightness(&rgb), Some((1, 1, vec![60])));
        let pal = png(
            2,
            1,
            3,
            &[(0, vec![0, 1])],
            &[(b"PLTE", vec![255, 255, 255, 0, 0, 0]), (b"tRNS", vec![0])],
        );
        assert_eq!(png_brightness(&pal), Some((2, 1, vec![0, 0])));
        assert_eq!(png_brightness(b"not a png"), None);
    }

    #[test]
    fn the_lines_are_read() {
        let (imgs, p) = read_lines(
            "I\t1\tbg\tsprites/bg.png\nI\t2\t-\tC:/m/a.png\nI\t3\t-\tC:/m/b.png\t40\t30\nG\tm:t:trees\t60\t58\t2\t12\tspacing\nP\tm:t:fixed\tgate\t10\t20\t30\t40\t2\nC\t100\t360\tT\nL\t500\t300\t0.6\nR\t700\t200\t120\nP\tm:t:trees\toak\t1\t2\t3\t4\t-\nA\twater\tc\t1\t10\t4\t100\t200\t50\nY\troads\t2\t1\t2\t3\t4\nK\tzone\t5\t6\nB\t1\nD\t2\t1\t0\t0\t1\t10\t20\t1\t1\t1\t0.5\t0\nD\t2\t1\t0\t0\t1\t0\t0\t1\t1\t1\t1\t1\t0\t0\t8\t8\nS\trectangle\t1\t1\t0\t0\t1\t0\t0\t0\t0\t0\t1\t5\t6\t7\t8\nL\t9000\nN\tbuildings\t4\nW\tx\nE\ty",
        );
        assert_eq!(imgs[1], (2, None, Some("C:/m/a.png".into()), None));
        assert_eq!(
            imgs[2],
            (3, None, Some("C:/m/b.png".into()), Some((40.0, 30.0)))
        );
        assert_eq!((p.groups[0].placed, p.groups[0].short), (58, 2));
        assert_eq!(p.groups[0].why.as_deref(), Some("spacing"));
        assert_eq!(p.pieces[0].fixed, Some(1));
        assert_eq!(
            (p.crossings[0].shape.as_str(), p.lights[0], p.auras[0]),
            ("T", [500.0, 300.0, 0.6], [700.0, 200.0, 120.0])
        );
        assert_eq!(
            (
                p.pieces[1].member.as_str(),
                p.pieces[1].bx,
                p.pieces[1].fixed
            ),
            ("oak", [1.0, 2.0, 3.0, 4.0], None)
        );
        let a = &p.areas[0];
        assert!(a.circle && a.nums == [100.0, 200.0, 50.0]);
        assert_eq!((a.obstacle, a.margin, a.index), (true, 10.0, Some(4)));
        let e = p.pieces[2].entry.as_ref().unwrap();
        assert_eq!((e.list.as_str(), e.index), ("roads", 2));
        assert_eq!((p.carried[0].key.as_str(), p.carried[0].x), ("zone", 5.0));
        assert_eq!(p.backdrop, Some(1));
        assert_eq!(p.draws[0].m, [1.0, 0.0, 0.0, 1.0, 10.0, 20.0]);
        assert_eq!(p.draws[0].color[3], 0.5);
        assert!(p.draws[1].add && p.draws[1].quad == Some([0.0, 0.0, 8.0, 8.0]));
        assert_eq!(p.shapes[0].nums, vec![5.0, 6.0, 7.0, 8.0]);
        assert_eq!((p.end_line, p.counts[0].count), (9000.0, 4));
        assert_eq!((p.warnings.len(), p.errors.len()), (1, 1));
    }
}
