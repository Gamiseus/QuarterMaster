#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::let_underscore_must_use
)]

// `cargo tauri build` enables `tauri/custom-protocol`, which makes tauri-build drop the `dev`
// cfg; a plain release `cargo build` keeps it and would load the dev server URL.
#[cfg(all(not(debug_assertions), dev))]
compile_error!("Build release with `cargo tauri build` (custom-protocol), not plain cargo build.");

use qm_launcher_lib::commands::{run_startup, Startup};
use qm_launcher_lib::{bindings, links, logging, navigation, sink::TauriSink, window_state};
use qm_manager::QuarterMasterPaths;
use qm_service::{EventSink, GameStage, LaunchRequest, ProcessProbe, QmEvent, Service, Win32Probe};
use std::sync::Arc;
use tauri::{Manager, RunEvent};

/// `--restore-game`, run by the uninstaller: takes QuarterMaster's `winmm.dll` and `Mods` link
/// out of the game folder without opening a window. Mods, profiles and saves are not touched.
/// Returns the exit code: 0 done, 1 failed, 2 the game is running.
fn restore_game(paths: QuarterMasterPaths) -> i32 {
    struct Quiet;
    impl EventSink for Quiet {
        fn emit(&self, _event: QmEvent) {}
    }
    if Win32Probe.find_game().is_some() {
        log::warn!("--restore-game: the game is running; its folder was left as it is");
        return 2;
    }
    let svc = Service::new(paths, Arc::new(Quiet), Arc::new(Win32Probe));
    match svc.tx_restore_clean() {
        Ok(()) => {
            log::info!("--restore-game: the game folder is clean");
            0
        }
        Err(e) => {
            log::warn!("--restore-game: {}", e.message);
            1
        }
    }
}

/// `--launch <profile id>` with no launcher open on this data folder: starts the game with that
/// profile's mods without opening a window, and stays in the background until the game closes
/// and its folder is clean, as `qm launch` does. Returns the exit code: 0 the game ran and
/// closed, 1 it could not start, 2 the game was already running.
fn launch_windowless(paths: QuarterMasterPaths, profile: &str) -> i32 {
    struct Quiet;
    impl EventSink for Quiet {
        fn emit(&self, _event: QmEvent) {}
    }
    let svc = Service::new(paths, Arc::new(Quiet), Arc::new(Win32Probe));
    if svc.game_status().is_busy() {
        log::warn!("--launch: the game is already running");
        return 2;
    }
    match svc.recover() {
        Ok(Some(msg)) => log::info!("--launch: {msg}"),
        Ok(None) => {}
        Err(e) => {
            log::warn!("--launch: {}", e.message);
            return 1;
        }
    }
    let req = LaunchRequest {
        profile_id: profile.to_string(),
        method: None,
        without_mods: false,
        without_backup: false,
    };
    if let Err(e) = svc.game_launch(req) {
        log::warn!("--launch {profile}: {}", e.message);
        return 1;
    }
    log::info!("--launch {profile}: started");
    loop {
        match svc.game_status().stage {
            GameStage::Idle => return 0,
            GameStage::Failed { reason } => {
                log::warn!("--launch {profile}: {reason}");
                return 1;
            }
            _ => std::thread::sleep(std::time::Duration::from_millis(500)),
        }
    }
}

/// `--remove-data`, run by the uninstaller when the user asked for it: cleans the game folder,
/// then deletes `qm-data` beside the program. A workspace mods folder is never deleted, even one
/// inside `qm-data`, and links are removed without touching what they point to. Nothing is
/// logged, since the log is in the folder being deleted.
fn remove_data(paths: QuarterMasterPaths) -> i32 {
    let root = paths.root_dir.clone();
    let beside_program = paths.is_portable && root.file_name().is_some_and(|n| n == "qm-data");
    let workspace = paths.load_settings().workspace_mods_dir;
    let cleaned = restore_game(paths);
    if cleaned == 2 || !beside_program {
        return cleaned.max(1);
    }
    let keep = workspace.filter(|w| w.starts_with(&root));
    match qm_manager::relocate::remove_tree_keeping(&root, keep.as_deref()) {
        Ok(_) => 0,
        Err(_) => 1,
    }
}

/// `--language <code>`, run by the installer with the language picked there: keeps it as the setting
/// and downloads its pack. Returns the exit code: 0 done, 1 the pack could not be had, which the
/// first start tries again.
fn language_from_setup(paths: QuarterMasterPaths, code: &str) -> i32 {
    struct Quiet;
    impl EventSink for Quiet {
        fn emit(&self, _event: QmEvent) {}
    }
    let svc = Service::new(paths, Arc::new(Quiet), Arc::new(Win32Probe));
    match svc.language_from_setup(code) {
        Ok(()) => 0,
        Err(e) => {
            log::warn!(
                "--language {code}: {} {}",
                e.message,
                e.details.unwrap_or_default()
            );
            1
        }
    }
}

/// `--path-add` and `--path-remove`, run by the installer and the uninstaller (as administrator):
/// puts the program's folder on the machine `PATH`, so `qm` works in any terminal, or takes it off.
fn machine_path(add: bool) -> i32 {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf));
    match dir.map(|d| qm_manager::syspath::set_machine_path(&d, add)) {
        Some(Ok(_)) => 0,
        _ => 1,
    }
}

fn main() {
    // Switches for the installer and the uninstaller; none of them opens a window.
    let has = |flag: &str| std::env::args().skip(1).any(|a| a == flag);
    if has("--path-add") || has("--path-remove") {
        std::process::exit(machine_path(has("--path-add")));
    }
    let paths = QuarterMasterPaths::resolve(None);
    if has("--remove-data") {
        std::process::exit(remove_data(paths));
    }
    if let Some(code) = std::env::args().skip_while(|a| a != "--language").nth(1) {
        logging::init(&paths.logs_dir);
        std::process::exit(language_from_setup(paths, &code));
    }
    // One launcher per data folder: a second one (a link, a modpack file, the shortcut again)
    // hands what it was asked to open to the first and exits, before it touches the log.
    let asked = links::requests(std::env::args().skip(1));
    let launch = links::launch_profile(&asked);
    let mut listener = None;
    if !has("--restore-game") {
        let pipe = links::pipe_name(&paths.root_dir);
        if launch.is_some() {
            // A shortcut's launch: the launcher open on this folder starts it, or it starts
            // here without a window.
            if links::forward(&pipe, &asked) {
                return;
            }
        } else {
            listener = links::claim(&pipe);
            if listener.is_none() && links::forward(&pipe, &asked) {
                return;
            }
        }
    }
    logging::init(&paths.logs_dir);
    logging::install_panic_hook(paths.logs_dir.clone());
    if listener.is_none() && launch.is_none() {
        log::warn!("links: another launcher holds this data folder but did not answer; this one runs without taking links");
    }
    log::info!("QuarterMaster {} starting", env!("CARGO_PKG_VERSION"));
    if has("--restore-game") {
        std::process::exit(restore_game(paths));
    }
    if let Some(profile) = launch {
        std::process::exit(launch_windowless(paths, &profile));
    }

    let builder = bindings::specta_builder();
    let app = tauri::Builder::default()
        .plugin(navigation::plugin())
        .invoke_handler(builder.invoke_handler())
        .setup(move |app| {
            builder.mount_events(app);
            // The window is made here, not from the config, so its browser data and its place
            // on screen can live in QuarterMaster's own data folder.
            let data_root = paths.root_dir.clone();
            let config = app
                .config()
                .app
                .windows
                .first()
                .cloned()
                .ok_or("tauri.conf.json has no window")?;
            let mut window =
                tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?.visible(false);
            if paths.is_portable {
                window = window.data_directory(data_root.join("webview"));
            }
            // Test builds only (`--features webview-debug`): the webview listens for a
            // debugger on QM_WEBVIEW_DEBUG_PORT, so a UI test can drive the real launcher.
            #[cfg(feature = "webview-debug")]
            if let Ok(port) = std::env::var("QM_WEBVIEW_DEBUG_PORT") {
                if port.parse::<u16>().is_ok() {
                    window = window.additional_browser_args(&format!(
                        "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
                    ));
                }
            }
            let window = window.build()?;
            window_state::restore(&window, &data_root);
            window.show()?;
            let closing = window.clone();
            window.on_window_event(move |event| {
                if let tauri::WindowEvent::CloseRequested { .. } = event {
                    window_state::capture(&closing, &data_root);
                }
            });
            let sink = Arc::new(TauriSink(app.handle().clone()));
            let svc = Service::new(paths, sink, Arc::new(Win32Probe));
            app.manage(svc.clone());
            app.manage(Startup::default());
            app.manage(links::Pending(std::sync::Mutex::new(asked)));
            if let Some(listener) = listener {
                let handle = app.handle().clone();
                links::serve(listener, move |requests| links::queue(&handle, requests))?;
            }
            let handle = app.handle().clone();
            std::thread::Builder::new()
                .name("qm-startup".into())
                .spawn(move || {
                    let report = run_startup(|| svc.start());
                    if let Some(summary) = &report.recovered {
                        log::info!("startup recovery: {summary}");
                    }
                    let state = handle.state::<Startup>();
                    *state.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(report);
                })?;
            Ok(())
        })
        .build(tauri::generate_context!());

    let app = match app {
        Ok(app) => app,
        Err(e) => {
            log::error!("tauri failed to start: {e}");
            return;
        }
    };
    app.run(move |_handle, event| {
        if let RunEvent::Exit = event {
            links::closing();
            log::info!("QuarterMaster exiting");
        }
    });
}
