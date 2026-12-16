//! App info, settings, onboarding and reveal.
use crate::cache::Loadable;
use crate::dto::{AppInfo, GameInfo, RevealKind, SettingsPatch, SettingsView};
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::events::Scope;
use crate::service::Service;
use qm_manager::storage::DetectedPaths;
use qm_manager::LauncherSettings;
use std::path::{Path, PathBuf};

const MAX_BACKUPS: std::ops::RangeInclusive<u32> = 1..=100;
const THEMES: [&str; 8] = [
    "system", "dark", "light", "graphite", "black", "midnight", "paper", "desert",
];
const COLOR_VISIONS: [&str; 5] = ["standard", "deutan", "protan", "tritan", "mono"];

impl Service {
    pub fn app_info(&self) -> AppInfo {
        let game = match self.inner.caches.vanilla.get() {
            None => Loadable::Loading,
            Some(v) => Loadable::Ready(v.info.as_ref().map(|i| GameInfo {
                version: i.game_version.clone(),
                exe_sha256: i.exe_sha256.clone(),
                lua_file_count: u32::try_from(i.lua_file_count).unwrap_or(u32::MAX),
            })),
        };
        AppInfo {
            version: qm_core::QM_VERSION.to_string(),
            data_dir: self.paths().root_dir.clone(),
            is_portable: self.paths().is_portable,
            game,
        }
    }

    pub fn settings_get(&self) -> SettingsView {
        self.settings_view(&self.paths().load_settings())
    }

    pub fn settings_update(&self, patch: SettingsPatch) -> QmResult<SettingsView> {
        self.apply_settings(patch, false)
    }

    /// The game, the save folder and, when none is set, where a workspace mods folder would go.
    pub fn paths_auto_detect(&self) -> DetectedPaths {
        let mut found = self.paths().auto_detect_all_paths();
        found.workspace_mods_dir = self
            .paths()
            .load_settings()
            .workspace_mods_dir
            .or_else(|| Some(self.default_workspace_dir()));
        found
    }

    /// `mod-workspace` beside the program when the data is kept there, otherwise in the data
    /// folder. Only a suggestion: the folder is made when it is saved.
    pub fn default_workspace_dir(&self) -> PathBuf {
        let paths = self.paths();
        let base = if paths.is_portable {
            paths.root_dir.parent().unwrap_or(&paths.root_dir)
        } else {
            &paths.root_dir
        };
        base.join("mod-workspace")
    }

    /// Apply the onboarding answers, mark onboarding done and warm the caches.
    pub fn onboarding_complete(&self, patch: SettingsPatch) -> QmResult<SettingsView> {
        let view = self.apply_settings(patch, true)?;
        self.warm_mods();
        Ok(view)
    }

    /// One of a fixed set of folders, for the shell to open.
    pub fn reveal_path(&self, kind: RevealKind) -> QmResult<PathBuf> {
        let paths = self.paths();
        let settings = paths.load_settings();
        let (path, owned) = match kind {
            RevealKind::Logs => (paths.logs_dir.clone(), true),
            RevealKind::Library => (paths.library_dir.clone(), true),
            RevealKind::DataDir => (paths.root_dir.clone(), true),
            RevealKind::Diagnostics => (paths.cache_dir.join("diagnostics"), true),
            RevealKind::Backups => (paths.backups_dir.clone(), true),
            RevealKind::Workspace => (
                settings
                    .workspace_mods_dir
                    .clone()
                    .ok_or_else(|| not_set("The workspace mods folder"))?,
                false,
            ),
            RevealKind::ProfileDir => (paths.profiles_dir.join(&settings.active_profile_id), true),
            RevealKind::GameDir => (
                settings
                    .game_exe_path
                    .as_deref()
                    .and_then(Path::parent)
                    .map(Path::to_path_buf)
                    .ok_or_else(|| not_set("The game folder"))?,
                false,
            ),
            RevealKind::SaveDir => (
                settings
                    .save_dir_path
                    .ok_or_else(|| not_set("The save folder"))?,
                false,
            ),
        };
        if owned {
            std::fs::create_dir_all(&path).or_kind(ErrorKind::Io)?;
        }
        if !path.is_dir() {
            return Err(QmError::new(
                ErrorKind::NotFound,
                format!("Folder not found: {}", path.display()),
            ));
        }
        Ok(path)
    }

    fn apply_settings(
        &self,
        patch: SettingsPatch,
        complete_onboarding: bool,
    ) -> QmResult<SettingsView> {
        let mut s = self.paths().load_settings();
        validate(&patch)?;
        if self.paths().workspace_mode
            && (patch.clear_workspace_mods_dir == Some(true) || patch.workspace_mods_dir.is_some())
        {
            return Err(QmError::new(
                ErrorKind::Conflict,
                "Switch back to the library mods before changing the workspace folder.",
            ));
        }
        if let Some(exe) = &patch.game_exe_path {
            if s.game_exe_path.as_ref() != Some(exe) {
                self.ensure_not_running()?;
            }
        }
        let old_save_dir = s.save_dir_path.clone();
        let old_workspace = s.workspace_mods_dir.clone();
        apply(&mut s, patch);
        let save_dir_changed = s.save_dir_path != old_save_dir;
        let workspace_changed = s.workspace_mods_dir != old_workspace;
        if complete_onboarding {
            s.first_run_completed = true;
        }
        self.paths().save_settings(&s).or_kind(ErrorKind::Io)?;
        // Also requests WarmVanilla, which rereads the game path.
        self.invalidate(Scope::Settings);
        if save_dir_changed {
            self.invalidate(Scope::Saves);
        }
        // Onboarding warms the mods itself once it is done.
        if workspace_changed && !complete_onboarding {
            self.warm_mods();
        }
        Ok(self.settings_view(&s))
    }
}

fn validate(p: &SettingsPatch) -> QmResult<()> {
    if let Some(exe) = &p.game_exe_path {
        let named_mnb = exe
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("mnb.exe"));
        if !named_mnb || !exe.is_file() {
            return Err(invalid(format!(
                "Select mnb.exe from the Mud and Blood folder ({} is not it).",
                exe.display()
            )));
        }
    }
    if let Some(d) = &p.save_dir_path {
        if !d.is_dir() {
            return Err(invalid(format!("Save folder not found: {}", d.display())));
        }
    }
    // A workspace folder that is not there yet is made.
    if let Some(d) = &p.workspace_mods_dir {
        if !d.is_absolute() || (d.exists() && !d.is_dir()) {
            return Err(invalid(format!(
                "The workspace mods folder must be a folder: {}",
                d.display()
            )));
        }
        std::fs::create_dir_all(d).map_err(|e| {
            invalid(format!(
                "The workspace mods folder could not be made: {} ({e})",
                d.display()
            ))
        })?;
    }
    if let Some(t) = &p.theme {
        if !THEMES.contains(&t.as_str()) {
            return Err(invalid(format!(
                "Theme must be one of {} (got {t:?}).",
                THEMES.join(", ")
            )));
        }
    }
    if let Some(c) = &p.color_vision {
        if !COLOR_VISIONS.contains(&c.as_str()) {
            return Err(invalid(format!(
                "Colour vision must be standard, deutan, protan, tritan or mono (got {c:?})."
            )));
        }
    }
    if let Some(s) = p.text_scale {
        // 100% to 175% in 12.5% steps (exact in binary floating point).
        let steps = (s - 1.0) / 0.125;
        if !(1.0..=1.75).contains(&s) || steps.fract() != 0.0 {
            return Err(invalid(format!(
                "Text size must be 100% to 175% in 12.5% steps (got {s})."
            )));
        }
    }
    if let Some(l) = &p.language {
        if !valid_language(l) {
            return Err(invalid(format!(
                "Language must be a language code such as de or pt-BR, or empty (got {l:?})."
            )));
        }
    }
    if let Some(n) = p.max_save_backups {
        if !MAX_BACKUPS.contains(&n) {
            return Err(invalid("Keep between 1 and 100 save backups.".to_string()));
        }
    }
    Ok(())
}

fn apply(s: &mut LauncherSettings, p: SettingsPatch) {
    if let Some(v) = p.game_exe_path {
        s.game_exe_path = Some(v);
    }
    if let Some(v) = p.save_dir_path {
        s.save_dir_path = Some(v);
    }
    if p.clear_workspace_mods_dir == Some(true) {
        s.workspace_mods_dir = None;
    } else if let Some(v) = p.workspace_mods_dir {
        s.workspace_mods_dir = Some(v);
    }
    if let Some(v) = p.theme {
        s.theme = v;
    }
    if let Some(v) = p.default_launch_method {
        s.default_launch_method = v;
    }
    if let Some(v) = p.opt_in_prereleases {
        s.opt_in_prereleases = v;
    }
    if let Some(v) = p.auto_backup_saves {
        s.auto_backup_saves = v;
    }
    if let Some(v) = p.max_save_backups {
        s.max_save_backups = v as usize;
    }
    if let Some(v) = p.disable_console_on_launch {
        s.disable_console_on_launch = v;
    }
    if let Some(v) = p.debug_mode {
        s.debug_mode = v;
    }
    if let Some(v) = p.dev_commands {
        s.dev_commands = v;
    }
    if let Some(v) = p.auto_check_updates {
        s.auto_check_updates = v;
    }
    if let Some(v) = p.auto_install_updates {
        s.auto_install_updates = v;
    }
    if let Some(v) = p.keep_old_mod_versions {
        s.keep_old_mod_versions = v;
    }
    if let Some(v) = p.color_vision {
        s.color_vision = v;
    }
    if let Some(v) = p.high_contrast {
        s.high_contrast = v;
    }
    if let Some(v) = p.text_scale {
        s.text_scale = v;
    }
    if let Some(v) = p.language {
        s.language = v;
    }
}

/// Empty (follow Windows), or a language code: 2 or 3 lower-case letters, then up to two
/// subtags of 2 to 4 letters or digits (`de`, `pt-BR`, `zh-Hans`). The same rule as the UI's.
fn valid_language(code: &str) -> bool {
    if code.is_empty() {
        return true;
    }
    let mut parts = code.split('-');
    let first = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    (2..=3).contains(&first.len())
        && first.bytes().all(|b| b.is_ascii_lowercase())
        && rest.len() <= 2
        && rest
            .iter()
            .all(|p| (2..=4).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn invalid(msg: String) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

fn not_set(what: &str) -> QmError {
    QmError::new(ErrorKind::NotFound, format!("{what} is not set."))
}
