#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
//! What a Lua crash points at. The crash handler in the footer (`lib.rs`) collects evidence
//! with `__qm_crash_evidence` (`patch/diag_runtime.lua`): the call stack, the values at the
//! frame that failed, the expressions on its line and where mods' data holds those values.
//! This module reads that evidence and turns it into findings, a hint and the text for the
//! game's crash screen. Nothing here knows about any kind of game content: the same rules hold
//! for any file, any mod data and any error.

use crate::handshake::{CrashFinding, CrashFrame, CrashValue};
use crate::lua_scan::{tokens, Token, TokenKind};

/// The most expressions `line_exprs` returns.
const MAX_EXPRS: usize = 24;
/// The most findings a report keeps.
const MAX_FINDINGS: usize = 6;
/// The most evidence rows read.
const MAX_ROWS: usize = 400;

const KEYWORDS: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "goto", "if", "in",
    "local", "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

/// The variables and index chains on one line of Lua, read-only: `a`, `a.b`, `a.b[c].d`,
/// `_G[x.y]`. A bracket holds a name chain, a number or a plain string; anything else ends the
/// chain. An inner chain is listed on its own too, before the chain that holds it. Calls are
/// never part of a chain (`f(x).y` gives `f` and `x`).
pub fn line_exprs(line: &str) -> Vec<String> {
    let toks: Vec<Token> = tokens(line).into_iter().filter(|t| t.line == 1).collect();
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    // Names a `local` statement declares have no value yet on their own line.
    let mut declaring = false;
    while i < toks.len() && out.len() < MAX_EXPRS {
        match tok(&toks, i, line) {
            "local" => declaring = true,
            "=" | "in" | "function" => declaring = false,
            _ => {}
        }
        let starts = !declaring
            && is_name(&toks, i, line)
            && !prev_is(&toks, i, line, &[".", ":"])
            && !prev_is(&toks, i, line, &["function"])
            && !prev_is(&toks, i, line, &["goto"]);
        if starts {
            if let Some((end, text)) = chain(&toks, i, line, &mut out) {
                push_unique(&mut out, text);
                i = end;
                continue;
            }
        }
        i += 1;
    }
    out.truncate(MAX_EXPRS);
    out
}

fn tok<'a>(toks: &[Token], i: usize, line: &'a str) -> &'a str {
    toks.get(i).map_or("", |t| t.text(line))
}

fn is_name(toks: &[Token], i: usize, line: &str) -> bool {
    toks.get(i).is_some_and(|t| t.kind == TokenKind::Name)
        && !KEYWORDS.contains(&tok(toks, i, line))
}

fn prev_is(toks: &[Token], i: usize, line: &str, any: &[&str]) -> bool {
    i > 0 && any.contains(&tok(toks, i - 1, line))
}

fn push_unique(out: &mut Vec<String>, text: String) {
    if !out.contains(&text) {
        out.push(text);
    }
}

/// The chain starting at name token `i`: the index after it and its text. Inner chains are
/// pushed to `out`.
fn chain(toks: &[Token], i: usize, line: &str, out: &mut Vec<String>) -> Option<(usize, String)> {
    let mut text = tok(toks, i, line).to_string();
    let mut j = i + 1;
    loop {
        match tok(toks, j, line) {
            "." if toks.get(j + 1).is_some_and(|t| t.kind == TokenKind::Name) => {
                text.push('.');
                text.push_str(tok(toks, j + 1, line));
                j += 2;
            }
            "[" => {
                let inner = toks.get(j + 1)?;
                let (after, key) = match inner.kind {
                    TokenKind::Number => (j + 2, inner.text(line).to_string()),
                    TokenKind::String if !inner.text(line).contains('\\') => {
                        (j + 2, inner.text(line).to_string())
                    }
                    TokenKind::Name if is_name(toks, j + 1, line) => {
                        let (end, inner_text) = chain(toks, j + 1, line, out)?;
                        push_unique(out, inner_text.clone());
                        (end, inner_text)
                    }
                    _ => break,
                };
                if tok(toks, after, line) != "]" {
                    break;
                }
                text.push('[');
                text.push_str(&key);
                text.push(']');
                j = after + 1;
            }
            _ => break,
        }
    }
    Some((j, text))
}

/// One frame as the crash handler saw it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawFrame {
    pub crash: bool,
    /// `Lua`, `C`, `main` or `tail`.
    pub what: String,
    /// Lua's chunk source: `@file.lua`, `=[qm <module> "<file>"]`, `=[C]`.
    pub source: String,
    pub line: Option<usize>,
    pub name: Option<String>,
}

impl RawFrame {
    /// The source as a file name: `@` and `=` taken off.
    pub fn file(&self) -> &str {
        self.source
            .strip_prefix('@')
            .or_else(|| self.source.strip_prefix('='))
            .unwrap_or(&self.source)
    }
}

impl RawFrame {
    /// A Lua frame from `source:line` (`QM.Log.where`).
    pub fn at(at: &str) -> Option<RawFrame> {
        let (source, line) = at.rsplit_once(':')?;
        Some(RawFrame {
            what: "Lua".into(),
            source: source.to_string(),
            line: line.parse().ok(),
            ..RawFrame::default()
        })
    }
}

/// The frames a Lua traceback lists (`debug.traceback`), innermost first: for a crash the
/// handler could not read (out of stack, an error raised again, an older footer).
pub fn frames_from_traceback(traceback: &str) -> Vec<RawFrame> {
    let lua = regex::Regex::new(r"^\s+(.+?):(\d+): in (?:function '([^']+)'|.*)$").ok();
    let c = regex::Regex::new(r"^\s+\[C\]: in (?:function '([^']+)'|.*)$").ok();
    let mut out = Vec::new();
    for line in traceback.lines().take(MAX_ROWS) {
        if let Some(cap) = c.as_ref().and_then(|re| re.captures(line)) {
            out.push(RawFrame {
                what: "C".into(),
                source: "=[C]".into(),
                name: cap.get(1).map(|m| m.as_str().to_string()),
                ..RawFrame::default()
            });
        } else if let Some(cap) = lua.as_ref().and_then(|re| re.captures(line)) {
            out.push(RawFrame {
                what: "Lua".into(),
                source: cap.get(1).map_or("", |m| m.as_str()).to_string(),
                line: cap.get(2).and_then(|m| m.as_str().parse().ok()),
                name: cap.get(3).map(|m| m.as_str().to_string()),
                ..RawFrame::default()
            });
        }
    }
    out
}

/// A mod data path holding a value (`P` rows).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DataHit {
    pub value: String,
    pub mod_id: String,
    pub path: String,
}

/// What the crash handler collected (`__qm_crash_evidence`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Evidence {
    pub frames: Vec<RawFrame>,
    pub values: Vec<CrashValue>,
    pub hits: Vec<DataHit>,
    /// Who gave a value to a registering QM function (`O` rows): value, `source:line`, API.
    pub owned: Vec<(String, String, String)>,
    /// No frame matched the error's line.
    pub partial: bool,
}

impl Evidence {
    /// Reads the tab-separated rows: `F crash what source line name`, `V scope name type
    /// value`, `P value mod_id path`, `O value source:line api`, `E partial`. Unknown rows are
    /// skipped.
    pub fn parse(text: &str) -> Self {
        let mut ev = Evidence::default();
        for row in text.lines().take(MAX_ROWS) {
            let cols: Vec<&str> = row.split('\t').collect();
            match cols.as_slice() {
                ["F", crash, what, source, line, name] => ev.frames.push(RawFrame {
                    crash: *crash == "1",
                    what: what.to_string(),
                    source: source.to_string(),
                    line: line.parse().ok().filter(|l: &usize| *l > 0),
                    name: Some(name.to_string()).filter(|n| !n.is_empty()),
                }),
                ["V", scope, name, ty, value] => ev.values.push(CrashValue {
                    expr: name.to_string(),
                    scope: scope.to_string(),
                    value_type: ty.to_string(),
                    value: value.to_string(),
                    from: Vec::new(),
                }),
                ["P", value, mod_id, path] => ev.hits.push(DataHit {
                    value: value.to_string(),
                    mod_id: mod_id.to_string(),
                    path: path.to_string(),
                }),
                ["O", value, at, api] => {
                    ev.owned
                        .push((value.to_string(), at.to_string(), api.to_string()))
                }
                ["E", "partial"] => ev.partial = true,
                _ => {}
            }
        }
        for v in &mut ev.values {
            if v.value_type == "string" {
                v.from = ev
                    .hits
                    .iter()
                    .filter(|h| h.value == v.value)
                    .map(|h| format!("{}: {}", h.mod_id, h.path))
                    .collect();
            }
        }
        ev
    }
}

/// Error shapes and what they usually mean. Only generic Lua and LOVE wording: never game
/// content. The id is stable, for a translated hint later.
const HINTS: &[(&str, &str, &str)] = &[
    (
        "syntax",
        r"expected near|expected \(to close|unexpected symbol|unfinished string|unfinished long|malformed number|near '<eof>'",
        "The Lua file does not compile: something is missing or extra near the line named (a bracket, an `end`, a quote or a comma), so the code in it never runs.",
    ),
    (
        "module_missing",
        r"module '[^']+' not found",
        "A require names a module nothing provides: a misspelt module name, or the mod that has it is not loaded or failed to load.",
    ),
    (
        "stack_overflow",
        "stack overflow",
        "A function kept calling itself until the game ran out of room. Often two wrappers of the same function calling each other.",
    ),
    (
        "memory",
        "not enough memory|out of memory",
        "The game ran out of memory.",
    ),
    (
        "missing_value",
        r"expected, got nil|expected, got no value",
        "A function was given nothing (nil) where it needed a value. Usually a name that points at nothing: misspelt, or never loaded.",
    ),
    (
        "bad_argument",
        r"bad argument #\d+",
        "A function was given a value of the wrong kind.",
    ),
    (
        "call_nil",
        r"attempt to call [^\n]*nil value",
        "Code called a function that does not exist, or not yet: a misspelt name, a module that was not loaded, or code that ran before the function was made.",
    ),
    (
        "index_nil",
        r"attempt to index [^\n]*nil value",
        "Code read a field of something that is not there (nil): a table that was never made, or a key that points at nothing.",
    ),
    (
        "arith_nil",
        "attempt to perform arithmetic on",
        "A calculation was given something that is not a number, often nil: a value that was never set.",
    ),
    (
        "compare",
        "attempt to compare",
        "A comparison was given a value of the wrong kind, often nil: a value that was never set.",
    ),
    (
        "concat",
        "attempt to concatenate",
        "Text was joined with something that is not text or a number, often nil.",
    ),
];

/// The hint for an error message: its id and text.
pub fn hint(message: &str) -> Option<(&'static str, &'static str)> {
    HINTS.iter().find_map(|(id, pattern, text)| {
        regex::Regex::new(pattern)
            .ok()
            .filter(|re| re.is_match(message))
            .map(|_| (*id, *text))
    })
}

/// String values that a lookup on the failing line found nothing for: `t[k]` is nil and `k`
/// is a string. A missing name is the usual cause when bad data reaches working code.
pub fn missing_names(values: &[CrashValue]) -> Vec<String> {
    let mut out = Vec::new();
    for v in values
        .iter()
        .filter(|v| v.scope == "expr" && v.value_type == "nil")
    {
        let Some(open) = last_bracket_open(&v.expr) else {
            continue;
        };
        let Some(key) = v
            .expr
            .get(open + 1..v.expr.len().saturating_sub(1))
            .filter(|_| v.expr.ends_with(']'))
        else {
            continue;
        };
        // The key is a quoted string, or a chain whose value was read.
        let name = if key.starts_with('"') || key.starts_with('\'') {
            key.get(1..key.len().saturating_sub(1)).map(str::to_string)
        } else {
            values
                .iter()
                .find(|k| k.expr == key && k.value_type == "string")
                .map(|k| k.value.clone())
        };
        if let Some(n) = name.filter(|n| !n.is_empty() && !out.contains(n)) {
            out.push(n);
        }
    }
    out
}

/// The `[` that matches a chain's final `]`.
fn last_bracket_open(expr: &str) -> Option<usize> {
    if !expr.ends_with(']') {
        return None;
    }
    let mut depth = 0usize;
    for (i, c) in expr.char_indices().rev() {
        match c {
            ']' => depth += 1,
            '[' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}

/// A frame with its owner worked out (`QuarterMaster::resolve_frame`).
pub type Resolve<'a> = &'a dyn Fn(&RawFrame) -> CrashFrame;

/// Everything findings are made from.
pub struct Inputs<'a> {
    pub message: &'a str,
    /// The patch that wrote the failing line (today's attribution).
    pub line_owner: Option<(String, String, String)>,
    pub frames: &'a [CrashFrame],
    pub values: &'a [CrashValue],
    pub hits: &'a [DataHit],
    /// latest.log's last lines.
    pub recent_log: &'a [String],
    /// The ids of the mods the run loaded.
    pub active_mods: &'a [String],
    /// The frames (by index) of mods that only run the game's own love.update, love.draw or
    /// input inside theirs: on the stack of every failure, whatever caused it.
    pub loop_wraps: &'a [usize],
    /// A mod's name for the texts, by id.
    pub mod_name: &'a dyn Fn(&str) -> String,
}

fn finding(kind: &str, confidence: &str, mod_id: Option<&str>, text: String) -> CrashFinding {
    CrashFinding {
        kind: kind.into(),
        confidence: confidence.into(),
        mod_id: mod_id.map(str::to_string),
        patch_id: None,
        patch_name: None,
        text,
    }
}

/// The findings, strongest first.
pub fn findings(inp: &Inputs) -> Vec<CrashFinding> {
    let mut out: Vec<CrashFinding> = Vec::new();
    if let Some((mod_id, patch_id, patch_name)) = &inp.line_owner {
        out.push(CrashFinding {
            patch_id: Some(patch_id.clone()),
            patch_name: Some(patch_name.clone()),
            ..finding(
                "patch_on_line",
                "high",
                Some(mod_id),
                format!(
                    "The line that failed was written by the patch \"{patch_name}\" of {}.",
                    (inp.mod_name)(mod_id)
                ),
            )
        });
    }

    let crash_at = inp.frames.iter().position(|f| f.crash).unwrap_or(0);
    let owned = |f: &CrashFrame| matches!(f.owner.as_str(), "mod" | "patch") && f.mod_id.is_some();

    // The frame that failed, when a mod's code is running there (or does not compile).
    let syntax = hint(inp.message).is_some_and(|h| h.0 == "syntax");
    if let Some(f) = inp.frames.get(crash_at).filter(|f| f.crash && owned(f)) {
        out.push(frame_finding(
            f,
            "high",
            if syntax {
                "does not compile there"
            } else {
                "was running when it failed"
            },
            inp.mod_name,
        ));
    }

    // Names on the failing line that point at nothing, found in mods' data.
    let missing = missing_names(inp.values);
    for name in &missing {
        for h in inp.hits.iter().filter(|h| &h.value == name) {
            out.push(finding(
                "mod_value",
                "high",
                Some(&h.mod_id),
                format!(
                    "The failing line looked up \"{name}\", which does not exist. {} gives that name in {}.",
                    (inp.mod_name)(&h.mod_id),
                    h.path
                ),
            ));
        }
    }

    // QuarterMaster's own code failed: name it, and the first mod outside it.
    if let Some(f) = inp
        .frames
        .get(crash_at)
        .filter(|f| f.owner == "quartermaster")
    {
        let caller = inp
            .frames
            .iter()
            .enumerate()
            .skip(crash_at + 1)
            .find(|(i, f)| owned(f) && !inp.loop_wraps.contains(i))
            .map(|(_, f)| f);
        let text = match caller {
            Some(c) => format!(
                "QuarterMaster's own code failed ({}), called from {} ({}).",
                f.label,
                c.mod_id
                    .as_deref()
                    .map_or_else(|| "a mod".to_string(), inp.mod_name),
                c.label
            ),
            None => format!(
                "QuarterMaster's own code failed ({}). If no mod is named below, please report it as a QuarterMaster bug.",
                f.label
            ),
        };
        out.push(finding(
            "qm_runtime",
            "medium",
            caller.and_then(|c| c.mod_id.as_deref()),
            text,
        ));
    }

    // A mod's code further up the stack.
    if let Some((_, f)) = inp
        .frames
        .iter()
        .enumerate()
        .skip(crash_at + 1)
        .find(|(i, f)| owned(f) && !inp.loop_wraps.contains(i))
    {
        out.push(frame_finding(
            f,
            "medium",
            "called the code that failed",
            inp.mod_name,
        ));
    }

    // Other values at the failing line that a mod's data holds.
    for v in inp
        .values
        .iter()
        .filter(|v| v.value_type == "string" && !missing.contains(&v.value))
    {
        for h in inp.hits.iter().filter(|h| h.value == v.value) {
            out.push(finding(
                "mod_value",
                "medium",
                Some(&h.mod_id),
                format!(
                    "\"{}\" ({}) was in use when it failed; {} has that value in {}.",
                    v.value,
                    v.expr,
                    (inp.mod_name)(&h.mod_id),
                    h.path
                ),
            ));
        }
    }

    // A warning naming a loaded mod shortly before.
    for line in inp
        .recent_log
        .iter()
        .rev()
        .filter(|l| is_warning(l))
        .take(5)
    {
        if let Some(m) = inp.active_mods.iter().find(|m| names_word(line, m)) {
            out.push(finding(
                "recent_warning",
                "low",
                Some(m),
                format!("Shortly before, the log said: {}", log_text(line)),
            ));
        }
    }

    // One finding per mod and kind, strongest first.
    let mut seen: Vec<(String, Option<String>)> = Vec::new();
    out.retain(|f| {
        let key = (f.kind.clone(), f.mod_id.clone());
        if f.mod_id.is_some() && seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    out.truncate(MAX_FINDINGS);
    out
}

fn frame_finding(
    f: &CrashFrame,
    confidence: &str,
    what: &str,
    mod_name: &dyn Fn(&str) -> String,
) -> CrashFinding {
    let mod_id = f
        .mod_id
        .as_deref()
        .map_or_else(|| "a mod".to_string(), mod_name);
    let whose = match f.owner.as_str() {
        "patch" => format!(
            "{mod_id}'s patch \"{}\"",
            f.patch_id.as_deref().unwrap_or("?")
        ),
        _ => format!("{mod_id}'s code"),
    };
    CrashFinding {
        patch_id: f.patch_id.clone(),
        ..finding(
            "mod_frame",
            confidence,
            f.mod_id.as_deref(),
            format!("{whose} ({}) {what}.", f.label),
        )
    }
}

fn is_warning(line: &str) -> bool {
    line.contains(" WARN ")
        || line.contains(" ERROR ")
        || line.contains("[QM]") && {
            let l = line.to_ascii_lowercase();
            l.contains("warn") || l.contains("fail") || l.contains("error") || l.contains("missing")
        }
}

/// `word` appears in `line` with no name character on either side.
fn names_word(line: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    let name_char = |c: char| c.is_ascii_alphanumeric() || c == '_';
    line.match_indices(word).any(|(at, _)| {
        let before = line.get(..at).and_then(|s| s.chars().last());
        let after = line.get(at + word.len()..).and_then(|s| s.chars().next());
        !before.is_some_and(name_char) && !after.is_some_and(name_char)
    })
}

/// A log line without its time and level.
fn log_text(line: &str) -> &str {
    line.split_once(" - ").map_or(line, |(_, rest)| rest.trim())
}

/// The text for the game's crash screen: a few plain lines, English always.
pub fn summary(
    hint: Option<&str>,
    findings: &[CrashFinding],
    values: &[CrashValue],
    location: Option<&str>,
    report_name: &str,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    if let Some(h) = hint {
        lines.push(format!("What it means: {h}"));
    }
    match findings.first() {
        Some(f) => lines.push(format!("Likely cause ({} confidence): {}", f.confidence, f.text)),
        None => lines.push(match location {
            Some(at) => format!(
                "Nothing ties this crash to a mod. It failed in {at}, which may be where bad content showed up rather than where it came from."
            ),
            None => "Nothing ties this crash to a mod.".to_string(),
        }),
    }
    for f in findings.iter().skip(1).take(2) {
        lines.push(format!("Also: {}", f.text));
    }
    let shown: Vec<String> = values
        .iter()
        .filter(|v| v.scope == "expr" && v.value_type != "function")
        .take(4)
        .map(|v| format!("{} = {}", v.expr, show_value(v)))
        .collect();
    if !shown.is_empty() {
        lines.push(format!("Values: {}", shown.join("; ")));
    }
    lines.push(format!("Report: Mods/qm/log/crashes/{report_name}.json"));
    lines.join("\n")
}

fn show_value(v: &CrashValue) -> String {
    match v.value_type.as_str() {
        "string" => format!("\"{}\"", v.value),
        "nil" => "nil".into(),
        "number" | "boolean" => v.value.clone(),
        t if v.value.is_empty() => format!("({t})"),
        t => format!("({t} {})", v.value),
    }
}
