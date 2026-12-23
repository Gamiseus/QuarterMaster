//! Language packs from this version's release: the click, the installer's pick, and the start
//! that makes up for a download that failed.
use crate::support::http::{http, local_policy, Server};
use crate::support::{exclusive, Exclusive, Fixture};
use qm_manager::languages::{download_name, offered, pack_for_release};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, QmEvent, Scope, Service, SettingsPatch};
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

const CODE: &str = "zh-Hans";

struct Ctx {
    _guard: Exclusive,
    fx: Fixture,
    sink: Arc<RecordingSink>,
}

fn ctx() -> Ctx {
    let guard = exclusive();
    let fx = Fixture::new();
    // Fresh caches keep start() from asking for the mod index.
    std::fs::create_dir_all(&fx.paths.cache_dir).unwrap();
    for name in ["update-etags.json", "mod-index.json"] {
        std::fs::write(fx.paths.cache_dir.join(name), b"{}").unwrap();
    }
    Ctx {
        _guard: guard,
        fx,
        sink: Arc::new(RecordingSink::new()),
    }
}

impl Ctx {
    fn svc(&self, net: NetPolicy) -> Service {
        let probe = Arc::new(FakeProbe::new());
        Service::new(self.fx.paths.clone(), self.sink.clone(), probe).with_net(net)
    }

    /// The Chinese pack as the release has it.
    fn zip(&self) -> Vec<u8> {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages");
        pack_for_release(&repo, self.fx.tmp.path()).unwrap();
        std::fs::read(self.fx.tmp.path().join(download_name(CODE))).unwrap()
    }

    fn installed(&self) -> bool {
        let list = self.fx.paths.list_languages();
        list.iter().any(|l| l.code == CODE && l.installed)
    }

    fn wait_installed(&self) -> bool {
        let end = Instant::now() + Duration::from_secs(10);
        while !self.installed() {
            if Instant::now() > end {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }
}

fn release_with(zip: Vec<u8>) -> Server {
    Server::start(move |_, _| Some(http("200 OK", "application/zip", &zip)))
}

fn pick(code: &str) -> SettingsPatch {
    SettingsPatch {
        language: Some(code.into()),
        ..Default::default()
    }
}

#[test]
fn a_language_is_downloaded_from_this_versions_release() {
    let c = ctx();
    let server = release_with(c.zip());
    let svc = c.svc(local_policy(&server.base));
    let view = svc.settings_update(pick(CODE)).unwrap();
    assert_eq!(view.language_used, "en");
    assert_eq!(view.language_missing.as_deref(), Some(CODE));

    c.sink.clear();
    let info = svc.language_install(CODE).unwrap();
    assert!(info.installed);
    let version = qm_core::QM_VERSION;
    assert_eq!(
        server.requests()[0].path,
        format!("/Gamiseus/QuarterMaster/releases/download/v{version}/QuarterMaster_{version}_language_{CODE}.zip")
    );
    assert!(c
        .sink
        .events()
        .iter()
        .any(|e| matches!(e, QmEvent::Invalidated { scope } if *scope == Scope::Settings)));
    let view = svc.settings_get();
    assert_eq!(
        (view.language_used.as_str(), view.language_missing),
        (CODE, None)
    );
    assert!(svc.language_texts(CODE).is_some());
    assert_eq!(
        svc.language_install("xx").unwrap_err().kind,
        ErrorKind::NotFound
    );
}

#[test]
fn a_failed_or_wrong_download_installs_nothing() {
    let c = ctx();
    let mut wrong = c.zip();
    wrong[100] ^= 1;
    let changed = release_with(wrong);
    let missing = Server::start(|_, _| Some(http("404 Not Found", "text/plain", b"Not Found")));
    let too_big = release_with(vec![0; offered()[0].size as usize + 1]);
    for (net, kind) in [
        (local_policy(&changed.base), ErrorKind::Integrity),
        (local_policy(&missing.base), ErrorKind::Network),
        (local_policy(&too_big.base), ErrorKind::Network),
        (NetPolicy::deny_all(), ErrorKind::InvalidInput),
    ] {
        assert_eq!(c.svc(net).language_install(CODE).unwrap_err().kind, kind);
        assert!(!c.installed());
    }
}

/// Offline in the installer: the pick is kept, and the first start gets the pack.
#[test]
fn the_installers_pick_is_kept_and_made_up_for() {
    let c = ctx();
    let offline = Server::start(|_, _| None);
    assert!(c
        .svc(local_policy(&offline.base))
        .language_from_setup(CODE)
        .is_err());
    let settings = c.fx.paths.load_settings();
    assert_eq!(settings.language, CODE);
    assert!(!c.installed());

    let server = release_with(c.zip());
    let _report = c.svc(local_policy(&server.base)).start();
    assert!(c.wait_installed());
}

#[test]
fn the_installer_sets_english_without_a_download() {
    let c = ctx();
    c.svc(NetPolicy::deny_all())
        .language_from_setup("en")
        .unwrap();
    assert_eq!(c.fx.paths.load_settings().language, "en");
    assert!(c
        .svc(NetPolicy::deny_all())
        .language_from_setup("../x")
        .is_err());
}

/// A start in English asks for nothing, and one with an old pack gets the new one.
#[test]
fn the_start_downloads_only_what_is_used() {
    let c = ctx();
    let server = release_with(c.zip());
    let svc = c.svc(local_policy(&server.base));
    let _first = svc.start();
    std::thread::sleep(Duration::from_millis(200));
    assert!(server.requests().is_empty() && !c.installed());

    let old = c.fx.tmp.path().join("old");
    std::fs::create_dir_all(&old).unwrap();
    let meta = r#"{"format":1,"code":"zh-Hans","name":"x","version":"0.0.1"}"#;
    std::fs::write(old.join("language.json"), meta).unwrap();
    c.fx.paths.add_language(&old).unwrap();
    svc.settings_update(pick(CODE)).unwrap();
    let _second = svc.start();
    let end = Instant::now() + Duration::from_secs(10);
    while c.fx.paths.list_languages().iter().any(|l| l.update) {
        assert!(Instant::now() < end, "the newer pack was not installed");
        std::thread::sleep(Duration::from_millis(20));
    }
}
