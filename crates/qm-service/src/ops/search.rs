//! A text looked for in all of a mod's files, or in the game's own, for QM Engine.

use crate::error::{ErrorKind, QmError, QmResult};
use crate::ops::outline::EngineText;
use crate::service::Service;
use regex::{Regex, RegexBuilder};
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
    /// The text is a pattern (a regular expression); `$1` in what replaces it is its first group.
    pub pattern: bool,
}

/// One line of a file, to replace in there only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineLine {
    pub path: String,
    /// 1-based.
    pub line: u32,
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
        let how = &How::of(ask)?;
        if ask.game {
            if let Some(vanilla) = self.vanilla_files() {
                let mut files: Vec<_> = vanilla
                    .files
                    .iter()
                    .filter(|(p, _)| p.to_ascii_lowercase().ends_with(".lua"))
                    .collect();
                files.sort_by_key(|(p, _)| p.to_lowercase());
                for (path, text) in files {
                    look(path, text, how, &mut out);
                }
            }
        } else {
            for t in self.mod_texts(folder, unsaved, &KINDS)? {
                look(&t.path, &t.text, how, &mut out);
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
        only: Option<&EngineLine>,
    ) -> QmResult<Vec<EngineText>> {
        if ask.text.is_empty() || ask.game {
            return Ok(Vec::new());
        }
        let how = How::of(ask)?;
        let with = &match &how {
            How::Pattern(_) => group_names(with),
            How::Plain(_) => with.to_string(),
        };
        let texts = self.mod_texts(folder, unsaved, &KINDS)?;
        Ok(texts
            .into_iter()
            .filter(|t| only.is_none_or(|o| o.path == t.path))
            .filter_map(|t| {
                let text = replaced(&t.text, &how, with, only.map(|o| o.line as usize));
                (text != t.text).then_some(EngineText { path: t.path, text })
            })
            .collect())
    }
}

/// `$1_mk2` is the first group and `_mk2`; the crate would read a group of that name.
fn group_names(with: &str) -> String {
    match Regex::new(r"\$(\d+)") {
        Ok(n) => n.replace_all(with, "$${$1}").into_owned(),
        Err(_) => with.to_string(),
    }
}

/// A search, ready to run.
enum How<'a> {
    Plain(&'a EngineSearch),
    Pattern(Regex),
}

impl<'a> How<'a> {
    fn of(ask: &'a EngineSearch) -> QmResult<Self> {
        if !ask.pattern {
            return Ok(How::Plain(ask));
        }
        let text = if ask.word {
            format!(r"\b(?:{})\b", ask.text)
        } else {
            ask.text.clone()
        };
        RegexBuilder::new(&text)
            .case_insensitive(!ask.case)
            .build()
            .map(How::Pattern)
            .map_err(|e| {
                let said = e.to_string();
                let last = said.lines().last().unwrap_or_default();
                let why = last.trim_start_matches("error: ");
                QmError::new(
                    ErrorKind::InvalidInput,
                    format!("The pattern can't be read: {why}"),
                )
            })
    }

    /// Where the next hit of a line is from `start` on, in bytes. One of no length is none.
    fn find(&self, line: &str, start: usize) -> Option<(usize, usize)> {
        match self {
            How::Plain(ask) => find_from(line, start, ask),
            How::Pattern(re) => re
                .find_iter(line)
                .find(|m| m.start() >= start && !m.is_empty())
                .map(|m| (m.start(), m.end())),
        }
    }

    fn put(&self, line: &str, with: &str, out: &mut String) {
        if let How::Pattern(re) = self {
            let whole = |c: &regex::Captures| c.get(0).map_or("", |m| m.as_str()).to_string();
            out.push_str(&re.replace_all(line, |c: &regex::Captures| {
                let mut new = String::new();
                if !whole(c).is_empty() {
                    c.expand(with, &mut new);
                }
                new
            }));
            return;
        }
        let mut at = 0;
        while let Some((from, to)) = self.find(line, at) {
            out.push_str(&line[at..from]);
            out.push_str(with);
            at = to;
        }
        out.push_str(&line[at..]);
    }
}

fn replaced(text: &str, how: &How, with: &str, only: Option<usize>) -> String {
    let mut out = String::with_capacity(text.len());
    for (n, line) in text.split_inclusive('\n').enumerate() {
        if only.is_some_and(|o| o != n + 1) {
            out.push_str(line);
            continue;
        }
        // The line's end is no part of it: `$` stands before it.
        let body = line.trim_end_matches(['\r', '\n']);
        how.put(body, with, &mut out);
        out.push_str(&line[body.len()..]);
    }
    out
}

fn look(path: &str, text: &str, how: &How, out: &mut EngineHits) {
    let mut any = false;
    for (n, line) in text.lines().enumerate() {
        let Some((from, to)) = how.find(line, 0) else {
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

/// Where the next hit of a line is from a place on, in bytes.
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
            ..EngineSearch::default()
        };
        let find = |line: &str, a: &EngineSearch| find_from(line, 0, a);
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
            replaced(two, &How::Plain(&ask("ammo", true, true)), "ammoBox", None),
            "ammoBox maxAmmo ammoBox\r\nammoBox"
        );
        let mut by = ask(r"(\w+) = (\d+)$", true, false);
        by.pattern = true;
        assert_eq!(
            replaced(
                "hp = 5\r\nap = 6\r\n",
                &How::of(&by).unwrap(),
                "$1 = ${2}0",
                Some(2)
            ),
            "hp = 5\r\nap = 60\r\n"
        );
        let with = group_names("$1_mk2");
        assert_eq!(
            replaced("hp = 5", &How::of(&by).unwrap(), &with, None),
            "hp_mk2"
        );
        by.text = "(".into();
        assert!(How::of(&by).is_err());
    }
}
