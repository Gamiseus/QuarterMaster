//! The game's sounds beside what a mod plays in their place, for QM Engine's Sounds view.
use crate::error::QmResult;
use crate::ops::outline::EngineText;
use crate::service::Service;
use qm_core::patch::loader::classify_asset_relative_path;
use qm_schema::faction::vanilla::{game_sounds, GameSound};
use qm_schema::faction::{self, ResolvedFaction};
use qm_schema::sounds::{parse_lines, SoundLine};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// One of the game's sounds, and what the mod has for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineSound {
    pub name: String,
    /// The game's folder its files are in (`sounds/vo/allied`).
    pub folder: String,
    /// How many files it has; more than one is a set the game picks from.
    pub files: u32,
    /// The game's functions that play it (`ai.lua:soldierAI`).
    pub played: Vec<String>,
    /// The mod's files that play in its place.
    pub mine: Vec<String>,
    /// How many of its files the mod stands in for, with a file of its own or with silence.
    pub covered: u32,
    /// The mod turns some of it off: a line without files.
    pub silent: bool,
    /// The mod's sound that does it, by its id; none for a file in `assets/` or a voice folder.
    pub by: Option<String>,
}

/// The mod's files for a sound, and the id of the line they are of.
type Own = (Vec<String>, Option<String>);

const ENDS: [&str; 3] = ["ogg", "wav", "mp3"];

/// What the mod puts in the place of single files of the game's, by `folder/stem` in small
/// letters, and in the place of sounds by their name.
#[derive(Default)]
struct Mine {
    /// A file's name without its number and ending, wherever the mod keeps it in `assets/`.
    by_stem: HashMap<String, String>,
    by_file: HashMap<String, Vec<String>>,
    /// `contact` or `contact7`; an empty list is silence.
    by_name: HashMap<String, Own>,
}

impl Mine {
    fn lines(&mut self, lines: &BTreeMap<String, SoundLine>) {
        for (id, l) in lines {
            let files: Vec<String> = l.files.iter().map(|f| f.path().to_string()).collect();
            for name in &l.replaces {
                let own = (files.clone(), Some(id.clone()));
                self.by_name.insert(name.clone(), own);
            }
        }
    }

    fn faction(&mut self, f: &ResolvedFaction) {
        for (name, file) in &f.sounds {
            let own = (vec![file.clone()], Some(name.clone()));
            self.by_name.insert(name.clone(), own);
        }
        for v in &f.voices {
            for line in &v.lines {
                self.by_name
                    .insert(line.name.clone(), (line.files.clone(), None));
            }
            let folder = v.vanilla_dir.trim_matches('/').to_lowercase();
            for (stem, file) in &v.exact {
                let key = format!("{folder}/{}", stem.to_lowercase());
                self.by_file.insert(key, vec![file.clone()]);
            }
        }
        self.lines(&f.sound_lines);
    }

    /// The mod's files for one of a sound's own; None when the game's plays.
    fn of(&self, s: &GameSound, number: Option<u32>) -> Option<Own> {
        let stem = match number {
            Some(n) => format!("{}{n}", s.file),
            None => s.file.to_string(),
        }
        .to_lowercase();
        let one = number.and_then(|n| self.by_name.get(&format!("{}{n}", s.name)));
        one.or_else(|| self.by_name.get(s.name))
            .cloned()
            .or_else(|| {
                let key = format!("{}/{stem}", s.folder.to_lowercase());
                self.by_file.get(&key).map(|f| (f.clone(), None))
            })
            .or_else(|| self.by_stem.get(&stem).map(|f| (vec![f.clone()], None)))
    }
}

fn row(s: &GameSound, mine: &Mine) -> EngineSound {
    let numbers: Vec<Option<u32>> = if s.pool {
        (1..=s.files).map(Some).collect()
    } else {
        vec![None]
    };
    let mut files = BTreeSet::new();
    let (mut covered, mut silent, mut by) = (0, false, None);
    for n in numbers {
        if let Some((own, id)) = mine.of(s, n) {
            by = by.or(id);
            covered += 1;
            silent |= own.is_empty();
            files.extend(own);
        }
    }
    EngineSound {
        name: s.name.to_string(),
        folder: s.folder.to_string(),
        files: s.files.max(1),
        played: s.played.iter().map(|p| p.to_string()).collect(),
        mine: files.into_iter().collect(),
        covered,
        silent,
        by,
    }
}

/// Where the file of a sound of the game's is, by the sound's name: `contact` (its first) or
/// `contact7`, without the ending.
pub(crate) fn game_file(name: &str) -> Option<String> {
    let of = |s: &GameSound, n: Option<u32>| match n {
        Some(n) => format!("{}/{}{n}", s.folder, s.file),
        None => format!("{}/{}", s.folder, s.file),
    };
    if let Some(s) = game_sounds().iter().find(|s| s.name == name) {
        return Some(of(s, s.pool.then_some(1)));
    }
    let bare = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let n = name.get(bare.len()..)?.parse::<u32>().ok()?;
    let s = game_sounds().iter().find(|s| s.pool && s.name == bare)?;
    (1..=s.files).contains(&n).then(|| of(s, Some(n)))
}

impl Service {
    /// Every sound of the game's, with what the mod plays in its place as its files stand in the
    /// editor.
    pub fn engine_sounds(
        &self,
        folder: &str,
        unsaved: &[EngineText],
    ) -> QmResult<Vec<EngineSound>> {
        let dir = self.engine_project_dir(folder)?;
        let mut mine = Mine::default();
        for file in self.engine_files(folder)? {
            let sound = classify_asset_relative_path(&file);
            if let Some(a) = sound.filter(|a| ENDS.contains(&a.ext.as_str())) {
                mine.by_stem.insert(a.stem.to_lowercase(), file);
            }
        }
        // As the game does it: a mod's own lines, then its faction's over them.
        for t in self.mod_texts(folder, unsaved, &["toml"])? {
            let patches = t.path == "qm.toml" || t.path.starts_with("qm/");
            if t.path == "sounds.toml" || t.path == "quartermaster.toml" || patches {
                let table = toml::from_str::<toml::Table>(&t.text).unwrap_or_default();
                if let Some(v) = table.get("sound_lines") {
                    mine.lines(&parse_lines(&t.path, v).0);
                }
            } else if t.path == faction::FACTION_FILE {
                let report = faction::check_faction(&t.text, &dir);
                for f in report.faction.iter().chain(&report.other) {
                    mine.faction(f);
                }
            }
        }
        Ok(game_sounds().iter().map(|s| row(s, &mine)).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_covers_a_whole_set_one_number_or_silences() {
        let mut mine = Mine::default();
        let toml = r#"
            [a]
            files = ["vo/a.wav"]
            replaces = ["contact"]
            [b]
            files = ["vo/b.wav"]
            replaces = ["alliedHurt3"]
            [c]
            files = []
            replaces = ["rainSound"]
        "#;
        let lines = parse_lines("t", &toml::Value::Table(toml::from_str(toml).unwrap())).0;
        mine.lines(&lines);
        mine.by_stem.insert("b17".into(), "assets/x/b17.ogg".into());
        let of = |name: &str| {
            let s = game_sounds().iter().find(|s| s.name == name).unwrap();
            row(s, &mine)
        };
        let contact = of("contact");
        assert_eq!((contact.covered, contact.mine.len()), (contact.files, 1));
        assert_eq!(of("alliedHurt").covered, 1);
        assert!(of("rainSound").silent && of("rainSound").mine.is_empty());
        assert_eq!(of("rainSound").by.as_deref(), Some("c"));
        // Its file has another name than the sound.
        assert_eq!(of("b17Flyby").mine, ["assets/x/b17.ogg"]);
        assert_eq!(of("airBurst").covered, 0);
    }

    #[test]
    fn a_sound_is_found_by_its_name_whatever_its_file_is_called() {
        assert_eq!(game_file("b17Flyby").as_deref(), Some("sounds/b17"));
        assert_eq!(
            game_file("contact7").as_deref(),
            Some("sounds/vo/allied/contact7")
        );
        assert_eq!(game_file("contact999"), None);
    }
}
