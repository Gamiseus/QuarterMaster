//! Asset choices and faction picks through the service.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_core::handshake::LoadOrderPlan;
use qm_manager::assets_ledger::{AssetLedger, GroupKind};
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, FixChangeDraft, FixDraft, Loadable, Service};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

const MAIN: &str = "gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nrequire \"includes/ai\"\nfunction love.load()\n  setOptionVolume()\n  tensionLoop:setLooping(true)\nend\n";

struct Ctx {
    fx: support::Fixture,
    svc: Service,
}

fn asset_mod(fx: &support::Fixture, id: &str, files: &[&str]) {
    let src = fx.tmp.path().join("src_mods").join(id);
    for f in files {
        let path = src.join(f);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"RIFF").unwrap();
    }
    std::fs::write(
        src.join("mod.json"),
        format!(r#"{{"id": "{id}", "name": "{id}", "version": "1.0.0"}}"#),
    )
    .unwrap();
    fx.paths.import_mod_from_path(&src, None, false).unwrap();
}

fn faction_mod(fx: &support::Fixture, id: &str, faction: &str, priority: i32) {
    let src = fx.tmp.path().join("src_mods").join(id);
    std::fs::create_dir_all(&src).unwrap();
    std::fs::write(
        src.join("mod.json"),
        format!(
            r#"{{"id": "{id}", "name": "{id}", "version": "1.0.0", "load_priority": {priority}}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        src.join("faction.toml"),
        format!("schema = 1\nid = \"{faction}\"\nname = \"{faction}\"\nreplaces = \"allied\"\n"),
    )
    .unwrap();
    fx.paths.import_mod_from_path(&src, None, true).unwrap();
}

fn start(fx: support::Fixture, enabled: &[&str]) -> Ctx {
    let svc = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    let mut def = fx.paths.get_profile("default").unwrap();
    def.enabled_mods = enabled.iter().map(|m| m.to_string()).collect();
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    let c = Ctx { fx, svc };
    settle(&c);
    c
}

fn settle(c: &Ctx) {
    c.svc.warm_mods();
    c.svc.warm_vanilla();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(30)));
}

fn ledger(c: &Ctx) -> AssetLedger {
    match c.svc.assets_ledger().unwrap() {
        Loadable::Ready(l) => l,
        Loadable::Loading => panic!("ledger still loading"),
    }
}

fn staged_plan(c: &Ctx) -> LoadOrderPlan {
    let mods = c.fx.paths.profiles_dir.join("default").join("Mods");
    LoadOrderPlan::read(&mods).plan.expect("a staged plan")
}

fn staged_main(mods: &Path) -> Vec<String> {
    let table = qm_core::patch::table::PatchTable::load(mods).unwrap();
    table
        .patches
        .iter()
        .filter_map(|(p, _, _)| qm_core::patch::loader::auto_asset_manifest(p))
        .map(|m| format!("{}:{}", m.mod_id, m.assets.len()))
        .collect()
}

fn choice(key: &str, winner: &str) -> FixDraft {
    FixDraft {
        change: FixChangeDraft::AssetChoice {
            key: key.into(),
            winner: winner.into(),
        },
        label: String::new(),
        source: FixSource::Resolver,
        conflict_id: None,
        option_key: None,
        approved: None,
    }
}

fn two_asset_mods() -> Ctx {
    let fx = support::Fixture::new();
    fx.set_game_files(&[
        ("main.lua", MAIN),
        ("sounds/garand1.wav", "RIFF"),
        ("sounds/garand2.wav", "RIFF"),
        ("sounds/garand3.wav", "RIFF"),
    ]);
    asset_mod(
        &fx,
        "moda",
        &["assets/sounds/garand1.wav", "assets/sounds/garand2.wav"],
    );
    asset_mod(
        &fx,
        "modb",
        &["assets/sounds/garand1.wav", "assets/sounds/garand3.wav"],
    );
    start(fx, &["moda", "modb"])
}

#[test]
fn the_ledger_lists_overlaps_and_a_choice_goes_through_the_plan() {
    let c = two_asset_mods();
    let l = ledger(&c);
    assert!(l.has_game_files);
    let g = l.group("sounds/garand#").expect("the garand set");
    assert_eq!(g.kind, GroupKind::Set);
    assert_eq!((g.game_count, g.slots.len()), (3, 3));
    let today = l.slot("sounds/garand1").unwrap().winner.clone();
    let other = if today == "moda" { "modb" } else { "moda" };

    // The preview says what changes and what is left out; nothing is stored.
    let pv = c.svc.asset_choice_preview("sounds/garand#", other).unwrap();
    assert_eq!(pv.changes.len(), 1, "{pv:?}");
    assert_eq!(
        (
            pv.changes[0].slot.as_str(),
            pv.changes[0].from.as_str(),
            pv.changes[0].to.as_str()
        ),
        ("sounds/garand1", today.as_str(), other)
    );
    assert_eq!(
        pv.unfilled.len(),
        1,
        "the winner has no file for one slot: {pv:?}"
    );
    assert_eq!(pv.leaves_out[&today], ["assets/sounds/garand1.wav"]);
    assert!(staged_plan(&c).asset_choices.is_empty());
    assert_eq!(staged_plan(&c).schema_version, 3);

    // Refusals.
    let e = c
        .svc
        .asset_choice_preview("sounds/nope#", "moda")
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::NotFound);
    let e = c
        .svc
        .asset_choice_preview("sounds/garand#", "stranger")
        .unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);

    // Applying it: a fix, the plan fields, and the loser's file out of its manifest.
    let fix = c.svc.fix_create(choice("sounds/garand#", other)).unwrap();
    assert_eq!(fix.kind, "asset_choice");
    assert!(fix.can_export, "{:?}", fix.export_blocked_reason);
    settle(&c);
    let plan = staged_plan(&c);
    assert_eq!(plan.schema_version, 4);
    assert_eq!(plan.asset_choice("sounds/garand#"), Some(other));
    assert_eq!(
        plan.asset_exclusions_of(&today),
        ["assets/sounds/garand1.wav"]
    );
    let mods = c.fx.paths.profiles_dir.join("default").join("Mods");
    let mut loaded = staged_main(&mods);
    loaded.sort();
    let want: Vec<String> = ["moda", "modb"]
        .iter()
        .map(|m| format!("{m}:{}", if *m == today { 1 } else { 2 }))
        .collect();
    assert_eq!(loaded, want);
    let l = ledger(&c);
    assert_eq!(
        l.group("sounds/garand#").unwrap().choice.as_deref(),
        Some(other)
    );
    assert_eq!(l.slot("sounds/garand1").unwrap().winner, other);
    assert_eq!(
        l.slot("sounds/garand1").unwrap().claims.len(),
        2,
        "both are still listed"
    );

    // A slot exception on top: the game's own file for garand1.
    let ex = c
        .svc
        .fix_create(choice("sounds/garand1", "vanilla"))
        .unwrap();
    settle(&c);
    let plan = staged_plan(&c);
    assert_eq!(
        plan.asset_exclusions_of("moda"),
        ["assets/sounds/garand1.wav"]
    );
    assert_eq!(
        plan.asset_exclusions_of("modb"),
        ["assets/sounds/garand1.wav"]
    );
    assert_eq!(ledger(&c).slot("sounds/garand1").unwrap().winner, "vanilla");

    // Undo both: the plan is as it was.
    c.svc.fix_undo(&ex.id, true).unwrap();
    c.svc.fix_undo(&fix.id, true).unwrap();
    settle(&c);
    let plan = staged_plan(&c);
    assert!(plan.asset_choices.is_empty() && plan.asset_exclusions.is_empty());
    assert_eq!(plan.schema_version, 3);
    assert_eq!(ledger(&c).slot("sounds/garand1").unwrap().winner, today);
}

#[test]
fn a_new_choice_for_the_same_group_replaces_the_old_one_and_undo_brings_it_back() {
    let c = two_asset_mods();
    let first = c.svc.fix_create(choice("sounds/garand#", "moda")).unwrap();
    settle(&c);
    let second = c.svc.fix_create(choice("sounds/garand#", "modb")).unwrap();
    settle(&c);
    let fixes = c.svc.fixes_list().unwrap().fixes;
    assert_eq!(fixes.len(), 1, "one choice per group");
    assert_ne!(first.id, second.id);
    assert_eq!(staged_plan(&c).asset_choice("sounds/garand#"), Some("modb"));
    c.svc.fix_undo(&second.id, true).unwrap();
    settle(&c);
    assert_eq!(staged_plan(&c).asset_choice("sounds/garand#"), Some("moda"));
    assert_eq!(
        staged_plan(&c).asset_exclusions_of("modb"),
        ["assets/sounds/garand1.wav"]
    );
}

#[test]
fn a_choice_follows_the_files_a_mod_adds_later() {
    let c = two_asset_mods();
    c.svc.fix_create(choice("sounds/garand#", "moda")).unwrap();
    settle(&c);
    assert_eq!(
        staged_plan(&c).asset_exclusions_of("modb"),
        ["assets/sounds/garand1.wav"]
    );

    // modb gains a file for garand2, which moda also has: it is left out too.
    let src = c.fx.tmp.path().join("src_mods").join("modb");
    std::fs::write(src.join("assets/sounds/garand2.wav"), b"RIFF").unwrap();
    std::fs::write(
        src.join("mod.json"),
        r#"{"id": "modb", "name": "modb", "version": "1.1.0"}"#,
    )
    .unwrap();
    c.fx.paths.import_mod_from_path(&src, None, true).unwrap();
    c.svc.profile_activate("default").unwrap();
    settle(&c);
    settle(&c);
    assert_eq!(
        staged_plan(&c).asset_exclusions_of("modb"),
        ["assets/sounds/garand1.wav", "assets/sounds/garand2.wav"]
    );
}

#[test]
fn a_faction_is_picked_only_when_two_replace_one_side() {
    let fx = support::Fixture::new();
    fx.set_game_files(&[("main.lua", MAIN)]);
    faction_mod(&fx, "red", "red_army", 10);
    faction_mod(&fx, "polish", "polish_army", 90);
    let c = start(fx, &["red"]);
    let Loadable::Ready(sides) = c.svc.faction_choices().unwrap() else {
        panic!("loading")
    };
    assert!(sides.is_empty(), "one faction per side needs no choice");

    let mut def = c.fx.paths.get_profile("default").unwrap();
    def.enabled_mods = vec!["red".into(), "polish".into()];
    c.fx.paths.save_profile(&def).unwrap();
    c.svc.profile_activate("default").unwrap();
    settle(&c);
    let Loadable::Ready(sides) = c.svc.faction_choices().unwrap() else {
        panic!("loading")
    };
    assert_eq!(sides.len(), 1);
    let s = &sides[0];
    assert_eq!((s.side.as_str(), s.label.as_str()), ("allied", "Allies"));
    assert_eq!(s.picked, None);
    assert_eq!(
        s.active.as_deref(),
        Some("polish_army"),
        "the higher priority runs"
    );
    assert_eq!(
        s.candidates
            .iter()
            .map(|c| c.faction_id.as_str())
            .collect::<Vec<_>>(),
        ["polish_army", "red_army"]
    );

    // The pick beats the priority and is in the plan.
    c.svc
        .faction_pick_set("allied", Some("red_army".into()))
        .unwrap();
    settle(&c);
    let Loadable::Ready(sides) = c.svc.faction_choices().unwrap() else {
        panic!("loading")
    };
    assert_eq!(sides[0].picked.as_deref(), Some("red_army"));
    assert_eq!(sides[0].active.as_deref(), Some("red_army"));
    let plan = staged_plan(&c);
    assert_eq!(plan.faction_pick("allied"), Some("red_army"));
    assert_eq!(plan.schema_version, 4);

    // Refusals, and back to the priority.
    assert_eq!(
        c.svc
            .faction_pick_set("allied", Some("nobody".into()))
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        c.svc.faction_pick_set("north", None).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    c.svc.faction_pick_set("allied", None).unwrap();
    settle(&c);
    assert!(staged_plan(&c).factions.is_empty());
    let Loadable::Ready(sides) = c.svc.faction_choices().unwrap() else {
        panic!("loading")
    };
    assert_eq!(sides[0].active.as_deref(), Some("polish_army"));
}

/// "Save as compatibility patch" for an asset choice: one `[[asset_choices]]` entry per file
/// it decides, the fix gone, the mod on, and the same files loaded as before.
#[test]
fn an_asset_choice_is_saved_as_a_compatibility_patch() {
    use qm_service::{CompatEquivalence, CompatExportRequest};
    let c = two_asset_mods();
    let today = ledger(&c).slot("sounds/garand1").unwrap().winner.clone();
    let other = if today == "moda" { "modb" } else { "moda" };
    let fix = c.svc.fix_create(choice("sounds/garand#", other)).unwrap();
    settle(&c);
    let mods = c.fx.paths.profiles_dir.join("default").join("Mods");
    let mut before = staged_main(&mods);
    before.sort();

    let req = || CompatExportRequest {
        fix_ids: vec![fix.id.clone()],
        name: String::new(),
    };
    let pv = c.svc.compat_export_preview(req()).unwrap();
    assert!(pv.refused.is_empty(), "{:?}", pv.refused);
    assert_eq!(pv.equivalence, CompatEquivalence::Equivalent);
    assert_eq!(pv.included, std::slice::from_ref(&fix.id));
    let mut needs: Vec<&str> = pv.requires.iter().map(|r| r.mod_id.as_str()).collect();
    needs.sort();
    assert_eq!(needs, ["moda", "modb"]);
    let toml = &pv.files.iter().find(|f| f.name == "qm.toml").unwrap().text;
    assert_eq!(toml.matches("\n[[asset_choices]]\n").count(), 1, "{toml}");
    assert!(toml.contains("key = \"sounds/garand1\""), "{toml}");
    assert!(toml.contains("group = \"sounds/garand#\""), "{toml}");
    assert!(toml.contains(&format!("winner = \"{other}\"")), "{toml}");
    assert!(
        toml.contains(&format!("{today} = [\"assets/sounds/garand1.wav\"]")),
        "{toml}"
    );
    let json = &pv.files.iter().find(|f| f.name == "mod.json").unwrap().text;
    assert!(json.contains("\"asset_choices\""), "{json}");

    let done = c.svc.compat_export(req()).unwrap();
    assert_eq!(done.removed_fix_ids, std::slice::from_ref(&fix.id));
    settle(&c);
    // The profile has no choice of its own any more; the mod's choice gives the same files.
    let plan = staged_plan(&c);
    assert!(plan.asset_choices.is_empty() && plan.asset_exclusions.is_empty());
    let mut after = staged_main(&mods);
    after.sort();
    assert_eq!(after, before);
    let l = ledger(&c);
    let s = l.slot("sounds/garand1").unwrap();
    assert_eq!(s.winner, other);
    assert_eq!(s.chosen_by.as_deref(), Some(done.mod_id.as_str()));
    assert!(l.group("sounds/garand#").unwrap().choice.is_none());

    // The profile's own choice wins over the mod's.
    c.svc.fix_create(choice("sounds/garand1", &today)).unwrap();
    settle(&c);
    let l = ledger(&c);
    let s = l.slot("sounds/garand1").unwrap();
    assert_eq!(
        (s.winner.as_str(), s.chosen_by.as_deref()),
        (today.as_str(), None)
    );
    let mut now = staged_main(&mods);
    now.sort();
    let want: Vec<String> = ["moda", "modb"]
        .iter()
        .map(|m| format!("{m}:{}", if *m == today { 2 } else { 1 }))
        .collect();
    assert_eq!(now, want);
}
