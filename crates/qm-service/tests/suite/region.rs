//! Region options, the picker's region mode and Anchor fixes through the service.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::idle;
use qm_core::handshake::PatchOutcomeStatus;
use qm_core::patch::anchor::Rung;
use qm_core::patch::InsertPosition;
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{
    ErrorKind, FixChangeDraft, FixDraft, FixStatus, Loadable, PreviewChanges, RegionOptions,
    RegionRef, Service,
};
use std::sync::Arc;

const MAIN: &str =
    "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nfunction f()\n  x()\n  y()\n  z()\nend\n";

struct Ctx {
    _fx: support::Fixture,
    svc: Service,
}

/// A qm.toml with one pattern patch (no indent matching).
fn toml(id: &str, pattern: &str, position: &str, payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = {id:?}\ntarget = \"main.lua\"\npattern = {pattern:?}\nposition = {position:?}\nmatch_indent = false\npayload = {payload:?}\n"
    )
}

/// `mods` as (id, name, load priority, qm.toml), all enabled, on `main` as the game's main.lua.
/// Every cache is warm.
fn world(main: &str, mods: &[(&str, &str, i32, String)]) -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", main), ("conf.lua", "t.console = false\n")]);
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    for (id, name, prio, qm) in mods {
        let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
        std::fs::create_dir_all(&dir).unwrap();
        let json =
            serde_json::json!({"id": id, "name": name, "version": "1.0.0", "load_priority": prio});
        std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
        std::fs::write(dir.join("qm.toml"), qm).unwrap();
        fx.paths.import_mod_from_path(&dir, None, false).unwrap();
    }
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = mods.iter().map(|m| m.0.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    idle(&svc);
    Ctx { _fx: fx, svc }
}

fn text(c: &Ctx) -> String {
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    report.traces["main.lua"].text.clone()
}

fn conflict_ids(c: &Ctx) -> Vec<String> {
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    report.conflicts.iter().map(|x| x.id.clone()).collect()
}

fn options(c: &Ctx, patch: &str) -> RegionOptions {
    c.svc.region_options("main.lua", patch, None).unwrap()
}

const A: &str = "amod:main_lua:1";
const B: &str = "bmod:main_lua:1";

/// B rewrites both lines of A's window and writes A's anchor line back.
fn reemitted() -> Ctx {
    world(
        MAIN,
        &[
            (
                "bmod",
                "Bee",
                10,
                toml(B, "x()\ny()", "at", "  x2()\n  y()"),
            ),
            ("amod", "Ay", 20, toml(A, "x()\ny()", "after", "  a()")),
        ],
    )
}

/// Reemitted: one suggested option, previewed and passing; it puts the code back next to B's
/// copy of the line, and the patch's conflict goes.
#[test]
fn region_options_reemitted() {
    let c = reemitted();
    let conflict = format!("broken-anchor:main.lua:{A}");
    assert!(
        conflict_ids(&c).contains(&conflict),
        "{:?}",
        conflict_ids(&c)
    );
    let r = options(&c, A);
    assert_eq!(r.consumer.as_ref().unwrap().patch_id, B);
    assert!(!r.a_is_at && !r.move_by_copy);
    assert_eq!(r.b_patch_id.as_deref(), Some(B));
    assert_eq!(r.options.len(), 1, "{:?}", r.options);
    let o = &r.options[0];
    assert_eq!(o.kind, "reemitted");
    assert_eq!(o.label, "Keep it next to Bee's copy of that line");
    assert!(o.suggested && o.placement_ok, "{:?}", o.placement_reason);
    let draft = o.draft.clone().unwrap();
    assert_eq!(draft.source, FixSource::Resolver);
    assert_eq!(draft.option_key.as_deref(), Some(o.key.as_str()));

    // B's place for the picker: its two lines, who wrote them, nothing else.
    assert_eq!(r.sites.len(), 1);
    let s = &r.sites[0];
    assert_eq!(
        (s.first_line, s.last_line, s.function.as_str()),
        (4, 5, "f")
    );
    let kinds: Vec<&str> = s
        .lines
        .iter()
        .map(|l| l.origin.as_ref().unwrap().kind.as_str())
        .collect();
    assert_eq!(kinds, ["inserted", "kept"]);
    assert!(s.lines.iter().all(|l| l.matches_in_region == Some(1)));
    assert!(s.edge_start.allowed && s.edge_end.allowed);
    // The other patch's own place: one.
    assert_eq!(r.a_sites.len(), 1);
    assert_eq!(r.a_sites[0].line, 4);

    c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    assert_eq!(
        text(&c),
        "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nfunction f()\n  x2()\n  y()\n  a()\n  z()\nend\n"
    );
    assert!(!conflict_ids(&c).contains(&conflict));
    let Loadable::Ready(diff) = c.svc.file_diff_get("main.lua").unwrap() else {
        panic!("not ready")
    };
    let rec = diff
        .result
        .records
        .iter()
        .find(|r| r.patch_id == A)
        .unwrap();
    assert_eq!(rec.status, PatchOutcomeStatus::Applied);
    let site = &rec.anchoring.as_ref().unwrap().sites[0];
    assert_eq!(site.anchored_on.as_deref(), Some(B));
    assert_eq!(site.vanilla_line, Some(4), "the file's own line");
}

/// The preview of an Anchor draft is the game the saved fix gives.
#[test]
fn preview_fixes_add_matches_saved_output() {
    let c = reemitted();
    let draft = options(&c, A).options[0].draft.clone().unwrap();
    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft.clone()],
            focus_file: Some("main.lua".into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(r.resolved, [format!("broken-anchor:main.lua:{A}")]);
    assert!(
        r.impact.fallbacks_new.is_empty(),
        "{:?}",
        r.impact.fallbacks_new
    );
    let preview = r.file.unwrap().attributed_lines;
    c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    let report = qm_service::testing::simulation_report(&c.svc).unwrap();
    let saved = &report
        .files_touched
        .iter()
        .find(|f| f.target_file == "main.lua")
        .unwrap()
        .attributed_lines;
    assert_eq!(
        serde_json::to_value(&preview).unwrap(),
        serde_json::to_value(saved).unwrap()
    );
    let joined: Vec<&str> = preview.iter().map(|l| l.text.as_str()).collect();
    assert_eq!(joined.join("\n") + "\n", text(&c));
}

/// A change that makes an anchored patch use its own line again resolves nothing, and the
/// preview says which fix would change status.
#[test]
fn preview_reports_fallbacks_and_fix_status_changes() {
    let c = world(
        MAIN,
        &[
            (
                "bmod",
                "Bee",
                10,
                toml(B, "x()\ny()", "at", "  x2()\n  y()"),
            ),
            ("amod", "Ay", 20, toml(A, "x()\ny()", "after", "  a()")),
            // Anchored on the line B rewrites: broken while B is on.
            (
                "cmod",
                "Cee",
                30,
                toml("cmod:main_lua:1", "x()", "before", "  c()"),
            ),
        ],
    );
    let draft = options(&c, A).options[0].draft.clone().unwrap();
    let fix = c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    assert_eq!(fix.status, FixStatus::Active);
    let c_conflict = "broken-anchor:main.lua:cmod:main_lua:1".to_string();
    assert!(conflict_ids(&c).contains(&c_conflict));

    let r = c
        .svc
        .simulation_preview(PreviewChanges {
            disable: vec![B.into()],
            ..Default::default()
        })
        .unwrap();
    // Turning B off fixes C but A falls back to its own line: nothing counts as resolved.
    assert!(!r.conflicts.iter().any(|x| x.id == c_conflict));
    assert!(r.resolved.is_empty(), "{:?}", r.resolved);
    let f = &r.impact.fallbacks_new;
    assert_eq!(f.len(), 1, "{f:?}");
    assert_eq!((f[0].patch_id.as_str(), f[0].site_line), (A, 4));
    assert!(f[0].reason.contains("turned off"), "{}", f[0].reason);
    // The anchor fix falls back; the Disable the change adds is new.
    let s = &r.impact.fix_status_changes;
    assert_eq!(s.len(), 2, "{s:?}");
    let anchor = s.iter().find(|x| x.fix_id == fix.id).unwrap();
    assert_eq!(anchor.before, Some(FixStatus::Active));
    assert!(
        matches!(anchor.after, Some(FixStatus::FellBack { sites: 1, .. })),
        "{:?}",
        anchor.after
    );
    let added = s.iter().find(|x| x.fix_id != fix.id).unwrap();
    assert_eq!(
        (&added.before, &added.after),
        (&None, &Some(FixStatus::Active))
    );

    // And back: the fallback is fixed when B is on again.
    let back = c
        .svc
        .simulation_preview(PreviewChanges {
            enable: vec![B.into()],
            ..Default::default()
        })
        .unwrap();
    assert!(back.impact.fallbacks_new.is_empty() && back.impact.fallbacks_fixed.is_empty());
}

/// Rewritten1to1: follow B's new line, with the old and new text side by side.
#[test]
fn region_options_rewritten() {
    let c = world(
        MAIN,
        &[
            ("bmod", "Bee", 10, toml(B, "y()", "at", "  y2()")),
            ("amod", "Ay", 20, toml(A, "y()", "before", "  a()")),
        ],
    );
    let r = options(&c, A);
    assert_eq!(r.options.len(), 1);
    let o = &r.options[0];
    assert_eq!(
        (o.kind.as_str(), o.label.as_str()),
        ("rewritten_1to1", "Follow Bee's new version of that line")
    );
    assert!(!o.suggested && o.placement_ok, "{:?}", o.placement_reason);
    assert_eq!(
        (o.old_text.as_deref(), o.new_text.as_deref()),
        (Some("y()"), Some("y2()"))
    );
}

/// ReplacedByBlock: both edges previewed and allowed, and the picker (no draft).
#[test]
fn region_options_replaced_by_block() {
    let c = world(
        MAIN,
        &[
            (
                "bmod",
                "Bee",
                10,
                toml(B, "y()", "at", "  if ok then\n    y2()\n  end"),
            ),
            ("amod", "Ay", 20, toml(A, "y()", "after", "  a()")),
        ],
    );
    let r = options(&c, A);
    let seen: Vec<(&str, bool, bool)> = r
        .options
        .iter()
        .map(|o| (o.label.as_str(), o.placement_ok, o.draft.is_some()))
        .collect();
    assert_eq!(
        seen,
        [
            ("Put it after Bee's change", true, true),
            ("Put it before Bee's change", true, true),
            ("Pick a line inside Bee's change...", true, false),
        ],
        "{:?}",
        r.options
    );
    assert!(r.options.iter().all(|o| o.kind == "replaced_by_block"));
}

/// A change that leaves an `if` open: its edges are greyed with when the code would run, and
/// no preview is needed to say so.
#[test]
fn region_options_grey_edges_inside_an_open_block() {
    let main = "gameVersion = \"0.5.3b\"\nfunction f()\n  x()\n  y()\n  z()\n  end\nend\n";
    let c = world(
        main,
        &[
            (
                "bmod",
                "Bee",
                10,
                toml(B, "y()", "at", "  y2()\n  if(spamTimer <= 0) then"),
            ),
            ("amod", "Ay", 20, toml(A, "y()", "after", "  a()")),
        ],
    );
    let r = options(&c, A);
    let end = r
        .options
        .iter()
        .find(|o| o.label == "Put it after Bee's change")
        .unwrap();
    assert!(!end.placement_ok);
    assert_eq!(
        end.placement_reason.as_deref(),
        Some("would run only when spamTimer <= 0")
    );
    let start = r
        .options
        .iter()
        .find(|o| o.label == "Put it before Bee's change")
        .unwrap();
    assert!(!start.placement_ok && start.placement_reason.is_some());
    assert!(!r.sites[0].edge_end.allowed);
}

/// Split where the victim is the asked patch (the anchored patch runs first): the option is a rung for
/// the splitter on the victim's copy of the line; applied, both patches apply.
#[test]
fn region_options_split_moves_the_splitter() {
    let main = "gameVersion = \"0.5.3b\"\nfunction f()\n  p.tx = p.x\n  p.ty = p.y\n  if(spamTimer <= 0) then\n    cue()\n  end\nend\n";
    let g = "gcore:main_lua:16";
    let c = world(
        main,
        &[
            (
                "to",
                "Tactical Overhaul",
                20,
                toml("to:main_lua:6", "p.ty = p.y", "after", "  p.timer = 180"),
            ),
            (
                "gcore",
                "GCore",
                100,
                toml(
                    g,
                    "p.tx = p.x\np.ty = p.y\nif(spamTimer <= 0) then",
                    "at",
                    "  p.tx = p.x\n  p.ty = p.y\n  clear(p)\n  if(spamTimer <= 0) then",
                ),
            ),
        ],
    );
    let r = options(&c, g);
    assert!(r.a_is_at && r.move_by_copy);
    assert_eq!(r.options.len(), 2, "{:?}", r.options);
    // First: run GCore as separate edits, previewed and passing.
    let e = &r.options[0];
    assert_eq!(e.kind, "split");
    assert!(e.placement_ok, "{:?}", e.placement_reason);
    assert!(
        matches!(&e.draft, Some(FixDraft { change: FixChangeDraft::ApplyAs { patch_id, .. }, .. }) if patch_id == g),
        "{:?}",
        e.draft
    );
    let o = &r.options[1];
    assert_eq!(o.kind, "split");
    assert!(o.placement_ok, "{:?}", o.placement_reason);
    let Some(FixDraft {
        change: FixChangeDraft::Anchor {
            patch_id, anchors, ..
        },
        ..
    }) = &o.draft
    else {
        panic!("{:?}", o.draft)
    };
    assert_eq!(patch_id, "to:main_lua:6");
    assert_eq!(anchors[0].within.as_deref(), Some(g));
    c.svc.fix_create(o.draft.clone().unwrap()).unwrap();
    idle(&c.svc);
    assert!(
        text(&c).contains("  p.ty = p.y\n  p.timer = 180\n  clear(p)\n"),
        "{}",
        text(&c)
    );
}

fn text_rung(patch: &str, line: &str, sites: Vec<qm_core::patch::anchor::SiteKey>) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::Anchor {
            patch_id: patch.into(),
            anchors: vec![Rung {
                pattern: Some(line.into()),
                exact: true,
                position: Some(InsertPosition::After),
                ..Rung::default()
            }],
            sites,
        },
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

/// "Move to another line" on a pattern patch is a Text rung on the live patch. A patch
/// with two places must say which one moves.
#[test]
fn text_rung_moves_a_pattern_patch() {
    let main = "gameVersion = \"0.5.3b\"\nmark()\nfunction f()\n  mark()\n  z()\nend\n";
    let c = world(
        main,
        &[("amod", "Ay", 20, toml(A, "mark()", "after", "-- a"))],
    );
    let err = c
        .svc
        .fix_create(text_rung(A, "z()", Vec::new()))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(err.message, format!("Pick which of {A}'s places to move."));

    let r = options(&c, A);
    assert_eq!(r.a_sites.iter().map(|s| s.line).collect::<Vec<_>>(), [2, 4]);
    let draft = text_rung(A, "z()", vec![r.a_sites[1].key.clone()]);
    let preview = c
        .svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![draft.clone()],
            focus_file: Some("main.lua".into()),
            ..Default::default()
        })
        .unwrap();
    let f = c.svc.fix_create(draft).unwrap();
    assert_eq!(f.kind, "anchor");
    assert_eq!(f.label, format!("Move {A} to another line"));
    idle(&c.svc);
    let want = "gameVersion = \"0.5.3b\"\nmark()\n-- a\nfunction f()\n  mark()\n  z()\n-- a\nend\n";
    assert_eq!(text(&c), want);
    let shown: Vec<&str> = preview
        .file
        .as_ref()
        .unwrap()
        .attributed_lines
        .iter()
        .map(|l| l.text.as_str())
        .collect();
    assert_eq!(shown.join("\n") + "\n", want);
}

/// An `at` patch cannot get a rung; "Move to another line" still makes an adjusted copy.
#[test]
fn at_patch_keeps_the_adjusted_copy() {
    let c = world(
        MAIN,
        &[
            ("bmod", "Bee", 10, toml(B, "y()", "at", "  y2()")),
            ("amod", "Ay", 20, toml(A, "y()", "at", "  y3()")),
        ],
    );
    let r = options(&c, A);
    assert!(r.a_is_at && r.move_by_copy);
    assert!(r.options.is_empty(), "{:?}", r.options);
    let err = c
        .svc
        .fix_create(text_rung(A, "z()", Vec::new()))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(err.message.contains("adjusted copy"), "{}", err.message);
    let glue = c
        .svc
        .glue_patch_create(A, "z()", InsertPosition::At)
        .unwrap();
    assert_eq!(glue.replaces_patch_id.as_deref(), Some(A));
    idle(&c.svc);
    assert!(text(&c).contains("  y2()\n  y3()\nend\n"), "{}", text(&c));
}

/// Rungs the engine never uses are refused.
#[test]
fn bad_rungs_are_refused() {
    let c = reemitted();
    let mut at = text_rung(A, "z()", Vec::new());
    if let FixChangeDraft::Anchor { anchors, .. } = &mut at.change {
        anchors[0].position = Some(InsertPosition::At);
    }
    assert_eq!(
        c.svc.fix_create(at).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    let mut star = text_rung(A, "z()", Vec::new());
    if let FixChangeDraft::Anchor { anchors, .. } = &mut star.change {
        anchors[0].within = Some("bmod:*".into());
    }
    assert_eq!(
        c.svc.fix_create(star).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

/// The picker's region mode lists one place of another patch's change, with who wrote each
/// line and the text before `[vars]` values are filled in.
#[test]
fn anchor_candidates_in_region_mode() {
    let mut qm = toml(B, "y()", "after", "  speed = {{qm:speed}}");
    qm.push_str("\n[vars]\nspeed = \"5\"\n");
    let c = world(MAIN, &[("bmod", "Bee", 10, qm)]);
    let got = c
        .svc
        .anchor_candidates(
            "main.lua",
            0,
            0,
            Some(RegionRef {
                patch_id: B.into(),
                site: 0,
            }),
        )
        .unwrap();
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].line, 6);
    assert_eq!(got[0].text, "  speed = 5");
    assert_eq!(got[0].raw_text, "  speed = {{qm:speed}}");
    assert_eq!(got[0].matches_in_region, Some(1));
    assert_eq!(got[0].matches_in_file, 1);
    let o = got[0].origin.as_ref().unwrap();
    assert_eq!(
        (o.kind.as_str(), o.patch_id.as_str(), o.mod_id.as_str()),
        ("inserted", B, "bmod")
    );

    // Without a region: the lines around, the game's own lines with no origin.
    let near = c.svc.anchor_candidates("main.lua", 5, 1, None).unwrap();
    let seen: Vec<(u32, bool)> = near.iter().map(|a| (a.line, a.origin.is_some())).collect();
    assert_eq!(seen, [(4, false), (5, false), (6, true)]);
    assert_eq!(near[2].raw_text, "  speed = {{qm:speed}}");
    let err = c
        .svc
        .anchor_candidates(
            "main.lua",
            0,
            0,
            Some(RegionRef {
                patch_id: B.into(),
                site: 3,
            }),
        )
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

/// A qm.toml with one regex patch.
fn regex_toml(id: &str, pattern: &str, position: &str, payload: &str) -> String {
    format!(
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.regex]\nid = {id:?}\ntarget = \"main.lua\"\npattern = {pattern:?}\nposition = {position:?}\npayload = {payload:?}\n"
    )
}

fn anchor_draft(patch: &str, rung: Rung, sites: Vec<qm_core::patch::anchor::SiteKey>) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::Anchor {
            patch_id: patch.into(),
            anchors: vec![rung],
            sites,
        },
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

/// A regex patch takes Anchor fixes. Its places are its matches; a text rung moves one
/// to a line where it matches; an edge needs a payload that reads no match, and a rung cannot
/// change the regex's position.
#[test]
fn a_regex_patch_takes_anchor_fixes() {
    let main = "gameVersion = \"0.5.3b\"\nmark()\nfunction f()\n  mark()\n  z()\nend\n";
    let c = world(
        main,
        &[
            (
                "bmod",
                "Bee",
                10,
                toml(B, "z()", "after", "  mark() -- here"),
            ),
            (
                "amod",
                "Ay",
                20,
                regex_toml(A, r"mark\(\)", "after", " -- a"),
            ),
        ],
    );
    let r = options(&c, A);
    // It inserts inside its line, so a move is a rung, not an adjusted copy.
    assert!(!r.a_is_at && !r.move_by_copy);
    assert_eq!(r.a_sites.iter().map(|s| s.line).collect::<Vec<_>>(), [2, 4]);
    let line = Rung {
        pattern: Some("mark() -- here".into()),
        exact: true,
        ..Rung::default()
    };
    let err = c
        .svc
        .fix_create(anchor_draft(A, line.clone(), Vec::new()))
        .unwrap_err();
    assert_eq!(err.message, format!("Pick which of {A}'s places to move."));
    // The rung's `before` is not the regex's own way of placing code.
    let before = Rung {
        position: Some(InsertPosition::Before),
        ..line.clone()
    };
    let err = c
        .svc
        .fix_create(anchor_draft(A, before, vec![r.a_sites[1].key.clone()]))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(err.message.contains("own position"), "{}", err.message);

    // The second place moves to Bee's line, where the regex matches.
    c.svc
        .fix_create(anchor_draft(A, line, vec![r.a_sites[1].key.clone()]))
        .unwrap();
    idle(&c.svc);
    assert_eq!(
        text(&c),
        "gameVersion = \"0.5.3b\"\nmark() -- a\nfunction f()\n  mark()\n  z()\n  mark() -- a -- here\nend\n"
    );

    // An edge rung on a regex that reads its match is refused.
    let c = world(
        MAIN,
        &[
            ("bmod", "Bee", 10, toml(B, "y()", "after", "  b()")),
            (
                "amod",
                "Ay",
                20,
                regex_toml(A, r"(z)\(\)", "after", " -- $1"),
            ),
        ],
    );
    let edge = Rung {
        within: Some(B.into()),
        edge: Some(qm_core::patch::anchor::Edge::End),
        b_site: Some(0),
        ..Rung::default()
    };
    let err = c
        .svc
        .fix_create(anchor_draft(A, edge, Vec::new()))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(err.message.contains("start or end"), "{}", err.message);
}

/// A before/after patch on two lines that another patch split is offered "Run it as separate
/// edits": previewed, and once applied it finds its lines again and its conflict goes.
#[test]
fn region_options_split_offers_separate_edits() {
    let c = world(
        MAIN,
        &[
            ("bmod", "Bee", 10, toml(B, "x()", "after", "  b()")),
            ("amod", "Ay", 20, toml(A, "x()\ny()", "after", "  a()")),
        ],
    );
    let conflict = format!("broken-anchor:main.lua:{A}");
    assert!(
        conflict_ids(&c).contains(&conflict),
        "{:?}",
        conflict_ids(&c)
    );
    let r = options(&c, A);
    assert!(!r.a_is_at);
    assert_eq!(r.options.len(), 1, "{:?}", r.options);
    let o = &r.options[0];
    assert_eq!(
        (o.kind.as_str(), o.label.as_str()),
        ("split", "Run amod:main_lua:1 as separate edits")
    );
    assert!(o.suggested);
    assert!(o.placement_ok, "{:?}", o.placement_reason);
    let draft = o.draft.clone().expect("a draft");
    assert!(matches!(&draft.change, FixChangeDraft::ApplyAs { patch_id, .. } if patch_id == A));
    c.svc.fix_create(draft).unwrap();
    idle(&c.svc);
    assert!(
        text(&c).contains("  x()\n  b()\n  y()\n  a()\n"),
        "{}",
        text(&c)
    );
    assert!(
        !conflict_ids(&c).contains(&conflict),
        "{:?}",
        conflict_ids(&c)
    );
}
