#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::QM_DLL;
use qm_manager::StateJournal;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, QmEvent, Service};
use std::path::PathBuf;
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
        let svc = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
            .with_net(NetPolicy::deny_all());
        Ctx {
            _guard: guard,
            fx,
            sink,
            svc,
        }
    }

    fn mods(&self) -> PathBuf {
        self.fx.game_dir.join("Mods")
    }

    fn dll(&self) -> PathBuf {
        self.fx.game_dir.join("winmm.dll")
    }

    fn mods_present(&self) -> bool {
        std::fs::symlink_metadata(self.mods()).is_ok()
    }

    fn pending(&self) -> Option<String> {
        StateJournal::load(&self.fx.paths.journal_file)
            .pending_transaction
            .map(|t| t.kind)
    }

    fn write_pending(&self, kind: &str, from: Option<&str>, to: &str) {
        let mut j = StateJournal::load(&self.fx.paths.journal_file);
        j.begin_transaction(
            &self.fx.paths.journal_file,
            kind,
            from.map(String::from),
            to,
            None,
        )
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
fn restore_leaves_unknown_dll() {
    let c = Ctx::new();
    c.svc.tx_deploy("default").unwrap();
    c.fx.write_dll(b"foreign");

    let err = c.svc.tx_restore_clean().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Integrity);
    assert_eq!(
        err.message,
        "The winmm.dll in the game folder is not a QuarterMaster build. It was left in place."
    );
    assert_eq!(std::fs::read(c.dll()).unwrap(), b"foreign");
    assert!(!c.mods_present());
}

#[test]
fn recover_rolls_back_interrupted_deploy() {
    let c = Ctx::new();
    c.svc.tx_deploy("default").unwrap();
    c.write_pending("deploy", None, "default");

    let summary = c.svc.recover().unwrap();
    assert_eq!(
        summary.as_deref(),
        Some("Recovered from an interrupted deploy (target 'default').")
    );
    assert!(!c.mods_present());
    assert!(!c.dll().exists());
    assert_eq!(c.pending(), None);
    assert_eq!(c.recovered().len(), 1);
}

#[test]
fn recover_completes_interrupted_restore() {
    let c = Ctx::new();
    c.svc.tx_deploy("default").unwrap();
    c.write_pending("restore_clean", None, "vanilla");

    let summary = c.svc.recover().unwrap();
    assert!(summary.is_some());
    assert!(!c.mods_present());
    assert!(!c.dll().exists());
    assert_eq!(c.pending(), None);
    assert_eq!(c.recovered().len(), 1);
}

#[test]
fn recover_rolls_back_interrupted_save_swap() {
    let c = Ctx::new();
    let before = c.fx.paths.load_settings().active_save_profile_id;
    c.svc.tx_switch_save("slot2").unwrap();
    c.write_pending("save_swap", Some(&before), "slot2");

    c.svc.recover().unwrap();
    assert_eq!(c.fx.paths.load_settings().active_save_profile_id, before);
    assert_eq!(c.pending(), None);
}
