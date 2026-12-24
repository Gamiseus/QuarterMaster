//! Update checks, the community catalog, catalog installs and launcher self-update.
use crate::cache::Loadable;
use crate::dto::{
    CatalogEntry, CatalogQuery, CatalogResult, CatalogVersion, ModUpdateInfo, UpdatesReport,
};
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::events::Scope;
use crate::github::{self, CheckError};
use crate::jobs::{JobCtx, JobId, JobKind};
use crate::net::{MAX_DOWNLOAD_BYTES, MSG_NOT_ALLOWED};
use crate::ops::mods::is_plain_id;
use crate::service::Service;
use qm_manager::community;
use qm_schema::IndexEntry;
use qm_schema::{ParsedUpdateKey, ParsedVersion};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::Ordering;

/// Real GitHub check results per raw update key; `updates_pass` is its only writer.
const UPDATE_CACHE_FILE: &str = "update-etags.json";
pub(crate) const MSG_HASH_MISMATCH: &str =
    "The download does not match the published mod. It was not installed.";
/// QuarterMaster's own releases: `QuarterMaster_<version>.zip` holds the launcher and loader.
const LAUNCHER_OWNER: &str = "Gamiseus";
const LAUNCHER_REPO: &str = "QuarterMaster";
/// The launcher's entry in the stored check results (mods are keyed by their update key).
const LAUNCHER_CACHE_KEY: &str = "launcher";
pub(crate) const SELF_UPDATE_AGENT: &str = "QuarterMaster-Launcher/1.0 (Self-Update)";
const MSG_LAUNCHER_SIGNATURE: &str =
    "The download could not be confirmed as an official QuarterMaster release. It was not installed.";
/// `<zip>.sig` is 128 hex characters and a newline.
const MAX_SIGNATURE_BYTES: u64 = 1024;

impl Service {
    /// Cached update report; a miss starts a refresh (unless one is running) and returns
    /// `Loading`. The pass asks GitHub for each mod's latest release (conditionally).
    pub fn updates_get(&self) -> Loadable<UpdatesReport> {
        match self.inner.caches.updates.get() {
            Some(r) => Loadable::Ready(r),
            None => {
                self.refresh_if_idle(JobKind::UpdatesRefresh);
                Loadable::Loading
            }
        }
    }

    /// An update check that asks the network. A cache miss (`updates_get`) only reads the
    /// stored results, so turning off automatic checks keeps the launcher offline.
    pub fn updates_refresh(&self) -> JobId {
        self.inner.updates_network.store(true, Ordering::SeqCst);
        self.refresh(JobKind::UpdatesRefresh)
    }

    /// The cached default catalog filtered locally. A miss starts a refresh (unless one is
    /// running), which reads the manager's disk cache while it is fresh, and returns `Loading`.
    pub fn catalog_get(&self, query: CatalogQuery) -> Loadable<CatalogResult> {
        let Some(mut result) = self.inner.caches.catalog.get() else {
            self.refresh_if_idle(JobKind::CatalogRefresh);
            return Loadable::Loading;
        };
        let text = filter_value(query.text.as_deref()).map(str::to_lowercase);
        let topic = filter_value(query.topic.as_deref());
        let source = filter_value(query.source.as_deref());
        result.catalog.retain(|e| {
            text.as_deref().is_none_or(|t| matches_text(e, t))
                && topic.is_none_or(|t| e.topics.iter().any(|x| x.eq_ignore_ascii_case(t)))
                && source.is_none_or(|s| e.source_type.eq_ignore_ascii_case(s))
        });
        self.annotate_installed(&mut result.catalog);
        result.total_count = u32::try_from(result.catalog.len()).unwrap_or(u32::MAX);
        result.query = text.unwrap_or_default();
        Loadable::Ready(result)
    }

    pub fn catalog_refresh(&self) -> JobId {
        self.refresh(JobKind::CatalogRefresh)
    }

    /// Download and import a catalog mod in a `CatalogInstall` job (not cancellable); the
    /// output is the imported ids. The download finishes before the install lock is taken.
    pub fn catalog_install(&self, download_url: &str, mod_id: Option<String>) -> QmResult<JobId> {
        self.catalog_install_with(download_url, mod_id, false)
    }

    /// One of a catalog mod's other versions (an older release, a beta), picked from its
    /// Versions: installed beside the version there is, and used by the active profile only.
    /// The other profiles keep the version they had.
    pub fn catalog_install_version(&self, download_url: &str) -> QmResult<JobId> {
        self.catalog_install_with(download_url, None, true)
    }

    fn catalog_install_with(
        &self,
        download_url: &str,
        mod_id: Option<String>,
        picked: bool,
    ) -> QmResult<JobId> {
        self.check_download(download_url)?;
        self.ensure_not_running()?;
        let url = download_url.trim().to_string();
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::CatalogInstall, move |ctx| {
            ctx.progress(0.1, "Downloading");
            let allow = svc.net().allow_download.as_ref();
            let zip = community::download_to_temp(svc.paths(), &url, MAX_DOWNLOAD_BYTES, allow)
                .map_err(download_error)?;
            svc.verify_against_index(&url, &zip)?;
            let _install = svc.lock_install();
            if let Err(e) = svc.ensure_not_running() {
                if let Err(rm) = std::fs::remove_file(&zip) {
                    log::warn!("could not remove {}: {rm}", zip.display());
                }
                return Err(e);
            }
            ctx.progress(0.6, "Installing");
            let policy = if picked {
                "alongside"
            } else {
                svc.update_policy()
            };
            let v =
                community::install_downloaded(svc.paths(), &zip, &url, mod_id.as_deref(), policy)
                    .map_err(download_error)?;
            let ids = imported_ids(&v);
            ctx.progress(0.9, "Updating mod index");
            svc.after_mod_import(&ids)?;
            if picked {
                // The active profile uses the picked version (no pin when it is the newest).
                for id in &ids {
                    if let Some(version) = imported_version(&v, id) {
                        svc.mod_version_set(id, Some(version))?;
                    }
                }
            }
            svc.notify(Scope::Catalog);
            if svc.inner.caches.updates.get().is_some() {
                svc.updates_refresh();
            }
            Ok(Some(ids.join(", ")))
        }))
    }

    /// What an update does with the installed version, from the `keep_old_mod_versions`
    /// setting: `upgrade` (the new one takes its place) or `alongside` (both stay).
    fn update_policy(&self) -> &'static str {
        if self.paths().load_settings().keep_old_mod_versions {
            "alongside"
        } else {
            "upgrade"
        }
    }

    /// Install the update the cached report offers for `mod_id` in a `ModUpdateInstall` job (not
    /// cancellable). The active profile moves to the new version. By default it takes the old
    /// version's place in every profile (a version a profile was set to by hand stays); with
    /// `keep_old_mod_versions` the old version stays installed and other profiles stay on it.
    /// The output is the new version.
    pub fn mod_update_install(&self, mod_id: &str) -> QmResult<JobId> {
        if !is_plain_id(mod_id) {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                format!("'{mod_id}' is not a valid mod id."),
            ));
        }
        self.ensure_not_running()?;
        let installed = self.installed_mod(mod_id)?;
        if installed.is_workspace_linked {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                "This mod is linked to your workspace and updates from there.",
            ));
        }
        // The report's URL is untrusted: the job checks it (and every redirect) with the policy.
        let url = self
            .inner
            .caches
            .updates
            .get()
            .and_then(|r| {
                r.mods
                    .into_iter()
                    .find(|m| m.mod_id == mod_id && m.update_available)
            })
            .and_then(|m| m.download_url)
            .map(|u| u.trim().to_string())
            .filter(|u| !u.is_empty())
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::InvalidInput,
                    "No update is available for this mod.",
                )
            })?;
        let mod_id = mod_id.to_string();
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::ModUpdateInstall, move |ctx| {
            ctx.progress(0.1, "Downloading");
            let allow = svc.net().allow_download.as_ref();
            let zip = community::download_to_temp(svc.paths(), &url, MAX_DOWNLOAD_BYTES, allow)
                .map_err(download_error)?;
            svc.verify_against_index(&url, &zip)?;
            let _install = svc.lock_install();
            if let Err(e) = svc.ensure_not_running() {
                if let Err(rm) = std::fs::remove_file(&zip) {
                    log::warn!("could not remove {}: {rm}", zip.display());
                }
                return Err(e);
            }
            ctx.progress(0.6, "Installing");
            let policy = svc.update_policy();
            let v = community::install_downloaded(svc.paths(), &zip, &url, Some(&mod_id), policy)
                .map_err(download_error)?;
            let Some(version) = imported_version(&v, &mod_id) else {
                return Err(QmError::new(
                    ErrorKind::InvalidInput,
                    format!("The download does not contain {mod_id}."),
                ));
            };
            ctx.progress(0.9, "Updating profile");
            let _edit = svc.lock_profile_edit();
            let mut active = svc.active_profile()?;
            let had_pin = active.pinned_versions.remove(&mod_id).is_some();
            if had_pin || active.enabled_mods.contains(&mod_id) {
                svc.commit_active_profile(active)?;
            }
            // The active profile may have been on an older version by choice; with its pin
            // gone that version is unused too.
            if policy == "upgrade" {
                let removed = svc.paths().prune_unused_versions(&mod_id, &version);
                if !removed.is_empty() {
                    svc.paths().prune_file_store();
                }
            }
            svc.invalidate(Scope::Mods);
            svc.mark_updated(&mod_id, &version);
            Ok(Some(version))
        }))
    }

    /// Patch the cached report after an update install (no new network check).
    fn mark_updated(&self, mod_id: &str, version: &str) {
        let patched = self.with_gens(|_| {
            let Some(mut report) = self.inner.caches.updates.get() else {
                return false;
            };
            for m in report.mods.iter_mut().filter(|m| m.mod_id == mod_id) {
                m.installed_version = version.to_string();
                m.update_available = false;
            }
            self.inner.caches.updates.set(report);
            true
        });
        if patched {
            self.notify(Scope::Updates);
        }
    }

    /// Download the launcher update the cached report offers and stage it (launcher and
    /// loader) for [`Service::launcher_update_apply`]. The address is built here from
    /// QuarterMaster's own repository and the release tag; nothing the caller passes is
    /// downloaded. The output is the new version.
    pub fn launcher_update_install(&self) -> QmResult<JobId> {
        self.ensure_not_running()?;
        let info = self
            .inner
            .caches
            .updates
            .get()
            .map(|r| r.launcher)
            .filter(|l| l.update_available && !l.release_tag.is_empty())
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::InvalidInput,
                    "No QuarterMaster update is available.",
                )
            })?;
        let version = info.latest_version.clone();
        let url = self.own_release_url(&info.release_tag, &format!("QuarterMaster_{version}.zip"));
        self.check_download(&url)?;
        let svc = self.clone();
        Ok(self
            .jobs()
            .spawn(JobKind::LauncherUpdateDownload, move |ctx| {
                check_cancel(ctx)?;
                ctx.progress(0.1, "Downloading");
                let allow = svc.net().allow_download.as_ref();
                let zip = community::download_to_temp(svc.paths(), &url, MAX_DOWNLOAD_BYTES, allow)
                    .map_err(download_error)?;
                let staged = (|| {
                    check_cancel(ctx)?;
                    // Every release publishes `<zip>.sig`; without a valid one nothing is staged.
                    let sig = community::fetch_capped(
                        &format!("{url}.sig"),
                        SELF_UPDATE_AGENT,
                        allow,
                        MAX_SIGNATURE_BYTES,
                    )
                    .unwrap_or_else(|e| {
                        log::warn!("could not download the update's signature: {e}");
                        Vec::new()
                    });
                    let bytes = std::fs::read(&zip).or_kind(ErrorKind::Io)?;
                    if !release_signature_valid(&svc.net().release_key, &bytes, &sig) {
                        return Err(QmError::new(ErrorKind::Integrity, MSG_LAUNCHER_SIGNATURE));
                    }
                    ctx.progress(0.8, "Getting the update ready");
                    svc.paths()
                        .stage_launcher_update_from_zip(&zip)
                        .map_err(download_error)
                })();
                if let Err(rm) = std::fs::remove_file(&zip) {
                    log::warn!("could not remove {}: {rm}", zip.display());
                }
                staged?;
                Ok(Some(version))
            }))
    }

    /// Swap in the staged launcher build and restart (the process exits shortly after).
    pub fn launcher_update_apply(&self) -> QmResult<()> {
        self.ensure_not_running()?;
        // The process exits shortly after: an install cut off halfway leaves a mod with no version.
        self.ensure_no_install()?;
        self.paths()
            .apply_launcher_update_and_restart()
            .map_err(missing_or_io)
    }

    /// Restore `qm-launcher.old.exe` and restart (the process exits shortly after).
    pub fn launcher_update_rollback(&self) -> QmResult<()> {
        self.ensure_not_running()?;
        self.ensure_no_install()?;
        self.paths()
            .rollback_launcher_update_and_restart()
            .map_err(missing_or_io)
    }

    /// One `UpdatesRefresh` pass: the manager's offline report, then the mod index (one
    /// request for every indexed mod) and github.com's latest-release redirect for GitHub mods
    /// that are not indexed. A 429 from github.com stops those checks with mode `busy`. Without
    /// `network` (a cache miss) only stored results are used. The REST API is never called.
    pub(crate) fn updates_pass(&self, ctx: &JobCtx) -> QmResult<Option<String>> {
        let gen = self.generations().updates;
        let network = self.inner.updates_network.swap(false, Ordering::SeqCst);
        let cache_file = self.paths().cache_dir.join(UPDATE_CACHE_FILE);
        let mut entries = read_entries(&cache_file);
        ctx.progress(0.1, "Checking for updates");
        let raw = self
            .paths()
            .check_for_updates_with(false)
            .or_kind(ErrorKind::Network)?;
        let mut report: UpdatesReport = parse(raw, "update report")?;
        let mut index = self.index_load(network);
        // A release out before the site's index names it: GitHub is asked about the
        // repositories installed mods come from.
        let mut newer = false;
        if network {
            let mut repos: Vec<String> = Vec::new();
            for m in &report.mods {
                let listed = index
                    .file
                    .find(&m.mod_id)
                    .filter(|e| same_source(&m.update_key, &e.repository));
                if let Some(e) = listed {
                    if !repos.iter().any(|r| r.eq_ignore_ascii_case(&e.repository)) {
                        repos.push(e.repository.clone());
                    }
                }
            }
            newer = self.index_check_releases(&mut index, &repos);
        }
        // Browse lists the same index: its install links follow the new copy.
        if (index.replaced || newer) && self.inner.caches.catalog.get().is_some() {
            self.refresh(JobKind::CatalogRefresh);
        }

        let mut checked: HashMap<String, Outcome> = HashMap::new();
        let mut busy = false;
        let total = report.mods.len().max(1);
        for (i, m) in report.mods.iter_mut().enumerate() {
            // The index is matched by mod id, so an entry is only this mod's update when it comes
            // from the repository the installed mod names. Otherwise the mod's own key is asked.
            let listed = index
                .file
                .find(&m.mod_id)
                .filter(|e| same_source(&m.update_key, &e.repository));
            if let Some(entry) = listed {
                let (version, url) = offered(entry, &m.installed_version);
                m.latest_version = version.to_string();
                m.download_url = Some(url.to_string());
                m.update_available = is_newer(&m.latest_version, &m.installed_version);
                continue;
            }
            let ParsedUpdateKey::GitHub { owner, repo, asset } =
                ParsedUpdateKey::parse(&m.update_key)
            else {
                continue;
            };
            let key = m.update_key.clone();
            let outcome = match checked.get(&key) {
                Some(o) => *o,
                None if busy || !network => Outcome::Stored,
                None => {
                    ctx.progress(0.2 + 0.7 * i as f32 / total as f32, "Checking for updates");
                    let o =
                        match github::latest_release(self.net(), &owner, &repo, asset.as_deref()) {
                            Ok(rel) => {
                                merge_entry(&mut entries, &key, |e| {
                                    e.remove("etag");
                                    e.insert("latest_version".into(), rel.tag.into());
                                    e.insert("download_url".into(), rel.download_url.into());
                                    e.insert("checked_at".into(), now().into());
                                });
                                Outcome::Stored
                            }
                            Err(CheckError::NotFound) => Outcome::NotFound,
                            Err(CheckError::Busy) => {
                                busy = true;
                                Outcome::Stored
                            }
                            Err(CheckError::Network(e)) => {
                                log::warn!("update check for {key} failed: {e}");
                                Outcome::Stored
                            }
                        };
                    checked.insert(key.clone(), o);
                    o
                }
            };
            match outcome {
                Outcome::Stored => apply_entry(m, entries.get(&key)),
                Outcome::NotFound => {
                    m.update_available = false;
                    m.download_url = None;
                }
            }
        }
        // QuarterMaster itself: the latest release of its own repository.
        if network && !busy {
            match github::latest_release(self.net(), LAUNCHER_OWNER, LAUNCHER_REPO, None) {
                Ok(rel) => merge_entry(&mut entries, LAUNCHER_CACHE_KEY, |e| {
                    e.insert("tag".into(), rel.tag.into());
                    e.insert("checked_at".into(), now().into());
                }),
                Err(CheckError::NotFound) => {
                    entries.remove(LAUNCHER_CACHE_KEY);
                }
                Err(CheckError::Busy) => busy = true,
                Err(CheckError::Network(e)) => {
                    log::warn!("update check for QuarterMaster failed: {e}");
                }
            }
        }
        report.launcher.release_tag = String::new();
        if let Some(tag) = entries
            .get(LAUNCHER_CACHE_KEY)
            .and_then(|e| e.get("tag"))
            .and_then(Value::as_str)
        {
            let version = tag.trim_start_matches(['v', 'V']);
            if ParsedVersion::parse(version).is_ok() {
                report.launcher.release_tag = tag.to_string();
                report.launcher.latest_version = version.to_string();
                report.launcher.update_available =
                    is_newer(version, &report.launcher.current_version);
            }
        }
        report.rate_limit_mode = if busy { "busy" } else { "normal" }.to_string();
        if network {
            if let Err(e) = write_entries(&cache_file, &entries) {
                log::warn!("could not write {}: {e}", cache_file.display());
            }
        }
        let stored = self.with_gens(|g| {
            if g.updates != gen {
                return false;
            }
            self.inner.caches.updates.set(report);
            true
        });
        if stored {
            self.notify(Scope::Updates);
        }
        Ok(None)
    }

    /// A file of one of QuarterMaster's own releases.
    pub(crate) fn own_release_url(&self, tag: &str, file: &str) -> String {
        let base = self.net().github_base.trim_end_matches('/');
        format!(
            "{base}/{LAUNCHER_OWNER}/{LAUNCHER_REPO}/releases/download/{}/{}",
            github::encode_segment(tag),
            github::encode_segment(file)
        )
    }

    /// `InvalidInput` (before any job starts) unless the policy allows downloading `url`.
    pub(crate) fn check_download(&self, url: &str) -> QmResult<()> {
        (self.net().allow_download)(url.trim())
            .map_err(|e| QmError::new(ErrorKind::InvalidInput, MSG_NOT_ALLOWED).with_details(e))
    }

    /// A download the index lists must match its SHA-256; a mismatch deletes the file and is
    /// refused. Downloads the index does not list (github.com fallback), and a newer release's
    /// that came without a checksum, are not checked here.
    fn verify_against_index(&self, url: &str, file: &Path) -> QmResult<()> {
        let index = self.index_load(false);
        let url = url.trim();
        // The entry's own release, or one of the other versions it lists.
        let Some(sha256) = index.file.mods.iter().find_map(|m| {
            if m.download_url.trim() == url {
                return Some(m.sha256.clone());
            }
            m.versions
                .iter()
                .find(|v| v.download_url.trim() == url)
                .map(|v| v.sha256.clone())
        }) else {
            return Ok(());
        };
        // A release newer than the site's index, of a mod without a release index: no checksum.
        if sha256.is_empty() {
            return Ok(());
        }
        let matches = std::fs::read(file)
            .map(|b| qm_schema::sha256_hex(&b).eq_ignore_ascii_case(&sha256))
            .unwrap_or(false);
        if matches {
            return Ok(());
        }
        if let Err(e) = std::fs::remove_file(file) {
            log::warn!("could not remove {}: {e}", file.display());
        }
        Err(QmError::new(ErrorKind::Integrity, MSG_HASH_MISMATCH))
    }

    /// One `CatalogRefresh` pass: the catalog is the mod index (one conditional request) plus
    /// the Nexus Mods row.
    pub(crate) fn catalog_pass(&self, _ctx: &JobCtx) -> QmResult<Option<String>> {
        let gen = self.generations().catalog;
        let index = self.index_load(true);
        let mut catalog: Vec<CatalogEntry> = index.file.mods.iter().map(catalog_entry).collect();
        catalog.push(nexus_entry());
        let result = CatalogResult {
            total_count: u32::try_from(catalog.len()).unwrap_or(u32::MAX),
            catalog,
            is_cached: index.offline,
            query: String::new(),
            rate_limited: false,
            error_message: (index.offline && index.copy_from.is_none()).then(|| {
                "The mod list could not be loaded. Check your connection and try again.".to_string()
            }),
            offline: index.offline,
            copy_from: index.copy_from,
        };
        let stored = self.with_gens(|g| {
            if g.catalog != gen {
                return false;
            }
            self.inner.caches.catalog.set(result);
            true
        });
        if stored {
            self.notify(Scope::Catalog);
        }
        // The update report is read from the stored index: a new copy may hold updates.
        if index.replaced {
            self.refresh(JobKind::UpdatesRefresh);
        }
        Ok(None)
    }

    /// Recompute `installed` flags from the mod index when it is cached (it changes on install).
    fn annotate_installed(&self, entries: &mut [CatalogEntry]) {
        let Some(mods) = self.inner.caches.mods.get() else {
            return;
        };
        for e in entries {
            let key = e.update_key.as_deref().unwrap_or_default();
            let found = mods.iter().find(|m| {
                (!e.name.is_empty() && m.manifest.name.eq_ignore_ascii_case(&e.name))
                    || m.manifest
                        .update_keys
                        .iter()
                        .any(|k| key_names_entry(k, key))
            });
            e.installed = found.is_some();
            e.installed_version = found.map(|m| m.manifest.version.clone());
            e.installed_newer = match (&e.installed_version, &e.latest_version) {
                (Some(have), Some(offered)) => is_newer(have, offered),
                _ => false,
            };
        }
    }
}

/// The index entry comes from the repository the installed mod's GitHub update key names. A mod
/// without a GitHub key names no source to compare, so the index is taken as it is.
fn same_source(update_key: &str, repository: &str) -> bool {
    match ParsedUpdateKey::parse(update_key) {
        ParsedUpdateKey::GitHub { owner, repo, .. } => {
            format!("{owner}/{repo}").eq_ignore_ascii_case(repository.trim())
        }
        _ => true,
    }
}

/// An installed mod's update key names the catalog entry's: the same key, or the same GitHub
/// repository unless both name a zip and the zips differ (one repository can release several mods).
fn key_names_entry(installed: &str, entry: &str) -> bool {
    match (
        ParsedUpdateKey::parse(installed),
        ParsedUpdateKey::parse(entry),
    ) {
        (
            ParsedUpdateKey::GitHub { owner, repo, asset },
            ParsedUpdateKey::GitHub {
                owner: o,
                repo: r,
                asset: a,
            },
        ) => {
            owner.eq_ignore_ascii_case(&o)
                && repo.eq_ignore_ascii_case(&r)
                && asset.zip(a).is_none_or(|(x, y)| x.eq_ignore_ascii_case(&y))
        }
        _ => !installed.is_empty() && installed.eq_ignore_ascii_case(entry),
    }
}

fn catalog_entry(e: &IndexEntry) -> CatalogEntry {
    let owner = e
        .repository
        .split('/')
        .next()
        .unwrap_or_default()
        .to_string();
    CatalogEntry {
        id: e.id.clone(),
        name: e.name.clone(),
        repo_full_name: e.repository.clone(),
        owner,
        description: e.summary.clone(),
        stargazers_count: 0,
        forks_count: 0,
        updated_at: e.released_at.clone(),
        html_url: if e.page_url.is_empty() {
            format!("https://github.com/{}", e.repository)
        } else {
            e.page_url.clone()
        },
        topics: e.topics.clone(),
        license: e.license.clone(),
        source_type: "GitHub".to_string(),
        latest_release_tag: Some(e.release_tag.clone()).filter(|t| !t.is_empty()),
        latest_version: Some(e.latest_version.clone()).filter(|v| !v.is_empty()),
        download_url: Some(e.download_url.clone()),
        download_asset_name: Some(e.asset_name.clone()).filter(|a| !a.is_empty()),
        installed: false,
        installed_version: None,
        installed_newer: false,
        update_key: Some(if e.asset_name.is_empty() {
            format!("GitHub:{}", e.repository)
        } else {
            format!("GitHub:{}#{}", e.repository, e.asset_name)
        }),
        listing: match e.listing {
            qm_schema::Listing::Registered => "registered",
            qm_schema::Listing::Discovered => "discovered",
        }
        .to_string(),
        versions: catalog_versions(e),
    }
}

/// The latest release and the index's other releases of `e`, newest version first. A repository
/// of several mods attaches all of them to every release, so a version can come several times:
/// only its newest release is listed (the index names them newest first).
fn catalog_versions(e: &IndexEntry) -> Vec<CatalogVersion> {
    let mut out = vec![CatalogVersion {
        version: e.latest_version.clone(),
        release_tag: e.release_tag.clone(),
        released_at: e.released_at.clone(),
        prerelease: is_beta(&e.latest_version),
        download_url: e.download_url.clone(),
        skipped: qm_core::features::gate_error_for(&e.id, e.min_qm.as_deref(), &e.qm_features),
    }];
    for v in &e.versions {
        if out.iter().any(|o| o.version == v.version) {
            continue;
        }
        out.push(CatalogVersion {
            version: v.version.clone(),
            release_tag: v.release_tag.clone(),
            released_at: v.released_at.clone(),
            prerelease: v.prerelease || is_beta(&v.version),
            download_url: v.download_url.clone(),
            skipped: qm_core::features::gate_error_for(&e.id, v.min_qm.as_deref(), &v.qm_features),
        });
    }
    // Newest first; a version that does not parse keeps its place after the ones that do.
    out.sort_by(|a, b| {
        match (
            ParsedVersion::parse(&a.version),
            ParsedVersion::parse(&b.version),
        ) {
            (Ok(x), Ok(y)) => y.cmp(&x),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            _ => std::cmp::Ordering::Equal,
        }
    });
    out
}

fn is_beta(version: &str) -> bool {
    ParsedVersion::parse(version).is_ok_and(|v| v.is_prerelease())
}

/// The version an installed mod is offered from its index entry, and where to get it. A player
/// on a beta follows the betas: the newest version the index lists that this QuarterMaster
/// runs, beta or not. Everyone else is offered the latest release, which is never a beta.
fn offered<'a>(entry: &'a IndexEntry, installed: &str) -> (&'a str, &'a str) {
    let latest = (entry.latest_version.as_str(), entry.download_url.as_str());
    if !is_beta(installed) {
        return latest;
    }
    entry
        .versions
        .iter()
        .filter(|v| {
            qm_core::features::gate_error_for(&entry.id, v.min_qm.as_deref(), &v.qm_features)
                .is_none()
        })
        .map(|v| (v.version.as_str(), v.download_url.as_str()))
        .fold(
            latest,
            |best, v| if is_newer(v.0, best.0) { v } else { best },
        )
}

/// The Nexus Mods hub: a link, not an installable mod.
fn nexus_entry() -> CatalogEntry {
    CatalogEntry {
        id: "nexus_mudandblood".to_string(),
        name: "Mud and Blood on Nexus Mods".to_string(),
        repo_full_name: "NexusMods:mudandblood".to_string(),
        owner: "NexusMods".to_string(),
        description: "Official Mud and Blood modding community hub on Nexus Mods.".to_string(),
        updated_at: "Live".to_string(),
        html_url: "https://www.nexusmods.com/mudandblood/mods".to_string(),
        topics: vec!["nexusmods".to_string(), "mud-and-blood".to_string()],
        source_type: "NexusMods".to_string(),
        update_key: Some("Nexus:mudandblood".to_string()),
        ..Default::default()
    }
}

fn filter_value(v: Option<&str>) -> Option<&str> {
    v.map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
}

fn matches_text(e: &CatalogEntry, needle_lower: &str) -> bool {
    e.name.to_lowercase().contains(needle_lower)
        || e.description.to_lowercase().contains(needle_lower)
        || e.topics
            .iter()
            .any(|t| t.to_lowercase().contains(needle_lower))
}

fn parse<T: serde::de::DeserializeOwned>(raw: serde_json::Value, what: &str) -> QmResult<T> {
    serde_json::from_value(raw).map_err(|e| {
        QmError::new(
            ErrorKind::Internal,
            format!("The {what} could not be read."),
        )
        .with_details(e.to_string())
    })
}

/// What one GitHub answer means for every mod sharing that update key.
#[derive(Debug, Clone, Copy)]
enum Outcome {
    /// Use the (possibly just updated) stored entry.
    Stored,
    /// The repository or its latest release is gone: no update.
    NotFound,
}

fn now() -> String {
    qm_core::time::LocalTime::now().to_string()
}

/// The stored entries; a missing or unreadable file is an empty cache.
fn read_entries(path: &Path) -> Map<String, Value> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

/// Write via a temp file and rename, so a crash never leaves half a file.
fn write_entries(path: &Path, entries: &Map<String, Value>) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let json = serde_json::to_string_pretty(entries).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

/// Update the fields of `key`'s entry, keeping the others (old entries may hold any shape).
fn merge_entry(
    entries: &mut Map<String, Value>,
    key: &str,
    f: impl FnOnce(&mut Map<String, Value>),
) {
    let entry = entries
        .entry(key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    if !entry.is_object() {
        *entry = Value::Object(Map::new());
    }
    if let Value::Object(map) = entry {
        f(map);
    }
}

/// Take `latest_version` and `download_url` from a stored entry; without one the offline
/// values stand.
fn apply_entry(m: &mut ModUpdateInfo, entry: Option<&Value>) {
    let Some(entry) = entry else {
        return;
    };
    if let Some(latest) = entry.get("latest_version").and_then(Value::as_str) {
        m.latest_version = latest.to_string();
    }
    m.download_url = entry
        .get("download_url")
        .and_then(Value::as_str)
        .map(str::to_string);
    m.update_available = is_newer(&m.latest_version, &m.installed_version);
}

fn is_newer(latest: &str, installed: &str) -> bool {
    match (
        ParsedVersion::parse(latest),
        ParsedVersion::parse(installed),
    ) {
        (Ok(l), Ok(i)) => l > i,
        _ => false,
    }
}

/// True when `sig` (a `<zip>.sig` file: 128 hex characters, then a newline) is `key`'s
/// ed25519 signature of `zip`.
fn release_signature_valid(key: &[u8; 32], zip: &[u8], sig: &[u8]) -> bool {
    let Some(hex) = std::str::from_utf8(sig)
        .ok()
        .map(str::trim)
        .filter(|h| h.len() == 128 && h.bytes().all(|c| c.is_ascii_hexdigit()))
    else {
        return false;
    };
    let mut raw = [0u8; 64];
    for (i, b) in raw.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap_or_default();
    }
    ed25519_compact::PublicKey::new(*key)
        .verify(zip, &ed25519_compact::Signature::new(raw))
        .is_ok()
}

fn check_cancel(ctx: &JobCtx) -> QmResult<()> {
    if ctx.is_cancelled() {
        Err(QmError::new(ErrorKind::Cancelled, "Job cancelled"))
    } else {
        Ok(())
    }
}

/// Transport failures are `Network`; size, checksum and archive checks are `InvalidInput`.
pub(crate) fn download_error(msg: String) -> QmError {
    let kind = if msg.starts_with("Download request failed") || msg.starts_with("Read error") {
        ErrorKind::Network
    } else if msg.starts_with("Failed to") {
        ErrorKind::Io
    } else {
        ErrorKind::InvalidInput
    };
    QmError::new(kind, msg)
}

fn missing_or_io(msg: String) -> QmError {
    let kind = if msg.starts_with("No ") {
        ErrorKind::NotFound
    } else {
        ErrorKind::Io
    };
    QmError::new(kind, msg)
}

/// The version of `mod_id` in the manager's install result, if it was imported.
fn imported_version(v: &serde_json::Value, mod_id: &str) -> Option<String> {
    v.pointer("/import_summary/imported_mods")?
        .as_array()?
        .iter()
        .find(|m| m.pointer("/manifest/id").and_then(Value::as_str) == Some(mod_id))?
        .pointer("/manifest/version")?
        .as_str()
        .map(str::to_string)
}

/// Mod ids from the manager's install result (`import_summary.imported_mods[].manifest.id`).
fn imported_ids(v: &serde_json::Value) -> Vec<String> {
    v.pointer("/import_summary/imported_mods")
        .and_then(|m| m.as_array())
        .map(|mods| {
            mods.iter()
                .filter_map(|m| m.pointer("/manifest/id").and_then(|id| id.as_str()))
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_names_entry_tells_mods_of_one_repository_apart() {
        let entry = "GitHub:Owner/Mods#Tactics.zip";
        assert!(key_names_entry("github:owner/mods#tactics.zip", entry));
        assert!(!key_names_entry("GitHub:Owner/Mods#Pathing.zip", entry));
        // A key without a zip names the whole repository.
        assert!(key_names_entry("GitHub:Owner/Mods", entry));
        assert!(key_names_entry(
            "GitHub:Owner/Mods#Pathing.zip",
            "GitHub:Owner/Mods"
        ));
        assert!(!key_names_entry("GitHub:Owner/Other", entry));
        assert!(key_names_entry("Nexus:mudandblood", "nexus:MUDANDBLOOD"));
        assert!(!key_names_entry("", ""));
    }

    fn with_versions() -> IndexEntry {
        let url = |t: &str| format!("https://github.com/a/b/releases/download/{t}/m.zip");
        let v = |version: &str, tag: &str, pre: bool| qm_schema::IndexVersion {
            version: version.into(),
            release_tag: tag.into(),
            prerelease: pre,
            download_url: url(tag),
            sha256: "a".repeat(64),
            ..Default::default()
        };
        IndexEntry {
            id: "m".into(),
            latest_version: "1.6.0".into(),
            release_tag: "v1.6.0".into(),
            download_url: url("v1.6.0"),
            versions: vec![
                v("1.7.0-beta.2", "v1.7.0-beta.2", true),
                v("1.7.0-beta.1", "v1.7.0-beta.1", true),
                v("1.5.0", "v1.5.0", false),
            ],
            ..Default::default()
        }
    }

    #[test]
    fn the_catalog_lists_every_version_newest_first() {
        let list = catalog_versions(&with_versions());
        let got: Vec<(&str, bool)> = list
            .iter()
            .map(|v| (v.version.as_str(), v.prerelease))
            .collect();
        assert_eq!(
            got,
            [
                ("1.7.0-beta.2", true),
                ("1.7.0-beta.1", true),
                ("1.6.0", false),
                ("1.5.0", false)
            ]
        );
    }

    #[test]
    fn a_version_attached_to_several_releases_is_listed_once() {
        let mut e = with_versions();
        let again = |version: &str, tag: &str| qm_schema::IndexVersion {
            version: version.into(),
            download_url: format!("https://github.com/a/b/releases/download/{tag}/m.zip"),
            ..e.versions[2].clone()
        };
        let older = [
            again("1.6.0", "d3"),
            again("1.5.0", "d2"),
            again("1.5.0", "d1"),
        ];
        e.versions.extend(older);
        let list = catalog_versions(&e);
        let got: Vec<&str> = list.iter().map(|v| v.version.as_str()).collect();
        assert_eq!(got, ["1.7.0-beta.2", "1.7.0-beta.1", "1.6.0", "1.5.0"]);
        // The newest release of each.
        assert_eq!(list[2].download_url, e.download_url);
        assert!(list[3].download_url.ends_with("/v1.5.0/m.zip"));
    }

    #[test]
    fn a_player_on_a_beta_follows_the_betas() {
        let e = with_versions();
        // On a stable version: the latest release, never a beta.
        assert_eq!(offered(&e, "1.5.0").0, "1.6.0");
        assert_eq!(offered(&e, "1.6.0").0, "1.6.0");
        // On a beta: the newest version, beta or not.
        assert_eq!(offered(&e, "1.7.0-beta.1").0, "1.7.0-beta.2");
        assert!(offered(&e, "1.7.0-beta.1")
            .1
            .ends_with("/v1.7.0-beta.2/m.zip"));
        // Never a beta this QuarterMaster can't run.
        let mut ahead = e.clone();
        ahead.versions[0].min_qm = Some("99.0.0".into());
        assert_eq!(offered(&ahead, "1.7.0-beta.1").0, "1.7.0-beta.1");
        assert!(catalog_versions(&ahead)[0]
            .skipped
            .as_deref()
            .is_some_and(|s| s.contains("99.0.0")));
        assert!(catalog_versions(&e).iter().all(|v| v.skipped.is_none()));
        // Once the stable release is out, the beta player is offered it.
        let mut out = e.clone();
        out.latest_version = "1.7.0".into();
        out.download_url = "https://github.com/a/b/releases/download/v1.7.0/m.zip".into();
        assert_eq!(offered(&out, "1.7.0-beta.2").0, "1.7.0");
        assert!(is_newer("1.7.0", "1.7.0-beta.2"));
    }
}
