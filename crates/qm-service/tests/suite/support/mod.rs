#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]
pub mod http;
use qm_manager::QuarterMasterPaths;
use qm_service::net::NetPolicy;
use qm_service::testing::{FakeProbe, RecordingSink};
use qm_service::{HealthReport, Loadable, ModPatchStatus, Service};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub struct Fixture {
    pub tmp: tempfile::TempDir,
    pub paths: QuarterMasterPaths,
    pub game_dir: PathBuf,
    pub game_exe: PathBuf,
    pub save_dir: PathBuf,
    /// Keeps tests that change the environment from running beside this one.
    _world: Shared,
}

impl Fixture {
    pub fn new() -> Fixture {
        let _world = shared();
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().to_path_buf();
        let game_dir = root.join("game");
        let save_dir = root.join("save");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::create_dir_all(&save_dir).unwrap();
        let workspace_dir = root.join("workspace");
        std::fs::create_dir_all(&workspace_dir).unwrap();

        let game_exe = game_dir.join("mnb.exe");
        let file = std::fs::File::create(&game_exe).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        zip.start_file("main.lua", opts).unwrap();
        zip.write_all(
            b"gameVersion = \"0.5.3b\"\nversion = \"0.5.3b\"\nlove.audio.play(snd_halt)\n",
        )
        .unwrap();
        zip.start_file("conf.lua", opts).unwrap();
        zip.write_all(b"t.console = false\n").unwrap();
        zip.finish().unwrap();

        let paths = QuarterMasterPaths::resolve(Some(&root.join("data")));
        // Settings default to the real game install; overwrite before anything reads them.
        let mut settings = paths.load_settings();
        settings.game_exe_path = Some(game_exe.clone());
        settings.save_dir_path = Some(save_dir.clone());
        settings.workspace_mods_dir = Some(workspace_dir);
        settings.first_run_completed = true;
        paths.save_settings(&settings).unwrap();

        Fixture {
            _world,
            tmp,
            paths,
            game_dir,
            game_exe,
            save_dir,
        }
    }

    pub fn add_mod(&self, id: &str, version: &str, qm_toml: &str) -> PathBuf {
        self.add_mod_with_priority(id, version, qm_toml, None)
    }

    /// Like `add_mod`, with an optional `load_priority` written to `mod.json`.
    pub fn add_mod_with_priority(
        &self,
        id: &str,
        version: &str,
        qm_toml: &str,
        load_priority: Option<i32>,
    ) -> PathBuf {
        let dir = self
            .tmp
            .path()
            .join("src_mods")
            .join(format!("{id}-{version}"));
        std::fs::create_dir_all(&dir).unwrap();
        let mut mod_json = serde_json::json!({ "id": id, "name": id, "version": version });
        if let Some(p) = load_priority {
            mod_json["load_priority"] = p.into();
        }
        std::fs::write(
            dir.join("mod.json"),
            serde_json::to_string_pretty(&mod_json).unwrap(),
        )
        .unwrap();
        std::fs::write(dir.join("qm.toml"), qm_toml).unwrap();
        self.paths.import_mod_from_path(&dir, None, false).unwrap();
        dir
    }

    /// Replaces the game's files (the archive in the exe) with `files`.
    pub fn set_game_files(&self, files: &[(&str, &str)]) {
        let file = std::fs::File::create(&self.game_exe).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        let opts = zip::write::SimpleFileOptions::default();
        for (name, text) in files {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    pub fn write_dll(&self, bytes: &[u8]) {
        std::fs::write(self.game_dir.join("winmm.dll"), bytes).unwrap();
    }
}

// ---------------------------------------------------------------------------
// One program, many tests: process-wide state
// ---------------------------------------------------------------------------
// Every test of the suite runs in this one process, several at a time. A test that changes
// something the whole process sees (an environment variable) must run alone: it takes
// `exclusive()`. Every other test holds the shared side for as long as its `Fixture` lives,
// which `Fixture::new` arranges, so no test ever sees another test's environment.

struct World {
    state: std::sync::Mutex<WorldState>,
    changed: std::sync::Condvar,
}

#[derive(Default)]
struct WorldState {
    shared: usize,
    exclusive: bool,
    waiting_exclusive: usize,
}

static WORLD: World = World {
    state: std::sync::Mutex::new(WorldState {
        shared: 0,
        exclusive: false,
        waiting_exclusive: 0,
    }),
    changed: std::sync::Condvar::new(),
};

thread_local! {
    /// This thread already holds a side of WORLD (a test with two fixtures, or an exclusive
    /// test making its fixture).
    static HOLDS_WORLD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn world() -> std::sync::MutexGuard<'static, WorldState> {
    WORLD
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Held by a test that sets environment variables. On drop the variables the suite uses
/// are removed again, so later tests start clean.
pub struct Exclusive(());

/// Runs the calling test alone: waits for every other test to finish, and keeps new ones
/// from starting until the guard is dropped.
pub fn exclusive() -> Exclusive {
    let mut w = world();
    w.waiting_exclusive += 1;
    while w.exclusive || w.shared > 0 {
        w = WORLD
            .changed
            .wait(w)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    w.waiting_exclusive -= 1;
    w.exclusive = true;
    HOLDS_WORLD.with(|h| h.set(true));
    Exclusive(())
}

impl Drop for Exclusive {
    fn drop(&mut self) {
        for var in ["QM_WINMM_DLL", "QM_WORKSPACE_DIR", "QM_LEGACY_DATA_DIR"] {
            std::env::remove_var(var);
        }
        HOLDS_WORLD.with(|h| h.set(false));
        world().exclusive = false;
        WORLD.changed.notify_all();
    }
}

/// The shared side of WORLD, held by a `Fixture`.
pub struct Shared {
    held: bool,
}

fn shared() -> Shared {
    if HOLDS_WORLD.with(std::cell::Cell::get) {
        return Shared { held: false };
    }
    let mut w = world();
    while w.exclusive || w.waiting_exclusive > 0 {
        w = WORLD
            .changed
            .wait(w)
            .unwrap_or_else(std::sync::PoisonError::into_inner);
    }
    w.shared += 1;
    HOLDS_WORLD.with(|h| h.set(true));
    Shared { held: true }
}

impl Drop for Shared {
    fn drop(&mut self) {
        if self.held {
            // A fixture can be dropped on another thread than it was made on; the flag of
            // the making thread then stays set, which only means its next fixture shares
            // without counting. The count itself is always right.
            HOLDS_WORLD.with(|h| h.set(false));
            world().shared -= 1;
            WORLD.changed.notify_all();
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers several areas use
// ---------------------------------------------------------------------------

/// The plain context of a test: a fixture, the event sink, the process probe and a service.
pub struct Ctx {
    pub fx: Fixture,
    pub sink: Arc<RecordingSink>,
    pub probe: Arc<FakeProbe>,
    pub svc: Service,
}

pub fn ctx() -> Ctx {
    let fx = Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let probe = Arc::new(FakeProbe::new());
    let svc =
        Service::new(fx.paths.clone(), sink.clone(), probe.clone()).with_net(NetPolicy::deny_all());
    Ctx {
        fx,
        sink,
        probe,
        svc,
    }
}

pub fn idle(svc: &Service) {
    assert!(svc.jobs().wait_idle(Duration::from_secs(30)));
}

pub const FAKE_PID: u32 = 4242;

pub const QM_DLL: &[u8] = b"quartermaster-test-winmm-build";

/// Poll `health_get` until the background refresh stores a report.
pub fn wait_health(svc: &Service) -> HealthReport {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Loadable::Ready(h) = svc.health_get() {
            return h;
        }
        assert!(Instant::now() < deadline, "health never became ready");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Copies the game's `lua51.dll` into the fixture's game folder; false when it is not on this
/// machine (the compile check is then skipped, as in the app).
pub fn with_game_lua(fx: &Fixture) -> bool {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let found = [
        qm_schema::dev_game!().join("lua51.dll"),
        root.join("../../game/lua51.dll"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    match found {
        Some(p) => std::fs::copy(p, fx.game_dir.join("lua51.dll")).is_ok(),
        None => false,
    }
}

/// `t.console = false` -> `t.console = true`.
pub const CONSOLE: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
id = "base"
target = "conf.lua"
pattern = "t.console = false"
position = "at"
payload = "t.console = true"
"#;

pub const CONSOLE_PATCH: &str = r#"[manifest]
version = "1.0.0"

[[patches]]
[patches.pattern]
target = "conf.lua"
pattern = "t.console = false"
position = "at"
payload = "t.console = true"
"#;

pub const PROBE_TOML: &str = "[manifest]\nversion = \"1.0.0\"\n";

pub fn patches(svc: &Service, id: &str) -> Vec<ModPatchStatus> {
    match svc.mod_patches_get(id).unwrap() {
        Loadable::Ready(v) => v,
        Loadable::Loading => panic!("patches still loading"),
    }
}

pub fn svc() -> (Fixture, Arc<RecordingSink>, Service) {
    let fx = Fixture::new();
    let sink = Arc::new(RecordingSink::new());
    let s = Service::new(fx.paths.clone(), sink.clone(), Arc::new(FakeProbe::new()))
        .with_net(NetPolicy::deny_all());
    (fx, sink, s)
}
