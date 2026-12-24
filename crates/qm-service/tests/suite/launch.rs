#![allow(clippy::unwrap_used, clippy::expect_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::{wait_health, with_game_lua, FAKE_PID, QM_DLL};
use qm_manager::LaunchMethod;
use qm_service::game::GameStage;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{ErrorKind, LaunchRequest, QmEvent, Scope, Service, WatchTimings};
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

    fn launch_config(&self, profile: &str) -> serde_json::Value {
        let p = self
            .fx
            .paths
            .profiles_dir
            .join(profile)
            .join("Mods")
            .join("qm")
            .join("launch-config.json");
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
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
fn steam_launch_waits_for_process() {
    let c = Ctx::new();
    let st = c.launch(Some(LaunchMethod::SteamUrl)).unwrap();
    assert_eq!(st.stage, GameStage::WaitingForSteam);
    let probe = c.probe.clone();
    let t = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        probe.set_running(Some(77));
    });

    let stages = c.wait_for(|s| *s == GameStage::Running { pid: 77 });
    t.join().unwrap();
    let w = stages
        .iter()
        .position(|s| *s == GameStage::WaitingForSteam)
        .unwrap();
    let r = stages
        .iter()
        .position(|s| *s == GameStage::Running { pid: 77 })
        .unwrap();
    assert!(w < r, "{stages:?}");

    c.probe.exit(77);
    c.wait_for(is_idle);
    assert!(!c.mods_present());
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
fn launch_refused_while_running() {
    let c = Ctx::new();
    c.launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(c.svc.game_status().is_busy());

    let err = c.launch(Some(LaunchMethod::DirectExe)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);
    let err = c.svc.game_restore_clean().unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);

    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn vanilla_profile_launch_restores_instead_of_deploying() {
    let c = Ctx::new();
    // Leave a modded folder behind; launching the Vanilla profile must clean it.
    c.svc.tx_deploy("default").unwrap();
    assert!(c.mods_present());

    let st = c.launch_profile("vanilla", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    assert!(!st.is_modded);
    assert!(!c.mods_present());
    assert!(!c.dll_present());

    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn late_game_after_steam_timeout_is_attached() {
    let c = Ctx::new();
    c.launch(Some(LaunchMethod::SteamUrl)).unwrap();
    c.wait_for(|s| matches!(s, GameStage::Failed { .. }));

    // The game shows up after the timeout; the next status read attaches to it.
    c.probe.set_running(Some(99));
    assert_eq!(c.svc.game_status().stage, GameStage::Running { pid: 99 });
    let err = c.launch(Some(LaunchMethod::DirectExe)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::GameRunning);

    c.sink.clear();
    c.probe.exit(99);
    let stages = c.wait_for(is_idle);
    assert_eq!(stages, vec![GameStage::CleaningUp, GameStage::Idle]);
    assert!(!c.mods_present());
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

fn health_invalidations(c: &Ctx) -> usize {
    c.sink
        .events()
        .iter()
        .filter(|e| {
            matches!(
                e,
                QmEvent::Invalidated {
                    scope: Scope::Health
                }
            )
        })
        .count()
}

#[test]
fn launch_and_exit_cleanup_invalidate_health() {
    let c = Ctx::new();
    c.launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(health_invalidations(&c), 1, "after deploy");

    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    assert_eq!(health_invalidations(&c), 2, "after exit cleanup");
}

#[test]
fn failed_launch_invalidates_health() {
    let c = Ctx::new();
    c.fx.write_dll(b"foreign");
    c.launch(Some(LaunchMethod::DirectExe)).unwrap_err();
    assert!(health_invalidations(&c) >= 1);
}

#[test]
fn restore_clean_claims_busy_stage() {
    let c = Ctx::new();
    c.svc.tx_deploy("default").unwrap();
    c.svc.game_restore_clean().unwrap();
    assert_eq!(c.stages(), vec![GameStage::CleaningUp, GameStage::Idle]);
    assert!(!c.mods_present());
}

#[cfg(windows)]
#[test]
fn win32_probe_waits_for_real_process() {
    use qm_service::process::Win32Probe;
    use qm_service::ProcessProbe;
    let child = std::process::Command::new("cmd")
        .args(["/C", "exit 0"])
        .spawn()
        .unwrap();
    let pid = child.id();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        tx.send(Win32Probe.wait_for_exit(pid)).unwrap();
    });
    let res = rx.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(res.is_ok());
    drop(child);
}

#[test]
fn launch_uses_global_console_only() {
    let c = Ctx::new();
    // An old per-profile flag no longer turns the console off.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.disable_console = true;
    c.fx.paths.save_profile(&p).unwrap();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(c.launch_config("default")["disable_console"], false);
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);

    let mut s = c.fx.paths.load_settings();
    s.disable_console_on_launch = true;
    c.fx.paths.save_settings(&s).unwrap();
    c.sink.clear();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(c.launch_config("default")["disable_console"], true);
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn launch_writes_the_debug_and_developer_settings() {
    let c = Ctx::new();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let cfg = c.launch_config("default");
    assert_eq!(
        (&cfg["debug"], &cfg["dev_commands"]),
        (&false.into(), &false.into())
    );
    // A launch with mods carries the save stamp.
    assert_eq!(cfg["save_stamp"]["profile_id"], "default");
    assert!(cfg["save_stamp"]["mods"]["probe"].is_string(), "{cfg}");
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);

    let mut s = c.fx.paths.load_settings();
    s.debug_mode = true;
    s.dev_commands = true;
    c.fx.paths.save_settings(&s).unwrap();
    c.sink.clear();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let cfg = c.launch_config("default");
    assert_eq!(
        (&cfg["debug"], &cfg["dev_commands"]),
        (&true.into(), &true.into())
    );
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn edited_profile_linked_to_vanilla_slot_is_refused() {
    let c = Ctx::new();
    // A hand-edited profile file points a modded profile at the Vanilla slot.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.linked_save_profile_id = "vanilla".into();
    c.fx.paths.save_profile(&p).unwrap();
    let err = c.launch(None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(
        err.message
            .starts_with("The Vanilla save slot belongs to the Vanilla profile."),
        "{}",
        err.message
    );
    assert!(!c.mods_present());
    // The profile now gets a new slot of its own on the next launch.
    assert_eq!(
        c.fx.paths
            .get_profile("default")
            .unwrap()
            .linked_save_profile_id,
        ""
    );
}

#[test]
fn edited_vanilla_profile_with_mods_is_canonicalized() {
    let c = Ctx::new();
    c.fx.paths.list_profiles();
    let path = c.fx.paths.profiles_dir.join("vanilla").join("profile.json");
    let mut raw: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    raw["enabled_mods"] = serde_json::json!(["probe"]);
    std::fs::write(&path, raw.to_string()).unwrap();

    // Put back, and the launch goes ahead as vanilla.
    let st = c.launch_profile("vanilla", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(!st.is_modded);
    assert!(!c.mods_present());
    let repaired: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(repaired["enabled_mods"], serde_json::json!([]));
    assert!(c.sink.events().iter().any(
        |e| matches!(e, QmEvent::Recovered { summary } if summary.contains("have been put back"))
    ));
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

#[test]
fn locked_slot_refuses_modded_launch() {
    let c = Ctx::new();
    c.svc.save_lock_set("default", true).unwrap();
    let err = c.launch(None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(
        err.message,
        "This save slot is locked as vanilla. Pick another slot or create a new one for this profile."
    );
    assert!(!c.mods_present());
}

#[test]
fn modded_tag_set_on_modded_launch() {
    let c = Ctx::new();
    let slot = |c: &Ctx| {
        c.svc
            .saves_list()
            .into_iter()
            .find(|s| s.profile.id == "default")
            .unwrap()
            .profile
    };
    assert!(!slot(&c).tags.modded);
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(slot(&c).tags.modded);
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    // Removing every mod does not clear it.
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.enabled_mods.clear();
    c.fx.paths.save_profile(&p).unwrap();
    assert!(slot(&c).tags.modded);
}

#[test]
fn first_launch_creates_and_links_slot() {
    let c = Ctx::new();
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.linked_save_profile_id = String::new();
    c.fx.paths.save_profile(&p).unwrap();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let linked =
        c.fx.paths
            .get_profile("default")
            .unwrap()
            .linked_save_profile_id;
    assert!(!linked.is_empty());
    let slot =
        c.fx.paths
            .list_save_profiles()
            .into_iter()
            .find(|s| s.id == linked)
            .unwrap();
    assert_eq!(slot.name, p.name);
    assert_eq!(c.fx.paths.load_settings().active_save_profile_id, linked);
    let expected = format!("Created the save slot \"{}\" for {}.", p.name, p.name);
    assert!(c
        .sink
        .events()
        .iter()
        .any(|e| matches!(e, QmEvent::Recovered { summary } if *summary == expected)));
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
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

#[test]
fn launch_without_mods_keeps_the_dll_and_the_profile() {
    let c = Ctx::new();
    let mut p = c.fx.paths.get_profile("default").unwrap();
    p.isolate_save_identity = true;
    c.fx.paths.save_profile(&p).unwrap();
    let st = launch_without_mods(&c).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    assert!(!st.is_modded);
    // The DLL runs (built-in safety edits, save identity) with no mods staged.
    assert!(c.dll_present());
    assert!(c.mods_present());
    assert!(!c.mods().join("probe").exists());
    let staged = plan(&c, "default");
    assert_eq!(staged["enabled_mods"], serde_json::json!([]));
    let cfg = c.launch_config("default");
    assert_eq!(cfg["vanilla_mode"], false);
    assert!(
        cfg.get("save_stamp").is_none(),
        "a run without mods stamps no save"
    );
    let p = c.fx.paths.get_profile("default").unwrap();
    assert_eq!(
        cfg["save_identity_override"],
        format!("mnb_{}", p.linked_save_profile_id)
    );
    assert_eq!(c.fx.paths.load_settings().active_profile_id, "default");
    assert_eq!(
        c.fx.paths.load_settings().active_save_profile_id,
        p.linked_save_profile_id
    );
    // No mods ran, so the slot is not marked modded.
    let slot = c
        .svc
        .saves_list()
        .into_iter()
        .find(|s| s.profile.id == p.linked_save_profile_id)
        .unwrap();
    assert!(!slot.profile.tags.modded);
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    assert!(!c.dll_present());
    // The profile's own plan is staged again for the simulation and the next launch.
    assert_eq!(
        plan(&c, "default")["enabled_mods"],
        serde_json::json!(["probe"])
    );
}

#[test]
fn bad_plan_blocks_a_normal_launch_but_not_one_without_mods() {
    let c = Ctx::new();
    qm_manager::set_corrupt_plan_after_overlay(true);
    let refused = c.launch(Some(LaunchMethod::DirectExe));
    let st = launch_without_mods(&c);
    qm_manager::set_corrupt_plan_after_overlay(false);
    assert_eq!(refused.unwrap_err().kind, ErrorKind::InvalidInput);
    let st = st.unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    assert!(c.dll_present());
    assert!(!c.mods().join("probe").exists());
    assert_eq!(plan(&c, "default")["enabled_mods"], serde_json::json!([]));
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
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

/// Another profile played the same slot after the launch without mods: putting the backup back
/// would undo that, so nothing is offered.
#[test]
fn the_save_is_not_offered_back_once_another_profile_played_the_slot() {
    let c = Ctx::new();
    let play = |profile: &str, without_mods: bool| {
        c.sink.clear();
        if without_mods {
            launch_without_mods(&c).unwrap();
        } else {
            c.launch_profile(profile, None).unwrap();
        }
        c.probe.set_running(Some(FAKE_PID));
        c.probe.exit(FAKE_PID);
        c.wait_for(is_idle);
    };
    let mut other = c.fx.paths.get_profile("default").unwrap();
    other.id = "other".into();
    other.name = "Other".into();
    c.fx.paths.save_profile(&other).unwrap();
    std::fs::write(c.fx.save_dir.join("saveMNB3.lua"), "with mods").unwrap();
    play("default", true);
    assert!(c.svc.save_put_back_offer().is_some());
    play("other", false);
    let mut s = c.fx.paths.load_settings();
    s.active_profile_id = "default".into();
    c.fx.paths.save_settings(&s).unwrap();
    assert_eq!(c.svc.save_put_back_offer(), None);
}

#[test]
fn a_launch_without_mods_asks_when_the_save_cannot_be_backed_up() {
    let c = Ctx::new();
    // A file where the backups folder goes: the backup cannot be made.
    let backups = c.fx.paths.saves_dir.join(c.slot().id).join("backups");
    let _ = std::fs::remove_dir_all(&backups);
    std::fs::create_dir_all(backups.parent().unwrap()).unwrap();
    std::fs::write(&backups, "not a folder").unwrap();
    let err = launch_without_mods(&c).unwrap_err();
    assert_eq!(err.kind, ErrorKind::BackupFailed);
    assert!(!c.mods_present() && c.fx.paths.list_runs("default").is_empty());
    assert_eq!(c.svc.game_status().stage, GameStage::Idle);
    // The player went on.
    let st = c
        .svc
        .game_launch(LaunchRequest {
            profile_id: "default".into(),
            method: None,
            without_mods: true,
            without_backup: true,
        })
        .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    assert_eq!(c.svc.save_put_back_offer(), None);
}

/// A Mod Engine test is a test run with a backup, also when no other mod is on.
#[test]
fn an_engine_test_with_no_other_mod_on_backs_up_the_save() {
    let c = Ctx::new();
    let mut s = c.fx.paths.load_settings();
    s.auto_backup_saves = false;
    c.fx.paths.save_settings(&s).unwrap();
    let dir = s.workspace_mods_dir.unwrap().join("Probe");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("mod.json"),
        r#"{"id": "probe", "name": "Probe", "version": "1.0.0"}"#,
    )
    .unwrap();
    assert!(c
        .svc
        .engine_test_plan("Probe")
        .unwrap()
        .turned_off
        .is_empty());
    let st = c.svc.engine_test_launch("Probe").unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(st.is_modded && c.mods().join("probe").exists());
    let trial = c.fx.paths.last_run("default").unwrap().trial.unwrap();
    assert_eq!(trial.label, "Test of Probe");
    let backup = trial.save_backup_id.expect("the test backed up the save");
    assert!(c.slot().backups.iter().any(|b| b.id == backup));
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

// ---- Run log ----

use qm_manager::runs::{RunEntry, RunOutcome, MAX_RUNS};

impl Ctx {
    /// The run id the launcher wrote into the staged launch-config.json.
    fn run_id(&self) -> String {
        self.launch_config("default")["run_id"]
            .as_str()
            .expect("launch-config.json carries a run id")
            .to_string()
    }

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

    /// Launches directly, lets `before_exit` play the game, exits with `code` and returns
    /// the finished run.
    fn run_once(&self, code: Option<u32>, before_exit: impl FnOnce(&Ctx, &str)) -> RunEntry {
        self.launch(Some(LaunchMethod::DirectExe)).unwrap();
        self.probe.set_running(Some(FAKE_PID));
        let run_id = self.run_id();
        before_exit(self, &run_id);
        self.sink.clear();
        self.probe.exit_with(FAKE_PID, code);
        self.wait_for(is_idle);
        let run = self.fx.paths.last_run("default").unwrap();
        assert_eq!(run.run_id, run_id);
        assert!(!run.is_open());
        run
    }
}

fn now() -> String {
    qm_core::time::LocalTime::now().to_string()
}

#[test]
fn a_run_with_the_clean_exit_mark_is_clean_and_health_keeps_it() {
    let c = Ctx::new();
    let run = c.run_once(Some(0), |c, id| {
        assert!(
            c.fx.paths.open_run("default").is_some(),
            "open while running"
        );
        c.write_report(serde_json::json!({
            "qm_version": "1.0.0",
            "timestamp": now(),
            "profile_id": "default",
            "run_id": id,
            "clean_exit": true,
            "total_patches_applied": 2,
            "plan_warnings": ["one entry skipped"],
        }));
    });
    assert_eq!(run.outcome, RunOutcome::Clean);
    assert_eq!(run.exit_code, Some(0));
    assert_eq!(run.mods, vec![("probe".to_string(), "1.0.0".to_string())]);
    assert!(run.plan_stamp.is_some());
    let report = run.report.clone().unwrap();
    assert_eq!(report.total_patches_applied, 2);
    assert_eq!(report.plan_warnings, vec!["one entry skipped".to_string()]);

    // The junction is gone, so the game folder has no report; Health reads the run log.
    assert!(!c.mods_present());
    let health = wait_health(&c.svc);
    assert!(health.patch_report.is_none());
    assert_eq!(health.last_run, Some(run.clone()));
    assert_eq!(c.svc.runs_list("default").unwrap(), vec![run]);
}

#[test]
fn a_crash_report_with_the_run_id_is_a_lua_error() {
    let c = Ctx::new();
    let run = c.run_once(Some(0), |c, id| {
        c.write_crash("crash-old", Some("another-run"), &now());
        c.write_crash("crash-new", Some(id), &now());
    });
    assert_eq!(run.outcome, RunOutcome::LuaError);
    assert_eq!(run.crashes, vec!["crash-new".to_string()]);
    assert_eq!(run.message.as_deref(), Some("attempt to index a nil value"));
    let listed = c.svc.crashes_list();
    let crash = listed.iter().find(|x| x.id == "crash-new").unwrap();
    assert_eq!(crash.run_id.as_deref(), Some(run.run_id.as_str()));
}

#[test]
fn an_old_dll_report_without_a_run_id_links_by_time_and_profile() {
    let c = Ctx::new();
    let run = c.run_once(Some(0), |c, _| {
        c.write_report(serde_json::json!({
            "timestamp": now(),
            "profile_id": "default",
            "clean_exit": true,
        }));
        c.write_crash("crash-old-dll", None, &now());
    });
    assert!(run.report.is_some());
    assert_eq!(run.crashes, vec!["crash-old-dll".to_string()]);
    assert_eq!(run.outcome, RunOutcome::LuaError);

    // A report from before this run, or from another profile, is not this run's.
    let run = c.run_once(Some(0), |c, _| {
        c.write_report(serde_json::json!({
            "timestamp": "2020-01-01T00:00:00+00:00[UTC]",
            "profile_id": "default",
            "clean_exit": true,
        }));
    });
    assert_eq!(run.report, None);
    assert!(
        run.crashes.is_empty(),
        "the first run's crash is not this run's"
    );
    assert_eq!(run.outcome, RunOutcome::Closed);
    let run = c.run_once(Some(0), |c, _| {
        c.write_report(serde_json::json!({
            "timestamp": now(),
            "profile_id": "other",
            "clean_exit": true,
        }));
    });
    assert_eq!(run.report, None);
}

#[test]
fn the_run_log_keeps_twenty_runs() {
    let c = Ctx::new();
    let old: Vec<RunEntry> = (0..MAX_RUNS)
        .map(|i| RunEntry {
            run_id: format!("old-{i}"),
            started_at: "2026-01-01T00:00:00Z".into(),
            ended_at: Some("2026-01-01T01:00:00Z".into()),
            outcome: RunOutcome::Clean,
            ..RunEntry::default()
        })
        .collect();
    let file = c.fx.paths.runs_file("default");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, serde_json::to_string(&old).unwrap()).unwrap();

    let run = c.run_once(Some(0), |_, _| {});
    let runs = c.svc.runs_list("default").unwrap();
    assert_eq!(runs.len(), MAX_RUNS);
    assert_eq!(runs[0], run, "newest first");
    assert_eq!(runs[MAX_RUNS - 1].run_id, "old-1", "the oldest went");
    assert_eq!(c.svc.runs_list("..").unwrap_err().kind, ErrorKind::NotFound);
}

#[test]
fn a_steam_timeout_finishes_the_run_as_unknown() {
    let c = Ctx::new();
    c.launch(Some(LaunchMethod::SteamUrl)).unwrap();
    c.wait_for(|s| matches!(s, GameStage::Failed { .. }));
    let run = c.fx.paths.last_run("default").unwrap();
    assert!(!run.is_open());
    assert_eq!(run.outcome, RunOutcome::Unknown);
    assert_eq!(run.message.as_deref(), Some(STEAM_TIMEOUT_MSG));
}

#[test]
fn a_launch_without_mods_logs_a_run_with_no_mods() {
    let c = Ctx::new();
    launch_without_mods(&c).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let run_id = c.run_id();
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    let run = c.fx.paths.last_run("default").unwrap();
    assert_eq!(run.run_id, run_id);
    assert!(run.mods.is_empty());
    assert!(run.active_fixes.is_empty());
    assert_eq!(run.outcome, RunOutcome::Closed);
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
use qm_service::{SuspectKind, TrialRequest};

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

/// Opens a block after the console line.
const OPENER: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "open_block"
target = "conf.lua"
pattern = "t.console = false"
position = "after"
payload = "if t.console then"
"#;

/// Closes the block OPENER opened.
const CLOSER: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "close_block"
target = "conf.lua"
pattern = "if t.console then"
position = "after"
payload = "end"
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

/// The staged plan's mods.
fn staged_mods(c: &Ctx) -> Vec<String> {
    serde_json::from_value(plan(c, "default")["enabled_mods"].clone()).unwrap_or_default()
}

fn ledger_fix_ids(c: &Ctx) -> Vec<String> {
    let p = c.fx.paths.get_profile("default").unwrap();
    qm_manager::fixes::fixes(&p).map(|f| f.id.clone()).collect()
}

#[test]
fn a_trial_pauses_the_fix_in_the_staged_plan_only() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    // A Disable fix in the ledger; the trial pauses it.
    c.svc.patch_set_enabled("console_on", false).unwrap();
    c.warm();
    let fix = ledger_fix_ids(&c).pop().unwrap();
    assert_eq!(staged_disabled(&c), vec!["console_on".to_string()]);
    let before = c.profile_json();

    let preview = c
        .svc
        .trial_preview(TrialChanges {
            pause_fixes: vec![fix.clone()],
            ..TrialChanges::default()
        })
        .unwrap();
    assert_eq!(preview.impact.files_changed, vec!["conf.lua".to_string()]);
    assert!(!preview.impact.breaks_file);

    let st = c
        .trial(TrialChanges {
            pause_fixes: vec![fix.clone()],
            ..TrialChanges::default()
        })
        .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(st.stage, GameStage::Running { pid: FAKE_PID });
    // The game runs the plan with the fix paused; the profile keeps it running.
    assert!(staged_disabled(&c).is_empty());
    assert!(c.mods().join("tweak").exists());
    assert_eq!(c.profile_json(), before);
    let open = c.fx.paths.open_run("default").unwrap();
    let trial = open.trial.clone().unwrap();
    assert_eq!(trial.pause_fixes, vec![fix.clone()]);
    assert_eq!(trial.label, "the test subject");
    assert!(!open.active_fixes.contains(&fix));

    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);
    // The profile file is untouched and its own plan is staged again.
    assert_eq!(c.profile_json(), before);
    assert_eq!(staged_disabled(&c), vec!["console_on".to_string()]);
    let run = c.fx.paths.last_run("default").unwrap();
    assert_eq!(run.run_id, open.run_id);
    assert!(!run.is_open());
    assert_eq!(run.trial.unwrap().step, 1);
    assert!(ledger_fix_ids(&c).contains(&fix));
}

#[test]
fn a_trial_backs_up_the_save_even_with_auto_backups_off() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    let mut s = c.fx.paths.load_settings();
    s.auto_backup_saves = false;
    c.fx.paths.save_settings(&s).unwrap();
    let save = c.fx.save_dir.join("saveMNB3.lua");
    std::fs::write(&save, "before the test").unwrap();

    c.trial(TrialChanges {
        disable_mods: vec!["tweak".into()],
        ..TrialChanges::default()
    })
    .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(
        !c.mods().join("tweak").exists(),
        "the trial left the mod out"
    );
    assert!(!staged_mods(&c).contains(&"tweak".to_string()));
    // The game writes the save while it runs.
    std::fs::write(&save, "written by the test").unwrap();
    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);

    let slot = c.slot();
    let backups: Vec<_> = slot
        .backups
        .iter()
        .filter(|b| b.label == "trial 1")
        .collect();
    assert_eq!(backups.len(), 1, "{:?}", slot.backups);
    assert_eq!(
        std::fs::read_to_string(backups[0].path.join("saveMNB3.lua")).unwrap(),
        "before the test"
    );
    assert!(
        !slot
            .backups
            .iter()
            .any(|b| b.label.starts_with("Auto-backup")),
        "{:?}",
        slot.backups
    );
    let trial = c.fx.paths.last_run("default").unwrap().trial.unwrap();
    assert_eq!(trial.save_slot_id.as_deref(), Some(slot.id.as_str()));
    assert_eq!(
        trial.save_backup_id.as_deref(),
        Some(backups[0].id.as_str())
    );
    // The mod is back in the staged plan.
    assert!(staged_mods(&c).contains(&"tweak".to_string()));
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

#[cfg(windows)]
#[test]
fn a_save_that_cannot_be_copied_refuses_the_trial() {
    use std::os::windows::fs::OpenOptionsExt;
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    let save = c.fx.save_dir.join("saveMNB3.lua");
    std::fs::write(&save, "before the test").unwrap();
    let staged = plan(&c, "default");
    let runs = c.fx.paths.list_runs("default").len();
    // Locked by another program (cloud sync, antivirus): the backup would miss it.
    let lock = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&save)
        .unwrap();
    let err = c
        .trial(TrialChanges {
            disable_mods: vec!["tweak".into()],
            ..TrialChanges::default()
        })
        .unwrap_err();
    drop(lock);
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(
        err.message,
        "Your save could not be backed up, so the test was not started."
    );
    assert_eq!(plan(&c, "default"), staged, "nothing staged");
    assert!(!c.mods_present());
    assert_eq!(c.fx.paths.list_runs("default").len(), runs);
    assert!(
        !c.slot().backups.iter().any(|b| b.label == "trial 1"),
        "no incomplete backup is kept"
    );
}

#[test]
fn an_empty_trial_and_the_vanilla_profile_are_refused() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    let err = c.trial(TrialChanges::default()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    c.svc.profile_activate("vanilla").unwrap();
    let err = c
        .trial(TrialChanges {
            disable_mods: vec!["tweak".into()],
            ..TrialChanges::default()
        })
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::InvalidInput);
    assert!(!c.mods_present());
}

#[test]
fn a_trial_that_breaks_a_file_is_refused() {
    let mods = [("opener", 10, OPENER), ("closer", 20, CLOSER)];
    let Some(c) = Ctx::with_mods_if(&mods, with_game_lua) else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    let changes = TrialChanges {
        disable_patches: vec!["close_block".into()],
        ..TrialChanges::default()
    };
    let preview = c.svc.trial_preview(changes.clone()).unwrap();
    assert!(preview.impact.breaks_file, "{:?}", preview.impact);
    let staged = plan(&c, "default");

    let err = c.trial(changes).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(
        err.message,
        "This test would stop conf.lua from compiling, so it was not started."
    );
    assert_eq!(plan(&c, "default"), staged);
    assert!(!c.mods_present());
    assert!(c
        .slot()
        .backups
        .iter()
        .all(|b| !b.label.starts_with("trial")));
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

#[test]
fn a_crash_in_an_adjusted_copy_offers_a_test_without_its_fix() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    c.svc.patch_set_enabled("console_on", false).unwrap();
    let fix = ledger_fix_ids(&c).pop().unwrap();
    let label = qm_manager::fixes::find(&c.fx.paths.get_profile("default").unwrap(), &fix)
        .unwrap()
        .label;
    c.write_suspect_crash(
        "crash-copy",
        serde_json::json!({
            "suspected_mod_id": "tweak",
            "suspected_patch_id": "glue:console_on",
            "suspected_patch_name": "Console on",
            "suspected_fix_ids": [fix],
            "suspected_adjusted_copy": true,
        }),
    );
    let s = c.svc.crash_suspect("crash-copy").unwrap().unwrap();
    assert_eq!(s.kind, SuspectKind::Fix);
    assert_eq!(s.id, fix);
    assert_eq!(s.label, format!("the fix \"{label}\""));
    assert_eq!(s.name, label);
    // The copy is the profile's: never its base mod.
    assert_eq!(
        s.changes,
        TrialChanges {
            pause_fixes: vec![fix.clone()],
            ..TrialChanges::default()
        }
    );

    // A mod's own patch is tested without that patch; a report with only a mod, without the mod.
    c.write_suspect_crash(
        "crash-patch",
        serde_json::json!({
            "suspected_mod_id": "tweak",
            "suspected_patch_id": "console_on",
            "suspected_patch_name": "Console on",
        }),
    );
    let s = c.svc.crash_suspect("crash-patch").unwrap().unwrap();
    assert_eq!(s.kind, SuspectKind::Patch);
    assert_eq!(s.label, "the patch \"Console on\" of tweak");
    assert_eq!(s.name, "Console on");
    assert_eq!(s.changes.disable_patches, vec!["console_on".to_string()]);
    let s = c.svc.crash_suspect("crash-new").unwrap_err();
    assert_eq!(s.kind, ErrorKind::NotFound);
    c.write_crash("crash-mod", None, &now());
    let s = c.svc.crash_suspect("crash-mod").unwrap().unwrap();
    assert_eq!(s.kind, SuspectKind::Mod);
    assert_eq!(s.changes.disable_mods, vec!["probe".to_string()]);
    c.write_suspect_crash("crash-none", serde_json::json!({"suspected_mod_id": null}));
    assert_eq!(c.svc.crash_suspect("crash-none").unwrap(), None);
}

// ---- Bisect ----

use qm_service::{BisectEnd, BisectView, CandidateSource, TrialResult};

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

/// The Safe launch dialog asks for the next preview as soon as the game is idle again, while
/// the simulation the restage asked for is still running: the preview waits for it.
#[test]
fn a_preview_right_after_a_trial_ends_waits_for_the_simulation() {
    let (c, _) = bisect_ctx(8);
    c.svc.bisect_start("r-crash").unwrap();
    c.warm();
    c.svc.bisect_launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let open = c.fx.paths.open_run("default").unwrap();
    c.write_crash("crash-t1", Some(&open.run_id), &now());
    // The simulation is slower than the dialog's next call.
    let hold = qm_service::testing::hold_pass(&c.svc, qm_service::JobKind::Simulation);
    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(hold);
    });
    let p = c.svc.bisect_preview().unwrap();
    assert!(p.preview.is_some(), "{:?}", p.bisect);
    let next = p.bisect.next.clone().unwrap();
    assert!(c.svc.trial_preview(next.changes).is_ok());
    release.join().unwrap();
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

#[test]
fn two_unknown_results_stop_the_bisect_with_could_not_tell() {
    let (c, _) = bisect_ctx(4);
    let v = c.svc.bisect_start("r-crash").unwrap();
    let split = v.next.clone().unwrap();

    // A launch that never sees the game is an unknown result at once.
    c.warm();
    c.svc.bisect_launch(Some(LaunchMethod::SteamUrl)).unwrap();
    c.wait_for(|s| matches!(s, GameStage::Failed { .. }));
    let v = c.svc.bisect_get().bisect.unwrap();
    assert_eq!(v.trials.len(), 1);
    assert_eq!(v.trials[0].result, TrialResult::Unknown);
    assert_eq!(v.end, None);
    // The same split runs again.
    assert_eq!(v.next.as_ref().unwrap().left_out, split.left_out);
    assert_eq!(v.next.as_ref().unwrap().step, 2);

    // A game closed without the clean-exit mark: the user is asked.
    c.warm();
    c.svc.bisect_launch(Some(LaunchMethod::DirectExe)).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    c.sink.clear();
    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);
    let v = c.svc.bisect_get().bisect.unwrap();
    assert!(v.ask);
    assert_eq!(v.trials.len(), 1);
    let err = c.svc.bisect_launch(None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    let v = c.svc.bisect_answer(TrialResult::Unknown).unwrap();
    assert_eq!(v.end, Some(BisectEnd::CouldNotTell));
    assert_eq!(
        v.message.as_deref(),
        Some("Two tests could not tell whether the problem happened.")
    );
    assert_eq!(
        c.svc.bisect_answer(TrialResult::Fine).unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

#[test]
fn a_launcher_restart_ends_the_bisect_with_a_note() {
    let (c, fixes) = bisect_ctx(4);
    assert_eq!(c.svc.bisect_get().note, None);
    c.svc.bisect_start("r-crash").unwrap();
    let v = c.bisect_trial(&fixes[3]);
    assert_eq!(v.end, None);

    // A new service on the same files: the search was in memory only.
    let svc = Service::new(c.fx.paths.clone(), c.sink.clone(), c.probe.clone())
        .with_net(NetPolicy::deny_all());
    let status = svc.bisect_get();
    assert_eq!(status.bisect, None);
    assert_eq!(
        status.note.as_deref(),
        Some("The search for the cause ended when QuarterMaster closed. Start it again if the problem is still there.")
    );
    assert_eq!(
        svc.bisect_launch(None).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(svc.bisect_preview().unwrap_err().kind, ErrorKind::NotFound);
    // Starting again works and clears the note.
    svc.warm_mods();
    svc.warm_vanilla();
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    let v = svc.bisect_start("r-crash").unwrap();
    assert!(v.trials.is_empty());
    assert_eq!(svc.bisect_get().note, None);
}

#[test]
fn bisect_candidates_follow_the_plan_order() {
    let toml = many_patches(8);
    let c = Ctx::with_mods(&[("multi", 10, &toml)]);
    c.svc.patch_set_enabled("p5", false).unwrap();
    c.svc.patch_set_enabled("p6", false).unwrap();
    let (a, b) = (c.fix_for("p5"), c.fix_for("p6"));
    // The last clean run had both fixes.
    let clean = RunEntry {
        run_id: "r-clean".into(),
        started_at: qm_core::time::Timestamp::now().to_string(),
        ended_at: Some(qm_core::time::Timestamp::now().to_string()),
        active_fixes: vec![a.clone(), b.clone()],
        outcome: RunOutcome::Clean,
        ..RunEntry::default()
    };
    std::thread::sleep(Duration::from_millis(20));
    // Since then: b paused and resumed, and a new fix for p7.
    c.svc.fix_set_paused(&b, true).unwrap();
    c.svc.fix_set_paused(&b, false).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    c.svc.patch_set_enabled("p7", false).unwrap();
    let new = c.fix_for("p7");
    c.warm();
    c.write_suspect_crash(
        "crash-f",
        serde_json::json!({
            "suspected_mod_id": "multi",
            "suspected_patch_id": "p1",
            "suspected_patch_name": "Patch 1",
            "crashing_file": "conf.lua",
            "code_snippet": [{
                "line_number": 2,
                "text": "-- p3",
                "is_crash_line": true,
                "attributed_mod_id": "multi",
                "attributed_patch_id": "p3",
            }],
        }),
    );
    c.write_runs(&[clean, c.crashed_run("r-crash", "crash-f")]);

    let v = c.svc.bisect_start("r-crash").unwrap();
    let got: Vec<(CandidateSource, String)> = v
        .candidates
        .iter()
        .map(|x| (x.source, x.suspect.id.clone()))
        .collect();
    let want = vec![
        (CandidateSource::Suspect, "p1".to_string()),
        (CandidateSource::RecentFix, new.clone()),
        (CandidateSource::RecentFix, b.clone()),
        (CandidateSource::CrashFile, "p3".to_string()),
        (CandidateSource::CrashFile, "p2".to_string()),
        (CandidateSource::CrashFile, "p4".to_string()),
        (CandidateSource::CrashFile, "p8".to_string()),
    ];
    assert_eq!(got, want);
    assert_eq!(
        v.candidates[0].suspect.label,
        "the patch \"Patch 1\" of multi"
    );
    assert_eq!(
        v.candidates[3].suspect.label,
        "the patch \"Patch 3\" of multi"
    );

    // A test without the suspect crashed too: the suspect is not the cause.
    let mut runs = c.fx.paths.list_runs("default");
    let mut trial = c.crashed_run("r-trial", "crash-f");
    trial.trial = Some(qm_manager::runs::TrialInfo {
        step: 1,
        label: "the patch \"Patch 1\" of multi".into(),
        disable_patches: vec!["p1".into()],
        ..Default::default()
    });
    runs.push(trial);
    c.write_runs(&runs);
    let v = c.svc.bisect_start("r-crash").unwrap();
    assert_eq!(v.candidates.len(), 6);
    assert_eq!(v.candidates[0].suspect.id, new);
    assert_eq!(
        c.svc.bisect_start("nope").unwrap_err().kind,
        ErrorKind::NotFound
    );
    // Only a crashed run starts a search.
    assert_eq!(
        c.svc.bisect_start("r-clean").unwrap_err().kind,
        ErrorKind::InvalidInput
    );
}

/// The mods a crash's findings name come right after its suspect; once nothing else is left
/// to test, every enabled mod is a candidate.
#[test]
fn bisect_candidates_include_finding_mods_then_every_mod() {
    let plain = "[manifest]\nversion = \"1.0.0\"\n";
    let c = Ctx::with_mods(&[("moda", 10, plain), ("modb", 20, plain)]);
    c.warm();
    c.write_suspect_crash(
        "crash-m",
        serde_json::json!({
            "suspected_mod_id": null,
            "findings": [
                {"kind": "mod_value", "confidence": "high", "mod_id": "modb", "patch_id": null, "patch_name": null, "text": "t"},
                {"kind": "recent_warning", "confidence": "low", "mod_id": "moda", "patch_id": null, "patch_name": null, "text": "t"},
                {"kind": "patch_on_line", "confidence": "high", "mod_id": "moda", "patch_id": "x", "patch_name": "X", "text": "t"},
                {"kind": "mod_frame", "confidence": "medium", "mod_id": "gone", "patch_id": null, "patch_name": null, "text": "t"},
            ],
        }),
    );
    c.write_runs(&[c.crashed_run("r-crash", "crash-m")]);
    let v = c.svc.bisect_start("r-crash").unwrap();
    let got: Vec<(CandidateSource, String)> = v
        .candidates
        .iter()
        .map(|x| (x.source, x.suspect.id.clone()))
        .collect();
    // A low finding, the patch on the line (the suspect's own) and a mod the profile does not
    // load are left out.
    assert_eq!(got, vec![(CandidateSource::Finding, "modb".to_string())]);
    assert_eq!(v.candidates[0].suspect.changes.disable_mods, ["modb"]);

    // A test without modb crashed too: every other mod is next.
    let mut runs = c.fx.paths.list_runs("default");
    let mut trial = c.crashed_run("r-trial", "crash-m");
    trial.trial = Some(qm_manager::runs::TrialInfo {
        step: 1,
        label: "modb".into(),
        disable_mods: vec!["modb".into()],
        ..Default::default()
    });
    runs.push(trial);
    c.write_runs(&runs);
    let v = c.svc.bisect_start("r-crash").unwrap();
    let got: Vec<(CandidateSource, String)> = v
        .candidates
        .iter()
        .map(|x| (x.source, x.suspect.id.clone()))
        .collect();
    // The fixture's own probe mod is enabled too.
    assert_eq!(
        got,
        vec![
            (CandidateSource::Mod, "probe".to_string()),
            (CandidateSource::Mod, "moda".to_string())
        ]
    );

    // A crash that names nothing goes to the mods straight away.
    c.write_suspect_crash("crash-n", serde_json::json!({"suspected_mod_id": null}));
    c.write_runs(&[c.crashed_run("r-none", "crash-n")]);
    let v = c.svc.bisect_start("r-none").unwrap();
    let ids: Vec<&str> = v.candidates.iter().map(|x| x.suspect.id.as_str()).collect();
    assert_eq!(ids, ["probe", "moda", "modb"]);
    assert!(v
        .candidates
        .iter()
        .all(|x| x.source == CandidateSource::Mod));
}

#[test]
fn a_bisect_skips_a_split_that_breaks_a_file() {
    let mods = [("opener", 10, OPENER), ("closer", 20, CLOSER)];
    let Some(c) = Ctx::with_mods_if(&mods, with_game_lua) else {
        eprintln!("lua51.dll not found; skipped");
        return;
    };
    c.write_suspect_crash(
        "crash-c",
        serde_json::json!({
            "suspected_mod_id": null,
            "crashing_file": "conf.lua",
            "code_snippet": [{
                "line_number": 3,
                "text": "end",
                "is_crash_line": true,
                "attributed_mod_id": "closer",
                "attributed_patch_id": "close_block",
            }],
        }),
    );
    c.write_runs(&[c.crashed_run("r-crash", "crash-c")]);
    let v = c.svc.bisect_start("r-crash").unwrap();
    let ids: Vec<&str> = v.candidates.iter().map(|x| x.suspect.id.as_str()).collect();
    assert_eq!(ids, vec!["close_block", "open_block"]);
    assert_eq!(v.next.as_ref().unwrap().left_out, vec![0]);
    // Without the closer the opener's block never ends: that test is skipped.
    let p = c.svc.bisect_preview().unwrap();
    assert_eq!(p.bisect.skipped, 1);
    assert_eq!(p.bisect.next.as_ref().unwrap().left_out, vec![1]);
    assert!(!p.preview.unwrap().impact.breaks_file);
}

// ---- Runs left open, test plans left staged, test reading ----

impl Ctx {
    /// A run of the default profile left open by a launcher that closed while the game ran.
    fn write_open_run(&self, run_id: &str, trial: Option<qm_manager::runs::TrialInfo>) {
        self.write_runs(&[RunEntry {
            run_id: run_id.into(),
            started_at: qm_core::time::Timestamp::now().to_string(),
            trial,
            ..RunEntry::default()
        }]);
    }

    /// A new service on the same files, as after a launcher restart; `game_running` sets
    /// whether its probe finds the game.
    fn restarted(&self, game_running: bool) -> (Service, Arc<FakeProbe>) {
        let probe = Arc::new(FakeProbe::new());
        if game_running {
            probe.set_running(Some(FAKE_PID));
        }
        let svc = Service::new(self.fx.paths.clone(), self.sink.clone(), probe.clone())
            .with_net(NetPolicy::deny_all());
        (svc, probe)
    }
}

#[test]
fn a_run_left_open_is_finished_from_its_report_and_crash_before_the_next_launch_stages() {
    let c = Ctx::new();
    c.write_open_run("r-left", None);
    let qm =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm");
    std::fs::create_dir_all(&qm).unwrap();
    let report =
        serde_json::json!({"run_id": "r-left", "profile_id": "default", "clean_exit": false});
    std::fs::write(qm.join("patch-report.json"), report.to_string()).unwrap();
    c.write_crash("crash-left", Some("r-left"), &now());

    // The next launch stages the profile again, which removes both files.
    let next = c.run_once(Some(0), |_, _| {});
    let runs = c.fx.paths.list_runs("default");
    assert_eq!(runs.len(), 2);
    let left = &runs[0];
    assert_eq!(left.run_id, "r-left");
    assert_eq!(left.outcome, RunOutcome::LuaError);
    assert_eq!(left.crashes, vec!["crash-left".to_string()]);
    assert!(left.report.is_some());
    assert_eq!(runs[1].run_id, next.run_id);
    // The crash still resolves after the staged crash log is gone.
    assert!(!qm
        .join("log")
        .join("crashes")
        .join("crash-left.json")
        .exists());
    let kept = c.svc.crashes_list();
    assert!(kept.iter().any(|x| x.id == "crash-left"), "{kept:?}");
    assert!(c.svc.crash_suspect("crash-left").is_ok());
}

#[test]
fn startup_finishes_a_run_left_open_and_stages_the_profiles_plan_after_a_test() {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    c.svc.patch_set_enabled("console_on", false).unwrap();
    c.warm();
    let fix = ledger_fix_ids(&c).pop().unwrap();
    c.trial(TrialChanges {
        pause_fixes: vec![fix],
        ..TrialChanges::default()
    })
    .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(staged_disabled(&c).is_empty(), "the test plan is staged");
    let open = c.fx.paths.open_run("default").unwrap();
    c.write_crash("crash-t", Some(&open.run_id), &now());

    // The launcher closes; the game exits unseen; the launcher starts again.
    let (svc, _probe) = c.restarted(false);
    svc.start();
    let run = c.fx.paths.last_run("default").unwrap();
    assert_eq!(run.run_id, open.run_id);
    assert!(!run.is_open());
    assert_eq!(run.outcome, RunOutcome::LuaError);
    assert_eq!(
        staged_disabled(&c),
        vec!["console_on".to_string()],
        "the profile's own plan is staged again"
    );
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    // The staged folder is no longer the test's, so a later start leaves it alone.
    let cfg = c.launch_config("default");
    assert!(cfg.get("run_id").is_none_or(|v| v.is_null()));
}

#[test]
fn a_standing_load_error_does_not_read_as_the_crash_coming_back() {
    let (c, fixes) = bisect_ctx(4);
    let culprit = fixes[1].clone();
    let mut v = c.svc.bisect_start("r-crash").unwrap();
    let mut trials = 0;
    while v.end.is_none() {
        c.warm();
        let p = c.svc.bisect_preview().unwrap();
        assert!(p.preview.is_some(), "{:?}", p.bisect);
        c.svc.bisect_launch(Some(LaunchMethod::DirectExe)).unwrap();
        c.probe.set_running(Some(FAKE_PID));
        let open = c.fx.paths.open_run("default").unwrap();
        let trial = open.trial.clone().unwrap();
        // One mod never loads, on every run; the game quits cleanly each time.
        c.write_report(serde_json::json!({
            "run_id": open.run_id,
            "clean_exit": true,
            "load_errors": [{"mod_id": "broken", "folder": "broken", "message": "patch file does not parse", "skipped_dependents": []}],
        }));
        if !trial.pause_fixes.contains(&culprit) {
            c.write_crash(
                &format!("crash-l{}", trial.step),
                Some(&open.run_id),
                &now(),
            );
        }
        c.sink.clear();
        c.probe.exit_with(FAKE_PID, Some(0));
        c.wait_for(is_idle);
        let run = c.fx.paths.last_run("default").unwrap();
        if trial.pause_fixes.contains(&culprit) {
            assert_eq!(run.outcome, RunOutcome::LoadError);
        }
        v = c.svc.bisect_get().bisect.unwrap();
        assert!(!v.ask, "a clean quit with a load error is read, not asked");
        trials += 1;
        assert!(trials <= 3);
    }
    assert_eq!(v.end, Some(BisectEnd::Found));
    assert_eq!(v.candidates[v.found.unwrap() as usize].suspect.id, culprit);
}

#[test]
fn a_search_that_ended_before_a_restart_leaves_no_note() {
    let (c, fixes) = bisect_ctx(4);
    c.svc.bisect_start("r-crash").unwrap();
    let v = c.bisect_trial(&fixes[3]);
    assert_eq!(v.end, None);
    c.svc.bisect_stop().unwrap();
    let (svc, _probe) = c.restarted(false);
    assert_eq!(
        svc.bisect_get(),
        qm_service::BisectStatus {
            bisect: None,
            note: None
        }
    );
}

// ---- The test plan mark ----

/// When the staged plan was last written; every staging writes it.
fn staged_plan_time(c: &Ctx) -> std::time::SystemTime {
    let file =
        c.fx.paths
            .profiles_dir
            .join("default")
            .join("Mods")
            .join("qm")
            .join("load-order.json");
    std::fs::metadata(file).unwrap().modified().unwrap()
}

/// A trial of the default profile that pauses its one fix, left running; the profile's own
/// plan turns `console_on` off.
fn running_trial() -> Ctx {
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    c.svc.patch_set_enabled("console_on", false).unwrap();
    c.warm();
    let fix = ledger_fix_ids(&c).pop().unwrap();
    c.trial(TrialChanges {
        pause_fixes: vec![fix],
        ..TrialChanges::default()
    })
    .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(staged_disabled(&c).is_empty(), "the test plan is staged");
    c
}

#[test]
fn a_restart_with_the_test_plan_mark_restages_once_and_clears_it() {
    let c = running_trial();
    let mark = c.fx.paths.staged_test_plan("default").unwrap();
    assert_eq!(mark.label.as_deref(), Some("the test subject"));
    assert_eq!(wait_health(&c.svc).test_plan, Some(mark));
    // Only the mark tells: the run log is gone.
    std::fs::remove_file(c.fx.paths.runs_file("default")).unwrap();

    // The launcher closes; the game exits unseen; the launcher starts again.
    let (svc, _probe) = c.restarted(false);
    svc.start();
    assert_eq!(staged_disabled(&c), vec!["console_on".to_string()]);
    assert!(c.fx.paths.staged_test_plan("default").is_none());
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    assert_eq!(wait_health(&svc).test_plan, None);

    // The next start leaves the staged folder alone.
    let staged_at = staged_plan_time(&c);
    let (again, _probe) = c.restarted(false);
    again.start();
    assert!(again.jobs().wait_idle(Duration::from_secs(30)));
    assert_eq!(staged_plan_time(&c), staged_at);
    assert_eq!(staged_disabled(&c), vec!["console_on".to_string()]);
}

#[test]
fn a_test_found_running_after_a_restart_restages_by_its_mark_when_it_exits() {
    let c = running_trial();
    std::fs::remove_file(c.fx.paths.runs_file("default")).unwrap();
    let (svc, probe) = c.restarted(true);
    assert_eq!(
        svc.game_status().stage,
        GameStage::Running { pid: FAKE_PID }
    );
    assert!(c.fx.paths.staged_test_plan("default").is_some());
    c.sink.clear();
    probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);
    assert_eq!(staged_disabled(&c), vec!["console_on".to_string()]);
    assert!(c.fx.paths.staged_test_plan("default").is_none());
}

#[test]
fn a_run_without_mods_marks_its_plan_until_the_profiles_own_is_staged_again() {
    let c = Ctx::new();
    c.svc
        .game_launch(LaunchRequest {
            profile_id: "default".into(),
            method: Some(LaunchMethod::DirectExe),
            without_mods: true,
            without_backup: false,
        })
        .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let mark = c.fx.paths.staged_test_plan("default").unwrap();
    assert_eq!(mark.label, None);
    c.sink.clear();
    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);
    assert!(c.fx.paths.staged_test_plan("default").is_none());
    // A normal launch stages the profile's own plan and leaves no mark.
    c.run_once(Some(0), |c, _| {
        assert!(c.fx.paths.staged_test_plan("default").is_none());
    });
}

#[test]
fn a_run_without_mods_of_vanilla_leaves_no_mark() {
    let c = Ctx::new();
    c.svc
        .game_launch(LaunchRequest {
            profile_id: "vanilla".into(),
            method: Some(LaunchMethod::DirectExe),
            without_mods: true,
            without_backup: false,
        })
        .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(c.fx.paths.staged_test_plan("vanilla").is_none());
    // The launcher closes while the game runs; the next start finds no warning.
    let (svc, probe) = c.restarted(true);
    svc.start();
    probe.exit_with(FAKE_PID, Some(0));
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
    assert_eq!(wait_health(&svc).test_plan, None);

    // A mark an earlier build left is cleared at startup.
    c.fx.paths.mark_test_plan_staged("vanilla", None).unwrap();
    let (svc, _probe) = c.restarted(false);
    svc.start();
    assert!(c.fx.paths.staged_test_plan("vanilla").is_none());
}

/// What installed mods declare as save content goes to the game with every
/// launch with mods, also for a mod that is off; a test launch without mods passes none.
#[test]
fn launch_passes_the_declared_save_content_of_installed_mods() {
    let c = Ctx::new();
    c.fx.add_mod(
        "gunpack",
        "1.0.0",
        "[mod]\nid = \"gunpack\"\nname = \"gunpack\"\nversion = \"1.0.0\"\n",
    );
    // The installed copy, not the folder it was imported from.
    let installed = c.fx.paths.list_installed_mods();
    let gunpack = installed
        .iter()
        .find(|m| m.manifest.id == "gunpack")
        .unwrap();
    let file = gunpack.install_path.join("mod.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    json["save_content"] = serde_json::json!({"weapons": {"example_rifle": "k98"}});
    std::fs::write(&file, json.to_string()).unwrap();

    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    let cfg = c.launch_config("default");
    assert_eq!(
        cfg["save_content"]["gunpack"]["weapons"]["example_rifle"], "k98",
        "{cfg}"
    );
    assert!(cfg["save_content"].get("probe").is_none());
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);

    c.sink.clear();
    launch_without_mods(&c).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(c.launch_config("default").get("save_content").is_none());
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
}

/// A diagnostic test run stages the profile unchanged, tells the game what to
/// watch, backs up the save first, and its result is read from the run log afterwards.
#[test]
fn a_diagnostic_run_watches_names_and_keeps_what_the_game_reported() {
    use qm_service::DiagnosticRunRequest;
    let c = Ctx::with_mods(&[("tweak", 10, TWEAK)]);
    let save = c.fx.save_dir.join("saveMNB3.lua");
    std::fs::write(&save, "before the run").unwrap();
    assert!(c.svc.diagnostic_run_result().is_none());

    let req = |globals: &[&str], hooks: &[&str]| DiagnosticRunRequest {
        globals: globals.iter().map(|s| s.to_string()).collect(),
        hooks: hooks.iter().map(|s| s.to_string()).collect(),
        method: None,
    };
    // Nothing to watch, and names that are not names, are refused before anything starts.
    for bad in [
        req(&[], &[" "]),
        req(&["a.b"], &[]),
        req(&["x"], &["a.b.c"]),
        req(&["1x"], &[]),
    ] {
        let err = c.svc.game_launch_diagnostic(bad).unwrap_err();
        assert_eq!(err.kind, ErrorKind::InvalidInput, "{}", err.message);
    }
    assert!(c.fx.paths.list_runs("default").is_empty());

    c.svc
        .game_launch_diagnostic(req(
            &["loadModSettings", " loadModSettings "],
            &["Events.fire"],
        ))
        .unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(
        staged_mods(&c).contains(&"tweak".to_string()),
        "nothing is left out"
    );
    let cfg = c.launch_config("default");
    assert_eq!(
        cfg["diagnostics"]["globals"],
        serde_json::json!(["loadModSettings"])
    );
    assert_eq!(
        cfg["diagnostics"]["hooks"],
        serde_json::json!(["Events.fire"])
    );
    let open = c.svc.diagnostic_run_result().unwrap();
    assert!(open.running && !open.reported);

    // What the game writes while it runs.
    let run_id = cfg["run_id"].as_str().unwrap().to_string();
    let report = serde_json::json!({
        "profile_id": "default", "run_id": run_id, "clean_exit": true,
        "globals_trace": [{"name": "loadModSettings", "patch_id": "tweak:p", "mod_id": "tweak",
            "source": "@main.lua", "line": 12, "value_type": "function", "identity": "function: 0x1", "seq": 1}],
        "hook_calls": [{"name": "Events.fire", "total": 3, "callers": [
            {"source": "@main.lua", "line": 40, "calls": 3}]}],
    });
    std::fs::write(
        c.mods().join("qm").join("patch-report.json"),
        report.to_string(),
    )
    .unwrap();
    c.probe.exit_with(FAKE_PID, Some(0));
    c.wait_for(is_idle);

    let done = c.svc.diagnostic_run_result().unwrap();
    assert!(!done.running && done.reported);
    assert_eq!(done.run_id, run_id);
    assert_eq!(done.watched.globals, ["loadModSettings"]);
    assert_eq!(done.globals_trace.len(), 1);
    assert_eq!(done.globals_trace[0].mod_id, "tweak");
    assert_eq!(done.hook_calls[0].callers[0].calls, 3);
    let run = c.fx.paths.last_run("default").unwrap();
    assert_eq!(run.trial.as_ref().unwrap().label, "Diagnostic test run");
    assert!(c
        .slot()
        .backups
        .iter()
        .any(|b| b.label == "Before diagnostic run"));

    // The next normal launch watches nothing.
    c.sink.clear();
    c.launch(None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(c.launch_config("default").get("diagnostics").is_none());
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    // The diagnostic run is still the newest one of its kind.
    assert_eq!(c.svc.diagnostic_run_result().unwrap().run_id, run_id);
}

// ---- the game's language ----

fn speak(c: &Ctx, code: &str) {
    if code != "en" {
        let pack = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../languages")
            .join(code);
        c.fx.paths.add_language(&pack).unwrap();
    }
    let view = c
        .svc
        .settings_update(qm_service::SettingsPatch {
            language: Some(code.into()),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(view.language_used, code);
}

/// The names in the staged Mods folder of `profile`.
fn staged_names(c: &Ctx, profile: &str) -> Vec<String> {
    let dir = c.fx.paths.profiles_dir.join(profile).join("Mods");
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The Vanilla profile in another language: the loader is in the game folder for the run, asked
/// for the language and nothing else, and the save slot stays a vanilla one.
#[test]
fn vanilla_in_a_language_runs_the_loader_for_its_text_only() {
    let c = Ctx::new();
    speak(&c, "zh-Hans");
    let st = c.launch_profile("vanilla", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(!st.is_modded);
    assert!(c.dll_present() && c.mods_present());
    let cfg = c.launch_config("vanilla");
    assert_eq!(cfg["vanilla_mode"], true);
    assert_eq!(cfg["language"], "zh-Hans");
    assert_eq!(staged_names(&c, "vanilla"), ["qm"]);
    let mods = c.fx.paths.profiles_dir.join("vanilla").join("Mods");
    assert!(qm_core::language::Pack::load(&mods.join("qm/language")).is_ok());
    assert!(qm_core::language::achievement_blockers(&mods, &[], false).is_empty());
    let slot =
        c.fx.paths
            .list_save_profiles()
            .into_iter()
            .find(|s| s.id == "vanilla")
            .unwrap();
    assert!(slot.locked_vanilla && !slot.tags.modded);

    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    assert!(
        !c.dll_present() && !c.mods_present(),
        "nothing is left in the game folder"
    );
}

/// Back in English the Vanilla profile runs without the loader, and the pack is gone.
#[test]
fn vanilla_in_english_again_has_no_loader() {
    let c = Ctx::new();
    speak(&c, "zh-Hans");
    c.launch_profile("vanilla", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    c.probe.exit(FAKE_PID);
    c.wait_for(is_idle);
    c.sink.clear();
    speak(&c, "en");
    c.launch_profile("vanilla", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(!c.dll_present() && !c.mods_present());
    assert!(c.launch_config("vanilla").get("language").is_none());
    let mods = c.fx.paths.profiles_dir.join("vanilla").join("Mods");
    assert!(!mods.join("qm/language").exists());
}

/// What a mod's run left in the profile does not come along once its mods are off.
#[test]
fn a_profile_with_its_mods_off_stages_only_the_language() {
    let c = Ctx::new();
    speak(&c, "zh-Hans");
    let left = c.fx.paths.profiles_dir.join("default").join("overwrite");
    for f in ["other/qm.toml", "loose.lua", "qm/language/run.lua"] {
        let p = left.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }
    let mut prof = c.fx.paths.get_profile("default").unwrap();
    prof.enabled_mods.clear();
    c.fx.paths.save_profile(&prof).unwrap();
    c.launch_profile("default", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert_eq!(staged_names(&c, "default"), ["qm"]);
    assert_eq!(c.launch_config("default")["vanilla_mode"], true);
    let pack = c.fx.paths.profiles_dir.join("default/Mods/qm/language");
    assert!(qm_core::language::Pack::load(&pack).is_ok());
}

/// With mods the language comes along, and the run is a run with mods in every other way.
#[test]
fn mods_in_a_language_are_still_mods() {
    let c = Ctx::new();
    speak(&c, "zh-Hans");
    let left =
        c.fx.paths
            .profiles_dir
            .join("default/overwrite/qm/language");
    std::fs::create_dir_all(&left).unwrap();
    std::fs::write(left.join("run.lua"), "x").unwrap();
    let st = c.launch_profile("default", None).unwrap();
    c.probe.set_running(Some(FAKE_PID));
    assert!(st.is_modded);
    let cfg = c.launch_config("default");
    assert_eq!(cfg["vanilla_mode"], false);
    assert_eq!(cfg["language"], "zh-Hans");
    let mods = c.fx.paths.profiles_dir.join("default").join("Mods");
    assert!(
        !mods.join("qm/language/run.lua").exists(),
        "nothing gets into the staged pack"
    );
    assert!(!qm_core::language::achievement_blockers(&mods, &[], false).is_empty());
}

/// A file the game would load in place of its own is named, and moved away when asked.
#[test]
fn files_over_the_games_show_in_health_and_can_be_moved() {
    let c = Ctx::new();
    let save = c.fx.tmp.path().join("mnb");
    std::fs::create_dir_all(save.join("includes")).unwrap();
    std::fs::write(save.join("includes/localisation.lua"), "x").unwrap();
    std::fs::write(save.join("saveMNB3.lua"), "x").unwrap();
    let mut s = c.fx.paths.load_settings();
    s.save_dir_path = Some(save.clone());
    c.fx.paths.save_settings(&s).unwrap();
    let health = c.fx.paths.check_system_health();
    assert_eq!(
        health["save_overrides"],
        serde_json::json!(["includes/localisation.lua"])
    );
    let to = PathBuf::from(c.svc.save_overrides_move().unwrap());
    assert!(to.join("includes/localisation.lua").is_file());
    assert!(save.join("saveMNB3.lua").is_file());
    assert_eq!(
        c.fx.paths.check_system_health()["save_overrides"],
        serde_json::json!([])
    );
}
