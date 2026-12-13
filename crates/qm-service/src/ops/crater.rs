//! The Mod Engine's crater maker: the game's crater images (an explosion's crater, a heavy
//! shell's deep crater, the unexploded bomb's), and saving a crater the launcher drew into the
//! mod, where a file in `assets/sprites/` named after the image replaces the game's.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::sprite_lineup::SpriteItem;
use crate::service::Service;
use serde::{Deserialize, Serialize};

/// The game's crater images, as their globals: what each is.
pub const GAME_CRATERS: [(&str, &str); 3] = [
    (
        "crater",
        "left by explosions outside a roofed building, drawn larger for a bigger blast",
    ),
    ("deepCrater", "left by the heavy bomber's bombs and the V-1"),
    ("uxoCrater", "under an unexploded bomb"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CraterTarget {
    /// The game global (`crater`).
    pub global: String,
    /// What leaves it, in plain words.
    pub what: String,
    /// The game's image: its size is the box a replacement is shown in.
    pub item: SpriteItem,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CraterInfo {
    pub craters: Vec<CraterTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CraterSaveRequest {
    /// The file, inside the mod: `assets/sprites/crater.png` replaces the game's.
    pub path: String,
    /// The crater, a PNG as base64 (a `data:image/png;base64,` URL is fine too).
    pub image: String,
    /// The game image it is drawn for (`crater`), for the message.
    pub global: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct CraterSaved {
    /// The file written, inside the mod.
    pub file: String,
    /// What it does in game, in plain words.
    pub message: String,
}

impl Service {
    /// The game's crater images and their sizes.
    pub fn engine_crater_info(&self) -> QmResult<CraterInfo> {
        let craters: Vec<CraterTarget> = GAME_CRATERS
            .iter()
            .filter_map(|(g, what)| {
                Some(CraterTarget {
                    global: g.to_string(),
                    what: what.to_string(),
                    item: self.game_image_of(g)?,
                })
            })
            .collect();
        if craters.is_empty() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                "The game's files are not read yet. Set the game in Settings, Paths.",
            ));
        }
        Ok(CraterInfo { craters })
    }

    /// Writes the crater into the mod (replacing a file of that name).
    pub fn engine_crater_save(
        &self,
        folder: &str,
        req: CraterSaveRequest,
    ) -> QmResult<CraterSaved> {
        let global = req.global.trim();
        let shown = self.engine_png_save(
            folder,
            &req.path,
            &req.image,
            "crater",
            &format!("assets/sprites/{global}.png"),
        )?;
        let message = crater_message(&shown, global);
        Ok(CraterSaved {
            file: shown,
            message,
        })
    }
}

/// How the file just written is used in the game.
fn crater_message(file: &str, global: &str) -> String {
    let stem = file
        .rsplit('/')
        .next()
        .and_then(|f| f.rsplit_once('.'))
        .map_or("", |(s, _)| s);
    if file.to_ascii_lowercase().starts_with("assets/") && stem.eq_ignore_ascii_case(global) {
        format!(
            "Wrote {file}. It replaces the game's {global} while the mod is on, shown at the game's size whatever its own."
        )
    } else {
        format!(
            "Wrote {file}. To show it in place of the game's {global}, save it as assets/sprites/{global}.png, or name it in a faction's [sprites]: {global} = \"{file}\"."
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_says_whether_the_file_replaces_the_games() {
        assert!(crater_message("assets/sprites/crater.png", "crater")
            .contains("It replaces the game's crater"));
        assert!(crater_message("assets/sprites/Crater.png", "crater").contains("It replaces"));
        let elsewhere = crater_message("art/crater_big.png", "crater");
        assert!(
            elsewhere.contains("save it as assets/sprites/crater.png"),
            "{elsewhere}"
        );
    }
}
