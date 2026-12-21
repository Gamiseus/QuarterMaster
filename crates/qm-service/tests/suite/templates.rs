#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Mod templates in the Mod Engine: a new workspace mod from one, and an example added to a
//! mod being made.
use crate::support;
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::ops::templates::TemplateChangeKind;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Service};
use std::fs;
use std::sync::Arc;

fn service(paths: &QuarterMasterPaths) -> Service {
    Service::new(
        paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all())
}

#[test]
fn the_catalog_and_a_preview_with_the_templates_own_names() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let list = svc.templates_list();
    assert_eq!(list[0].id, "empty");
    let files = svc.template_preview("keybind").unwrap();
    let config = files.iter().find(|f| f.path == "config.toml").unwrap();
    assert!(config.text.as_ref().unwrap().contains("example_mod_ping"));
    let sound = svc.template_preview("replace-sounds").unwrap();
    assert!(sound
        .iter()
        .any(|f| f.path == "assets/sounds/garand1.wav" && f.text.is_none()));
    assert_eq!(
        svc.template_preview("nope").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn a_new_mod_from_a_template_lands_in_the_workspace() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let folder = svc
        .template_create("module", "Field Radio", "field_radio")
        .unwrap();
    assert_eq!(folder, "FieldRadio");
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let qm = fs::read_to_string(ws.join("FieldRadio/qm.toml")).unwrap();
    assert!(qm.contains("id = \"field_radio:module\""), "{qm}");
    assert!(ws.join("FieldRadio/README.md").is_file());
    let projects = svc.engine_projects().unwrap();
    assert!(projects.projects.iter().any(|p| p.folder == "FieldRadio"));
    assert_eq!(
        svc.template_create("module", "Field Radio", "field_radio")
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        svc.template_create("module", "Bad", "9lives")
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn an_example_is_added_to_a_mod_without_overwriting_anything() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("module", "Field Radio", "field_radio")
        .unwrap();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let dir = ws.join("FieldRadio");
    let before = fs::read_to_string(dir.join("qm.toml")).unwrap();

    let preview = svc.template_add_preview("FieldRadio", "keybind").unwrap();
    assert!(preview.blocked.is_empty(), "{:?}", preview.blocked);
    let kinds: Vec<(&str, TemplateChangeKind)> = preview
        .changes
        .iter()
        .map(|c| (c.path.as_str(), c.kind))
        .collect();
    assert!(
        kinds.contains(&("qm.toml", TemplateChangeKind::Merge)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("config.toml", TemplateChangeKind::Add)),
        "{kinds:?}"
    );
    assert!(
        kinds.contains(&("keybind.lua", TemplateChangeKind::Add)),
        "{kinds:?}"
    );

    svc.template_add("FieldRadio", "keybind").unwrap();
    let after = fs::read_to_string(dir.join("qm.toml")).unwrap();
    assert!(
        after.starts_with(before.trim_end()),
        "the mod's own text stays first:\n{after}"
    );
    assert!(
        after.contains("# Added from the template \"A keybind\"."),
        "{after}"
    );
    assert!(
        after.contains("id = \"field_radio:keybind_module\""),
        "{after}"
    );
    let config = fs::read_to_string(dir.join("config.toml")).unwrap();
    assert!(
        config.contains("id = \"field_radio_ping\"") && config.contains("FieldRadio.onPing"),
        "{config}"
    );
    // The result is still a mod that reads.
    let table = qm_core::patch::table::PatchTable::load_strict(&ws).unwrap();
    assert!(table.patches.len() >= 5);

    // The same example again clashes, and nothing is written.
    let again = svc.template_add_preview("FieldRadio", "keybind").unwrap();
    assert!(
        again
            .blocked
            .iter()
            .any(|b| b.contains("field_radio:keybind_module")),
        "{:?}",
        again.blocked
    );
    assert_eq!(
        svc.template_add("FieldRadio", "keybind").unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(fs::read_to_string(dir.join("qm.toml")).unwrap(), after);

    // A short-form example lists its feature in mod.json.
    svc.template_add("FieldRadio", "pattern-patches").unwrap();
    let json = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(json.contains("short_patches"), "{json}");
}

/// An example's data tables join the mod's: map types added beside the mod's own, the map
/// list's new entries added to its list, the features listed; and the Maps view lists them.
#[test]
fn an_examples_map_types_join_the_mods() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("map-types", "Old Towns", "old_towns")
        .unwrap();
    let dir = fx
        .paths
        .load_settings()
        .workspace_mods_dir
        .unwrap()
        .join("OldTowns");
    svc.template_add("OldTowns", "map-groups").unwrap();
    let after = fs::read_to_string(dir.join("qm.toml")).unwrap();
    let t: toml::Table = toml::from_str(&after).unwrap();
    let types = t["map_types"].as_table().unwrap();
    for k in [
        "old_town",
        "market_town",
        "example_woods",
        "example_village",
    ] {
        assert!(types.contains_key(k), "{k}: {after}");
    }
    let list = t["map"]["types"].as_array().unwrap();
    assert!(
        list.iter()
            .any(|e| e["type"].as_str() == Some("example_woods")),
        "{after}"
    );
    assert!(
        list.iter().any(|e| e["type"].as_str() == Some("old_town")),
        "{after}"
    );
    let game = list
        .iter()
        .filter(|e| e["type"].as_str() == Some("game"))
        .count();
    assert_eq!(game, 1, "the game's maps listed once: {after}");
    assert!(t.contains_key("buffs"), "{after}");
    let mj = fs::read_to_string(dir.join("mod.json")).unwrap();
    assert!(mj.contains("map_groups"), "{mj}");
    let view = svc.engine_map_types("OldTowns", 1).unwrap();
    assert_eq!(
        view.types.len(),
        4,
        "{:?}",
        view.types.iter().map(|x| &x.key).collect::<Vec<_>>()
    );
}

/// A list of tables under a data table both have ([[map.place]]): the example's entries are
/// added after the mod's.
#[test]
fn an_examples_placed_objects_join_the_mods() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("map-types", "Old Towns", "old_towns")
        .unwrap();
    let qm = fx
        .paths
        .load_settings()
        .workspace_mods_dir
        .unwrap()
        .join("OldTowns")
        .join("qm.toml");
    let mine = fs::read_to_string(&qm).unwrap();
    fs::write(
        &qm,
        format!("{mine}\n[[map.place]]\nobject = \"crate1\"\nat = [100, 300]\n"),
    )
    .unwrap();
    svc.template_add("OldTowns", "placed-objects").unwrap();
    let t: toml::Table = toml::from_str(&fs::read_to_string(&qm).unwrap()).unwrap();
    let place = t["map"]["place"].as_array().unwrap();
    assert_eq!(place.len(), 4, "{place:?}");
    assert_eq!(place[0]["object"].as_str(), Some("crate1"));
}

#[test]
fn faction_examples_join_the_mods_faction() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("faction-minimal", "Red Army", "red_army")
        .unwrap();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let path = ws.join("RedArmy/faction.toml");

    // Weapons: their entries and tables join faction.toml; the faction stays the mod's own.
    let p = svc
        .template_add_preview("RedArmy", "faction-weapons")
        .unwrap();
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    svc.template_add("RedArmy", "faction-weapons").unwrap();
    let f = fs::read_to_string(&path).unwrap();
    let doc: toml::Table = toml::from_str(&f).unwrap();
    assert_eq!(doc["id"].as_str(), Some("red_army"), "{f}");
    // The rifle and the SMG.
    assert_eq!(doc["weapons"].as_array().unwrap().len(), 2, "{f}");
    assert!(
        doc["pools"].get("grunt").is_some() && doc.contains_key("spawn_swap"),
        "{f}"
    );
    assert!(
        f.contains("# Added from the template \"Faction weapons\"."),
        "{f}"
    );
    assert!(ws.join("RedArmy/weapons/example_rifle_top.png").is_file());

    // Weapon behaviour: its copies of the weapon images are already there; its weapons are new.
    let p = svc
        .template_add_preview("RedArmy", "faction-weapon-kinds")
        .unwrap();
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    svc.template_add("RedArmy", "faction-weapon-kinds").unwrap();
    let doc: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(doc["weapons"].as_array().unwrap().len(), 9);
    assert!(doc["weapon_kinds"].get("at_rifle").is_some());
    let json = fs::read_to_string(ws.join("RedArmy/mod.json")).unwrap();
    assert!(json.contains("weapon_traits"), "{json}");

    // Classes and skills: tables of their own.
    let p = svc
        .template_add_preview("RedArmy", "faction-classes")
        .unwrap();
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    let change = p.changes.iter().find(|c| c.path == "faction.toml").unwrap();
    assert!(change.detail.contains("[classes]"), "{}", change.detail);
    svc.template_add("RedArmy", "faction-classes").unwrap();
    let doc: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    assert!(doc["classes"].get("rifle").is_some());
    assert_eq!(doc["skills"].as_array().unwrap().len(), 7);
    // Ordnance: its tables join too, and the files come in.
    let p = svc
        .template_add_preview("RedArmy", "faction-grenades")
        .unwrap();
    assert!(p.blocked.is_empty(), "{:?}", p.blocked);
    svc.template_add("RedArmy", "faction-grenades").unwrap();
    let doc: toml::Table = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    // The rocket, the launcher's grenade and the guided missile, then the hand grenade, the
    // rifle grenade, the bazooka's round, the satchel charge and the contact frag's reskin.
    assert_eq!(doc["ordnance"].as_array().unwrap().len(), 8);
    assert_eq!(doc["explosions"].as_array().unwrap().len(), 2);
    assert!(ws.join("RedArmy/grenades/example_grenade.png").is_file());
    assert!(ws
        .join("RedArmy/grenades/example_rifle_grenade.png")
        .is_file());
    let json = fs::read_to_string(ws.join("RedArmy/mod.json")).unwrap();
    assert!(json.contains("ordnance"), "{json}");

    // The combined faction passes the faction check and the rest of the lint.
    let report = qm_manager::devtools::lint_mod_directory(
        &ws.join("RedArmy"),
        &std::collections::HashMap::new(),
    )
    .unwrap();
    assert!(report.passed, "{:?}", report.diagnostics);

    // The same example again: everything is there (the same files and values), and nothing is
    // written.
    let before = fs::read_to_string(&path).unwrap();
    let again = svc
        .template_add_preview("RedArmy", "faction-weapons")
        .unwrap();
    assert!(
        again
            .blocked
            .iter()
            .any(|b| b.contains("already has everything")),
        "{:?}",
        again.blocked
    );
    assert_eq!(
        svc.template_add("RedArmy", "faction-weapons")
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(fs::read_to_string(&path).unwrap(), before);

    // A key the faction sets to something else is a clash.
    svc.template_create("faction-minimal", "Blue Army", "blue_army")
        .unwrap();
    let blue = ws.join("BlueArmy/faction.toml");
    let text = fs::read_to_string(&blue).unwrap();
    fs::write(&blue, format!("{text}\n[spawn_swap]\ntommy = \"bar\"\n")).unwrap();
    let p = svc
        .template_add_preview("BlueArmy", "faction-weapons")
        .unwrap();
    assert!(
        p.blocked
            .iter()
            .any(|b| b == "faction.toml already has spawn_swap.tommy."),
        "{:?}",
        p.blocked
    );
    // The smallest faction adds nothing to a faction mod.
    let p = svc
        .template_add_preview("BlueArmy", "faction-minimal")
        .unwrap();
    assert!(
        p.blocked
            .iter()
            .any(|b| b.contains("already has everything")),
        "{:?}",
        p.blocked
    );
}

#[test]
fn mod_level_templates_are_refused() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("faction-minimal", "Red Army", "red_army")
        .unwrap();
    assert!(!svc
        .template_add_preview("RedArmy", "compat-patch")
        .unwrap()
        .blocked
        .is_empty());
    assert!(!svc
        .template_add_preview("RedArmy", "empty")
        .unwrap()
        .blocked
        .is_empty());
    // A non-faction example goes in fine.
    assert!(svc
        .template_add_preview("RedArmy", "replace-sounds")
        .unwrap()
        .blocked
        .is_empty());
}

/// A mod written as `[[faction]]` blocks takes a template's side keys (classes, skills) in the
/// block that replaces the template's side, and its shared keys at the top level.
#[test]
fn faction_examples_join_the_matching_block() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    svc.template_create("faction-minimal", "Red Army", "red_army")
        .unwrap();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    let path = ws.join("RedArmy/faction.toml");
    fs::write(
        &path,
        "schema = 1\n\n[[faction]]\nid = \"red_army\"\nname = \"Red Army\"\nreplaces = \"allied\"\n\n[[faction]]\nid = \"grey_army\"\nname = \"Grey Army\"\nreplaces = \"axis\"\n",
    )
    .unwrap();
    svc.template_add("RedArmy", "faction-classes").unwrap();
    let text = fs::read_to_string(&path).unwrap();
    let doc: toml::Table = toml::from_str(&text).unwrap();
    let blocks = doc["faction"].as_array().unwrap();
    assert_eq!(blocks.len(), 2, "{text}");
    assert!(blocks[0]["classes"].get("rifle").is_some(), "{text}");
    assert_eq!(blocks[0]["skills"].as_array().unwrap().len(), 7, "{text}");
    assert!(
        blocks[1].get("classes").is_none() && blocks[1].get("skills").is_none(),
        "{text}"
    );
    assert!(
        doc.contains_key("buffs") && !doc.contains_key("classes"),
        "{text}"
    );
    assert_eq!(blocks[1]["id"].as_str(), Some("grey_army"));
}
