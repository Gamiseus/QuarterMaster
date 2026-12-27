#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::QM_DLL;
use qm_manager::StateJournal;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{QmEvent, Service};
use std::sync::Arc;

struct Ctx {
    _guard: support::Exclusive,
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    svc: Service,
}

impl Ctx {
    fn new() -> Ctx {
        let guard = support::exclusive();
        let fx = support::Fixture::new();
        let src = fx.tmp.path().join("dll-src").join("winmm.dll");
        std::fs::create_dir_all(src.parent().unwrap()).unwrap();
        std::fs::write(&src, QM_DLL).unwrap();
        std::env::set_var("QM_WINMM_DLL", &src);
        let sink = Arc::new(RecordingSink::new());
        let probe = Arc::new(FakeProbe::new());
        let svc = Service::new(fx.paths.clone(), sink.clone(), probe.clone())
            .with_net(NetPolicy::deny_all());
        let c = Ctx {
            _guard: guard,
            fx,
            sink,
            svc,
        };
        // Fresh caches keep start() off the network.
        c.touch_cache("update-etags.json");
        c.touch_cache("community-catalog-cache.json");
        c
    }

    fn touch_cache(&self, name: &str) {
        let dir = &self.fx.paths.cache_dir;
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), b"{}").unwrap();
    }

    fn mods_present(&self) -> bool {
        std::fs::symlink_metadata(self.fx.game_dir.join("Mods")).is_ok()
    }

    fn dll_present(&self) -> bool {
        self.fx.game_dir.join("winmm.dll").exists()
    }

    fn pending(&self) -> Option<String> {
        StateJournal::load(&self.fx.paths.journal_file)
            .pending_transaction
            .map(|t| t.kind)
    }

    fn write_pending(&self, kind: &str, to: &str) {
        let mut j = StateJournal::load(&self.fx.paths.journal_file);
        j.begin_transaction(&self.fx.paths.journal_file, kind, None, to, None)
            .unwrap();
    }

    fn recovered(&self) -> Vec<String> {
        self.sink
            .events()
            .into_iter()
            .filter_map(|e| match e {
                QmEvent::Recovered { summary } => Some(summary),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn startup_recovers_pending_tx() {
    let c = Ctx::new();
    c.svc.tx_deploy("default").unwrap();
    c.write_pending("deploy", "default");

    let report = c.svc.start();

    let summary = report.recovered.expect("recovered");
    assert!(summary.starts_with("Recovered from an interrupted deploy"));
    assert_eq!(c.recovered(), vec![summary]);
    assert_eq!(c.pending(), None);
    assert!(!c.mods_present());
    assert!(!c.dll_present());
}
