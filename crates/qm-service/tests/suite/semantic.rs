//! Code checks on previews: an Anchor fix that moves a patch's code into
//! another function, or makes its names mean other variables, shows warnings in the preview.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_core::patch::anchor::Rung;
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{FixChangeDraft, FixDraft, PreviewChanges, Service};
use std::sync::Arc;
use std::time::Duration;

const MAIN: &str = "local scale = 2
function love.update(dt)
  step()
  rest()
end
function love.draw()
  local scale = 1
  paint()
end
";

/// Rewrites the line Tactical Overhaul's patch anchors on.
const GCORE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "gcore:step"
target = "main.lua"
pattern = "step()"
position = "at"
payload = "gcoreStep()"
match_indent = true
"#;

const TO: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "to:move"
target = "main.lua"
pattern = "step()"
position = "after"
payload = "move(dt * scale)"
match_indent = true
"#;

struct Ctx {
    _fx: support::Fixture,
    svc: Service,
}

fn add(fx: &support::Fixture, id: &str, prio: i32, toml: &str) {
    let dir = fx.tmp.path().join("src_mods").join(format!("{id}-1.0.0"));
    std::fs::create_dir_all(&dir).unwrap();
    let json =
        serde_json::json!({ "id": id, "name": id, "version": "1.0.0", "load_priority": prio });
    std::fs::write(dir.join("mod.json"), json.to_string()).unwrap();
    std::fs::write(dir.join("qm.toml"), toml).unwrap();
    fx.paths.import_mod_from_path(&dir, None, false).unwrap();
}

fn warmed() -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", MAIN), ("conf.lua", "t.console = false\n")]);
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    add(&fx, "gcore", 10, GCORE);
    add(&fx, "to", 20, TO);
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["gcore".into(), "to".into()];
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    svc.warm_mods();
    svc.warm_vanilla();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    Ctx { _fx: fx, svc }
}

fn anchor(line: &str) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::Anchor {
            patch_id: "to:move".into(),
            anchors: vec![Rung {
                pattern: Some(line.into()),
                exact: true,
                ..Rung::default()
            }],
            sites: Vec::new(),
        },
        label: format!("Put the move next to {line}"),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

fn preview(c: &Ctx, line: &str) -> qm_service::PreviewResult {
    c.svc
        .simulation_preview(PreviewChanges {
            add_fixes: vec![anchor(line)],
            ..PreviewChanges::default()
        })
        .unwrap()
}

#[test]
fn an_anchor_fix_into_another_function_warns_in_its_preview() {
    let c = warmed();
    let r = preview(&c, "paint()");
    let moved: Vec<&str> = r
        .new_conflicts
        .iter()
        .filter(|id| id.starts_with("semantic:"))
        .map(String::as_str)
        .collect();
    assert_eq!(
        moved,
        [
            "semantic:free_name_changed:main.lua:to:move:-@dt",
            "semantic:free_name_changed:main.lua:to:move:-@scale",
            "semantic:moved_scope:main.lua:to:move:-@love.draw",
        ],
        "{:#?}",
        r.conflicts
    );
    let scope = r
        .conflicts
        .iter()
        .find(|x| x.kind == "moved_scope")
        .unwrap();
    assert_eq!(scope.severity, "warning");
    assert!(
        scope
            .description
            .contains("before, it was in `love.update`"),
        "{}",
        scope.description
    );
    // A warning, never a refusal: the fix may still be made.
    assert!(!r.impact.breaks_file);
}

#[test]
fn an_anchor_fix_in_the_same_function_does_not_warn() {
    let c = warmed();
    let r = preview(&c, "rest()");
    assert!(
        !r.new_conflicts.iter().any(|id| id.starts_with("semantic:")),
        "{:?}",
        r.new_conflicts
    );
    // The cached simulation never reports these.
    let now = qm_service::testing::simulation_report(&c.svc).unwrap();
    assert!(!now
        .conflicts
        .iter()
        .any(|x| x.kind == "moved_scope" || x.kind == "free_name_changed"));
}
