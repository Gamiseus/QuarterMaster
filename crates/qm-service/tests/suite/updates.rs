#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use qm_service::net::{check_download_url, NetPolicy};
use qm_service::testing::{seed_updates, FakeProbe, RecordingSink};
use qm_service::{ErrorKind, Loadable, Service, UpdatesReport};
use std::sync::Arc;
use std::time::{Duration, Instant};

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

// ---- mod_update_install ----

use qm_service::{JobId, JobKind, ModUpdateInfo, QmEvent};
use support::http::{json, local_policy, mod_zip, Server};

struct Upd {
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    svc: Service,
}

fn upd(net: NetPolicy) -> Upd {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let probe = Arc::new(FakeProbe::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), probe.clone()).with_net(net);
    Upd { fx, sink, svc }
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

/// A zip of `probe`@1.1.0, the two mods it requires and one it doesn't, each in its folder.
fn bundle_zip() -> Vec<u8> {
    use std::io::Write;
    let mut buf = std::io::Cursor::new(Vec::new());
    let mut zip = zip::ZipWriter::new(&mut buf);
    let opts = zip::write::SimpleFileOptions::default();
    for (id, version, requires) in [
        (
            "probe",
            "1.1.0",
            serde_json::json!({ "helper": ">=0.2.0", "listed": "*" }),
        ),
        ("helper", "0.2.0", serde_json::json!({})),
        ("listed", "0.2.0", serde_json::json!({})),
        ("stranger", "0.2.0", serde_json::json!({})),
    ] {
        let manifest = serde_json::json!({
            "id": id, "name": id, "version": version, "relationships": { "requires": requires }
        });
        zip.start_file(format!("{id}/mod.json"), opts).unwrap();
        zip.write_all(manifest.to_string().as_bytes()).unwrap();
        zip.start_file(format!("{id}/qm.toml"), opts).unwrap();
        zip.write_all(format!("[manifest]\nversion = \"{version}\"\n").as_bytes())
            .unwrap();
    }
    zip.finish().unwrap();
    buf.into_inner()
}

#[test]
fn an_update_brings_the_newer_mods_it_requires_from_its_own_zip() {
    let server = Server::start(|_, _| {
        Some(support::http::http(
            "200 OK",
            "application/zip",
            &bundle_zip(),
        ))
    });
    let u = upd(local_policy(&server.base));
    for (id, version) in [("probe", "1.0.0"), ("helper", "0.1.0"), ("listed", "0.1.0")] {
        u.add_mod(id, version);
    }
    // The old versions stay installed: the active profile has to move to the new helper too.
    let mut settings = u.fx.paths.load_settings();
    settings.keep_old_mod_versions = true;
    u.fx.paths.save_settings(&settings).unwrap();
    let offer = |id: &str, installed: &str, latest: &str| ModUpdateInfo {
        mod_id: id.into(),
        installed_version: installed.into(),
        latest_version: latest.into(),
        update_available: true,
        download_url: Some(format!("{}/dl/bundle.zip", server.base)),
        ..Default::default()
    };
    seed_updates(
        &u.svc,
        UpdatesReport {
            mods: vec![
                offer("probe", "1.0.0", "1.1.0"),
                offer("listed", "0.1.0", "0.2.0"),
            ],
            ..Default::default()
        },
    );
    let id = u.svc.mod_update_install("probe").unwrap();
    let (error, output) = u.finish(id);
    assert!(error.is_none(), "{error:?}");
    assert_eq!(output.as_deref(), Some("1.1.0"));
    let lib = &u.fx.paths.library_dir;
    assert!(lib.join("helper/0.2.0").is_dir());
    assert!(!u.active().pinned_versions.contains_key("helper"));
    // It has an update of its own, which the player takes or not.
    assert!(!lib.join("listed/0.2.0").exists());
    assert!(!lib.join("stranger").exists());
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

// ---- releases newer than the mod index ----

impl Upd {}
