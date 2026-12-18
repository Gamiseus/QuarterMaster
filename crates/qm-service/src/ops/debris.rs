//! The Mod Engine's debris maker: the sizes of the game's debris pieces for a vehicle (so the
//! pieces cut from a new body or wreck come out like the game's), and saving the pieces the
//! launcher cut into the mod as `<prefix>1.png`, `<prefix>2.png` ...

use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::ops::engine::write_atomic;
use crate::service::Service;
use qm_schema::faction::vanilla;
use serde::{Deserialize, Serialize};

/// Most pieces one save writes.
const MAX_PIECES: usize = 40;
/// Largest piece, in bytes.
const MAX_PIECE_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DebrisSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DebrisInfo {
    /// The vehicle's tag.
    pub tag: String,
    /// The game's debris pieces for it, in order.
    pub pieces: Vec<DebrisSize>,
    /// The vehicle's body image, the size its pieces were cut to fit.
    pub body: Option<DebrisSize>,
    /// Every vehicle with debris pieces of its own.
    pub vehicles: Vec<String>,
    /// The game's file name for its pieces before the number (`sprites/m5_debris_`): under
    /// `assets/`, files of that name replace them.
    pub files: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DebrisSaveRequest {
    /// The file name before the number, inside the mod: `vehicles/t34/debris`.
    pub prefix: String,
    /// Each piece, a PNG as base64 (a `data:image/png;base64,` URL is fine too).
    pub pieces: Vec<String>,
    /// The vehicle they are the pieces of, for the message.
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct DebrisSaved {
    /// The files written, inside the mod.
    pub files: Vec<String>,
    /// What to write in faction.toml to use them, in plain words.
    pub message: String,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

/// Standard base64, with or without padding; a data URL's header is skipped.
pub(crate) fn unbase64(text: &str) -> Option<Vec<u8>> {
    let body = match text.find(";base64,") {
        Some(i) => &text[i + 8..],
        None => text,
    };
    let mut out = Vec::with_capacity(body.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in body.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

impl Service {
    /// The game's debris pieces for a vehicle, and which vehicles have any.
    pub fn engine_debris_info(&self, tag: &str) -> QmResult<DebrisInfo> {
        self.game_listing()?;
        // By the game's image names: some pieces' files are named otherwise (m5_debris1 is
        // sprites/m5_debris_1.png).
        let size_of = |global: &str| {
            self.game_image_of(global)
                .filter(|i| i.width > 0 && i.height > 0)
                .map(|i| DebrisSize {
                    width: i.width,
                    height: i.height,
                })
        };
        let pieces_of = |t: &str| {
            (1..)
                .map_while(|i| size_of(&format!("{t}_debris{i}")))
                .collect::<Vec<_>>()
        };
        let vehicles: Vec<String> = [
            qm_schema::faction::Side::Allied,
            qm_schema::faction::Side::Axis,
        ]
        .into_iter()
        .flat_map(|s| vanilla::vehicles(s).iter())
        .filter(|t| size_of(&format!("{t}_debris1")).is_some())
        .map(|t| t.to_string())
        .collect();
        let pieces = pieces_of(tag);
        if pieces.is_empty() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!(
                    "The game has no debris for '{tag}'. Vehicles with debris: {}.",
                    vehicles.join(", ")
                ),
            ));
        }
        let body = size_of(&format!("{tag}Body")).or_else(|| size_of(tag));
        Ok(DebrisInfo {
            tag: tag.to_string(),
            pieces,
            body,
            vehicles,
            files: self.game_debris_files(tag),
        })
    }

    /// The game's file name for a vehicle's pieces before the number: `sprites/m5_debris_`.
    fn game_debris_files(&self, tag: &str) -> String {
        self.game_image_of(&format!("{tag}_debris1"))
            .and_then(|i| {
                let path = i.sprite.path;
                let stem = path.rsplit_once('.').map_or(path.as_str(), |(s, _)| s);
                stem.strip_suffix('1').map(str::to_string)
            })
            .unwrap_or_else(|| format!("sprites/{tag}_debris"))
    }

    /// Writes the pieces into the mod as `<prefix>1.png` ... (replacing files of those names).
    pub fn engine_debris_save(
        &self,
        folder: &str,
        req: DebrisSaveRequest,
    ) -> QmResult<DebrisSaved> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let prefix = req.prefix.trim().trim_end_matches(".png");
        if prefix.is_empty() || prefix.ends_with('/') {
            return Err(invalid(
                "Give the pieces a name: a folder and a file name, such as vehicles/t34/debris.",
            ));
        }
        if req.pieces.is_empty() || req.pieces.len() > MAX_PIECES {
            return Err(invalid(format!("Between 1 and {MAX_PIECES} pieces.")));
        }
        let mut decoded = Vec::with_capacity(req.pieces.len());
        for (i, p) in req.pieces.iter().enumerate() {
            let bytes =
                unbase64(p).ok_or_else(|| invalid(format!("Piece {} is not base64.", i + 1)))?;
            if bytes.len() > MAX_PIECE_BYTES || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Err(invalid(format!("Piece {} is not a PNG image.", i + 1)));
            }
            decoded.push(bytes);
        }
        let mut files = Vec::with_capacity(decoded.len());
        for (i, bytes) in decoded.iter().enumerate() {
            let (file, shown) = Self::engine_file_path(&dir, &format!("{prefix}{}.png", i + 1))?;
            if file.is_dir() {
                return Err(invalid(format!("'{shown}' is a folder.")));
            }
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent).or_kind(ErrorKind::Io)?;
            }
            write_atomic(&file, bytes)?;
            files.push(shown);
        }
        let shown_prefix = prefix.replace('\\', "/");
        let tag = req.tag.trim();
        let game_files = (!tag.is_empty()).then(|| self.game_debris_files(tag));
        let mut message = debris_message(&shown_prefix, files.len(), tag, game_files.as_deref());
        let older = older_pieces(&dir, &shown_prefix, &files);
        if !older.is_empty() {
            // A line of its own: a message of its own to translate.
            message.push_str(&format!(
                "\n{} older files of this name stay ({}) and are used with these: delete them for these pieces alone.",
                older.len(),
                older.join(", ")
            ));
        }
        Ok(DebrisSaved { files, message })
    }
}

/// How the pieces just written are used in the game: under `assets/`, by their names.
fn debris_message(prefix: &str, n: usize, tag: &str, game_files: Option<&str>) -> String {
    let wrote = format!("Wrote {n} pieces ({prefix}1.png to {prefix}{n}.png).");
    let in_assets = prefix.to_ascii_lowercase().starts_with("assets/");
    match game_files.map(|g| format!("assets/{g}")) {
        Some(r) if r.eq_ignore_ascii_case(prefix) => format!(
            "{wrote} They replace the game's {tag} pieces while the mod is on, each shown at the size of the piece it replaces."
        ),
        Some(r) if in_assets => format!(
            "{wrote} Every image under assets/ is also loaded as a new image of its own name: keep a faction's pieces outside assets/. To replace the game's {tag} pieces, name them {r}1.png ..."
        ),
        Some(r) => format!(
            "{wrote} A vehicle reskin or variant in faction.toml takes them with debris = \"{prefix}\". To replace the game's {tag} pieces from any mod, name them {r}1.png ..."
        ),
        None if in_assets => format!(
            "{wrote} Every image under assets/ is also loaded as a new image of its own name: keep a faction's pieces outside assets/."
        ),
        None => format!(
            "{wrote} A vehicle reskin or variant in faction.toml takes them with debris = \"{prefix}\"."
        ),
    }
}

/// Files a faction's `debris = "<prefix>"` also takes besides those just written, as lint
/// finds them: `<prefix>.png` and `<prefix><number>.png` of any image type.
fn older_pieces(dir: &std::path::Path, prefix: &str, written: &[String]) -> Vec<String> {
    let (folder, base) = prefix.rsplit_once('/').unwrap_or(("", prefix));
    let mut out: Vec<String> = std::fs::read_dir(dir.join(folder))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .filter_map(|e| e.file_name().to_str().map(str::to_string))
        .filter(|name| {
            let Some((stem, ext)) = name.rsplit_once('.') else {
                return false;
            };
            let numberless = stem.trim_end_matches(|c: char| c.is_ascii_digit());
            vanilla::IMAGE_EXTS.contains(&ext.to_ascii_lowercase().as_str())
                && (stem.eq_ignore_ascii_case(base) || numberless.eq_ignore_ascii_case(base))
        })
        .map(|name| {
            if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            }
        })
        .filter(|f| !written.iter().any(|w| w.eq_ignore_ascii_case(f)))
        .collect();
    out.sort();
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn base64_comes_back() {
        let bytes: Vec<u8> = (0u8..=255).collect();
        let text = crate::ops::sprites::base64(&bytes);
        assert_eq!(unbase64(&text).unwrap(), bytes);
        assert_eq!(
            unbase64(&format!("data:image/png;base64,{text}")).unwrap(),
            bytes
        );
        assert_eq!(unbase64("aGk").unwrap(), b"hi");
        assert!(unbase64("not*base64").is_none());
    }
}
