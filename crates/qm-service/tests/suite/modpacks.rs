#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{ctx, Ctx};
use qm_schema::{ConfigValue, ModSettingsStore};
use qm_service::{ErrorKind, JobKind, QmEvent};
use std::time::Duration;

fn toml(id: &str, v: &str) -> String {
    format!("[mod]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"{v}\"\n")
}

impl Ctx {
    /// Waits for the job of `kind` to finish; returns its output.
    fn finished(&self, kind: JobKind) -> Option<String> {
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(60)));
        self.sink.events().into_iter().rev().find_map(|e| match e {
            QmEvent::JobFinished {
                kind: k,
                error,
                output,
                ..
            } if k == kind => {
                assert!(error.is_none(), "job failed: {error:?}");
                Some(output)
            }
            _ => None,
        })?
    }
}

#[test]
fn failed_modpack_export_leaves_no_part_file() {
    let c = ctx();
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    // A folder in the way: the pack is written, then the final rename fails.
    let dest = c.fx.tmp.path().join("night.qmpack");
    std::fs::create_dir(&dest).unwrap();
    c.svc.modpack_export("default", dest).unwrap();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(60)));
    assert!(c.sink.events().iter().any(|e| matches!(
        e,
        QmEvent::JobFinished {
            kind: JobKind::ModpackExport,
            error: Some(_),
            ..
        }
    )));
    assert!(!c.fx.tmp.path().join("night.qmpack.part").exists());
}

#[test]
fn modpack_roundtrip_keeps_order_and_settings() {
    let c = ctx();
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    c.fx.add_mod("beta", "2.0.0", &toml("beta", "2.0.0"));
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.name = "Night ops".into();
    p.enabled_mods = vec!["alpha".into(), "beta".into()];
    p.mod_priorities = [("alpha".to_string(), 30), ("beta".to_string(), 10)]
        .into_iter()
        .collect();
    c.fx.paths.save_profile(&p).unwrap();
    let mut store = ModSettingsStore::default();
    store.mods.insert(
        "alpha".into(),
        [("speed".to_string(), ConfigValue::Number(3.0))]
            .into_iter()
            .collect(),
    );
    store
        .save_to_path(
            &c.fx
                .paths
                .profiles_dir
                .join("default")
                .join("saveModSettings.lua"),
        )
        .unwrap();

    let dest = c.fx.tmp.path().join("night.qmpack");
    c.svc.modpack_export("default", dest.clone()).unwrap();
    assert_eq!(
        c.finished(JobKind::ModpackExport).as_deref(),
        Some("night.qmpack")
    );

    // The pack carries the files: remove beta from the library, then import.
    c.svc.mod_uninstall("beta").ok();
    let preview = c.svc.modpack_inspect(&dest).unwrap();
    assert_eq!(preview.name, "Night ops");
    let state = |id: &str| {
        let m = preview.mods.iter().find(|m| m.id == id).unwrap();
        (m.installed, m.bundled)
    };
    assert_eq!(state("beta"), (false, true));
    assert_eq!(state("alpha"), (true, true));

    c.svc
        .modpack_import(dest, "Night ops copy".into(), None)
        .unwrap();
    let id = c.finished(JobKind::ModpackImport).unwrap();
    let imported = c.fx.paths.get_profile(&id).unwrap();
    assert_eq!(imported.name, "Night ops copy");
    assert_eq!(
        imported.enabled_mods,
        vec!["alpha".to_string(), "beta".to_string()]
    );
    assert_eq!(imported.mod_priorities.get("alpha"), Some(&30));
    assert_eq!(imported.mod_priorities.get("beta"), Some(&10));
    assert_eq!(
        imported.linked_save_profile_id, "",
        "new slot on first launch"
    );
    let settings = ModSettingsStore::from_path(
        &c.fx
            .paths
            .profiles_dir
            .join(&id)
            .join("saveModSettings.lua"),
    )
    .unwrap();
    assert_eq!(settings.mods["alpha"]["speed"], ConfigValue::Number(3.0));
    assert!(c
        .fx
        .paths
        .list_installed_mods()
        .iter()
        .any(|m| m.manifest.id == "beta"));
}

#[test]
fn import_refused_while_running() {
    let c = ctx();
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    let dest = c.fx.tmp.path().join("p.qmpack");
    c.svc.modpack_export("default", dest.clone()).unwrap();
    c.finished(JobKind::ModpackExport);
    c.probe.set_running(Some(4242));
    assert_eq!(
        c.svc
            .modpack_import(dest, "X".into(), None)
            .unwrap_err()
            .kind,
        ErrorKind::GameRunning
    );
}

#[test]
fn not_a_modpack_is_invalid_input() {
    let c = ctx();
    let bad = c.fx.tmp.path().join("bad.qmpack");
    std::fs::write(&bad, b"not a zip").unwrap();
    assert_eq!(
        c.svc.modpack_inspect(&bad).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
    assert_eq!(
        c.svc
            .modpack_import(
                c.fx.tmp.path().join("p.qmpack"),
                "X".into(),
                Some("vanilla".into())
            )
            .unwrap_err()
            .kind,
        ErrorKind::InvalidInput
    );
}
