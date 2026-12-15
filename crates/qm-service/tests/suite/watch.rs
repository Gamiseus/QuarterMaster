#![allow(clippy::unwrap_used)]
use crate::support;
#[allow(unused_imports)]
use crate::support::svc;
use qm_service::testing::{classify, RecordingSink};
use qm_service::{Classified, JobKind, LogSource, QmEvent, Scope};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SETTLE: Duration = Duration::from_secs(1);

fn log_dir(fx: &support::Fixture) -> PathBuf {
    let d = fx
        .paths
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("qm")
        .join("log");
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn wait_until(sink: &RecordingSink, pred: impl Fn(&[QmEvent]) -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        if pred(&sink.events()) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    pred(&sink.events())
}

fn log_lines(events: &[QmEvent], want: LogSource) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            QmEvent::LogLine { source, line } if *source == want => Some(line.clone()),
            _ => None,
        })
        .collect()
}

fn invalidated(events: &[QmEvent], want: Scope) -> usize {
    events
        .iter()
        .filter(|e| matches!(e, QmEvent::Invalidated { scope } if *scope == want))
        .count()
}

fn append(path: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

#[test]
fn classify_rules_table() {
    let (fx, _sink, s) = svc();
    let p = &fx.paths;
    let log = p
        .profiles_dir
        .join("default")
        .join("Mods")
        .join("qm")
        .join("log");
    // 1. Runtime logs and crash dumps under the profile's qm/log.
    assert_eq!(
        classify(&s, &log.join("latest.log")),
        Classified::Log(LogSource::Runtime)
    );
    assert_eq!(
        classify(&s, &log.join("err.log")),
        Classified::Log(LogSource::RuntimeErrors)
    );
    assert_eq!(
        classify(&s, &log.join("crashes").join("c1.txt")),
        Classified::CrashDir
    );
    // 2. Launcher log and other data logs.
    assert_eq!(
        classify(&s, &p.logs_dir.join("launcher.log")),
        Classified::Log(LogSource::Launcher)
    );
    assert_eq!(
        classify(&s, &p.logs_dir.join("crash-1.json")),
        Classified::CrashDir
    );
    // 3. Deployed Mods/ content is rebuilt by the launcher.
    let mods = p.profiles_dir.join("default").join("Mods");
    assert_eq!(
        classify(&s, &mods.join("some_mod").join("main.lua")),
        Classified::Ignore
    );
    // Widened rule 3: qm/ handshake files and other qm/log files are written by the game.
    assert_eq!(
        classify(&s, &mods.join("qm").join("launch-config.json")),
        Classified::Ignore
    );
    assert_eq!(classify(&s, &log.join("prev.log")), Classified::Ignore);
    if cfg!(windows) {
        let shouty = PathBuf::from(log.join("Latest.LOG").to_string_lossy().to_uppercase());
        assert_eq!(classify(&s, &shouty), Classified::Log(LogSource::Runtime));
    }
    // 4. Profile files.
    assert_eq!(
        classify(&s, &p.profiles_dir.join("default").join("profile.json")),
        Classified::Invalidate(Scope::Profiles)
    );
    // The run log and the test plan mark are Health's.
    for name in [
        "runs.json",
        "runs.json.tmp",
        "Runs.json.bad",
        "test-plan.json",
        "test-plan.json.tmp",
    ] {
        assert_eq!(
            classify(&s, &p.profiles_dir.join("default").join(name)),
            Classified::Invalidate(Scope::Health)
        );
    }
    // 5. Library.
    assert_eq!(
        classify(&s, &p.library_dir.join("m").join("1.0.0").join("mod.json")),
        Classified::Invalidate(Scope::Mods)
    );
    // 6. QM saves and the game's save folder.
    assert_eq!(
        classify(&s, &p.saves_dir.join("slot.sav")),
        Classified::Invalidate(Scope::Saves)
    );
    assert_eq!(
        classify(&s, &fx.save_dir.join("save1.dat")),
        Classified::Invalidate(Scope::Saves)
    );
    // 7. Everything else.
    assert_eq!(classify(&s, &p.cache_dir.join("x.bin")), Classified::Ignore);
    assert_eq!(
        classify(&s, &fx.game_dir.join("mnb.exe")),
        Classified::Ignore
    );
}

#[test]
fn a_workspace_file_is_a_workspace_change_and_skipped_folders_are_not() {
    let (fx, _sink, s) = svc();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    assert_eq!(
        classify(&s, &ws.join("FieldRadio").join("scripts").join("radio.lua")),
        Classified::Workspace {
            folder: "FieldRadio".into(),
            path: "scripts/radio.lua".into()
        }
    );
    for skipped in [
        ws.join("_game_dump").join("main.lua"),
        ws.join(".git").join("HEAD"),
        ws.join("FieldRadio").join(".git").join("index"),
        ws.join("FieldRadio").join(".radio.lua.1-0.qm-tmp"),
        ws.join("qm").join("x.toml"),
        ws.join("loose.txt"),
    ] {
        assert_eq!(
            classify(&s, &skipped),
            Classified::Ignore,
            "{}",
            skipped.display()
        );
    }
}

#[test]
fn an_edit_in_the_workspace_is_reported_with_its_mod_and_file() {
    let (fx, sink, s) = svc();
    let ws = fx.paths.load_settings().workspace_mods_dir.unwrap();
    std::fs::create_dir_all(ws.join("FieldRadio")).unwrap();
    std::fs::write(ws.join("FieldRadio").join("qm.toml"), "a").unwrap();
    let _w = s.start_watching().unwrap();
    std::thread::sleep(SETTLE);
    std::fs::write(ws.join("FieldRadio").join("qm.toml"), "b").unwrap();
    let seen = |ev: &[QmEvent]| {
        ev.iter().any(|e| {
            matches!(e, QmEvent::WorkspaceChanged { folder, path } if folder == "FieldRadio" && path == "qm.toml")
        })
    };
    assert!(wait_until(&sink, seen), "events: {:?}", sink.events());
    // Library mode: the installed mods did not change.
    assert_eq!(invalidated(&sink.events(), Scope::Mods), 0);
}

#[test]
fn game_log_writes_do_not_invalidate_profiles() {
    let (fx, sink, s) = svc();
    let latest = log_dir(&fx).join("latest.log");
    std::fs::write(&latest, "old line\n").unwrap();
    let _w = s.start_watching().unwrap();
    for i in 0..5 {
        append(&latest, &format!("line {i}\n"));
    }
    assert!(
        wait_until(&sink, |e| log_lines(e, LogSource::Runtime).len() >= 5),
        "events: {:?}",
        sink.events()
    );
    std::thread::sleep(SETTLE);
    let ev = sink.events();
    let lines = log_lines(&ev, LogSource::Runtime);
    assert_eq!(
        lines,
        (0..5).map(|i| format!("line {i}")).collect::<Vec<_>>()
    );
    assert_eq!(invalidated(&ev, Scope::Profiles), 0, "{ev:?}");
    assert_eq!(invalidated(&ev, Scope::LoadOrder), 0, "{ev:?}");
}

#[test]
fn library_change_emits_mods_once_per_batch() {
    let (fx, sink, s) = svc();
    // Occupy WarmMods so the refill (which also announces Mods) cannot run while we count.
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    s.jobs().spawn(JobKind::WarmMods, move |_| {
        let _ = rx.recv();
        Ok(None)
    });
    // Build the mod outside the library, then move it in with one rename so the change is a
    // single filesystem event regardless of disk speed.
    let staging = fx.tmp.path().join("staging").join("watched_mod");
    let version = staging.join("1.0.0");
    std::fs::create_dir_all(&version).unwrap();
    for i in 0..10 {
        std::fs::write(version.join(format!("f{i}.lua")), format!("-- {i}\n")).unwrap();
    }
    std::fs::create_dir_all(&fx.paths.library_dir).unwrap();
    let _w = s.start_watching().unwrap();
    std::fs::rename(&staging, fx.paths.library_dir.join("watched_mod")).unwrap();
    assert!(
        wait_until(&sink, |e| invalidated(e, Scope::Mods) >= 1),
        "events: {:?}",
        sink.events()
    );
    std::thread::sleep(SETTLE);
    let ev = sink.events();
    assert_eq!(invalidated(&ev, Scope::Mods), 1, "{ev:?}");
    drop(tx);
    assert!(s.jobs().wait_idle(Duration::from_secs(20)));
}

#[test]
fn log_truncation_resets_offset() {
    let (fx, sink, s) = svc();
    let err = log_dir(&fx).join("err.log");
    std::fs::write(&err, "before watching 1\nbefore watching 2\n").unwrap();
    let _w = s.start_watching().unwrap();
    append(&err, "after start\n");
    assert!(
        wait_until(&sink, |e| !log_lines(e, LogSource::RuntimeErrors)
            .is_empty()),
        "events: {:?}",
        sink.events()
    );
    // Shorter than the current offset: the tail restarts from the beginning.
    std::fs::write(&err, "fresh\n").unwrap();
    assert!(
        wait_until(&sink, |e| log_lines(e, LogSource::RuntimeErrors).len() >= 2),
        "events: {:?}",
        sink.events()
    );
    std::thread::sleep(SETTLE);
    let lines = log_lines(&sink.events(), LogSource::RuntimeErrors);
    assert_eq!(lines, vec!["after start".to_string(), "fresh".to_string()]);
}

#[test]
fn log_rotation_to_longer_file_restarts_tail() {
    let (fx, sink, s) = svc();
    let dir = log_dir(&fx);
    let latest = dir.join("latest.log");
    std::fs::write(&latest, "old 1\n").unwrap();
    let _w = s.start_watching().unwrap();
    // qm-core rotates latest.log -> prev.log; the new file is longer than the old offset.
    let staged = fx.tmp.path().join("new-latest.log");
    std::fs::write(&staged, "new line 1\nnew line 2\n").unwrap();
    std::fs::rename(&latest, dir.join("prev.log")).unwrap();
    std::fs::rename(&staged, &latest).unwrap();
    assert!(
        wait_until(&sink, |e| log_lines(e, LogSource::Runtime).len() >= 2),
        "events: {:?}",
        sink.events()
    );
    std::thread::sleep(SETTLE);
    assert_eq!(
        log_lines(&sink.events(), LogSource::Runtime),
        vec!["new line 1".to_string(), "new line 2".to_string()]
    );
}

#[test]
fn dropping_handle_stops_events() {
    let (fx, sink, s) = svc();
    let latest = log_dir(&fx).join("latest.log");
    std::fs::write(&latest, "").unwrap();
    let w = s.start_watching().unwrap();
    append(&latest, "seen\n");
    assert!(
        wait_until(&sink, |e| !log_lines(e, LogSource::Runtime).is_empty()),
        "events: {:?}",
        sink.events()
    );
    drop(w);
    std::thread::sleep(Duration::from_millis(100));
    let before = sink.events().len();
    append(&latest, "unseen\n");
    std::fs::write(fx.paths.library_dir.join("after-drop.txt"), "x").unwrap();
    std::thread::sleep(SETTLE);
    let ev = sink.events();
    assert_eq!(ev.len(), before, "{ev:?}");
}

#[test]
fn own_profile_write_invalidates_once_and_a_hand_edit_still_does() {
    let (fx, sink, s) = svc();
    fx.add_mod("probe", "1.0.0", support::PROBE_TOML);
    // The first staging of a profile also makes its folders and imports its fixes.
    s.mod_set_enabled("probe", false).unwrap();
    assert!(s.jobs().wait_idle(Duration::from_secs(20)));
    let _w = s.start_watching().unwrap();
    s.mod_set_enabled("probe", true).unwrap();
    std::thread::sleep(SETTLE);
    let ev = sink.events();
    let before = invalidated(&ev, Scope::Profiles);
    s.mod_set_enabled("probe", false).unwrap();
    std::thread::sleep(SETTLE);
    let ev = sink.events();
    assert_eq!(invalidated(&ev, Scope::Profiles), before + 1, "{ev:?}");
    // A hand edit outside the launcher is still seen.
    let file = fx.paths.profiles_dir.join("default").join("profile.json");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("{text}\n")).unwrap();
    assert!(
        wait_until(&sink, |e| invalidated(e, Scope::Profiles) >= before + 2),
        "events: {:?}",
        sink.events()
    );
    assert!(s.jobs().wait_idle(Duration::from_secs(20)));
}
