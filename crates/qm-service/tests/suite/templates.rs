#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Mod templates in QM Engine: a new workspace mod from one, and an example added to a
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

#[test]
fn an_example_added_twice_or_beside_another_faction_changes_nothing() {
    let fx = support::Fixture::new();
    let svc = service(&fx.paths);
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    svc.template_create("module", "Radio", "radio").unwrap();
    svc.template_add("Radio", "waves").unwrap();
    assert!(svc.template_add("Radio", "waves").is_err());
    let qm = fs::read_to_string(ws.join("Radio/qm.toml")).unwrap();
    let qm: toml::Table = qm.parse().unwrap();
    let example = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../templates/waves/qm.toml"
    ))
    .unwrap();
    let example: toml::Table = example.parse().unwrap();
    assert_eq!(qm["waves"], example["waves"]);

    svc.template_create("faction-minimal", "Army", "army")
        .unwrap();
    let file = ws.join("Army/faction.toml");
    let before = fs::read_to_string(&file).unwrap();
    assert_eq!(
        svc.template_add("Army", "faction-both-sides")
            .unwrap_err()
            .kind,
        ErrorKind::Conflict
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), before);
}
