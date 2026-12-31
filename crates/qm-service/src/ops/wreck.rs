//! The Mod Engine's wreck maker: the game's wreck for a vehicle (the image it leaves, its
//! size, and the vehicle's body and turret, so a wreck made from a new body comes out at the
//! game's size), and saving the wreck the launcher drew into the mod as one PNG.

use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::ops::debris::unbase64;
use crate::ops::engine::write_atomic;
use crate::ops::sprite_lineup::SpriteItem;
use crate::service::Service;
use qm_schema::faction::{vanilla, Side};
use serde::{Deserialize, Serialize};

/// Largest wreck, in bytes.
const MAX_WRECK_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct WreckInfo {
    /// The vehicle's tag.
    pub tag: String,
    /// The game's wreck image for it: its own `<tag>_husk` where the game loads one (the box a
    /// wreck of its own is shown in), else the one the game leaves.
    pub husk: SpriteItem,
    /// The image the game leaves as its wreck (`sherman_husk` for the churchill).
    pub left: String,
    /// The vehicle's body and turret, as the game draws them.
    pub body: Option<SpriteItem>,
    pub turret: Option<SpriteItem>,
    /// Every vehicle that leaves a wreck.
    pub vehicles: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct WreckSaveRequest {
    /// The file, inside the mod: `vehicles/t34/wreck.png`.
    pub path: String,
    /// The wreck, a PNG as base64 (a `data:image/png;base64,` URL is fine too).
    pub image: String,
    /// The vehicle it is the wreck of, for the message.
    pub tag: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct WreckSaved {
    /// The file written, inside the mod.
    pub file: String,
    /// How to use it, in plain words.
    pub message: String,
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

impl Service {
    /// The game's wreck for a vehicle, and which vehicles leave one.
    pub fn engine_wreck_info(&self, tag: &str) -> QmResult<WreckInfo> {
        let vehicles: Vec<String> = [Side::Allied, Side::Axis]
            .into_iter()
            .flat_map(|s| vanilla::vehicles(s).iter())
            .filter(|t| vanilla::wreck_left(t).is_some_and(|g| self.game_image_of(&g).is_some()))
            .map(|t| t.to_string())
            .collect();
        if vehicles.is_empty() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                "The game's files are not read yet. Set the game in Settings, Paths.",
            ));
        }
        let left = vanilla::wreck_left(tag)
            .filter(|_| vehicles.iter().any(|v| v == tag))
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::NotFound,
                    format!(
                        "The game leaves no wreck for '{tag}'. Vehicles with a wreck: {}.",
                        vehicles.join(", ")
                    ),
                )
            })?;
        let husk = self
            .game_image_of(&format!("{tag}_husk"))
            .or_else(|| self.game_image_of(&left))
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::NotFound,
                    format!("The game has no image {left}."),
                )
            })?;
        Ok(WreckInfo {
            tag: tag.to_string(),
            husk,
            left,
            body: self
                .game_image_of(&format!("{tag}Body"))
                .or_else(|| self.game_image_of(tag)),
            turret: self.game_image_of(&format!("{tag}Turret")),
            vehicles,
        })
    }

    /// Writes a PNG the launcher drew (a base64 `image`) into a workspace mod at `path`
    /// (`.png` added when missing), replacing a file of that name. `what` names it in the
    /// messages ("wreck"), `example` is a path to show. Returns the path as written.
    pub(crate) fn engine_png_save(
        &self,
        folder: &str,
        path: &str,
        image: &str,
        what: &str,
        example: &str,
    ) -> QmResult<String> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let path = path.trim().replace('\\', "/");
        if path.is_empty() || path.ends_with('/') {
            return Err(invalid(format!(
                "Give the {what} a name: a folder and a file name, such as {example}."
            )));
        }
        let path = if path.to_ascii_lowercase().ends_with(".png") {
            path
        } else {
            format!("{path}.png")
        };
        let bytes = unbase64(image).ok_or_else(|| invalid(format!("The {what} is not base64.")))?;
        if bytes.len() > MAX_WRECK_BYTES || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Err(invalid(format!("The {what} is not a PNG image.")));
        }
        let (file, shown) = Self::engine_file_path(&dir, &path)?;
        if file.is_dir() {
            return Err(invalid(format!("'{shown}' is a folder.")));
        }
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).or_kind(ErrorKind::Io)?;
        }
        write_atomic(&file, &bytes)?;
        Ok(shown)
    }

    /// Writes the wreck into the mod (replacing a file of that name).
    pub fn engine_wreck_save(&self, folder: &str, req: WreckSaveRequest) -> QmResult<WreckSaved> {
        let shown = self.engine_png_save(
            folder,
            &req.path,
            &req.image,
            "wreck",
            "vehicles/t34/wreck.png",
        )?;
        let tag = req.tag.trim();
        let stem = shown.rsplit_once('.').map_or(shown.as_str(), |(s, _)| s);
        // Under assets/, the file is loaded by its name: the game's wreck file replaces it.
        let left = vanilla::wreck_left(tag)
            .and_then(|g| self.game_image_of(&g).map(|i| (g, i.sprite.path)))
            .filter(|(_, p)| {
                let game = p.rsplit_once('.').map_or(p.as_str(), |(s, _)| s);
                format!("assets/{game}").eq_ignore_ascii_case(stem)
            });
        let in_assets = shown.to_ascii_lowercase().starts_with("assets/");
        let message = if let Some((global, _)) = left {
            format!(
                "Wrote {shown}. It replaces the game's {global} while the mod is on, shown at the game's size whatever its own."
            )
        } else if in_assets {
            format!(
                "Wrote {shown}. Every image under assets/ is also loaded as a new image of its own name: keep a wreck for faction.toml or qm.toml outside assets/."
            )
        } else if tag.is_empty() {
            format!(
                "Wrote {shown}. A vehicle reskin or variant in faction.toml takes it with husk = \"{shown}\"; any mod's qm.toml with wreck = \"{shown}\" under [vehicles.<tag>]."
            )
        } else {
            format!(
                "Wrote {shown}. A {tag} reskin or variant in faction.toml takes it with husk = \"{shown}\"; any mod's qm.toml with [vehicles.{tag}] wreck = \"{shown}\" (and \"vehicle_wrecks\" in qm_features)."
            )
        };
        Ok(WreckSaved {
            file: shown,
            message,
        })
    }
}
