//! Sound lines: a mod's own sound, one file or a set picked from by weight, played in place of
//! one or more of the game's sounds (`[sound_lines.<id>]` in `qm.toml`, `faction.toml` or
//! `sounds.toml`). A line replaces a game sound whatever its shape: a single sound or a
//! numbered set, by one file or many. An empty `files` silences what it replaces.

use crate::faction::vanilla;
use crate::manifest::ManifestDiagnostic;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// A mod's file of sound lines, beside or without `qm.toml`.
pub const SOUNDS_FILE: &str = "sounds.toml";
/// The `qm_features` name a mod with sound lines lists.
pub const SOUND_LINES_FEATURE: &str = "sound_lines";
/// The sound files the game can load.
pub const AUDIO_EXTS: &[&str] = &["wav", "ogg", "mp3"];

/// A file of a line: its path in the mod, with a weight (1 unless set).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum SoundFile {
    Path(String),
    Weighted(WeightedFile),
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WeightedFile {
    pub file: String,
    /// How often it comes up, against the other files' weights (1 unless set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
}

impl SoundFile {
    pub fn path(&self) -> &str {
        match self {
            SoundFile::Path(p) => p,
            SoundFile::Weighted(w) => &w.file,
        }
    }

    pub fn weight(&self) -> f64 {
        match self {
            SoundFile::Path(_) => 1.0,
            SoundFile::Weighted(w) => w.weight.unwrap_or(1.0),
        }
    }
}

/// `[sound_lines.<id>]`.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SoundLine {
    /// Its files; an empty list plays nothing.
    pub files: Vec<SoundFile>,
    /// The game's sounds it plays in place of: a single sound (`rainSound`), a numbered set
    /// (`contact`, every one of `contact1` to `contact35`), or one number of a set (`contact7`).
    pub replaces: Vec<String>,
}

/// The JSON schema of one `[sound_lines.<id>]`, for editors: the same in `qm.toml`,
/// `sounds.toml` and `faction.toml`.
pub fn sound_line_schema() -> serde_json::Value {
    serde_json::json!({
        "type": "object",
        "additionalProperties": false,
        "required": ["files", "replaces"],
        "description": "A sound of the mod's own, one file or a set picked from by weight, played in place of one or more of the game's sounds.",
        "properties": {
            "files": {
                "type": "array",
                "description": "Its files in the mod (.wav, .ogg or .mp3); each play picks one, by weight. Empty: the sounds it replaces play nothing.",
                "items": {"oneOf": [
                    {"type": "string", "description": "A file in the mod, weight 1."},
                    {"type": "object", "additionalProperties": false, "required": ["file"], "properties": {
                        "file": {"type": "string", "description": "A file in the mod."},
                        "weight": {"type": "number", "exclusiveMinimum": 0, "description": "How often it comes up against the other files (1 unless set)."}
                    }}
                ]}
            },
            "replaces": {
                "type": "array",
                "minItems": 1,
                "items": {"type": "string"},
                "description": "The game's sounds it plays in place of: a single sound (rainSound), a numbered set (contact: contact1 to contact35), or one number of a set (contact7)."
            }
        }
    })
}

/// The JSON schema of `sounds.toml`, for editors.
pub fn sounds_schema() -> serde_json::Value {
    serde_json::json!({
        "$schema": "http://json-schema.org/draft-07/schema#",
        "$id": "https://gamiseus.github.io/schemas/sounds.schema.json",
        "title": "sounds.toml",
        "description": "A mod's sound lines, with or without a qm.toml: the same [sound_lines.<id>] tables qm.toml takes, for a mod with many. Needs \"sound_lines\" in qm_features. See the modding wiki's Replacing art and sound page: https://gamiseus.github.io/wiki/replacing-art-and-sound/",
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "sound_lines": {
                "type": "object",
                "description": "The mod's sound lines, by a name of its own: [sound_lines.<id>].",
                "additionalProperties": sound_line_schema()
            }
        }
    })
}

/// A `[sound_lines]` table read entry by entry: the lines that parse, and an error for each
/// that doesn't (`label` starts each message, as `qm.toml [sound_lines]`).
pub fn parse_lines(
    label: &str,
    value: &toml::Value,
) -> (BTreeMap<String, SoundLine>, Vec<ManifestDiagnostic>) {
    let mut lines = BTreeMap::new();
    let mut diags = Vec::new();
    let Some(table) = value.as_table() else {
        diags.push(ManifestDiagnostic::error(format!(
            "{label}: a table of lines, [sound_lines.<id>]"
        )));
        return (lines, diags);
    };
    for (id, v) in table {
        match v.clone().try_into::<SoundLine>() {
            Ok(l) => {
                lines.insert(id.clone(), l);
            }
            Err(e) => diags.push(ManifestDiagnostic::error(format!(
                "{label}.{id}: can't be read ({}); a line is {{ files = [\"<file>\" or {{ file, weight }}, ...], replaces = [\"<game sound>\", ...] }}; the line is left out",
                e.to_string().trim()
            ))),
        }
    }
    (lines, diags)
}

/// The lines without an error; every finding in `diags`. With `root`, each file must be in
/// that folder. A line with an error is left out whole: a missing file never silences a sound.
pub fn check_lines(
    label: &str,
    lines: &BTreeMap<String, SoundLine>,
    root: Option<&Path>,
    diags: &mut Vec<ManifestDiagnostic>,
) -> BTreeMap<String, SoundLine> {
    let mut kept = BTreeMap::new();
    let mut taken: BTreeMap<&str, &str> = BTreeMap::new();
    for (id, line) in lines {
        let at = format!("{label}.{id}");
        let before = diags.len();
        let mut err = |m: String| diags.push(ManifestDiagnostic::error(format!("{at}: {m}")));
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        {
            err("an id is letters, digits, _ and -".into());
        }
        if line.replaces.is_empty() {
            err("replaces is empty: name the game's sounds it plays for".into());
        }
        for f in &line.files {
            let rel = f.path().replace('\\', "/");
            let ext = rel.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
            if rel.is_empty()
                || rel.starts_with('/')
                || rel.contains(':')
                || rel.split('/').any(|c| c == "..")
            {
                err(format!("{rel:?} is not a path inside the mod"));
            } else if !ext.as_deref().is_some_and(|e| AUDIO_EXTS.contains(&e)) {
                err(format!("{rel}: a sound file is .wav, .ogg or .mp3"));
            } else if root.is_some_and(|r| !r.join(&rel).is_file()) {
                err(format!("there is no file {rel} in the mod"));
            }
            let w = f.weight();
            if !(w.is_finite() && w > 0.0) {
                err(format!("{rel}: weight is a number above 0"));
            }
        }
        if diags.len() > before {
            diags.push(ManifestDiagnostic::error(format!(
                "{at}: the line is left out"
            )));
            continue;
        }
        for name in &line.replaces {
            if !vanilla::is_game_sound(name) {
                let near = vanilla::near_sounds(name);
                let hint = if near.is_empty() {
                    String::new()
                } else {
                    format!(" (nearest: {})", near.join(", "))
                };
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}: the game has no sound {name}{hint}; a sound another mod adds can be replaced when that mod loads first"
                )));
            }
            if let Some(other) = taken.insert(name.as_str(), id.as_str()) {
                diags.push(ManifestDiagnostic::warning(format!(
                    "{at}: {name} is also replaced by {label}.{other}; this line's holds"
                )));
            }
        }
        kept.insert(id.clone(), line.clone());
    }
    kept
}

/// A `sounds.toml` text read and checked (files not looked for): its lines without an error,
/// and every finding. It holds `[sound_lines.<id>]` tables and nothing else.
pub fn read_sounds(text: &str) -> (BTreeMap<String, SoundLine>, Vec<ManifestDiagnostic>) {
    let mut diags = Vec::new();
    let table: toml::Table = match toml::from_str(text) {
        Ok(t) => t,
        Err(e) => {
            diags.push(ManifestDiagnostic::error(format!(
                "{SOUNDS_FILE}: can't be read ({}); its lines are left out",
                e.to_string().trim()
            )));
            return (BTreeMap::new(), diags);
        }
    };
    let mut lines = BTreeMap::new();
    for (key, v) in &table {
        if key == "sound_lines" {
            let (l, d) = parse_lines(&format!("{SOUNDS_FILE} [sound_lines]"), v);
            lines = l;
            diags.extend(d);
        } else {
            diags.push(ManifestDiagnostic::error(format!(
                "{SOUNDS_FILE}: [{key}] doesn't go here; it holds [sound_lines.<id>] tables"
            )));
        }
    }
    (lines, diags)
}

/// The findings of a mod folder's `sounds.toml`, files included. Empty when it has none.
pub fn check_sounds_dir(mod_dir: &Path) -> Vec<ManifestDiagnostic> {
    let Ok(text) = std::fs::read_to_string(mod_dir.join(SOUNDS_FILE)) else {
        return Vec::new();
    };
    let (lines, mut diags) = read_sounds(&text);
    check_lines(
        &format!("{SOUNDS_FILE} [sound_lines]"),
        &lines,
        Some(mod_dir),
        &mut diags,
    );
    diags
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {

    /// The schema takes what the reader takes, and nothing else at the top.
    #[test]
    fn the_schema_holds_sound_lines_only() {
        let s = sounds_schema();
        assert_eq!(s["additionalProperties"], false);
        let line = &s["properties"]["sound_lines"]["additionalProperties"];
        assert_eq!(line, &sound_line_schema());
        let keys: Vec<&String> = line["properties"].as_object().unwrap().keys().collect();
        assert_eq!(keys, ["files", "replaces"]);
    }

    use super::*;

    fn lines(text: &str) -> BTreeMap<String, SoundLine> {
        let (l, d) = read_sounds(text);
        assert!(d.is_empty(), "{d:?}");
        l
    }

    #[test]
    fn a_line_takes_files_with_weights_and_the_sounds_it_replaces() {
        let l = lines(
            r#"
[sound_lines.contact]
files = ["vo/a.ogg", { file = "vo/b.ogg", weight = 3 }]
replaces = ["contact", "manDown"]

[sound_lines.quiet]
files = []
replaces = ["crateJoke"]
"#,
        );
        let c = &l["contact"];
        assert_eq!(c.files[0].path(), "vo/a.ogg");
        assert_eq!((c.files[0].weight(), c.files[1].weight()), (1.0, 3.0));
        assert!(l["quiet"].files.is_empty());
        let mut d = Vec::new();
        assert_eq!(check_lines("t", &l, None, &mut d).len(), 2);
        assert!(d.is_empty(), "{d:?}");
    }

    #[test]
    fn a_line_with_a_mistake_is_left_out_and_an_unknown_name_warns() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("vo")).unwrap();
        std::fs::write(dir.path().join("vo/a.ogg"), b"x").unwrap();
        let (l, d) = read_sounds(
            r#"
[sound_lines.ok]
files = ["vo/a.ogg"]
replaces = ["contact7", "Contact"]

[sound_lines.missing]
files = ["vo/none.ogg"]
replaces = ["contact"]

[sound_lines.bad]
files = [{ file = "../x.wav", weight = 0 }, "vo/a.txt"]
replaces = []

[sound_lines.typo]
files = [{ file = "vo/a.ogg", wieght = 2 }]
replaces = ["contact"]

[pools]
"#,
        );
        let mut diags = d;
        let kept = check_lines(
            "sounds.toml [sound_lines]",
            &l,
            Some(dir.path()),
            &mut diags,
        );
        assert_eq!(kept.keys().collect::<Vec<_>>(), ["ok"]);
        let text: Vec<&str> = diags.iter().map(|d| d.message.as_str()).collect();
        let has = |s: &str| text.iter().any(|m| m.contains(s));
        assert!(has("sounds.toml: [pools] doesn't go here"), "{text:?}");
        assert!(has("[sound_lines].typo: can't be read"), "{text:?}");
        assert!(
            has(".missing: there is no file vo/none.ogg in the mod"),
            "{text:?}"
        );
        assert!(has(".missing: the line is left out"), "{text:?}");
        assert!(has(".bad: replaces is empty"), "{text:?}");
        assert!(has("\"../x.wav\" is not a path inside the mod"), "{text:?}");
        assert!(has("../x.wav: weight is a number above 0"), "{text:?}");
        assert!(
            has("vo/a.txt: a sound file is .wav, .ogg or .mp3"),
            "{text:?}"
        );
        assert!(
            has(".ok: the game has no sound Contact (nearest: contact"),
            "{text:?}"
        );
        assert!(
            !has("no sound contact7"),
            "a set's number is the game's: {text:?}"
        );
    }
}
