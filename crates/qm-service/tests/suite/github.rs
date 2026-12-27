#![allow(clippy::unwrap_used, clippy::expect_used)]
//! Token-free update checks and the catalog: the mod index on the site, and
//! github.com's latest-release redirect for mods the index does not list. A local server
//! stands in for both; nothing here may ever ask the REST API (`/repos/`, `/search/`).
use crate::support;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{
    CatalogQuery, ErrorKind, JobKind, Loadable, ModUpdateInfo, QmEvent, Service, UpdatesReport,
};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use support::http::{http, local_policy, mod_zip, Req, Server};

fn redirect(location: &str) -> Vec<u8> {
    format!("HTTP/1.1 302 Found\r\nLocation: {location}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn status(line: &str) -> Vec<u8> {
    format!("HTTP/1.1 {line}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn index_json(base: &str, entries: &[(&str, &str, &str)]) -> String {
    let mods: Vec<_> = entries
        .iter()
        .map(|(id, version, sha)| {
            serde_json::json!({
                "id": id, "name": id, "repository": format!("o/{id}"), "latest_version": version,
                "release_tag": format!("v{version}"), "asset_name": format!("{id}.zip"),
                "download_url": format!("{base}/dl/{id}.zip"), "sha256": sha, "listing": "registered",
                "summary": format!("{id} summary")
            })
        })
        .collect();
    serde_json::json!({ "schema_version": 1, "generated_at": "2026-11-06T00:00:00Z", "mods": mods })
        .to_string()
}

struct Ctx {
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    svc: Service,
}

fn ctx(server: &Server) -> Ctx {
    let fx = support::Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(local_policy(&server.base));
    Ctx { fx, sink, svc }
}

impl Ctx {
    fn add_mod(&self, id: &str, version: &str, key: &str) {
        self.add_mod_keys(id, version, &[key]);
    }

    fn add_mod_keys(&self, id: &str, version: &str, keys: &[&str]) {
        let dir = self
            .fx
            .tmp
            .path()
            .join("gh_mods")
            .join(format!("{id}-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let manifest =
            serde_json::json!({ "id": id, "name": id, "version": version, "update_keys": keys });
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
    }

    fn pass(&self) {
        self.svc.updates_refresh();
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(30)));
    }

    fn report(&self) -> UpdatesReport {
        match self.svc.updates_get() {
            Loadable::Ready(r) => r,
            _ => panic!("updates report not cached"),
        }
    }

    fn info(&self, id: &str) -> ModUpdateInfo {
        self.report()
            .mods
            .into_iter()
            .find(|m| m.mod_id == id)
            .unwrap()
    }

    fn catalog(&self) -> qm_service::CatalogResult {
        self.svc.catalog_refresh();
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(30)));
        match self.svc.catalog_get(CatalogQuery::default()) {
            Loadable::Ready(r) => r,
            _ => panic!("catalog loading"),
        }
    }
}

fn api_requests(server: &Server) -> Vec<String> {
    server
        .requests()
        .into_iter()
        .map(|r| r.path)
        .filter(|p| p.starts_with("/repos/") || p.starts_with("/search/"))
        .collect()
}

#[test]
fn non_indexed_mod_reads_latest_tag_from_redirect() {
    let server = Server::start(|base, r| match r.path.as_str() {
        "/o/named/releases/latest" => {
            Some(redirect(&format!("{base}/o/named/releases/tag/v1.2.0")))
        }
        "/o/plain/releases/latest" => {
            Some(redirect(&format!("{base}/o/plain/releases/tag/v2.0.0")))
        }
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod("named", "1.0.0", "GitHub:o/named#Named.zip");
    c.add_mod("plain", "1.0.0", "GitHub:o/plain");
    c.pass();
    let named = c.info("named");
    assert!(named.update_available);
    assert_eq!(named.latest_version, "v1.2.0");
    assert_eq!(
        named.download_url.unwrap(),
        format!("{}/o/named/releases/download/v1.2.0/Named.zip", server.base)
    );
    let plain = c.info("plain");
    assert_eq!(
        plain.download_url.unwrap(),
        format!("{}/codeload/o/plain/zip/refs/tags/v2.0.0", server.base)
    );
    assert_eq!(c.report().rate_limit_mode, "normal");
    assert!(api_requests(&server).is_empty());
}

#[test]
fn index_fetch_uses_etag_and_keeps_last_good() {
    let mode = Arc::new(Mutex::new("good"));
    let m = mode.clone();
    let server = Server::start(move |base, r: &Req| {
        if r.path != "/api/v1/index.json" {
            return Some(status("404 Not Found"));
        }
        match *m.lock().unwrap() {
            "good" if r.header("if-none-match") == Some("\"v1\"") => {
                Some(status("304 Not Modified"))
            }
            "good" => {
                let body = index_json(base, &[("hud", "1.5.0", &"a".repeat(64))]);
                Some(format!("HTTP/1.1 200 OK\r\nETag: \"v1\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).into_bytes())
            }
            _ => Some(http("200 OK", "application/json", b"{ not json")),
        }
    });
    let c = ctx(&server);
    assert_eq!(
        c.catalog()
            .catalog
            .iter()
            .filter(|e| e.source_type == "GitHub")
            .count(),
        1
    );
    // Unchanged: 304, and the stored copy is used.
    let second = c.catalog();
    assert!(!second.offline);
    assert_eq!(second.catalog[0].name, "hud");
    let etags: Vec<_> = server
        .requests()
        .into_iter()
        .filter_map(|r| r.header("if-none-match").map(str::to_string))
        .collect();
    assert_eq!(etags, vec!["\"v1\"".to_string()]);
    // A broken index never replaces the good copy.
    *mode.lock().unwrap() = "broken";
    let third = c.catalog();
    assert!(third.offline);
    assert_eq!(third.catalog[0].name, "hud");
}

fn install_server(published_sha: String) -> Server {
    Server::start(move |base, r| match r.path.as_str() {
        "/api/v1/index.json" => Some(http(
            "200 OK",
            "application/json",
            index_json(base, &[("hud", "1.5.0", &published_sha)]).as_bytes(),
        )),
        "/dl/hud.zip" => Some(http("200 OK", "application/zip", &mod_zip("hud", "1.5.0"))),
        _ => Some(status("404 Not Found")),
    })
}

fn install_result(c: &Ctx, url: &str) -> Option<qm_service::QmError> {
    c.svc.catalog_install(url, Some("hud".into())).unwrap();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(30)));
    c.sink.events().into_iter().find_map(|e| match e {
        QmEvent::JobFinished {
            kind: JobKind::CatalogInstall,
            error,
            ..
        } => Some(error),
        _ => None,
    })?
}

#[test]
fn index_hash_mismatch_refuses_install() {
    let server = install_server("b".repeat(64));
    let c = ctx(&server);
    c.catalog();
    let err = install_result(&c, &format!("{}/dl/hud.zip", server.base)).expect("refused");
    assert_eq!(err.kind, ErrorKind::Integrity);
    assert_eq!(
        err.message,
        "The download does not match the published mod. It was not installed."
    );
    assert!(!c
        .fx
        .paths
        .list_installed_mods()
        .iter()
        .any(|m| m.manifest.id == "hud"));
    let leftovers = std::fs::read_dir(c.fx.paths.cache_dir.join("downloads"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(leftovers, 0, "the download is deleted");
}

/// The index lists `hud` 1.5.0 and a beta, 1.6.0-beta.1, published with `beta_sha`.
fn beta_server(beta_sha: String) -> Server {
    let stable = qm_schema::sha256_hex(&mod_zip("hud", "1.5.0"));
    Server::start(move |base, r| match r.path.as_str() {
        "/api/v1/index.json" => {
            let mut doc: serde_json::Value =
                serde_json::from_str(&index_json(base, &[("hud", "1.5.0", &stable)])).unwrap();
            doc["mods"][0]["versions"] = serde_json::json!([{
                "version": "1.6.0-beta.1", "release_tag": "v1.6.0-beta.1", "prerelease": true,
                "asset_name": "hud.zip", "download_url": format!("{base}/dl/beta/hud.zip"),
                "sha256": beta_sha
            }]);
            Some(http(
                "200 OK",
                "application/json",
                doc.to_string().as_bytes(),
            ))
        }
        "/dl/hud.zip" => Some(http("200 OK", "application/zip", &mod_zip("hud", "1.5.0"))),
        "/dl/beta/hud.zip" => Some(http(
            "200 OK",
            "application/zip",
            &mod_zip("hud", "1.6.0-beta.1"),
        )),
        _ => Some(status("404 Not Found")),
    })
}

#[test]
fn a_beta_that_differs_from_its_checksum_is_refused() {
    let server = beta_server("b".repeat(64));
    let c = ctx(&server);
    c.catalog();
    let err = install_result(&c, &format!("{}/dl/beta/hud.zip", server.base)).expect("refused");
    assert_eq!(err.kind, ErrorKind::Integrity);
}

/// A version picked from a mod's Versions installs beside the one there is, and only the
/// active profile uses it: here an older release, picked while on the beta.
#[test]
fn a_picked_version_installs_alongside_for_the_active_profile() {
    let sha = qm_schema::sha256_hex(&mod_zip("hud", "1.6.0-beta.1"));
    let server = beta_server(sha);
    let c = ctx(&server);
    c.catalog();
    let beta = format!("{}/dl/beta/hud.zip", server.base);
    assert!(install_result(&c, &beta).is_none());

    c.svc
        .catalog_install_version(&format!("{}/dl/hud.zip", server.base))
        .unwrap();
    assert!(c.svc.jobs().wait_idle(Duration::from_secs(30)));
    let failed = c.sink.events().into_iter().any(|e| {
        matches!(
            e,
            QmEvent::JobFinished {
                kind: JobKind::CatalogInstall,
                error: Some(_),
                ..
            }
        )
    });
    assert!(!failed, "the picked version installs");
    let hud =
        c.fx.paths
            .list_installed_mods()
            .into_iter()
            .find(|m| m.manifest.id == "hud")
            .expect("installed");
    assert!(
        hud.installed_versions.iter().any(|v| v == "1.5.0")
            && hud.installed_versions.iter().any(|v| v == "1.6.0-beta.1"),
        "both kept: {:?}",
        hud.installed_versions
    );
    let active = c.fx.paths.load_settings().active_profile_id;
    let profile =
        c.fx.paths
            .list_profiles()
            .into_iter()
            .find(|p| p.id == active)
            .expect("active profile");
    assert_eq!(
        profile.pinned_versions.get("hud").map(String::as_str),
        Some("1.5.0"),
        "the active profile uses the picked version"
    );
}
