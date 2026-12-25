#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support::{ctx, Ctx};
use qm_schema::{ConfigValue, ModSettingsStore};
use qm_service::{JobKind, QmEvent};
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
    c.svc
        .modpack_export("default", dest.clone(), false)
        .unwrap();
    assert_eq!(
        c.finished(JobKind::ModpackExport).as_deref(),
        Some("night.qmpack")
    );

    // The pack carries the files: remove beta from the library, then import.
    c.svc.mod_uninstall("beta").ok();
    let preview = c.svc.modpack_inspect(&dest).unwrap();
    assert_eq!(preview.name, "Night ops");
    let source = |id: &str| preview.mods.iter().find(|m| m.id == id).unwrap().source;
    assert_eq!(source("beta"), ModpackSource::Bundled);
    assert_eq!(source("alpha"), ModpackSource::Installed);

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

// ---- format 2: releases named, downloads, versions, share codes ----

use qm_service::ops::modpacks::ModpackSource;

impl Ctx {}
