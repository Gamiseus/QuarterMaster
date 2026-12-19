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
fn the_first_github_key_is_checked_after_a_nexus_key() {
    let server = Server::start(|base, r| match r.path.as_str() {
        "/o/both/releases/latest" => Some(redirect(&format!("{base}/o/both/releases/tag/v1.1.0"))),
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod_keys("both", "1.0.0", &["Nexus:1234", "GitHub:o/both#Both.zip"]);
    c.pass();
    let both = c.info("both");
    assert!(both.update_available);
    assert_eq!(both.latest_version, "v1.1.0");
}

#[test]
fn redirect_429_stops_pass_as_busy() {
    let server = Server::start(|_, r| match r.path.as_str() {
        "/o/a/releases/latest" => Some(status("429 Too Many Requests")),
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod("a", "1.0.0", "GitHub:o/a");
    c.add_mod("b", "1.0.0", "GitHub:o/b");
    c.pass();
    assert_eq!(c.report().rate_limit_mode, "busy");
    let asked: Vec<String> = server
        .requests()
        .into_iter()
        .map(|r| r.path)
        .filter(|p| p.ends_with("/releases/latest"))
        .collect();
    assert_eq!(asked.len(), 1, "the pass stops at the first 429: {asked:?}");
}

#[test]
fn repository_without_releases_has_no_update() {
    let server = Server::start(|base, r| match r.path.as_str() {
        "/o/empty/releases/latest" => Some(redirect(&format!("{base}/o/empty/releases"))),
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod("empty", "1.0.0", "GitHub:o/empty");
    c.add_mod("gone", "1.0.0", "GitHub:o/gone");
    c.pass();
    assert!(!c.info("empty").update_available);
    assert!(c.info("gone").download_url.is_none());
}

/// An indexed mod's version comes from the index. Its repository is asked once for its latest
/// release, to find one the index does not name yet; none found (404 here), the index stands.
#[test]
fn indexed_mods_need_the_index_and_one_release_check() {
    let server = Server::start(|base, r| match r.path.as_str() {
        "/api/v1/index.json" => Some(http(
            "200 OK",
            "application/json",
            index_json(base, &[("hud", "1.5.0", &"a".repeat(64))]).as_bytes(),
        )),
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod("hud", "1.0.0", "GitHub:o/hud");
    c.pass();
    let hud = c.info("hud");
    assert!(hud.update_available);
    assert_eq!(hud.latest_version, "1.5.0");
    let paths: Vec<String> = server.requests().into_iter().map(|r| r.path).collect();
    assert_eq!(
        paths,
        vec![
            "/api/v1/index.json".to_string(),
            "/o/hud/releases/latest".to_string(),
            "/Gamiseus/QuarterMaster/releases/latest".to_string()
        ],
        "the index, one release check for the mod's repository, and one for QuarterMaster itself"
    );
}

/// The index is matched by mod id. An entry from another repository than the one the installed
/// mod names is not its update: the mod's own repository is asked instead.
#[test]
fn index_entry_from_another_repository_is_not_this_mods_update() {
    let server = Server::start(|base, r| match r.path.as_str() {
        "/api/v1/index.json" => Some(http(
            "200 OK",
            "application/json",
            index_json(base, &[("hud", "9.0.0", &"a".repeat(64))]).as_bytes(),
        )),
        "/real/hud/releases/latest" => {
            Some(redirect(&format!("{base}/real/hud/releases/tag/v1.1.0")))
        }
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    // The index lists `hud` from `o/hud`; the installed one comes from `real/hud`.
    c.add_mod("hud", "1.0.0", "GitHub:real/hud#Hud.zip");
    c.pass();
    let hud = c.info("hud");
    assert_eq!(hud.latest_version, "v1.1.0");
    assert_eq!(
        hud.download_url.unwrap(),
        format!("{}/real/hud/releases/download/v1.1.0/Hud.zip", server.base)
    );
    // Letter case does not make it another repository.
    let c = ctx(&server);
    c.add_mod("hud", "1.0.0", "GitHub:O/Hud");
    c.pass();
    assert_eq!(c.info("hud").latest_version, "9.0.0");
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

/// The update report and Browse read one stored index: a new copy fetched by either reaches both.
#[test]
fn a_new_index_reaches_both_the_update_report_and_browse() {
    let version = Arc::new(Mutex::new("2.1.0"));
    let v = version.clone();
    let server = Server::start(move |base, r| {
        (r.path == "/api/v1/index.json").then(|| {
            let body = index_json(base, &[("tactics", *v.lock().unwrap(), &"a".repeat(64))]);
            http("200 OK", "application/json", body.as_bytes())
        })
    });
    let c = ctx(&server);
    c.add_mod("tactics", "2.1.0", "GitHub:o/tactics");
    c.pass();
    assert!(!c.info("tactics").update_available);
    // Browse fetches the index with the new release: the update is offered.
    *version.lock().unwrap() = "2.1.1";
    c.catalog();
    let info = c.info("tactics");
    assert!(info.update_available);
    assert_eq!(info.latest_version, "2.1.1");
    // The update check fetches a newer one: Browse lists it.
    *version.lock().unwrap() = "2.1.2";
    c.pass();
    let listed = match c.svc.catalog_get(CatalogQuery::default()) {
        Loadable::Ready(r) => r,
        _ => panic!("catalog loading"),
    };
    assert_eq!(
        listed.catalog[0].latest_release_tag.as_deref(),
        Some("v2.1.2")
    );
}

#[test]
fn offline_index_uses_last_good_and_reports_time() {
    let up = Arc::new(Mutex::new(true));
    let u = up.clone();
    let server = Server::start(move |base, r| {
        if !*u.lock().unwrap() {
            return Some(status("503 Service Unavailable"));
        }
        (r.path == "/api/v1/index.json").then(|| {
            http(
                "200 OK",
                "application/json",
                index_json(base, &[("hud", "1.5.0", &"a".repeat(64))]).as_bytes(),
            )
        })
    });
    let c = ctx(&server);
    let first = c.catalog();
    let fetched = first.copy_from.clone().expect("a fresh copy has a time");
    *up.lock().unwrap() = false;
    let offline = c.catalog();
    assert!(offline.offline);
    assert_eq!(offline.copy_from.as_deref(), Some(fetched.as_str()));
    assert!(offline.catalog.iter().any(|e| e.name == "hud"));
    assert!(offline.error_message.is_none());
}

#[test]
fn offline_without_any_copy_says_so() {
    let server = Server::start(|_, _| Some(status("503 Service Unavailable")));
    let c = ctx(&server);
    let r = c.catalog();
    assert!(r.offline && r.copy_from.is_none());
    assert!(r.error_message.is_some());
    // The Nexus row is always there.
    assert!(r.catalog.iter().any(|e| e.source_type == "NexusMods"));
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

#[test]
fn index_hash_match_installs() {
    let sha = qm_schema::sha256_hex(&mod_zip("hud", "1.5.0"));
    let server = install_server(sha);
    let c = ctx(&server);
    c.catalog();
    let err = install_result(&c, &format!("{}/dl/hud.zip", server.base));
    assert!(err.is_none(), "install failed: {err:?}");
    assert!(c
        .fx
        .paths
        .list_installed_mods()
        .iter()
        .any(|m| m.manifest.id == "hud"));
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
fn a_beta_from_the_list_installs_when_it_matches_its_own_checksum() {
    let sha = qm_schema::sha256_hex(&mod_zip("hud", "1.6.0-beta.1"));
    let server = beta_server(sha);
    let c = ctx(&server);
    let card = c
        .catalog()
        .catalog
        .into_iter()
        .find(|e| e.name == "hud")
        .expect("listed");
    let versions: Vec<(String, bool)> = card
        .versions
        .iter()
        .map(|v| (v.version.clone(), v.prerelease))
        .collect();
    assert_eq!(
        versions,
        [
            ("1.6.0-beta.1".to_string(), true),
            ("1.5.0".to_string(), false)
        ]
    );
    let err = install_result(&c, &card.versions[0].download_url);
    assert!(err.is_none(), "install failed: {err:?}");
    assert!(c
        .fx
        .paths
        .list_installed_mods()
        .iter()
        .any(|m| m.manifest.id == "hud" && m.manifest.version == "1.6.0-beta.1"));
}

#[test]
fn a_beta_that_differs_from_its_checksum_is_refused() {
    let server = beta_server("b".repeat(64));
    let c = ctx(&server);
    c.catalog();
    let err = install_result(&c, &format!("{}/dl/beta/hud.zip", server.base)).expect("refused");
    assert_eq!(err.kind, ErrorKind::Integrity);
}

#[test]
fn no_api_requests_ever() {
    let sha = qm_schema::sha256_hex(&mod_zip("hud", "1.5.0"));
    let server = Server::start(move |base, r| match r.path.as_str() {
        "/api/v1/index.json" => Some(http(
            "200 OK",
            "application/json",
            index_json(base, &[("hud", "1.5.0", &sha)]).as_bytes(),
        )),
        "/dl/hud.zip" => Some(http("200 OK", "application/zip", &mod_zip("hud", "1.5.0"))),
        "/o/side/releases/latest" => Some(redirect(&format!("{base}/o/side/releases/tag/v3.0.0"))),
        _ => Some(status("404 Not Found")),
    });
    let c = ctx(&server);
    c.add_mod("side", "1.0.0", "GitHub:o/side");
    c.pass();
    c.catalog();
    let err = install_result(&c, &format!("{}/dl/hud.zip", server.base));
    assert!(err.is_none(), "install failed: {err:?}");
    assert!(server.requests().len() >= 4);
    assert!(
        api_requests(&server).is_empty(),
        "REST API asked: {:?}",
        api_requests(&server)
    );
}

#[test]
fn a_cache_miss_reads_stored_results_without_the_network() {
    let server = Server::start(|_, _| Some(status("404 Not Found")));
    let c = ctx(&server);
    c.add_mod("alpha", "1.0.0", "GitHub:o/repo");
    std::fs::create_dir_all(&c.fx.paths.cache_dir).unwrap();
    std::fs::write(
        c.fx.paths.cache_dir.join("update-etags.json"),
        serde_json::json!({ "GitHub:o/repo": { "latest_version": "v1.1.0", "download_url": "https://github.com/o/repo/releases/download/v1.1.0/m.zip" } }).to_string(),
    )
    .unwrap();
    let report = loop {
        if let Loadable::Ready(r) = c.svc.updates_get() {
            break r;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert!(
        server.requests().is_empty(),
        "a cache miss asked the network"
    );
    assert_eq!(
        report
            .mods
            .iter()
            .find(|m| m.mod_id == "alpha")
            .unwrap()
            .latest_version,
        "v1.1.0"
    );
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
