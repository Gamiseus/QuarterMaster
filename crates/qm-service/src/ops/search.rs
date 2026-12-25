//! A text looked for in all of a mod's files, or in the game's own, for QM Engine.

use crate::error::QmResult;
use crate::ops::outline::EngineText;
use crate::service::Service;
use serde::{Deserialize, Serialize};

/// More than anyone reads through; the rest is only counted.
const MAX_HITS: usize = 1000;
/// A line is cut to about this many characters around what was found.
const MAX_LINE: usize = 160;
/// The mod's files that are read.
const KINDS: [&str; 9] = [
    "toml", "lua", "json", "md", "txt", "glsl", "frag", "vert", "csv",
];

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineSearch {
    pub text: String,
    /// Capitals count.
    pub case: bool,
    /// Not inside a longer word.
    pub word: bool,
    /// In the game's Lua files, not the mod's.
    pub game: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineHit {
    pub path: String,
    /// 1-based, as is the column (in UTF-16 units, as editors count).
    pub line: u32,
    pub column: u32,
    /// The line around the hit: what is before it, the hit, what follows.
    pub before: String,
    pub hit: String,
    pub after: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineHits {
    pub hits: Vec<EngineHit>,
    /// Every line that has it, also those past the list's end.
    pub lines: u32,
    pub files: u32,
}

impl Service {
    /// The lines that have a text, by file.
    pub fn engine_search(
        &self,
        folder: &str,
        unsaved: &[EngineText],
        ask: &EngineSearch,
    ) -> QmResult<EngineHits> {
        let mut out = EngineHits::default();
        if ask.text.is_empty() {
            return Ok(out);
        }
        if ask.game {
            if let Some(vanilla) = self.vanilla_files() {
                let mut files: Vec<_> = vanilla
                    .files
                    .iter()
                    .filter(|(p, _)| p.to_ascii_lowercase().ends_with(".lua"))
                    .collect();
                files.sort_by_key(|(p, _)| p.to_lowercase());
                for (path, text) in files {
                    look(path, text, ask, &mut out);
                }
            }
        } else {
            for t in self.mod_texts(folder, unsaved, &KINDS)? {
                look(&t.path, &t.text, ask, &mut out);
            }
        }
        Ok(out)
    }

    /// The mod's texts that have what is looked for, with something else in its place.
    pub fn engine_replace(
        &self,
        folder: &str,
        unsaved: &[EngineText],
        ask: &EngineSearch,
        with: &str,
    ) -> QmResult<Vec<EngineText>> {
        if ask.text.is_empty() || ask.game {
            return Ok(Vec::new());
        }
        let texts = self.mod_texts(folder, unsaved, &KINDS)?;
        Ok(texts
            .into_iter()
            .filter_map(|t| {
                let text = replaced(&t.text, ask, with);
                (text != t.text).then_some(EngineText { path: t.path, text })
            })
            .collect())
    }
}

fn replaced(text: &str, ask: &EngineSearch, with: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        let mut at = 0;
        while let Some((from, to)) = find_from(line, at, ask) {
            out.push_str(&line[at..from]);
            out.push_str(with);
            at = to;
        }
        out.push_str(&line[at..]);
    }
    out
}

fn look(path: &str, text: &str, ask: &EngineSearch, out: &mut EngineHits) {
    let mut any = false;
    for (n, line) in text.lines().enumerate() {
        let Some((from, to)) = find(line, ask) else {
            continue;
        };
        any = true;
        out.lines += 1;
        if out.hits.len() >= MAX_HITS {
            continue;
        }
        let before = line[..from].trim_start();
        let lead = before.chars().count().saturating_sub(MAX_LINE / 3);
        let mut shown: String = before.chars().skip(lead).collect();
        if lead > 0 {
            shown.insert(0, '\u{2026}');
        }
        out.hits.push(EngineHit {
            path: path.to_string(),
            line: n as u32 + 1,
            column: line[..from].encode_utf16().count() as u32 + 1,
            before: shown,
            hit: line[from..to].to_string(),
            after: line[to..].chars().take(MAX_LINE).collect(),
        });
    }
    out.files += u32::from(any);
}

/// Where the first hit of a line is, in bytes.
fn find(line: &str, ask: &EngineSearch) -> Option<(usize, usize)> {
    find_from(line, 0, ask)
}

/// The same from a place in the line on.
fn find_from(line: &str, start: usize, ask: &EngineSearch) -> Option<(usize, usize)> {
    let want: Vec<char> = ask.text.chars().collect();
    let same = |a: char, b: char| a == b || (!ask.case && a.to_lowercase().eq(b.to_lowercase()));
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let mut last = line[..start].chars().next_back();
    for (from, first) in line[start..].char_indices().map(|(i, c)| (start + i, c)) {
        if same(first, want[0]) && !(ask.word && last.is_some_and(part)) {
            let mut rest = line[from..].char_indices();
            if want
                .iter()
                .all(|w| rest.next().is_some_and(|(_, c)| same(c, *w)))
            {
                let next = rest.next();
                if !(ask.word && next.is_some_and(|(_, c)| part(c))) {
                    return Some((from, next.map_or(line.len(), |(i, _)| from + i)));
                }
            }
        }
        last = Some(first);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_found_by_part_word_and_case() {
        let ask = |text: &str, case, word| EngineSearch {
            text: text.into(),
            case,
            word,
            game: false,
        };
        let line = "  \u{c4}rger = maxAmmo + ammo";
        let hit = |a: &EngineSearch| find(line, a).map(|(from, to)| &line[from..to]);
        assert_eq!(hit(&ask("ammo", false, false)), Some("Ammo"));
        assert_eq!(
            find(line, &ask("ammo", false, true)).map(|x| x.1),
            Some(line.len())
        );
        assert_eq!(hit(&ask("MAXAMMO", true, false)), None);
        assert_eq!(hit(&ask("\u{e4}rger", false, false)), Some("\u{c4}rger"));
        let two = "ammo maxAmmo ammo\r\nammo";
        assert_eq!(
            replaced(two, &ask("ammo", true, true), "ammoBox"),
            "ammoBox maxAmmo ammoBox\r\nammoBox"
        );
    }
}
