//! `qm://` links and `.qmpack` files opened from Windows, and one launcher per data folder.
//!
//! The first launcher on a data folder listens on a named pipe; a second one started on the
//! same folder (by a link, a file, or a second click on the shortcut) hands its arguments over
//! and exits, and the first comes to the front. Keyed by the data folder, so a test launcher with
//! its own `QM_DATA_DIR` runs beside the installed one.
use serde::Serialize;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

/// Something Windows asked the launcher to open.
#[derive(Debug, Clone, PartialEq, Serialize, serde::Deserialize, specta::Type)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpenRequest {
    /// A `.qmpack` file.
    Modpack { path: String },
    /// `qm://import-profile?code=...`
    ShareCode { code: String },
    /// A `qm://` link the launcher does not know (cut to 200 characters).
    Unknown { link: String },
    /// `--launch <profile id>` (a desktop shortcut): the game with that profile's mods. The
    /// launcher starts it itself; the window is only brought to the front.
    Launch { profile: String },
    /// `--engine` (its Start menu entry): QM Engine's window.
    Engine,
    /// A page of the launcher's, asked for by QM Engine.
    Page { page: String },
}

/// Requests not yet taken by the window.
#[derive(Default)]
pub struct Pending(pub Mutex<Vec<OpenRequest>>);

/// Tauri event telling the window that requests are waiting (no payload).
pub const OPEN_EVENT: &str = "qm://open";

/// Set when the launcher is closing or restarting: a launcher starting then runs on its own
/// instead of handing its arguments to this one.
pub static CLOSING: AtomicBool = AtomicBool::new(false);

/// What the command line asks to open; flags and anything else are ignored, but for
/// `--launch <profile id>` and `--engine`. Older registrations pass `--url <link>` or `--import-pack <file>`,
/// which reads the same.
pub fn requests<I: IntoIterator<Item = String>>(args: I) -> Vec<OpenRequest> {
    let mut out = Vec::new();
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        if a == "--launch" {
            if let Some(profile) = args
                .next()
                .filter(|p| !p.trim().is_empty() && !p.starts_with('-'))
            {
                out.push(OpenRequest::Launch { profile });
            }
        } else if a == "--engine" {
            out.push(OpenRequest::Engine);
        } else if let Some(r) = parse(&a) {
            out.push(r);
        }
    }
    out
}

/// The profile `--launch` names, if any.
pub fn launch_profile(requests: &[OpenRequest]) -> Option<String> {
    requests.iter().find_map(|r| match r {
        OpenRequest::Launch { profile } => Some(profile.clone()),
        _ => None,
    })
}

fn parse(arg: &str) -> Option<OpenRequest> {
    let lower = arg.to_ascii_lowercase();
    if lower.starts_with("qm:") {
        let rest = arg[3..].trim_start_matches('/');
        let (host, query) = rest.split_once('?').unwrap_or((rest, ""));
        let code = query.split('&').find_map(|p| p.strip_prefix("code="));
        return Some(match (host.trim_end_matches('/'), code) {
            ("import-profile", Some(code)) if !code.is_empty() => OpenRequest::ShareCode {
                code: code.to_string(),
            },
            _ => OpenRequest::Unknown {
                link: arg.chars().take(200).collect(),
            },
        });
    }
    (lower.ends_with(".qmpack") && !arg.starts_with('-')).then(|| OpenRequest::Modpack {
        path: arg.to_string(),
    })
}

/// The pipe of the launcher on `root`: FNV-1a of the lowercased path, stable across builds.
pub fn pipe_name(root: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in root.to_string_lossy().to_lowercase().bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!(r"\\.\pipe\quartermaster-{h:016x}")
}

/// Largest message read from the pipe; a share code is at most 64K characters.
const MAX_MESSAGE: u32 = 1024 * 1024;

#[cfg(windows)]
pub use pipe::{claim, forward, serve, Listener};

#[cfg(windows)]
mod pipe {
    use super::{OpenRequest, CLOSING, MAX_MESSAGE};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::sync::atomic::Ordering;
    use std::time::Duration;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAGS_AND_ATTRIBUTES, FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    /// The pipe this launcher listens on.
    pub struct Listener {
        name: String,
        first: OwnedHandle,
    }

    fn create(name: &str, first: bool) -> Option<OwnedHandle> {
        let mut mode = PIPE_ACCESS_DUPLEX;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // Default security: only this user (and administrators) can write to it.
        let h = unsafe {
            CreateNamedPipeW(
                &HSTRING::from(name),
                FILE_FLAGS_AND_ATTRIBUTES(mode.0),
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                64,
                64 * 1024,
                0,
                None,
            )
        };
        (!h.is_invalid()).then(|| unsafe { OwnedHandle::from_raw_handle(h.0) })
    }

    /// Takes the data folder's pipe; `None` when another launcher already has it.
    pub fn claim(name: &str) -> Option<Listener> {
        create(name, true).map(|first| Listener {
            name: name.to_string(),
            first,
        })
    }

    /// Hands `requests` to the launcher that has the pipe. False when none takes them (none
    /// is running, or it is closing), so this one should run itself.
    pub fn forward(name: &str, requests: &[OpenRequest]) -> bool {
        let Ok(body) = serde_json::to_vec(requests) else {
            return false;
        };
        for _ in 0..40 {
            match std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(name)
            {
                Ok(mut pipe) => {
                    // The running launcher may bring its window to the front.
                    if let Err(e) = unsafe { AllowSetForegroundWindow(ASFW_ANY) } {
                        log::debug!("links: could not pass the foreground on: {e}");
                    }
                    let len = (body.len() as u32).to_le_bytes();
                    let mut ok = [0u8; 1];
                    return pipe.write_all(&len).is_ok()
                        && pipe.write_all(&body).is_ok()
                        && pipe.read_exact(&mut ok).is_ok()
                        && ok[0] == 1;
                }
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(_) => return false,
            }
        }
        false
    }

    fn read_message(pipe: &mut File) -> Option<Vec<OpenRequest>> {
        let mut len = [0u8; 4];
        pipe.read_exact(&mut len).ok()?;
        let len = u32::from_le_bytes(len);
        if len > MAX_MESSAGE {
            return None;
        }
        let mut body = vec![0u8; len as usize];
        pipe.read_exact(&mut body).ok()?;
        serde_json::from_slice(&body).ok()
    }

    /// Answers on its own thread, calling `on` with each launcher's requests (empty when it
    /// was only started again).
    pub fn serve(
        listener: Listener,
        on: impl Fn(Vec<OpenRequest>) + Send + 'static,
    ) -> std::io::Result<()> {
        std::thread::Builder::new()
            .name("qm-links".into())
            .spawn(move || {
                let Listener { name, first } = listener;
                let mut current = first;
                loop {
                    let raw = HANDLE(current.as_raw_handle());
                    let connected = match unsafe { ConnectNamedPipe(raw, None) } {
                        Ok(()) => true,
                        Err(e) => e.code() == ERROR_PIPE_CONNECTED.to_hresult(),
                    };
                    // The next instance is made before this one closes, so a launcher starting
                    // meanwhile finds the pipe busy, never gone.
                    let Some(next) = create(&name, false) else {
                        log::warn!("links: the pipe could not be opened again; links now start their own launcher");
                        return;
                    };
                    if connected {
                        let mut pipe = File::from(current);
                        let got = read_message(&mut pipe);
                        let take = got.is_some() && !CLOSING.load(Ordering::SeqCst);
                        let answered = pipe.write_all(&[u8::from(take)]).is_ok();
                        if let (true, true, Some(requests)) = (take, answered, got) {
                            on(requests);
                        }
                    }
                    current = next;
                }
            })
            .map(|_| ())
    }
}

/// Adds requests and tells the window; used for a launcher started again. A launch is started
/// here, not by the window.
pub fn queue(app: &tauri::AppHandle, requests: Vec<OpenRequest>) {
    use tauri::{Emitter, Manager};
    let engine = requests.contains(&OpenRequest::Engine);
    let (launches, requests): (Vec<_>, Vec<_>) = requests
        .into_iter()
        .filter(|r| *r != OpenRequest::Engine)
        .partition(|r| matches!(r, OpenRequest::Launch { .. }));
    if let Some(profile) = launch_profile(&launches) {
        if let Some(svc) = app.try_state::<qm_service::Service>() {
            let svc = svc.inner().clone();
            let started = std::thread::Builder::new()
                .name("qm-launch".into())
                .spawn(move || {
                    let req = qm_service::LaunchRequest {
                        profile_id: profile.clone(),
                        method: None,
                        without_mods: false,
                        without_backup: false,
                    };
                    if let Err(e) = svc.game_launch(req) {
                        log::warn!("--launch {profile}: {}", e.message);
                    }
                });
            if let Err(e) = started {
                log::warn!("--launch: {e}");
            }
        }
    }
    let requests_empty = requests.is_empty();
    if !requests_empty {
        if let Some(pending) = app.try_state::<Pending>() {
            pending
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .extend(requests);
        }
        if let Err(e) = app.emit(OPEN_EVENT, ()) {
            log::warn!("failed to emit {OPEN_EVENT}: {e}");
        }
    }
    let shown = if engine {
        crate::windows::open_engine(app, None)
    } else {
        Ok(())
    };
    let shown = if engine && requests_empty {
        shown
    } else {
        shown.and(crate::windows::show(app, crate::windows::MAIN))
    };
    if let Err(e) = shown {
        log::warn!("links: could not bring the window to the front: {e}");
    }
}

/// Marks the launcher as going away, so a launcher started now runs itself.
pub fn closing() {
    CLOSING.store(true, Ordering::SeqCst);
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_read_for_links_and_modpacks() {
        let args = [
            "--url",
            "qm://import-profile?code=QM2-abc_-d",
            "QM://import-profile/?code=QM2-x&from=site",
            r"C:\Packs\Night Ops.QMPACK",
            "qm://install?url=https://example.com/a.zip",
            "qm://import-profile?code=",
            "--import-pack",
            "notes.txt",
            "--launch",
            "p2",
            "--launch",
            "--other",
        ];
        let got = requests(args.iter().map(|s| s.to_string()));
        assert_eq!(
            got,
            vec![
                OpenRequest::ShareCode {
                    code: "QM2-abc_-d".into()
                },
                OpenRequest::ShareCode {
                    code: "QM2-x".into()
                },
                OpenRequest::Modpack {
                    path: r"C:\Packs\Night Ops.QMPACK".into()
                },
                OpenRequest::Unknown {
                    link: "qm://install?url=https://example.com/a.zip".into()
                },
                OpenRequest::Unknown {
                    link: "qm://import-profile?code=".into()
                },
                OpenRequest::Launch {
                    profile: "p2".into()
                },
            ]
        );
        assert_eq!(launch_profile(&got).as_deref(), Some("p2"));
        let long = format!("qm://{}", "x".repeat(500));
        assert!(matches!(&requests([long])[0], OpenRequest::Unknown { link } if link.len() == 200));
    }

    /// A second launcher's requests reach the first, and a closing launcher turns them away.
    #[cfg(windows)]
    #[test]
    fn a_second_launcher_hands_its_requests_over() {
        let name = format!(r"\\.\pipe\quartermaster-test-{}", std::process::id());
        let listener = claim(&name).expect("first claim");
        assert!(
            claim(&name).is_none(),
            "a second launcher must not get the pipe"
        );
        let (tx, rx) = std::sync::mpsc::channel();
        serve(listener, move |r| tx.send(r).expect("send")).expect("serve");
        let sent = vec![OpenRequest::ShareCode {
            code: "QM2-a".into(),
        }];
        assert!(forward(&name, &sent));
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)).ok(),
            Some(sent.clone())
        );
        assert!(forward(&name, &[]), "started again with nothing to open");
        assert_eq!(
            rx.recv_timeout(std::time::Duration::from_secs(5)).ok(),
            Some(vec![])
        );
        assert!(!forward(r"\\.\pipe\quartermaster-test-none", &[]));
        // Only this test touches CLOSING.
        closing();
        assert!(!forward(&name, &sent), "a closing launcher takes nothing");
        CLOSING.store(false, Ordering::SeqCst);
        assert!(rx.try_recv().is_err());
    }
}
