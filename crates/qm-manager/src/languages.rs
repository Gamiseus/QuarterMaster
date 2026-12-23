//! The language packs of the launcher and the game (`qm_core::language` says what a pack is).
//!
//! The packs in `Quartermaster/languages/` are not in the program. Each is a zip on this version's
//! release, and the program knows its name, size and SHA-256 (`OFFERED`, build.rs), so nothing else
//! is taken from there. A pack a player downloaded or added from a file is kept in
//! `<data>/languages/<code>/`.
//!
//! One setting (`LauncherSettings::language`) is for the launcher and the game, whatever the
//! profile. English is not a pack: it is what shows for any text without a translation.
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use qm_core::language::{self, Pack, PackMeta, STAGED_DIR};
use qm_schema::ParsedVersion;
use serde::{Deserialize, Serialize};

use crate::library::{copy_directory_clean, extract_zip_safely};
use crate::storage::{LauncherSettings, QuarterMasterPaths};

include!(concat!(env!("OUT_DIR"), "/languages_gen.rs"));

/// The example pack; used by `check_pack` only, which the launcher does not call.
static EXAMPLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/language_example.zip"));

/// A language the player can pick.
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageInfo {
    pub code: String,
    /// In the language itself.
    pub name: String,
    pub english_name: String,
    pub version: String,
    pub authors: Vec<String>,
    /// The pack's own line for the player.
    pub note: String,
    /// On this computer. One that isn't has to be downloaded before it can be used.
    pub installed: bool,
    /// The size of its download in bytes; 0 when the release has none (added from a file only).
    pub download: u32,
    /// The download is newer than the pack installed.
    pub update: bool,
}

struct Found {
    meta: PackMeta,
    dir: PathBuf,
}

/// A language pack on this version's release.
pub struct Offer {
    pub meta: PackMeta,
    pub size: u32,
    pub sha256: &'static str,
}

/// The packs on this version's release, by code.
pub fn offered() -> &'static [Offer] {
    static LIST: OnceLock<Vec<Offer>> = OnceLock::new();
    LIST.get_or_init(|| {
        OFFERED
            .iter()
            .filter_map(|&(meta, size, sha256)| {
                Some(Offer {
                    meta: language::read_meta(meta).ok()?,
                    size,
                    sha256,
                })
            })
            .collect()
    })
}

/// The name of a pack's zip on the release.
pub fn download_name(code: &str) -> String {
    format!("QuarterMaster_{}_language_{code}.zip", qm_core::QM_VERSION)
}

fn example_text(name: &str) -> Option<String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(EXAMPLE)).ok()?;
    let mut text = String::new();
    std::io::Read::read_to_string(&mut zip.by_name(name).ok()?, &mut text).ok()?;
    Some(text)
}

/// Whether version `a` is newer than `b`; one that can't be read is oldest.
fn newer(a: &str, b: &str) -> bool {
    match (ParsedVersion::parse(a), ParsedVersion::parse(b)) {
        (Ok(a), Ok(b)) => a > b,
        (a, b) => a.is_ok() && b.is_err(),
    }
}

/// The language of `have` nearest to the wanted ones, in their order: the same code, then the
/// same script ("zh-CN" reads zh-Hans, "zh-TW" zh-Hant), then the same language. None: English.
pub fn nearest(wanted: &[String], have: &[&str]) -> Option<String> {
    for w in wanted {
        let w = w.to_ascii_lowercase();
        let base = w.split('-').next().unwrap_or_default();
        // A player of English Windows wants English, whatever comes after it in the list.
        if base == "en" {
            return None;
        }
        let script = match w.as_str() {
            "zh-tw" | "zh-hk" | "zh-mo" => "zh-hant",
            _ if w.starts_with("zh-hant") => "zh-hant",
            _ if base == "zh" => "zh-hans",
            _ => "",
        };
        let same_language = |h: &str| h.split('-').next() == Some(base);
        let hit = have
            .iter()
            .find(|h| h.eq_ignore_ascii_case(&w))
            .or_else(|| have.iter().find(|h| h.eq_ignore_ascii_case(script)))
            .or_else(|| have.iter().find(|h| h.eq_ignore_ascii_case(base)))
            .or_else(|| have.iter().find(|h| same_language(&h.to_ascii_lowercase())));
        if let Some(h) = hit {
            return Some((*h).to_string());
        }
    }
    None
}

/// The languages Windows shows its own texts in, first choice first.
#[cfg(windows)]
fn windows_languages() -> Vec<String> {
    use windows::core::PWSTR;
    use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
    let (mut count, mut size) = (0u32, 0u32);
    // SAFETY: the first call only asks for the size, the second gets a buffer of that size.
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut size).is_err() {
            return Vec::new();
        }
        let mut buf = vec![0u16; size as usize];
        let list = Some(PWSTR(buf.as_mut_ptr()));
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, list, &mut size).is_err() {
            return Vec::new();
        }
        buf.split(|c| *c == 0)
            .filter(|s| !s.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}

#[cfg(not(windows))]
fn windows_languages() -> Vec<String> {
    Vec::new()
}

impl QuarterMasterPaths {
    fn languages_dir(&self) -> PathBuf {
        self.root_dir.join("languages")
    }

    /// The packs on this computer.
    fn found_languages(&self) -> Vec<Found> {
        let mut out = Vec::new();
        let added = fs::read_dir(self.languages_dir()).into_iter().flatten();
        for dir in added.filter_map(|e| e.ok().map(|e| e.path())) {
            let meta = fs::read_to_string(dir.join("language.json"))
                .ok()
                .and_then(|t| language::read_meta(&t).ok())
                // Its folder is named by its code: a half-made copy is not.
                .filter(|m| dir.file_name().is_some_and(|n| n == m.code.as_str()));
            if let Some(meta) = meta {
                out.push(Found { meta, dir });
            }
        }
        out.sort_by(|a, b| a.meta.code.cmp(&b.meta.code));
        out
    }

    /// The languages to pick from, on this computer or to download; English is not in the list.
    pub fn list_languages(&self) -> Vec<LanguageInfo> {
        let info = |m: &PackMeta| LanguageInfo {
            code: m.code.clone(),
            name: m.name.clone(),
            english_name: m.english_name.clone(),
            version: m.version.clone(),
            authors: m.authors.clone(),
            note: m.note.clone(),
            ..LanguageInfo::default()
        };
        let mut out: Vec<LanguageInfo> = self
            .found_languages()
            .iter()
            .map(|f| LanguageInfo {
                installed: true,
                ..info(&f.meta)
            })
            .collect();
        for o in offered() {
            match out.iter_mut().find(|l| l.code == o.meta.code) {
                Some(l) => {
                    l.download = o.size;
                    l.update = newer(&o.meta.version, &l.version);
                }
                None => out.push(LanguageInfo {
                    download: o.size,
                    ..info(&o.meta)
                }),
            }
        }
        out.sort_by(|a, b| a.code.cmp(&b.code));
        out
    }

    /// The language the player wants (the setting, or Windows' own when it is empty) when its pack
    /// can be downloaded and isn't on this computer.
    pub fn language_missing(&self, settings: &LauncherSettings) -> Option<String> {
        let list = self.list_languages();
        let have: Vec<&str> = list.iter().map(|l| l.code.as_str()).collect();
        let code = self.pick_language(settings, &have)?;
        list.iter()
            .any(|l| l.code == code && !l.installed)
            .then_some(code)
    }

    fn pick_language(&self, settings: &LauncherSettings, have: &[&str]) -> Option<String> {
        if !settings.language.is_empty() {
            return nearest(std::slice::from_ref(&settings.language), have);
        }
        // Paths given in code (tests) don't depend on the machine they run on.
        if self.isolated {
            return None;
        }
        nearest(&windows_languages(), have)
    }

    /// The language the settings give: a code, or None for English. An empty setting follows
    /// Windows; a language whose pack isn't on this computer is English.
    pub fn language_in_use(&self, settings: &LauncherSettings) -> Option<String> {
        let found = self.found_languages();
        let have: Vec<&str> = found.iter().map(|f| f.meta.code.as_str()).collect();
        self.pick_language(settings, &have)
    }

    /// The launcher's texts in `code`, as JSON; None when its pack has none.
    pub fn launcher_texts(&self, code: &str) -> Option<String> {
        let found = self.found_languages();
        let f = found.iter().find(|f| f.meta.code == code)?;
        let text = fs::read_to_string(f.dir.join("launcher.json")).ok()?;
        language::check_launcher(&text).ok()?;
        Some(text)
    }

    /// Puts the pack for `code` into `<mods_dir>/qm/language/` for the next run, checked as the
    /// game will check it. Whatever was there goes first, also when `code` is None.
    pub fn stage_language(&self, mods_dir: &Path, code: Option<&str>) -> Result<(), String> {
        let dest = mods_dir.join("qm").join(STAGED_DIR);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        let Some(code) = code else {
            return Ok(());
        };
        let staged = self.write_language(code, &dest);
        if staged.is_err() {
            let _ = fs::remove_dir_all(&dest);
        }
        staged
    }

    fn write_language(&self, code: &str, dest: &Path) -> Result<(), String> {
        let found = self.found_languages();
        let f = found
            .iter()
            .find(|f| f.meta.code == code)
            .ok_or_else(|| format!("There is no language pack for {code}."))?;
        // Checked where it lies first: a link in it is refused, not followed.
        Pack::load(&f.dir)?;
        copy_directory_clean(&f.dir, dest)?;
        Pack::load(dest).map(|_| ())
    }

    /// Adds the pack for `code` from its download, which must be the one this version was made with.
    pub fn add_downloaded_language(&self, code: &str, zip: &[u8]) -> Result<LanguageInfo, String> {
        let offer = offered()
            .iter()
            .find(|o| o.meta.code == code)
            .ok_or_else(|| format!("There is no language pack for {code} to download."))?;
        if zip.len() as u64 != u64::from(offer.size) || qm_schema::sha256_hex(zip) != offer.sha256 {
            return Err("The language pack that was downloaded is not the one made for this version of QuarterMaster, so it was not installed.".to_string());
        }
        let temp = tempfile::Builder::new()
            .prefix("language-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let file = temp.path().join("pack.zip");
        fs::write(&file, zip).map_err(|e| format!("{}: {e}", file.display()))?;
        self.add_language(&file).map(|(info, _)| info)
    }

    /// Adds the language pack at `source`, a zip or a folder, in place of one added before for
    /// its language. Returns what it is and the entries that will be left out.
    pub fn add_language(&self, source: &Path) -> Result<(LanguageInfo, Vec<String>), String> {
        let temp = tempfile::Builder::new()
            .prefix("language-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        let root = if source.is_dir() {
            source.to_path_buf()
        } else {
            extract_zip_safely(source, temp.path())?;
            only_folder(temp.path())
        };
        let pack = Pack::load(&root)?;
        let dir = self.languages_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        // Made beside the old one and checked, then put in its place.
        let new = dir.join(format!(".new-{}", pack.meta.code));
        let _ = fs::remove_dir_all(&new);
        copy_directory_clean(&root, &new)?;
        if let Err(e) = Pack::load(&new) {
            let _ = fs::remove_dir_all(&new);
            return Err(e);
        }
        let dest = dir.join(&pack.meta.code);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        }
        fs::rename(&new, &dest).map_err(|e| format!("{}: {e}", dest.display()))?;
        let info = self
            .list_languages()
            .into_iter()
            .find(|l| l.code == pack.meta.code)
            .ok_or("The language pack was not kept.")?;
        Ok((info, pack.left_out))
    }

    /// Removes the pack for `code` from this computer.
    pub fn remove_language(&self, code: &str) -> Result<(), String> {
        if !language::is_language_code(code) {
            return Err(format!("{code:?} is not a language code."));
        }
        let dir = self.languages_dir().join(code);
        if !dir.is_dir() {
            return Err(format!(
                "There is no language pack for {code} on this computer."
            ));
        }
        fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))
    }

    /// Files in the save folder that the game loads in place of its own.
    pub fn save_folder_overrides(&self, settings: &LauncherSettings) -> Vec<String> {
        settings
            .save_dir_path
            .as_deref()
            .map(language::overrides)
            .unwrap_or_default()
    }

    /// Moves those files to `<data>/backups/save-folder-files-<time>/`, and returns that folder.
    pub fn move_save_folder_overrides(
        &self,
        settings: &LauncherSettings,
    ) -> Result<PathBuf, String> {
        let dir = settings
            .save_dir_path
            .as_deref()
            .ok_or("The game's save folder is not known.")?;
        let files = language::overrides(dir);
        let stamp = qm_core::time::LocalTime::now().strftime("%Y%m%d-%H%M%S");
        let to = self.backups_dir.join(format!("save-folder-files-{stamp}"));
        for rel in &files {
            let (from, dest) = (dir.join(rel), to.join(rel));
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            // Copied, then deleted: the two folders can be on different drives.
            fs::copy(&from, &dest).map_err(|e| format!("{rel} could not be copied: {e}"))?;
            fs::remove_file(&from).map_err(|e| format!("{rel} could not be removed: {e}"))?;
        }
        Ok(to)
    }
}

/// What `qm language check` says about a pack.
#[derive(Debug, Clone, Default)]
pub struct PackCheck {
    pub meta: PackMeta,
    pub game_texts: usize,
    pub launcher_texts: usize,
    pub fonts: usize,
    pub left_out: Vec<String>,
    /// The texts of the example pack this one lacks, and how many the example has.
    pub game_missing: Vec<String>,
    pub game_total: usize,
    /// Launcher texts still in English, as (key, English).
    pub launcher_missing: Vec<(String, String)>,
    pub launcher_total: usize,
    /// The same for QuarterMaster's own messages, the `qm.` keys.
    pub messages_missing: usize,
    pub messages_total: usize,
}

/// Checks the pack at `source`, a zip or a folder, and compares it with the example pack.
pub fn check_pack(source: &Path) -> Result<PackCheck, String> {
    let temp = tempfile::tempdir().map_err(|e| e.to_string())?;
    let root = if source.is_dir() {
        source.to_path_buf()
    } else {
        extract_zip_safely(source, temp.path())?;
        only_folder(temp.path())
    };
    let pack = Pack::load(&root)?;
    let map = |text: Option<String>| -> serde_json::Map<String, serde_json::Value> {
        text.and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    };
    let has: std::collections::BTreeSet<&str> = pack.game.iter().map(|e| e.en.as_str()).collect();
    let game: Vec<String> = map(example_text("game.json"))
        .into_iter()
        .map(|(k, _)| k)
        .collect();
    let english = map(example_text("launcher.json"));
    let launcher = map(fs::read_to_string(root.join("launcher.json")).ok());
    let blank = |v: &serde_json::Value| match v {
        serde_json::Value::Object(forms) => forms.values().all(|f| f.as_str() == Some("")),
        v => v.as_str() == Some(""),
    };
    // A copy of the example starts as English: what was not touched is not translated.
    let translated = |k: &String| {
        launcher
            .get(k)
            .is_some_and(|v| !blank(v) && english.get(k) != Some(v))
    };
    let (messages, texts): (Vec<_>, Vec<_>) =
        english.iter().partition(|(k, _)| k.starts_with("qm."));
    Ok(PackCheck {
        game_texts: pack.game.len(),
        launcher_texts: launcher.keys().filter(|k| translated(k)).count(),
        fonts: pack.fonts.len(),
        game_total: game.len(),
        game_missing: game
            .into_iter()
            .filter(|k| !has.contains(k.as_str()))
            .collect(),
        launcher_total: texts.len(),
        launcher_missing: texts
            .into_iter()
            .filter(|(k, _)| !translated(k))
            .map(|(k, v)| {
                let text = v.as_str().or_else(|| v["other"].as_str());
                (k.clone(), text.unwrap_or_default().to_string())
            })
            .collect(),
        messages_total: messages.len(),
        messages_missing: messages.iter().filter(|(k, _)| !translated(k)).count(),
        meta: pack.meta,
        left_out: pack.left_out,
    })
}

/// Writes the zip of every pack in `languages` (the repository's folder) to `out`, for the release.
/// Fails when one is not what this build expects: the launcher would refuse it.
pub fn pack_for_release(languages: &Path, out: &Path) -> Result<Vec<PathBuf>, String> {
    let mut made = Vec::new();
    for offer in offered() {
        let code = &offer.meta.code;
        let zip = crate::pack_zip::zip_pack(&languages.join(code))?;
        if qm_schema::sha256_hex(&zip) != offer.sha256 {
            return Err(format!(
                "languages/{code} changed since this program was built. Build it again first."
            ));
        }
        let to = out.join(download_name(code));
        fs::write(&to, zip).map_err(|e| format!("{}: {e}", to.display()))?;
        made.push(to);
    }
    Ok(made)
}

/// The folder a zip's files are in: the only one at its root, else the root.
fn only_folder(root: &Path) -> PathBuf {
    let entries: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    match entries.as_slice() {
        [one] if one.is_dir() => one.clone(),
        _ => root.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths() -> (tempfile::TempDir, QuarterMasterPaths) {
        let dir = tempfile::tempdir().unwrap();
        let paths = QuarterMasterPaths::resolve(Some(&dir.path().join("data")));
        (dir, paths)
    }

    fn write_pack(dir: &Path, code: &str, version: &str, extra: &[(&str, &str)]) {
        fs::create_dir_all(dir).unwrap();
        let meta =
            format!(r#"{{"format":1,"code":"{code}","name":"Test {code}","version":"{version}"}}"#);
        fs::write(dir.join("language.json"), meta).unwrap();
        for (name, text) in extra {
            let p = dir.join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
    }

    fn zip_of(dir: &Path, prefix: &str, to: &Path) {
        let mut z = zip::ZipWriter::new(fs::File::create(to).unwrap());
        for e in walkdir::WalkDir::new(dir)
            .into_iter()
            .filter_map(Result::ok)
        {
            if e.file_type().is_file() {
                let rel = e
                    .path()
                    .strip_prefix(dir)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                z.start_file(
                    format!("{prefix}{rel}"),
                    zip::write::SimpleFileOptions::default(),
                )
                .unwrap();
                std::io::Write::write_all(&mut z, &fs::read(e.path()).unwrap()).unwrap();
            }
        }
        z.finish().unwrap();
    }

    #[test]
    fn the_nearest_language() {
        let have = ["de", "pt-BR", "zh-Hans"];
        let pick = |w: &[&str]| {
            let w: Vec<String> = w.iter().map(|s| s.to_string()).collect();
            nearest(&w, &have)
        };
        assert_eq!(pick(&["zh-CN"]).as_deref(), Some("zh-Hans"));
        assert_eq!(pick(&["zh-Hans-CN"]).as_deref(), Some("zh-Hans"));
        assert_eq!(pick(&["zh-TW"]).as_deref(), Some("zh-Hans"));
        assert_eq!(pick(&["de-AT"]).as_deref(), Some("de"));
        assert_eq!(pick(&["pt-PT"]).as_deref(), Some("pt-BR"));
        assert_eq!(pick(&["fr-FR", "de-DE"]).as_deref(), Some("de"));
        assert_eq!(pick(&["fr-FR"]), None);
        assert_eq!(pick(&["en-US", "de-DE"]), None);
        assert_eq!(pick(&["en"]), None);
        assert_eq!(
            nearest(&["zh-TW".into()], &["zh-Hans", "zh-Hant"]).as_deref(),
            Some("zh-Hant")
        );
    }

    fn repository() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../languages")
    }

    /// The download of every language is what the program expects, is installed, and works.
    #[test]
    fn offered_languages_are_downloaded_and_staged() {
        let (dir, paths) = paths();
        let made = pack_for_release(&repository(), dir.path()).unwrap();
        assert_eq!(made.len(), offered().len());
        assert!(offered().iter().any(|o| o.meta.code == "zh-Hans"));
        let mods = paths.root_dir.join("Mods");
        for (o, zip) in offered().iter().zip(&made) {
            let code = o.meta.code.as_str();
            let before = paths
                .list_languages()
                .into_iter()
                .find(|l| l.code == code)
                .unwrap();
            assert!(!before.installed && before.download == o.size && !before.name.is_empty());
            assert!(
                paths.stage_language(&mods, Some(code)).is_err(),
                "not here yet"
            );
            assert_eq!(
                zip.file_name().unwrap().to_string_lossy(),
                download_name(code)
            );

            let info = paths
                .add_downloaded_language(code, &fs::read(zip).unwrap())
                .unwrap();
            assert!(info.installed && !info.update && info.code == code);
            paths.stage_language(&mods, Some(code)).unwrap();
            assert_eq!(
                Pack::load(&mods.join("qm/language")).unwrap().meta.code,
                code
            );
        }
        // English takes the last one away.
        paths.stage_language(&mods, None).unwrap();
        assert!(!mods.join("qm/language").exists());
        assert!(paths.stage_language(&mods, Some("xx")).is_err());
    }

    /// Anything but the very pack this version was made with is refused, also a good one.
    #[test]
    fn a_download_that_is_not_ours_is_refused() {
        let (dir, paths) = paths();
        let src = dir.path().join("src");
        write_pack(
            &src,
            "zh-Hans",
            "99.0.0",
            &[("game.json", r#"{"OPTIONS":"x"}"#)],
        );
        let good = crate::pack_zip::zip_pack(&repository().join("zh-Hans")).unwrap();
        let mut changed = good.clone();
        let last = changed.len() - 1;
        changed[last] ^= 1;
        for bytes in [
            crate::pack_zip::zip_pack(&src).unwrap(),
            changed,
            good[..good.len() / 2].to_vec(),
            b"<html>".to_vec(),
            Vec::new(),
        ] {
            assert!(paths
                .add_downloaded_language("zh-Hans", &bytes)
                .unwrap_err()
                .contains("was not installed"));
        }
        assert!(paths.add_downloaded_language("xx", &good).is_err());
        assert!(!paths.languages_dir().join("zh-Hans").exists());
    }

    #[test]
    fn a_language_wanted_but_not_here_is_missing() {
        let (dir, paths) = paths();
        let set = |code: &str| LauncherSettings {
            language: code.into(),
            ..LauncherSettings::default()
        };
        assert_eq!(
            paths.language_missing(&set("zh-CN")).as_deref(),
            Some("zh-Hans")
        );
        assert_eq!(paths.language_in_use(&set("zh-CN")), None);
        for none in ["", "en", "fr"] {
            assert_eq!(paths.language_missing(&set(none)), None, "{none}");
        }
        let src = dir.path().join("src");
        write_pack(&src, "zh-Hans", "0.0.1", &[]);
        paths.add_language(&src).unwrap();
        assert_eq!(paths.language_missing(&set("zh-CN")), None);
        assert_eq!(
            paths.language_in_use(&set("zh-CN")).as_deref(),
            Some("zh-Hans")
        );
    }

    #[test]
    fn the_setting_picks_the_language() {
        let (dir, paths) = paths();
        let src = dir.path().join("src");
        write_pack(&src, "zh-Hans", "1.0.0", &[]);
        paths.add_language(&src).unwrap();
        let of = |code: &str| {
            paths.language_in_use(&LauncherSettings {
                language: code.into(),
                ..LauncherSettings::default()
            })
        };
        assert_eq!(of(""), None, "test paths don't follow the machine");
        assert_eq!(of("en"), None);
        assert_eq!(of("zh-Hans").as_deref(), Some("zh-Hans"));
        assert_eq!(of("fr"), None, "no pack: English");
    }

    #[test]
    fn a_pack_is_added_from_a_zip_or_a_folder_and_removed() {
        let (dir, paths) = paths();
        let src = dir.path().join("src");
        write_pack(
            &src,
            "de",
            "1.0.0",
            &[
                ("game.json", r#"{"OPTIONS":"OPTIONEN","{1#} x":"nichts"}"#),
                ("launcher.json", r#"{"common.ok":"Gut"}"#),
            ],
        );
        for prefix in ["", "de-main/"] {
            let zip = dir.path().join("de.zip");
            zip_of(&src, prefix, &zip);
            let (info, left_out) = paths.add_language(&zip).unwrap();
            assert_eq!(
                (info.code.as_str(), info.installed, info.download),
                ("de", true, 0)
            );
            assert_eq!(left_out.len(), 1);
        }
        assert!(paths.launcher_texts("de").unwrap().contains("Gut"));
        assert_eq!(paths.launcher_texts("fr"), None);

        write_pack(&src, "de", "1.1.0", &[]);
        assert_eq!(paths.add_language(&src).unwrap().0.version, "1.1.0");
        assert_eq!(
            paths
                .list_languages()
                .iter()
                .filter(|l| l.code == "de")
                .count(),
            1
        );
        paths.remove_language("de").unwrap();
        assert!(!paths.list_languages().iter().any(|l| l.code == "de"));
        assert!(paths.remove_language("de").is_err());
        assert!(paths.remove_language("../profiles").is_err());
    }

    /// The pack on the computer counts, whatever its version; an older one says there is a newer.
    #[test]
    fn an_older_pack_has_an_update() {
        let (dir, paths) = paths();
        let src = dir.path().join("src");
        let chinese = |p: &QuarterMasterPaths| {
            p.list_languages()
                .into_iter()
                .find(|l| l.code == "zh-Hans")
                .unwrap()
        };
        for (version, update) in [("0.0.1", true), ("99.0.0", false)] {
            write_pack(&src, "zh-Hans", version, &[]);
            paths.add_language(&src).unwrap();
            let l = chinese(&paths);
            assert_eq!(
                (l.installed, l.version.as_str(), l.update),
                (true, version, update)
            );
        }
        paths.remove_language("zh-Hans").unwrap();
        assert!(!chinese(&paths).installed);
    }

    /// A mod is no language, and neither is a language with something else in it.
    #[test]
    fn only_a_pack_can_be_added() {
        let (dir, paths) = paths();
        let src = dir.path().join("src");
        for (name, text) in [
            ("mod.json", "{}"),
            ("qm.toml", ""),
            ("script.lua", ""),
            ("assets/ui/x.png", ""),
        ] {
            let _ = fs::remove_dir_all(&src);
            write_pack(&src, "de", "1.0.0", &[(name, text)]);
            let zip = dir.path().join("x.zip");
            zip_of(&src, "", &zip);
            for source in [&src, &zip] {
                let err = paths.add_language(source).unwrap_err();
                assert!(err.contains("holds only texts and fonts"), "{name}: {err}");
            }
        }
        assert!(!paths.languages_dir().join("de").exists());
        // Put there by hand, it is refused when the game is to use it.
        write_pack(
            &paths.languages_dir().join("de"),
            "de",
            "1.0.0",
            &[("run.lua", "x")],
        );
        let mods = paths.root_dir.join("Mods");
        assert!(paths.stage_language(&mods, Some("de")).is_err());
        assert!(!mods.join("qm/language").exists());
    }

    #[test]
    fn a_pack_is_compared_with_the_example() {
        let (dir, _) = paths();
        let src = dir.path().join("src");
        write_pack(
            &src,
            "de",
            "1.0.0",
            &[
                ("game.json", r#"{"Options":"Optionen","{1#} x":"nichts"}"#),
                (
                    "launcher.json",
                    r#"{"common.cancel":"Abbrechen","common.close":"","common.clone":"Clone",
                        "app.synced":{"one":"","other":""}}"#,
                ),
            ],
        );
        let c = check_pack(&src).unwrap();
        assert_eq!(
            (c.game_texts, c.launcher_texts, c.left_out.len()),
            (1, 1, 1)
        );
        assert!(c.game_total > 1000 && c.game_missing.len() == c.game_total - 1);
        // Left out, blank and still the English of the example: none is translated.
        assert_eq!(c.launcher_missing.len(), c.launcher_total - 1);
        for (key, english) in [
            ("common.close", "Close"),
            ("common.clone", "Clone"),
            ("app.synced", "Synced {count} workspace mods."),
        ] {
            assert!(
                c.launcher_missing
                    .contains(&(key.to_string(), english.to_string())),
                "{key}"
            );
        }
        assert!(c.messages_total > 1000 && c.messages_missing == c.messages_total);
    }

    #[test]
    fn files_over_the_games_are_moved_away() {
        let (dir, paths) = paths();
        let save = dir.path().join("mnb");
        for f in [
            "saveMNB3.lua",
            "includes/localisation.lua",
            "includes/cn.lua",
            "fonts/cn.ttf",
            "Mods/x.lua",
        ] {
            let p = save.join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, f).unwrap();
        }
        let settings = LauncherSettings {
            save_dir_path: Some(save.clone()),
            ..LauncherSettings::default()
        };
        assert_eq!(paths.save_folder_overrides(&settings).len(), 3);
        let to = paths.move_save_folder_overrides(&settings).unwrap();
        assert!(paths.save_folder_overrides(&settings).is_empty());
        assert_eq!(
            fs::read_to_string(to.join("includes/cn.lua")).unwrap(),
            "includes/cn.lua"
        );
        assert!(save.join("saveMNB3.lua").is_file() && save.join("Mods/x.lua").is_file());
    }
}
