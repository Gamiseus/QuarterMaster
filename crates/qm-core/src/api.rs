//! QuarterMaster's Lua functions with what they do, as the runtimes' own comments have it: an
//! entry starts with `--   QM.<Table>.<function>(<arguments>)` and goes on over the lines below it.
use serde::{Deserialize, Serialize};

const DOCS: &str = include_str!(concat!(env!("OUT_DIR"), "/api_docs.txt"));

/// One of QuarterMaster's Lua functions.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiFunction {
    /// `QM.Waves.spawn`.
    pub name: String,
    /// `(entry[, x, y])`.
    pub args: String,
    pub about: String,
}

/// The entries as whole texts, each on one line.
fn entries(docs: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut open = false;
    for line in docs.lines() {
        let text = line.trim_start_matches('-');
        let words = text.trim();
        let indent = text.len() - text.trim_start().len();
        if indent >= 2 && words.starts_with("QM.") {
            out.push(words.to_string());
            open = true;
        } else if open && indent > 3 && !words.is_empty() {
            if let Some(last) = out.last_mut() {
                last.push(' ');
                last.push_str(words);
            }
        } else {
            open = false;
        }
    }
    out
}

/// A name and its arguments at the start of `text`, and what follows.
fn call(text: &str) -> Option<(&str, &str, &str)> {
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
        .unwrap_or(text.len());
    let (name, rest) = text.split_at_checked(end)?;
    if name.is_empty() || !rest.starts_with('(') {
        return None;
    }
    let mut depth = 0i32;
    for (i, c) in rest.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            let (args, after) = rest.split_at_checked(i + 1)?;
            return Some((name, args, after));
        }
    }
    None
}

fn parse(docs: &str) -> Vec<ApiFunction> {
    let mut out: Vec<ApiFunction> = Vec::new();
    let mut add = |name: &str, args: &str, about: &str| {
        let plain = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !out.iter().any(|f| f.name == name) {
            out.push(ApiFunction {
                name: name.to_string(),
                args: plain(args),
                about: plain(about),
            });
        }
    };
    for text in entries(docs) {
        // The functions named together at the start: "QM.AI.sees(who, target), sight_of(who)".
        let mut table = String::new();
        let mut together: Vec<(String, String)> = Vec::new();
        let mut rest = text.as_str();
        while let Some((name, args, after)) = call(rest) {
            match name.rsplit_once('.') {
                Some((t, _)) if t.starts_with("QM.") => table = t.to_string(),
                Some(_) => break,
                None if table.is_empty() => break,
                None => {}
            }
            let own = name.rsplit('.').next().unwrap_or(name);
            together.push((format!("{table}.{own}"), args.to_string()));
            rest = after;
            match after
                .strip_prefix(", ")
                .or_else(|| after.strip_prefix("; "))
            {
                Some(next) if call(next).is_some() => rest = next,
                _ => break,
            }
        }
        for (name, args) in &together {
            add(name, args, rest);
        }
        // Others are named on the way, each with its own words after it.
        let mut left = rest;
        while let Some(i) = left.find("QM.") {
            left = left.get(i..).unwrap_or_default();
            match call(left) {
                Some((name, args, after)) if name.matches('.').count() == 2 => {
                    let own = after.split("QM.").next().unwrap_or(after);
                    add(name, args, own);
                    left = after;
                }
                _ => left = left.get(3..).unwrap_or_default(),
            }
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Every function a runtime describes, by name.
pub fn functions() -> &'static [ApiFunction] {
    static ALL: std::sync::OnceLock<Vec<ApiFunction>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| parse(DOCS))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_goes_on_and_names_several() {
        let got = parse(
            "-- QuarterMaster: things (QM.T)\n--   QM.T.a(x[, { y = f(1) }])  does\n--                    much\n--   QM.T.b(who), c()  both; QM.T.d(z) ends it\n-- A paragraph with QM.T.no(1).\n",
        );
        let of = |n: &str| {
            let f = got.iter().find(|f| f.name == n).unwrap();
            (f.args.as_str(), f.about.as_str())
        };
        assert_eq!(of("QM.T.a"), ("(x[, { y = f(1) }])", "does much"));
        assert_eq!(of("QM.T.c"), ("()", "both; QM.T.d(z) ends it"));
        assert_eq!(of("QM.T.d"), ("(z)", "ends it"));
        assert_eq!(got.len(), 4);
        // The real ones: a table lost to a new way of writing them would leave far fewer.
        assert!(functions().len() > 200, "{}", functions().len());
    }
}
