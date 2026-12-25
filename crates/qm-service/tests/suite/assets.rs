//! Asset choices and faction picks through the service.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_core::handshake::LoadOrderPlan;
use qm_manager::assets_ledger::AssetLedger;
use qm_manager::assets_ledger::GroupKind;
use qm_manager::fixes::FixSource;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::ErrorKind;
use qm_service::{FixChangeDraft, FixDraft, Loadable, Service};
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
}
