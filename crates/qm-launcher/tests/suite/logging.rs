//! Launcher log naming and startup rotation.
use log::{Level, Log, Record};
use qm_launcher_lib::logging::{log_file_path, open_log_file, rotate, FileLogger, ROTATE_BYTES};

#[test]
fn log_path_is_fixed_launcher_log() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = log_file_path(dir.path());
    assert!(path.ends_with("launcher.log"), "{}", path.display());
}

#[test]
fn rotate_moves_oversized_log_to_dot_one() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = log_file_path(dir.path());
    let previous = dir.path().join("launcher.log.1");
    std::fs::write(&previous, b"older").expect("seed .1");
    let f = std::fs::File::create(&path).expect("create");
    f.set_len(ROTATE_BYTES + 1).expect("set_len");
    drop(f);

    rotate(dir.path());

    assert!(!path.exists(), "launcher.log should have moved");
    let moved = std::fs::metadata(&previous).expect(".1 exists");
    assert_eq!(moved.len(), ROTATE_BYTES + 1, "older .1 is replaced");
}

#[test]
fn rotate_keeps_small_log_and_removes_daily_files() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = log_file_path(dir.path());
    std::fs::write(&path, b"small").expect("seed");
    let stale = dir.path().join("launcher.log.2026-10-29");
    std::fs::write(&stale, b"old daily").expect("seed daily");
    let crash = dir.path().join("launcher-crash-20261029-101010.log");
    std::fs::write(&crash, b"crash").expect("seed crash");

    rotate(dir.path());

    assert_eq!(std::fs::read(&path).expect("read"), b"small");
    assert!(!stale.exists(), "stale daily file removed");
    assert!(crash.exists(), "crash logs untouched");
    assert!(!dir.path().join("launcher.log.1").exists());
}

fn record(logger: &FileLogger, level: Level, target: &str, msg: &str) {
    logger.log(
        &Record::builder()
            .level(level)
            .target(target)
            .args(format_args!("{msg}"))
            .build(),
    );
}

#[test]
fn file_logger_appends_lines_and_quiets_patch_info() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = log_file_path(dir.path());
    std::fs::write(&path, "older\n").expect("seed");
    let logger = FileLogger::new(Some(open_log_file(dir.path()).expect("open")));

    record(&logger, Level::Info, "qm_service::ops", "kept info");
    record(&logger, Level::Debug, "qm_service::ops", "dropped debug");
    record(
        &logger,
        Level::Info,
        "qm_core::patch::loader",
        "dropped patch info",
    );
    record(
        &logger,
        Level::Warn,
        "qm_core::patch::loader",
        "kept patch warning",
    );
    record(&logger, Level::Error, "qm_core::log", "kept error");

    let text = std::fs::read_to_string(&path).expect("read");
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 4, "{text}");
    assert_eq!(lines[0], "older");
    assert!(
        lines[1].ends_with("  INFO qm_service::ops: kept info"),
        "{}",
        lines[1]
    );
    assert!(
        lines[2].ends_with("  WARN qm_core::patch::loader: kept patch warning"),
        "{}",
        lines[2]
    );
    assert!(
        lines[3].ends_with(" ERROR qm_core::log: kept error"),
        "{}",
        lines[3]
    );
    assert!(
        lines[1].starts_with("20") && lines[1].contains('T'),
        "{}",
        lines[1]
    );
}
