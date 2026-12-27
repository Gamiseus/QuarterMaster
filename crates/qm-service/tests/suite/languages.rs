//! Language packs from this version's release: the click, the installer's pick, and the start
//! that makes up for a download that failed.
use crate::support::http::{http, local_policy, Server};
use crate::support::{exclusive, Exclusive, Fixture};
use qm_manager::languages::{download_name, pack_for_release};
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, QmEvent, Scope, Service, SettingsPatch};
use std::path::Path;
use std::sync::Arc;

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
