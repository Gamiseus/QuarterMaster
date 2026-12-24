#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_service::net::{check_download_url, NetPolicy};
use qm_service::testing::{seed_catalog, seed_updates, FakeProbe, RecordingSink};
use qm_service::{
    CatalogEntry, CatalogQuery, CatalogResult, ErrorKind, Loadable, Service, UpdatesReport,
};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn svc() -> (support::Fixture, Service) {
    let fx = support::Fixture::new();
    let s = Service::new(
        fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    (fx, s)
}

#[test]
fn check_download_url_allows_github_release_assets() {
    for url in [
        "https://github.com/owner/repo/releases/download/v1.0.0/mod.zip",
        "https://objects.githubusercontent.com/github-production-release-asset/1/2",
        "https://release-assets.githubusercontent.com/github-production-release-asset/1/2",
        "https://codeload.github.com/owner/repo/zip/refs/heads/main",
        "https://GitHub.com/owner/repo/archive/refs/heads/main.zip",
    ] {
        check_download_url(url).unwrap_or_else(|e| panic!("{url}: {e}"));
    }
}

#[test]
fn check_download_url_rejects_http_and_other_hosts() {
    for url in [
        "http://github.com/x",
        "https://evil.example/x",
        "https://github.com.evil.example/x",
        "https://user@evil.example/github.com/x",
        "https://github.com:8443/x",
        "ftp://github.com/x",
        "github.com/x",
        "",
    ] {
        let err = check_download_url(url).expect_err(url);
        assert_eq!(err.kind, ErrorKind::InvalidInput, "{url}");
    }
}

#[test]
fn catalog_install_rejects_before_spawning_job() {
    let (_fx, s) = svc();
    let err = s
        .catalog_install("https://evil.example/mod.zip", None)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    // Nothing was offered, so there is nothing to download.
    let err = s.launcher_update_install().unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(s.jobs().list().is_empty());
}

fn eventually<T>(f: impl Fn() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(v) = f() {
            return v;
        }
        assert!(Instant::now() < deadline, "timed out waiting for Ready");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn updates_get_miss_is_loading_then_fills_offline() {
    let (fx, s) = svc();
    // A fresh ETag cache: startup would skip the refresh, so the miss must schedule it.
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    std::fs::write(fx.paths.cache_dir.join("update-etags.json"), "{}").unwrap();
    let start = Instant::now();
    let got = s.updates_get();
    assert!(start.elapsed() < Duration::from_millis(50));
    assert!(matches!(got, Loadable::Loading));
    let report = eventually(|| match s.updates_get() {
        Loadable::Ready(r) => Some(r),
        _ => None,
    });
    assert!(report.mods.is_empty());
}

#[test]
fn catalog_get_miss_fills_from_the_stored_index() {
    let (fx, s) = svc();
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    // The site is unreachable (network denied): the stored copy of the index is the catalog.
    let disk = serde_json::json!({
        "schema_version": 1, "generated_at": "t",
        "mods": [{ "id": "disk", "name": "From disk", "repository": "o/disk", "latest_version": "1.0.0",
                   "download_url": "https://github.com/o/disk/releases/download/v1.0.0/disk.zip",
                   "sha256": "a".repeat(64) }]
    });
    std::fs::write(fx.paths.cache_dir.join("mod-index.json"), disk.to_string()).unwrap();
    assert!(matches!(
        s.catalog_get(q(None, None, None)),
        Loadable::Loading
    ));
    // Repeated misses while loading join the running pass.
    assert!(matches!(
        s.catalog_get(q(None, None, None)),
        Loadable::Loading | Loadable::Ready(_)
    ));
    let got = eventually(|| match s.catalog_get(q(None, None, None)) {
        Loadable::Ready(r) => Some(r),
        _ => None,
    });
    assert_eq!(
        got.catalog.iter().map(|e| e.id.clone()).collect::<Vec<_>>(),
        vec!["disk", "nexus_mudandblood"]
    );
    assert!(got.offline);
    assert!(s.jobs().wait_idle(Duration::from_secs(10)));
}

fn entry(id: &str, name: &str, desc: &str, topics: &[&str], source: &str) -> CatalogEntry {
    CatalogEntry {
        id: id.into(),
        name: name.into(),
        description: desc.into(),
        topics: topics.iter().map(|t| t.to_string()).collect(),
        source_type: source.into(),
        ..Default::default()
    }
}

fn ids(r: Loadable<CatalogResult>) -> Vec<String> {
    match r {
        Loadable::Ready(c) => {
            assert_eq!(c.total_count as usize, c.catalog.len());
            c.catalog.into_iter().map(|e| e.id).collect()
        }
        Loadable::Loading => panic!("catalog loading"),
    }
}

fn q(text: Option<&str>, topic: Option<&str>, source: Option<&str>) -> CatalogQuery {
    CatalogQuery {
        text: text.map(String::from),
        topic: topic.map(String::from),
        source: source.map(String::from),
    }
}

#[test]
fn catalog_get_filters_locally() {
    let (_fx, s) = svc();
    seed_catalog(
        &s,
        CatalogResult {
            catalog: vec![
                entry(
                    "a",
                    "Better Medics",
                    "Heals faster",
                    &["medic", "quartermaster-mod"],
                    "GitHub",
                ),
                entry(
                    "b",
                    "Nexus hub",
                    "Community mods",
                    &["nexusmods"],
                    "NexusMods",
                ),
            ],
            total_count: 2,
            ..Default::default()
        },
    );
    assert_eq!(ids(s.catalog_get(q(None, None, None))), vec!["a", "b"]);
    assert_eq!(ids(s.catalog_get(q(Some("MEDICS"), None, None))), vec!["a"]);
    assert_eq!(
        ids(s.catalog_get(q(Some("community"), None, None))),
        vec!["b"]
    );
    assert_eq!(
        ids(s.catalog_get(q(Some("nexusmods"), None, None))),
        vec!["b"]
    );
    assert_eq!(ids(s.catalog_get(q(None, Some("medic"), None))), vec!["a"]);
    assert_eq!(
        ids(s.catalog_get(q(None, Some("med"), None))),
        Vec::<String>::new()
    );
    assert_eq!(
        ids(s.catalog_get(q(None, None, Some("NexusMods")))),
        vec!["b"]
    );
    assert_eq!(
        ids(s.catalog_get(q(Some("heals"), None, Some("NexusMods")))),
        Vec::<String>::new()
    );
    assert!(s.jobs().list().is_empty());
}

#[test]
fn catalog_entry_counts_saturate_instead_of_failing() {
    let raw = serde_json::json!({
        "catalog": [{ "id": "a", "stargazers_count": 5_000_000_000u64, "forks_count": 7 }],
        "total_count": 1
    });
    let r: CatalogResult = serde_json::from_value(raw).unwrap();
    assert_eq!(r.catalog[0].stargazers_count, u32::MAX);
    assert_eq!(r.catalog[0].forks_count, 7);
}

#[test]
fn catalog_installed_flag_ignores_empty_update_keys() {
    let (fx, s) = svc();
    fx.add_mod("probe", "1.0.0", "[manifest]\nversion = \"1.0.0\"\n");
    let mut mods = fx.paths.list_installed_mods();
    mods[0].manifest.update_keys = vec![String::new()];
    qm_service::testing::seed_mods(&s, mods);
    seed_catalog(
        &s,
        CatalogResult {
            catalog: vec![
                CatalogEntry {
                    id: "x".into(),
                    name: "Other".into(),
                    update_key: Some(String::new()),
                    ..Default::default()
                },
                CatalogEntry {
                    id: "p".into(),
                    name: "PROBE".into(),
                    ..Default::default()
                },
            ],
            total_count: 2,
            ..Default::default()
        },
    );
    let Loadable::Ready(r) = s.catalog_get(q(None, None, None)) else {
        panic!("catalog loading")
    };
    assert!(!r.catalog[0].installed);
    assert!(r.catalog[1].installed);
    assert_eq!(r.catalog[1].installed_version.as_deref(), Some("1.0.0"));
}

#[test]
fn catalog_installed_version_is_this_mods_in_a_repository_of_several() {
    // Two mods released from one repository, each its own zip: the card shows each one's version.
    let (fx, s) = svc();
    fx.add_mod_with_priority(
        "pathing",
        "1.2.0",
        "[manifest]\nversion = \"1.2.0\"\n",
        Some(20),
    );
    fx.add_mod_with_priority(
        "tactics",
        "2.1.1",
        "[manifest]\nversion = \"2.1.1\"\n",
        Some(50),
    );
    let mut mods = fx.paths.list_installed_mods();
    for m in &mut mods {
        let asset = if m.manifest.id == "pathing" {
            "Pathing.zip"
        } else {
            "Tactics.zip"
        };
        m.manifest.update_keys = vec![format!("GitHub:o/several#{asset}")];
    }
    qm_service::testing::seed_mods(&s, mods);
    let card = |id: &str, name: &str, asset: &str| CatalogEntry {
        id: id.into(),
        name: name.into(),
        repo_full_name: "o/several".into(),
        update_key: Some(format!("GitHub:o/several#{asset}")),
        ..Default::default()
    };
    seed_catalog(
        &s,
        CatalogResult {
            catalog: vec![
                card("tactics", "Tactics Listed", "Tactics.zip"),
                card("other", "Other Listed", "Other.zip"),
            ],
            total_count: 2,
            ..Default::default()
        },
    );
    let Loadable::Ready(r) = s.catalog_get(q(None, None, None)) else {
        panic!("catalog loading")
    };
    assert_eq!(r.catalog[0].installed_version.as_deref(), Some("2.1.1"));
    assert!(!r.catalog[1].installed);
}

#[test]
fn production_policy_reads_the_index_and_github_only() {
    let prod = NetPolicy::production();
    assert_eq!(
        prod.index_url,
        "https://gamiseus.github.io/api/v1/index.json"
    );
    assert!((prod.allow_index)(&prod.index_url).is_ok());
    assert!((prod.allow_index)("https://api.github.com/repos/o/r").is_err());
    assert!((prod.allow_download)("https://github.com/o/r/releases/latest").is_ok());
    assert!((prod.allow_download)("https://api.github.com/x").is_err());
}

// ---- mod_update_install ----

use qm_service::{JobId, JobKind, ModUpdateInfo, QmEvent};
use support::http::{json, local_policy, mod_zip, Server};

struct Upd {
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    probe: Arc<FakeProbe>,
    svc: Service,
}

fn upd(net: NetPolicy) -> Upd {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), probe.clone()).with_net(net);
    Upd {
        fx,
        sink,
        probe,
        svc,
    }
}

impl Upd {
    /// Install `id`@`version` with a GitHub update key, enabled in the active profile.
    fn add_mod(&self, id: &str, version: &str) {
        let dir = self
            .fx
            .tmp
            .path()
            .join("upd_mods")
            .join(format!("{id}-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest = serde_json::json!({
            "id": id, "name": id, "version": version, "update_keys": ["GitHub:o/r"]
        });
        std::fs::write(dir.join("mod.json"), manifest.to_string()).unwrap();
        std::fs::write(
            dir.join("qm.toml"),
            format!("[manifest]\nversion = \"{version}\"\n"),
        )
        .unwrap();
        self.fx
            .paths
            .import_mod_from_path(&dir, None, false)
            .unwrap();
        let mut p = self.active();
        if !p.enabled_mods.iter().any(|m| m == id) {
            p.enabled_mods.push(id.to_string());
        }
        self.fx.paths.save_profile(&p).unwrap();
    }

    fn active(&self) -> qm_manager::profiles::ModProfile {
        let id = self.fx.paths.load_settings().active_profile_id;
        self.fx.paths.get_profile(&id).unwrap()
    }

    fn seed_update(&self, id: &str, installed: &str, latest: &str, url: Option<&str>) {
        seed_updates(
            &self.svc,
            UpdatesReport {
                mods: vec![ModUpdateInfo {
                    mod_id: id.into(),
                    name: id.into(),
                    installed_version: installed.into(),
                    latest_version: latest.into(),
                    update_available: url.is_some(),
                    update_key: "GitHub:o/r".into(),
                    download_url: url.map(String::from),
                    ..Default::default()
                }],
                ..Default::default()
            },
        );
    }

    /// Wait for job `id`; returns `(error, output)`.
    fn finish(&self, id: JobId) -> (Option<qm_service::QmError>, Option<String>) {
        assert!(self.svc.jobs().wait_for(id, Duration::from_secs(30)));
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(30)));
        self.sink
            .events()
            .into_iter()
            .find_map(|e| match e {
                QmEvent::JobFinished {
                    id: got,
                    kind: JobKind::ModUpdateInstall,
                    error,
                    output,
                } if got == id => Some((error, output)),
                _ => None,
            })
            .expect("no ModUpdateInstall finished")
    }
}

/// Serves `/dl/probe.zip` (a zip of `zip_id`@1.1.0) and a `releases/latest` naming it.
fn update_server(zip_id: &'static str) -> Server {
    Server::start(move |base, req| {
        if req.path.starts_with("/dl/") {
            Some(support::http::http(
                "200 OK",
                "application/zip",
                &mod_zip(zip_id, "1.1.0"),
            ))
        } else if req.path.ends_with("/releases/latest") {
            let location = format!("{base}/o/r/releases/tag/v1.1.0");
            Some(format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes())
        } else if req.path.contains("/codeload/") {
            Some(support::http::http(
                "200 OK",
                "application/zip",
                &mod_zip(zip_id, "1.1.0"),
            ))
        } else {
            Some(json("404 Not Found", "{}"))
        }
    })
}

#[test]
fn update_install_refused_while_running() {
    let u = upd(NetPolicy::deny_all());
    u.add_mod("probe", "1.0.0");
    u.seed_update(
        "probe",
        "1.0.0",
        "1.1.0",
        Some("https://github.com/o/r/x.zip"),
    );
    u.probe.set_running(Some(42));
    let err = u.svc.mod_update_install("probe").unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);
    assert!(u.svc.jobs().list().is_empty());
}

#[test]
fn update_install_rejects_bad_ids_and_missing_mods() {
    let u = upd(NetPolicy::deny_all());
    for id in ["", "..", "a/b", "a\\b", "c:x"] {
        assert_eq!(
            u.svc.mod_update_install(id).unwrap_err().kind,
            ErrorKind::InvalidInput,
            "{id}"
        );
    }
    assert_eq!(
        u.svc.mod_update_install("ghost").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert!(u.svc.jobs().list().is_empty());
}

#[test]
fn update_install_rejects_workspace_linked() {
    let u = upd(NetPolicy::deny_all());
    u.add_mod("probe", "1.0.0");
    let mut mods = u.fx.paths.list_installed_mods();
    mods[0].is_workspace_linked = true;
    qm_service::testing::seed_mods(&u.svc, mods);
    u.seed_update(
        "probe",
        "1.0.0",
        "1.1.0",
        Some("https://github.com/o/r/x.zip"),
    );
    let err = u.svc.mod_update_install("probe").unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(
        err.message,
        "This mod is linked to your workspace and updates from there."
    );
    assert!(u.svc.jobs().list().is_empty());
}

#[test]
fn update_install_without_update_is_invalid() {
    let u = upd(NetPolicy::deny_all());
    u.add_mod("probe", "1.0.0");
    // No cached report at all.
    let err = u.svc.mod_update_install("probe").unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert_eq!(err.message, "No update is available for this mod.");
    // A report without an update.
    u.seed_update("probe", "1.0.0", "1.0.0", None);
    let err = u.svc.mod_update_install("probe").unwrap_err();
    assert_eq!(err.message, "No update is available for this mod.");
    assert!(u
        .svc
        .jobs()
        .list()
        .iter()
        .all(|j| j.kind != JobKind::ModUpdateInstall));
}

#[test]
fn update_install_points_active_profile_at_new_version() {
    let server = update_server("probe");
    let u = upd(local_policy(&server.base));
    u.add_mod("probe", "1.0.0");
    // Keeping the old version: other profiles stay on it.
    let mut settings = u.fx.paths.load_settings();
    settings.keep_old_mod_versions = true;
    u.fx.paths.save_settings(&settings).unwrap();
    let active = u.active();
    u.fx.paths
        .clone_profile(&active.id, "other", "Other")
        .unwrap();
    u.seed_update(
        "probe",
        "1.0.0",
        "1.1.0",
        Some(&format!("{}/dl/probe.zip", server.base)),
    );
    let id = u.svc.mod_update_install("probe").unwrap();
    let (error, output) = u.finish(id);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(output.as_deref(), Some("1.1.0"));

    assert!(!u.active().pinned_versions.contains_key("probe"));
    let other = u.fx.paths.get_profile("other").unwrap();
    assert_eq!(
        other.pinned_versions.get("probe").map(String::as_str),
        Some("1.0.0")
    );
    let lib = u.fx.paths.library_dir.join("probe");
    assert!(lib.join("1.0.0").is_dir());
    assert!(lib.join("1.1.0").is_dir());

    let Loadable::Ready(report) = u.svc.updates_get() else {
        panic!("updates report dropped")
    };
    assert_eq!(report.mods[0].installed_version, "1.1.0");
    assert!(!report.mods[0].update_available);
}

#[test]
fn update_install_wrong_mod_in_archive_keeps_pin() {
    let server = update_server("other_mod");
    let u = upd(local_policy(&server.base));
    u.add_mod("probe", "1.0.0");
    let mut p = u.active();
    p.pinned_versions.insert("probe".into(), "1.0.0".into());
    u.fx.paths.save_profile(&p).unwrap();
    u.seed_update(
        "probe",
        "1.0.0",
        "1.1.0",
        Some(&format!("{}/dl/probe.zip", server.base)),
    );
    let id = u.svc.mod_update_install("probe").unwrap();
    let (error, _) = u.finish(id);
    let error = error.expect("the install must fail");
    assert_eq!(error.kind, ErrorKind::InvalidInput);
    assert_eq!(error.message, "The download does not contain probe.");
    assert_eq!(
        u.active().pinned_versions.get("probe").map(String::as_str),
        Some("1.0.0")
    );
    assert!(!u.fx.paths.library_dir.join("other_mod").exists());
}

#[test]
fn update_install_makes_no_network_check() {
    let server = update_server("probe");
    let u = upd(local_policy(&server.base));
    u.add_mod("probe", "1.0.0");
    // A real pass fills the report (and the download URL) from the local server.
    u.svc.updates_refresh();
    assert!(u.svc.jobs().wait_idle(Duration::from_secs(30)));
    let Loadable::Ready(report) = u.svc.updates_get() else {
        panic!("no report")
    };
    assert!(report.mods[0].update_available);
    let checks = |s: &Server| {
        s.requests()
            .iter()
            .filter(|r| r.path.ends_with("/releases/latest"))
            .count()
    };
    let before = checks(&server);
    // One for the mod, one for QuarterMaster itself.
    assert_eq!(before, 2);
    let id = u.svc.mod_update_install("probe").unwrap();
    let (error, output) = u.finish(id);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(output.as_deref(), Some("1.1.0"));
    assert_eq!(checks(&server), before, "no update check after the install");
    let Loadable::Ready(report) = u.svc.updates_get() else {
        panic!("updates report dropped")
    };
    assert!(!report.mods[0].update_available);
}

// ---- catalog ----

#[test]
fn update_install_moves_every_profile_and_removes_the_old_version_by_default() {
    let server = update_server("probe");
    let u = upd(local_policy(&server.base));
    u.add_mod("probe", "1.0.0");
    let active = u.active();
    u.fx.paths
        .clone_profile(&active.id, "other", "Other")
        .unwrap();
    u.seed_update(
        "probe",
        "1.0.0",
        "1.1.0",
        Some(&format!("{}/dl/probe.zip", server.base)),
    );
    let id = u.svc.mod_update_install("probe").unwrap();
    let (error, _) = u.finish(id);
    assert!(error.is_none(), "{error:?}");
    let lib = u.fx.paths.library_dir.join("probe");
    assert!(!lib.join("1.0.0").exists());
    assert!(lib.join("1.1.0").is_dir());
    for profile in [u.active(), u.fx.paths.get_profile("other").unwrap()] {
        assert!(!profile.pinned_versions.contains_key("probe"));
        assert!(profile.enabled_mods.iter().any(|m| m == "probe"));
    }
}

// ---- QuarterMaster's own update ----

const LAUNCHER_ZIP_PATH: &str =
    "/Gamiseus/QuarterMaster/releases/download/v99.0.0/QuarterMaster_99.0.0.zip";

/// A release zip: the launcher, and the loader unless `with_loader` is false.
fn launcher_zip(with_loader: bool) -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("qm-launcher.exe", opts).unwrap();
        zip.write_all(b"MZ new launcher").unwrap();
        if with_loader {
            zip.start_file("qm_winmm.dll", opts).unwrap();
            zip.write_all(b"MZ new loader").unwrap();
        }
        zip.start_file("README.txt", opts).unwrap();
        zip.write_all(b"notes").unwrap();
        zip.finish().unwrap();
    }
    buf.into_inner()
}

/// The tests' release key (the launcher trusts its public half through `signed_policy`).
fn test_key() -> ed25519_compact::KeyPair {
    ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([7; 32]))
}

/// `<zip>.sig` as a release publishes it: the signature in hex and a newline.
fn sig_of(zip: &[u8]) -> String {
    let sig = test_key().sk.sign(zip, None);
    let hex: String = sig.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    format!("{hex}\n")
}

fn signed_policy(base: &str) -> NetPolicy {
    let mut net = local_policy(base);
    net.release_key = *test_key().pk;
    net
}

/// github.com for QuarterMaster's repository: the latest release is `tag`, its zip is `zip`,
/// and `sig` is the published signature file (none: 404).
fn launcher_server(tag: &'static str, zip: Vec<u8>, sig: Option<String>) -> Server {
    Server::start(move |base, req| {
        if req.path == "/Gamiseus/QuarterMaster/releases/latest" {
            let location = format!("{base}/Gamiseus/QuarterMaster/releases/tag/{tag}");
            Some(format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes())
        } else if req.path == format!("{LAUNCHER_ZIP_PATH}.sig") {
            Some(match &sig {
                Some(s) => support::http::http("200 OK", "text/plain", s.as_bytes()),
                None => json("404 Not Found", "{}"),
            })
        } else if req.path == LAUNCHER_ZIP_PATH {
            Some(support::http::http("200 OK", "application/zip", &zip))
        } else {
            Some(json("404 Not Found", "{}"))
        }
    })
}

impl Upd {
    /// A check that asks the network, then the report.
    fn checked(&self) -> UpdatesReport {
        let id = self.svc.updates_refresh();
        assert!(self.svc.jobs().wait_for(id, Duration::from_secs(30)));
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(30)));
        eventually(|| match self.svc.updates_get() {
            Loadable::Ready(r) => Some(r),
            _ => None,
        })
    }

    /// Wait for the launcher download `id`; returns `(error, output)`.
    fn finish_launcher(&self, id: JobId) -> (Option<qm_service::QmError>, Option<String>) {
        assert!(self.svc.jobs().wait_for(id, Duration::from_secs(30)));
        self.sink
            .events()
            .into_iter()
            .find_map(|e| match e {
                QmEvent::JobFinished {
                    id: got,
                    kind: JobKind::LauncherUpdateDownload,
                    error,
                    output,
                } if got == id => Some((error, output)),
                _ => None,
            })
            .expect("no LauncherUpdateDownload finished")
    }

    fn staged(&self, name: &str) -> Option<Vec<u8>> {
        std::fs::read(self.fx.paths.cache_dir.join("updates").join(name)).ok()
    }
}

#[test]
fn a_newer_quartermaster_release_is_offered() {
    let server = launcher_server("v99.0.0", launcher_zip(true), None);
    let u = upd(local_policy(&server.base));
    let report = u.checked();
    assert!(report.launcher.update_available);
    assert_eq!(report.launcher.latest_version, "99.0.0");
    assert_eq!(report.launcher.release_tag, "v99.0.0");

    // The stored result is used by a check that does not ask the network.
    let offline = Service::new(
        u.fx.paths.clone(),
        Arc::new(RecordingSink::new()),
        Arc::new(FakeProbe::new()),
    )
    .with_net(NetPolicy::deny_all());
    let report = eventually(|| match offline.updates_get() {
        Loadable::Ready(r) => Some(r),
        _ => None,
    });
    assert!(report.launcher.update_available);
}

#[test]
fn an_older_or_equal_quartermaster_release_is_not_an_update() {
    let server = launcher_server("v0.1.0", launcher_zip(true), None);
    let u = upd(local_policy(&server.base));
    let report = u.checked();
    assert!(!report.launcher.update_available);
    assert_eq!(report.launcher.latest_version, "0.1.0");
    assert_eq!(
        u.svc.launcher_update_install().unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn the_quartermaster_update_stages_the_launcher_and_the_loader() {
    let zip = launcher_zip(true);
    let sig = sig_of(&zip);
    let server = launcher_server("v99.0.0", zip, Some(sig));
    let u = upd(signed_policy(&server.base));
    u.checked();
    let id = u.svc.launcher_update_install().unwrap();
    let (error, output) = u.finish_launcher(id);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(output.as_deref(), Some("99.0.0"));
    assert_eq!(
        u.staged("qm-launcher-new.exe").as_deref(),
        Some(&b"MZ new launcher"[..])
    );
    assert_eq!(
        u.staged("qm_winmm-new.dll").as_deref(),
        Some(&b"MZ new loader"[..])
    );
    assert!(u.fx.paths.launcher_update_staged());
}

/// An update whose signature file is `sig` (none: 404) is refused and stages nothing.
fn refused_with(sig: Option<String>) {
    let server = launcher_server("v99.0.0", launcher_zip(true), sig);
    let u = upd(signed_policy(&server.base));
    u.checked();
    let id = u.svc.launcher_update_install().unwrap();
    let (error, _) = u.finish_launcher(id);
    assert_eq!(error.map(|e| e.kind), Some(ErrorKind::Integrity));
    assert!(u.staged("qm-launcher-new.exe").is_none());
    assert!(u.staged("qm_winmm-new.dll").is_none());
    assert!(!u.fx.paths.launcher_update_staged());
}

#[test]
fn a_quartermaster_update_without_a_signature_is_refused() {
    refused_with(None);
}

#[test]
fn a_quartermaster_update_with_a_malformed_signature_is_refused() {
    refused_with(Some("not a signature\n".into()));
}

#[test]
fn a_quartermaster_update_signed_for_other_bytes_is_refused() {
    refused_with(Some(sig_of(b"another zip")));
}

#[test]
fn a_quartermaster_update_signed_with_another_key_is_refused() {
    let zip = launcher_zip(true);
    let other = ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([9; 32]));
    let hex: String = other
        .sk
        .sign(&zip, None)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    refused_with(Some(format!("{hex}\n")));
}

#[test]
fn a_quartermaster_release_without_the_loader_stages_nothing() {
    let zip = launcher_zip(false);
    let sig = sig_of(&zip);
    let server = launcher_server("v99.0.0", zip, Some(sig));
    let u = upd(signed_policy(&server.base));
    u.checked();
    // A launcher staged earlier must not be swapped in on its own afterwards.
    let updates = u.fx.paths.cache_dir.join("updates");
    std::fs::create_dir_all(&updates).unwrap();
    std::fs::write(updates.join("qm-launcher-new.exe"), b"MZ stale").unwrap();
    let id = u.svc.launcher_update_install().unwrap();
    let (error, _) = u.finish_launcher(id);
    let error = error.expect("refused");
    assert!(error.message.contains("qm_winmm.dll"), "{}", error.message);
    assert!(u.staged("qm-launcher-new.exe").is_none());
    assert!(!u.fx.paths.launcher_update_staged());
}

#[test]
fn the_quartermaster_update_is_refused_while_the_game_runs() {
    let server = launcher_server("v99.0.0", launcher_zip(true), None);
    let u = upd(local_policy(&server.base));
    u.checked();
    u.probe.set_running(Some(support::FAKE_PID));
    assert_eq!(
        u.svc.launcher_update_install().unwrap_err().kind,
        ErrorKind::GameRunning
    );
}

#[test]
fn launcher_update_waits_for_an_install() {
    let (_fx, s) = svc();
    // No update is staged: without the install check this would fail with not found.
    let gate = qm_service::testing::hold_install_lock(&s);
    assert_eq!(
        s.launcher_update_apply().unwrap_err().kind,
        ErrorKind::Conflict
    );
    drop(gate);
}

// ---- releases newer than the mod index ----

/// A mod index entry of repository `repo` at release `tag`.
fn index_entry(
    id: &str,
    repo: &str,
    version: &str,
    tag: &str,
    asset: &str,
    base: &str,
) -> serde_json::Value {
    serde_json::json!({
        "id": id, "name": id, "repository": repo, "latest_version": version, "release_tag": tag,
        "asset_name": asset, "sha256": "0".repeat(64),
        "download_url": format!("{base}/{repo}/releases/download/{tag}/{asset}"),
    })
}

impl Upd {
    /// Install `id`@`version` from `key`, enabled in the active profile.
    fn add_mod_from(&self, id: &str, version: &str, key: &str) {
        let dir = self
            .fx
            .tmp
            .path()
            .join("fresh_mods")
            .join(format!("{id}-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest =
            serde_json::json!({ "id": id, "name": id, "version": version, "update_keys": [key] });
        std::fs::write(dir.join("mod.json"), manifest.to_string()).unwrap();
        std::fs::write(
            dir.join("qm.toml"),
            format!("[manifest]\nversion = \"{version}\"\n"),
        )
        .unwrap();
        self.fx
            .paths
            .import_mod_from_path(&dir, None, false)
            .unwrap();
        let mut p = self.active();
        p.enabled_mods.push(id.to_string());
        self.fx.paths.save_profile(&p).unwrap();
    }
}

#[test]
fn a_release_out_before_the_index_names_it_is_offered() {
    use std::sync::atomic::{AtomicBool, Ordering};
    let alpha_zip = mod_zip("alpha", "1.1.0");
    let alpha_sha = qm_schema::sha256_hex(&alpha_zip);
    let caught_up = Arc::new(AtomicBool::new(false));
    let site = caught_up.clone();
    let server = Server::start(move |base, req| {
        let redirect = |to: String| {
            Some(format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes())
        };
        match req.path.as_str() {
            "/api/v1/index.json" => {
                // The site's index names t1 (later t2, caught up) for o/several, v1.0.0 for o/solo.
                let (tag, v) = if site.load(Ordering::SeqCst) {
                    ("t2", "1.1.0")
                } else {
                    ("t1", "1.0.0")
                };
                let mods = vec![
                    index_entry("alpha", "o/several", v, tag, "Alpha.zip", base),
                    index_entry("beta", "o/several", "1.0.0", tag, "Beta.zip", base),
                    index_entry("solo", "o/solo", "1.0.0", "v1.0.0", "Solo.zip", base),
                    index_entry("gamma", "o/several", "1.0.0", tag, "Gamma.zip", base),
                ];
                let body = serde_json::json!({ "schema_version": 1, "generated_at": "then", "mods": mods });
                Some(json("200 OK", &body.to_string()))
            }
            "/o/several/releases/latest" => redirect(format!("{base}/o/several/releases/tag/t2")),
            "/o/solo/releases/latest" => redirect(format!("{base}/o/solo/releases/tag/v2.0.0")),
            // t2 holds a new alpha; beta is not in it.
            "/o/several/releases/download/t2/qm-release-index.json" => {
                let rel = serde_json::json!({
                    "schema_version": 1, "generated_at": "now", "repository": "o/several", "release_tag": "t2",
                    "mods": { "alpha": { "id": "alpha", "name": "Alpha", "version": "1.1.0",
                        "asset_name": "Alpha.zip", "sha256": alpha_sha, "size_bytes": alpha_zip.len() } },
                });
                Some(json("200 OK", &rel.to_string()))
            }
            "/o/several/releases/download/t2/Alpha.zip" => {
                Some(support::http::http("200 OK", "application/zip", &alpha_zip))
            }
            _ => Some(json("404 Not Found", "{}")),
        }
    });
    let u = upd(local_policy(&server.base));
    u.add_mod_from("alpha", "1.0.0", "GitHub:o/several#Alpha.zip");
    u.add_mod_from("beta", "1.0.0", "GitHub:o/several#Beta.zip");
    u.add_mod_from("solo", "1.0.0", "GitHub:o/solo#Solo.zip");
    // Installed newer than any release names (a build of the author's own, say).
    u.add_mod_from("gamma", "3.0.0", "GitHub:o/several#Gamma.zip");

    let report = u.checked();
    let of = |id: &str| report.mods.iter().find(|m| m.mod_id == id).unwrap().clone();
    let alpha = of("alpha");
    assert!(alpha.update_available, "{alpha:?}");
    assert_eq!(alpha.latest_version, "1.1.0");
    assert_eq!(
        alpha.download_url.as_deref(),
        Some(format!("{}/o/several/releases/download/t2/Alpha.zip", server.base).as_str())
    );
    // Not in the newer release: the index's own entry stands.
    assert!(!of("beta").update_available);
    // One mod, no release index: its tag is its version.
    let solo = of("solo");
    assert!(
        solo.update_available && solo.latest_version == "2.0.0",
        "{solo:?}"
    );

    // Browse lists the newer release too, without asking GitHub.
    let warm = u.svc.warm_mods();
    assert!(u.svc.jobs().wait_for(warm, Duration::from_secs(30)));
    let catalog = eventually(|| match u.svc.catalog_get(CatalogQuery::default()) {
        Loadable::Ready(r) => Some(r),
        _ => None,
    });
    let card = catalog.catalog.iter().find(|e| e.id == "alpha").unwrap();
    assert_eq!(card.latest_version.as_deref(), Some("1.1.0"));
    assert!(!card.installed_newer);
    // The release the index names is still one to pick.
    let picks: Vec<&str> = card.versions.iter().map(|v| v.version.as_str()).collect();
    assert_eq!(picks, ["1.1.0", "1.0.0"]);
    let gamma = catalog.catalog.iter().find(|e| e.id == "gamma").unwrap();
    assert!(
        gamma.installed_newer,
        "Browse marks an install that would go back: {gamma:?}"
    );

    // The update installs, its download checked against the release index's checksum.
    let id = u.svc.mod_update_install("alpha").unwrap();
    let (error, output) = u.finish(id);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(output.as_deref(), Some("1.1.0"));

    // The site's index catches up: the release found earlier is no longer laid over it.
    caught_up.store(true, Ordering::SeqCst);
    let report = u.checked();
    let alpha = report.mods.iter().find(|m| m.mod_id == "alpha").unwrap();
    assert_eq!(alpha.latest_version, "1.1.0");
    assert!(!alpha.update_available);
}
