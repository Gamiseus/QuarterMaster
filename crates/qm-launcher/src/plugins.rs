//! QM Engine's plugins while they run: each is a process of its own, the game's LOVE with
//! `plugin-host/` in it, whose window sits inside QM Engine's. The two talk in lines of JSON
//! over the process's standard input and output.
use crate::windows::ENGINE;
use qm_service::ops::plugins::PluginStart;
use qm_service::{ErrorKind, QmError};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, GWL_STYLE, HWND_TOP,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WS_CHILD, WS_CLIPSIBLINGS,
};

/// Tauri event with what a plugin says.
pub const PLUGIN_EVENT: &str = "qm://plugin";

/// Pings a plugin may leave unanswered before it counts as stuck. Its window shares the input of
/// QM Engine's, so a stuck one would hold that up as well.
const PING: Duration = Duration::from_secs(2);
const MISSED: u32 = 5;
/// Rounds it may take to load, before it has a window.
const LOADING: u32 = 15;

const HOST: [(&str, &str); 5] = [
    ("conf.lua", include_str!("../plugin-host/conf.lua")),
    ("main.lua", include_str!("../plugin-host/main.lua")),
    ("json.lua", include_str!("../plugin-host/json.lua")),
    ("layers.lua", include_str!("../plugin-host/layers.lua")),
    ("listen.lua", include_str!("../plugin-host/listen.lua")),
];

/// A line from a plugin, or its end.
#[derive(Debug, Clone, Serialize)]
struct Said {
    id: String,
    /// Which start of the plugin it comes from.
    run: u32,
    line: Option<String>,
}

/// Where a plugin's window goes, in pixels of the window, and what lies over it there.
#[derive(Debug, Clone, Deserialize, specta::Type)]
pub struct PluginPlace {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    /// Boxes (x, y, width, height) that show the page: menus and lists open over the view.
    pub holes: Vec<(i32, i32, i32, i32)>,
}

struct Running {
    run: u32,
    child: Mutex<Child>,
    stdin: Mutex<Option<ChildStdin>>,
    /// Its window, once it is inside QM Engine's.
    window: AtomicIsize,
    /// Pings, or rounds without a window, since it last answered.
    missed: AtomicU32,
}

impl Running {
    fn say(&self, line: &str) -> std::io::Result<()> {
        match lock(&self.stdin).as_mut() {
            Some(to) => {
                to.write_all(line.replace(['\r', '\n'], " ").as_bytes())?;
                to.write_all(b"\n")?;
                to.flush()
            }
            None => Err(std::io::ErrorKind::BrokenPipe.into()),
        }
    }

    fn ended(&self) -> bool {
        !matches!(lock(&self.child).try_wait(), Ok(None))
    }

    /// Asked to end, and ended when it doesn't.
    fn stop(&self) {
        if let Err(e) = self.say(r#"{"type":"quit"}"#) {
            log::debug!("plugin: {e}");
        }
        *lock(&self.stdin) = None;
        for _ in 0..20 {
            if self.ended() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.kill();
    }

    fn kill(&self) {
        if let Err(e) = lock(&self.child).kill() {
            log::debug!("plugin: {e}");
        }
    }
}

/// The plugins that run now, by the mod they come with.
#[derive(Default)]
pub struct Plugins {
    running: Mutex<HashMap<String, Arc<Running>>>,
    starts: AtomicU32,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The lines of a plugin; a byte that is not UTF-8 is shown as a mark and ends nothing.
fn lines(from: impl std::io::Read) -> impl Iterator<Item = String> {
    BufReader::new(from)
        .split(b'\n')
        .map_while(Result::ok)
        .map(|line| String::from_utf8_lossy(&line).trim_end().to_string())
}

fn failed(e: impl std::fmt::Display) -> QmError {
    QmError::new(
        ErrorKind::Internal,
        format!("The plugin could not be started. {e}"),
    )
}

fn write_host(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    for (name, text) in HOST {
        let file = dir.join(name);
        if std::fs::read_to_string(&file).ok().as_deref() != Some(text) {
            std::fs::write(file, text)?;
        }
    }
    Ok(())
}

/// The plugin's window: LOVE has one, of SDL's class.
fn window_of(pid: u32) -> Option<HWND> {
    struct Look {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(window: HWND, look: LPARAM) -> BOOL {
        let look = unsafe { &mut *(look.0 as *mut Look) };
        let mut pid = 0;
        let mut class = [0u16; 32];
        let n = unsafe {
            GetWindowThreadProcessId(window, Some(&mut pid));
            GetClassNameW(window, &mut class)
        };
        let name = String::from_utf16_lossy(&class[..n.max(0) as usize]);
        if pid == look.pid && name == "SDL_app" {
            look.found = Some(window);
        }
        BOOL::from(look.found.is_none())
    }
    let mut look = Look { pid, found: None };
    // Its error is also what it gives when `each` ends the list early.
    if let Err(e) = unsafe { EnumWindows(Some(each), LPARAM(&mut look as *mut Look as isize)) } {
        log::trace!("plugin window: {e}");
    }
    look.found
}

/// Puts the plugin's window into QM Engine's, unseen until it gets its place.
fn dock(app: &AppHandle, pid: u32) -> Result<HWND, String> {
    let parent = app
        .get_webview_window(ENGINE)
        .and_then(|w| w.hwnd().ok())
        .ok_or("QM Engine is closed")?;
    let window = window_of(pid).ok_or("it has no window")?;
    unsafe {
        // A new window of LOVE's comes to the front, and with it goes what is typed in QM Engine.
        let took_front = GetForegroundWindow() == window;
        let _was = ShowWindow(window, SW_HIDE);
        SetWindowLongPtrW(window, GWL_STYLE, (WS_CHILD | WS_CLIPSIBLINGS).0 as isize);
        SetWindowLongPtrW(window, GWL_EXSTYLE, 0);
        SetParent(window, Some(HWND(parent.0 as _))).map_err(|e| e.to_string())?;
        if took_front && !SetForegroundWindow(HWND(parent.0 as _)).as_bool() {
            log::debug!("the plugin's window stays in front");
        }
    }
    Ok(window)
}

impl Plugins {
    fn get(&self, id: &str) -> Option<Arc<Running>> {
        lock(&self.running).get(id).cloned()
    }

    /// Starts a plugin, ending the one of its id that runs. Returns the number of this start.
    pub fn start(
        &self,
        app: &AppHandle,
        id: &str,
        with: &PluginStart,
        hello: &str,
    ) -> Result<u32, QmError> {
        self.stop(id);
        let host = with.home.with_file_name("host");
        write_host(&host).map_err(failed)?;
        let home = with.home.join(id);
        std::fs::create_dir_all(&home).map_err(failed)?;
        let option = |name: &str, path: &Path| {
            let mut s = std::ffi::OsString::from(format!("--{name}="));
            s.push(path);
            s
        };
        let mut child = Command::new(&with.runtime)
            .arg(&host)
            .arg(option("own", &with.own))
            .arg(option("project", &with.project))
            .arg(option("game", &with.game))
            .arg(option("main", &PathBuf::from(&with.main)))
            .args(with.watch.then_some("--watch=1"))
            // The libraries of LOVE are read from the game's folder.
            .current_dir(&with.game)
            .env("APPDATA", &home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let pid = child.id();
        let (stdin, stdout, stderr) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take());
        let run = self.starts.fetch_add(1, Ordering::Relaxed) + 1;
        let running = Arc::new(Running {
            run,
            child: Mutex::new(child),
            stdin: Mutex::new(stdin),
            window: AtomicIsize::new(0),
            missed: AtomicU32::new(0),
        });
        let other = lock(&self.running).insert(id.to_string(), running.clone());
        if let Some(r) = other {
            r.stop();
        }
        running.say(hello).map_err(failed)?;

        let spawn = |name: &str, f: Box<dyn FnOnce() + Send>| {
            std::thread::Builder::new()
                .name(format!("qm-plugin-{name}"))
                .spawn(f)
                .map(drop)
                .map_err(failed)
        };
        let tell = {
            let (app, id) = (app.clone(), id.to_string());
            move |line: Option<String>| {
                let said = Said {
                    id: id.clone(),
                    run,
                    line,
                };
                if let Err(e) = app.emit_to(ENGINE, PLUGIN_EVENT, said) {
                    log::warn!("plugin {id}: {e}");
                }
            }
        };
        if let Some(from) = stderr {
            let id = id.to_string();
            spawn(
                "errors",
                Box::new(move || {
                    for line in lines(from) {
                        log::info!("plugin {id}: {line}");
                    }
                }),
            )?;
        }
        if let Some(from) = stdout {
            let (app, me) = (app.clone(), running.clone());
            let id = id.to_string();
            spawn(
                "lines",
                Box::new(move || {
                    for line in lines(from) {
                        if line.contains(r#""type":"pong""#) {
                            me.missed.store(0, Ordering::Relaxed);
                            continue;
                        }
                        if line == r#"{"type":"ready"}"# {
                            match dock(&app, pid) {
                                Ok(w) => {
                                    me.missed.store(0, Ordering::Relaxed);
                                    me.window.store(w.0 as isize, Ordering::Release);
                                }
                                Err(e) => {
                                    log::warn!("plugin {id}: {e}");
                                    break;
                                }
                            }
                        }
                        tell(Some(line));
                    }
                    // One that can't be heard any more can't be placed or hidden either.
                    me.kill();
                    me.window.store(0, Ordering::Release);
                    tell(None);
                }),
            )?;
        }
        let id = id.to_string();
        spawn(
            "watch",
            Box::new(move || loop {
                std::thread::sleep(PING);
                if running.ended() {
                    return;
                }
                let loading = running.window.load(Ordering::Acquire) == 0;
                let most = if loading { LOADING } else { MISSED };
                if running.missed.fetch_add(1, Ordering::Relaxed) >= most {
                    log::warn!("plugin {id} does not answer and is ended");
                    running.kill();
                    return;
                }
                if !loading && running.say(r#"{"type":"ping"}"#).is_err() {
                    return;
                }
            }),
        )?;
        Ok(run)
    }

    pub fn say(&self, id: &str, line: &str) -> Result<(), QmError> {
        self.get(id)
            .ok_or_else(|| QmError::new(ErrorKind::NotFound, "The plugin is not running."))?
            .say(line)
            .map_err(|e| QmError::new(ErrorKind::NotFound, format!("The plugin has stopped. {e}")))
    }

    /// Shows the plugin's window at `place`, or hides it.
    pub fn place(&self, id: &str, place: Option<PluginPlace>) {
        let Some(running) = self.get(id) else { return };
        let window = HWND(running.window.load(Ordering::Acquire) as _);
        if window.is_invalid() {
            return;
        }
        unsafe {
            let Some(p) = place.filter(|p| p.width > 0 && p.height > 0) else {
                let _was = ShowWindow(window, SW_HIDE);
                return;
            };
            let region = CreateRectRgn(0, 0, p.width, p.height);
            for (x, y, w, h) in &p.holes {
                let hole = CreateRectRgn(x - p.x, y - p.y, x - p.x + w, y - p.y + h);
                CombineRgn(Some(region), Some(region), Some(hole), RGN_DIFF);
                let _gone = DeleteObject(hole.into());
            }
            // The window keeps the region; a new one takes its place.
            SetWindowRgn(window, Some(region), true);
            let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
            if let Err(e) = SetWindowPos(window, Some(HWND_TOP), p.x, p.y, p.width, p.height, flags)
            {
                log::debug!("plugin {id}: {e}");
            }
        }
    }

    pub fn stop(&self, id: &str) {
        let running = lock(&self.running).remove(id);
        if let Some(r) = running {
            log::debug!("plugin {id}: start {} ends", r.run);
            r.stop();
        }
    }

    pub fn stop_all(&self) {
        let all: Vec<_> = lock(&self.running).drain().map(|(_, r)| r).collect();
        for r in all {
            r.stop();
        }
    }
}
