//! Language packs: the game's text in the player's language.
//!
//! A pack is a folder of data: texts and fonts, nothing that runs. The launcher checks it when it
//! is installed and the DLL again at every launch, with the same code (`Pack::load`). The DLL then
//! runs `language_runtime.lua`, its own code, just before main.lua and hands it the pack's texts
//! as one string argument. Nothing in a pack is ever compiled, and no file of the game changes.
//!
//! With a language and no mods the game keeps its Steam achievements. What decides that is that no
//! mod is loaded, never what something calls itself: see `achievement_blockers`.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use walkdir::WalkDir;

/// The code the DLL runs before main.lua. Its arguments: the packed texts, whether mods are
/// loaded, and each font's bytes.
pub const LANGUAGE_RUNTIME: &str = include_str!("language_runtime.lua");

/// The pack the launcher stages for a launch: `<Mods>/qm/language/`.
pub const STAGED_DIR: &str = "language";

/// The pack format this build reads.
pub const PACK_FORMAT: u32 = 1;

const MAX_FILES: usize = 400;
const MAX_JSON_BYTES: u64 = 16 * 1024 * 1024;
const MAX_FONT_BYTES: u64 = 24 * 1024 * 1024;
const MAX_FONTS: usize = 2;
const MAX_ENTRIES: usize = 60_000;
const MAX_TEXT_BYTES: usize = 8_000;
/// Problems named one by one in a report; the rest are only counted.
const MAX_NAMED: usize = 40;

/// language.json: what the pack is.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackMeta {
    /// The pack format (1).
    pub format: u32,
    /// The language code: "zh-Hans", "de", "pt-BR".
    pub code: String,
    /// The language's name in the language itself.
    pub name: String,
    /// Its name in English.
    #[serde(default)]
    pub english_name: String,
    pub version: String,
    #[serde(default)]
    pub authors: Vec<String>,
    /// The game version it was made for, for the reader.
    #[serde(default)]
    pub game: String,
    /// A line for the player, such as what is still untranslated.
    #[serde(default)]
    pub note: String,
}

/// One text and its translation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// The English, whole, as the game draws it; `{1}` stands for any value, `{1#}` for a number.
    pub en: String,
    /// Empty when only `places` has one.
    pub text: String,
    /// Another translation in the game file (its name without `.lua`) that draws the text.
    pub places: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Font {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// A checked pack.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pack {
    pub meta: PackMeta,
    /// The game's texts, and QuarterMaster's in the game.
    pub game: Vec<Entry>,
    /// The texts of mods, by lowercase mod id.
    pub mods: BTreeMap<String, Vec<Entry>>,
    pub fonts: Vec<Font>,
    /// Entries that were left out, and why.
    pub left_out: Vec<String>,
}

/// How the language went, in patch-report.json.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageReport {
    pub code: String,
    #[serde(default)]
    pub name: String,
    /// The texts the pack and the mods gave.
    #[serde(default)]
    pub entries: usize,
    /// Why the game stayed in English.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Without mods: why Steam achievements were off. Empty when they were on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub achievements_off: Vec<String>,
    /// Entries that were left out (the first ones, then a count).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<String>,
}

// ---------------------------------------------------------------- files

/// Whether `code` is a language code as the settings and packs write it: two or three lower-case
/// letters, then up to two parts of two to four letters or digits.
pub fn is_language_code(code: &str) -> bool {
    let mut parts = code.split('-');
    let first = parts.next().unwrap_or_default();
    let rest: Vec<&str> = parts.collect();
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && rest.len() <= 2
        && rest
            .iter()
            .all(|p| (2..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
}

/// What a file of a pack is, by its path in the pack with `/` separators. `None`: not a file a
/// pack may hold. One such file refuses the whole pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackFile {
    Meta,
    Game,
    Launcher,
    Mod,
    Font,
    FontLicence,
}

pub fn pack_file(path: &str) -> Option<PackFile> {
    match path {
        "language.json" => return Some(PackFile::Meta),
        "game.json" => return Some(PackFile::Game),
        "launcher.json" => return Some(PackFile::Launcher),
        _ => {}
    }
    let (folder, name) = path.split_once('/')?;
    if !is_plain_name(name) {
        return None;
    }
    let (stem, ext) = name.rsplit_once('.')?;
    // One extension only: "x.lua.json" is somebody trying something.
    if stem.is_empty() || (folder == "fonts" && stem.contains('.')) {
        return None;
    }
    match (folder, ext) {
        ("mods", "json") => Some(PackFile::Mod),
        ("fonts", "ttf" | "otf") => Some(PackFile::Font),
        ("fonts", "txt") => Some(PackFile::FontLicence),
        _ => None,
    }
}

/// The files of the pack in `dir`, or why it is not one. Every file has to be one a pack may
/// hold; links are refused.
fn list_files(dir: &Path) -> Result<Vec<(String, PackFile, PathBuf)>, String> {
    let mut out = Vec::new();
    for entry in WalkDir::new(dir).min_depth(1).follow_links(false) {
        let entry = entry.map_err(|e| format!("The pack could not be read: {e}"))?;
        let rel = entry
            .path()
            .strip_prefix(dir)
            .map_err(|e| format!("The pack could not be read: {e}"))?
            .to_string_lossy()
            .replace('\\', "/");
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|e| format!("{rel} could not be read: {e}"))?;
        if meta.file_type().is_symlink() || is_reparse_point(&meta) {
            return Err(format!("A language pack can't hold a link ({rel})."));
        }
        if meta.is_dir() {
            if rel != "mods" && rel != "fonts" {
                return Err(not_a_pack_file(&rel));
            }
            continue;
        }
        let kind = pack_file(&rel).ok_or_else(|| not_a_pack_file(&rel))?;
        let limit = if kind == PackFile::Font {
            MAX_FONT_BYTES
        } else {
            MAX_JSON_BYTES
        };
        if meta.len() > limit {
            return Err(format!("{rel} is too big for a language pack."));
        }
        out.push((rel, kind, entry.path().to_path_buf()));
        if out.len() > MAX_FILES {
            return Err("The language pack holds too many files.".into());
        }
    }
    out.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(out)
}

/// The message for a file a pack may not hold.
pub fn not_a_pack_file(path: &str) -> String {
    format!("A language pack holds only texts and fonts, and this one also has \"{path}\". It was not used.")
}

#[cfg(windows)]
fn is_reparse_point(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &fs::Metadata) -> bool {
    false
}

fn read_text(path: &Path, rel: &str) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("{rel} could not be read: {e}"))?;
    let text = String::from_utf8(bytes).map_err(|_| format!("{rel} is not UTF-8."))?;
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

/// Whether `bytes` is a TrueType or OpenType font whose table list stays inside the file.
fn check_font(bytes: &[u8]) -> Result<(), String> {
    let u16_at = |at: usize| -> Option<usize> {
        let b = bytes.get(at..at + 2)?;
        Some(usize::from(u16::from_be_bytes(b.try_into().ok()?)))
    };
    let u32_at = |at: usize| -> Option<usize> {
        let b = bytes.get(at..at + 4)?;
        usize::try_from(u32::from_be_bytes(b.try_into().ok()?)).ok()
    };
    let known = matches!(
        bytes.get(..4),
        Some([0, 1, 0, 0] | [b'O', b'T', b'T', b'O'] | [b't', b'r', b'u', b'e'])
    );
    let tables = u16_at(4).filter(|n| (1..=64).contains(n));
    let (true, Some(tables)) = (known, tables) else {
        return Err("is not a TrueType or OpenType font".into());
    };
    for i in 0..tables {
        let at = 12 + i * 16;
        let end = u32_at(at + 8)
            .zip(u32_at(at + 12))
            .and_then(|(offset, len)| offset.checked_add(len));
        if end.is_none_or(|end| end > bytes.len()) {
            return Err("is a damaged font".into());
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- texts

/// A JSON object's members in the file's order, a repeated key an error.
struct Members<T>(Vec<(String, T)>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Members<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for V<T> {
            type Value = Members<T>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object of texts")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut seen = BTreeSet::new();
                let mut out = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, T>()? {
                    if !seen.insert(key.clone()) {
                        return Err(serde::de::Error::custom(format!("{key:?} is there twice")));
                    }
                    if out.len() >= MAX_ENTRIES {
                        return Err(serde::de::Error::custom("too many texts"));
                    }
                    out.push((key, value));
                }
                Ok(Members(out))
            }
        }
        d.deserialize_map(V(std::marker::PhantomData))
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Value {
    Text(String),
    Places(PlacesValue),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacesValue {
    #[serde(default)]
    text: String,
    #[serde(rename = "in")]
    places: BTreeMap<String, String>,
}

/// The texts of a `game.json` or `mods/<id>.json`. An entry that can't be used is left out and
/// named in `left_out`; a file that isn't an object of texts is an error.
pub fn read_entries(
    json: &str,
    file: &str,
    left_out: &mut Vec<String>,
) -> Result<Vec<Entry>, String> {
    let Members(members) =
        serde_json::from_str::<Members<Value>>(json).map_err(|e| format!("{file}: {e}"))?;
    let mut out = Vec::with_capacity(members.len());
    let mut seen = BTreeSet::new();
    for (key, value) in members {
        let (text, places) = match value {
            Value::Text(t) => (t, BTreeMap::new()),
            Value::Places(p) => (p.text, p.places),
        };
        let clean = |s: &str| s.replace("\r\n", "\n").trim_matches(is_space).to_string();
        let entry = Entry {
            en: clean(&key),
            text: clean(&text),
            places: places
                .into_iter()
                .map(|(file, t)| (file, clean(&t)))
                .filter(|(_, t)| !t.is_empty())
                .collect(),
        };
        // Not translated yet: shown in English.
        if entry.text.is_empty() && entry.places.is_empty() {
            continue;
        }
        let why = check_entry(&entry)
            .err()
            .or_else(|| (!seen.insert(entry.en.clone())).then(|| "is there twice".to_string()));
        match why {
            None => out.push(entry),
            Some(why) => left_out.push(format!("{file}: \"{}\" {why}", short(&entry.en))),
        }
    }
    Ok(out)
}

/// The spaces Lua's `%s` means: the runtime takes them off a text before it looks it up.
fn is_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{b}' | '\u{c}')
}

fn short(s: &str) -> String {
    let line = s.replace('\n', "\\n");
    if line.chars().count() <= 60 {
        return line;
    }
    line.chars().take(57).collect::<String>() + "..."
}

/// A piece of a text with values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Fixed(String),
    /// `{1}`, or `{1#}` for a number.
    Value {
        index: usize,
        number: bool,
    },
}

/// `text` cut at its `{1}` and `{1#}`. Other braces are text.
pub fn pieces(text: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut fixed = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let (before, from) = rest.split_at(open);
        fixed.push_str(before);
        let value = from.find('}').and_then(|close| {
            let inner = from.get(1..close)?;
            let digits = inner.strip_suffix('#').unwrap_or(inner);
            let index = digits
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=20).contains(n) && !digits.starts_with(['0', '+']))?;
            Some((index, inner.len() > digits.len(), close))
        });
        match value {
            Some((index, number, close)) => {
                if !fixed.is_empty() {
                    out.push(Piece::Fixed(std::mem::take(&mut fixed)));
                }
                out.push(Piece::Value { index, number });
                rest = from.get(close + 1..).unwrap_or_default();
            }
            None => {
                fixed.push('{');
                rest = from.get(1..).unwrap_or_default();
            }
        }
    }
    fixed.push_str(rest);
    if !fixed.is_empty() {
        out.push(Piece::Fixed(fixed));
    }
    out
}

fn value_indexes(pieces: &[Piece]) -> Vec<usize> {
    pieces
        .iter()
        .filter_map(|p| match p {
            Piece::Value { index, .. } => Some(*index),
            Piece::Fixed(_) => None,
        })
        .collect()
}

/// Why `entry` can't be used, or Ok.
pub fn check_entry(entry: &Entry) -> Result<(), String> {
    let en = pieces(&entry.en);
    let indexes = value_indexes(&en);
    let letters: usize = en
        .iter()
        .map(|p| match p {
            Piece::Fixed(s) => s.chars().filter(|c| c.is_ascii_alphabetic()).count(),
            Piece::Value { .. } => 0,
        })
        .sum();
    if entry.en.len() > MAX_TEXT_BYTES {
        return Err("is too long".into());
    }
    if letters == 0 {
        return Err("has no letters of its own".into());
    }
    if indexes.iter().enumerate().any(|(i, n)| *n != i + 1) {
        return Err("must number its values {1}, {2} ... in order".into());
    }
    let side_by_side = en
        .windows(2)
        .any(|w| matches!(w, [Piece::Value { .. }, Piece::Value { .. }]));
    if side_by_side {
        return Err("has two values side by side, so nothing tells where one ends".into());
    }
    let any_text = en
        .iter()
        .any(|p| matches!(p, Piece::Value { number: false, .. }));
    // "{1} XP" would take in anything that ends in " XP"; "{1}|{2#} hp" has a mark to go by.
    let marks: usize = en
        .iter()
        .map(|p| match p {
            Piece::Fixed(s) => s.chars().filter(|c| !c.is_whitespace()).count(),
            Piece::Value { .. } => 0,
        })
        .sum();
    if any_text && (letters < 2 || marks < 3) {
        return Err(
            "has too little text of its own beside a value; use {1#} if it is a number".into(),
        );
    }
    let wanted: BTreeSet<usize> = indexes.into_iter().collect();
    for (place, text) in std::iter::once((None, &entry.text))
        .chain(entry.places.iter().map(|(f, t)| (Some(f), t)))
        .filter(|(_, t)| !t.is_empty())
    {
        if let Some(file) = place {
            let plain = !file.is_empty()
                && file.len() <= 60
                && file.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
            if !plain {
                return Err(format!(
                    "names the file {file:?}; give its name without .lua"
                ));
            }
            if !wanted.is_empty() {
                return Err("has values, so it can't have another text by file".into());
            }
        }
        if text.len() > (entry.en.len() * 6 + 300).min(MAX_TEXT_BYTES) {
            return Err("has a translation far longer than the English".into());
        }
        if let Some(c) = text.chars().find(|c| is_refused(*c)) {
            return Err(format!(
                "has a character that can't be shown (U+{:04X})",
                u32::from(c)
            ));
        }
        let got: BTreeSet<usize> = value_indexes(&pieces(text)).into_iter().collect();
        if got != wanted {
            return Err("needs the same values ({1}, {2} ...) in its translation".into());
        }
    }
    Ok(())
}

/// Control characters but a line break, and the marks that turn text around.
fn is_refused(c: char) -> bool {
    (c.is_control() && c != '\n')
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}')
}

// ---------------------------------------------------------------- the pack

impl Pack {
    /// Reads and checks the pack in `dir`. An error refuses the whole pack.
    pub fn load(dir: &Path) -> Result<Pack, String> {
        let files = list_files(dir)?;
        let mut pack = Pack::default();
        let mut has_meta = false;
        let licences: BTreeSet<String> = files
            .iter()
            .filter(|(_, k, _)| *k == PackFile::FontLicence)
            .filter_map(|(rel, _, _)| rel.strip_suffix(".txt").map(str::to_string))
            .collect();
        for (rel, kind, path) in &files {
            match kind {
                PackFile::Meta => {
                    pack.meta = read_meta(&read_text(path, rel)?)?;
                    has_meta = true;
                }
                PackFile::Game => {
                    pack.game = read_entries(&read_text(path, rel)?, rel, &mut pack.left_out)?;
                }
                PackFile::Mod => {
                    let id = rel
                        .strip_prefix("mods/")
                        .and_then(|n| n.strip_suffix(".json"))
                        .unwrap_or_default()
                        .to_ascii_lowercase();
                    let entries = read_entries(&read_text(path, rel)?, rel, &mut pack.left_out)?;
                    pack.mods.insert(id, entries);
                }
                PackFile::Launcher => {
                    check_launcher(&read_text(path, rel)?)?;
                }
                PackFile::Font => {
                    if pack.fonts.len() >= MAX_FONTS {
                        return Err(format!("A language pack can hold {MAX_FONTS} fonts."));
                    }
                    let stem = rel.rsplit_once('.').map_or(rel.as_str(), |(s, _)| s);
                    if !licences.contains(stem) {
                        return Err(format!("{rel} needs its licence beside it, as {stem}.txt."));
                    }
                    let bytes =
                        fs::read(path).map_err(|e| format!("{rel} could not be read: {e}"))?;
                    check_font(&bytes).map_err(|why| format!("{rel} {why}."))?;
                    pack.fonts.push(Font {
                        name: rel.clone(),
                        bytes,
                    });
                }
                PackFile::FontLicence => {}
            }
        }
        if !has_meta {
            return Err("This is not a language pack: it has no language.json.".into());
        }
        Ok(pack)
    }

    /// Whether the language is written without spaces between words.
    pub fn spaceless(&self) -> bool {
        matches!(self.meta.code.split('-').next(), Some("zh" | "ja"))
    }
}

/// language.json, checked.
pub fn read_meta(json: &str) -> Result<PackMeta, String> {
    let meta: PackMeta = serde_json::from_str(json).map_err(|e| format!("language.json: {e}"))?;
    if meta.format != PACK_FORMAT {
        return Err(format!(
            "This language pack is of format {}, and this QuarterMaster reads format {PACK_FORMAT}. Update QuarterMaster or the pack.",
            meta.format
        ));
    }
    if !is_language_code(&meta.code) || meta.code == "en" {
        return Err(format!(
            "language.json: {:?} is not a language code such as de or zh-Hans.",
            meta.code
        ));
    }
    let texts = [
        &meta.name,
        &meta.english_name,
        &meta.version,
        &meta.game,
        &meta.note,
    ];
    let fine = |s: &String| s.chars().count() <= 300 && !s.chars().any(is_refused);
    if meta.name.trim().is_empty()
        || meta.version.trim().is_empty()
        || meta.authors.len() > 100
        || !texts.into_iter().chain(&meta.authors).all(fine)
    {
        return Err(
            "language.json: a name and a version are needed, and every text must be a short line."
                .into(),
        );
    }
    Ok(meta)
}

#[derive(Deserialize)]
#[serde(untagged)]
enum LauncherText {
    Text(String),
    Plural(BTreeMap<String, String>),
}

/// launcher.json: the launcher's keys, each a text or one text per plural form.
pub fn check_launcher(json: &str) -> Result<(), String> {
    let Members(members) = serde_json::from_str::<Members<LauncherText>>(json)
        .map_err(|e| format!("launcher.json: {e}"))?;
    let bad = |s: &String| s.len() > MAX_TEXT_BYTES || s.chars().any(is_refused);
    for (key, value) in &members {
        let wrong = match value {
            LauncherText::Text(t) => bad(t),
            LauncherText::Plural(forms) => forms.iter().any(|(form, t)| {
                bad(t)
                    || !matches!(
                        form.as_str(),
                        "zero" | "one" | "two" | "few" | "many" | "other"
                    )
            }),
        };
        if wrong {
            return Err(format!("launcher.json: \"{}\" can't be used.", short(key)));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- what the runtime gets

/// The pack as the DLL hands it to the runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ready {
    pub packed: Vec<u8>,
    pub fonts: Vec<Vec<u8>>,
    pub entries: usize,
}

fn put(out: &mut Vec<u8>, s: &str) {
    out.extend_from_slice(s.len().to_string().as_bytes());
    out.push(b':');
    out.extend_from_slice(s.as_bytes());
}

/// Packs the entries for `language_runtime.lua`: length-prefixed strings, so no text can be taken
/// for anything else. `sets` are in the order that counts: for one text, the first wins, and the
/// first set (the game's texts) is not touched by the others.
pub fn pack_entries(meta: &PackMeta, spaceless: bool, sets: &[&[Entry]]) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    put(&mut out, "L");
    put(&mut out, &meta.code);
    put(&mut out, if spaceless { "1" } else { "0" });
    let mut seen = BTreeSet::new();
    // The runtime also finds a text in capitals or with its line breaks gone, so a later set can't
    // take one of the first set's texts written another way either.
    let folded = |en: &str| {
        en.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_uppercase()
    };
    let first: BTreeSet<String> = sets
        .first()
        .into_iter()
        .flat_map(|s| s.iter().map(|e| folded(&e.en)))
        .collect();
    let mut templates = Vec::new();
    let mut count = 0;
    let all = sets
        .iter()
        .enumerate()
        .flat_map(|(n, s)| s.iter().map(move |e| (n, e)));
    for (set, entry) in all {
        let taken = set > 0 && first.contains(&folded(&entry.en));
        if taken || !seen.insert(entry.en.as_str()) {
            continue;
        }
        count += 1;
        let en = pieces(&entry.en);
        if en.iter().any(|p| matches!(p, Piece::Value { .. })) {
            templates.push((entry, en));
            continue;
        }
        if !entry.text.is_empty() {
            put(&mut out, "T");
            put(&mut out, &entry.en);
            put(&mut out, &entry.text);
        }
        for (file, text) in &entry.places {
            put(&mut out, "P");
            put(&mut out, &entry.en);
            put(&mut out, file);
            put(&mut out, text);
        }
    }
    // The template with the most text of its own wins, then the one with more numbers.
    let score = |en: &[Piece]| {
        en.iter().fold((0, 0), |(fixed, numbers), p| match p {
            Piece::Fixed(s) => (fixed + s.chars().count(), numbers),
            Piece::Value { number, .. } => (fixed, numbers + usize::from(*number)),
        })
    };
    templates.sort_by(|(a, x), (b, y)| score(y).cmp(&score(x)).then_with(|| a.en.cmp(&b.en)));
    for (entry, en) in templates {
        put(&mut out, "M");
        let mut kinds = String::new();
        let mut lits = vec![String::new()];
        for p in &en {
            match p {
                Piece::Fixed(s) => {
                    if let Some(last) = lits.last_mut() {
                        last.push_str(s);
                    }
                }
                Piece::Value { number, .. } => {
                    kinds.push(if *number { '#' } else { 'a' });
                    lits.push(String::new());
                }
            }
        }
        put(&mut out, &kinds);
        for l in &lits {
            put(&mut out, l);
        }
        let to = pieces(&entry.text);
        put(&mut out, &to.len().to_string());
        for p in &to {
            match p {
                Piece::Fixed(s) => put(&mut out, &format!("={s}")),
                Piece::Value { index, .. } => put(&mut out, &format!("#{index}")),
            }
        }
    }
    (out, count)
}

/// The staged pack of `mod_dir` made ready for the runtime, with the texts of the loaded mods
/// `mods` (lowercase id and folder), in load order. The game's own texts come first, so a mod
/// can't change them; then, for each mod, its own `languages/<code>.json` and the pack's texts for
/// it.
pub fn ready(
    mod_dir: &Path,
    code: &str,
    mods: &[(String, PathBuf)],
) -> (Option<Ready>, LanguageReport) {
    let mut report = LanguageReport {
        code: code.to_string(),
        ..LanguageReport::default()
    };
    let pack = Pack::load(&mod_dir.join("qm").join(STAGED_DIR)).and_then(|p| {
        if p.meta.code == code {
            Ok(p)
        } else {
            Err(format!(
                "The language is {code}, and the pack is for {}.",
                p.meta.code
            ))
        }
    });
    let mut pack = match pack {
        Ok(p) => p,
        Err(e) => {
            report.error = Some(e);
            return (None, report);
        }
    };
    let mut sets: Vec<Vec<Entry>> = Vec::new();
    let mut left_out = std::mem::take(&mut pack.left_out);
    for (id, base) in mods {
        if let Some(own) = mod_entries(id, base, code, &mut left_out) {
            sets.push(own);
        }
        if let Some(given) = pack.mods.remove(id) {
            sets.push(given);
        }
    }
    let all: Vec<&[Entry]> = std::iter::once(pack.game.as_slice())
        .chain(sets.iter().map(Vec::as_slice))
        .collect();
    let (packed, entries) = pack_entries(&pack.meta, pack.spaceless(), &all);
    report.name = pack.meta.name.clone();
    report.entries = entries;
    let more = left_out.len().saturating_sub(MAX_NAMED);
    left_out.truncate(MAX_NAMED);
    if more > 0 {
        left_out.push(format!("and {more} more"));
    }
    report.left_out = left_out;
    let fonts = pack.fonts.into_iter().map(|f| f.bytes).collect();
    (
        Some(Ready {
            packed,
            fonts,
            entries,
        }),
        report,
    )
}

/// A mod's own translation, `languages/<code>.json` in its folder or zip. A broken one is named and
/// left out; the mod still loads.
fn mod_entries(
    id: &str,
    base: &Path,
    code: &str,
    left_out: &mut Vec<String>,
) -> Option<Vec<Entry>> {
    let name = format!("{id}: languages/{code}.json");
    let too_big = || Err(format!("{name} is too big"));
    let text = if base.is_file() {
        let file = format!("languages/{code}.json");
        match crate::patch::loader::read_zip_mod_file(base, &file)? {
            Ok(t) if t.len() as u64 > MAX_JSON_BYTES => too_big(),
            read => read
                .map(|t| t.trim_start_matches('\u{feff}').to_string())
                .map_err(|e| format!("{name}: {e}")),
        }
    } else {
        let path = base.join("languages").join(format!("{code}.json"));
        if fs::metadata(&path).ok()?.len() > MAX_JSON_BYTES {
            too_big()
        } else {
            read_text(&path, &name)
        }
    };
    match text.and_then(|t| read_entries(&t, &name, left_out)) {
        Ok(entries) => Some(entries),
        Err(e) => {
            left_out.push(e);
            None
        }
    }
}

// ---------------------------------------------------------------- achievements

/// The game's folders and files. LÖVE looks for a file in the save folder before the game's own
/// archive, so one of these there takes the place of the game's.
const GAME_FOLDERS: &[&str] = &[
    "cheevos",
    "fonts",
    "includes",
    "moonshine",
    "music",
    "sounds",
    "splash",
    "sprites",
    "ui",
];

/// Why a run with a language and no mods has Steam achievements off; empty when they stay on.
///
/// The rule is that nothing but QuarterMaster's text runtime and the game's own files runs. No mod
/// is loaded in such a run, whatever the folder holds, so these are the ways left for something
/// else to be in the game.
pub fn achievement_blockers(mod_dir: &Path, save_dirs: &[PathBuf], developer: bool) -> Vec<String> {
    let mut why = Vec::new();
    if developer {
        why.push("Debug mode or the game's developer commands are on.".to_string());
    }
    // The launcher stages only `qm` for a run without mods.
    match fs::read_dir(mod_dir) {
        Ok(entries) => {
            let other = entries
                .filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .find(|n| !n.eq_ignore_ascii_case("qm"));
            if let Some(name) = other {
                why.push(format!("The game's Mods folder holds \"{name}\"."));
            }
        }
        Err(e) => why.push(format!("The game's Mods folder could not be read: {e}")),
    }
    for dir in save_dirs {
        let files = overrides(dir);
        if let Some(file) = files.first() {
            why.push(format!(
                "\"{file}\" in the save folder takes the place of a file of the game."
            ));
        }
    }
    why
}

/// The files in a save folder that LÖVE would load in place of the game's, with `/` separators.
pub fn overrides(save_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for path in fs::read_dir(save_dir)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
    {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if path.is_dir() {
            // An empty folder hides nothing.
            if GAME_FOLDERS.contains(&lower.as_str()) {
                let inside = WalkDir::new(&path).min_depth(1).into_iter();
                out.extend(
                    inside
                        .filter_map(Result::ok)
                        .filter(|e| !e.file_type().is_dir())
                        .filter_map(|e| Some(e.path().strip_prefix(save_dir).ok()?.to_path_buf()))
                        .map(|p| p.to_string_lossy().replace('\\', "/")),
                );
            }
            continue;
        }
        // `require` looks for x.lua and x.dll there too. The game's own saves are named save*.
        let own = lower.starts_with("save") || lower.starts_with("backup");
        if lower.ends_with(".dll") || (lower.ends_with(".lua") && !own) {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// The save folders to look through: `%APPDATA%/<the exe's name>`, as LÖVE names a fused game's,
/// and the game's usual one.
pub fn save_dirs() -> Vec<PathBuf> {
    let Some(data) = crate::appdata_dir() else {
        return Vec::new();
    };
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()));
    let mut names: Vec<String> = exe.into_iter().chain(["mnb".to_string()]).collect();
    names.sort();
    names.dedup();
    names.into_iter().map(|n| data.join(n)).collect()
}

#[cfg(test)]
mod tests;
