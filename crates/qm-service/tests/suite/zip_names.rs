//! A zip's stem id in a profile moves to its mod.json id on the next save.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_core::handshake::LoadOrderPlan;
use qm_core::lenient::Lenient;
use qm_core::patch::plan::load_raw;
use qm_manager::fixes::{FixChange, FixEventKind};
use qm_service::net::NetPolicy;
use qm_service::testing::{seed_raw_load, FakeProbe, RecordingSink};
use qm_service::{ProfileSettingsPatch, QmEvent, Service};
use std::collections::HashMap;
use std::io::Write;
use std::sync::Arc;
use std::time::Duration;

/// One pattern patch with no id: the loader's fallback id `<mod>:main_lua:1`.
const ZIP_TOML: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "main.lua"
pattern = "love.audio.play(snd_halt)"
position = "after"
payload = "-- zip"
"#;

/// `PackA.zip`, whose mod.json says `mod_a`, loaded on its own.
fn zip_load(dir: &std::path::Path) -> qm_core::patch::plan::RawLoad {
    std::fs::create_dir_all(dir.join("qm")).unwrap();
    let mut zip = zip::ZipWriter::new(std::fs::File::create(dir.join("PackA.zip")).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    zip.start_file("ModA/mod.json", opts).unwrap();
    zip.write_all(br#"{"id": "mod_a", "name": "Mod A", "version": "1.0.0"}"#)
        .unwrap();
    zip.start_file("ModA/qm.toml", opts).unwrap();
    zip.write_all(ZIP_TOML.as_bytes()).unwrap();
    zip.finish().unwrap();
    load_raw(dir, None).unwrap()
}

/// The default profile from before the ledger with `edit`, activated, and the zip's load
/// cached as the active profile's.
fn setup(
    edit: impl FnOnce(&mut qm_manager::ModProfile),
) -> (support::Fixture, Service, Arc<RecordingSink>) {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(NetPolicy::deny_all());
    let mut def = fx.paths.get_profile("default").unwrap();
    def.fixes_version = 0;
    edit(&mut def);
    fx.paths.save_profile(&def).unwrap();
    svc.profile_activate("default").unwrap();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    seed_raw_load(&svc, zip_load(&fx.tmp.path().join("zip_mods")));
    sink.clear();
    (fx, svc, sink)
}

/// Any save of the active profile.
fn save(svc: &Service) {
    svc.profile_update(
        "default",
        ProfileSettingsPatch {
            custom_launch_args: Some(vec!["-x".into()]),
            ..Default::default()
        },
    )
    .unwrap();
}

fn notices(sink: &RecordingSink) -> Vec<String> {
    sink.events()
        .into_iter()
        .filter_map(|e| match e {
            QmEvent::Recovered { summary } => Some(summary),
            _ => None,
        })
        .collect()
}

#[test]
fn a_stem_reference_is_renamed_on_save_and_the_history_lists_it() {
    let (fx, svc, sink) = setup(|p| {
        p.enabled_mods = vec!["packa".into()];
        p.mod_priorities = HashMap::from([("packa".into(), 7)]);
        p.disabled_patches = vec!["packa:main_lua:1".into()];
    });
    // The import made a fix of the disable, under the stem name.
    let p = fx.paths.get_profile("default").unwrap();
    let ids: Vec<&str> = qm_manager::fixes::fixes(&p)
        .filter_map(|f| f.subject())
        .collect();
    assert_eq!(ids, ["packa:main_lua:1"]);

    save(&svc);
    let p = fx.paths.get_profile("default").unwrap();
    assert_eq!(p.enabled_mods, ["mod_a"]);
    assert_eq!(p.mod_priorities, HashMap::from([("mod_a".into(), 7)]));
    assert_eq!(p.disabled_patches, ["mod_a:main_lua:1"]);
    let fix = qm_manager::fixes::fixes(&p).next().unwrap();
    let FixChange::Disable { patch } = &fix.change else {
        panic!("{:?}", fix.change)
    };
    assert_eq!(
        (patch.id.as_str(), patch.mod_id.as_str()),
        ("mod_a:main_lua:1", "mod_a")
    );
    let last = fix.provenance.history.last().unwrap();
    assert_eq!(last.what, FixEventKind::Rebound);
    assert_eq!(last.detail, "packa is now mod_a");
    assert_eq!(
        notices(&sink),
        ["Zip mod \"packa\" is now \"mod_a\", the id in its mod.json. This profile uses the new id."]
    );

    // The staged plan has the new name, so the patch stays off.
    let staged = LoadOrderPlan::read(&fx.paths.profiles_dir.join("default").join("Mods"));
    let plan = staged.plan.unwrap();
    let disabled: Vec<&String> = plan
        .disabled_patches
        .iter()
        .filter_map(Lenient::ok)
        .collect();
    assert_eq!(disabled, ["mod_a:main_lua:1"]);

    // The next save has nothing to rename.
    sink.clear();
    seed_raw_load(&svc, zip_load(&fx.tmp.path().join("zip_mods_2")));
    save(&svc);
    assert!(notices(&sink).is_empty());
    let again = fx.paths.get_profile("default").unwrap();
    let fix = qm_manager::fixes::fixes(&again).next().unwrap();
    let rebound = fix
        .provenance
        .history
        .iter()
        .filter(|e| e.what == FixEventKind::Rebound)
        .count();
    assert_eq!(rebound, 1);
}
