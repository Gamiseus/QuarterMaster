//! Mod queries and actions, plus the `WarmMods` job.
use crate::cache::Loadable;
use crate::dto::{AssetFile, ConfigResetMode, ImportRequest, ModDetail, ModSummary};
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::events::Scope;
use crate::jobs::{JobCtx, JobId, JobKind};
use crate::service::Service;
use qm_core::patch::loader::classify_asset_relative_path;
use qm_manager::{ArchiveModCandidate, InstalledMod};
use qm_schema::{ConfigValue, ModSettingsStore, SecurityScanReport};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SETTINGS_FILE: &str = "saveModSettings.lua";

impl Service {
    pub fn mods_list(&self) -> Loadable<Vec<ModSummary>> {
        let Some(mods) = self.inner.caches.mods.get() else {
            return Loadable::Loading;
        };
        let (enabled, pins) = self
            .active_profile()
            .map(|p| (p.enabled_mods, p.pinned_versions))
            .unwrap_or_default();
        Loadable::Ready(
            mods.iter()
                .map(|m| {
                    let mut s = ModSummary::new(m, enabled.contains(&m.manifest.id));
                    // The version this profile uses, when it is not the newest.
                    if let Some(v) = pins.get(&m.manifest.id) {
                        if m.installed_versions.contains(v) {
                            s.version = v.clone();
                        }
                    }
                    s
                })
                .collect(),
        )
    }

    /// Readme, config, security scan and integrity for one mod; computed once per mod index.
    pub fn mod_detail(&self, id: &str) -> QmResult<ModDetail> {
        let cached = self
            .inner
            .caches
            .mod_detail
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(id)
            .cloned();
        let mut detail = match cached {
            Some(d) => d,
            None => {
                let gen = self.generations().mods;
                let m = self.installed_mod(id)?;
                let detail = ModDetail {
                    summary: ModSummary::new(&m, false),
                    security_report: SecurityScanReport::scan_directory(&m.install_path),
                    integrity: m.integrity.verify_directory(&m.install_path),
                    manifest: m.manifest.clone(),
                    readme_md: m.readme_markdown.clone(),
                    changelog_md: m.changelog_markdown.clone(),
                    config_schema: m.config_schema.clone(),
                    saved_config: HashMap::new(),
                    asset_files: qm_core::patch::loader::discover_dir_assets(&m.install_path)
                        .into_iter()
                        .map(|a| AssetFile {
                            path: a.rel_path,
                            overrides_vanilla: None,
                        })
                        .collect(),
                };
                // Skip caching if the mod index was invalidated while this was computed.
                self.with_gens(|g| {
                    if g.mods == gen {
                        self.inner
                            .caches
                            .mod_detail
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .insert(id.to_string(), detail.clone());
                    }
                });
                detail
            }
        };
        // Marked here, not cached: the game files may be read after the detail was.
        let vanilla_assets = self
            .inner
            .caches
            .vanilla
            .get()
            .and_then(|v| v.assets.clone());
        for f in &mut detail.asset_files {
            f.overrides_vanilla = match (&vanilla_assets, classify_asset_relative_path(&f.path)) {
                (Some(idx), Some(a)) => Some(idx.overrides(&a)),
                _ => None,
            };
        }
        // Per-profile state is small and read fresh so profile switches never serve stale values.
        detail.summary.enabled = self
            .active_profile()
            .is_ok_and(|p| p.enabled_mods.iter().any(|m| m == id));
        detail.saved_config = self
            .load_mod_settings()
            .unwrap_or_default()
            .mods
            .remove(id)
            .unwrap_or_default();
        Ok(detail)
    }

    /// Turns mods on or off in the active profile, as one change however many they are.
    pub fn mods_set_enabled(&self, ids: &[String], enabled: bool) -> QmResult<()> {
        self.ensure_not_running()?;
        for id in ids {
            self.installed_mod(id)?;
        }
        let _edit = self.lock_profile_edit();
        let mut profile = self.active_profile()?;
        profile.enabled_mods.retain(|x| enabled || !ids.contains(x));
        for id in ids {
            if enabled && !profile.enabled_mods.contains(id) {
                profile.enabled_mods.push(id.clone());
            }
        }
        self.commit_active_profile(profile).map(|_| ())
    }

    /// Merge `values` into the active profile's mod settings (mirrored to the save folder). Gives
    /// what is stored: an option set back to its default is no longer in it.
    pub fn mod_config_set(
        &self,
        id: &str,
        values: HashMap<String, ConfigValue>,
    ) -> QmResult<HashMap<String, ConfigValue>> {
        self.ensure_not_running()?;
        let schema = self.installed_mod(id)?.config_schema;
        let mut store = self.load_mod_settings()?;
        store.mods.entry(id.to_string()).or_default().extend(values);
        if let Some(s) = &schema {
            store.drop_defaults(id, s);
        }
        self.save_mod_settings(&store)?;
        Ok(store.mods.get(id).cloned().unwrap_or_default())
    }

    pub fn mod_config_reset(
        &self,
        id: &str,
        mode: ConfigResetMode,
    ) -> QmResult<HashMap<String, ConfigValue>> {
        self.ensure_not_running()?;
        let schema = self.installed_mod(id)?.config_schema;
        let mut store = self.load_mod_settings()?;
        match (mode, schema) {
            (ConfigResetMode::Defaults, _) => {
                store.mods.remove(id);
            }
            (ConfigResetMode::Safe, Some(s)) => store.safe_reset_mod(id, &s),
            (ConfigResetMode::Safe, None) => {}
        }
        self.save_mod_settings(&store)?;
        Ok(store.mods.get(id).cloned().unwrap_or_default())
    }

    /// The mods a zip or folder would import; `allow_unmanaged` treats a folder without a
    /// manifest as one unmanaged mod.
    pub fn mod_import_inspect(
        &self,
        path: &Path,
        allow_unmanaged: bool,
    ) -> QmResult<Vec<ArchiveModCandidate>> {
        if !path.exists() {
            return Err(not_found_path(path));
        }
        self.paths()
            .inspect_archive_candidates(path, allow_unmanaged)
            .or_kind(ErrorKind::InvalidInput)
    }

    /// Import in a `ModImport` job (not cancellable); the job output is the imported mod ids.
    /// Refused while the game runs, both before spawning and again under the install lock.
    pub fn mod_import(&self, req: ImportRequest) -> QmResult<JobId> {
        if !req.path.exists() {
            return Err(not_found_path(&req.path));
        }
        self.ensure_not_running()?;
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::ModImport, move |ctx| {
            let _install = svc.lock_install();
            svc.ensure_not_running()?;
            ctx.progress(0.1, "Importing");
            let summary = svc
                .paths()
                .import_mod_from_path_with_options(
                    &req.path,
                    None,
                    req.allow_unmanaged,
                    req.selected_mod_ids,
                    req.conflict_policy.map(|p| p.as_manager_str().to_string()),
                )
                .or_kind(ErrorKind::InvalidInput)?;
            let ids: Vec<String> = summary
                .imported_mods
                .iter()
                .map(|m| m.manifest.id.clone())
                .collect();
            ctx.progress(0.9, "Updating mod index");
            svc.after_mod_import(&ids)?;
            Ok(Some(ids.join(", ")))
        }))
    }

    /// Copy the workspace mods folder into the library in a `WorkspaceSync` job (not
    /// cancellable); the job output is the synced mod ids. Refused while the game runs.
    pub fn workspace_sync(&self) -> QmResult<JobId> {
        let ws = self
            .paths()
            .load_settings()
            .workspace_mods_dir
            .ok_or_else(|| {
                QmError::new(ErrorKind::NotFound, "The workspace mods folder is not set.")
            })?;
        if !ws.is_dir() {
            return Err(not_found_path(&ws));
        }
        self.ensure_not_running()?;
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::WorkspaceSync, move |ctx| {
            let _install = svc.lock_install();
            svc.ensure_not_running()?;
            ctx.progress(0.1, "Syncing workspace mods");
            // Workspace mode links the folders; the library gets copies.
            let synced = if svc.paths().workspace_mode {
                svc.paths().link_workspace_mods(&ws)
            } else {
                svc.paths().sync_workspace_mods(&ws)
            }
            .or_kind(ErrorKind::Io)?;
            let ids: Vec<String> = synced.iter().map(|m| m.manifest.id.clone()).collect();
            ctx.progress(0.9, "Updating mod index");
            svc.after_mod_import(&ids)?;
            Ok(Some(ids.join(", ")))
        }))
    }

    /// Set (`Some`) or remove (`None`) one mod's automatic update choice, which wins over the
    /// global `auto_install_updates`.
    pub fn mod_auto_update_set(&self, mod_id: &str, enabled: Option<bool>) -> QmResult<()> {
        if !is_plain_id(mod_id) {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                format!("'{mod_id}' is not a mod id."),
            ));
        }
        let paths = self.paths();
        let mut s = paths.load_settings();
        match enabled {
            Some(v) => {
                s.auto_update_mods.insert(mod_id.to_string(), v);
            }
            None => {
                s.auto_update_mods.remove(mod_id);
            }
        }
        paths.save_settings(&s).or_kind(ErrorKind::Io)?;
        // Only the settings view changed; nothing derived from the game paths needs a refill.
        self.notify(Scope::Settings);
        Ok(())
    }

    /// Mods `ids` were (re)imported: invalidate the index and restage the active profile when it
    /// uses one of them (a replaced version dir is gone).
    pub(crate) fn after_mod_import(&self, ids: &[String]) -> QmResult<()> {
        self.invalidate(Scope::Mods);
        let uses_imported = self
            .active_profile()
            .is_ok_and(|p| p.enabled_mods.iter().any(|m| ids.contains(m)));
        if uses_imported && self.ensure_not_running().is_ok() {
            let active = self.paths().load_settings().active_profile_id;
            self.stage_profile(&active)?;
            self.after_active_profile_change();
        }
        Ok(())
    }

    /// Remove every installed version and all profile references to the mod.
    /// `Conflict` while an install job runs.
    pub fn mod_uninstall(&self, id: &str) -> QmResult<()> {
        self.ensure_not_running()?;
        self.ensure_no_install()?;
        if !is_plain_id(id) || !self.paths().library_dir.join(id).is_dir() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!("Mod '{id}' is not installed."),
            ));
        }
        if self.installed_mod(id).is_ok_and(|m| m.is_workspace_linked) {
            return Err(QmError::new(
                ErrorKind::Conflict,
                "This mod is a folder in the workspace mods folder. Remove it there.",
            ));
        }
        let was_enabled = self
            .active_profile()
            .is_ok_and(|p| p.enabled_mods.iter().any(|m| m == id));
        {
            // It rewrites every profile: no install job or profile edit may run alongside.
            let _install = self.lock_install();
            let _edit = self.lock_profile_edit();
            self.paths().uninstall_mod(id).or_kind(ErrorKind::Io)?;
        }
        self.invalidate(Scope::Mods);
        let restaged = if was_enabled {
            let active = self.paths().load_settings().active_profile_id;
            self.stage_profile(&active)
        } else {
            Ok(())
        };
        // Profiles were rewritten either way.
        self.after_active_profile_change();
        restaged
    }

    /// Request the `WarmMods` job that fills the mod index.
    pub fn warm_mods(&self) -> JobId {
        self.refresh(JobKind::WarmMods)
    }

    /// One `WarmMods` pass: seed an empty library from the workspace (once per workspace
    /// folder), then index the library.
    pub(crate) fn warm_mods_pass(&self, ctx: &JobCtx) -> QmResult<Option<String>> {
        let gen = self.generations().mods;
        let settings = self.paths().load_settings();
        if let Some(ws) = settings.workspace_mods_dir.as_deref() {
            ctx.progress(0.2, "Checking workspace mods");
            // Once per workspace folder: after that an emptied library stays empty. A failed
            // sync must not leave the index empty: log it and index what is there.
            let done = if self.paths().workspace_mode {
                // The workspace folder is the mod list: its folders are linked on every pass.
                let before = self.paths().linked_workspace_versions();
                let linked = self.paths().link_workspace_mods(ws).map(drop);
                // A folder that came, went or changed its version: the profile's staged links
                // point at the old set until it is staged again.
                if before != self.paths().linked_workspace_versions()
                    && self.ensure_not_running().is_ok()
                {
                    if let Err(e) = self.stage_profile(&settings.active_profile_id) {
                        log::warn!("staging after a workspace change failed: {}", e.message);
                    }
                }
                linked
            } else {
                self.paths().seed_library_from_workspace(ws).map(drop)
            };
            if let Err(e) = done {
                log::warn!("workspace mod sync from {} failed: {e}", ws.display());
            }
        }
        ctx.progress(0.5, "Scanning mod library");
        let mods = self.paths().list_installed_mods();
        let stored = self.with_gens(|g| {
            if g.mods != gen {
                return false;
            }
            self.inner.caches.mods.set(Arc::new(mods));
            true
        });
        if stored {
            self.notify(Scope::Mods);
            self.notify(Scope::LoadOrder);
        }
        // Not stored: the library changed mid-pass and a newer pass is already requested.
        Ok(None)
    }

    /// Latest installed version of `id`, from the index when cached.
    pub(crate) fn installed_mod(&self, id: &str) -> QmResult<InstalledMod> {
        let found = match self.inner.caches.mods.get() {
            Some(mods) => mods.iter().find(|m| m.manifest.id == id).cloned(),
            None => self.paths().get_mod_version(id, None),
        };
        found.ok_or_else(|| {
            QmError::new(ErrorKind::NotFound, format!("Mod '{id}' is not installed."))
        })
    }

    pub(crate) fn installed_mods(&self) -> Arc<Vec<InstalledMod>> {
        self.inner
            .caches
            .mods
            .get()
            .unwrap_or_else(|| Arc::new(self.paths().list_installed_mods()))
    }

    fn profile_settings_path(&self) -> PathBuf {
        let active = self.paths().load_settings().active_profile_id;
        self.paths().profiles_dir.join(active).join(SETTINGS_FILE)
    }

    /// Active profile settings, falling back to the live save folder copy. A file that exists
    /// but cannot be parsed is an error, so writers never overwrite other mods' values.
    fn load_mod_settings(&self) -> QmResult<ModSettingsStore> {
        // Options changed in the game since are in the save folder's copy (issue #2).
        let active = self.paths().load_settings().active_profile_id;
        self.paths().capture_live_mod_settings(&active);
        let path = self.profile_settings_path();
        let source = if path.is_file() {
            Some(path)
        } else {
            self.paths()
                .load_settings()
                .save_dir_path
                .map(|d| d.join(SETTINGS_FILE))
                .filter(|p| p.is_file())
        };
        match source {
            None => Ok(ModSettingsStore::default()),
            Some(p) => ModSettingsStore::from_path(&p).map_err(|e| {
                QmError::new(
                    ErrorKind::Io,
                    "Mod settings file could not be read; it was not changed.",
                )
                .with_details(format!("{}: {e}", p.display()))
            }),
        }
    }

    fn save_mod_settings(&self, store: &ModSettingsStore) -> QmResult<()> {
        store
            .save_to_path(&self.profile_settings_path())
            .or_kind(ErrorKind::Io)?;
        if let Some(dir) = self.paths().load_settings().save_dir_path {
            if let Err(e) = store.save_to_path(&dir.join(SETTINGS_FILE)) {
                log::warn!("mirroring mod settings to the save folder failed: {e}");
            }
        }
        Ok(())
    }
}

pub(crate) fn is_plain_id(id: &str) -> bool {
    !id.is_empty() && id != "." && id != ".." && !id.contains(['/', '\\', ':'])
}

fn not_found_path(path: &Path) -> QmError {
    QmError::new(
        ErrorKind::NotFound,
        format!("Path does not exist: {}", path.display()),
    )
}
