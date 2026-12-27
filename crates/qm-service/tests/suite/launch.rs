#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
use crate::support::{FAKE_PID, QM_DLL};
use qm_manager::LaunchMethod;
use qm_service::game::GameStage;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, LaunchRequest, QmEvent, Service, WatchTimings};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const UNKNOWN_DLL_MSG: &str =
    "The winmm.dll in the game folder is not a QuarterMaster build. It was left in place.";
const STEAM_TIMEOUT_MSG: &str = "Mud and Blood did not start within 60 seconds.";

struct Ctx {
    _guard: support::Exclusive,
    fx: support::Fixture,
    sink: Arc<RecordingSink>,
    probe: Arc<FakeProbe>,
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

        fx.add_mod(
            "probe",
            "1.0.0",
            "[mod]\nid = \"probe\"\nname = \"probe\"\nversion = \"1.0.0\"\n",
        );
        let mut prof = fx.paths.get_profile("default").unwrap();
        if !prof.enabled_mods.iter().any(|m| m == "probe") {
            prof.enabled_mods.push("probe".into());
        }
        fx.paths.save_profile(&prof).unwrap();

        let sink = Arc::new(RecordingSink::new());
        let probe = Arc::new(FakeProbe::new());
        let svc = Service::new(fx.paths.clone(), sink.clone(), probe.clone())
            .with_net(NetPolicy::deny_all())
            .with_timings(WatchTimings {
                steam_poll: Duration::from_millis(10),
                steam_timeout: Duration::from_millis(200),
            });
        Ctx {
            _guard: guard,
            fx,
            sink,
            probe,
            svc,
        }
    }

    fn mods(&self) -> PathBuf {
        self.fx.game_dir.join("Mods")
    }

    fn mods_present(&self) -> bool {
        std::fs::symlink_metadata(self.mods()).is_ok()
    }

    fn dll_present(&self) -> bool {
        self.fx.game_dir.join("winmm.dll").exists()
    }

    fn stages(&self) -> Vec<GameStage> {
        self.sink
            .events()
            .into_iter()
            .filter_map(|e| match e {
                QmEvent::GameStatusChanged { status } => Some(status.stage),
                _ => None,
            })
            .collect()
    }

    /// Poll until a stage matching `pred` was emitted; returns all stages so far.
    fn wait_for(&self, pred: impl Fn(&GameStage) -> bool) -> Vec<GameStage> {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let stages = self.stages();
            if stages.iter().any(&pred) {
                return stages;
            }
            assert!(
                Instant::now() < deadline,
                "stage never emitted; got {stages:?}"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn launch(
        &self,
        method: Option<LaunchMethod>,
    ) -> qm_service::QmResult<qm_service::game::GameStatus> {
        self.launch_profile("default", method)
    }

    fn launch_profile(
        &self,
        id: &str,
        method: Option<LaunchMethod>,
    ) -> qm_service::QmResult<qm_service::game::GameStatus> {
        self.svc.game_launch(LaunchRequest {
            profile_id: id.into(),
            method,
            without_mods: false,
            without_backup: false,
        })
    }
}

fn is_idle(s: &GameStage) -> bool {
    matches!(s, GameStage::Idle)
}

#[test]
fn direct_launch_runs_then_cleans_up() {
    let c = Ctx::new();
    let st = c.launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    assert!(st.is_modded);
    assert!(c.mods_present());
    assert!(c.dll_present());

    c.probe.exit(FAKE_PID);
    let stages = c.wait_for(is_idle);
    assert_eq!(
        stages,
        vec![
            GameStage::Deploying,
            GameStage::Running { pid: FAKE_PID },
            GameStage::CleaningUp,
            GameStage::Idle,
        ]
    );
    assert!(!c.mods_present());
    assert!(!c.dll_present());
    assert_eq!(c.svc.game_status().stage, GameStage::Idle);
}

#[test]
fn steam_timeout_fails_and_cleans() {
    let c = Ctx::new();
    c.launch(Some(LaunchMethod::SteamUrl)).unwrap();

    let stages = c.wait_for(|s| matches!(s, GameStage::Failed { .. }));
    assert_eq!(
        stages.last(),
        Some(&GameStage::Failed {
            reason: STEAM_TIMEOUT_MSG.into()
        })
    );
    assert!(!c.mods_present());
    assert!(!c.dll_present());
    assert!(!c.svc.game_status().is_busy());

    let st = c.launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn deploy_error_fails_with_restore_and_reason() {
    let c = Ctx::new();
    c.fx.write_dll(b"foreign");

    let err = c.launch(Some(LaunchMethod::DirectExe)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Integrity);
    assert_eq!(
        c.stages().last(),
        Some(&GameStage::Failed {
            reason: UNKNOWN_DLL_MSG.into()
        })
    );
    assert!(!c.mods_present());
    assert_eq!(
        std::fs::read(c.fx.game_dir.join("winmm.dll")).unwrap(),
        b"foreign"
    );
}

fn plan(c: &Ctx, profile: &str) -> serde_json::Value {
    let p =
        c.fx.paths
            .profiles_dir
            .join(profile)
            .join("Mods")
            .join("qm")
            .join("load-order.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn launch_without_mods(c: &Ctx) -> qm_service::QmResult<qm_service::game::GameStatus> {
    c.svc.game_launch(LaunchRequest {
        profile_id: "default".into(),
        method: Some(LaunchMethod::DirectExe),
        without_mods: true,
        without_backup: false,
    })
}

/// Every way to start a profile that has mods without them backs up the save slot, with the
/// automatic backups off too, and offers to put the save back once the game has closed.
#[test]
fn a_launch_without_mods_backs_up_the_save_and_offers_it_back() {
    let argument = |c: &Ctx| {
        let mut p = c.fx.paths.get_profile("default").unwrap();
        p.custom_launch_args = vec!["--disable-mods".into()];
        c.fx.paths.save_profile(&p).unwrap();
        c.launch(Some(LaunchMethod::DirectExe))
    };
    let not_installed = |c: &Ctx| {
        let mut p = c.fx.paths.get_profile("default").unwrap();
        p.enabled_mods = vec!["gone".into()];
        c.fx.paths.save_profile(&p).unwrap();
        c.launch(None)
    };
    type Start<'a> = &'a dyn Fn(&Ctx) -> qm_service::QmResult<qm_service::game::GameStatus>;
    let ways: [(&str, Start); 3] = [
        ("without_mods", &launch_without_mods),
        ("a launch argument", &argument),
        ("no enabled mod installed", &not_installed),
    ];
    for (way, start) in ways {
        let c = Ctx::new();
        let mut s = c.fx.paths.load_settings();
        s.auto_backup_saves = false;
        c.fx.paths.save_settings(&s).unwrap();
        let save = c.fx.save_dir.join("saveMNB3.lua");
        for put_back in [true, false] {
            std::fs::write(&save, "with mods").unwrap();
            c.sink.clear();
            let st = start(&c).unwrap();
            c.probe.set_running(Some(FAKE_PID));
            assert!(!st.is_modded, "{way}");
            assert_eq!(c.svc.save_put_back_offer(), None, "{way}: the game runs");
            std::fs::write(&save, "without mods").unwrap();
            c.probe.exit(FAKE_PID);
            c.wait_for(is_idle);
            let offer = c.svc.save_put_back_offer().expect(way);
            c.svc.save_put_back_answer(&offer, put_back).unwrap();
            let now = std::fs::read_to_string(&save).unwrap();
            let expected = if put_back {
                "with mods"
            } else {
                "without mods"
            };
            assert_eq!(now, expected, "{way}");
            assert_eq!(c.svc.save_put_back_offer(), None, "{way}: asked once");
            let labels = c.slot().backups;
            assert!(
                labels
                    .iter()
                    .any(|b| b.id == offer.backup_id && b.label == "Before a launch without mods"),
                "{way}: {labels:?}"
            );
        }
    }
    // Neither the Vanilla profile nor a launch with mods is one of them.
    let c = Ctx::new();
    for profile in ["vanilla", "default"] {
        c.sink.clear();
        c.launch_profile(profile, None).unwrap();
        c.probe.set_running(Some(FAKE_PID));
        c.probe.exit(FAKE_PID);
        c.wait_for(is_idle);
        assert_eq!(c.svc.save_put_back_offer(), None, "{profile}");
    }
}

// ---- Run log ----

use qm_manager::runs::{RunEntry, RunOutcome};

impl Ctx {
    /// Writes the game folder's patch-report.json, as the DLL would.
    fn write_report(&self, report: serde_json::Value) {
        let qm = self.mods().join("qm");
        std::fs::create_dir_all(&qm).unwrap();
        std::fs::write(qm.join("patch-report.json"), report.to_string()).unwrap();
    }

    /// Writes a crash report into the staged crash log (behind the game folder's junction),
    /// as the DLL would.
    fn write_crash(&self, id: &str, run_id: Option<&str>, timestamp: &str) {
        let dir = self
            .fx
            .paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("log")
            .join("crashes");
        std::fs::create_dir_all(&dir).unwrap();
        let mut crash = serde_json::json!({
            "id": id,
            "timestamp": timestamp,
            "crash_kind": "lua_runtime",
            "error_message": "attempt to index a nil value",
            "traceback": "",
            "crashing_file": null,
            "crashing_line": null,
            "suspected_mod_id": "probe",
            "suspected_patch_id": null,
            "suspected_patch_name": null,
            "code_snippet": [],
            "active_profile_id": "default",
            "active_mods": {"probe": "1.0.0"},
        });
        if let Some(r) = run_id {
            crash["run_id"] = serde_json::json!(r);
        }
        std::fs::write(dir.join(format!("{id}.json")), crash.to_string()).unwrap();
    }
}

fn now() -> String {
    qm_core::time::LocalTime::now().to_string()
}

#[test]
fn a_game_found_running_finishes_the_open_run() {
    let c = Ctx::new();
    // A launch from before a launcher restart left its run open.
    let open = RunEntry {
        run_id: "r-open".into(),
        started_at: qm_core::time::Timestamp::now().to_string(),
        ..RunEntry::default()
    };
    let file = c.fx.paths.runs_file("default");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_string(&[open]).unwrap()).unwrap();
    let qm = file.parent().unwrap().join("Mods").join("qm");
    std::fs::create_dir_all(&qm).unwrap();
    let report = serde_json::json!({"run_id": "r-open", "clean_exit": true});
    std::fs::write(qm.join("patch-report.json"), report.to_string()).unwrap();

    c.probe.set_running(Some(99));
    assert_eq!(c.svc.game_status().stage, GameStage::Running { pid: 99 });
    c.probe.exit(99);
    c.wait_for(is_idle);
    let run = c.fx.paths.last_run("default").unwrap();
    assert_eq!(run.run_id, "r-open");
    assert_eq!(run.outcome, RunOutcome::Clean);
    assert_eq!(run.exit_code, Some(0));
}

// ---- Trial runs ----

use qm_manager::runs::TrialChanges;
use qm_service::TrialRequest;

/// `t.console = false` -> `t.console = true`.
const TWEAK: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "console_on"
name = "Console on"
target = "conf.lua"
pattern = "t.console = false"
position = "at"
payload = "t.console = true"
"#;

impl Ctx {
    /// Installs and enables `(id, load_priority, qm.toml)` mods, stages the profile and warms
    /// the simulation the trial preview needs.
    fn with_mods(mods: &[(&str, i32, &str)]) -> Ctx {
        Ctx::with_mods_if(mods, |_| true).unwrap()
    }

    /// `with_mods` after `prep` set up the fixture; None when `prep` says the test cannot run.
    fn with_mods_if(
        mods: &[(&str, i32, &str)],
        prep: impl FnOnce(&support::Fixture) -> bool,
    ) -> Option<Ctx> {
        let c = Ctx::new();
        if !prep(&c.fx) {
            return None;
        }
        let mut p = c.fx.paths.get_profile("default").unwrap();
        for (id, prio, toml) in mods {
            c.fx.add_mod_with_priority(id, "1.0.0", toml, Some(*prio));
            p.enabled_mods.push(id.to_string());
        }
        c.fx.paths.save_profile(&p).unwrap();
        c.svc.profile_activate("default").unwrap();
        c.warm();
        Some(c)
    }

    fn warm(&self) {
        self.svc.warm_mods();
        self.svc.warm_vanilla();
        assert!(self.svc.jobs().wait_idle(Duration::from_secs(30)));
    }

    fn trial(&self, changes: TrialChanges) -> qm_service::QmResult<qm_service::game::GameStatus> {
        self.svc.game_launch_trial(TrialRequest {
            changes,
            label: "the test subject".into(),
            method: Some(LaunchMethod::DirectExe),
            bisect_id: None,
            step: None,
        })
    }

    fn profile_json(&self) -> Vec<u8> {
        std::fs::read(
            self.fx
                .paths
                .profiles_dir
                .join("default")
                .join("profile.json"),
        )
        .unwrap()
    }

    fn slot(&self) -> qm_manager::SaveProfile {
        let id = self
            .fx
            .paths
            .get_profile("default")
            .unwrap()
            .linked_save_profile_id;
        self.fx
            .paths
            .list_save_profiles()
            .into_iter()
            .find(|s| s.id == id)
            .unwrap()
    }
}

/// The staged plan's turned-off patches.
fn staged_disabled(c: &Ctx) -> Vec<String> {
    serde_json::from_value(plan(c, "default")["disabled_patches"].clone()).unwrap_or_default()
}

#[test]
fn a_failed_backup_refuses_the_trial_and_stages_nothing() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    let slot = c.slot();
    // A file where the backups folder goes: the backup cannot be made.
    let backups = c.fx.paths.saves_dir.join(&slot.id).join("backups");
    std::fs::create_dir_all(backups.parent().unwrap()).unwrap();
    if backups.is_dir() {
        std::fs::remove_dir_all(&backups).unwrap();
    }
    std::fs::write(&backups, "not a folder").unwrap();
    let staged = plan(&c, "default");
    let runs = c.fx.paths.list_runs("default").len();

    let err = c
        .trial(TrialChanges {
            disable_mods: vec!["tweak".into()],
            ..TrialChanges::default()
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(
        err.message,
        "Your save could not be backed up, so the test was not started."
    );
    assert_eq!(plan(&c, "default"), staged, "nothing staged");
    assert!(!c.mods_present());
    assert!(!c.dll_present());
    assert_eq!(c.fx.paths.list_runs("default").len(), runs);
    assert_eq!(c.svc.game_status().stage, GameStage::Idle);
}

impl Ctx {
    /// A crash report in the staged crash log, with the suspect fields set.
    fn write_suspect_crash(&self, id: &str, fields: serde_json::Value) {
        self.write_crash(id, None, &now());
        let file = self
            .fx
            .paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("log")
            .join("crashes")
            .join(format!("{id}.json"));
        let mut crash: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        for (k, v) in fields.as_object().unwrap() {
            crash[k] = v.clone();
        }
        std::fs::write(&file, crash.to_string()).unwrap();
    }
}

/// A test of QM Engine's listens: it says when it is ready, answers what it is asked, ends itself
/// when told, and leaves the next launch as any other.
#[test]
fn an_engine_test_begins_where_asked_answers_and_ends() {
    use qm_core::live;
    use qm_manager::runs::{LiveStart, LiveTest};
    let c = Ctx::with_mods(&[
        ("tweak", 10, TWEAK),
        ("other", 20, "[manifest]\nversion = \"1.0.0\"\n"),
    ]);
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.launch_method = Some(LaunchMethod::DirectExe);
    c.fx.paths.save_profile(&p).unwrap();
    let ws =
        c.fx.paths
            .load_settings()
            .workspace_mods_dir
            .unwrap()
            .join("Tweak");
    std::fs::create_dir_all(&ws).unwrap();
    let json = r#"{"id": "tweak", "name": "Tweak", "version": "1.0.0"}"#;
    std::fs::write(ws.join("mod.json"), json).unwrap();
    std::fs::write(ws.join("qm.toml"), TWEAK).unwrap();
    assert!(c.svc.engine_live_run("1").is_err(), "no test runs");

    let how = LiveTest {
        start: Some(LiveStart::Classic),
        own_career: true,
    };
    c.svc.engine_test_launch("Tweak", how).unwrap();
    c.wait_for(|s| matches!(s, GameStage::Running { .. }));
    let mods = c.fx.paths.profiles_dir.join("default").join("Mods");
    let cfg = qm_core::handshake::LaunchConfig::load_from_mod_dir(&mods)
        .unwrap()
        .unwrap();
    assert!(cfg.live && cfg.live_start.as_deref() == Some("classic"));
    assert_eq!(cfg.save_identity_override.as_deref(), Some("mnb_qm_test"));
    assert!(!c.svc.engine_live_ready(), "still loading");

    live::say(&mods, live::READY, "").unwrap();
    assert!(c.svc.engine_live_ready());
    let game = std::thread::spawn({
        let mods = mods.clone();
        move || loop {
            if let Some((id, code)) = live::take(&mods) {
                live::say(&mods, &id.to_string(), &format!("ok\n{code} is 2")).unwrap();
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let got = c.svc.engine_live_run("1 + 1").unwrap();
    game.join().unwrap();
    assert!(got.ok && got.text == "1 + 1 is 2", "{got:?}");

    // What changed in the mod's tables goes over once, and only when something did.
    assert!(c.svc.engine_live_send("Tweak").unwrap().done.is_empty());
    let text = format!("{TWEAK}\n[strings]\nALPHA = \"one\"\n");
    std::fs::write(ws.join("qm.toml"), text).unwrap();
    let game = std::thread::spawn({
        let mods = mods.clone();
        move || loop {
            if let Some((id, code)) = live::take(&mods) {
                assert!(code.starts_with("return sent(") && code.contains("ALPHA"));
                let said = "ok\nstays strings.BETA\ndone strings";
                live::say(&mods, &id.to_string(), said).unwrap();
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    let sent = c.svc.engine_live_send("Tweak").unwrap();
    game.join().unwrap();
    assert_eq!(
        (sent.done, sent.stays),
        (vec!["strings".into()], vec!["strings.BETA".into()])
    );
    assert!(c.svc.engine_live_send("Tweak").unwrap().done.is_empty());

    c.svc.engine_test_stop().unwrap();
    assert_eq!(live::take(&mods).unwrap().1, "love.event.quit()");
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    let cfg = qm_core::handshake::LaunchConfig::load_from_mod_dir(&mods)
        .unwrap()
        .unwrap();
    assert!(!cfg.live && cfg.save_identity_override.is_none());
}

// ---- Bisect ----

use qm_service::{BisectEnd, BisectView, CandidateSource};

/// A mod with patches `p1`..`p<n>`, each adding a comment after the console line.
fn many_patches(n: usize) -> String {
    let mut toml = String::from("[manifest]\nversion = \"1.0.0\"\n");
    for i in 1..=n {
        toml.push_str(&format!(
            "\n[[patches]]\n[patches.pattern]\nid = \"p{i}\"\nname = \"Patch {i}\"\ntarget = \"conf.lua\"\npattern = \"t.console = false\"\nposition = \"after\"\npayload = \"-- p{i}\"\n"
        ));
    }
    toml
}

impl Ctx {
    /// The ledger fix that turns off patch `patch`.
    fn fix_for(&self, patch: &str) -> String {
        let p = self.fx.paths.get_profile("default").unwrap();
        let id = qm_manager::fixes::fixes(&p)
            .find(|f| {
                matches!(&f.change, qm_manager::fixes::FixChange::Disable { patch: r } if r.id == patch)
            })
            .map(|f| f.id.clone());
        id.unwrap()
    }

    /// Writes the run log, oldest first.
    fn write_runs(&self, runs: &[RunEntry]) {
        let file = self.fx.paths.runs_file("default");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, serde_json::to_string(runs).unwrap()).unwrap();
    }

    /// A finished run that crashed with crash report `crash`.
    fn crashed_run(&self, id: &str, crash: &str) -> RunEntry {
        RunEntry {
            run_id: id.into(),
            started_at: qm_core::time::Timestamp::now().to_string(),
            ended_at: Some(qm_core::time::Timestamp::now().to_string()),
            crashes: vec![crash.into()],
            outcome: RunOutcome::LuaError,
            message: Some("attempt to index a nil value".into()),
            ..RunEntry::default()
        }
    }

    /// Plays the next trial of the search: the problem comes back unless the trial leaves
    /// out `culprit` (a fix id). Returns the search after the run.
    fn bisect_trial(&self, culprit: &str) -> BisectView {
        self.warm();
        let p = self.svc.bisect_preview().unwrap();
        assert!(p.preview.is_some(), "{:?}", p.bisect);
        let next = p.bisect.next.clone().unwrap();
        self.svc
            .bisect_launch(Some(LaunchMethod::DirectExe))
            .unwrap();
        self.probe.set_running(Some(FAKE_PID));
        let open = self.fx.paths.open_run("default").unwrap();
        let trial = open.trial.clone().unwrap();
        assert_eq!(trial.bisect_id.as_deref(), Some(p.bisect.id.as_str()));
        assert_eq!(trial.step, next.step);
        assert_eq!(trial.pause_fixes, next.changes.pause_fixes);
        if trial.pause_fixes.iter().any(|f| f == culprit) {
            self.write_report(serde_json::json!({"run_id": open.run_id, "clean_exit": true}));
        } else {
            self.write_crash(
                &format!("crash-t{}", trial.step),
                Some(&open.run_id),
                &now(),
            );
        }
        self.sink.clear();
        self.probe.exit_with(FAKE_PID, Some(0));
        self.wait_for(is_idle);
        let b = self.svc.bisect_get().bisect.unwrap();
        assert!(!b.running);
        b
    }
}

/// `n` Disable fixes (for `p1`..`p<n>`) and a crashed run whose report names nothing.
fn bisect_ctx(n: usize) -> (Ctx, Vec<String>) {
    let toml = many_patches(n);
    let c = Ctx::with_mods(&[("multi", 10, &toml)]);
    for i in 1..=n {
        c.svc.patch_set_enabled(&format!("p{i}"), false).unwrap();
    }
    c.warm();
    let fixes = (1..=n).map(|i| c.fix_for(&format!("p{i}"))).collect();
    c.write_suspect_crash("crash-b", serde_json::json!({"suspected_mod_id": null}));
    c.write_runs(&[c.crashed_run("r-crash", "crash-b")]);
    (c, fixes)
}

#[test]
fn a_bisect_finds_a_culprit_among_eight_fixes_in_three_trials() {
    let (c, fixes) = bisect_ctx(8);
    let culprit = fixes[2].clone();
    let before = c.profile_json();
    let mut v = c.svc.bisect_start("r-crash").unwrap();
    assert_eq!(v.candidates.len(), 8);
    assert!(v
        .candidates
        .iter()
        .all(|x| x.source == CandidateSource::RecentFix));
    assert_eq!(v.expected_trials, 3);
    assert_eq!(v.next.as_ref().unwrap().left_out, vec![0, 1, 2, 3]);

    let mut trials = 0;
    while v.end.is_none() {
        v = c.bisect_trial(&culprit);
        trials += 1;
        assert!(trials <= 4);
    }
    assert_eq!(v.end, Some(BisectEnd::Found));
    assert_eq!(trials, 3);
    let found = &v.candidates[v.found.unwrap() as usize];
    assert_eq!(found.suspect.id, culprit);
    // The profile is never written during the search; its own plan is staged again.
    assert_eq!(c.profile_json(), before);
    assert_eq!(staged_disabled(&c).len(), 8);
    // The save was backed up before every trial; the first backup is offered at the end.
    let slot = c.slot();
    let labels: Vec<String> = slot.backups.iter().map(|b| b.label.clone()).collect();
    for step in 1..=3 {
        let label = format!("trial {} {step}", v.id);
        assert!(labels.contains(&label), "{labels:?}");
    }
    let first = slot
        .backups
        .iter()
        .find(|b| b.label == format!("trial {} 1", v.id))
        .unwrap();
    assert_eq!(v.save_slot_id.as_deref(), Some(slot.id.as_str()));
    assert_eq!(v.save_backup_id.as_deref(), Some(first.id.as_str()));

    // The result's fix path goes through the preview of the change it makes.
    c.warm();
    let preview = c.svc.trial_preview(found.suspect.changes.clone()).unwrap();
    assert_eq!(preview.impact.files_changed, vec!["conf.lua".to_string()]);
    assert!(!preview.impact.breaks_file);
    // An ended search launches nothing more.
    let err = c
        .svc
        .bisect_launch(Some(LaunchMethod::DirectExe))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
}

// ---- Runs left open, test plans left staged, test reading ----

impl Ctx {}

// ---- The test plan mark ----

// ---- the game's language ----
