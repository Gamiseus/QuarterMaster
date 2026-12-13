//! File logging and the panic hook.
use log::{Level, LevelFilter, Log, Metadata, Record};
use std::backtrace::Backtrace;
use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const LOG_FILE: &str = "launcher.log";
/// Size at which the log is moved to `launcher.log.1` at startup.
pub const ROTATE_BYTES: u64 = 5 * 1024 * 1024;

/// The fixed launcher log path that qm-service reads and watches.
pub fn log_file_path(logs_dir: &Path) -> PathBuf {
    logs_dir.join(LOG_FILE)
}

/// Startup housekeeping: moves an oversized `launcher.log` to `launcher.log.1` (replacing the
/// older one) and deletes daily `launcher.log.20*` files left by the old naming.
pub fn rotate(logs_dir: &Path) {
    let current = log_file_path(logs_dir);
    let oversized = std::fs::metadata(&current).is_ok_and(|m| m.len() > ROTATE_BYTES);
    if oversized {
        let previous = logs_dir.join(format!("{LOG_FILE}.1"));
        if let Err(e) = std::fs::rename(&current, &previous) {
            eprintln!("could not rotate {}: {e}", current.display());
        }
    }
    let Ok(entries) = std::fs::read_dir(logs_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("launcher.log.20") {
            if let Err(e) = std::fs::remove_file(entry.path()) {
                eprintln!("could not delete {}: {e}", entry.path().display());
            }
        }
    }
}

/// Opens exactly `log_file_path(logs_dir)` for appending.
pub fn open_log_file(logs_dir: &Path) -> std::io::Result<File> {
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(log_file_path(logs_dir))
}

/// Writes each record as one line, `<UTC time>  <LEVEL> <target>: <message>`, to the file.
/// Unbuffered, so nothing is lost when the process exits without a flush.
pub struct FileLogger(Mutex<Option<File>>);

impl FileLogger {
    pub fn new(file: Option<File>) -> Self {
        Self(Mutex::new(file))
    }
}

impl Log for FileLogger {
    fn enabled(&self, meta: &Metadata) -> bool {
        // The patch engine reports every patch it applies. In the game that is the log; here each
        // check of a profile applies every patch several times, which filled the file with
        // megabytes of them and slowed the checks down. Its warnings and errors are kept.
        meta.level() <= Level::Info
            && !(meta.target().starts_with("qm_core::patch") && meta.level() > Level::Warn)
    }

    fn log(&self, record: &Record) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format!(
            "{}  {:>5} {}: {}\n",
            qm_core::time::Timestamp::now(),
            record.level(),
            record.target(),
            record.args()
        );
        let mut file = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(f) = file.as_mut() {
            if let Err(e) = f.write_all(line.as_bytes()) {
                eprintln!("launcher log write failed: {e}");
            }
        }
    }

    fn flush(&self) {}
}

static LOGGER: OnceLock<FileLogger> = OnceLock::new();

/// Appends to the fixed `<logs_dir>/launcher.log`, rotated once at startup.
pub fn init(logs_dir: &Path) {
    if let Err(e) = std::fs::create_dir_all(logs_dir) {
        eprintln!("could not create {}: {e}", logs_dir.display());
    }
    rotate(logs_dir);
    let file = open_log_file(logs_dir)
        .inspect_err(|e| eprintln!("launcher log unavailable: {e}"))
        .ok();
    match log::set_logger(LOGGER.get_or_init(|| FileLogger::new(file))) {
        Ok(()) => log::set_max_level(LevelFilter::Info),
        Err(e) => eprintln!("logger not installed: {e}"),
    }
}

/// Writes `launcher-crash-<yyyymmdd-hhmmss>.log` with the panic message and backtrace, then
/// runs the previous hook.
pub fn install_panic_hook(logs_dir: PathBuf) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let stamp = qm_core::time::LocalTime::now().strftime("%Y%m%d-%H%M%S");
        let backtrace = Backtrace::force_capture();
        let report = format!("{info}\n\nBacktrace:\n{backtrace}\n");
        log::error!("panic: {info}");
        let path = logs_dir.join(format!("launcher-crash-{stamp}.log"));
        let written = std::fs::create_dir_all(&logs_dir)
            .and_then(|()| std::fs::File::create(&path))
            .and_then(|mut f| f.write_all(report.as_bytes()));
        if let Err(e) = written {
            eprintln!("could not write {}: {e}", path.display());
        }
        previous(info);
    }));
}
