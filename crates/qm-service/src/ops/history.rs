//! What a mod's text files were before QM Engine wrote them, and a copy of a file beside it.

use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::service::Service;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

/// This many of a file are kept, none for longer than this, and no file larger than this.
const VERSIONS: usize = 50;
const DAYS: u64 = 90;
const MAX_BYTES: usize = 1024 * 1024;
const KINDS: [&str; 8] = ["toml", "lua", "json", "md", "txt", "glsl", "csv", "cfg"];

static ROOT: OnceLock<PathBuf> = OnceLock::new();

/// Where the versions go; until it is said none are kept.
pub(crate) fn keep_in(root: PathBuf) {
    drop(ROOT.set(root));
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct EngineVersion {
    /// Its name, for reading it.
    pub id: String,
    /// When it was written over, in seconds since 1970.
    pub until: u32,
    pub lines: u32,
}

fn dir_of(root: &Path, file: &Path) -> PathBuf {
    let name = file.to_string_lossy().replace('\\', "/").to_lowercase();
    let sum = qm_schema::sha256_hex(name.as_bytes());
    root.join(sum.get(..24).unwrap_or(&sum))
}

fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(0))
}

/// The versions a folder holds, the newest first.
fn versions(dir: &Path) -> Vec<(u64, PathBuf)> {
    let mut out: Vec<(u64, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path())))
        .collect();
    out.sort_by(|a, b| b.cmp(a));
    out
}

/// Keeps what `file` holds before `next` is written over it. Never in the way of the writing.
pub(crate) fn keep(file: &Path, next: &[u8]) {
    if let Some(root) = ROOT.get() {
        keep_at(root, file, next, now_ms());
    }
}

/// A file or folder was renamed: what is kept of its files goes along.
pub(crate) fn moved(from: &Path, to: &Path) {
    if let Some(root) = ROOT.get() {
        moved_at(root, from, to);
    }
}

fn moved_at(root: &Path, from: &Path, to: &Path) {
    if to.is_dir() {
        for e in std::fs::read_dir(to).into_iter().flatten().flatten() {
            moved_at(root, &from.join(e.file_name()), &e.path());
        }
        return;
    }
    let (old, new) = (dir_of(root, from), dir_of(root, to));
    if old != new && old.is_dir() {
        // Of a file that had the name before nothing is left to compare with.
        drop(std::fs::remove_dir_all(&new));
        if let Err(e) = std::fs::rename(&old, &new) {
            log::warn!("the earlier versions of {} stay behind: {e}", to.display());
        }
    }
}

fn keep_at(root: &Path, file: &Path, next: &[u8], now: u64) {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("");
    if !KINDS.iter().any(|k| ext.eq_ignore_ascii_case(k)) {
        return;
    }
    let Ok(was) = std::fs::read(file) else { return };
    if was == next || was.is_empty() || was.len() > MAX_BYTES {
        return;
    }
    let dir = dir_of(root, file);
    let kept = versions(&dir);
    let same = kept
        .first()
        .is_some_and(|(_, p)| std::fs::read(p).is_ok_and(|b| b == was));
    if !same {
        let made = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join(now.to_string()), was));
        if let Err(e) = made {
            log::warn!("no earlier version of {} kept: {e}", file.display());
            return;
        }
    }
    let oldest = now.saturating_sub(DAYS * 24 * 3600 * 1000);
    for (n, (at, path)) in kept.iter().enumerate() {
        if n + 1 >= VERSIONS || *at < oldest {
            drop(std::fs::remove_file(path));
        }
    }
}

impl Service {
    /// What a file of the mod was before, the newest first.
    pub fn engine_versions(&self, folder: &str, path: &str) -> QmResult<Vec<EngineVersion>> {
        let dir = self.engine_project_dir(folder)?;
        let (file, _) = Self::engine_file_path(&dir, path)?;
        let Some(root) = ROOT.get() else {
            return Ok(Vec::new());
        };
        Ok(versions(&dir_of(root, &file))
            .into_iter()
            .filter_map(|(at, p)| {
                let text = std::fs::read(p).ok()?;
                let lines = String::from_utf8_lossy(&text).lines().count();
                Some(EngineVersion {
                    id: at.to_string(),
                    until: u32::try_from(at / 1000).unwrap_or(u32::MAX),
                    lines: u32::try_from(lines).unwrap_or(u32::MAX),
                })
            })
            .collect())
    }

    /// The text of one of them.
    pub fn engine_version(&self, folder: &str, path: &str, id: &str) -> QmResult<String> {
        let dir = self.engine_project_dir(folder)?;
        let (file, _) = Self::engine_file_path(&dir, path)?;
        let gone = || QmError::new(ErrorKind::NotFound, "This version is not kept any more.");
        let at: u64 = id.parse().map_err(|_| gone())?;
        let root = ROOT.get().ok_or_else(gone)?;
        let bytes = std::fs::read(dir_of(root, &file).join(at.to_string())).map_err(|_| gone())?;
        let text = String::from_utf8_lossy(&bytes);
        Ok(text.trim_start_matches('\u{feff}').replace("\r\n", "\n"))
    }

    /// A copy of a file beside it; gives the copy's path.
    pub fn engine_file_duplicate(&self, folder: &str, path: &str) -> QmResult<String> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let (file, shown) = Self::engine_file_path(&dir, path)?;
        if !file.is_file() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!("There is no file '{shown}'."),
            ));
        }
        let (stem, ext) = match shown.rsplit_once('.') {
            Some((s, e)) if !s.is_empty() && !s.ends_with('/') && !e.contains('/') => {
                (s.to_string(), format!(".{e}"))
            }
            _ => (shown.clone(), String::new()),
        };
        for n in 2..1000 {
            let name = format!("{stem}_{n}{ext}");
            let (to, name) = Self::engine_file_path(&dir, &name)?;
            if to.symlink_metadata().is_err() {
                std::fs::copy(&file, &to).or_kind(ErrorKind::Io)?;
                return Ok(name);
            }
        }
        Err(QmError::new(ErrorKind::Conflict, "No free name was found."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_written_over_is_kept_and_the_oldest_go() {
        let tmp = tempfile::tempdir().unwrap();
        let (root, file) = (tmp.path().join("kept"), tmp.path().join("qm.toml"));
        for n in 0..60u64 {
            let next = format!("n = {n}\n");
            keep_at(&root, &file, next.as_bytes(), 1000 + n);
            std::fs::write(&file, next).unwrap();
        }
        // Written again as it is.
        keep_at(&root, &file, b"n = 59\n", 5000);
        let kept = versions(&dir_of(&root, &file));
        assert_eq!((kept.len(), kept[0].0), (VERSIONS, 1059));
        assert_eq!(std::fs::read(&kept[0].1).unwrap(), b"n = 58\n");
        let to = tmp.path().join("qm/a.toml");
        std::fs::create_dir(tmp.path().join("qm")).unwrap();
        std::fs::rename(&file, &to).unwrap();
        moved_at(&root, &file, &to);
        assert_eq!(versions(&dir_of(&root, &to)).len(), VERSIONS);
        assert!(versions(&dir_of(&root, &file)).is_empty());
    }
}
