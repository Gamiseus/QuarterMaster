//! Golden corpus of the fixture cases.
//!
//! Each case under `tests/fixtures/patching/cases/<case>/` is a Mods folder (`Mods/`, with an
//! optional `Mods/qm/load-order.json`) plus optional `vanilla/` files that replace the shared
//! ones in `patching/vanilla/`. A case may also carry `plan.json`, merged into its plan (see
//! `common/mod.rs`); a case that sets `stacking` there is named `*_deps` or `*_load_order`.
//! All of it is synthetic: invented Lua with the line shapes of the game's files and of
//! real mods.
//!
//! The golden of a case records the table's application order (and the stacking mode when it
//! is not legacy, and `line_rules_v2` when the plan turns the line rules on) and, for every
//! file the table patches:
//! - the SHA-256 of the patched text and each record's (patch_id, status, matched_count) in
//!   order;
//! - `prepared_sha256`: the SHA-256 of what the game gets, the simulation of chunk `@<file>`
//!   (QuarterMaster's own lines, then the patches), with no launch override;
//! - `prepared_record` lines, only when the prepared text's records differ from the ones
//!   above;
//! - `stack <line> <side> <patch ids>` for every stack of more than one block in the prepared
//!   text, top to bottom (1-based lines of the prepared text).
//!
//! Regions are not recorded. Every file must also pass the parity check
//! (`qm_core::patch::parity`), and the DLL's `dll_transform` must equal the simulation on the
//! prepared text, with and without a save identity override.
//!
//! Goldens change only with a labelled output change. To regenerate them:
//!   PowerShell: $env:QM_UPDATE_GOLDENS=1; cargo test -p qm-core --test suite golden::
//!   Bash:       QM_UPDATE_GOLDENS=1 cargo test -p qm-core --test suite golden::
//! To see the patched texts, set QM_GOLDEN_DUMP to a folder; each case writes its files there.

use crate::common;
#[allow(unused_imports)]
use crate::common::{case_names, launch_configs};

use common::{case_dir, fixtures, load_case, load_case_dir};
use qm_core::handshake::{LaunchConfig, PatchExecutionRecord, PatchOutcomeStatus, StackMode};
use qm_core::patch::linemap::Side;
use qm_core::patch::parity::{check_dll_parity, check_parity, Outcome, RecordKey};
use qm_core::patch::table::{PatchTable, TracedApply};
use qm_core::prepare::{simulate_buffer, BUILTIN_MATCH_SKIPPED, MATCHED_QM_STARTUP_CODE};
use qm_core::QM_RUNTIME_FOOTER_PAYLOAD;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

const UPDATE_ENV: &str = "QM_UPDATE_GOLDENS";
const DUMP_ENV: &str = "QM_GOLDEN_DUMP";

fn golden_dir() -> PathBuf {
    fixtures().join("golden")
}

fn updating() -> bool {
    std::env::var(UPDATE_ENV).is_ok_and(|v| v == "1")
}

/// `rel_path -> text` for every file under `dir`, with `/` separators.
fn read_tree(dir: &Path, out: &mut BTreeMap<String, String>) {
    if !dir.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = entry.path().strip_prefix(dir).expect("under dir");
        let rel = rel.to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(entry.path()).expect("read vanilla file");
        out.insert(rel, text);
    }
}

/// The game files of the case in `dir`: the shared ones, overridden by the case's own.
fn vanilla_files_in(dir: &Path) -> BTreeMap<String, String> {
    let mut files = BTreeMap::new();
    read_tree(&fixtures().join("vanilla"), &mut files);
    read_tree(&dir.join("vanilla"), &mut files);
    files
}

fn vanilla_files(case: &str) -> BTreeMap<String, String> {
    vanilla_files_in(&case_dir(case))
}

/// A unit enum's serialized name (`applied`, `after`, `dependencies`).
fn snake_name(v: &impl serde::Serialize) -> String {
    serde_json::to_string(v)
        .expect("enum serializes")
        .trim_matches('"')
        .to_string()
}

fn status_name(s: PatchOutcomeStatus) -> String {
    snake_name(&s)
}

fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

/// The `stack` lines of an apply: every stack of more than one block, by anchor line and
/// side, with its blocks' patch ids top to bottom.
fn stack_lines(t: &TracedApply) -> Vec<String> {
    let map = &t.lines;
    let live: HashMap<u32, usize> = map
        .tags()
        .iter()
        .enumerate()
        .map(|(i, tag)| (tag.uid, i))
        .collect();
    let mut keys: BTreeSet<(usize, bool)> = BTreeSet::new();
    for block in map.blocks() {
        let Some((uid, side)) = map.chain_anchor(block) else {
            continue;
        };
        if let Some(&line) = live.get(&uid) {
            keys.insert((line, side == Side::After));
        }
    }
    let mut out = Vec::new();
    for (line, after) in keys {
        let side = if after { Side::After } else { Side::Before };
        let items = map.chain(line, side);
        if items.len() < 2 {
            continue;
        }
        let ids: Vec<&str> = items
            .iter()
            .map(|item| {
                map.block(item.block)
                    .and_then(|b| t.records.get(b.record as usize))
                    .map_or("<no record>", |r| r.patch_id.as_str())
            })
            .collect();
        out.push(format!(
            "stack {} {} {}",
            line + 1,
            snake_name(&side),
            ids.join(" ")
        ));
    }
    out
}

/// The prepared part of a file's golden: `prepared` is the simulation of the prepared text
/// (`check_dll_parity` with no launch override), `outcome` the unprepared result.
fn render_prepared(
    out: &mut String,
    table: &PatchTable,
    case: &str,
    file: &str,
    vanilla: &str,
    outcome: &Outcome,
    prepared: &Outcome,
) {
    let (text, records) = match prepared {
        Outcome::Patched { text, records } => (text, records),
        Outcome::Aborted(msg) => {
            if !matches!(outcome, Outcome::Aborted(m) if m == msg) {
                let _ = writeln!(out, "  prepared_aborted {msg}");
            }
            return;
        }
    };
    let _ = writeln!(out, "  prepared_sha256 {}", sha256_hex(text));
    let keys: Vec<RecordKey> = records.iter().map(RecordKey::of).collect();
    let same = match outcome {
        Outcome::Patched { records, .. } => records.iter().map(RecordKey::of).eq(keys.clone()),
        Outcome::Aborted(_) => false,
    };
    if !same {
        for k in &keys {
            let _ = writeln!(
                out,
                "  prepared_record {} {} {}",
                k.patch_id,
                status_name(k.status),
                k.matched_count
            );
        }
    }

    let prep = table.prepare();
    let chunk = format!("@{file}");
    let (_, t) = simulate_buffer(table, &prep, &LaunchConfig::default(), &chunk, vanilla)
        .unwrap_or_else(|e| panic!("case {case}, file {file}: simulation of {chunk}: {e}"));
    assert_eq!(
        &t.text, text,
        "case {case}, file {file}: the simulation of {chunk} differs"
    );
    for line in stack_lines(&t) {
        let _ = writeln!(out, "  {line}");
    }
}

/// The golden text of one case. Panics when the entry points disagree.
fn render(case: &str) -> String {
    render_dir(case, &case_dir(case))
}

/// The golden text of the case in `dir`, named `case`.
fn render_dir(case: &str, dir: &Path) -> String {
    let table = load_case_dir(dir);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# Golden: {case}. Regenerate with {UPDATE_ENV}=1 (see golden.rs)."
    );
    if table.stack_mode != StackMode::Legacy {
        let _ = writeln!(out, "stacking {}", snake_name(&table.stack_mode));
    }
    if table.line_rules_v2 {
        let _ = writeln!(out, "line_rules_v2");
    }

    let ordered = table.ordered();
    let _ = writeln!(out, "order");
    for (n, &i) in ordered.order.iter().enumerate() {
        let (patch, prio, _) = &table.patches[i];
        let _ = writeln!(
            out,
            "  {:>2} {} {} prio={}",
            n + 1,
            patch.type_name().to_lowercase(),
            patch.id().unwrap_or("<no id>"),
            prio
        );
    }
    for cycle in &ordered.cycles {
        let _ = writeln!(out, "cycle {}", cycle.join(" -> "));
    }
    for rule in &ordered.overridden_rules {
        let _ = writeln!(out, "overridden {rule}");
    }
    for id in &ordered.unknown_ids {
        let _ = writeln!(out, "unknown_id {id}");
    }

    let files = vanilla_files_in(dir);
    let mut targets: Vec<&String> = table
        .targets
        .iter()
        .filter(|t| !t.is_empty() && !files.contains_key(t.trim_start_matches('@')))
        .collect();
    targets.sort();
    for t in targets {
        let _ = writeln!(out, "target_without_file {t}");
    }

    for (file, text) in &files {
        if !table.needs_patching(file) {
            continue;
        }
        let outcome = check_parity(&table, file, text)
            .unwrap_or_else(|e| panic!("case {case}, file {file}: parity failed: {e}"));
        // The first launch config has no override: its simulation is the prepared golden.
        let mut prepared = None;
        for launch in launch_configs() {
            let sim = check_dll_parity(&table, file, text, &launch)
                .unwrap_or_else(|e| panic!("case {case}, file {file}: DLL parity failed: {e}"));
            prepared.get_or_insert(sim);
        }
        let prepared = prepared.expect("a launch config ran");
        let _ = writeln!(out, "file {file}");
        match &outcome {
            Outcome::Patched { text, records } => {
                if let Some(dir) = std::env::var_os(DUMP_ENV) {
                    let path = PathBuf::from(dir).join(case).join(file);
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let _ = std::fs::write(&path, text);
                }
                let _ = writeln!(out, "  sha256 {}", sha256_hex(text));
                let _ = writeln!(out, "  lines {}", text.lines().count());
                for rec in records {
                    let k = RecordKey::of(rec);
                    let _ = writeln!(
                        out,
                        "  record {} {} {}",
                        k.patch_id,
                        status_name(k.status),
                        k.matched_count
                    );
                }
            }
            Outcome::Aborted(msg) => {
                let _ = writeln!(out, "  aborted {msg}");
            }
        }
        render_prepared(&mut out, &table, case, file, text, &outcome, &prepared);
    }
    out
}

fn diff_summary(expected: &str, actual: &str) -> String {
    let (e, a): (Vec<&str>, Vec<&str>) = (expected.lines().collect(), actual.lines().collect());
    let mut out = String::new();
    let mut shown = 0;
    for i in 0..e.len().max(a.len()) {
        let (el, al) = (e.get(i).copied(), a.get(i).copied());
        if el != al {
            let _ = writeln!(
                out,
                "  line {}:\n    golden: {:?}\n    now:    {:?}",
                i + 1,
                el,
                al
            );
            shown += 1;
            if shown == 20 {
                let _ = writeln!(out, "  ...");
                break;
            }
        }
    }
    out
}

#[test]
fn goldens_match() {
    let update = updating();
    let cases = case_names();
    assert!(!cases.is_empty(), "no golden cases found");
    std::fs::create_dir_all(golden_dir()).expect("create golden dir");

    let mut failures = Vec::new();
    for case in &cases {
        let actual = render(case);
        let path = golden_dir().join(format!("{case}.golden"));
        if update {
            std::fs::write(&path, &actual).expect("write golden");
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(expected) => {
                let expected = expected.replace("\r\n", "\n");
                if expected != actual {
                    failures.push(format!("{case}:\n{}", diff_summary(&expected, &actual)));
                }
            }
            Err(_) => failures.push(format!("{case}: no golden at {}", path.display())),
        }
    }

    // A golden whose case is gone is stale.
    for entry in std::fs::read_dir(golden_dir())
        .expect("read golden dir")
        .flatten()
    {
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(case) = name.strip_suffix(".golden") {
            if !cases.iter().any(|c| c == case) {
                if update {
                    std::fs::remove_file(entry.path()).expect("remove stale golden");
                } else {
                    failures.push(format!("{name}: golden without a case"));
                }
            }
        }
    }

    assert!(
        failures.is_empty(),
        "golden mismatch (a labelled output change regenerates them with {UPDATE_ENV}=1):\n{}",
        failures.join("\n")
    );
}

/// The prepared simulation of `file` in `case`.
fn prepared_run(case: &str, file: &str) -> TracedApply {
    let table = load_case(case);
    let files = vanilla_files(case);
    let prep = table.prepare();
    let (_, t) = simulate_buffer(&table, &prep, &LaunchConfig::default(), file, &files[file])
        .unwrap_or_else(|e| panic!("{case}: {e}"));
    t
}

fn warnings_of<'a>(t: &'a TracedApply, id: &str) -> (&'a PatchExecutionRecord, Vec<&'a str>) {
    let rec = t
        .records
        .iter()
        .find(|r| r.patch_id == id)
        .unwrap_or_else(|| panic!("no record for {id}"));
    (rec, rec.warnings.iter().map(String::as_str).collect())
}

fn skipped(warnings: &[&str]) -> usize {
    warnings
        .iter()
        .filter(|w| w.starts_with(BUILTIN_MATCH_SKIPPED))
        .count()
}

/// On the `builtin_skip` case: QuarterMaster's added lines are never matched, and the
/// line it rewrote in external.lua is an anchor for inserts but never removed or rewritten.
#[test]
fn builtin_lines_are_not_matched() {
    let main = prepared_run("builtin_skip", "main.lua");
    for id in ["skip_mod:on_steam_block", "skip_mod:on_footer"] {
        let (rec, w) = warnings_of(&main, id);
        assert_eq!(rec.status, PatchOutcomeStatus::ZeroMatches, "{id}");
        assert!(skipped(&w) >= 1, "{id}: {w:?}");
    }
    assert!(!main.text.contains("too early") && !main.text.contains("errorhandler = nil"));
    // `end`: only the game's lines, the same 9 as in the file without QuarterMaster's code.
    let (rec, w) = warnings_of(&main, "skip_mod:after_every_end");
    assert_eq!(
        (rec.status, rec.matched_count),
        (PatchOutcomeStatus::Applied, 9)
    );
    assert!(skipped(&w) > 0, "{w:?}");
    assert!(
        main.text.ends_with(QM_RUNTIME_FOOTER_PAYLOAD),
        "the footer is untouched"
    );

    let ext = prepared_run("builtin_skip", "includes/external.lua");
    let defused = "function uploadScoresHelper(handle, scorez) return false end function _disabled_uploadScoresHelper(handle, scorez)";
    assert!(
        ext.text.contains(&format!("-- before upload\n{defused}\n")),
        "{}",
        ext.text
    );
    let (rec, w) = warnings_of(&ext, "skip_mod:regex_upload");
    assert_eq!(rec.status, PatchOutcomeStatus::ZeroMatches);
    assert_eq!(skipped(&w), 1, "{w:?}");
    let (rec, w) = warnings_of(&ext, "skip_mod:at_upload");
    assert_eq!(rec.status, PatchOutcomeStatus::ZeroMatches);
    assert!(
        w.iter()
            .any(|w| w.starts_with(BUILTIN_MATCH_SKIPPED) && w.contains("line 4")),
        "{w:?}"
    );
    let (rec, w) = warnings_of(&ext, "skip_mod:hook_upload");
    assert_eq!(rec.status, PatchOutcomeStatus::Applied);
    assert_eq!(skipped(&w), 0, "{w:?}");
    assert!(
        w.iter().any(|w| w.starts_with(MATCHED_QM_STARTUP_CODE)),
        "{w:?}"
    );
}

/// On the `stack_rule` case: a profile rule puts GDumper's block below Tactical
/// Overhaul's after the directives line in a Legacy profile. Only that block moves; every
/// other block keeps the `directives_stack` order.
#[test]
fn a_stack_rule_moves_a_block_in_legacy() {
    let t = prepared_run("stack_rule", "main.lua");
    let dumper = t
        .records
        .iter()
        .find(|r| r.patch_id == "g_dumper:main_lua:2")
        .expect("g_dumper record");
    assert_eq!(dumper.stack_moves.len(), 1, "{:?}", dumper.stack_moves);
    let m = &dumper.stack_moves[0];
    assert_eq!((m.legacy_slot, m.slot), (0, 1));
    assert_eq!(
        m.reason,
        qm_core::handshake::StackReason::UserRule {
            fix_id: "fx_dumper_below_to".into()
        }
    );
    assert_eq!(dumper.fix_ids, ["fx_dumper_below_to"]);
    assert_eq!(m.below.as_deref(), Some("tactical_overhaul:main_lua:2"));
    assert!(t
        .records
        .iter()
        .filter(|r| r.patch_id != "g_dumper:main_lua:2")
        .all(|r| r.stack_moves.is_empty()));
    let plain = prepared_run("directives_stack", "main.lua");
    let swap = |text: &str| {
        let to = "smart_move = require \"includes/smart_move\"\nmodSettings = modSettings or {}\nlocal _toPrevLoad = loadModSettings\nfunction loadModSettings()\n  if _toPrevLoad then _toPrevLoad() end\nend\n";
        let gd = "gdumper = require \"includes/gdumper\"\n";
        text.replacen(&format!("{gd}{to}"), &format!("{to}{gd}"), 1)
    };
    assert_ne!(plain.text, t.text);
    assert_eq!(
        swap(&plain.text),
        t.text,
        "only the two blocks trade places"
    );
}

/// On the `stack_hint_*` cases: an author's `stack` key acts in every mode. In Legacy,
/// Tactical Overhaul's `first` puts its block right below FirstMod's (which also asked first);
/// in Dependencies it stays below GCore's, a mod it needs. Before the run line, GCore's block
/// never goes below LastMod's (`last`, sticky), and the regex's `last` stops above it too.
#[test]
fn author_stack_hints_place_blocks_in_every_mode() {
    use qm_core::handshake::StackReason;
    use qm_core::patch::stack::StackHint;
    let reason = |t: &TracedApply, id: &str| -> Vec<StackReason> {
        let (rec, _) = warnings_of(t, id);
        rec.stack_moves.iter().map(|m| m.reason.clone()).collect()
    };
    let hint = |hint, of: &str| StackReason::AuthorHint {
        hint,
        of: of.to_string(),
    };
    let body = |t: &TracedApply| -> Vec<String> {
        t.text
            .lines()
            .take_while(|l| !l.starts_with("function"))
            .map(str::to_string)
            .collect()
    };

    let legacy = prepared_run("stack_hint_legacy", "includes/hint.lua");
    assert_eq!(
        body(&legacy),
        [
            "local hooks = {}",
            "hooks.first = true",
            "hooks.to = hooks.gcore",
            "hooks.gcore = true",
            "hooks.last = true",
            "hooks.first_before = true",
            "hooks.gcore_before = true",
            "hooks.to_before = hooks.gcore_before",
            "hooks.last_before = true",
        ]
    );
    assert_eq!(
        reason(&legacy, "tactical_overhaul:hint:1"),
        [hint(StackHint::First, "tactical_overhaul")]
    );
    // GCore has no hint: LastMod's `last` keeps it above LastMod's block.
    assert_eq!(
        reason(&legacy, "gcore:hint:2"),
        [hint(StackHint::Last, "last_mod")]
    );
    assert_eq!(
        reason(&legacy, "first_mod:hint:2"),
        [hint(StackHint::First, "first_mod")]
    );
    assert_eq!(
        reason(&legacy, "tactical_overhaul:hint:2"),
        [hint(StackHint::Last, "tactical_overhaul")]
    );
    // After a line the older order already puts these on top: nothing to report.
    for id in ["first_mod:hint:1", "gcore:hint:1", "last_mod:hint:1"] {
        assert!(reason(&legacy, id).is_empty(), "{id}");
    }

    let deps = prepared_run("stack_hint_deps", "includes/hint.lua");
    let mut want = body(&legacy);
    want.swap(2, 3);
    assert_eq!(body(&deps), want);
    assert_eq!(
        reason(&deps, "tactical_overhaul:hint:1"),
        [StackReason::BelowDependency { of: "gcore".into() }]
    );
    assert_eq!(
        reason(&deps, "tactical_overhaul:hint:2"),
        [hint(StackHint::Last, "tactical_overhaul")]
    );
}
