#![allow(clippy::unwrap_used, clippy::expect_used)]
#[allow(unused_imports)]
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
    c.svc
        .modpack_export("default", dest.clone(), false)
        .unwrap();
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

#[test]
fn import_refused_while_running() {
    let c = ctx();
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    let dest = c.fx.tmp.path().join("p.qmpack");
    c.svc
        .modpack_export("default", dest.clone(), false)
        .unwrap();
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

// ---- format 2: releases named, downloads, versions, share codes ----

use crate::support::http::{http, json, local_policy, mod_zip, Server};
use qm_service::ops::modpacks::ModpackSource;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{QmError, Service};
use std::io::{Read as _, Write as _};
use std::sync::Arc;

/// Serves `/o/r/releases/download/<tag>/alpha.zip` (alpha 1.0.0 at v1, 0.9.0 at v0) and the
/// same under `o/evil`.
fn release_server() -> Server {
    Server::start(|_, req| {
        let version = if req.path.contains("/v0/") {
            "0.9.0"
        } else {
            "1.0.0"
        };
        if req.path.ends_with("/alpha.zip") {
            Some(http(
                "200 OK",
                "application/zip",
                &mod_zip("alpha", version),
            ))
        } else {
            Some(json("404 Not Found", "{}"))
        }
    })
}

fn sha(bytes: &[u8]) -> String {
    qm_schema::sha256_hex(bytes)
}

/// A context whose network is the local `server`, with a stored mod index listing alpha
/// 1.0.0 from `o/r`.
fn net_ctx(server: &Server) -> Ctx {
    let fx = crate::support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), probe.clone())
        .with_net(local_policy(&server.base));
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    let index = serde_json::json!({
        "schema_version": 1, "generated_at": "t",
        "mods": [{ "id": "alpha", "name": "Alpha", "repository": "o/r", "latest_version": "1.0.0",
                   "release_tag": "v1", "asset_name": "alpha.zip",
                   "download_url": format!("{}/o/r/releases/download/v1/alpha.zip", server.base),
                   "sha256": sha(&mod_zip("alpha", "1.0.0")) }]
    });
    std::fs::write(fx.paths.cache_dir.join("mod-index.json"), index.to_string()).unwrap();
    Ctx {
        fx,
        sink,
        probe,
        svc,
    }
}

impl Ctx {
    /// Waits for the ModpackImport job; returns its error and output.
    fn import_result(&self) -> (Option<QmError>, Option<String>) {
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(60)));
        self.sink
            .events()
            .into_iter()
            .rev()
            .find_map(|e| match e {
                QmEvent::JobFinished {
                    kind: JobKind::ModpackImport,
                    error,
                    output,
                    ..
                } => Some((error, output)),
                _ => None,
            })
            .expect("no import finished")
    }

    fn versions(&self, id: &str) -> Vec<String> {
        self.fx
            .paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == id)
            .map(|m| m.installed_versions)
            .unwrap_or_default()
    }

    fn use_mods(&self, ids: &[&str]) {
        let mut p = self.fx.paths.get_profile("default").unwrap();
        p.enabled_mods = ids.iter().map(|s| s.to_string()).collect();
        self.fx.paths.save_profile(&p).unwrap();
    }
}

/// A pack of `qmpack.json` alone.
fn pack_of(dir: &std::path::Path, manifest: serde_json::Value) -> std::path::PathBuf {
    let path = dir.join("made.qmpack");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    zip.start_file("qmpack.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    zip.write_all(manifest.to_string().as_bytes()).unwrap();
    zip.finish().unwrap();
    path
}

fn manifest_of(mods: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "schema_version": 2, "qm_version": "2.0.0", "name": "Made", "description": "",
        "exported_at": "", "mods": mods, "mod_priorities": {}, "mod_settings": { "mods": {} }
    })
}

#[test]
fn a_pack_names_released_mods_carries_the_rest_and_the_import_downloads() {
    let server = release_server();
    let c = net_ctx(&server);
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    c.fx.add_mod("beta", "2.0.0", &toml("beta", "2.0.0"));
    c.use_mods(&["alpha", "beta"]);
    let dest = c.fx.tmp.path().join("night.qmpack");
    c.svc
        .modpack_export("default", dest.clone(), false)
        .unwrap();
    c.finished(JobKind::ModpackExport);

    let mut zip = zip::ZipArchive::new(std::fs::File::open(&dest).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(String::from).collect();
    assert!(
        names.iter().any(|n| n.starts_with("mods/beta/")),
        "{names:?}"
    );
    assert!(
        !names.iter().any(|n| n.starts_with("mods/alpha/")),
        "{names:?}"
    );
    let mut raw = String::new();
    zip.by_name("qmpack.json")
        .unwrap()
        .read_to_string(&mut raw)
        .unwrap();
    let m: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(m["schema_version"], 2);
    assert_eq!(m["qm_version"], env!("CARGO_PKG_VERSION"));
    let alpha = &m["mods"][0];
    assert_eq!(
        alpha["download_url"],
        format!("{}/o/r/releases/download/v1/alpha.zip", server.base)
    );
    assert_eq!(alpha["sha256"], sha(&mod_zip("alpha", "1.0.0")));
    assert!(m["mods"][1].get("download_url").is_none());

    // Every mod's files on request (a pack for a release).
    let full = c.fx.tmp.path().join("full.qmpack");
    c.svc.modpack_export("default", full.clone(), true).unwrap();
    c.finished(JobKind::ModpackExport);
    let zip = zip::ZipArchive::new(std::fs::File::open(&full).unwrap()).unwrap();
    assert!(zip.file_names().any(|n| n.starts_with("mods/alpha/")));

    c.svc.mod_uninstall("alpha").unwrap();
    c.svc.mod_uninstall("beta").unwrap();
    let preview = c.svc.modpack_inspect(&dest).unwrap();
    let sources: Vec<_> = preview
        .mods
        .iter()
        .map(|m| (m.id.as_str(), m.source))
        .collect();
    assert_eq!(
        sources,
        [
            ("alpha", ModpackSource::Download),
            ("beta", ModpackSource::Bundled)
        ]
    );
    c.svc.modpack_import(dest, "Night".into(), None).unwrap();
    let (error, output) = c.import_result();
    assert!(error.is_none(), "{error:?}");
    let p = c.fx.paths.get_profile(&output.unwrap()).unwrap();
    assert_eq!(p.enabled_mods, ["alpha", "beta"]);
    assert_eq!(p.pinned_versions["alpha"], "1.0.0");
    assert_eq!(p.pinned_versions["beta"], "2.0.0");
    assert_eq!(c.versions("alpha"), ["1.0.0"]);
    assert_eq!(c.versions("beta"), ["2.0.0"]);
    assert!(server
        .requests()
        .iter()
        .any(|r| r.path.ends_with("/v1/alpha.zip")));
}

#[test]
fn an_older_version_comes_from_the_listed_repository_or_not_at_all() {
    let server = release_server();
    let c = net_ctx(&server);
    let entry = |url: String, sum: String| {
        manifest_of(serde_json::json!([{
            "id": "alpha", "name": "Alpha", "version": "0.9.0", "priority": 0,
            "sha256": sum, "update_keys": [], "download_url": url
        }]))
    };
    let old = mod_zip("alpha", "0.9.0");
    let tmp = c.fx.tmp.path();

    // Another repository than the index lists: the index's version comes instead.
    let evil = format!("{}/o/evil/releases/download/v0/alpha.zip", server.base);
    let pack = pack_of(tmp, entry(evil, sha(&old)));
    let m = &c.svc.modpack_inspect(&pack).unwrap().mods[0];
    assert_eq!(
        (m.source, m.other_version.as_deref()),
        (ModpackSource::Download, Some("1.0.0"))
    );

    // The listed repository's release, with the wrong checksum: refused, nothing made.
    let url = format!("{}/o/r/releases/download/v0/alpha.zip", server.base);
    let pack = pack_of(tmp, entry(url.clone(), "f".repeat(64)));
    let profiles = c.fx.paths.list_profiles().len();
    c.svc.modpack_import(pack, "Old".into(), None).unwrap();
    assert_eq!(c.import_result().0.unwrap().kind, ErrorKind::Integrity);
    assert_eq!(c.fx.paths.list_profiles().len(), profiles);
    assert!(c.versions("alpha").is_empty());

    // With its checksum: that version, pinned.
    let pack = pack_of(tmp, entry(url, sha(&old)));
    let m = &c.svc.modpack_inspect(&pack).unwrap().mods[0];
    assert_eq!(
        (m.source, m.other_version.as_deref()),
        (ModpackSource::Download, None)
    );
    c.svc.modpack_import(pack, "Old".into(), None).unwrap();
    let (error, output) = c.import_result();
    assert!(error.is_none(), "{error:?}");
    let p = c.fx.paths.get_profile(&output.unwrap()).unwrap();
    assert_eq!(p.pinned_versions["alpha"], "0.9.0");
    assert_eq!(c.versions("alpha"), ["0.9.0"]);
}

#[test]
fn a_pack_or_code_from_a_newer_quartermaster_is_refused() {
    let c = ctx();
    let mut m = manifest_of(serde_json::json!([]));
    m["qm_version"] = "999.0.0".into();
    let pack = pack_of(c.fx.tmp.path(), m.clone());
    let e = c.svc.modpack_inspect(&pack).unwrap_err();
    assert_eq!(e.kind, ErrorKind::InvalidInput);
    assert!(e.message.contains("999.0.0"), "{}", e.message);
    assert!(c.svc.modpack_import(pack, "X".into(), None).is_err());

    // An old-style code carries the pack as it is, in Base64URL.
    let code = format!("QM1-{}", base64url(m.to_string().as_bytes()));
    assert!(c
        .svc
        .profile_code_inspect(&code)
        .unwrap_err()
        .message
        .contains("999.0.0"));
    assert!(c.svc.profile_import_code(&code, "X".into(), None).is_err());
}

/// A carried mod that needs a newer QuarterMaster is named before anything is imported.
#[test]
fn a_carried_mod_this_quartermaster_would_skip_is_named() {
    let c = ctx();
    let m = manifest_of(serde_json::json!([
        { "id": "gamma", "name": "Gamma", "version": "1.0.0", "priority": 10, "update_keys": [] },
        { "id": "delta", "name": "Delta", "version": "1.0.0", "priority": 20, "update_keys": [] }
    ]));
    let path = c.fx.tmp.path().join("gated.qmpack");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts = zip::write::SimpleFileOptions::default();
    for (name, body) in [
        ("qmpack.json", m.to_string()),
        (
            "mods/gamma/mod.json",
            r#"{"id": "gamma", "name": "Gamma", "version": "1.0.0", "min_qm": "999.0.0"}"#.into(),
        ),
        (
            "mods/delta/mod.json",
            r#"{"id": "delta", "name": "Delta", "version": "1.0.0"}"#.into(),
        ),
    ] {
        zip.start_file(name, opts).unwrap();
        zip.write_all(body.as_bytes()).unwrap();
    }
    zip.finish().unwrap();

    let preview = c.svc.modpack_inspect(&path).unwrap();
    let why = |id: &str| {
        preview
            .mods
            .iter()
            .find(|m| m.id == id)
            .unwrap()
            .skipped
            .clone()
    };
    let gamma = why("gamma").expect("gamma needs a newer QuarterMaster");
    assert!(gamma.contains("999.0.0"), "{gamma}");
    assert_eq!(why("delta"), None);
}

/// A download the mod index lists is named too, from the index's `min_qm` and `qm_features`.
#[test]
fn a_download_this_quartermaster_would_skip_is_named() {
    let server = release_server();
    let c = net_ctx(&server);
    let index = serde_json::json!({
        "schema_version": 1, "generated_at": "t",
        "mods": [{ "id": "alpha", "name": "Alpha", "repository": "o/r", "latest_version": "1.0.0",
                   "release_tag": "v1", "asset_name": "alpha.zip",
                   "download_url": format!("{}/o/r/releases/download/v1/alpha.zip", server.base),
                   "sha256": sha(&mod_zip("alpha", "1.0.0")), "min_qm": "999.0.0",
                   "qm_features": ["example_feature"] }]
    });
    std::fs::write(
        c.fx.paths.cache_dir.join("mod-index.json"),
        index.to_string(),
    )
    .unwrap();
    let m = manifest_of(serde_json::json!([
        { "id": "alpha", "name": "Alpha", "version": "1.0.0", "priority": 10, "update_keys": [] }
    ]));
    let pack = pack_of(c.fx.tmp.path(), m);
    let preview = c.svc.modpack_inspect(&pack).unwrap();
    assert_eq!(preview.mods[0].source, ModpackSource::Download);
    let why = preview.mods[0]
        .skipped
        .clone()
        .expect("alpha needs a newer QuarterMaster");
    assert!(
        why.contains("999.0.0") && why.contains("example_feature"),
        "{why}"
    );
}

#[test]
fn a_share_code_downloads_what_the_index_has_and_lists_the_rest() {
    let server = release_server();
    let c = net_ctx(&server);
    c.fx.add_mod("alpha", "1.0.0", &toml("alpha", "1.0.0"));
    c.fx.add_mod("beta", "2.0.0", &toml("beta", "2.0.0"));
    c.use_mods(&["alpha", "beta"]);
    let shared = c.svc.profile_export_code("default").unwrap();
    assert!(shared.code.starts_with("QM2-"), "{}", shared.code);
    assert_eq!(shared.left_out, ["beta"]);

    c.svc.mod_uninstall("alpha").unwrap();
    c.svc.mod_uninstall("beta").unwrap();
    let preview = c.svc.profile_code_inspect(&shared.code).unwrap();
    let sources: Vec<_> = preview.mods.iter().map(|m| m.source).collect();
    assert_eq!(sources, [ModpackSource::Download, ModpackSource::Missing]);

    let slots = c.fx.paths.list_save_profiles();
    c.svc
        .profile_import_code(
            &shared.code,
            "From a friend".into(),
            Some(slots[0].id.clone()),
        )
        .unwrap();
    let (error, output) = c.import_result();
    assert!(error.is_none(), "{error:?}");
    let p = c.fx.paths.get_profile(&output.unwrap()).unwrap();
    assert_eq!(p.name, "From a friend");
    assert_eq!(p.linked_save_profile_id, slots[0].id);
    assert_eq!(p.enabled_mods, ["alpha", "beta"]);
    assert_eq!(
        p.pinned_versions.get("alpha").map(String::as_str),
        Some("1.0.0")
    );
    assert!(!p.pinned_versions.contains_key("beta"));
    assert_eq!(c.versions("alpha"), ["1.0.0"]);
}

fn base64url(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..=chunk.len() {
            out.push(A[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// A pack or share code pinned to an older release downloads it from the index's other
/// versions, with that release's own checksum, and names what it needs.
#[test]
fn an_older_version_comes_from_the_index_versions() {
    let server = release_server();
    let c = net_ctx(&server);
    let index = serde_json::json!({
        "schema_version": 1, "generated_at": "t",
        "mods": [{ "id": "alpha", "name": "Alpha", "repository": "o/r", "latest_version": "2.0.0",
                   "release_tag": "v2", "asset_name": "alpha.zip",
                   "download_url": format!("{}/o/r/releases/download/v2/alpha.zip", server.base),
                   "sha256": "a".repeat(64),
                   "versions": [{ "version": "1.0.0", "release_tag": "v1", "asset_name": "alpha.zip",
                                  "download_url": format!("{}/o/r/releases/download/v1/alpha.zip", server.base),
                                  "sha256": sha(&mod_zip("alpha", "1.0.0")), "min_qm": "999.0.0" }] }]
    });
    std::fs::write(
        c.fx.paths.cache_dir.join("mod-index.json"),
        index.to_string(),
    )
    .unwrap();
    let m = manifest_of(serde_json::json!([
        { "id": "alpha", "name": "Alpha", "version": "1.0.0", "priority": 10, "update_keys": [] }
    ]));
    let pack = pack_of(c.fx.tmp.path(), m);
    let preview = c.svc.modpack_inspect(&pack).unwrap();
    assert_eq!(preview.mods[0].source, ModpackSource::Download);
    let why = preview.mods[0]
        .skipped
        .clone()
        .expect("1.0.0 needs a newer QuarterMaster");
    assert!(why.contains("999.0.0"), "{why}");
}
