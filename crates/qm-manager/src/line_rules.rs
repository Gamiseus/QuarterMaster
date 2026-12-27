//! The line rules comparison (D51): whether the Phase D line rules (D50 owner-based rungs,
//! D51 implicit anchors) change a profile's game output, and where.
//!
//! The launcher runs it once per simulation, in the background, only for a profile that has
//! not answered the `stacking_v2` notice and whose output the rules can change. The notice
//! shows only when something differs; nothing is written without the user's answer.

use std::collections::{BTreeMap, HashMap};

use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, SiteResolution, StackMode};
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::patch::Patch;
use qm_core::prepare::{simulate_buffer, FileView};
use serde::{Deserialize, Serialize};

use crate::stacks::shared_stacks;

/// What the line rules change in one profile, from the older rules to the newer ones.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LineRulesDiff {
    /// Files whose game text differs.
    pub files: Vec<String>,
    /// Shared lines whose order differs: `<file> line <n> <side> (<where>): <old> -> <new>`.
    pub stacks: Vec<String>,
    /// Patches whose places on another patch's code differ: `<file> <patch>: <old> -> <new>`.
    pub rungs: Vec<String>,
}

impl LineRulesDiff {
    /// Both rules give the same output.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.stacks.is_empty() && self.rungs.is_empty()
    }

    /// The game output differs, so the notice shows (Task 13). Stack and rung changes that
    /// move no text are Review detail only.
    pub fn changes_output(&self) -> bool {
        !self.files.is_empty()
    }
}

/// Whether any patch that runs has a rung (author anchors, a compat rung or a profile anchor
/// fix): the rules change rung resolution in every mode (D50).
pub fn has_rung(table: &PatchTable) -> bool {
    table.patches.iter().any(|(p, _, _)| {
        !p.is_disabled()
            && (!p.extra().rungs.is_empty()
                || matches!(p, Patch::Pattern(x) if !x.anchors.is_empty())
                || matches!(p, Patch::Regex(x) if !x.anchors.is_empty()))
    })
}

/// Whether the comparison runs (D51): the profile has no answer yet, and the rules can change
/// its output (a mode other than Legacy, or a rung). A Legacy profile with no rung never runs
/// it.
pub fn needs_comparison(answer: Option<bool>, table: &PatchTable) -> bool {
    answer.is_none() && (table.stack_mode != StackMode::Legacy || has_rung(table))
}

/// Simulates every file `table` patches under both rules and lists what differs. `table` may
/// carry either value; the result always reads from the older rules to the newer ones.
pub fn compare(
    table: &PatchTable,
    vanilla: &HashMap<String, String>,
    launch: &LaunchConfig,
) -> LineRulesDiff {
    let mut flipped = table.clone();
    flipped.line_rules_v2 = !table.line_rules_v2;
    let (old, new) = if table.line_rules_v2 {
        (&flipped, table)
    } else {
        (table, &flipped)
    };
    let (old_prep, new_prep) = (old.prepare(), new.prepare());
    let mut keys: Vec<&String> = vanilla.keys().filter(|f| table.needs_patching(f)).collect();
    keys.sort();
    let mut out = LineRulesDiff::default();
    for file in keys {
        let Some(src) = vanilla.get(file) else {
            continue;
        };
        let a = simulate_buffer(old, &old_prep, launch, file, src);
        let b = simulate_buffer(new, &new_prep, launch, file, src);
        match (a, b) {
            (Ok((buf_a, a)), Ok((buf_b, b))) => {
                if a.text != b.text {
                    out.files.push(file.clone());
                }
                let sa = stacks_of(file, table.stack_mode, &a, &buf_a);
                let sb = stacks_of(file, table.stack_mode, &b, &buf_b);
                diff_stacks(file, &sa, &sb, &mut out.stacks);
                diff_maps(
                    file,
                    &rungs_of(&a.records),
                    &rungs_of(&b.records),
                    &mut out.rungs,
                );
            }
            (Err(x), Err(y)) if x == y => {}
            _ => out.files.push(file.clone()),
        }
    }
    out
}

/// The shared stacks of one file, keyed by where the line is (the game line it hangs on and
/// the side, or its text, function and side on another patch's code), so the two runs compare
/// even when line numbers move. The value is the shown label (with the line) and the order.
fn stacks_of(
    file: &str,
    mode: StackMode,
    t: &TracedApply,
    buf: &qm_core::prepare::PreparedBuffer,
) -> BTreeMap<String, (String, String)> {
    let view = FileView::new(&t.trace, buf);
    let mut out = BTreeMap::new();
    for s in shared_stacks(file, mode, &t.lines, &t.records, &t.trace.text, &view, buf) {
        let side = match s.side {
            qm_core::patch::linemap::Side::Before => "before",
            qm_core::patch::linemap::Side::After => "after",
        };
        let base = if s.site.context.is_empty() {
            format!("{side} {:?} ({})", s.anchor_text, s.site_label)
        } else {
            format!("{side} {}#{}", s.site.context, s.site.ordinal.unwrap_or(0))
        };
        // The same text twice in one function: number the repeats in file order.
        let mut key = base.clone();
        let mut n = 1;
        while out.contains_key(&key) {
            n += 1;
            key = format!("{base} #{n}");
        }
        let label = format!(
            "line {} {side} {:?} ({})",
            s.file_line, s.anchor_text, s.site_label
        );
        let ids: Vec<&str> = s.blocks.iter().map(|b| b.patch_id.as_str()).collect();
        out.insert(key, (label, ids.join(", ")));
    }
    out
}

/// Lists the stacks whose order differs, labelled as the newer run shows them.
fn diff_stacks(
    file: &str,
    old: &BTreeMap<String, (String, String)>,
    new: &BTreeMap<String, (String, String)>,
    out: &mut Vec<String>,
) {
    let none = String::from("(none)");
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let (o, n) = (old.get(k), new.get(k));
        let a = o.map_or(&none, |x| &x.1);
        let b = n.map_or(&none, |x| &x.1);
        if a != b {
            let label = n.or(o).map_or(k, |x| &x.0);
            out.push(format!("{file} {label}: {a} -> {b}"));
        }
    }
}

/// Per patch with rungs, where each of its places went.
fn rungs_of(records: &[PatchExecutionRecord]) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for r in records {
        let Some(a) = &r.anchoring else { continue };
        let sites: Vec<String> = a.sites.iter().map(site_text).collect();
        out.insert(r.patch_id.clone(), sites.join("; "));
    }
    out
}

fn site_text(s: &SiteResolution) -> String {
    match (s.rung, &s.fallback) {
        (Some(r), _) => format!("place {} by rung {}", s.site + 1, r + 1),
        (None, Some(why)) => format!("place {} on its own line ({why})", s.site + 1),
        (None, None) => format!("place {} on its own line", s.site + 1),
    }
}

fn diff_maps(
    file: &str,
    old: &BTreeMap<String, String>,
    new: &BTreeMap<String, String>,
    out: &mut Vec<String>,
) {
    let none = String::from("(none)");
    let mut keys: Vec<&String> = old.keys().chain(new.keys()).collect();
    keys.sort();
    keys.dedup();
    for k in keys {
        let (a, b) = (old.get(k).unwrap_or(&none), new.get(k).unwrap_or(&none));
        if a != b {
            out.push(format!("{file} {k}: {a} -> {b}"));
        }
    }
}
