#![allow(clippy::unwrap_used)]
#[allow(unused_imports)]
use crate::support::svc;
use qm_service::testing::{
    cached, empty_simulation_report, seed_all_but_simulation, seed_raw_load, seed_simulation,
    RecordingSink,
};
use qm_service::{JobKind, QmEvent, Scope, Service};

/// Occupy the refill singletons (WarmMods, WarmVanilla, Simulation) so refreshes requested by
/// `invalidate` join these jobs and cannot refill caches while a test asserts. Dropping the guard
/// releases them and waits for the retried refills to finish.
struct Hold<'a> {
    svc: &'a Service,
    release: Vec<std::sync::mpsc::Sender<()>>,
}

fn hold(svc: &Service) -> Hold<'_> {
    let mut release = Vec::new();
    for kind in [JobKind::WarmMods, JobKind::WarmVanilla, JobKind::Simulation] {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        svc.jobs().spawn(kind, move |_| {
            let _ = rx.recv();
            Ok(None)
        });
        release.push(tx);
    }
    Hold { svc, release }
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.release.clear();
        // Retries start right after the held jobs leave the table; let them settle.
        for _ in 0..5 {
            assert!(self
                .svc
                .jobs()
                .wait_idle(std::time::Duration::from_secs(20)));
            std::thread::sleep(std::time::Duration::from_millis(30));
        }
    }
}

fn scopes(sink: &RecordingSink) -> Vec<Scope> {
    sink.events()
        .into_iter()
        .filter_map(|e| match e {
            QmEvent::Invalidated { scope } => Some(scope),
            _ => None,
        })
        .collect()
}

#[test]
fn invalidation_table_rows() {
    use Scope::*;
    // (scope, caches cleared, events emitted in order)
    let rows: Vec<(Scope, &[&str], Vec<Scope>)> = vec![
        (
            Mods,
            &["mods", "mod_detail", "simulation"],
            vec![Mods, LoadOrder],
        ),
        (Profiles, &["simulation"], vec![Profiles, LoadOrder]),
        (LoadOrder, &["simulation"], vec![LoadOrder]),
        (Saves, &["save_detail"], vec![Saves]),
        (
            Settings,
            &["vanilla", "simulation", "health"],
            vec![Settings, LoadOrder, Health],
        ),
        (Health, &["health"], vec![Health]),
        (Crashes, &[], vec![Crashes]),
        (Updates, &["updates"], vec![Updates]),
        (Catalog, &["catalog"], vec![Catalog]),
    ];
    for (scope, cleared, emitted) in rows {
        let (_fx, sink, s) = svc();
        let h = hold(&s);
        seed_all_but_simulation(&s);
        seed_simulation(&s, empty_simulation_report());
        seed_raw_load(&s, Default::default());
        let before = cached(&s);
        assert!(before.mods && before.vanilla && before.simulation && before.health);
        assert!(before.raw_load);
        assert!(!before.mod_detail_empty && !before.save_detail_empty);
        assert!(before.updates && before.catalog);
        s.invalidate(scope);
        let a = cached(&s);
        let has = |n: &str| cleared.contains(&n);
        assert_eq!(a.mods, !has("mods"), "{scope:?} mods");
        assert_eq!(a.vanilla, !has("vanilla"), "{scope:?} vanilla");
        assert_eq!(a.simulation, !has("simulation"), "{scope:?} simulation");
        // The RawLoad goes with the simulation.
        assert_eq!(a.raw_load, a.simulation, "{scope:?} raw_load");
        assert_eq!(
            a.mod_detail_empty,
            has("mod_detail"),
            "{scope:?} mod_detail"
        );
        assert_eq!(
            a.save_detail_empty,
            has("save_detail"),
            "{scope:?} save_detail"
        );
        assert_eq!(a.health, !has("health"), "{scope:?} health");
        assert_eq!(a.updates, !has("updates"), "{scope:?} updates");
        assert_eq!(a.catalog, !has("catalog"), "{scope:?} catalog");
        assert_eq!(scopes(&sink), emitted, "{scope:?} events");
        drop(h);
    }
}
