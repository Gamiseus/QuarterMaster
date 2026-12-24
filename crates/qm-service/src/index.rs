//! The mod index (spec 8.5): one conditional request for every published mod. The last good
//! copy is kept in `cache/mod-index.json`, so an unreachable site (an outage, or the account
//! suspended) leaves the launcher working from it.
//!
//! The site builds the index now and then, so a release can be out before the index names it.
//! The update check asks GitHub for the latest release of each listed repository a mod is
//! installed from; a newer one than the index names is read (its `qm-release-index.json`, or
//! the tag of a one-mod repository) and kept in `cache/mod-index.releases.json`, laid over the
//! index for as long as the site's index still names the older release.
use crate::github::{self, CheckError};
use crate::service::Service;
use qm_manager::community::{fetch_capped, fetch_conditional};
use qm_schema::{IndexEntry, IndexFile, IndexVersion, ParsedVersion, ReleaseIndex};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) const INDEX_CACHE_FILE: &str = "mod-index.json";
const INDEX_META_FILE: &str = "mod-index.meta.json";
const RELEASES_FILE: &str = "mod-index.releases.json";
/// The file a release of several mods carries with each mod's version and checksum.
const RELEASE_INDEX_ASSET: &str = "qm-release-index.json";
const MAX_RELEASE_INDEX_BYTES: u64 = 1024 * 1024;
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
    /// Repositories whose entries come from a newer release than the site's index names:
    /// repository (lower case) -> the tag the site's index names.
    pub newer: BTreeMap<String, String>,
}

/// A release found newer than the index's: the tag the index named then, and the entries.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct NewerRelease {
    index_tag: String,
    entries: Vec<IndexEntry>,
}

/// An entry's own release as one of its other versions.
fn as_version(e: &IndexEntry) -> IndexVersion {
    IndexVersion {
        version: e.latest_version.clone(),
        release_tag: e.release_tag.clone(),
        released_at: e.released_at.clone(),
        asset_name: e.asset_name.clone(),
        download_url: e.download_url.clone(),
        sha256: e.sha256.clone(),
        size_bytes: e.size_bytes,
        min_qm: e.min_qm.clone(),
        qm_features: e.qm_features.clone(),
        ..Default::default()
    }
}

impl Service {
    /// The index, with the releases the update check found newer laid over it: with `network`,
    /// one conditional request (304 keeps the stored copy); without, the stored copy only.
    pub(crate) fn index_load(&self, network: bool) -> IndexSnapshot {
        let mut snap = self.index_load_site(network);
        let stored: BTreeMap<String, NewerRelease> =
            read_json(&self.paths().cache_dir.join(RELEASES_FILE)).unwrap_or_default();
        for (repo, rel) in stored {
            let on = |e: &IndexEntry| e.repository.eq_ignore_ascii_case(&repo);
            // The site's index has caught up, or moved on: it is right again.
            if !snap
                .file
                .mods
                .iter()
                .any(|e| on(e) && e.release_tag == rel.index_tag)
            {
                continue;
            }
            for e in snap.file.mods.iter_mut().filter(|e| on(e)) {
                if let Some(n) = rel.entries.iter().find(|n| n.id == e.id) {
                    *e = n.clone();
                }
            }
            snap.newer.insert(repo, rel.index_tag);
        }
        snap
    }

    /// For each of `repos` the index lists, asks GitHub for its latest release; one other than
    /// the index names is read and laid over `snap` from now on. True when an entry changed.
    pub(crate) fn index_check_releases(&self, snap: &mut IndexSnapshot, repos: &[String]) -> bool {
        let path = self.paths().cache_dir.join(RELEASES_FILE);
        let mut stored: BTreeMap<String, NewerRelease> = read_json(&path).unwrap_or_default();
        let mut changed = false;
        let net = self.net();
        let base = net.github_base.trim_end_matches('/').to_string();
        for repo in repos {
            let key = repo.to_ascii_lowercase();
            let ids: Vec<usize> = (0..snap.file.mods.len())
                .filter(|&i| snap.file.mods[i].repository.eq_ignore_ascii_case(repo))
                .collect();
            let Some(&first) = ids.first() else { continue };
            let Some((owner, name)) = repo.split_once('/') else {
                continue;
            };
            let shown_tag = snap.file.mods[first].release_tag.clone();
            let latest = match github::latest_release(net, owner, name, Some(RELEASE_INDEX_ASSET)) {
                Ok(r) => r,
                Err(CheckError::Busy) => break,
                Err(CheckError::NotFound) => continue,
                Err(CheckError::Network(e)) => {
                    log::warn!("release check for {repo} failed: {e}");
                    continue;
                }
            };
            if latest.tag == shown_tag {
                continue;
            }
            let tag_seg = github::encode_segment(&latest.tag);
            let url_of = |asset: &str| {
                format!(
                    "{base}/{owner}/{name}/releases/download/{tag_seg}/{}",
                    github::encode_segment(asset)
                )
            };
            let release = fetch_capped(
                &latest.download_url,
                USER_AGENT,
                net.allow_download.as_ref(),
                MAX_RELEASE_INDEX_BYTES,
            )
            .ok()
            .and_then(|b| serde_json::from_slice::<ReleaseIndex>(&b).ok());
            let mut entries = Vec::new();
            for &i in &ids {
                let mut e = snap.file.mods[i].clone();
                let listed = as_version(&e);
                match &release {
                    Some(r) => {
                        let Some(m) = r
                            .mods
                            .get(&e.id)
                            .or_else(|| r.mods.values().find(|m| m.id == e.id))
                        else {
                            continue;
                        };
                        let hex =
                            m.sha256.len() == 64 && m.sha256.bytes().all(|b| b.is_ascii_hexdigit());
                        if m.asset_name.is_empty() || !hex {
                            continue;
                        }
                        e.latest_version = m.version.clone();
                        e.asset_name = m.asset_name.clone();
                        e.sha256 = m.sha256.to_ascii_lowercase();
                        e.size_bytes = m.size_bytes;
                    }
                    // A repository of one mod without the file: a tag that is a version is the
                    // mod's. Its checksum is not known, as for a mod the index does not list.
                    None => {
                        let version = latest.tag.trim_start_matches(['v', 'V']);
                        if ids.len() != 1
                            || e.asset_name.is_empty()
                            || ParsedVersion::parse(version).is_err()
                        {
                            continue;
                        }
                        e.latest_version = version.to_string();
                        e.sha256 = String::new();
                        e.size_bytes = 0;
                    }
                }
                e.release_tag = latest.tag.clone();
                e.download_url = url_of(&e.asset_name);
                e.released_at = release
                    .as_ref()
                    .map(|r| r.generated_at.clone())
                    .unwrap_or_default();
                // The release the index named stays one to pick.
                if !e
                    .versions
                    .iter()
                    .any(|v| v.release_tag == listed.release_tag)
                {
                    e.versions.insert(0, listed);
                }
                entries.push(e);
            }
            if entries.is_empty() {
                continue;
            }
            for n in &entries {
                if let Some(e) = snap
                    .file
                    .mods
                    .iter_mut()
                    .find(|e| e.repository.eq_ignore_ascii_case(repo) && e.id == n.id)
                {
                    *e = n.clone();
                }
            }
            let index_tag = snap.newer.get(&key).cloned().unwrap_or(shown_tag);
            snap.newer.insert(key.clone(), index_tag.clone());
            stored.insert(key, NewerRelease { index_tag, entries });
            changed = true;
        }
        if changed {
            write_json(&path, &stored);
        }
        changed
    }

    /// The site's index as stored or fetched, with nothing laid over it.
    fn index_load_site(&self, network: bool) -> IndexSnapshot {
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
            newer: BTreeMap::new(),
        };
        if !network {
            return IndexSnapshot {
                copy_from: stored.as_ref().and(meta.fetched_at.clone()),
                file: stored.unwrap_or_default(),
                offline: false,
                replaced: false,
                newer: BTreeMap::new(),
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
                    newer: BTreeMap::new(),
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
                        newer: BTreeMap::new(),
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
