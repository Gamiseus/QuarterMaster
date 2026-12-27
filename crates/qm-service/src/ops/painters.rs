//! The programs pictures are painted and drawings are drawn in: those that are installed here,
//! and the one that was picked for each. Windows itself often has only a viewer for them.
use crate::error::{ErrorKind, QmError, QmResult};
use crate::service::Service;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// What a program is for: pictures of pixels, or drawings of lines (`.svg`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PaintKind {
    Picture,
    Drawing,
}
use PaintKind::{Drawing, Picture};

impl PaintKind {
    /// Where the pick is kept.
    fn file(self) -> &'static str {
        match self {
            Picture => "painter.json",
            Drawing => "drawer.json",
        }
    }

    fn of(ending: &str) -> Option<Self> {
        if DRAWINGS.contains(&ending) {
            Some(Drawing)
        } else {
            PICTURES.contains(&ending).then_some(Picture)
        }
    }
}

/// A program: its name, what for, where it is under a folder for programs (a star ends a
/// folder's name), and the files that are its own, which open in it whatever was picked.
struct Known {
    name: &'static str,
    kinds: &'static [PaintKind],
    places: &'static [&'static str],
    own: &'static [&'static str],
}

const KNOWN: [Known; 13] = [
    Known {
        name: "Aseprite",
        kinds: &[Picture],
        places: &["Aseprite/Aseprite.exe"],
        own: &["aseprite", "ase"],
    },
    Known {
        name: "Krita",
        kinds: &[Picture],
        places: &[
            "Krita (x64)/bin/krita.exe",
            "Krita/bin/krita.exe",
            "Krita/krita/bin/krita.exe",
        ],
        own: &["kra"],
    },
    Known {
        name: "GIMP",
        kinds: &[Picture],
        places: &["GIMP 3/bin/gimp-3.exe", "GIMP 2/bin/gimp-2.10.exe"],
        own: &["xcf"],
    },
    Known {
        name: "Photoshop",
        kinds: &[Picture],
        places: &["Adobe/Adobe Photoshop*/Photoshop.exe"],
        own: &[],
    },
    Known {
        name: "Affinity",
        kinds: &[Picture, Drawing],
        places: &["Affinity/Affinity/Affinity.exe"],
        own: &["af"],
    },
    Known {
        name: "Affinity Photo",
        kinds: &[Picture],
        places: &["Affinity/Photo*/Photo.exe"],
        own: &["afphoto"],
    },
    Known {
        name: "Affinity Designer",
        kinds: &[Drawing],
        places: &["Affinity/Designer*/Designer.exe"],
        own: &["afdesign"],
    },
    Known {
        name: "Inkscape",
        kinds: &[Drawing],
        places: &["Inkscape/bin/inkscape.exe"],
        own: &[],
    },
    Known {
        name: "Illustrator",
        kinds: &[Drawing],
        places: &["Adobe/Adobe Illustrator*/Support Files/Contents/Windows/Illustrator.exe"],
        own: &["ai"],
    },
    Known {
        name: "Clip Studio Paint",
        kinds: &[Picture],
        places: &["CELSYS/CLIP STUDIO*/CLIP STUDIO PAINT/CLIPStudioPaint.exe"],
        own: &["clip"],
    },
    Known {
        name: "paint.net",
        kinds: &[Picture],
        places: &["paint.net/paintdotnet.exe"],
        own: &["pdn"],
    },
    Known {
        name: "LibreSprite",
        kinds: &[Picture],
        places: &["LibreSprite/libresprite.exe"],
        own: &[],
    },
    Known {
        name: "Pixelorama",
        kinds: &[Picture],
        places: &["Pixelorama/Pixelorama.exe"],
        own: &["pxo"],
    },
];

/// Files of paint programs, beside the pictures every program knows.
pub const PICTURES: [&str; 15] = [
    "png", "jpg", "jpeg", "bmp", "ora", "psd", "aseprite", "ase", "kra", "xcf", "af", "afphoto",
    "clip", "pdn", "pxo",
];
/// Files of programs that draw lines.
pub const DRAWINGS: [&str; 3] = ["svg", "ai", "afdesign"];

/// A program to paint with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct Painter {
    pub name: String,
    pub path: String,
}

/// The programs for pictures and those for drawings.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct Painters {
    pub picture: Programs,
    pub drawing: Programs,
}

/// What there is to pick from, and what was picked.
#[derive(Debug, Clone, Default, Serialize, Deserialize, specta::Type)]
pub struct Programs {
    pub found: Vec<Painter>,
    pub picked: Option<Painter>,
    /// Nothing was picked yet, not even what Windows has.
    pub unasked: bool,
}

#[derive(Default, Serialize, Deserialize)]
struct Kept {
    asked: bool,
    path: Option<PathBuf>,
}

/// The files `place` stands for under `root`, the last by name first: the newest version.
fn under(root: &Path, place: &str) -> Vec<PathBuf> {
    let mut at = vec![root.to_path_buf()];
    for part in place.split('/') {
        at = match part.strip_suffix('*') {
            None => at.iter().map(|p| p.join(part)).collect(),
            Some(start) => at
                .iter()
                .filter_map(|p| std::fs::read_dir(p).ok())
                .flat_map(|d| d.flatten())
                .filter(|e| e.file_name().to_string_lossy().starts_with(start))
                .map(|e| e.path())
                .collect(),
        };
    }
    at.retain(|p| p.is_file());
    at.sort_by(|a, b| b.cmp(a));
    at
}

fn find(roots: &[PathBuf], kind: PaintKind) -> Vec<Painter> {
    KNOWN
        .iter()
        .filter(|k| k.kinds.contains(&kind))
        .filter_map(|k| {
            let path = k.places.iter().find_map(|place| {
                roots
                    .iter()
                    .find_map(|r| under(r, place).into_iter().next())
            })?;
            Some(Painter {
                name: k.name.to_string(),
                path: path.display().to_string(),
            })
        })
        .collect()
}

/// A program's name: that of a known one, else its file's.
fn name_of(path: &Path, found: &[Painter]) -> String {
    let file = |p: &Path| p.file_name().unwrap_or_default().to_ascii_lowercase();
    found
        .iter()
        .find(|p| Path::new(&p.path) == path || file(Path::new(&p.path)) == file(path))
        .map(|p| p.name.clone())
        .unwrap_or_else(|| {
            path.file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
}

/// What opens a file with this ending; `None`: whatever Windows has for it.
fn opener(ending: &str, found: &[Painter], picked: Option<&Painter>) -> Option<PathBuf> {
    let ending = ending.to_ascii_lowercase();
    match KNOWN.iter().find(|k| k.own.contains(&ending.as_str())) {
        // Another program can't open these.
        Some(k) => picked
            .into_iter()
            .chain(found)
            .find(|p| p.name == k.name)
            .map(|p| PathBuf::from(&p.path)),
        None => picked.map(|p| PathBuf::from(&p.path)),
    }
}

impl Service {
    /// Folders in which programs are: Windows' own, and Steam's, where the game is.
    fn program_folders(&self) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .iter()
            .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
            .collect();
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            out.push(PathBuf::from(local).join("Programs"));
        }
        let steam: Vec<PathBuf> = out
            .iter()
            .map(|p| p.join("Steam").join("steamapps").join("common"))
            .collect();
        out.extend(steam);
        let game = self.paths().load_settings().game_exe_path;
        let games = game.as_deref().and_then(Path::parent);
        out.extend(games.and_then(Path::parent).map(Path::to_path_buf));
        out
    }

    pub fn painters(&self) -> Painters {
        Painters {
            picture: self.programs(Picture),
            drawing: self.programs(Drawing),
        }
    }

    fn programs(&self, kind: PaintKind) -> Programs {
        let kept: Kept = self.plugins_read(kind.file());
        let found = find(&self.program_folders(), kind);
        // One that was uninstalled counts as not picked.
        let gone = kept.path.as_ref().is_some_and(|p| !p.is_file());
        let picked = kept.path.filter(|_| !gone).map(|p| Painter {
            name: name_of(&p, &found),
            path: p.display().to_string(),
        });
        Programs {
            found,
            picked,
            unasked: !kept.asked || gone,
        }
    }

    /// Picks the program pictures or drawings open in; `None` for the one Windows has.
    pub fn painter_set(&self, kind: PaintKind, path: Option<&str>) -> QmResult<Painters> {
        let path = path.map(PathBuf::from);
        if let Some(p) = &path {
            let exe = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
            if !exe || !p.is_file() {
                return Err(QmError::new(
                    ErrorKind::InvalidInput,
                    format!("{} is no program.", p.display()),
                ));
            }
        }
        self.plugins_write(kind.file(), &Kept { asked: true, path })?;
        Ok(self.painters())
    }

    /// The program a file opens in; `None` for the one Windows has.
    pub fn painter_for(&self, file: &Path) -> Option<PathBuf> {
        let ending = file.extension()?.to_string_lossy();
        let all = self.programs(PaintKind::of(&ending.to_ascii_lowercase())?);
        opener(&ending, &all.found, all.picked.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painter(name: &str) -> Painter {
        Painter {
            name: name.into(),
            path: format!("{name}.exe"),
        }
    }

    #[test]
    fn finds_programs_and_takes_the_newest() {
        let root = tempfile::tempdir().unwrap();
        for f in [
            "Krita (x64)/bin/krita.exe",
            "Adobe/Adobe Photoshop 2024/Photoshop.exe",
            "Adobe/Adobe Photoshop 2026/Photoshop.exe",
            "Adobe/Adobe Bridge/Photoshop.exe",
            "Affinity/Affinity/Affinity.exe",
            "Inkscape/bin/inkscape.exe",
        ] {
            let p = root.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "").unwrap();
        }
        let roots = [root.path().join("none"), root.path().to_path_buf()];
        let names = |found: &[Painter]| found.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        let found = find(&roots, Picture);
        assert_eq!(names(&found), ["Krita", "Photoshop", "Affinity"]);
        assert!(found[1].path.contains("2026"));
        assert_eq!(names(&find(&roots, Drawing)), ["Affinity", "Inkscape"]);
    }

    #[test]
    fn a_programs_own_files_open_in_it() {
        let found = [painter("Aseprite"), painter("Krita")];
        let picked = painter("GIMP");
        let with = |ending| opener(ending, &found, Some(&picked));
        assert_eq!(with("png"), Some("GIMP.exe".into()));
        assert_eq!(with("KRA"), Some("Krita.exe".into()));
        assert_eq!(with("xcf"), Some("GIMP.exe".into()));
        // Clip Studio isn't here: Windows may know what to do.
        assert_eq!(with("clip"), None);
        assert_eq!(opener("png", &found, None), None);
        assert_eq!(PaintKind::of("svg"), Some(Drawing));
        assert_eq!(PaintKind::of("png"), Some(Picture));
        assert_eq!(PaintKind::of("exe"), None);
    }
}
