//! The languages of the launcher and the game (`qm_manager::languages`), and the files in the save
//! folder that would take the place of the game's own.
use std::path::Path;

use qm_manager::languages::{download_name, offered, LanguageInfo};
use serde::{Deserialize, Serialize};

use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::events::Scope;
use crate::ops::updates::SELF_UPDATE_AGENT;
use crate::service::Service;

/// A language pack that was added from a file.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct LanguageAdded {
    pub language: LanguageInfo,
    /// Texts of the pack that can't be used, and why: for its translator.
    pub left_out: Vec<String>,
}

impl Service {
    /// The languages to pick from besides English.
    pub fn languages_list(&self) -> Vec<LanguageInfo> {
        self.paths().list_languages()
    }

    /// The launcher's texts in `code` as JSON; None when the language has none.
    pub fn language_texts(&self, code: &str) -> Option<String> {
        self.paths().launcher_texts(code)
    }

    /// Adds a language pack from a zip or a folder. A pack with anything but texts and fonts in
    /// it is refused.
    pub fn language_add(&self, path: &Path) -> QmResult<LanguageAdded> {
        let (language, left_out) = self
            .paths()
            .add_language(path)
            .or_kind(ErrorKind::InvalidInput)?;
        self.notify(Scope::Settings);
        Ok(LanguageAdded { language, left_out })
    }

    /// Downloads the language pack for `code` from this version's release and installs it. Only the
    /// pack this version was made with is taken (`add_downloaded_language`).
    pub fn language_install(&self, code: &str) -> QmResult<LanguageInfo> {
        let size = offered()
            .iter()
            .find(|o| o.meta.code == code)
            .map(|o| u64::from(o.size))
            .ok_or_else(|| {
                QmError::new(
                    ErrorKind::NotFound,
                    format!("There is no language pack for {code} to download."),
                )
            })?;
        let url = self.own_release_url(&format!("v{}", qm_core::QM_VERSION), &download_name(code));
        self.check_download(&url)?;
        // The start and a click can ask for the same one.
        let _one = self.lock_languages();
        let allow = self.net().allow_download.as_ref();
        let zip = qm_manager::community::fetch_capped(&url, SELF_UPDATE_AGENT, allow, size)
            .map_err(|e| {
                QmError::new(
                    ErrorKind::Network,
                    "The language could not be downloaded. Check your internet connection and try again.",
                )
                .with_details(e)
            })?;
        let info = self
            .paths()
            .add_downloaded_language(code, &zip)
            .or_kind(ErrorKind::Integrity)?;
        self.notify(Scope::Settings);
        Ok(info)
    }

    /// At the start: a language the player picked whose pack isn't here (the setup was offline, or
    /// the data came from another computer), and a newer pack for the one in use.
    pub(crate) fn languages_catch_up(&self) {
        let settings = self.paths().load_settings();
        let code = if settings.language.is_empty() {
            None
        } else {
            self.paths().language_missing(&settings)
        };
        let code = code.or_else(|| {
            let used = self.paths().language_in_use(&settings)?;
            let list = self.paths().list_languages();
            (settings.auto_check_updates && list.iter().any(|l| l.code == used && l.update))
                .then_some(used)
        });
        let Some(code) = code else {
            return;
        };
        let svc = self.clone();
        let started = std::thread::Builder::new()
            .name("qm-language".into())
            .spawn(move || match svc.language_install(&code) {
                Ok(l) => log::info!("language {} {} installed", l.code, l.version),
                Err(e) => log::warn!(
                    "language {code}: {} {}",
                    e.message,
                    e.details.unwrap_or_default()
                ),
            });
        if let Err(e) = started {
            log::warn!("the language download could not start: {e}");
        }
    }

    /// The installer's pick (`--language`): keeps it as the setting, then gets its pack. Without
    /// one (offline) the setting stays, and the first start tries again.
    pub fn language_from_setup(&self, code: &str) -> QmResult<()> {
        self.settings_update(crate::dto::SettingsPatch {
            language: Some(code.to_string()),
            ..Default::default()
        })?;
        match self.paths().language_missing(&self.paths().load_settings()) {
            Some(missing) => self.language_install(&missing).map(|_| ()),
            None => Ok(()),
        }
    }

    /// Removes a language pack from this computer.
    pub fn language_remove(&self, code: &str) -> QmResult<()> {
        self.paths()
            .remove_language(code)
            .or_kind(ErrorKind::NotFound)?;
        self.notify(Scope::Settings);
        Ok(())
    }

    /// Moves the files in the save folder that take the place of the game's to a backup folder,
    /// and returns it.
    pub fn save_overrides_move(&self) -> QmResult<String> {
        self.ensure_not_running()?;
        let paths = self.paths();
        let result = paths
            .move_save_folder_overrides(&paths.load_settings())
            .map_err(|e| QmError::new(ErrorKind::Io, e));
        self.invalidate(Scope::Health);
        Ok(result?.display().to_string())
    }
}
