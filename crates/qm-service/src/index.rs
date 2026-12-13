//! The mod index (spec 8.5): one conditional request for every published mod. The last good
//! copy is kept in `cache/mod-index.json`, so an unreachable site (an outage, or the account
//! suspended) leaves the launcher working from it.
use crate::service::Service;
use qm_manager::community::fetch_conditional;
use qm_schema::IndexFile;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub(crate) const INDEX_CACHE_FILE: &str = "mod-index.json";
const INDEX_META_FILE: &str = "mod-index.meta.json";
const USER_AGENT: &str = "QuarterMaster-Launcher/1.0 (Mud and Blood Mod Manager)";
/// The index is a few hundred KB; anything near this is not the index.
const MAX_INDEX_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct IndexMeta {
    etag: Option<String>,
    /// When the stored copy was last confirmed current (200 or 304).
    fetched_at: Option<String>,
}

/// The index as the launcher sees it now.
#[derive(Debug, Clone, Default)]
pub(crate) struct IndexSnapshot {
    pub file: IndexFile,
    /// The site could not be reached (or sent something invalid) on this attempt.
    pub offline: bool,
    /// When the copy in use was last confirmed current; `None` when there is no copy.
    pub copy_from: Option<String>,
    /// The site sent a new copy on this attempt (200), now the stored one.
    pub replaced: bool,
}

impl Service {
    /// The index: with `network`, one conditional request (304 keeps the stored copy); without,
    /// the stored copy only.
    pub(crate) fn index_load(&self, network: bool) -> IndexSnapshot {
        let dir = self.paths().cache_dir.clone();
        let body_path = dir.join(INDEX_CACHE_FILE);
        let meta_path = dir.join(INDEX_META_FILE);
        let stored = std::fs::read(&body_path)
            .ok()
            .and_then(|b| IndexFile::parse(&b).ok());
        let mut meta: IndexMeta = read_json(&meta_path).unwrap_or_default();
        let offline = |stored: Option<IndexFile>, meta: &IndexMeta| IndexSnapshot {
            copy_from: stored.as_ref().and(meta.fetched_at.clone()),
            file: stored.unwrap_or_default(),
            offline: true,
            replaced: false,
        };
        if !network {
            return IndexSnapshot {
                copy_from: stored.as_ref().and(meta.fetched_at.clone()),
                file: stored.unwrap_or_default(),
                offline: false,
                replaced: false,
            };
        }
        let mut headers = vec![("User-Agent", USER_AGENT.to_string())];
        if let Some(etag) = meta.etag.as_ref().filter(|_| stored.is_some()) {
            headers.push(("If-None-Match", etag.clone()));
        }
        let net = self.net();
        let resp = match fetch_conditional(
            &net.index_url,
            &headers,
            net.allow_index.as_ref(),
            MAX_INDEX_BYTES,
        ) {
            Ok(r) => r,
            Err(e) => {
                log::warn!("mod index unreachable: {e}");
                return offline(stored, &meta);
            }
        };
        let now = qm_core::time::LocalTime::now().to_string();
        match resp.status {
            304 if stored.is_some() => {
                meta.fetched_at = Some(now.clone());
                write_json(&meta_path, &meta);
                IndexSnapshot {
                    file: stored.unwrap_or_default(),
                    offline: false,
                    copy_from: Some(now),
                    replaced: false,
                }
            }
            200 => match IndexFile::parse(&resp.body) {
                Ok(file) => {
                    let replaced = write_atomic(&body_path, &resp.body)
                        .inspect_err(|e| log::warn!("could not store the mod index: {e}"))
                        .is_ok();
                    write_json(
                        &meta_path,
                        &IndexMeta {
                            etag: resp.etag,
                            fetched_at: Some(now.clone()),
                        },
                    );
                    IndexSnapshot {
                        file,
                        offline: false,
                        copy_from: Some(now),
                        replaced,
                    }
                }
                Err(e) => {
                    // Never replace a good copy with a broken one.
                    log::warn!("mod index rejected: {e}");
                    offline(stored, &meta)
                }
            },
            s => {
                log::warn!("mod index answered HTTP {s}");
                offline(stored, &meta)
            }
        }
    }
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

fn write_json(path: &Path, value: &impl Serialize) {
    if let Ok(bytes) = serde_json::to_vec_pretty(value) {
        if let Err(e) = write_atomic(path, &bytes) {
            log::warn!("could not write {}: {e}", path.display());
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // The update check and the Browse list may store the index at the same moment: each
    // writer has its own temp file, so neither renames the other's away.
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp: PathBuf = path.with_extension(format!("json.{}-{seq}.tmp", std::process::id()));
    let stored = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if stored.is_err() {
        // Best effort: a leftover temp file is only clutter.
        drop(std::fs::remove_file(&tmp));
    }
    stored
}
