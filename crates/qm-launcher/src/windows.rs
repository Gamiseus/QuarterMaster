//! The launcher's window and QM Engine's. Both are pages of this one process, so they share
//! the settings, the language and the running game; each has its own place on screen and closes
//! by itself.
use crate::window_state;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::utils::config::WindowConfig;
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

pub const MAIN: &str = "main";
pub const ENGINE: &str = "engine";

/// Tauri event telling QM Engine that something waits to be opened (no payload).
pub const ENGINE_EVENT: &str = "qm://engine";

/// The windows' class. OBS records a window whole and live when it knows its class, and this is the
/// one it knows for pages in WebView2; of any other it keeps showing the first picture.
const CLASS: &str = "WindowsWebview2Wrapper";

/// How long QM Engine's page has to answer that it is to close. Closing the window once more after
/// that ends it without the page, which has crashed or hangs.
const ANSWER: Duration = Duration::from_secs(3);

/// What the windows are made from.
pub struct Setup {
    pub config: WindowConfig,
    pub data_root: PathBuf,
    /// The browser data goes into the data folder too.
    pub portable: bool,
    /// Held while a window is made, so two requests at once don't make it twice.
    making: Mutex<()>,
    /// When QM Engine was asked to close, until its page answers.
    closing: Mutex<Option<Instant>>,
}

impl Setup {
    pub fn new(config: WindowConfig, data_root: PathBuf, portable: bool) -> Self {
        Self {
            config,
            data_root,
            portable,
            making: Mutex::new(()),
            closing: Mutex::new(None),
        }
    }

    pub fn close_heard(&self) {
        *self.closing.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }

    /// Notes that QM Engine is asked to close; true when an earlier time went unanswered.
    fn unanswered(&self) -> bool {
        let mut closing = self.closing.lock().unwrap_or_else(|e| e.into_inner());
        closing.get_or_insert_with(Instant::now).elapsed() > ANSWER
    }
}

/// A mod QM Engine is asked to show, and a patch of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
pub struct EngineOpen {
    pub id: String,
    pub name: String,
    pub version: String,
    /// The copy in the workspace, to edit; else the installed one, to read.
    pub workspace: bool,
    pub patch: Option<String>,
}

/// What QM Engine is to show and has not taken yet.
#[derive(Default)]
pub struct EnginePending(pub Mutex<Option<EngineOpen>>);

fn build(app: &AppHandle, setup: &Setup, label: &str) -> tauri::Result<WebviewWindow> {
    let mut config = setup.config.clone();
    config.label = label.to_string();
    if label == ENGINE {
        config.title = "QM Engine".into();
        config.width = 1440.0;
        config.height = 900.0;
        config.url = WebviewUrl::App("index.html?window=engine".into());
    }
    setup.close_heard();
    let mut window = WebviewWindowBuilder::from_config(app, &config)?
        .window_classname(CLASS)
        .visible(false);
    if setup.portable {
        window = window.data_directory(setup.data_root.join("webview"));
    }
    // Test builds only (`--features webview-debug`): the webview listens for a debugger on
    // QM_WEBVIEW_DEBUG_PORT, so a UI test can drive the real launcher.
    #[cfg(feature = "webview-debug")]
    if let Ok(port) = std::env::var("QM_WEBVIEW_DEBUG_PORT") {
        if port.parse::<u16>().is_ok() {
            window = window.additional_browser_args(&format!(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
            ));
        }
    }
    let window = window.build()?;
    let file = window_state::file_of(label);
    window_state::restore(&window, &setup.data_root, file);
    let closing = window.clone();
    let data_root = setup.data_root.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::CloseRequested { .. } = event {
            window_state::capture(&closing, &data_root, file);
            if closing.label() == ENGINE && closing.state::<Setup>().unanswered() {
                log::warn!("QM Engine's page does not answer; its window is closed without it");
                if let Err(e) = closing.destroy() {
                    log::warn!("QM Engine could not be closed: {e}");
                }
            }
        }
        if let (tauri::WindowEvent::Destroyed, ENGINE) = (event, closing.label()) {
            closing.state::<crate::plugins::Plugins>().stop_all();
        }
    });
    Ok(window)
}

/// Shows a window in front, made first when it is not there.
pub fn show(app: &AppHandle, label: &str) -> tauri::Result<()> {
    let setup = app.state::<Setup>();
    let window = {
        let _making = setup.making.lock().unwrap_or_else(|e| e.into_inner());
        match app.get_webview_window(label) {
            Some(w) => w,
            None => build(app, &setup, label)?,
        }
    };
    if window.is_minimized().unwrap_or(false) {
        window.unminimize()?;
    }
    window.show()?;
    window.set_focus()
}

/// Shows QM Engine, with `what` in it.
pub fn open_engine(app: &AppHandle, what: Option<EngineOpen>) -> tauri::Result<()> {
    if what.is_some() {
        *app.state::<EnginePending>()
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = what;
    }
    show(app, ENGINE)?;
    app.emit_to(ENGINE, ENGINE_EVENT, ())
}
