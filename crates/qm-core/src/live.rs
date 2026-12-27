//! The link between QM Engine and the game it tests (`patch/live_runtime.lua`): Lua goes in, what
//! it gives comes out, as files in `Mods/qm/live`. Only a run whose launch settings ask for it
//! looks there.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
use std::ffi::c_int;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::handshake::LaunchConfig;
use crate::sys::{self, LuaState, LuaStateTrait};
use crate::{guard, RUNTIME};

/// The game's save folder for the career tests play, beside its own `mnb`.
pub const TEST_IDENTITY: &str = "mnb_qm_test";

/// Lets the next start of the game be the test its launch settings describe.
pub fn allow(mods: &Path) -> io::Result<()> {
    let dir = mods.join("qm/live");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("once"), "")
}

/// A test's launch settings are for one start. The launcher puts the others back after it, but not
/// when it was closed meanwhile: then the game, started from Steam, starts as itself.
pub fn use_once(cfg: &mut LaunchConfig, mods: &Path) {
    if cfg.live && fs::remove_file(mods.join("qm/live/once")).is_err() {
        cfg.live = false;
        cfg.live_start = None;
        if cfg.save_identity_override.as_deref() == Some(TEST_IDENTITY) {
            cfg.save_identity_override = None;
        }
    }
}

/// Said once the game has loaded and listens.
pub const READY: &str = "ready";

fn ask_dir(mods: &Path) -> PathBuf {
    mods.join("qm/live/ask")
}

fn said_dir(mods: &Path) -> PathBuf {
    mods.join("qm/live/said")
}

/// Written beside its place and moved there, so the other side never reads half of it.
fn put(dir: &Path, name: &str, text: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let making = dir.join(format!("{name}.part"));
    fs::write(&making, text)?;
    fs::rename(making, dir.join(name))
}

/// Forgets what an earlier run asked and said.
pub fn clear(mods: &Path) {
    let _ = fs::remove_dir_all(mods.join("qm/live"));
}

/// Hands the game Lua to run under a number that goes up.
pub fn ask(mods: &Path, id: u32, code: &str) -> io::Result<()> {
    put(&ask_dir(mods), &format!("{id:08}"), code)
}

/// Takes a question back that nobody waits for any more.
pub fn forget(mods: &Path, id: u32) {
    let _ = fs::remove_file(ask_dir(mods).join(format!("{id:08}")));
}

/// The oldest question not taken yet, with its number.
pub fn take(mods: &Path) -> Option<(u32, String)> {
    let first = fs::read_dir(ask_dir(mods))
        .ok()?
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse::<u32>().ok()?, e.path())))
        .min()?;
    let bytes = fs::read(&first.1).ok()?;
    // One that can't be taken away would run again and again.
    fs::remove_file(&first.1).ok()?;
    Some((first.0, String::from_utf8_lossy(&bytes).into_owned()))
}

pub fn say(mods: &Path, name: &str, text: &str) -> io::Result<()> {
    put(&said_dir(mods), name, text)
}

/// What the game said under a name, once.
pub fn heard(mods: &Path, name: &str) -> Option<String> {
    let at = said_dir(mods).join(name);
    let bytes = fs::read(&at).ok()?;
    let _ = fs::remove_file(at);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn is_ready(mods: &Path) -> bool {
    said_dir(mods).join(READY).is_file()
}

/// `qm.live_take()`: the next question's number and code, or nothing.
///
/// # Safety
/// Lua calls it with a valid state.
pub unsafe extern "C" fn live_take(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let Some((id, code)) = RUNTIME.get().and_then(|qm| take(&qm.mod_dir)) else {
            return 0;
        };
        state.push(id.to_string());
        state.push(code);
        2
    })
}

/// `qm.live_say(name, text)`: an answer, under its question's number.
///
/// # Safety
/// Lua calls it with a valid state.
pub unsafe extern "C" fn live_say(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let name = sys::opt_lua_string(state, 1).unwrap_or_default();
        let text = sys::opt_lua_string(state, 2).unwrap_or_default();
        let plain = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric());
        let ok = plain
            && RUNTIME
                .get()
                .is_some_and(|qm| say(&qm.mod_dir, &name, &text).is_ok());
        state.push(ok);
        1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tests_settings_are_for_one_start() {
        let dir = tempfile::tempdir().unwrap();
        let test = LaunchConfig {
            live: true,
            live_start: Some("classic".into()),
            save_identity_override: Some(TEST_IDENTITY.into()),
            ..LaunchConfig::default()
        };
        allow(dir.path()).unwrap();
        let mut first = test.clone();
        use_once(&mut first, dir.path());
        assert!(first.live && first.save_identity_override.is_some());
        let mut again = test;
        use_once(&mut again, dir.path());
        assert!(!again.live && again.live_start.is_none());
        assert_eq!(again.save_identity_override, None);
    }

    #[test]
    fn questions_are_taken_once_in_their_order_and_answers_heard_once() {
        let dir = tempfile::tempdir().unwrap();
        let mods = dir.path();
        assert_eq!(take(mods), None);
        ask(mods, 10, "return 'zehn'").unwrap();
        ask(mods, 9, "return 9").unwrap();
        assert_eq!(take(mods), Some((9, "return 9".into())));
        assert_eq!(take(mods), Some((10, "return 'zehn'".into())));
        assert_eq!(take(mods), None);
        assert!(!is_ready(mods));
        say(mods, READY, "").unwrap();
        say(mods, "9", "ok").unwrap();
        assert!(is_ready(mods));
        assert_eq!(heard(mods, "9").as_deref(), Some("ok"));
        assert_eq!(heard(mods, "9"), None);
        clear(mods);
        assert!(!is_ready(mods));
    }
}
