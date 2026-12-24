use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

use qm_core::handshake::{CrashReport, PatchOutcomeStatus};
use qm_core::patch::table::PatchTable;
use qm_schema::{
    sha256_hex, DiagnosticSeverity, ManifestDiagnostic, ModSettingsStore, ParsedVersion,
    ReleaseModEntry, SecurityScanReport,
};

use crate::library::{inspect_mod_directory, validate_safe_relative_path, InstalledMod};
use crate::profiles::ModProfile;
use crate::storage::QuarterMasterPaths;

/// The modpack format this QuarterMaster writes. 2 added `qm_version` and download sources.
pub const PACK_FORMAT: u32 = 2;

/// `qmpack.json`, and what a share code decodes to.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModpackManifest {
    pub schema_version: u32,
    /// The QuarterMaster that made it (format 2); a newer one than this is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qm_version: Option<String>,
    pub name: String,
    pub description: String,
    pub exported_at: String,
    pub mods: Vec<ModpackModEntry>,
    pub mod_priorities: HashMap<String, i32>,
    pub mod_settings: ModSettingsStore,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModpackModEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub priority: i32,
    /// With `download_url`: the release asset's checksum. Otherwise the archive the mod was
    /// installed from, for information.
    pub sha256: Option<String>,
    pub update_keys: Vec<String>,
    /// Format 2: the release asset this version comes from, when the pack carries no files
    /// for the mod. Used only when it is a release of the repository the mod index lists.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_url: Option<String>,
}

/// Refuses a pack or code made by a newer QuarterMaster than this one, before anything else
/// is read from it.
pub fn check_pack_version(pack: &ModpackManifest) -> Result<(), String> {
    let me = env!("CARGO_PKG_VERSION");
    if let Some(v) = pack.qm_version.as_deref() {
        let newer = match (ParsedVersion::parse(v), ParsedVersion::parse(me)) {
            (Ok(theirs), Ok(mine)) => theirs > mine,
            _ => false,
        };
        if newer {
            return Err(format!(
                "This was made with QuarterMaster {v}, newer than this one ({me}). Update QuarterMaster, then try again."
            ));
        }
    }
    if pack.schema_version > PACK_FORMAT {
        return Err(format!(
            "This was made with a newer QuarterMaster than this one ({me}). Update QuarterMaster, then try again."
        ));
    }
    Ok(())
}

/// The longest share code read, and the most its contents may unpack to.
const MAX_CODE_CHARS: usize = 64 * 1024;
const MAX_CODE_BYTES: u64 = 1024 * 1024;

/// A `QM2-` code's contents: the profile without files or download addresses (those come
/// from the mod index on import), compressed so it can be pasted into a chat.
#[derive(Serialize, Deserialize)]
struct CodeBody {
    qm: String,
    name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    desc: String,
    /// Each mod: id, name, version, and the profile's own priority for it when it has one.
    mods: Vec<(String, String, String, Option<i32>)>,
    #[serde(default)]
    settings: ModSettingsStore,
}

/// A share code for `pack`: `QM2-` and the compressed contents, in Base64URL.
pub fn encode_profile_code(pack: &ModpackManifest) -> Result<String, String> {
    let body = CodeBody {
        qm: env!("CARGO_PKG_VERSION").to_string(),
        name: pack.name.clone(),
        desc: pack.description.clone(),
        mods: pack
            .mods
            .iter()
            .map(|m| {
                (
                    m.id.clone(),
                    m.name.clone(),
                    m.version.clone(),
                    pack.mod_priorities.get(&m.id).copied(),
                )
            })
            .collect(),
        settings: pack.mod_settings.clone(),
    };
    let json = serde_json::to_vec(&body).map_err(|e| format!("Serialize error: {e}"))?;
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&json).map_err(|e| e.to_string())?;
    let packed = z.finish().map_err(|e| e.to_string())?;
    Ok(format!("QM2-{}", base64url_encode(&packed)))
}

/// Reads a share code (`QM2-`, or the older `QM1-`) into a pack without files.
pub fn decode_profile_code(code: &str) -> Result<ModpackManifest, String> {
    let trimmed = code.trim();
    if trimmed.len() > MAX_CODE_CHARS {
        return Err("This share code is too long.".to_string());
    }
    if let Some(payload) = trimmed.strip_prefix("QM1-") {
        let bytes = base64url_decode(payload)?;
        return serde_json::from_slice(&bytes)
            .map_err(|e| format!("This share code could not be read: {e}"));
    }
    let payload = trimmed
        .strip_prefix("QM2-")
        .ok_or_else(|| "This is not a share code: they start with QM2- (or QM1-).".to_string())?;
    let packed = base64url_decode(payload)?;
    let mut json = Vec::new();
    flate2::read::DeflateDecoder::new(packed.as_slice())
        .take(MAX_CODE_BYTES + 1)
        .read_to_end(&mut json)
        .map_err(|e| format!("This share code could not be read: {e}"))?;
    if json.len() as u64 > MAX_CODE_BYTES {
        return Err("This share code is too large.".to_string());
    }
    let body: CodeBody = serde_json::from_slice(&json)
        .map_err(|e| format!("This share code could not be read: {e}"))?;
    let mod_priorities = body
        .mods
        .iter()
        .filter_map(|(id, _, _, p)| p.map(|p| (id.clone(), p)))
        .collect();
    Ok(ModpackManifest {
        schema_version: PACK_FORMAT,
        qm_version: Some(body.qm),
        name: body.name,
        description: body.desc,
        exported_at: String::new(),
        mods: body
            .mods
            .into_iter()
            .map(|(id, name, version, p)| ModpackModEntry {
                id,
                name,
                version,
                priority: p.unwrap_or(0),
                ..Default::default()
            })
            .collect(),
        mod_priorities,
        mod_settings: body.settings,
    })
}

fn base64url_encode(input: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    let mut i = 0;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 0x3F) as usize] as char);
        out.push(ALPHABET[(n & 0x3F) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(ALPHABET[((n >> 18) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 12) & 0x3F) as usize] as char);
        out.push(ALPHABET[((n >> 6) & 0x3F) as usize] as char);
    }
    out
}

fn base64url_decode(input: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf = 0u32;
    let mut bits = 0u32;

    for ch in input.chars() {
        if ch.is_ascii_whitespace() || ch == '=' {
            continue;
        }
        let val = match ch {
            'A'..='Z' => (ch as u8 - b'A') as u32,
            'a'..='z' => (ch as u8 - b'a' + 26) as u32,
            '0'..='9' => (ch as u8 - b'0' + 52) as u32,
            '-' | '+' => 62,
            '_' | '/' => 63,
            _ => return Err(format!("Invalid character '{ch}' in profile code")),
        };
        buf = (buf << 6) | val;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buf >> bits) & 0xFF) as u8);
        }
    }
    Ok(out)
}

impl QuarterMasterPaths {
    pub fn export_modpack_manifest(&self, profile_id: &str) -> Result<ModpackManifest, String> {
        let profile = self.get_profile(profile_id)?;
        let installed = self.list_installed_mods();
        let by_id: HashMap<String, &InstalledMod> = installed
            .iter()
            .map(|m| (m.manifest.id.clone(), m))
            .collect();

        let mut mods = Vec::new();
        for mod_id in &profile.enabled_mods {
            if let Some(inst) = by_id.get(mod_id) {
                let prio = profile
                    .mod_priorities
                    .get(mod_id)
                    .copied()
                    .unwrap_or(inst.manifest.load_priority);
                mods.push(ModpackModEntry {
                    id: inst.manifest.id.clone(),
                    name: inst.manifest.name.clone(),
                    version: inst.manifest.version.clone(),
                    priority: prio,
                    sha256: inst.integrity.archive_sha256.clone(),
                    update_keys: inst.manifest.update_keys.clone(),
                    download_url: None,
                });
            }
        }

        let settings_path = self
            .profiles_dir
            .join(profile_id)
            .join("saveModSettings.lua");
        let mod_settings = ModSettingsStore::from_path(&settings_path).unwrap_or_default();

        Ok(ModpackManifest {
            schema_version: PACK_FORMAT,
            qm_version: Some(env!("CARGO_PKG_VERSION").to_string()),
            name: profile.name,
            description: profile.description,
            exported_at: qm_core::time::LocalTime::now().to_string(),
            mods,
            mod_priorities: profile.mod_priorities,
            mod_settings,
        })
    }

    /// A profile id for `name` that is safe as a folder name and not taken: lowercase letters
    /// and digits with `-` for everything else, `modpack` when nothing is left, then `-2`,
    /// `-3`, ... while a profile has it.
    pub fn free_profile_id(&self, name: &str) -> String {
        let base: String = name
            .trim()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect::<String>()
            .trim_matches('-')
            .chars()
            .take(48)
            .collect();
        let base = if base.is_empty() || base == crate::VANILLA_ID {
            "modpack".to_string()
        } else {
            base
        };
        let taken = |id: &str| self.profiles_dir.join(id).exists();
        let mut id = base.clone();
        let mut n = 2;
        while taken(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        id
    }

    /// Makes a new profile from a modpack. The id becomes a folder name, and the pack may
    /// come from anyone: an id that is not plain letters, digits, `_` and `-` is refused, and
    /// so is one a profile already has (it would be overwritten).
    pub fn apply_modpack_as_profile(
        &self,
        manifest: &ModpackManifest,
        new_profile_id: &str,
    ) -> Result<ModProfile, String> {
        let plain = !new_profile_id.is_empty()
            && new_profile_id.len() <= 64
            && new_profile_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if !plain {
            return Err(format!(
                "Profile id '{new_profile_id}' may only contain letters, digits, '_' and '-'."
            ));
        }
        if self
            .profiles_dir
            .join(new_profile_id)
            .join("profile.json")
            .exists()
        {
            return Err(format!(
                "A profile with the id '{new_profile_id}' already exists."
            ));
        }
        let now = qm_core::time::LocalTime::now().to_string();
        let enabled_mods: Vec<String> = manifest.mods.iter().map(|m| m.id.clone()).collect();
        let prof = ModProfile {
            id: new_profile_id.to_string(),
            name: manifest.name.clone(),
            description: manifest.description.clone(),
            created_at: now.clone(),
            updated_at: now,
            enabled_mods,
            separators: Vec::new(),
            mod_priorities: manifest.mod_priorities.clone(),
            user_load_after: HashMap::new(),
            patch_priorities: HashMap::new(),
            disabled_patches: Vec::new(),
            glue_patches: Vec::new(),
            patch_order: Vec::new(),
            linked_save_profile_id: new_profile_id.to_string(),
            launch_method: None,
            disable_console: false,
            custom_launch_args: Vec::new(),
            isolate_save_identity: false,
            pinned_versions: HashMap::new(),
            locked_mods: Vec::new(),
            favorites: Vec::new(),
            mod_notes: HashMap::new(),
            // A new profile (D40).
            stacking: Some(qm_core::handshake::StackMode::Dependencies),
            notices_seen: crate::profiles::new_profile_notices(),
            line_rules_v2: Some(true),
            fixes: Vec::new(),
            fixes_version: crate::fixes::FIXES_VERSION,
            auto_follow: false,
            fix_journal: Vec::new(),
            migration_error: None,
            dismissed_conflicts: Vec::new(),
            faction_picks: Default::default(),
        };
        self.save_profile(&prof)?;

        let settings_path = self
            .profiles_dir
            .join(new_profile_id)
            .join("saveModSettings.lua");
        manifest.mod_settings.save_to_path(&settings_path)?;

        Ok(prof)
    }

    /// Lists all recorded crash reports across the active game `Mods/qm/log/crashes/` and launcher logs.
    /// Each carries the run id of its launch when the DLL wrote one (D67).
    pub fn list_crash_reports(&self) -> Vec<CrashReport> {
        self.list_crash_reports_for(&self.load_settings().active_profile_id)
    }

    /// `list_crash_reports` with `profile_id`'s staged folder in place of the active one's.
    pub fn list_crash_reports_for(&self, profile_id: &str) -> Vec<CrashReport> {
        let mut reports = Vec::new();
        let mut crash_dirs = vec![self.logs_dir.join("crashes")];

        let settings = self.load_settings();
        if let Some(ref exe) = settings.game_exe_path {
            if let Some(game_dir) = exe.parent() {
                crash_dirs.push(game_dir.join("Mods").join("qm").join("log").join("crashes"));
            }
        }
        crash_dirs.push(
            self.profiles_dir
                .join(profile_id)
                .join("Mods")
                .join("qm")
                .join("log")
                .join("crashes"),
        );

        let mut seen_ids = std::collections::HashSet::new();
        for dir in crash_dirs {
            let Ok(entries) = fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.filter_map(|e| e.ok()) {
                let p = entry.path();
                if p.extension().and_then(|x| x.to_str()) == Some("json") {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(rep) = serde_json::from_str::<CrashReport>(&raw) {
                            if seen_ids.insert(rep.id.clone()) {
                                reports.push(rep);
                            }
                        }
                    }
                }
            }
        }

        reports.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
        reports
    }
}

/// Seconds the self-update swap/rollback scripts wait for the old launcher exe to unlock
/// before giving up and restarting the current launcher unchanged.
const SWAP_WAIT_MAX_TRIES: u32 = 60;
/// The staged launcher and loader in `cache/updates/`, and the loader beside the launcher.
const STAGED_EXE: &str = "qm-launcher-new.exe";
const STAGED_DLL: &str = "qm_winmm-new.dll";
const LOADER_DLL: &str = "qm_winmm.dll";
const OLD_LOADER_DLL: &str = "qm_winmm.old.dll";
/// The command-line tool: replaced with the launcher when a release has one and one is installed.
const CLI_EXE: &str = "qm.exe";
const STAGED_CLI: &str = "qm-new.exe";
const OLD_CLI: &str = "qm.old.exe";

impl QuarterMasterPaths {
    /// Generates a redacted diagnostic bundle and prefilled GitHub issue markdown (stripping OS usernames).
    pub fn build_redacted_diagnostic_bundle(&self) -> Result<serde_json::Value, String> {
        let settings = self.load_settings();
        let active_prof = self.get_profile(&settings.active_profile_id)?;
        let health = self.check_system_health();
        let crashes = self.list_crash_reports();

        let redact = |input: &str| -> String {
            let mut out = input.to_string();
            if let Ok(user) = std::env::var("USERNAME").or_else(|_| std::env::var("USER")) {
                if !user.is_empty() {
                    out = out.replace(&user, "<REDACTED_USER>");
                }
            }
            out
        };

        let mut issue_md = String::new();
        issue_md.push_str("## QuarterMaster Diagnostic Report\n\n");
        issue_md.push_str(&format!(
            "- **QuarterMaster Version**: `{}`\n",
            qm_core::QM_VERSION
        ));
        issue_md.push_str(&format!(
            "- **Active Profile**: `{}` (`{}`)\n",
            active_prof.name, active_prof.id
        ));
        issue_md.push_str(&format!(
            "- **Enabled Mods ({})**: `{}`\n",
            active_prof.enabled_mods.len(),
            active_prof.enabled_mods.join(", ")
        ));
        issue_md.push_str(&format!(
            "- **Proxy DLL Present**: `{}` (Matches Build: `{}`)\n\n",
            health["dll_present"], health["dll_matches_build"]
        ));

        if let Some(latest_crash) = crashes.first() {
            issue_md.push_str(&crash_issue_md(latest_crash, &redact));
        } else {
            issue_md.push_str("_No crashes recorded in current session._\n");
        }

        let bundle_json = serde_json::json!({
            "qm_version": qm_core::QM_VERSION,
            "generated_at": qm_core::time::LocalTime::now().to_string(),
            "active_profile": {
                "id": active_prof.id,
                "name": active_prof.name,
                "enabled_mods": active_prof.enabled_mods,
                "mod_priorities": active_prof.mod_priorities,
                "disabled_patches": active_prof.disabled_patches,
            },
            "health": health,
            "crashes_count": crashes.len(),
            "github_issue_markdown": issue_md,
        });

        Ok(bundle_json)
    }

    /// Checks for Mod and Launcher updates using `update_keys`, ETag caching (`cache/update-etags.json`)
    /// and Update Source Pinning (Section 15). With `write_cache == false` the ETag cache file is
    /// only read (the service's real GitHub check is then its only writer).
    pub fn check_for_updates_with(&self, write_cache: bool) -> Result<serde_json::Value, String> {
        let settings = self.load_settings();
        let etag_file = self.cache_dir.join("update-etags.json");
        let mut etag_cache: HashMap<String, serde_json::Value> = fs::read_to_string(&etag_file)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let installed = self.list_installed_mods();
        let mut mod_updates = Vec::new();

        for m in &installed {
            // The first GitHub key: only GitHub releases are checked.
            let update_key = m
                .manifest
                .update_keys
                .iter()
                .find(|k| {
                    matches!(
                        qm_schema::ParsedUpdateKey::parse(k),
                        qm_schema::ParsedUpdateKey::GitHub { .. }
                    )
                })
                .or_else(|| m.manifest.update_keys.first())
                .cloned()
                .unwrap_or_default();
            let parsed_key = qm_schema::ParsedUpdateKey::parse(&update_key);
            let pinned_source = m.integrity.source_url.clone();

            // Security Section 15: Pinning updates to original install source
            let source_changed_warning = match (&pinned_source, &parsed_key) {
                (Some(src_url), qm_schema::ParsedUpdateKey::GitHub { owner, repo, .. }) => {
                    let expected_slug = format!("{owner}/{repo}").to_ascii_lowercase();
                    !src_url.to_ascii_lowercase().contains(&expected_slug)
                }
                _ => false,
            };

            let cached_entry = etag_cache.get(&update_key);
            let latest_version = cached_entry
                .and_then(|v| v.get("latest_version"))
                .and_then(|v| v.as_str())
                .unwrap_or(&m.manifest.version)
                .to_string();

            let update_available = match (
                qm_schema::ParsedVersion::parse(&m.manifest.version),
                qm_schema::ParsedVersion::parse(&latest_version),
            ) {
                (Ok(cur), Ok(lat)) => lat > cur,
                _ => false,
            };

            let auto_update = settings
                .auto_update_mods
                .get(&m.manifest.id)
                .copied()
                .unwrap_or(false);

            mod_updates.push(serde_json::json!({
                "mod_id": m.manifest.id,
                "name": m.manifest.name,
                "installed_version": m.manifest.version,
                "latest_version": latest_version,
                "update_available": update_available,
                "update_key": update_key,
                "pinned_source_url": pinned_source,
                "source_changed_warning": source_changed_warning,
                "auto_update": auto_update,
                "changelog": m.changelog_markdown.clone().unwrap_or_else(|| "No changelog recorded.".to_string()),
            }));

            if !write_cache {
                continue;
            }
            etag_cache.insert(
                update_key.clone(),
                serde_json::json!({
                    "etag": format!("W/\"qm-{}-{}\"", m.manifest.id, m.manifest.version),
                    "latest_version": latest_version,
                    "checked_at": qm_core::time::LocalTime::now().to_string(),
                }),
            );
        }

        if write_cache {
            if let Ok(json) = serde_json::to_string_pretty(&etag_cache) {
                let _ = fs::write(&etag_file, json);
            }
        }

        // Check if a previous launcher binary (`qm-launcher.old.exe`) exists for 1-click rollback (Section 9)
        let rollback_available = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("qm-launcher.old.exe").is_file()))
            .unwrap_or(false);

        Ok(serde_json::json!({
            "checked_at": qm_core::time::LocalTime::now().to_string(),
            "launcher": {
                "current_version": qm_core::QM_VERSION,
                "latest_version": qm_core::QM_VERSION,
                "update_available": false,
                "opt_in_prereleases": settings.opt_in_prereleases,
                "signature_verification": "Ed25519 signature on the release zip, public key built in",
                "rollback_available": rollback_available,
            },
            "mods": mod_updates,
        }))
    }

    /// Stages a QuarterMaster release for the next swap: `qm-launcher.exe` and the loader
    /// `qm_winmm.dll` are taken out of `zip` (at its top level or inside one folder) into
    /// `cache/updates/`. Both must be there and be Windows programs, or nothing is staged.
    /// `qm.exe`, the command-line tool, is staged as well when the zip has it.
    pub fn stage_launcher_update_from_zip(&self, zip: &Path) -> Result<(), String> {
        const MAX_PART_BYTES: u64 = 256 * 1024 * 1024;
        let staging_dir = self.cache_dir.join("updates");
        fs::create_dir_all(&staging_dir)
            .map_err(|e| format!("Failed to create updates dir: {e}"))?;
        let staged_exe = staging_dir.join(STAGED_EXE);
        let staged_dll = staging_dir.join(STAGED_DLL);
        // An earlier download must never be swapped in with half of this one.
        let staged_cli = staging_dir.join(STAGED_CLI);
        let _ = fs::remove_file(&staged_exe);
        let _ = fs::remove_file(&staged_dll);
        let _ = fs::remove_file(&staged_cli);

        let file = fs::File::open(zip).map_err(|e| format!("Failed to open the download: {e}"))?;
        let mut archive = zip::ZipArchive::new(file)
            .map_err(|e| format!("The download is not a zip archive: {e}"))?;
        let mut exe: Option<Vec<u8>> = None;
        let mut dll: Option<Vec<u8>> = None;
        let mut cli: Option<Vec<u8>> = None;
        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("The download could not be read: {e}"))?;
            if entry.is_dir() {
                continue;
            }
            let name = entry.name().replace('\\', "/");
            let mut parts = name.rsplitn(2, '/');
            let base = parts.next().unwrap_or_default().to_ascii_lowercase();
            // Top level, or one folder down (a zip of a folder).
            if parts.next().is_some_and(|dir| dir.contains('/')) {
                continue;
            }
            let slot = match base.as_str() {
                "qm-launcher.exe" => &mut exe,
                "qm_winmm.dll" => &mut dll,
                "qm.exe" => &mut cli,
                _ => continue,
            };
            if slot.is_some() {
                return Err(format!("The download has more than one {base}."));
            }
            if entry.size() > MAX_PART_BYTES {
                return Err(format!("{base} in the download is too large."));
            }
            let mut bytes = Vec::new();
            std::io::Read::read_to_end(&mut (&mut entry).take(MAX_PART_BYTES + 1), &mut bytes)
                .map_err(|e| format!("The download could not be read: {e}"))?;
            if bytes.len() as u64 > MAX_PART_BYTES || !bytes.starts_with(b"MZ") {
                return Err(format!("{base} in the download is not a Windows program."));
            }
            *slot = Some(bytes);
        }
        let (Some(exe), Some(dll)) = (exe, dll) else {
            return Err(
                "The download does not contain qm-launcher.exe and qm_winmm.dll.".to_string(),
            );
        };
        // The launcher last: the swap only runs when the launcher file is there.
        if let Some(cli) = cli {
            fs::write(&staged_cli, cli)
                .map_err(|e| format!("Failed to write staged update: {e}"))?;
        }
        fs::write(&staged_dll, dll).map_err(|e| format!("Failed to write staged update: {e}"))?;
        fs::write(&staged_exe, exe).map_err(|e| {
            let _ = fs::remove_file(&staged_dll);
            let _ = fs::remove_file(&staged_cli);
            format!("Failed to write staged update: {e}")
        })?;
        Ok(())
    }

    /// Whether a downloaded launcher is waiting in `cache/updates/` to be swapped in.
    pub fn launcher_update_staged(&self) -> bool {
        self.cache_dir.join("updates").join(STAGED_EXE).is_file()
    }

    /// Generates a detached `swap-launcher.bat` stub that awaits launcher process exit,
    /// backs up current binary to `qm-launcher.old.exe`, swaps staged binary into place, and restarts.
    pub fn apply_launcher_update_and_restart(&self) -> Result<(), String> {
        let staged_file = self.cache_dir.join("updates").join(STAGED_EXE);
        let staged_dll = self.cache_dir.join("updates").join(STAGED_DLL);
        if !staged_file.is_file() {
            return Err(
                "No staged update binary found at cache/updates/qm-launcher-new.exe".to_string(),
            );
        }
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Could not resolve current executable: {e}"))?;
        let exe_dir = current_exe
            .parent()
            .ok_or_else(|| "Could not resolve executable directory".to_string())?;
        let old_exe = exe_dir.join("qm-launcher.old.exe");
        let loader_dll = exe_dir.join(LOADER_DLL);
        let old_dll = exe_dir.join(OLD_LOADER_DLL);

        #[cfg(windows)]
        {
            let script_path = self.cache_dir.join("swap-launcher.bat");
            let cli = CliSwap {
                exe: exe_dir.join(CLI_EXE),
                staged: self.cache_dir.join("updates").join(STAGED_CLI),
                old: exe_dir.join(OLD_CLI),
            };
            let bat_content = swap_script(
                &current_exe,
                &staged_file,
                &old_exe,
                &loader_dll,
                &staged_dll,
                &old_dll,
                &cli,
                true,
            );
            fs::write(&script_path, bat_content)
                .map_err(|e| format!("Failed to write swap script: {e}"))?;

            spawn_hidden_script(&script_path, &self.cache_dir)
                .map_err(|e| format!("Failed to execute swap script: {e}"))?;

            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                std::process::exit(0);
            });
            Ok(())
        }
        #[cfg(not(windows))]
        {
            let _ = (old_exe, loader_dll, old_dll, staged_dll);
            fs::rename(&staged_file, &current_exe)
                .map_err(|e| format!("Failed to replace binary: {e}"))?;
            Ok(())
        }
    }

    /// Restores the previous `qm-launcher.old.exe` binary via `rollback-launcher.bat` and restarts.
    pub fn rollback_launcher_update_and_restart(&self) -> Result<(), String> {
        let current_exe = std::env::current_exe()
            .map_err(|e| format!("Could not resolve current executable: {e}"))?;
        let exe_dir = current_exe
            .parent()
            .ok_or_else(|| "Could not resolve executable directory".to_string())?;
        let old_exe = exe_dir.join("qm-launcher.old.exe");

        if !old_exe.is_file() {
            return Err(
                "No previous launcher binary (qm-launcher.old.exe) found for rollback".to_string(),
            );
        }
        let loader_dll = exe_dir.join(LOADER_DLL);
        let old_dll = exe_dir.join(OLD_LOADER_DLL);

        #[cfg(windows)]
        {
            let script_path = self.cache_dir.join("rollback-launcher.bat");
            let cli = CliSwap {
                exe: exe_dir.join(CLI_EXE),
                staged: self.cache_dir.join("updates").join(STAGED_CLI),
                old: exe_dir.join(OLD_CLI),
            };
            let bat_content =
                rollback_script(&current_exe, &old_exe, &loader_dll, &old_dll, &cli, true);
            fs::write(&script_path, bat_content)
                .map_err(|e| format!("Failed to write rollback script: {e}"))?;

            spawn_hidden_script(&script_path, &self.cache_dir)
                .map_err(|e| format!("Failed to execute rollback script: {e}"))?;

            std::thread::spawn(|| {
                std::thread::sleep(std::time::Duration::from_millis(500));
                std::process::exit(0);
            });
            Ok(())
        }
        #[cfg(not(windows))]
        {
            fs::rename(&old_exe, &current_exe)
                .map_err(|e| format!("Failed to restore old binary: {e}"))?;
            Ok(())
        }
    }

    /// Polls `workspace_mods_dir` (`MnB-Mods/`) for modified files since `since_epoch_ms` (Section 14: Watch / Hot-Reload Mode).
    /// If any `.lua`, `.toml`, or `.json` file was modified after `since_epoch_ms`, syncs workspace mods and runs offline validation.
    pub fn poll_dev_watch_changes(&self, since_epoch_ms: u64) -> serde_json::Value {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        let settings = self.load_settings();
        let Some(ref ws_dir) = settings.workspace_mods_dir else {
            return serde_json::json!({
                "changed": false,
                "now_epoch_ms": now_ms,
                "changed_files": [],
            });
        };

        let mut changed_files = Vec::new();
        if since_epoch_ms > 0 && ws_dir.is_dir() {
            for entry in WalkDir::new(ws_dir).into_iter().filter_map(|e| e.ok()) {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }
                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_ascii_lowercase();
                let is_code_or_meta = matches!(ext.as_str(), "lua" | "toml" | "json");
                let is_asset = matches!(
                    ext.as_str(),
                    "wav" | "mp3" | "ogg" | "png" | "jpg" | "jpeg" | "bmp" | "ttf" | "otf" | "txt"
                ) && p.components().any(|c| {
                    c.as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case("assets")
                });
                if !is_code_or_meta && !is_asset {
                    continue;
                }
                if let Ok(meta) = p.metadata() {
                    if let Ok(mtime) = meta.modified() {
                        let m_ms = mtime
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0);
                        if m_ms > since_epoch_ms {
                            let rel = p
                                .strip_prefix(ws_dir)
                                .unwrap_or(p)
                                .to_string_lossy()
                                .replace('\\', "/");
                            changed_files.push(rel);
                        }
                    }
                }
            }
        }

        if !changed_files.is_empty() {
            let _ = self.sync_workspace_mods(ws_dir);
            let _ = self.activate_profile(&settings.active_profile_id);
        }

        serde_json::json!({
            "changed": !changed_files.is_empty(),
            "now_epoch_ms": now_ms,
            "changed_files": changed_files,
        })
    }
}

/// Runs a swap or rollback script in a `cmd` with no window, from the cache folder. Not through
/// `start`: that opens a console that stays open after the script (`cmd /K`), and the script's
/// own delete then fails in it. The working folder is the cache, so no leftover `cmd` keeps the
/// program's folder in use.
#[cfg(windows)]
fn spawn_hidden_script(script: &Path, cwd: &Path) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    let mut cmd = crate::winproc::system_command("cmd");
    // One quoted path after /C, so cmd keeps the quotes around a path with spaces.
    cmd.raw_arg(format!("/D /C \"{}\"", script.display()))
        .current_dir(cwd)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    cmd.spawn()
}

/// What starts the launcher again at the end of a swap script (left out by tests).
const RELAUNCH_LINE: &str = r#"if exist %LAUNCHER_EXE% start "" %LAUNCHER_EXE%"#;

/// Where the command-line tool is, where its staged replacement waits and where the one it
/// replaces is kept.
#[cfg(windows)]
struct CliSwap {
    exe: PathBuf,
    staged: PathBuf,
    old: PathBuf,
}

/// The script that swaps a staged launcher (and its loader, when one is staged) into place
/// once the running launcher has exited.
#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn swap_script(
    launcher: &Path,
    staged: &Path,
    old: &Path,
    loader: &Path,
    staged_loader: &Path,
    old_loader: &Path,
    cli: &CliSwap,
    relaunch: bool,
) -> String {
    format!(
        r#"@echo off
set LAUNCHER_EXE="{launcher_exe}"
set STAGED_EXE="{staged_exe}"
set OLD_EXE="{old_exe}"
set LOADER_DLL="{loader_dll}"
set STAGED_DLL="{staged_dll}"
set OLD_DLL="{old_dll}"
set CLI_EXE="{cli_exe}"
set STAGED_CLI="{staged_cli}"
set OLD_CLI="{old_cli}"
set TRIES=0

rem Wait (at most {max_tries} s) until the launcher exe is no longer locked by the exiting process.
if not exist %LAUNCHER_EXE% goto swap
:wait_loop
2>NUL (>>%LAUNCHER_EXE% (call )) && goto swap
set /A TRIES+=1
if %TRIES% GEQ {max_tries} goto give_up
"%SystemRoot%\System32\PING.EXE" -n 2 127.0.0.1 >NUL
goto wait_loop

:swap
if not exist %STAGED_EXE% goto give_up
if exist %OLD_EXE% del /F /Q %OLD_EXE%
if exist %LAUNCHER_EXE% move /Y %LAUNCHER_EXE% %OLD_EXE%
move /Y %STAGED_EXE% %LAUNCHER_EXE%
rem The new file did not arrive: the old launcher goes back, so one is always there.
if not exist %LAUNCHER_EXE% if exist %OLD_EXE% move /Y %OLD_EXE% %LAUNCHER_EXE%
rem The loader goes with the launcher it was built with, and only when that one arrived.
if exist %STAGED_EXE% goto give_up
rem The command-line tool too, when the release has one and one is installed here.
if not exist %STAGED_CLI% goto loader
if not exist %CLI_EXE% goto drop_cli
if exist %OLD_CLI% del /F /Q %OLD_CLI%
move /Y %CLI_EXE% %OLD_CLI%
move /Y %STAGED_CLI% %CLI_EXE%
if not exist %CLI_EXE% if exist %OLD_CLI% move /Y %OLD_CLI% %CLI_EXE%
goto loader
:drop_cli
del /F /Q %STAGED_CLI%
:loader
if not exist %STAGED_DLL% goto give_up
if exist %OLD_DLL% del /F /Q %OLD_DLL%
if exist %LOADER_DLL% move /Y %LOADER_DLL% %OLD_DLL%
move /Y %STAGED_DLL% %LOADER_DLL%
if not exist %LOADER_DLL% if exist %OLD_DLL% move /Y %OLD_DLL% %LOADER_DLL%

:give_up
rem On timeout the update is skipped and the current launcher is started again.
{relaunch}
(goto) 2>nul & del "%~f0"
"#,
        max_tries = SWAP_WAIT_MAX_TRIES,
        launcher_exe = bat_path(launcher),
        staged_exe = bat_path(staged),
        old_exe = bat_path(old),
        loader_dll = bat_path(loader),
        staged_dll = bat_path(staged_loader),
        old_dll = bat_path(old_loader),
        cli_exe = bat_path(&cli.exe),
        staged_cli = bat_path(&cli.staged),
        old_cli = bat_path(&cli.old),
        relaunch = if relaunch { RELAUNCH_LINE } else { "" },
    )
}

/// The script that puts the previous launcher and loader back.
#[cfg(windows)]
fn rollback_script(
    launcher: &Path,
    old: &Path,
    loader: &Path,
    old_loader: &Path,
    cli: &CliSwap,
    relaunch: bool,
) -> String {
    format!(
        r#"@echo off
set LAUNCHER_EXE="{launcher_exe}"
set OLD_EXE="{old_exe}"
set LOADER_DLL="{loader_dll}"
set OLD_DLL="{old_dll}"
set CLI_EXE="{cli_exe}"
set OLD_CLI="{old_cli}"
set TRIES=0

rem Wait (at most {max_tries} s) until the launcher exe is no longer locked by the exiting process.
if not exist %LAUNCHER_EXE% goto swap
:wait_loop
2>NUL (>>%LAUNCHER_EXE% (call )) && goto swap
set /A TRIES+=1
if %TRIES% GEQ {max_tries} goto give_up
"%SystemRoot%\System32\PING.EXE" -n 2 127.0.0.1 >NUL
goto wait_loop

:swap
if not exist %OLD_EXE% goto give_up
move /Y %OLD_EXE% %LAUNCHER_EXE%
rem The loader that came with that launcher goes back with it.
if not exist %OLD_EXE% if exist %OLD_DLL% move /Y %OLD_DLL% %LOADER_DLL%
if not exist %OLD_EXE% if exist %OLD_CLI% move /Y %OLD_CLI% %CLI_EXE%

:give_up
rem On timeout the rollback is skipped and the current launcher is started again.
{relaunch}
(goto) 2>nul & del "%~f0"
"#,
        max_tries = SWAP_WAIT_MAX_TRIES,
        launcher_exe = bat_path(launcher),
        old_exe = bat_path(old),
        loader_dll = bat_path(loader),
        old_dll = bat_path(old_loader),
        cli_exe = bat_path(&cli.exe),
        old_cli = bat_path(&cli.old),
        relaunch = if relaunch { RELAUNCH_LINE } else { "" },
    )
}

/// A path as text inside a batch file's quotes: a `%` is doubled, so a folder named like
/// `100%` or `%TEMP%` is taken as it is written.
fn bat_path(p: &Path) -> String {
    p.display().to_string().replace('%', "%%")
}

/// Registers `qm://` links and `.qmpack` files in `HKCU\Software\Classes` (no UAC elevation
/// needed). They open in the launcher beside this program when there is one, as the installer
/// registers them, so a link reaches the running launcher; otherwise in `qm` itself.
pub fn register_windows_protocols() -> Result<Vec<String>, String> {
    let exe_path = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable path: {e}"))?;
    let launcher = exe_path.with_file_name("qm-launcher.exe");
    let opener = if launcher.is_file() {
        launcher
    } else {
        exe_path
    };
    let (url_cmd, pack_cmd) = protocol_commands(&opener);

    #[cfg(windows)]
    {
        let commands = [
            (
                r"HKCU\Software\Classes\qm",
                "",
                "URL:QuarterMaster Protocol",
            ),
            (r"HKCU\Software\Classes\qm", "URL Protocol", ""),
            (r"HKCU\Software\Classes\qm\shell\open\command", "", &url_cmd),
            (
                r"HKCU\Software\Classes\.qmpack",
                "",
                "QuarterMaster.Modpack",
            ),
            (
                r"HKCU\Software\Classes\QuarterMaster.Modpack",
                "",
                "QuarterMaster Modpack Archive",
            ),
            (
                r"HKCU\Software\Classes\QuarterMaster.Modpack\shell\open\command",
                "",
                &pack_cmd,
            ),
        ];

        for (key, value_name, data) in commands {
            let mut cmd = crate::winproc::system_command("reg");
            cmd.arg("add").arg(key);
            if value_name.is_empty() {
                cmd.arg("/ve");
            } else {
                cmd.args(["/v", value_name]);
            }
            cmd.args(["/t", "REG_SZ", "/d", data, "/f"]);
            let _ = cmd.output();
        }
    }

    Ok(vec![
        format!("qm:// links: {url_cmd}"),
        format!(".qmpack files: {pack_cmd}"),
    ])
}

/// The open commands for links and modpack files: the launcher takes the bare argument, `qm`
/// its `--url` and `--import-pack` flags.
fn protocol_commands(opener: &Path) -> (String, String) {
    let exe = opener.to_string_lossy();
    let is_launcher = opener
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("qm-launcher.exe"));
    if is_launcher {
        let cmd = format!("\"{exe}\" \"%1\"");
        (cmd.clone(), cmd)
    } else {
        (
            format!("\"{exe}\" \"--url\" \"%1\""),
            format!("\"{exe}\" \"--import-pack\" \"%1\""),
        )
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModLintReport {
    pub mod_id: String,
    pub mod_name: String,
    pub passed: bool,
    pub diagnostics: Vec<ManifestDiagnostic>,
    pub patch_count: usize,
    pub matched_patches: usize,
    pub zero_match_patches: Vec<String>,
    pub security_report: SecurityScanReport,
}

/// `priority` under `[manifest]` is the mod's priority only when the mod has no mod.json: a
/// warning for each patch file that sets one other than mod.json's `load_priority`.
fn unused_manifest_priority(
    mod_dir: &Path,
    manifest: &qm_schema::ModManifest,
) -> Vec<ManifestDiagnostic> {
    if !mod_dir.join("mod.json").is_file() {
        return Vec::new();
    }
    qm_core::patch::loader::dir_patch_files(mod_dir)
        .iter()
        .filter_map(|path| {
            let value: toml::Value = toml::from_str(&fs::read_to_string(path).ok()?).ok()?;
            let p = value.get("manifest")?.get("priority")?.as_integer()?;
            let name = path.strip_prefix(mod_dir).unwrap_or(path).display().to_string();
            (p != i64::from(manifest.load_priority)).then(|| {
                ManifestDiagnostic::warning(format!(
                    "{name}: [manifest] priority {p} is not used: mod.json's load_priority ({}) is the mod's priority. Set load_priority in mod.json, or priority on a patch.",
                    manifest.load_priority
                ))
            })
        })
        .collect()
}

/// Comprehensive Mod Linter (`qm lint`):
/// A warning when `qm.toml` writes patches in the short form (`[[pattern]]`, `[[regex]]`,
/// `[[copy]]`, `[[module]]`) and `mod.json` does not list `short_patches`: a QuarterMaster from
/// before the short form would load the mod with those patches left out.
pub fn short_form_diagnostic(mod_dir: &Path, qm_features: &[String]) -> Option<ManifestDiagnostic> {
    if qm_features.iter().any(|f| f == "short_patches") {
        return None;
    }
    let (file, used) = patch_file_texts(mod_dir).into_iter().find_map(|(name, text)| {
        let doc = text.parse::<toml::Table>().ok()?;
        let used: Vec<String> = ["pattern", "regex", "copy", "module"]
            .iter()
            .filter(|key| doc.get(**key).is_some_and(|v| v.is_array()))
            .map(|key| format!("[[{key}]]"))
            .collect();
        (!used.is_empty()).then_some((name, used))
    })?;
    Some(ManifestDiagnostic::warning(format!(
        "{file} writes patches in the short form ({}). Add \"short_patches\" to \"qm_features\" in mod.json: without it, a QuarterMaster older than 2.0.0 loads the mod with those patches left out.",
        used.join(", ")
    )))
}

/// The features the patches themselves need : anchors, `stack`, `apply_as`, the
/// parts of `[[overrides]]`, `[[asset_choices]]` and `[sprites]`, in every patch file.
fn patch_key_diagnostics(mod_dir: &Path, qm_features: &[String]) -> Vec<ManifestDiagnostic> {
    use qm_core::patch::{Patch, PatchFile};
    let mut out: Vec<ManifestDiagnostic> = Vec::new();
    let mut asked: Vec<&str> = Vec::new();
    for (file, text) in patch_file_texts(mod_dir) {
        let Ok(pf) = toml::from_str::<PatchFile>(&text) else {
            continue;
        };
        let mut needs: Vec<(&str, &str, &str)> = Vec::new();
        for p in &pf.patches {
            let (anchored, stack, regex) = match p {
                Patch::Pattern(x) => (
                    !x.anchors.is_empty() || !x.sites.is_empty(),
                    x.stack.is_some(),
                    false,
                ),
                Patch::Regex(x) => (
                    !x.anchors.is_empty() || !x.sites.is_empty(),
                    x.stack.is_some(),
                    true,
                ),
                _ => continue,
            };
            if anchored {
                needs.push(("anchors", "a patch with anchors or sites", "1.6.0"));
            }
            if anchored && regex {
                needs.push(("regex_anchors", "a regex patch with anchors", "1.6.0"));
            }
            if stack {
                needs.push(("stack_hint", "a patch with stack", "1.6.0"));
            }
            if matches!(p, Patch::Pattern(x) if x.apply_as.is_some()) {
                needs.push(("apply_as", "a patch with apply_as", "1.6.0"));
            }
        }
        if !pf.overrides.is_empty() {
            needs.push(("overrides", "[[overrides]]", "1.6.0"));
        }
        for o in pf.overrides.iter().filter_map(|o| o.ok()) {
            if !o.anchors.is_empty() || !o.sites.is_empty() || o.replace_anchors {
                needs.push(("anchors", "an override with anchors or sites", "1.6.0"));
            }
            if o.apply_as.is_some() {
                needs.push(("apply_as", "an override with apply_as", "1.6.0"));
            }
            if !o.skip_hunks.is_empty() {
                needs.push(("skip_hunks", "an override with skip_hunks", "1.6.0"));
            }
            if o.stack_below.is_some() || o.stack_above.is_some() {
                let what = "an override with stack_below or stack_above";
                needs.push(("stack_rules", what, "1.6.0"));
            }
        }
        if !pf.asset_choices.is_empty() {
            needs.push(("asset_choices", "[[asset_choices]]", "1.8.0"));
        }
        // A rule with variants alone needs map_variants.
        if pf.sprites.values().any(|r| {
            r.size.is_some()
                || r.scale.is_some()
                || r.like.is_some()
                || r.offset.is_some()
                || r.rotate.is_some()
                || r.flip.is_some()
                || r.draw_size.is_some()
        }) {
            needs.push(("sprite_sizes", "[sprites]", "1.8.0"));
        }
        for (feature, what, since) in needs {
            if asked.contains(&feature) || qm_features.iter().any(|f| f == feature) {
                continue;
            }
            asked.push(feature);
            out.push(ManifestDiagnostic::warning(format!(
                "{file} has {what}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than {since} ignores it."
            )));
        }
    }
    out
}

/// A warning when the mod's options (`config.toml`, `[config]` in `qm.toml` or `config.lua`) use
/// a submenu and `mod.json` does not list `config_submenus`: a QuarterMaster from before
/// submenus cannot read those options.
pub fn submenu_diagnostic(mod_dir: &Path, qm_features: &[String]) -> Option<ManifestDiagnostic> {
    if qm_features.iter().any(|f| f == "config_submenus") {
        return None;
    }
    let schema = qm_schema::ModConfigSchema::from_mod_dir(mod_dir).ok()??;
    let used = schema
        .options
        .iter()
        .any(|o| o.option_type == qm_schema::ConfigOptionType::Submenu);
    if !used {
        return None;
    }
    Some(ManifestDiagnostic::warning(
        "The mod's options use a submenu (type = \"submenu\"). Add \"config_submenus\" to \"qm_features\" in mod.json: without it, a QuarterMaster older than 2.0.2 cannot read the mod's options.".to_string(),
    ))
}

/// A warning when the mod's options have a `text` option and `mod.json` does not list
/// `config_text`: a QuarterMaster from before text options cannot read the mod's options.
pub fn text_option_diagnostic(
    mod_dir: &Path,
    qm_features: &[String],
) -> Option<ManifestDiagnostic> {
    if qm_features.iter().any(|f| f == "config_text") {
        return None;
    }
    let schema = qm_schema::ModConfigSchema::from_mod_dir(mod_dir).ok()??;
    if !schema
        .options
        .iter()
        .any(|o| o.option_type == qm_schema::ConfigOptionType::Text)
    {
        return None;
    }
    Some(ManifestDiagnostic::warning(
        "The mod's options have a text option (type = \"text\"). Add \"config_text\" to \"qm_features\" in mod.json: without it, a QuarterMaster older than 2.5.0 cannot read the mod's options.".to_string(),
    ))
}

/// The game's own settings (`player.option_<name>`) and `maxWave`, which it hands on to a battle the
/// way an option's value goes there.
const GAME_OPTIONS: [&str; 9] = [
    "floatyText",
    "fps",
    "fullScreen",
    "maxDecals",
    "maxParticles",
    "music",
    "textCues",
    "volume",
    "maxWave",
];

/// A warning for each of the mod's options whose value goes to one of the game's own settings: it is
/// kept as `player.option_<id>`, and under the id's camelCase and its aliases.
pub fn game_option_diagnostics(mod_dir: &Path) -> Vec<ManifestDiagnostic> {
    use qm_schema::ConfigOptionType::{Button, Separator, Submenu};
    let Some(schema) = qm_schema::ModConfigSchema::from_mod_dir(mod_dir)
        .ok()
        .flatten()
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for o in &schema.options {
        // These hold no value.
        if matches!(o.option_type, Button | Separator | Submenu) {
            continue;
        }
        let mut camel = String::new();
        for part in o.id.split('_') {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) if !camel.is_empty() => camel.extend(c.to_uppercase().chain(chars)),
                _ => camel.push_str(part),
            }
        }
        let written = [&o.id, &camel].into_iter().chain(&o.aliases);
        let hit = written.map(String::as_str).find(|n| GAME_OPTIONS.contains(n));
        if let Some(name) = hit {
            let id = &o.id;
            let key = if name == "maxWave" {
                "mnb3Tomnb2_"
            } else {
                "player.option_"
            };
            out.push(ManifestDiagnostic::warning(format!(
                "The mod's option \"{id}\" overwrites a value of the game's own ({key}{name}). Give it a name of its own, such as \"example_mod_{id}\"."
            )));
        }
    }
    out
}

/// A `qm.toml` `[sprites.<name>]` rule's `variants` and `weight`: checked as a faction's are,
/// and each variant's files looked for in the mod.
fn sprite_variant_diagnostics(
    mod_dir: &Path,
    name: &str,
    rule: &toml::Value,
) -> Vec<ManifestDiagnostic> {
    let label = format!("qm.toml: [sprites.{name}]");
    let mut out = Vec::new();
    let list = match rule
        .get("variants")
        .cloned()
        .map(|v| v.try_into::<Vec<qm_schema::faction::SpriteVariant>>())
        .transpose()
    {
        Ok(l) => l.unwrap_or_default(),
        Err(e) => {
            out.push(ManifestDiagnostic::error(format!(
                "{label}.variants: {}",
                e.to_string().trim_end()
            )));
            return out;
        }
    };
    let weight = rule
        .get("weight")
        .and_then(|w| w.as_float().or_else(|| w.as_integer().map(|i| i as f64)));
    if rule.get("weight").is_some() && weight.is_none() {
        out.push(ManifestDiagnostic::error(format!(
            "{label}.weight: a number, 0 or more."
        )));
    }
    qm_schema::faction::check_sprite_variants(&label, name, &list, weight, &mut out);
    for (i, v) in list.iter().enumerate() {
        for (k, f) in [
            ("file", &v.file),
            ("floor", &v.floor),
            ("roof", &v.roof),
            ("destroyed", &v.destroyed),
        ] {
            let Some(f) = f else { continue };
            let rel = f.replace('\\', "/");
            if rel.split('/').any(|c| c == "..") || !mod_dir.join(&rel).is_file() {
                out.push(ManifestDiagnostic::warning(format!(
                    "{label}.variants[{i}].{k}: there is no file {rel} in the mod; the variant is left out."
                )));
            }
        }
    }
    out
}

/// A mod's `faction.toml` as a value, `[[faction]]` blocks read as the older layout (the first
/// block at the top level, the second as its side's half), so the checks find a side's keys
/// in either layout.
fn faction_value(mod_dir: &Path) -> Option<toml::Value> {
    let text = fs::read_to_string(mod_dir.join("faction.toml")).ok()?;
    let table: toml::Table = toml::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    let table = match qm_schema::faction::blocks_as_halves(&table) {
        Ok(Some(t)) => t,
        _ => table,
    };
    Some(toml::Value::Table(table))
}

/// Warnings when the mod's Lua uses a QuarterMaster Lua API and `mod.json` does not list its
/// feature name: `QM.Events` needs `events` (2.1.0); `QM.Ordnance` and `QM.Explosions` need
/// `ordnance` (2.2.0), which also adds the hooks they work through. Also the 2.2.0 parts of
/// `faction.toml` and the `qm.toml` sprite places (`sprite_transforms`).
/// Whether a table anywhere in `v` has one of `keys`.
fn toml_has_key(v: &toml::Value, keys: &[&str]) -> bool {
    match v {
        toml::Value::Table(t) => t
            .iter()
            .any(|(k, x)| keys.contains(&k.as_str()) || toml_has_key(x, keys)),
        toml::Value::Array(a) => a.iter().any(|x| toml_has_key(x, keys)),
        _ => false,
    }
}

/// As `toml_has_key`, outside `place` lists (a placed object's `aura` is its own, not a buff's).
fn toml_has_key_outside_place(v: &toml::Value, keys: &[&str]) -> bool {
    match v {
        toml::Value::Table(t) => t.iter().any(|(k, x)| {
            k != "place" && (keys.contains(&k.as_str()) || toml_has_key_outside_place(x, keys))
        }),
        toml::Value::Array(a) => a.iter().any(|x| toml_has_key_outside_place(x, keys)),
        _ => false,
    }
}

/// Whether a buff written in TOML (a `[buffs]` entry, or an inline `buff = { ... }`) uses what
/// "object_buffs" adds: an object number, `held_by` objects, trees or groups, or an aura's
/// `scale`, `max` or `targets = "objects"`. A bare `cover` elsewhere (a place entry's) is not one.
fn toml_uses_object_buffs(v: &toml::Value) -> bool {
    fn is_buff(t: &toml::map::Map<String, toml::Value>) -> bool {
        let numbers = qm_schema::faction::vanilla::OBJECT_BUFF_STATS;
        let held = t
            .get("held_by")
            .and_then(|h| h.as_table())
            .is_some_and(|h| {
                ["objects", "trees", "groups"]
                    .iter()
                    .any(|k| h.contains_key(*k))
            });
        let aura = t.get("aura").and_then(|a| a.as_table()).is_some_and(|a| {
            a.contains_key("scale")
                || a.contains_key("max")
                || a.get("targets").and_then(|x| x.as_str()) == Some("objects")
        });
        held || aura || numbers.iter().any(|(n, ..)| t.contains_key(*n))
    }
    match v {
        toml::Value::Table(t) => t.iter().any(|(k, x)| {
            let here = match (k.as_str(), x) {
                ("buffs", toml::Value::Table(all)) => {
                    all.values().any(|b| b.as_table().is_some_and(is_buff))
                }
                ("buff", toml::Value::Table(one)) => is_buff(one),
                _ => false,
            };
            here || toml_uses_object_buffs(x)
        }),
        toml::Value::Array(a) => a.iter().any(toml_uses_object_buffs),
        _ => false,
    }
}

pub fn lua_feature_diagnostics(mod_dir: &Path, qm_features: &[String]) -> Vec<ManifestDiagnostic> {
    let files = patch_file_texts(mod_dir);
    let check = |text: Option<&str>| toml_feature_diagnostics(mod_dir, qm_features, text);
    if matches!(files.as_slice(), [] | [_]) && files.iter().all(|(name, _)| name == "qm.toml") {
        return check(files.first().map(|(_, text)| text.as_str()));
    }
    // Several files: checked as one, since what one names may stand in another. Each file's own
    // findings then say which file a finding is about.
    let mut out = check(Some(&joined_patch_files(&files)));
    let mut own: Vec<(&str, Vec<String>)> = files
        .iter()
        .map(|(name, text)| {
            let found = check(Some(text));
            (name.as_str(), found.into_iter().map(|d| d.message).collect())
        })
        .collect();
    let places = |m: &str| m.replace(|c: char| c.is_ascii_digit(), "");
    for d in out.iter_mut().filter(|d| d.message.contains("qm.toml")) {
        let mut take = |same: &dyn Fn(&str) -> bool| {
            own.iter_mut().find_map(|(name, found)| {
                let at = found.iter().position(|m| same(m))?;
                Some(found.remove(at).replace("qm.toml", name))
            })
        };
        // An entry's number counts from the first file, so it may differ in its own file.
        d.message = take(&|m| m == d.message)
            .or_else(|| take(&|m| places(m) == places(&d.message)))
            .unwrap_or_else(|| d.message.replace("qm.toml", "the patch files"));
    }
    out
}

/// The mod's patch files (`qm.toml`, then `qm/*.toml`) by their path in the mod, with their text.
fn patch_file_texts(mod_dir: &Path) -> Vec<(String, String)> {
    qm_core::patch::loader::dir_patch_files(mod_dir)
        .iter()
        .filter_map(|p| {
            let name = p.strip_prefix(mod_dir).unwrap_or(p).to_string_lossy();
            Some((name.replace('\\', "/"), fs::read_to_string(p).ok()?))
        })
        .collect()
}

/// The patch files' tables as one file: lists one after the other, tables key by key.
fn joined_patch_files(files: &[(String, String)]) -> String {
    let mut all = toml::Table::new();
    for (_, text) in files {
        let Ok(doc) = toml::from_str::<toml::Table>(text) else {
            continue;
        };
        for (key, value) in doc {
            match (all.get_mut(&key), value) {
                (Some(toml::Value::Table(old)), toml::Value::Table(new)) => old.extend(new),
                (Some(toml::Value::Array(old)), toml::Value::Array(new)) => old.extend(new),
                (_, value) => {
                    all.insert(key, value);
                }
            }
        }
    }
    toml::to_string(&all).unwrap_or_default()
}

/// The findings of `lua_feature_diagnostics` with `patches` as the text of `qm.toml`.
fn toml_feature_diagnostics(
    mod_dir: &Path,
    qm_features: &[String],
    patches: Option<&str>,
) -> Vec<ManifestDiagnostic> {
    let patch_text = || patches.map(str::to_string).ok_or(());
    let toml_text = |file: &str| match file {
        "qm.toml" => patch_text(),
        other => fs::read_to_string(mod_dir.join(other)).map_err(|_| ()),
    };
    let lua: Vec<String> = walkdir::WalkDir::new(mod_dir)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("lua"))
        })
        // LuaJIT loads a file with a non-UTF-8 byte, so it is checked too.
        .filter_map(|e| fs::read(e.path()).ok())
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .collect();
    let uses = |api: &str| lua.iter().any(|t| t.contains(api));
    let listed = |f: &str| qm_features.iter().any(|x| x == f);
    let mut out = Vec::new();
    if uses("QM.Events") && !listed("events") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Events. Add \"events\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.1.0 has no events, and the mod would load without its handlers.".to_string(),
        ));
    }
    let faction = faction_value(mod_dir);
    // The file as written, for the checks of its layout.
    let written: Option<toml::Value> = fs::read_to_string(mod_dir.join("faction.toml"))
        .ok()
        .and_then(|t| toml::from_str(t.trim_start_matches('\u{feff}')).ok());
    // A key at the top level or in either side's half.
    let sides = |f: &toml::Value| -> Vec<toml::Value> {
        [Some(f), f.get("allied"), f.get("axis")]
            .into_iter()
            .flatten()
            .cloned()
            .collect()
    };
    let has = |key: &str| {
        faction
            .as_ref()
            .is_some_and(|f| sides(f).iter().any(|h| h.get(key).is_some()))
    };
    // A faction's [[ordnance]] and [[explosions]] need the feature too.
    if (has("ordnance") || has("explosions")) && !listed("ordnance") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has [[ordnance]] or [[explosions]]. Add \"ordnance\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.0 cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    // A faction's [[skills]] need "skills" (or "ordnance").
    if has("skills") && !listed("skills") && !listed("ordnance") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has [[skills]]. Add \"skills\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks class skills work through only for a mod that lists it, and one older than 2.2.0 cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    // A faction's [ranks], and [sprites] entries with a size.
    if has("ranks") && !listed("ranks") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has [ranks]. Add \"ranks\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    let sized = faction
        .as_ref()
        .and_then(|f| f.get("sprites"))
        .and_then(|s| s.as_table())
        .is_some_and(|t| t.values().any(|v| v.is_table()));
    if sized && !listed("faction_sprite_sizes") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a [sprites] entry with a size or a place. Add \"faction_sprite_sizes\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    // [units.<unit>] for the units added in 2.4.0, and keep_game.
    let units: Vec<toml::Table> = faction
        .as_ref()
        .map(|f| {
            sides(f)
                .iter()
                .filter_map(|h| h.get("units").and_then(|u| u.as_table()).cloned())
                .collect()
        })
        .unwrap_or_default();
    let new_units = units.iter().any(|u| {
        u.iter().any(|(k, v)| {
            qm_schema::faction::vanilla::UNITS_2_4_0.contains(&k.as_str())
                || v.get("keep_game").is_some()
                || v.get("copy_from")
                    .and_then(|c| c.as_str())
                    .is_some_and(|c| qm_schema::faction::vanilla::UNITS_2_4_0.contains(&c))
        })
    });
    if new_units && !listed("faction_unit_tags") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml dresses a unit added in QuarterMaster 2.4.0 (grunt, ss, fj, feld, luft, jager, vg, crew, frie) or has keep_game. Add \"faction_unit_tags\" to \"qm_features\" in mod.json: an older QuarterMaster cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    // Crews: [units.tank_crew], a bailout frame, QM.Crews.
    let crews = qm_schema::faction::vanilla::CREWS_FEATURE;
    let bailout = |t: &toml::Value| {
        let frames = |v: &toml::Value| {
            v.get("frames")
                .and_then(|f| f.as_table())
                .is_some_and(|f| f.keys().any(|k| k.eq_ignore_ascii_case("bailout")))
                || v.get("folder")
                    .and_then(|f| f.as_str())
                    .and_then(|f| fs::read_dir(mod_dir.join(f)).ok())
                    .is_some_and(|files| {
                        files.flatten().any(|e| {
                            let p = e.path();
                            p.file_stem()
                                .is_some_and(|s| s.eq_ignore_ascii_case("bailout"))
                                && p.extension().and_then(|x| x.to_str()).is_some_and(|x| {
                                    qm_schema::faction::vanilla::IMAGE_EXTS
                                        .iter()
                                        .any(|i| x.eq_ignore_ascii_case(i))
                                })
                        })
                    })
        };
        frames(t)
            || t.get("variants")
                .and_then(|v| v.as_array())
                .is_some_and(|vs| vs.iter().any(frames))
    };
    let crew_art = units.iter().any(|u| {
        u.iter().any(|(k, v)| {
            qm_schema::faction::vanilla::CREW_UNITS.contains(&k.as_str()) || bailout(v)
        })
    }) || faction.as_ref().is_some_and(|f| {
        // A class's look, with the frame or for tank_crew.
        sides(f)
            .iter()
            .filter_map(|h| h.get("classes").and_then(|c| c.as_table()))
            .flat_map(|c| c.values())
            .any(|c| {
                bailout(c)
                    || c.get("units")
                        .and_then(|u| u.as_array())
                        .is_some_and(|u| {
                            u.iter().filter_map(|x| x.as_str()).any(|x| {
                                qm_schema::faction::vanilla::CREW_UNITS.contains(&x)
                            })
                        })
            })
    });
    if crew_art && !listed(crews) {
        out.push(ManifestDiagnostic::warning(
            "faction.toml dresses tank_crew or draws a bailout frame. Add \"crews\" to \"qm_features\" in mod.json: an older QuarterMaster cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    if (uses("QM.Crews") || uses("crew_bailed_out") || uses("qmUnit")) && !listed(crews) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Crews, the crew_bailed_out event or soldier.qmUnit. Add \"crews\" to \"qm_features\" in mod.json: QuarterMaster marks crews leaving their vehicles only for a mod that lists it.".to_string(),
        ));
    }
    // own_size on a unit.
    let own_size = units
        .iter()
        .any(|u| u.values().any(|v| v.get("own_size").is_some()));
    if own_size && !listed("unit_own_size") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has own_size on a unit. Add \"unit_own_size\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    // [[ordnance]] reskins of the game's grenades.
    let tables = |key: &str| -> Vec<toml::Value> {
        faction
            .iter()
            .flat_map(|f| sides(f))
            .filter_map(|h| h.get(key).and_then(|v| v.as_array()).cloned())
            .flatten()
            .collect()
    };
    let ordnance = tables("ordnance");
    if ordnance.iter().any(|o| o.get("reskin").is_some()) && !listed("grenade_reskins") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has an [[ordnance]] reskin. Add \"grenade_reskins\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.2 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    // backdrop and sprite_icon on a faction's skill buttons.
    let framed = |t: &toml::Value| t.get("backdrop").is_some() || t.get("sprite_icon").is_some();
    let backdrops = tables("skills").iter().any(framed)
        || ordnance.iter().filter_map(|o| o.get("skill")).any(framed);
    if backdrops && !listed("skill_backdrops") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a skill with backdrop or sprite_icon. Add \"skill_backdrops\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.2 cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    // [intro], [ranks] promotion_skill and the weapon traits.
    let has = |table: &str, key: &str| {
        faction
            .as_ref()
            .and_then(|f| f.get(table))
            .is_some_and(|t| t.get(key).is_some())
    };
    let kinds: toml::Table = faction
        .as_ref()
        .and_then(|f| f.get("weapon_kinds"))
        .and_then(|k| k.as_table())
        .cloned()
        .unwrap_or_default();
    let later = [
        (
            faction.as_ref().is_some_and(|f| f.get("intro").is_some()),
            "faction_intro",
            "faction.toml has [intro]",
        ),
        (
            has("ranks", "promotion_skill"),
            "promotion_skill",
            "faction.toml has [ranks] promotion_skill",
        ),
        (
            tables("weapons").iter().chain(kinds.values()).any(|w| {
                ["heavy_hits", "suppressed", "reveal_chance"]
                    .iter()
                    .any(|k| w.get(*k).is_some())
            }),
            "weapon_traits",
            "faction.toml has a weapon or kind with heavy_hits, suppressed or reveal_chance",
        ),
        (
            !kinds.is_empty()
                || tables("weapons").iter().any(|w| {
                    [
                        "kind",
                        "ammo",
                        "when_empty",
                        "casing",
                        "pellets",
                        "tracer",
                        "miss_morale",
                        "breaks_trees",
                        "vehicle_burst",
                        "gibs",
                        "armor_hit",
                        "close_range",
                        "counts_as",
                        "night_sight",
                        "fires",
                        "fires_chance",
                        "fires_ammo",
                        "replaces_pickup",
                    ]
                    .iter()
                    .any(|k| w.get(*k).is_some())
                }),
            "weapon_kinds",
            "faction.toml has [weapon_kinds], or a weapon with kind, replaces_pickup or a behaviour key other than heavy_hits, suppressed and reveal_chance",
        ),
        (
            written
                .as_ref()
                .is_some_and(|f| f.get("allied").is_some_and(|v| v.is_table()) || f.get("axis").is_some_and(|v| v.is_table())),
            "faction_sides",
            "faction.toml has an [allied] or [axis] half",
        ),
        (
            written.as_ref().is_some_and(|f| {
                f.get("faction").is_some()
                    || ["allied", "axis"]
                        .iter()
                        .any(|s| f.get(*s).is_some_and(|h| h.get("id").is_some()))
            }),
            "faction_blocks",
            "faction.toml has [[faction]] blocks, or a side with its own id",
        ),
        (
            ordnance
                .iter()
                .any(|o| o.get("replaces").is_some() || o.get("sides").is_some()),
            "ordnance_replaces",
            "faction.toml has an [[ordnance]] entry with replaces or sides",
        ),
        (
            ordnance.iter().any(|o| {
                o.get("explosion")
                    .and_then(|e| e.as_str())
                    .is_some_and(|e| qm_schema::faction::vanilla::GAME_EFFECTS.contains(&e))
            }),
            "ordnance_effects",
            "faction.toml has an [[ordnance]] explosion that is one of the game's grenade effects",
        ),
        (
            // A drone's speed goes with loiter_ordnance, an aircraft's with aircraft_ordnance.
            ordnance.iter().any(|o| {
                o.get("speed").is_some()
                    && !matches!(o.get("kind").and_then(|k| k.as_str()), Some("loiter" | "lands"))
            }),
            "ordnance_speed",
            "faction.toml has an [[ordnance]] speed",
        ),
    ];
    for (used, feature, what) in later {
        if used && !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "{what}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.2 cannot read it and would leave the whole faction out."
            )));
        }
    }
    let weapon_key = |keys: &[&str]| {
        tables("weapons")
            .iter()
            .chain(kinds.values())
            .any(|w| keys.iter().any(|k| w.get(*k).is_some()))
    };
    let newer = [
        (
            weapon_key(&["prone"]),
            "weapon_prone",
            "faction.toml has a weapon or kind with prone",
        ),
        (
            weapon_key(&["melee_damage", "melee_skill", "melee_defense"]),
            "weapon_melee",
            "faction.toml has a weapon or kind with melee_damage, melee_skill or melee_defense",
        ),
        (
            weapon_key(&["vehicle_damage"]),
            "vehicle_damage",
            "faction.toml has a weapon or kind with vehicle_damage",
        ),
        (
            faction
                .as_ref()
                .and_then(|f| f.get("pools"))
                .and_then(|p| p.as_table())
                .is_some_and(|p| {
                    p.iter().any(|(name, e)| {
                        qm_schema::faction::vanilla::is_item_pool(name)
                            || e.get("weights").is_some()
                            || e.get("only").is_some()
                    })
                }),
            "item_pools",
            "faction.toml has an item pool ([pools.loot], [pools.ammo_loot], [pools.supply]) or a pool with weights or only",
        ),
        (
            faction
                .as_ref()
                .is_some_and(|f| f.get("strings").is_some()),
            "strings",
            "faction.toml has [strings]",
        ),
        (
            faction.as_ref().is_some_and(|f| f.get("buffs").is_some())
                || weapon_key(&["buff"])
                || tables("skills").iter().any(|s| s.get("buff").is_some())
                || faction
                    .as_ref()
                    .and_then(|f| f.get("classes"))
                    .and_then(|c| c.as_table())
                    .is_some_and(|c| c.values().any(|v| v.get("buff").is_some())),
            "buffs",
            "faction.toml has [buffs], or a weapon, kind, skill or class with buff",
        ),
        (
            tables("vehicles").iter().any(|v| {
                ["stats", "scale", "deflect", "deflect_behind", "swap", "dismounts"]
                    .iter()
                    .any(|k| v.get(*k).is_some())
            }) || tables("vehicle_variants")
                .iter()
                .any(|v| v.get("dismounts").is_some()),
            "vehicles",
            "faction.toml has a vehicle with stats, scale, deflect, deflect_behind, swap or dismounts",
        ),
        (
            tables("ordnance").iter().any(|o| {
                ["wall_immune", "wall_pass", "wall_pass_range"]
                    .iter()
                    .any(|k| o.get(*k).is_some())
            }),
            "ordnance_walls",
            "faction.toml has an [[ordnance]] wall_immune, wall_pass or wall_pass_range",
        ),
        (
            tables("ordnance").iter().any(|o| o.get("scatter").is_some()),
            "ordnance_scatter",
            "faction.toml has an [[ordnance]] scatter",
        ),
        (
            tables("ordnance")
                .iter()
                .any(|o| o.get("vehicle_damage").is_some()),
            "ordnance_vehicle_damage",
            "faction.toml has an [[ordnance]] vehicle_damage",
        ),
        (
            faction.as_ref().is_some_and(|f| f.get("perks").is_some()),
            "perks",
            "faction.toml has [perks]",
        ),
        (
            faction.as_ref().is_some_and(|f| f.get("abilities").is_some()),
            "abilities",
            "faction.toml has [abilities]",
        ),
        (
            faction.as_ref().is_some_and(|f| f.get("conditions").is_some()),
            "conditions",
            "faction.toml has [conditions]",
        ),
        (
            !tables("vehicle_variants").is_empty()
                || tables("vehicles").iter().any(|v| v.get("weight").is_some()),
            "vehicle_variants",
            "faction.toml has [[vehicle_variants]] or a vehicle's weight",
        ),
    ];
    for (used, feature, what) in newer {
        if used && !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "{what}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 cannot read it and would leave the whole faction out."
            )));
        }
    }
    let newest = [
        (
            tables("vehicles")
                .iter()
                .chain(tables("vehicle_variants").iter())
                .any(|v| v.get("overlays").is_some()),
            "vehicle_overlays",
            "faction.toml has a vehicle's overlays",
        ),
        (
            tables("vehicles")
                .iter()
                .chain(tables("vehicle_variants").iter())
                .any(|v| v.get("fires").is_some()),
            "vehicle_shots",
            "faction.toml has a vehicle's fires",
        ),
        (
            tables("vehicles")
                .iter()
                .chain(tables("vehicle_variants").iter())
                .any(|v| v.get("turrets").is_some()),
            "vehicle_turrets",
            "faction.toml has a vehicle's turrets",
        ),
        (
            ordnance
                .iter()
                .any(|o| o.get("kind").and_then(|k| k.as_str()) == Some("lands")),
            qm_schema::faction::vanilla::AIRCRAFT_FEATURE,
            "faction.toml has an aircraft ([[ordnance]] kind = \"lands\")",
        ),
    ];
    for (used, feature, what) in newest {
        if used && !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "{what}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out."
            )));
        }
    }
    // qm.toml [sprites.<name>] rules that move, turn or mirror an image.
    let placed = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("sprites").and_then(|s| s.as_table()).cloned())
        .is_some_and(|t| {
            t.values().filter_map(|v| v.as_table()).any(|r| {
                ["offset", "rotate", "flip", "draw_size"]
                    .iter()
                    .any(|k| r.contains_key(*k))
            })
        });
    // qm.toml [sprites.<name>]: a name the game doesn't have, unless the rule says new.
    if let Some(rules) = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("sprites").and_then(|s| s.as_table()).cloned())
    {
        let mut variants = false;
        for (name, rule) in &rules {
            let new = rule.get("new").and_then(|v| v.as_bool()) == Some(true);
            if !new
                && !qm_schema::faction::vanilla::is_image(name)
                && !qm_schema::faction::is_building_image(name)
            {
                out.push(ManifestDiagnostic::warning(format!(
                    "qm.toml: [sprites.{name}]: {}. A rule for a new image of the mod's takes new = true.",
                    qm_schema::faction::vanilla::no_such_image(name)
                )));
            }
            if rule.get("variants").is_some() || rule.get("weight").is_some() {
                variants = true;
                out.extend(sprite_variant_diagnostics(mod_dir, name, rule));
            }
        }
        if variants && !listed(qm_schema::faction::vanilla::MAP_VARIANTS_FEATURE) {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has a [sprites] rule with variants. Add \"map_variants\" to \"qm_features\" in mod.json: QuarterMaster draws variants only for a mod that lists it, and one older than 2.4.0 ignores them.".to_string(),
            ));
        }
    }
    let faction_variants = faction
        .as_ref()
        .and_then(|f| f.get("sprites"))
        .and_then(|s| s.as_table())
        .is_some_and(|t| {
            t.values()
                .any(|v| v.get("variants").is_some() || v.get("weight").is_some())
        });
    if faction_variants && !listed(qm_schema::faction::vanilla::MAP_VARIANTS_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a [sprites] entry with variants. Add \"map_variants\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    let faction_new = faction
        .as_ref()
        .and_then(|f| f.get("sprites"))
        .and_then(|s| s.as_table())
        .is_some_and(|t| t.values().any(|v| v.get("new").is_some()));
    if faction_new && !listed("new_images") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a [sprites] entry with new. Add \"new_images\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    if placed && !listed("sprite_transforms") {
        out.push(ManifestDiagnostic::warning(
            "qm.toml has a [sprites] rule with offset, rotate, flip or draw_size. Add \"sprite_transforms\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.0 would ignore them and draw the image out of place.".to_string(),
        ));
    }
    // qm.toml [pools]: checked as a faction's are, and they need item_pools.
    let qm_pools = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("pools").cloned());
    if let Some(pools) = qm_pools {
        match pools.try_into::<std::collections::BTreeMap<String, qm_schema::faction::PoolEdit>>() {
            Ok(table) => {
                let (_, diags) = qm_schema::faction::check_pools(&table);
                for d in diags {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [pools]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("item_pools") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [pools]. Add \"item_pools\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks item pools work through only for a mod that lists it, and one older than 2.3.0 ignores [pools].".to_string(),
            ));
        }
    }
    // qm.toml [strings].
    let qm_strings = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("strings").cloned());
    if let Some(strings) = qm_strings {
        match strings
            .try_into::<std::collections::BTreeMap<String, qm_schema::faction::StringEdit>>()
        {
            Ok(table) => {
                let (_, diags) = qm_schema::faction::check_strings(&table);
                for d in diags {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [strings]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("strings") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [strings]. Add \"strings\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [strings].".to_string(),
            ));
        }
    }
    // qm.toml [buffs].
    let qm_buffs = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("buffs").cloned());
    if let Some(buffs) = qm_buffs {
        match buffs.try_into::<std::collections::BTreeMap<String, qm_schema::faction::BuffDef>>() {
            Ok(table) => {
                let (_, diags) = qm_schema::faction::check_buffs(&table);
                for d in diags {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [buffs]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("buffs") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [buffs]. Add \"buffs\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [buffs].".to_string(),
            ));
        }
    }
    // qm.toml [vehicles].
    let qm_doc = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok());
    let qm_vehicles = qm_doc.as_ref().and_then(|q| q.get("vehicles").cloned());
    if let Some(vehicles) = qm_vehicles {
        match vehicles
            .try_into::<std::collections::BTreeMap<String, qm_schema::faction::VehicleTweak>>()
        {
            Ok(table) => {
                let (_, diags) = qm_schema::faction::check_vehicles(&table);
                for d in diags {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
                let wrecks: Vec<(&String, &String)> = table
                    .iter()
                    .filter_map(|(tag, t)| t.wreck.as_ref().map(|w| (tag, w)))
                    .collect();
                for (tag, w) in &wrecks {
                    let rel = w.replace('\\', "/");
                    if !rel.split('/').any(|c| c == "..") && !mod_dir.join(&rel).is_file() {
                        out.push(ManifestDiagnostic::warning(format!(
                            "qm.toml: vehicles.{tag}.wreck: there is no file {rel} in the mod; the game's wreck stays."
                        )));
                    }
                }
                if !wrecks.is_empty() && !listed("vehicle_wrecks") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has a vehicle wreck. Add \"vehicle_wrecks\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 ignores wreck.".to_string(),
                    ));
                }
                let mut overlays = false;
                for (tag, t) in &table {
                    for (i, o) in t.overlays.iter().flatten().enumerate() {
                        let rel = o.file.replace('\\', "/");
                        if !rel.split('/').any(|c| c == "..") && !mod_dir.join(&rel).is_file() {
                            out.push(ManifestDiagnostic::warning(format!(
                                "qm.toml: vehicles.{tag}.overlays[{i}].file: there is no file {rel} in the mod; that overlay is left out."
                            )));
                        }
                    }
                    overlays |= t.overlays.is_some();
                    for (i, tu) in t.turrets.iter().flatten().enumerate() {
                        let Some(rel) = tu.file.as_deref().map(|f| f.replace('\\', "/")) else {
                            continue;
                        };
                        if !rel.split('/').any(|c| c == "..") && !mod_dir.join(&rel).is_file() {
                            out.push(ManifestDiagnostic::warning(format!(
                                "qm.toml: vehicles.{tag}.turrets[{i}].file: there is no file {rel} in the mod; the turret is drawn without a picture."
                            )));
                        }
                    }
                }
                if overlays && !listed("vehicle_overlays") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has vehicle overlays. Add \"vehicle_overlays\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that draw them only for a mod that lists it, and one older than 2.4.0 ignores overlays.".to_string(),
                    ));
                }
                // fires: a bare id is one of this qm.toml's [[ordnance]], a thrown, rifle or launcher one.
                let own: Vec<toml::Value> = qm_doc
                    .as_ref()
                    .and_then(|q| q.get("ordnance"))
                    .and_then(|o| o.as_array())
                    .cloned()
                    .unwrap_or_default();
                let mut fires = false;
                let guns = table.iter().flat_map(|(tag, t)| {
                    let own = t
                        .fires
                        .as_deref()
                        .map(|id| (format!("vehicles.{tag}.fires"), id, true));
                    let turrets =
                        t.turrets
                            .iter()
                            .flatten()
                            .enumerate()
                            .filter_map(move |(i, tu)| {
                                let id = tu.gun.as_ref()?.fires.as_deref()?;
                                Some((format!("vehicles.{tag}.turrets[{i}].gun.fires"), id, false))
                            });
                    own.into_iter().chain(turrets)
                });
                for (at, id, vehicle) in guns {
                    let id = id.trim();
                    fires |= vehicle;
                    if id.is_empty() || id.contains(':') {
                        continue;
                    }
                    match own
                        .iter()
                        .find(|o| o.get("id").and_then(|v| v.as_str()) == Some(id))
                    {
                        Some(o) => {
                            let kind = o.get("kind").and_then(|k| k.as_str()).unwrap_or("thrown");
                            if !matches!(kind, "thrown" | "rifle" | "launcher") {
                                out.push(ManifestDiagnostic::error(format!(
                                    "qm.toml: {at}: [[ordnance]] {id} is kind = \"{kind}\"; a gun fires a thrown one (lobbed; impact = true makes it go off where it lands), a rifle one or a launcher one (both fly flat)."
                                )));
                            }
                        }
                        None => out.push(ManifestDiagnostic::warning(format!(
                            "qm.toml: {at}: \"{id}\" is not an [[ordnance]] id in this qm.toml; give another mod's as \"<mod id>:<id>\", or the gun fires {}.",
                            if vehicle { "the game's shot" } else { "nothing" }
                        ))),
                    }
                }
                if fires && !listed("vehicle_shots") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has a vehicle's fires. Add \"vehicle_shots\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks a gun's shot is taken through only for a mod that lists it, and one older than 2.4.0 ignores fires.".to_string(),
                    ));
                }
                if table.values().any(|t| t.turrets.is_some()) && !listed("vehicle_turrets") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has vehicle turrets. Add \"vehicle_turrets\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that draw them only for a mod that lists it, and one older than 2.4.0 ignores turrets.".to_string(),
                    ));
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [vehicles]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("vehicles") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [vehicles]. Add \"vehicles\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [vehicles].".to_string(),
            ));
        }
    }
    // qm.toml [perks].
    let qm_perks = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("perks").cloned());
    if let Some(perks) = qm_perks {
        match perks.try_into::<std::collections::BTreeMap<String, qm_schema::faction::PerkDef>>() {
            Ok(table) => {
                for d in qm_schema::faction::check_perks(&table) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [perks]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("perks") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [perks]. Add \"perks\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [perks].".to_string(),
            ));
        }
    }
    // qm.toml [abilities].
    let qm_abilities = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("abilities").cloned());
    if let Some(abilities) = qm_abilities {
        match abilities
            .try_into::<std::collections::BTreeMap<String, qm_schema::faction::AbilityDef>>()
        {
            Ok(table) => {
                for d in qm_schema::faction::check_abilities(&table) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
                for (key, a) in &table {
                    if let Some(d) = a.ordnance.as_deref().and_then(|o| {
                        not_called_in(patches, &format!("abilities.{key}.ordnance"), "an ability", o)
                    }) {
                        out.push(d);
                    }
                }
                if table.values().any(|a| a.ordnance.is_some()) && !listed("ordnance") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has an ability that calls in ordnance. Add \"ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the click hook ordnance is called in through only for a mod that lists it.".to_string(),
                    ));
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [abilities]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("abilities") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [abilities]. Add \"abilities\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [abilities].".to_string(),
            ));
        }
    }
    // qm.toml [conditions].
    let qm_conditions = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("conditions").cloned());
    if let Some(conditions) = qm_conditions {
        match conditions
            .try_into::<std::collections::BTreeMap<String, qm_schema::faction::ConditionDef>>()
        {
            Ok(table) => {
                for d in qm_schema::faction::check_conditions(&table) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
                for (key, c) in &table {
                    for (i, o) in c.ordnance.iter().enumerate() {
                        out.extend(not_called_in(
                            patches,
                            &format!("conditions.{key}.ordnance[{i}]"),
                            "a condition",
                            &o.id,
                        ));
                    }
                }
                if table.values().any(|c| !c.ordnance.is_empty()) && !listed("ordnance") {
                    out.push(ManifestDiagnostic::warning(
                        "qm.toml has a condition that calls in ordnance. Add \"ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks ordnance needs only for a mod that lists it.".to_string(),
                    ));
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [conditions]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("conditions") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [conditions]. Add \"conditions\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 ignores [conditions].".to_string(),
            ));
        }
    }
    // qm.toml [map], and every place list: the files they name, and the feature.
    let qm_whole = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok());
    if let Some(q) = &qm_whole {
        out.extend(faction_tables_in_qm_toml(q));
    }
    // Map types ([map_types]): checked, their files in the mod, and the feature listed. Their
    // keys are what [map] types and [campaign]'s builders may name.
    let map_types_feature = qm_schema::faction::vanilla::MAP_TYPES_FEATURE;
    let mut map_type_keys: Vec<String> = Vec::new();
    if let Some(types) = qm_whole.as_ref().and_then(|q| q.get("map_types").cloned()) {
        match types
            .try_into::<std::collections::BTreeMap<String, qm_schema::faction::maps::MapTypeDef>>()
        {
            Ok(types) => {
                map_type_keys = types.keys().cloned().collect();
                let exists = |rel: &str| mod_dir.join(rel).is_file();
                let mut diags = Vec::new();
                qm_schema::faction::maps::check_map_types("map_types", &types, &exists, &mut diags);
                for d in diags {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [map_types]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed(map_types_feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "qm.toml has [map_types]. Add \"{map_types_feature}\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks a map type's rooftops and objects need only for a mod that lists it, and one older than 2.4.0 ignores [map_types]."
            )));
        }
    }
    if qm_whole
        .as_ref()
        .and_then(|q| q.get("map"))
        .and_then(|m| m.get("types"))
        .is_some()
        && !listed(map_types_feature)
    {
        out.push(ManifestDiagnostic::warning(format!(
            "qm.toml has [map] types. Add \"{map_types_feature}\" to \"qm_features\" in mod.json: one older than 2.4.0 ignores them."
        )));
    }
    if (uses("QM.Maps") || uses("map_type_built")) && !listed(map_types_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Maps or the map_type_built event. Add \"{map_types_feature}\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks a map type's rooftops and objects need only for a mod that lists it, and one older than 2.4.0 does not have it."
        )));
    }
    if let Some(q) = &qm_whole {
        if let Some(map) = q.get("map").cloned() {
            match map.try_into::<qm_schema::faction::QmMapDef>() {
                Ok(def) => {
                    for d in qm_schema::faction::check_map(&def, &map_type_keys) {
                        out.push(ManifestDiagnostic {
                            message: format!("qm.toml: {}", d.message),
                            ..d
                        });
                    }
                }
                Err(e) => out.push(ManifestDiagnostic::error(format!(
                    "qm.toml [map]: {}",
                    e.to_string().trim_end()
                ))),
            }
        }
        let mut places: Vec<(String, &toml::Value)> = Vec::new();
        for table in ["conditions", "abilities"] {
            for (key, entry) in q
                .get(table)
                .and_then(|t| t.as_table())
                .into_iter()
                .flatten()
            {
                for (i, p) in entry
                    .get("place")
                    .and_then(|p| p.as_array())
                    .into_iter()
                    .flatten()
                    .enumerate()
                {
                    places.push((format!("{table}.{key}.place[{i}]"), p));
                }
                if let Some(target) = entry
                    .get("objective")
                    .and_then(|o| o.get("target"))
                    .filter(|t| t.is_table())
                {
                    places.push((format!("{table}.{key}.objective.target"), target));
                }
            }
        }
        for (i, p) in q
            .get("map")
            .and_then(|m| m.get("place"))
            .and_then(|p| p.as_array())
            .into_iter()
            .flatten()
            .enumerate()
        {
            places.push((format!("map.place[{i}]"), p));
        }
        for (label, p) in &places {
            for k in ["image", "destroyed"] {
                let Some(v) = p.get(k).and_then(|v| v.as_str()) else {
                    continue;
                };
                let rel = v.replace('\\', "/");
                let lower = rel.to_ascii_lowercase();
                let is_file = qm_schema::faction::vanilla::IMAGE_EXTS
                    .iter()
                    .any(|e| lower.ends_with(&format!(".{e}")));
                if is_file && !rel.split('/').any(|c| c == "..") && !mod_dir.join(&rel).is_file() {
                    out.push(ManifestDiagnostic::warning(format!(
                        "qm.toml: {label}.{k}: there is no file {rel} in the mod; the game's image stays."
                    )));
                }
            }
        }
        if !places.is_empty() && !listed("placed_objects") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml puts objects on the map (place or [map]). Add \"placed_objects\" to \"qm_features\" in mod.json: QuarterMaster draws a placed object's own image only for a mod that lists it, and one older than 2.4.0 ignores place.".to_string(),
            ));
        }
    }
    // qm.toml [[ordnance]] and [[explosions]]: checked and compiled as a faction's are.
    let qm_table = qm_whole;
    let qm_ordnance = qm_table.as_ref().and_then(|q| q.get("ordnance").cloned());
    let qm_explosions = qm_table.as_ref().and_then(|q| q.get("explosions").cloned());
    if qm_ordnance.is_some() || qm_explosions.is_some() {
        let id = mod_dir
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let (_, diags) = qm_schema::faction::check_mod_ordnance(
            &id,
            mod_dir,
            qm_explosions.as_ref(),
            qm_ordnance.as_ref(),
        );
        out.extend(diags);
        if !listed("ordnance_tables") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [[ordnance]] or [[explosions]]. Add \"ordnance_tables\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 ignores them.".to_string(),
            ));
        }
        let entries: Vec<toml::Value> = qm_ordnance
            .as_ref()
            .and_then(|o| o.as_array().cloned())
            .unwrap_or_default();
        for (keys, feature) in [
            (
                &["wall_immune", "wall_pass", "wall_pass_range"][..],
                "ordnance_walls",
            ),
            (&["scatter"][..], "ordnance_scatter"),
            (&["speed"][..], "ordnance_speed"),
            (&["vehicle_damage"][..], "ordnance_vehicle_damage"),
            (&["guided"][..], qm_schema::faction::vanilla::GUIDED_FEATURE),
        ] {
            // A drone's speed and guided go with loiter_ordnance (its own hook flies it), an
            // aircraft's speed with aircraft_ordnance.
            let drone_key = keys == ["speed"] || keys == ["guided"];
            let air_key = keys == ["speed"];
            if entries
                .iter()
                .filter(|o| !drone_key || o.get("kind").and_then(|k| k.as_str()) != Some("loiter"))
                .filter(|o| !air_key || o.get("kind").and_then(|k| k.as_str()) != Some("lands"))
                .any(|o| keys.iter().any(|k| o.get(*k).is_some()))
                && !listed(feature)
            {
                out.push(ManifestDiagnostic::warning(format!(
                    "qm.toml has an [[ordnance]] {}. Add \"{feature}\" to \"qm_features\" in mod.json: QuarterMaster adds its hooks only for a mod that lists it.",
                    keys.join(", ")
                )));
            }
        }
        let effect = entries.iter().any(|o| {
            o.get("explosion")
                .and_then(|e| e.as_str())
                .is_some_and(|e| qm_schema::faction::vanilla::GAME_EFFECTS.contains(&e))
        });
        if effect && !listed("ordnance_effects") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has an [[ordnance]] explosion that is one of the game's grenade effects. Add \"ordnance_effects\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.2.2 does not know them.".to_string(),
            ));
        }
        let loiter = qm_schema::faction::vanilla::LOITER_FEATURE;
        if entries
            .iter()
            .any(|o| o.get("kind").and_then(|k| k.as_str()) == Some("loiter"))
            && !listed(loiter)
        {
            out.push(ManifestDiagnostic::warning(format!(
                "qm.toml has a drone ([[ordnance]] kind = \"loiter\"). Add \"{loiter}\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that flies it only for a mod that lists it."
            )));
        }
        let air = qm_schema::faction::vanilla::AIRCRAFT_FEATURE;
        if entries
            .iter()
            .any(|o| o.get("kind").and_then(|k| k.as_str()) == Some("lands"))
            && !listed(air)
        {
            out.push(ManifestDiagnostic::warning(format!(
                "qm.toml has an aircraft ([[ordnance]] kind = \"lands\"). Add \"{air}\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that draws it only for a mod that lists it."
            )));
        }
    }
    // qm.toml icons that name a file: the file is there, and the feature listed.
    let mut icon_files = Vec::new();
    for table in ["perks", "abilities", "conditions"] {
        for (key, entry) in qm_table
            .as_ref()
            .and_then(|q| q.get(table))
            .and_then(|t| t.as_table())
            .into_iter()
            .flatten()
        {
            if let Some(icon) = entry
                .get("icon")
                .and_then(|v| v.as_str())
                .filter(|i| qm_schema::faction::icon_is_file(i))
            {
                let rel = icon.replace('\\', "/");
                if rel.split('/').any(|c| c == "..") || !mod_dir.join(&rel).is_file() {
                    out.push(ManifestDiagnostic::error(format!(
                        "qm.toml: [{table}.{key}] icon: there is no file {rel} in the mod"
                    )));
                }
                icon_files.push(format!("[{table}.{key}]"));
            }
        }
    }
    if !icon_files.is_empty() && !listed("icon_files") {
        out.push(ManifestDiagnostic::warning(format!(
            "qm.toml: {} take an icon from a file. Add \"icon_files\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 reads an icon only as an image in the game.",
            icon_files.join(", ")
        )));
    }
    // Condition images ([conditions.<id>] sprites), in qm.toml and a faction: qm.toml's files
    // are there, and the feature listed.
    let condition_sprites = |doc: Option<&toml::Value>| -> Vec<(String, toml::Table)> {
        doc.and_then(|d| d.get("conditions"))
            .and_then(|t| t.as_table())
            .into_iter()
            .flatten()
            .filter_map(|(k, c)| {
                c.get("sprites")
                    .and_then(|s| s.as_table())
                    .map(|s| (k.clone(), s.clone()))
            })
            .collect()
    };
    let qm_sprites = condition_sprites(qm_table.as_ref());
    for (key, sprites) in &qm_sprites {
        for (name, v) in sprites {
            let file = match v {
                toml::Value::String(s) => Some(s.as_str()),
                toml::Value::Table(t) => t.get("file").and_then(|f| f.as_str()),
                _ => None,
            };
            let Some(file) = file else { continue };
            let rel = file.replace('\\', "/");
            if rel.split('/').any(|c| c == "..") || !mod_dir.join(&rel).is_file() {
                out.push(ManifestDiagnostic::error(format!(
                    "qm.toml: [conditions.{key}] sprites.{name}: there is no file {rel} in the mod"
                )));
            }
        }
    }
    if !listed("condition_sprites") {
        if !qm_sprites.is_empty() {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has a condition with sprites. Add \"condition_sprites\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 leaves them out and shows the game's images.".to_string(),
            ));
        }
        if !condition_sprites(faction.as_ref()).is_empty() {
            out.push(ManifestDiagnostic::warning(
                "faction.toml has a condition with sprites. Add \"condition_sprites\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
            ));
        }
    }
    // Where blocks on conditions ([conditions.<id>] where), in qm.toml and a faction.
    let has_where = |doc: Option<&toml::Value>| {
        doc.and_then(|d| d.get("conditions"))
            .and_then(|t| t.as_table())
            .is_some_and(|t| t.values().any(|c| c.get("where").is_some()))
    };
    if !listed("campaign_where") {
        if has_where(qm_table.as_ref()) {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has a condition with a where block. Add \"campaign_where\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 draws it everywhere in the Campaign.".to_string(),
            ));
        }
        if has_where(faction.as_ref()) {
            out.push(ManifestDiagnostic::warning(
                "faction.toml has a condition with a where block. Add \"campaign_where\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
            ));
        }
        // The other tables that take one; a file whose conditions were named above is asked once.
        for (file, doc) in [
            ("qm.toml", qm_table.as_ref()),
            ("faction.toml", faction.as_ref()),
        ] {
            let tables: Vec<String> = doc
                .and_then(|d| d.as_table())
                .into_iter()
                .flatten()
                .filter(|(_, v)| toml_has_key(v, &["where"]))
                .map(|(k, _)| format!("[{k}]"))
                .collect();
            if !tables.is_empty() && !has_where(doc) {
                out.push(ManifestDiagnostic::warning(format!(
                    "{file} has a where block in {}. Add \"campaign_where\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 reads no where blocks.",
                    tables.join(", ")
                )));
            }
        }
    }
    // Call-ins through the battle and the places squad and line, in qm.toml and a faction.
    let has_call_ins = |doc: Option<&toml::Value>| {
        doc.and_then(|d| d.get("conditions"))
            .and_then(|t| t.as_table())
            .is_some_and(|t| {
                t.values().any(|c| {
                    c.get("ordnance")
                        .and_then(|o| o.as_array())
                        .is_some_and(|list| {
                            list.iter().any(|o| {
                                ["every", "first", "times", "by"]
                                    .iter()
                                    .any(|k| o.get(k).is_some())
                                    || o.get("at")
                                        .and_then(|a| a.as_str())
                                        .is_some_and(|a| a == "squad" || a == "line")
                            })
                        })
                })
            })
    };
    if !listed("condition_call_ins") {
        if has_call_ins(qm_table.as_ref()) {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has a condition's call-ins through the battle (every, first, times, by, or at squad or line). Add \"condition_call_ins\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read them and leaves the condition out.".to_string(),
            ));
        }
        if has_call_ins(faction.as_ref()) {
            out.push(ManifestDiagnostic::warning(
                "faction.toml has a condition's call-ins through the battle (every, first, times, by, or at squad or line). Add \"condition_call_ins\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read them and would leave the whole faction out.".to_string(),
            ));
        }
    }
    // The enemy's waves ([[waves]]), in qm.toml and a faction: checked, and the feature listed.
    if let Some(waves) = qm_table.as_ref().and_then(|q| q.get("waves").cloned()) {
        match waves.try_into::<Vec<qm_schema::faction::WaveDef>>() {
            Ok(list) => {
                for d in qm_schema::faction::check_waves(&list) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [[waves]]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed(qm_schema::faction::vanilla::WAVES_FEATURE) {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [[waves]]. Add \"wave_tables\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that leave the game's own soldiers out only for a mod that lists it, and one older than 2.4.0 ignores [[waves]].".to_string(),
            ));
        }
    }
    if faction.as_ref().is_some_and(|f| f.get("waves").is_some())
        && !listed(qm_schema::faction::vanilla::WAVES_FEATURE)
    {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has [[waves]]. Add \"wave_tables\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    if uses("QM.Waves") && !listed(qm_schema::faction::vanilla::WAVES_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Waves. Add \"wave_tables\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not have it.".to_string(),
        ));
    }
    // Civilians ([[civilians]]), in qm.toml and a faction: checked, and the feature listed.
    let civ = qm_schema::faction::vanilla::CIVILIANS_FEATURE;
    if let Some(list) = qm_table.as_ref().and_then(|q| q.get("civilians").cloned()) {
        match list.try_into::<Vec<qm_schema::faction::CiviliansDef>>() {
            Ok(list) => {
                for d in qm_schema::faction::check_civilians(&list, mod_dir) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [[civilians]]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed(civ) {
            out.push(ManifestDiagnostic::warning(format!(
                "qm.toml has [[civilians]]. Add \"{civ}\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that draws them only for a mod that lists it, and one older than 2.4.0 ignores [[civilians]]."
            )));
        }
    }
    if faction
        .as_ref()
        .is_some_and(|f| f.get("civilians").is_some())
        && !listed(civ)
    {
        out.push(ManifestDiagnostic::warning(format!(
            "faction.toml has [[civilians]]. Add \"{civ}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read them and would leave the whole faction out."
        )));
    }
    if uses("QM.Civilians") && !listed(civ) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Civilians. Add \"{civ}\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that draws them only for a mod that lists it, and one older than 2.4.0 does not have it."
        )));
    }
    // Structures: a structures.toml, or QM.Structures in the Lua.
    let structures = qm_schema::structures::STRUCTURES_FEATURE;
    let has_file = mod_dir
        .join(qm_schema::structures::STRUCTURES_FILE)
        .is_file();
    if (has_file || uses("QM.Structures")) && !listed(structures) {
        let what = if has_file {
            "The mod has a structures.toml"
        } else {
            "The mod's Lua uses QM.Structures"
        };
        out.push(ManifestDiagnostic::warning(format!(
            "{what}. Add \"{structures}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not read structure profiles."
        )));
    }
    // Sound lines: [sound_lines] in qm.toml (checked here, with its files) or faction.toml, a
    // sounds.toml (checked by the directory lint), or QM.Sounds in the Lua.
    let sound = qm_schema::sounds::SOUND_LINES_FEATURE;
    let qm_lines = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|q| q.get("sound_lines").cloned());
    if let Some(v) = &qm_lines {
        let (lines, mut diags) = qm_schema::sounds::parse_lines("qm.toml [sound_lines]", v);
        qm_schema::sounds::check_lines("qm.toml [sound_lines]", &lines, Some(mod_dir), &mut diags);
        out.extend(diags);
    }
    let why = if qm_lines.is_some() {
        Some("qm.toml has [sound_lines]")
    } else if faction
        .as_ref()
        .is_some_and(|f| f.get("sound_lines").is_some())
    {
        Some("faction.toml has [sound_lines]")
    } else if mod_dir.join(qm_schema::sounds::SOUNDS_FILE).is_file() {
        Some("The mod has a sounds.toml")
    } else if uses("QM.Sounds") {
        Some("The mod's Lua uses QM.Sounds")
    } else {
        None
    };
    if let Some(what) = why.filter(|_| !listed(sound)) {
        out.push(ManifestDiagnostic::warning(format!(
            "{what}. Add \"{sound}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not play sound lines, and leaves a faction with them out."
        )));
    }
    // Resources ([resources], costs and drains), in qm.toml and a faction: checked, and the
    // feature listed.
    out.extend(resource_diagnostics(
        qm_table.as_ref(),
        faction.as_ref(),
        &listed,
        uses("QM.Resources"),
    ));
    // Guided ordnance: the steering hook comes only for a mod that lists the feature.
    let guided = qm_schema::faction::vanilla::GUIDED_FEATURE;
    if ordnance.iter().any(|o| {
        o.get("guided").is_some() && o.get("kind").and_then(|k| k.as_str()) != Some("loiter")
    }) && !listed(guided)
    {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has an [[ordnance]] guided. Add \"guided_ordnance\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    let loiter = qm_schema::faction::vanilla::LOITER_FEATURE;
    if ordnance
        .iter()
        .any(|o| o.get("kind").and_then(|k| k.as_str()) == Some("loiter"))
        && !listed(loiter)
    {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a drone ([[ordnance]] kind = \"loiter\"). Add \"loiter_ordnance\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    let air = qm_schema::faction::vanilla::AIRCRAFT_FEATURE;
    if ((uses("QM.Ordnance") && uses("\"lands\"")) || uses("QM.Air")) && !listed(air) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua registers or calls in an aircraft (kind = \"lands\", QM.Air). Add \"aircraft_ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that draws it only for a mod that lists it.".to_string(),
        ));
    }
    if uses("QM.Ordnance") && uses("\"loiter\"") && !listed(loiter) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua registers a drone (kind = \"loiter\"). Add \"loiter_ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that flies it only for a mod that lists it.".to_string(),
        ));
    }
    if uses("QM.Ordnance") && uses("guided") && !listed(guided) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua registers ordnance with guided. Add \"guided_ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that steers a guided round only for a mod that lists it.".to_string(),
        ));
    }
    // Campaign maps ([campaign]), in qm.toml and a faction: checked, qm.toml's image files are
    // there, and the feature listed.
    if let Some(campaign) = qm_table.as_ref().and_then(|q| q.get("campaign").cloned()) {
        match campaign.try_into::<qm_schema::faction::CampaignDef>() {
            Ok(def) => {
                for d in qm_schema::faction::check_campaign(&def, &map_type_keys) {
                    out.push(ManifestDiagnostic {
                        message: format!("qm.toml: {}", d.message),
                        ..d
                    });
                }
                for (i, m) in def.maps.iter().enumerate() {
                    for (name, v) in &m.sprites {
                        let Some(file) = v.file() else { continue };
                        let rel = file.replace('\\', "/");
                        if rel.split('/').any(|c| c == "..") || !mod_dir.join(&rel).is_file() {
                            out.push(ManifestDiagnostic::error(format!(
                                "qm.toml: [campaign] maps[{i}] sprites.{name}: there is no file {rel} in the mod"
                            )));
                        }
                    }
                }
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [campaign]: {}",
                e.to_string().trim_end()
            ))),
        }
        if !listed("campaign_maps") {
            out.push(ManifestDiagnostic::warning(
                "qm.toml has [campaign]. Add \"campaign_maps\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 ignores [campaign].".to_string(),
            ));
        }
    }
    if faction
        .as_ref()
        .is_some_and(|f| f.get("campaign").is_some())
        && !listed("campaign_maps")
    {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has [campaign]. Add \"campaign_maps\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 cannot read it and would leave the whole faction out.".to_string(),
        ));
    }
    // A Campaign of another length: its own feature, for the step hooks.
    let sets_length = |t: Option<&toml::Value>| {
        t.and_then(|c| c.as_table())
            .is_some_and(|c| c.contains_key("length") || c.contains_key("days"))
    };
    if (sets_length(qm_table.as_ref().and_then(|q| q.get("campaign")))
        || sets_length(faction.as_ref().and_then(|f| f.get("campaign"))))
        && !listed("campaign_length")
    {
        out.push(ManifestDiagnostic::warning(
            "[campaign] sets length or days. Add \"campaign_length\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that end the war at another step only for a mod that lists it, and a QuarterMaster older than 2.6.0 cannot read the keys.".to_string(),
        ));
    }
    if uses("QM.Campaign.setLength") && !listed("campaign_length") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Campaign.setLength. Add \"campaign_length\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that end the war at another step only for a mod that lists it, and one older than 2.6.0 has no setLength.".to_string(),
        ));
    }
    if (uses("QM.Campaign") || uses("map_built")) && !listed("campaign_maps") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Campaign or the map_built event. Add \"campaign_maps\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 has neither.".to_string(),
        ));
    }
    // Era weapons: hand-to-hand weapons, reloads, muzzle smoke, volleys, impact explosions.
    const ERA_KEYS: &[&str] = &[
        "ranged",
        "charge",
        "reload_time",
        "muzzle_smoke",
        "volley_stagger",
        "impact",
        "solid_shot",
        "volley",
    ];
    let era_weapon = |t: &toml::Value| ERA_KEYS[..5].iter().any(|k| t.get(*k).is_some());
    let era_faction = faction.as_ref().is_some_and(|f| {
        sides(f).iter().any(|h| {
            h.get("weapons")
                .and_then(|w| w.as_array())
                .is_some_and(|a| a.iter().any(era_weapon))
                || h.get("weapon_kinds")
                    .and_then(|w| w.as_table())
                    .is_some_and(|t| t.values().any(era_weapon))
                || h.get("explosions")
                    .and_then(|e| e.as_array())
                    .is_some_and(|a| {
                        a.iter()
                            .any(|e| e.get("impact").is_some() || e.get("solid_shot").is_some())
                    })
                || h.get("abilities")
                    .and_then(|a| a.as_table())
                    .is_some_and(|t| t.values().any(|a| a.get("volley").is_some()))
        })
    });
    // qm.toml: an impact explosion or a volley ability.
    let era_qm = qm_table.as_ref().is_some_and(|q| {
        q.get("explosions")
            .and_then(|e| e.as_array())
            .is_some_and(|a| {
                a.iter()
                    .any(|e| e.get("impact").is_some() || e.get("solid_shot").is_some())
            })
            || q.get("abilities")
                .and_then(|a| a.as_table())
                .is_some_and(|t| t.values().any(|a| a.get("volley").is_some()))
    });
    if era_qm && !listed("era_weapons") {
        out.push(ManifestDiagnostic::warning(
            "qm.toml has an impact explosion or a volley ability. Add \"era_weapons\" to \"qm_features\" in mod.json: an older QuarterMaster cannot read them.".to_string(),
        ));
    }
    if era_faction && !listed("era_weapons") {
        out.push(ManifestDiagnostic::warning(
            "faction.toml has a weapon with ranged, charge, reload_time, muzzle_smoke or volley_stagger, an impact explosion or a volley ability. Add \"era_weapons\" to \"qm_features\" in mod.json: an older QuarterMaster cannot read them and would leave the whole faction out.".to_string(),
        ));
    }
    // impact is an impact grenade's key too; an impact explosion is solid_shot's or a weapon's.
    // The soldier_fired event comes with combat_events too.
    let fired = uses("soldier_fired") && !listed("combat_events");
    let era_lua = ERA_KEYS[..5].iter().any(|k| uses(&format!("{k} =")))
        || uses("solid_shot")
        || fired
        || uses("Weapons.volley");
    if era_lua
        && (uses("QM.Weapons") || uses("QM.Explosions") || fired)
        && !listed("era_weapons")
    {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses a hand-to-hand weapon, reload_time, muzzle_smoke, a volley, an impact explosion or the soldier_fired event. Add \"era_weapons\" to \"qm_features\" in mod.json: QuarterMaster adds their hooks only for a mod that lists it.".to_string(),
        ));
    }
    if (uses("QM.Conditions") || uses("condition_start")) && !listed("conditions") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Conditions or the condition_start event. Add \"conditions\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has neither.".to_string(),
        ));
    }
    if uses("QM.Abilities") && !listed("abilities") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Abilities. Add \"abilities\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has no QM.Abilities.".to_string(),
        ));
    }
    if (uses("QM.Perks") || uses("perk_gained")) && !listed("perks") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Perks or the perk_gained event. Add \"perks\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has neither.".to_string(),
        ));
    }
    let combat = [
        "soldier_killed",
        "vehicle_destroyed",
        "promoted",
        "skill_level",
        "battle_won",
        "battle_lost",
    ]
    .iter()
    .any(|e| uses(&format!("\"{e}\"")) || uses(&format!("'{e}'")));
    if combat && !listed("combat_events") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua listens for a combat event (soldier_killed, vehicle_destroyed, promoted, skill_level, battle_won or battle_lost). Add \"combat_events\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 never sends them, and the handlers would wait for nothing.".to_string(),
        ));
    }
    if uses("QM.Ribbons") && !listed("ribbons") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Ribbons. Add \"ribbons\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.5.0 has no QM.Ribbons.".to_string(),
        ));
    }
    if (uses("\"soldier_spawned\"") || uses("'soldier_spawned'")) && !listed("soldier_events") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua listens for soldier_spawned. Add \"soldier_events\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.5.0 never sends it, and the handler would wait for nothing.".to_string(),
        ));
    }
    if uses("QM.Save") && !listed("mod_save") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Save. Add \"mod_save\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 has no QM.Save, so nothing the mod keeps would reach the save.".to_string(),
        ));
    }
    // QuarterMaster's own buff numbers, anywhere a buff is written or in the Lua.
    let qm_numbers: Vec<&str> = qm_schema::faction::vanilla::QM_BUFF_STATS
        .iter()
        .map(|(n, ..)| *n)
        // 3.1.0's, with a feature of its own below.
        .filter(|n| *n != "morale_per_second")
        .collect();
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .is_some_and(|v| toml_has_key(&v, &qm_numbers))
    });
    let in_lua = uses("QM.Buffs.plates")
        || uses("QM.Buffs.refill")
        || qm_numbers
            .iter()
            .any(|n| uses(&format!("{n} =")) || uses(&format!("{n}=")));
    if (in_toml || in_lua) && !listed(qm_schema::faction::vanilla::BUFF_NUMBERS_FEATURE) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's buffs use QuarterMaster's buff numbers ({}). Add \"buff_numbers\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them and turns the buff down, and the hooks they work through are added only for a mod that lists it.",
            qm_numbers.join(", ")
        )));
    }
    // move_bonus and burst_bonus, anywhere a buff is written or in the Lua: their hooks.
    let move_burst = ["move_bonus", "burst_bonus"];
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .is_some_and(|v| toml_has_key(&v, &move_burst))
    });
    let in_lua = move_burst
        .iter()
        .any(|n| uses(&format!("{n} =")) || uses(&format!("{n}=")));
    if (in_toml || in_lua)
        && !listed("buffs")
        && !listed(qm_schema::faction::vanilla::BUFF_NUMBERS_FEATURE)
    {
        out.push(ManifestDiagnostic::warning(
            "The mod's buffs use move_bonus or burst_bonus. Add \"buffs\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that make them work in every mode and below 0 only for a mod that lists it; without them the game's rule holds (move_bonus in Trench mode only, both only above 0).".to_string(),
        ));
    }
    // Auras and held_by, anywhere a buff is written or in the Lua.
    let reach = ["aura", "held_by"];
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .is_some_and(|v| toml_has_key_outside_place(&v, &reach))
    });
    let in_lua = reach
        .iter()
        .any(|n| uses(&format!("{n} =")) || uses(&format!("{n}=")));
    if (in_toml || in_lua) && !listed(qm_schema::faction::vanilla::BUFF_AURAS_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod's buffs use aura or held_by. Add \"buff_auras\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them; it leaves them out of a qm.toml or Lua buff and turns a faction.toml buff down.".to_string(),
        ));
    }
    // Buffs on objects: in a buff written in qm.toml or faction.toml, or the Lua's own words.
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .is_some_and(|v| toml_uses_object_buffs(&v))
    });
    let in_lua = [
        "damage_per_second",
        "blast_resist",
        "targets = \"objects\"",
        "targets=\"objects\"",
    ]
    .iter()
    .any(|n| uses(n));
    let object_feature = qm_schema::faction::vanilla::OBJECT_BUFFS_FEATURE;
    if (in_toml || in_lua) && !listed(object_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's buffs are held by objects or give objects numbers (held_by objects, trees or groups; aura scale, max or targets = \"objects\"; cover, sight, blast_resist, burns, damage_per_second). Add \"{object_feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.6.0 does not know them; it leaves them out of a qm.toml or Lua buff and turns a faction.toml buff down."
        )));
    }
    // Map type groups, in qm.toml.
    let groups = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|v| v.get("map_types").and_then(|m| m.as_table()).cloned())
        .is_some_and(|types| {
            types.values().any(|t| {
                ["groups", "fixed", "areas"]
                    .iter()
                    .any(|k| t.get(k).is_some())
            })
        });
    let groups_feature = qm_schema::faction::vanilla::MAP_GROUPS_FEATURE;
    if groups && !listed(groups_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's map types have groups, fixed or areas. Add \"{groups_feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.6.0 does not know them and leaves the whole map type out."
        )));
    }
    // Particle and decal layers.
    for (api, feature) in [
        (
            "QM.Particles",
            qm_schema::faction::vanilla::PARTICLES_FEATURE,
        ),
        ("QM.Decals", qm_schema::faction::vanilla::DECALS_FEATURE),
    ] {
        if uses(api) && !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "The mod's Lua uses {api}. Add \"{feature}\" to \"qm_features\" in mod.json: QuarterMaster draws its layer through the game's loop only for a mod that lists it, and one older than 3.0.0 does not have it."
            )));
        }
    }
    let layers = qm_schema::faction::vanilla::DRAW_LAYERS_FEATURE;
    let draw_layers = [
        qm_schema::faction::vanilla::PARTICLES_FEATURE,
        qm_schema::faction::vanilla::DECALS_FEATURE,
        layers,
    ];
    let takes =
        |l: &str| uses(&format!("QM.Draw.take(\"{l}\"")) || uses(&format!("QM.Draw.take('{l}'"));
    if !listed(layers)
        && (uses("QM.Draw.at(")
            || uses("QM.Draw.run(")
            || ["soldiers", "animals", "vehicles", "planes"]
                .into_iter()
                .any(takes))
    {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua takes the soldiers, animals, vehicles or planes with QM.Draw, or uses QM.Draw.at or QM.Draw.run. Add \"{layers}\" to \"qm_features\" in mod.json: QuarterMaster adds their hooks only for a mod that lists it, and versions before 3.3.0 do not have them."
        )));
    } else if uses("QM.Draw") && !draw_layers.iter().any(|f| listed(f)) {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Draw. Add \"particles\", \"decals\" or \"draw_layers\" to \"qm_features\" in mod.json, for the layers it takes: QuarterMaster wraps the game's loops only for a mod that lists them.".to_string(),
        ));
    }
    // Obstacles: QM.Obstacles in the Lua, or a group's mark with obstacle.
    let marks = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
        .and_then(|v| v.get("map_types").cloned())
        .is_some_and(|v| toml_has_key(&v, &["obstacle"]));
    let obstacles = qm_schema::faction::vanilla::OBSTACLES_FEATURE;
    // Zones and spawn zones: on a map type's areas and pieces, in [[spawn_zones]] or the Lua.
    let qm_toml = patch_text()
        .ok()
        .and_then(|t| toml::from_str::<toml::Value>(&t).ok());
    let map_types = qm_toml.as_ref().and_then(|v| v.get("map_types"));
    let carries = |key: &str| map_types.is_some_and(|v| toml_has_key(v, &[key]));
    if let Some(list) = qm_toml.as_ref().and_then(|v| v.get("spawn_zones").cloned()) {
        match list.try_into::<Vec<qm_schema::faction::ground::SpawnZoneDef>>() {
            Ok(list) => {
                let mut d = Vec::new();
                qm_schema::faction::ground::check_spawn_zones(&list, &mut d);
                out.extend(d.into_iter().map(|d| ManifestDiagnostic {
                    message: format!("qm.toml: {}", d.message),
                    ..d
                }));
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [[spawn_zones]]: {}",
                e.to_string().trim_end()
            ))),
        }
    }
    let spawn_zones = qm_schema::faction::vanilla::SPAWN_ZONES_FEATURE;
    if (carries("spawns")
        || uses("QM.Spawns")
        || qm_toml
            .as_ref()
            .is_some_and(|v| v.get("spawn_zones").is_some()))
        && !listed(spawn_zones)
    {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod has spawn zones. Add \"{spawn_zones}\" to \"qm_features\" in mod.json: a QuarterMaster older than 3.0.0 does not have them."
        )));
    }
    let zones = qm_schema::faction::vanilla::ZONES_FEATURE;
    // "zone" beside spawns' own keys names a zone; a table is one.
    let has_zone = map_types.is_some_and(|v| {
        fn table_zone(v: &toml::Value) -> bool {
            match v {
                toml::Value::Table(t) => t
                    .iter()
                    .any(|(k, x)| (k == "zone" && x.is_table()) || table_zone(x)),
                toml::Value::Array(a) => a.iter().any(table_zone),
                _ => false,
            }
        }
        table_zone(v)
    });
    if (has_zone || uses("QM.Zones") || uses("zone_taken")) && !listed(zones) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod has zones. Add \"{zones}\" to \"qm_features\" in mod.json: QuarterMaster draws them only for a mod that lists it, and one older than 3.0.0 does not have them."
        )));
    }
    if carries("objective") && !listed(qm_schema::faction::vanilla::OBJECTIVES_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod's map types have objectives. Add \"objectives\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that pays an objective's XP only for a mod that lists it.".to_string(),
        ));
    }
    if (marks || uses("QM.Obstacles")) && !listed(obstacles) {
        let what = if marks {
            "The mod's map types mark obstacles"
        } else {
            "The mod's Lua uses QM.Obstacles"
        };
        out.push(ManifestDiagnostic::warning(format!(
            "{what}. Add \"{obstacles}\" to \"qm_features\" in mod.json: the game's steering goes round them only for a mod that lists it, and a QuarterMaster older than 3.0.0 does not have them."
        )));
    }
    // A condition's game numbers, darkness and blocks, in qm.toml, faction.toml or the Lua.
    let cond_keys = ["bc_mods", "darkness", "blocks"];
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .and_then(|v| v.get("conditions").cloned())
            .is_some_and(|v| toml_has_key(&v, &cond_keys))
    });
    let in_lua = uses("QM.Conditions")
        && cond_keys
            .iter()
            .any(|n| uses(&format!("{n} =")) || uses(&format!("{n}=")));
    if (in_toml || in_lua) && !listed(qm_schema::faction::vanilla::CONDITION_KEYS_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod's battle conditions use bc_mods, darkness or blocks. Add \"condition_keys\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them, and the night hook darkness needs is added only for a mod that lists it.".to_string(),
        ));
    }
    // A condition's objective, in qm.toml, faction.toml or the Lua.
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .and_then(|v| v.get("conditions").cloned())
            .is_some_and(|v| toml_has_key(&v, &["objective"]))
    });
    let in_lua = uses("QM.Objectives") || uses("objective_met") || uses("objective_failed");
    if (in_toml || in_lua) && !listed(qm_schema::faction::vanilla::OBJECTIVES_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod has objectives. Add \"objectives\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that pays an objective's XP only for a mod that lists it, and one older than 2.4.0 ignores objective.".to_string(),
        ));
    }
    // An ability's reveal, heal, reinforce and uses.
    let ability_keys = ["reveal", "heal", "reinforce", "uses"];
    let in_toml = ["qm.toml", "faction.toml"].iter().any(|f| {
        toml_text(f)
            .ok()
            .and_then(|t| toml::from_str::<toml::Value>(&t).ok())
            .and_then(|v| v.get("abilities").cloned())
            .is_some_and(|v| toml_has_key(&v, &ability_keys))
    });
    let in_lua = uses("QM.Abilities")
        && ability_keys
            .iter()
            .any(|n| uses(&format!("{n} =")) || uses(&format!("{n}=")));
    if (in_toml || in_lua) && !listed(qm_schema::faction::vanilla::ABILITY_KINDS_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod's commander abilities use reveal, heal, reinforce or uses. Add \"ability_kinds\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them, and the click hook a heal or reinforcements on a clicked spot needs is added only for a mod that lists it.".to_string(),
        ));
    }
    // Unit variants and class looks: in faction.toml (either side's half too) or the Lua.
    let in_toml = faction_value(mod_dir).is_some_and(|v| {
        let halves = [Some(&v), v.get("allied"), v.get("axis")];
        halves.into_iter().flatten().any(|h| {
            h.get("units")
                .is_some_and(|u| toml_has_key(u, &["variants"]))
                || h.get("classes")
                    .is_some_and(|c| toml_has_key(c, &["folder", "frames"]))
        })
    });
    // QM.Art.launcher and QM.Art.hold alone are held launchers, below.
    let art_lua = [
        "variant",
        "class_look",
        "base",
        "image",
        "name",
        "pick",
        "deco",
    ]
    .iter()
    .any(|n| uses(&format!("QM.Art.{n}")));
    if (in_toml || art_lua) && !listed(qm_schema::faction::vanilla::UNIT_ART_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod has unit variants or class looks. Add \"unit_art\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them and turns the faction down, and the hook that draws a soldier with his own look is added only for a mod that lists it or a faction that has them.".to_string(),
        ));
    }
    // Held launchers: [launchers] or a hold point in faction.toml (either side's half too), or
    // QM.Art.launcher and QM.Art.hold in the Lua.
    let held_toml = faction_value(mod_dir).is_some_and(|v| {
        v.get("launchers").is_some()
            || [Some(&v), v.get("allied"), v.get("axis")]
                .into_iter()
                .flatten()
                .any(|h| {
                    ["units", "classes"]
                        .iter()
                        .any(|k| h.get(*k).is_some_and(|u| toml_has_key(u, &["hold"])))
                })
    });
    let held_lua = uses("QM.Art.launcher") || uses("QM.Art.hold");
    if (held_toml || held_lua) && !listed(qm_schema::faction::vanilla::HELD_LAUNCHERS_FEATURE) {
        out.push(ManifestDiagnostic::warning(
            "The mod draws launchers over its soldiers ([launchers], hold points, QM.Art.launcher or QM.Art.hold). Add \"held_launchers\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 does not know them and turns the faction down, and the hook that draws them is added only for a mod that lists it or a faction that has [launchers].".to_string(),
        ));
    }
    if uses("QM.Vehicles.variant") && !listed("vehicle_variants") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua adds vehicle variants. Add \"vehicle_variants\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that draws a variant's images only for a mod that lists it, and one older than 2.3.0 has no variants.".to_string(),
        ));
    }
    // An aircraft's overlays (kind "lands") are not a vehicle's: with one in the Lua, only
    // QM.Vehicles.set or .variant says the overlays are a vehicle's.
    let vehicle_overlays = uses("QM.Vehicles")
        && uses("overlays")
        && (!uses("\"lands\"") || uses("QM.Vehicles.set") || uses("QM.Vehicles.variant"));
    if vehicle_overlays && !listed("vehicle_overlays") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua gives vehicles overlays. Add \"vehicle_overlays\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that draw them only for a mod that lists it, and one older than 2.4.0 has no overlays.".to_string(),
        ));
    }
    // The key set (`fires = ...`), not the word in a comment.
    let sets_fires = regex::Regex::new(r"\bfires\s*=")
        .map(|r| lua.iter().any(|t| r.is_match(t)))
        .unwrap_or(false);
    if uses("QM.Vehicles") && sets_fires && !listed("vehicle_shots") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua gives a vehicle fires. Add \"vehicle_shots\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks a gun's shot is taken through only for a mod that lists it, and one older than 2.4.0 has no fires.".to_string(),
        ));
    }
    if (uses("turret_fired") || (uses("QM.Vehicles") && uses("turrets")))
        && !listed("vehicle_turrets")
    {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua gives vehicles turrets or listens for turret_fired. Add \"vehicle_turrets\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks that draw turrets only for a mod that lists it, and one older than 2.4.0 has no turrets.".to_string(),
        ));
    }
    if uses("vehicle_fired") && !listed("vehicle_shots") && !listed("vehicle_overlays") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua listens for vehicle_fired. Add \"vehicle_shots\" to \"qm_features\" in mod.json: QuarterMaster adds the hook that sends it only for a mod that lists it (or vehicle_overlays), and one older than 2.4.0 never sends it.".to_string(),
        ));
    }
    if (uses("QM.Vehicles") || uses("vehicle_spawned")) && !listed("vehicles") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Vehicles or the vehicle_spawned event. Add \"vehicles\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has neither.".to_string(),
        ));
    }
    if uses("QM.Buffs") && !listed("buffs") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Buffs. Add \"buffs\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has no QM.Buffs.".to_string(),
        ));
    }
    if uses("QM.Strings") && !listed("strings") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Strings. Add \"strings\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.3.0 has no QM.Strings.".to_string(),
        ));
    }
    if uses("QM.Language") && !listed("language") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Language. Add \"language\" to \"qm_features\" in mod.json: a QuarterMaster older than 3.1.0 has no QM.Language.".to_string(),
        ));
    }
    if uses("QM.Pools") && !listed("item_pools") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Pools. Add \"item_pools\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks item pools work through only for a mod that lists it, and one older than 2.3.0 has no QM.Pools.".to_string(),
        ));
    }
    if uses("QM.Skills") && !listed("skills") && !listed("ordnance") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Skills. Add \"skills\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks a fourth skill works through only for a mod that lists it, and one older than 2.2.0 has no fourth skill.".to_string(),
        ));
    }
    if uses("QM.Ordnance") && uses("wall_pass") && !listed("ordnance_walls") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua registers ordnance with wall_pass. Add \"ordnance_walls\" to \"qm_features\" in mod.json: QuarterMaster adds the wall hook only for a mod that lists it, and one older than 2.3.0 has none.".to_string(),
        ));
    }
    if uses("QM.Ordnance") && uses("vehicle_damage") && !listed("ordnance_vehicle_damage") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Ordnance and names vehicle_damage. If an ordnance has it, add \"ordnance_vehicle_damage\" to \"qm_features\" in mod.json: QuarterMaster adds its hooks only for a mod that lists it, and one older than 2.4.0 has none.".to_string(),
        ));
    }
    if (uses("QM.Ordnance") || uses("QM.Explosions")) && !listed("ordnance") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Ordnance or QM.Explosions. Add \"ordnance\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks ordnance works through only for a mod that lists it, and one older than 2.2.0 has no ordnance.".to_string(),
        ));
    }
    if uses("QM.Weapons") && !listed("weapon_kinds") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Weapons. Add \"weapon_kinds\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks weapon behaviour works through only for a mod that lists it, and one older than 2.2.2 has no QM.Weapons.".to_string(),
        ));
    }
    let tall = qm_schema::faction::vanilla::TALL_MAPS_FEATURE;
    let has_tall = map_types.and_then(|v| v.as_table()).is_some_and(|t| {
        t.values().any(|m| {
            m.get("height")
                .and_then(|h| h.as_integer())
                .is_some_and(|h| h > 720)
        })
    });
    if has_tall && !listed(tall) {
        out.push(ManifestDiagnostic::info(format!(
            "The mod has a map taller than the game's 720. The generator fills all of it, but a battle stays in the top 720 unless a mod moves the camera and the fighting down, or \"{tall}\" in \"qm_features\" has QuarterMaster do it (3.1.0)."
        )));
    }
    // QM.Maps is another module.
    let uses_map = regex::Regex::new(r"\bQM\.Map\b")
        .map(|r| lua.iter().any(|t| r.is_match(t)))
        .unwrap_or(false);
    if uses_map && !listed("placed_objects") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Map. Add \"placed_objects\" to \"qm_features\" in mod.json: QuarterMaster draws a placed object's own image only for a mod that lists it, and one older than 2.4.0 has no QM.Map.".to_string(),
        ));
    }
    if uses("QM.Sprites") && !listed("sprite_sizes") {
        out.push(ManifestDiagnostic::warning(
            "The mod's Lua uses QM.Sprites. Add \"sprite_sizes\" to \"qm_features\" in mod.json: a QuarterMaster older than 1.8.0 has no QM.Sprites.".to_string(),
        ));
    }
    let ui = qm_schema::faction::vanilla::UI_FEATURE;
    if uses("QM.UI") && !listed(ui) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.UI. Add \"{ui}\" to \"qm_features\" in mod.json: a QuarterMaster older than 3.2.0 has no QM.UI."
        )));
    }
    out.extend(body_diagnostics(
        qm_toml.as_ref(),
        faction.as_ref(),
        &listed,
        uses("QM.Bodies"),
    ));
    let mod_files = qm_schema::faction::vanilla::MOD_FILES_FEATURE;
    if uses("QM.Files") && !listed(mod_files) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Files. Add \"{mod_files}\" to \"qm_features\" in mod.json: versions of QuarterMaster before 3.3.0 have no QM.Files."
        )));
    }
    let camera = qm_schema::faction::vanilla::CAMERA_FEATURE;
    if uses("QM.Camera") && !listed(camera) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Camera. Add \"{camera}\" to \"qm_features\" in mod.json: QuarterMaster keeps the screen and the map apart only for a mod that lists it, and one older than 3.1.0 has no QM.Camera."
        )));
    }
    let damage = qm_schema::faction::vanilla::DAMAGE_HOOK_FEATURE;
    if uses("QM.Damage") && !listed(damage) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Damage. Add \"{damage}\" to \"qm_features\" in mod.json: QuarterMaster asks it about the game's wounds only for a mod that lists it, and one older than 3.1.0 has no QM.Damage."
        )));
    }
    let orders = qm_schema::faction::vanilla::AI_ORDERS_FEATURE;
    let ground_orders = qm_toml.as_ref().is_some_and(|v| {
        fn has(v: &toml::Value) -> bool {
            match v {
                toml::Value::Table(t) => t.iter().any(|(k, x)| {
                    k == "retake"
                        || (k == "orders" && (x.is_table() || x.as_str() == Some("patrol")))
                        || (k == "side" && x.as_str() == Some("allied") && t.contains_key("units"))
                        || has(x)
                }),
                toml::Value::Array(a) => a.iter().any(has),
                _ => false,
            }
        }
        ["map_types", "spawn_zones"]
            .iter()
            .any(|k| v.get(*k).is_some_and(has))
    });
    // 3.1.0's keys, wherever qm.toml or faction.toml holds them.
    let both = [qm_toml.as_ref(), faction.as_ref()];
    let has = |keys: &[&str]| both.iter().flatten().any(|v| toml_has_key(v, keys));
    let guns = both.iter().flatten().any(|v| {
        fn gun(v: &toml::Value) -> bool {
            match v {
                toml::Value::Table(t) => t.iter().any(|(k, x)| {
                    k == "fixed_gun"
                        || (k == "gun" && (x.get("crew").is_some() || x.get("flame").is_some()))
                        || (k == "dismounts" && x.get("gibs").is_some())
                        || gun(x)
                }),
                toml::Value::Array(a) => a.iter().any(gun),
                _ => false,
            }
        }
        gun(v)
    });
    let fires = both.iter().flatten().any(|v| {
        fn fire(v: &toml::Value) -> bool {
            match v {
                toml::Value::Table(t) => {
                    t.get("object").and_then(|o| o.as_str()) == Some("fire") || t.values().any(fire)
                }
                toml::Value::Array(a) => a.iter().any(fire),
                _ => false,
            }
        }
        fire(v)
    });
    let weapon_pose = faction.as_ref().is_some_and(|f| {
        let holds = |t: &toml::Value| t.get("pose").is_some();
        f.get("weapons")
            .and_then(|w| w.as_array())
            .is_some_and(|a| a.iter().any(holds))
            || f.get("weapon_kinds")
                .and_then(|w| w.as_table())
                .is_some_and(|t| t.values().any(holds))
    });
    use qm_schema::faction::vanilla as van;
    for (used, feature, what) in [
        (
            guns || uses("fixed_gun"),
            van::VEHICLE_GUNS_FEATURE,
            "a vehicle's fixed_gun, a turret gun's crew or flame, or a dismounts' gibs",
        ),
        (
            fires || uses("QM.Fire"),
            van::FIRE_FEATURE,
            "a fire on the map or QM.Fire",
        ),
        (
            weapon_pose || (uses("QM.Weapons") && (uses("pose =") || uses("pose="))),
            van::WEAPON_POSES_FEATURE,
            "a weapon's pose",
        ),
        (
            faction
                .as_ref()
                .is_some_and(|f| f.get("standard_issue").is_some()),
            van::STANDARD_ISSUE_FEATURE,
            "[standard_issue]",
        ),
        (
            has(&["morale_per_second"]) || uses("morale_per_second"),
            van::STEADY_MORALE_FEATURE,
            "a buff's morale_per_second",
        ),
    ] {
        if used && !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "The mod uses {what}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 3.1.0 does not have it, and the hooks it needs come only for a mod that lists it."
            )));
        }
    }
    let has_noise = |t: &toml::Value| t.get("noise").is_some();
    let loud = faction.as_ref().is_some_and(|f| {
        sides(f).iter().any(|h| {
            h.get("weapons")
                .and_then(|w| w.as_array())
                .is_some_and(|a| a.iter().any(has_noise))
                || h.get("weapon_kinds")
                    .and_then(|w| w.as_table())
                    .is_some_and(|t| t.values().any(has_noise))
        })
    });
    if ([
        "QM.AI.plan",
        "QM.AI.patrol",
        "QM.AI.follow",
        "QM.AI.noise",
        "QM.AI.mood",
        "QM.AI.sight",
        "QM.AI.sees",
        "QM.AI.tracks",
    ]
    .iter()
    .any(|a| uses(a))
        || ground_orders
        || loud)
        && !listed(orders)
    {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod gives patrols, plans, sight, tracks, a weapon's noise, a retake or groups of the player's side. Add \"{orders}\" to \"qm_features\" in mod.json: a QuarterMaster older than 3.1.0 does not have them."
        )));
    }
    let ai_hook_feature = qm_schema::faction::vanilla::AI_HOOK_FEATURE;
    if uses("QM.AI.") && !listed(ai_hook_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.AI. Add \"{ai_hook_feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 has no AI hook."
        )));
    }
    out.extend(ai_hook_call_diagnostics(&lua));
    let tp_cap_feature = qm_schema::faction::vanilla::TP_CAP_FEATURE;
    if uses("QM.TP.cap") && !listed(tp_cap_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.TP.cap. Add \"{tp_cap_feature}\" to \"qm_features\" in mod.json: QuarterMaster adds the hook the cap is read through only for a mod that lists it, and one older than 2.6.0 has no QM.TP."
        )));
    }
    let debrief_feature = qm_schema::faction::vanilla::DEBRIEF_FEATURE;
    if uses("QM.Debrief.") && !listed(debrief_feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "The mod's Lua uses QM.Debrief. Add \"{debrief_feature}\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks its lines are drawn through only for a mod that lists it, and one older than 2.4.0 has no QM.Debrief."
        )));
    }
    out
}

/// The tables whose entries take a `cost` (or a buff's `drain`), with whose resources pay it.
const COST_TABLES: &[(&str, &str, qm_schema::faction::resources::CostOn)] = &[
    (
        "skills",
        "cost",
        qm_schema::faction::resources::CostOn::Soldier,
    ),
    (
        "weapons",
        "cost",
        qm_schema::faction::resources::CostOn::Soldier,
    ),
    (
        "weapon_kinds",
        "cost",
        qm_schema::faction::resources::CostOn::Soldier,
    ),
    (
        "abilities",
        "cost",
        qm_schema::faction::resources::CostOn::Commander,
    ),
    (
        "buffs",
        "drain",
        qm_schema::faction::resources::CostOn::Soldier,
    ),
];

/// The costs (and drains) in a file's tables: (where, the cost, whose resources pay it).
fn costs_in(
    file: &toml::Value,
) -> Vec<(String, toml::Value, qm_schema::faction::resources::CostOn)> {
    let mut out = Vec::new();
    for (table, key, on) in COST_TABLES {
        let entries: Vec<(String, &toml::Value)> = match file.get(*table) {
            Some(toml::Value::Table(t)) => {
                t.iter().map(|(k, v)| (format!("{table}.{k}"), v)).collect()
            }
            Some(toml::Value::Array(a)) => a
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("{table}[{i}]"), v))
                .collect(),
            _ => Vec::new(),
        };
        for (at, entry) in entries {
            if let Some(c) = entry.get(*key) {
                out.push((format!("{at}.{key}"), c.clone(), *on));
            }
        }
    }
    out
}

/// The tables only a faction.toml has: in qm.toml nothing reads them.
const FACTION_ONLY_TABLES: &[&str] = &[
    "units",
    "weapons",
    "weapon_kinds",
    "spawn_swap",
    "standard_issue",
    "classes",
    "names",
    "voices",
    "text",
    "sounds",
    "vehicle_variants",
    "launchers",
    "skills",
    "ranks",
    "intro",
    "allied",
    "axis",
    "faction",
];

/// A faction's tables written in qm.toml, each a warning.
fn faction_tables_in_qm_toml(qm: &toml::Value) -> Vec<ManifestDiagnostic> {
    FACTION_ONLY_TABLES
        .iter()
        .filter_map(|t| {
            let shown = match qm.get(*t)? {
                toml::Value::Array(_) => format!("[[{t}]]"),
                _ => format!("[{t}]"),
            };
            let instead = match *t {
                "weapons" | "weapon_kinds" => " or change weapons from Lua with QM.Weapons.set",
                "skills" => " or use QM.Skills.set in Lua",
                "sounds" => " or put the sound files in assets/",
                _ => "",
            };
            Some(ManifestDiagnostic::warning(format!(
                "qm.toml: {shown} does nothing here: it is a faction's table. Put it in faction.toml{instead}."
            )))
        })
        .collect()
}

/// The error for something that calls in an [[ordnance]] of these patch files that can't be called in
/// (a mortar, a grenade that isn't guided), as a faction's gets.
fn not_called_in(
    patches: Option<&str>,
    at: &str,
    who: &str,
    id: &str,
) -> Option<ManifestDiagnostic> {
    let qm: toml::Value = toml::from_str(patches?).ok()?;
    let entry = qm
        .get("ordnance")?
        .as_array()?
        .iter()
        .find(|o| o.get("id").and_then(|i| i.as_str()) == Some(id))?;
    let kind = entry
        .get("kind")
        .and_then(|k| k.as_str())
        .unwrap_or("thrown");
    let guided = entry
        .get("guided")
        .is_some_and(|g| g.as_bool() != Some(false));
    let called = match kind {
        "artillery" | "airstrike" | "drop" | "loiter" | "lands" => true,
        "thrown" | "rifle" | "launcher" => guided,
        _ => false,
    };
    (!called).then(|| {
        ManifestDiagnostic::error(format!(
            "qm.toml: {at}: \"{id}\" is a {kind} ordnance; {who} calls in artillery, an air strike, a drop, a drone or an aircraft, or fires a guided round."
        ))
    })
}

/// `[resources]` and the costs and drains that name them, in qm.toml and faction.toml (a
/// faction's own are checked with the faction too), and the `resources` feature.
pub fn resource_diagnostics(
    qm: Option<&toml::Value>,
    faction: Option<&toml::Value>,
    listed: &dyn Fn(&str) -> bool,
    lua_uses: bool,
) -> Vec<ManifestDiagnostic> {
    use qm_schema::faction::resources::{check_cost, check_resources, ResourceDef};
    let feature = qm_schema::faction::vanilla::RESOURCES_FEATURE;
    let mut out = Vec::new();
    let mut needs = Vec::new();
    if let Some(q) = qm {
        let mut own = std::collections::BTreeMap::new();
        if let Some(r) = q.get("resources").cloned() {
            needs.push("qm.toml has [resources]");
            match r.try_into::<std::collections::BTreeMap<String, ResourceDef>>() {
                Ok(defs) => {
                    let mut diags = Vec::new();
                    own = check_resources("resources", &defs, &mut diags);
                    // A resource with an error is still one the costs may name.
                    for (k, d) in defs {
                        own.entry(k).or_insert(d);
                    }
                    for d in diags {
                        out.push(ManifestDiagnostic {
                            message: format!("qm.toml: {}", d.message),
                            ..d
                        });
                    }
                }
                Err(e) => out.push(ManifestDiagnostic::error(format!(
                    "qm.toml [resources]: {}",
                    e.to_string().trim_end()
                ))),
            }
        }
        let costs = costs_in(q);
        if !costs.is_empty() {
            needs.push("qm.toml has a cost or a buff's drain");
        }
        for (at, cost, on) in costs {
            match cost.try_into::<std::collections::BTreeMap<String, f64>>() {
                Ok(c) => {
                    let mut diags = Vec::new();
                    check_cost(&at, &c, on, &own, None, &mut diags);
                    for d in diags {
                        out.push(ManifestDiagnostic {
                            message: format!("qm.toml: {}", d.message),
                            ..d
                        });
                    }
                }
                Err(_) => out.push(ManifestDiagnostic::error(format!(
                    "qm.toml: {at}: {{ <resource> = amount }}, each amount a number."
                ))),
            }
        }
    }
    if let Some(f) = faction {
        if f.get("resources").is_some() {
            needs.push("faction.toml has [resources]");
        } else if !costs_in(f).is_empty() {
            needs.push("faction.toml has a cost or a buff's drain");
        }
    }
    if lua_uses {
        needs.push("The mod's Lua uses QM.Resources");
    }
    if let Some(first) = needs.first() {
        if !listed(feature) {
            out.push(ManifestDiagnostic::warning(format!(
                "{first}. Add \"{feature}\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0 has no resources (and would leave a faction that uses them out)."
            )));
        }
    }
    out
}

/// `[bodies]` in qm.toml (a faction's own is checked with the faction), and the `bodies` feature.
pub fn body_diagnostics(
    qm: Option<&toml::Value>,
    faction: Option<&toml::Value>,
    listed: &dyn Fn(&str) -> bool,
    lua_uses: bool,
) -> Vec<ManifestDiagnostic> {
    use qm_schema::faction::bodies::{check_bodies, BodyDef};
    let feature = qm_schema::faction::vanilla::BODIES_FEATURE;
    let mut out = Vec::new();
    let table = qm.and_then(|q| q.get("bodies"));
    if let Some(t) = table {
        match t
            .clone()
            .try_into::<std::collections::BTreeMap<String, BodyDef>>()
        {
            Ok(defs) => {
                check_bodies("qm.toml: bodies", &defs, &mut out);
            }
            Err(e) => out.push(ManifestDiagnostic::error(format!(
                "qm.toml [bodies]: {}",
                e.to_string().trim_end()
            ))),
        }
    }
    let first = if table.is_some() {
        "qm.toml has [bodies]"
    } else if faction.is_some_and(|f| f.get("bodies").is_some()) {
        "faction.toml has [bodies]"
    } else if lua_uses {
        "The mod's Lua uses QM.Bodies"
    } else {
        return out;
    };
    if !listed(feature) {
        out.push(ManifestDiagnostic::warning(format!(
            "{first}. Add \"{feature}\" to \"qm_features\" in mod.json: QuarterMaster adds the hooks for a soldier's size only for a mod that lists it. Versions before 3.3.0 do not have them, and leave out a faction with [bodies]."
        )));
    }
    out
}

/// The calls a second a `QM.AI` hook may ask for (`ai_runtime.lua`'s `QM.AI.RATE`).
pub const AI_HOOK_RATE: (f64, f64) = (0.1, 30.0);

/// The game's poses `QM.AI.state` holds (`ai_runtime.lua`'s `QM.AI.STATES`).
pub const AI_HOOK_STATES: &[&str] = &[
    "idle", "aim", "proneAim", "observe", "point", "call", "analyze", "brief",
];

/// The arguments of each call to `name` in Lua text, split at the top-level commas, with
/// strings, brackets and comments skipped over.
fn lua_call_args(text: &str, name: &str) -> Vec<Vec<String>> {
    let text = &lua_without_comments(text);
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(at) = text[from..].find(name) {
        let start = from + at + name.len();
        from = start;
        // `QM.AI.on (` and `QM.AI.on(` alike; `QM.AI.one(` is another name.
        let mut i = start;
        while i < bytes.len() && (bytes[i] == b' ' || bytes[i] == b'\t') {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] != b'(' {
            continue;
        }
        let mut depth = 0i32;
        let mut args = Vec::new();
        let mut cur = String::new();
        let mut quote: Option<u8> = None;
        let mut j = i;
        while j < bytes.len() {
            let c = bytes[j];
            if let Some(q) = quote {
                cur.push(c as char);
                if c == b'\\' && j + 1 < bytes.len() {
                    cur.push(bytes[j + 1] as char);
                    j += 2;
                    continue;
                }
                if c == q {
                    quote = None;
                }
                j += 1;
                continue;
            }
            match c {
                b'"' | b'\'' => {
                    quote = Some(c);
                    cur.push(c as char);
                }
                b'-' if bytes.get(j + 1) == Some(&b'-') => {
                    while j < bytes.len() && bytes[j] != b'\n' {
                        j += 1;
                    }
                    continue;
                }
                b'(' | b'{' | b'[' => {
                    depth += 1;
                    if depth > 1 {
                        cur.push(c as char);
                    }
                }
                b')' | b'}' | b']' => {
                    depth -= 1;
                    if depth == 0 {
                        args.push(cur.trim().to_string());
                        break;
                    }
                    cur.push(c as char);
                }
                b',' if depth == 1 => {
                    args.push(cur.trim().to_string());
                    cur.clear();
                }
                _ => cur.push(c as char),
            }
            j += 1;
        }
        out.push(args);
    }
    out
}

/// Lua text with its `--` comments taken out (strings kept whole).
fn lua_without_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines() {
        let mut quote: Option<char> = None;
        let mut escaped = false;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if let Some(q) = quote {
                if c == q && !escaped {
                    quote = None;
                }
                escaped = c == '\\' && !escaped;
            } else if c == '"' || c == '\'' {
                quote = Some(c);
            } else if c == '-' && chars.peek() == Some(&'-') {
                break;
            }
            out.push(c);
        }
        out.push('\n');
    }
    out
}

/// `QM.AI` calls whose numbers or names can be read in the Lua: a hook's rate outside what it
/// takes, and a pose `QM.AI.state` doesn't hold.
pub fn ai_hook_call_diagnostics(lua: &[String]) -> Vec<ManifestDiagnostic> {
    let mut out = Vec::new();
    let (lo, hi) = AI_HOOK_RATE;
    for text in lua {
        for name in ["QM.AI.on", "QM.AI.vehicle"] {
            for args in lua_call_args(text, name) {
                let Some(rate) = args.get(2).and_then(|a| a.parse::<f64>().ok()) else {
                    continue;
                };
                if !(lo..=hi).contains(&rate) {
                    out.push(ManifestDiagnostic::warning(format!(
                        "{name}: a rate of {rate} calls a second is outside {lo} to {hi}; the nearest of those is used."
                    )));
                }
            }
        }
        for args in lua_call_args(text, "QM.AI.state") {
            let Some(a) = args.get(1) else { continue };
            let lit = a.trim_matches(|c| c == '"' || c == '\'');
            if lit.len() + 2 == a.len() && !AI_HOOK_STATES.contains(&lit) {
                out.push(ManifestDiagnostic::warning(format!(
                    "QM.AI.state: \"{lit}\" is not one of the poses it holds ({}).",
                    AI_HOOK_STATES.join(", ")
                )));
            }
        }
    }
    out
}

/// The feature name a finding asks for (`Add "<name>" to "qm_features" in mod.json`), when it
/// is one of this QuarterMaster's. A finding that only may need one ("If an ordnance has it,
/// add ...") is not an ask.
pub fn requested_feature(message: &str) -> Option<&str> {
    let (name, after) = message.split_once("Add \"")?.1.split_once('"')?;
    if !after.starts_with(" to \"qm_features\"") {
        return None;
    }
    qm_core::features::QM_FEATURES
        .contains(&name)
        .then_some(name)
}

/// Folds the findings that ask for a feature name into one warning that names them all and
/// ends with `how` (how to list them). The names, in the order first asked.
pub fn fold_requested_features(
    diagnostics: &mut Vec<ManifestDiagnostic>,
    how: &str,
) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    diagnostics.retain(|d| match requested_feature(&d.message) {
        Some(n) => {
            if !names.iter().any(|x| x == n) {
                names.push(n.to_string());
            }
            false
        }
        None => true,
    });
    if !names.is_empty() {
        let list = names
            .iter()
            .map(|n| format!("\"{n}\""))
            .collect::<Vec<_>>()
            .join(", ");
        diagnostics.push(ManifestDiagnostic::warning(format!(
            "mod.json: \"qm_features\" lacks {list}, which the mod uses. {how}"
        )));
    }
    names
}

/// The mod's translations, `languages/<code>.json`, read as the game reads them.
fn translation_diagnostics(mod_dir: &Path) -> Vec<ManifestDiagnostic> {
    let mut out = Vec::new();
    let files = fs::read_dir(mod_dir.join("languages"));
    for path in files
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|e| e.path()))
    {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = format!("languages/{name}");
        let code = name.strip_suffix(".json").unwrap_or_default();
        if !qm_core::language::is_language_code(code) {
            out.push(ManifestDiagnostic::warning(format!(
                "{file} is never read: a translation is named after its language, such as languages/de.json."
            )));
            continue;
        }
        let mut left_out = Vec::new();
        let read = fs::read_to_string(&path)
            .map_err(|e| format!("{file}: {e}"))
            .and_then(|t| qm_core::language::read_entries(&t, &file, &mut left_out));
        if let Err(e) = read {
            out.push(ManifestDiagnostic::error(e));
        }
        out.extend(left_out.into_iter().map(ManifestDiagnostic::warning));
    }
    out
}

/// 1. Validates `mod.json` schema & version ranges
/// 2. Parses `qm.toml` and verifies all `[[patches.module]]` / `[[patches.copy]]` source files exist
/// 3. Dry-runs every patch against `vanilla_files` to verify 0 broken anchors
/// 4. Scans `.lua` files for security capabilities
pub fn lint_mod_directory(
    mod_dir: &Path,
    vanilla_files: &HashMap<String, String>,
) -> Result<ModLintReport, String> {
    let installed = inspect_mod_directory(mod_dir, false)?;
    let mut diagnostics = installed.manifest.validate();
    diagnostics.extend(short_form_diagnostic(
        mod_dir,
        &installed.manifest.qm_features,
    ));
    diagnostics.extend(submenu_diagnostic(mod_dir, &installed.manifest.qm_features));
    diagnostics.extend(text_option_diagnostic(
        mod_dir,
        &installed.manifest.qm_features,
    ));
    diagnostics.extend(game_option_diagnostics(mod_dir));
    diagnostics.extend(unused_manifest_priority(mod_dir, &installed.manifest));
    diagnostics.extend(translation_diagnostics(mod_dir));
    diagnostics.extend(lua_feature_diagnostics(
        mod_dir,
        &installed.manifest.qm_features,
    ));
    diagnostics.extend(patch_key_diagnostics(
        mod_dir,
        &installed.manifest.qm_features,
    ));
    // A key the loader ignores. A file it cannot read at all fails the load below.
    for (file, text) in patch_file_texts(mod_dir) {
        diagnostics.extend(
            qm_core::patch::loader::check_patch_text(&text)
                .into_iter()
                .filter(|p| !p.is_error)
                .map(|p| ManifestDiagnostic::warning(format!("{file}: {}", p.message))),
        );
    }
    if let Some(e) = qm_schema::ModConfigSchema::mistake_in(mod_dir) {
        diagnostics.push(ManifestDiagnostic::error(format!(
            "{e}. None of the mod's options, keys and menu entries are there until this is corrected."
        )));
    }

    // Load patches via a temporary parent structure or directly parse `qm.toml`
    let temp = tempfile::Builder::new()
        .prefix("qm-lint-")
        .tempdir()
        .map_err(|e| e.to_string())?;
    // The id comes from the mod's own mod.json: never a path out of the temp folder.
    if !crate::library::is_safe_segment(&installed.manifest.id) {
        return Err(format!(
            "Mod id '{}' is not a valid folder name.",
            installed.manifest.id
        ));
    }
    let staged_mod = temp.path().join(&installed.manifest.id);
    crate::library::copy_directory_clean(mod_dir, &staged_mod)?;

    let mut matched_patches = 0usize;
    let mut zero_match_patches = Vec::new();
    let mut patch_count = 0usize;
    // Which file of qm/ a patch is in; qm.toml is the usual place.
    let in_file = |rec: &qm_core::handshake::PatchExecutionRecord| {
        let path = rec.source_file.replace('\\', "/");
        match path.split_once('/') {
            Some((_, file)) if file.starts_with("qm/") => format!(" It is in {file}."),
            _ => String::new(),
        }
    };

    match PatchTable::load_strict(temp.path()) {
        Ok(table) => {
            patch_count = table.patches.len();
            let prepared = table.prepare();
            for target in &table.targets {
                let clean = target.trim_start_matches('@');
                if clean.is_empty() {
                    continue;
                }
                if let Some(vanilla_src) = vanilla_files.get(clean) {
                    let applied = table.apply_prepared(&prepared, clean, vanilla_src);
                    if let Err(e) = &applied {
                        diagnostics.push(ManifestDiagnostic::error(format!("{e}.")));
                    }
                    if let Ok((_, _, records)) = applied {
                        for rec in records {
                            if rec.status == PatchOutcomeStatus::Applied {
                                matched_patches += 1;
                            } else if rec.status == PatchOutcomeStatus::ZeroMatches {
                                zero_match_patches.push(format!(
                                    "{} ({}) on {}",
                                    rec.patch_id, rec.patch_name, rec.target_file
                                ));
                                diagnostics.push(ManifestDiagnostic::error(format!(
                                    "Patch '{}' ({}) had 0 matches on '{}'.{}",
                                    rec.patch_name, rec.patch_id, rec.target_file, in_file(&rec)
                                )));
                            } else if let Some(times) = rec
                                .expected_count
                                .filter(|&n| rec.matched_count > 0 && n != rec.matched_count)
                            {
                                diagnostics.push(ManifestDiagnostic::warning(format!(
                                    "Patch '{}' ({}): matches on '{}': {}, times: {times}. Set times to the number of places you mean, or change the pattern.{}",
                                    rec.patch_name, rec.patch_id, rec.target_file, rec.matched_count, in_file(&rec)
                                )));
                            }
                        }
                    }
                } else {
                    diagnostics.push(ManifestDiagnostic::warning(format!(
                        "Target file '{}' not found in vanilla game archive.",
                        clean
                    )));
                }
            }
        }
        Err(e) => {
            diagnostics.push(ManifestDiagnostic::error(format!(
                "Failed to load qm.toml patches: {e:#}"
            )));
        }
    }

    if qm_schema::faction::has_faction_file(mod_dir) {
        diagnostics.extend(qm_schema::faction::load_faction(mod_dir).diagnostics);
    }
    diagnostics.extend(qm_schema::structures::check_structures_dir(mod_dir));
    diagnostics.extend(qm_schema::sounds::check_sounds_dir(mod_dir));

    let passed = !diagnostics
        .iter()
        .any(|d| d.severity == DiagnosticSeverity::Error);

    Ok(ModLintReport {
        mod_id: installed.manifest.id,
        mod_name: installed.manifest.name,
        passed,
        diagnostics,
        patch_count,
        matched_patches,
        zero_match_patches,
        security_report: installed.integrity.security_report,
    })
}

/// Compiles every Lua file of the mod with the game's Lua, for `qm lint` and the Mod Engine's
/// full check: a file with a mistake is an error, and the report no longer passes.
pub fn lint_mod_lua(
    mod_dir: &Path,
    lua: &qm_core::compile::LuaCompiler,
    report: &mut ModLintReport,
) {
    use qm_core::patch::{Patch, PatchFile};
    // A copy patch's file may hold `{{qm:name}}`, which is a value by the time the game reads it.
    let mut copied: Vec<PathBuf> = Vec::new();
    for (_, text) in patch_file_texts(mod_dir) {
        for p in toml::from_str::<PatchFile>(&text).map_or(Vec::new(), |f| f.patches) {
            if let Patch::Copy(c) = p {
                let sources = c.sources.into_iter().flatten();
                copied.extend(sources.flat_map(|s| [mod_dir.join(&s), mod_dir.join("qm").join(&s)]));
            }
        }
    }
    let vars = regex::Regex::new(r"\{\{(?:qm|quartermaster):\w+\}\}").ok();
    let hidden = |e: &walkdir::DirEntry| {
        e.depth() > 0 && e.file_name().to_string_lossy().starts_with('.')
    };
    for entry in WalkDir::new(mod_dir)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| !hidden(e))
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if !path.is_file() || !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("lua")) {
            continue;
        }
        let Ok(bytes) = fs::read(path) else { continue };
        let mut text = String::from_utf8_lossy(&bytes).into_owned();
        if let Some(vars) = vars.as_ref().filter(|_| copied.iter().any(|c| c == path)) {
            text = vars.replace_all(&text, "0").into_owned();
        }
        let shown = path.strip_prefix(mod_dir).unwrap_or(path).to_string_lossy();
        let shown = shown.replace('\\', "/");
        if let Err(e) = lua.compile(&shown, &text) {
            let line = e.line.map_or(String::new(), |n| format!(", line {n}"));
            report.passed = false;
            report.diagnostics.push(ManifestDiagnostic::error(format!(
                "{shown}{line}: this Lua does not compile: {}",
                e.message
            )));
        }
    }
}

/// Templates from before the built-in menu, asset loading and factions. They hooked game
/// functions by name and no longer match the game, so they are not written any more.
const RETIRED_STARTERS: &[&str] = &[
    "custom_hud_overlay",
    "custom_particle_fx",
    "custom_weapon",
    "custom_soldier_class",
    "custom_battle_condition",
    "custom_reinforcement_card",
    "custom_map_structure",
];

/// Creates a new mod folder named after `mod_name` inside `parent_dir` from a template of the
/// catalog (`crate::templates`), by its id or an older `qm new` name.
pub fn scaffold_new_mod(
    parent_dir: &Path,
    mod_id: &str,
    mod_name: &str,
    author: &str,
    template: &str,
) -> Result<PathBuf, String> {
    let known = || {
        crate::templates::templates()
            .iter()
            .map(|t| t.id.clone())
            .collect::<Vec<_>>()
            .join(", ")
    };
    if RETIRED_STARTERS.contains(&template) {
        return Err(format!(
            "The template '{template}' was removed: it hooked game functions that no longer match the game. Start from one of: {}.",
            known()
        ));
    }
    let info = crate::templates::find(template)
        .ok_or_else(|| format!("Unknown template '{template}'. Templates: {}.", known()))?;
    let names = crate::templates::TemplateNames::new(mod_id, mod_name, author)?;
    crate::templates::create(parent_dir, &info.id, &names)
}

/// Packages a mod folder into `<FolderName>.zip` and returns its `ReleaseModEntry` (with SHA-256 digest).
pub fn package_mod_release(
    mod_dir: &Path,
    output_dir: &Path,
) -> Result<(PathBuf, ReleaseModEntry), String> {
    let installed = inspect_mod_directory(mod_dir, false)?;
    if let Some(problem) = qm_schema::manifest::unlisted_mod_id(&installed.manifest.id) {
        return Err(format!("Not packed. {problem} Change it in mod.json."));
    }
    fs::create_dir_all(output_dir)
        .map_err(|e| format!("Failed to create {}: {e}", output_dir.display()))?;

    let asset_name = format!("{}.zip", installed.folder_name);
    let zip_path = output_dir.join(&asset_name);
    // Every entry sits under one folder named after the mod (`ExampleMod/mod.json`), so the
    // zip unpacked into a Mods folder gives `Mods/ExampleMod/`.
    let top = &installed.folder_name;

    {
        let file = fs::File::create(&zip_path)
            .map_err(|e| format!("Failed to create {}: {e}", zip_path.display()))?;
        let mut zip = ZipWriter::new(file);

        for entry in WalkDir::new(mod_dir).into_iter().filter_map(|e| e.ok()) {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let rel = p
                .strip_prefix(mod_dir)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");
            if rel.starts_with(".git")
                || rel.ends_with(".bak")
                || rel == ".DS_Store"
                || rel == ".qm-integrity.json"
            {
                continue;
            }
            zip.start_file(format!("{top}/{rel}"), SimpleFileOptions::default())
                .map_err(|e| e.to_string())?;
            let bytes = fs::read(p).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        zip.finish().map_err(|e| e.to_string())?;
    }

    let zip_bytes = fs::read(&zip_path).map_err(|e| e.to_string())?;
    let sha256 = sha256_hex(&zip_bytes);

    let entry = ReleaseModEntry {
        id: installed.manifest.id,
        name: installed.manifest.name,
        version: installed.manifest.version,
        asset_name,
        sha256,
        size_bytes: zip_bytes.len() as u64,
        game_version: installed.manifest.game_version,
        changelog: installed.changelog_markdown,
    };

    Ok((zip_path, entry))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FileInfo {
    pub relative_path: String,
    pub file_type: String,
    pub size_bytes: u64,
}

fn is_confined_to_base(candidate: &Path, base: &Path) -> bool {
    let cand_clean = dunce::canonicalize(candidate).unwrap_or_else(|_| candidate.to_path_buf());
    let base_clean = dunce::canonicalize(base).unwrap_or_else(|_| base.to_path_buf());
    if cand_clean.starts_with(&base_clean) {
        return true;
    }
    if candidate.starts_with(base) {
        return true;
    }
    let cand_str = cand_clean
        .to_string_lossy()
        .replace('\\', "/")
        .to_lowercase();
    let base_str = base_clean
        .to_string_lossy()
        .replace('\\', "/")
        .to_lowercase();
    cand_str == base_str || cand_str.starts_with(&format!("{}/", base_str.trim_end_matches('/')))
}

/// Safely resolves a mod directory path, rejecting path traversal attempts and drive letters,
/// ensuring the directory is strictly confined to workspace_mods_dir or library_dir.
pub fn resolve_mod_dir(
    mod_dir: &str,
    paths: &QuarterMasterPaths,
    for_save: bool,
) -> Result<PathBuf, String> {
    let trimmed = mod_dir.trim();
    if trimmed.is_empty() {
        return Err("Empty mod_dir parameter".to_string());
    }

    let normalized = trimmed.replace('\\', "/");

    // 1. Strictly reject path traversal tokens
    if normalized.contains("..") {
        return Err(format!(
            "Rejected path traversal attempt in mod_dir '{trimmed}'"
        ));
    }
    if trimmed == "."
        || normalized.starts_with("./")
        || normalized.ends_with("/.")
        || normalized.contains("/./")
    {
        return Err(format!(
            "Rejected invalid relative token in mod_dir '{trimmed}'"
        ));
    }

    // Determine allowed roots: workspace_mods_dir and library_dir
    let settings = paths.load_settings();
    let mut ws_dir = settings
        .workspace_mods_dir
        .or_else(crate::storage::detect_workspace_mods_dir);
    if ws_dir.is_none() {
        if let Ok(cwd) = std::env::current_dir() {
            if let Some(parent) = cwd.parent() {
                if cwd.ends_with("Quartermaster") {
                    ws_dir = Some(parent.join("MnB-Mods"));
                }
            }
            if ws_dir.is_none() {
                ws_dir = Some(cwd.join("MnB-Mods"));
            }
        }
    }

    let library_dir = &paths.library_dir;
    let candidate_path = PathBuf::from(trimmed);

    // 1. Check installed mods in library_dir or workspace by exact/case-insensitive mod ID or installed directory
    for installed in paths.list_installed_mods() {
        if installed.manifest.id.eq_ignore_ascii_case(trimmed) {
            return Ok(installed.install_path);
        }
        if candidate_path.is_absolute()
            && is_confined_to_base(&candidate_path, &installed.install_path)
        {
            return Ok(candidate_path);
        }
    }

    // 2. If mod_dir is absolute or drive-prefixed, verify it is safely confined to one of our legitimate roots
    if candidate_path.is_absolute()
        || normalized.contains(':')
        || normalized.starts_with('/')
        || trimmed.starts_with('\\')
    {
        let default_appdata = qm_core::appdata_dir().map(|d| d.join("QuarterMaster"));
        let default_lib = default_appdata.as_ref().map(|d| d.join("library"));

        let is_allowed = is_confined_to_base(&candidate_path, library_dir)
            || (ws_dir
                .as_ref()
                .map(|ws| is_confined_to_base(&candidate_path, ws))
                .unwrap_or(false))
            || is_confined_to_base(&candidate_path, &paths.root_dir)
            || is_confined_to_base(&candidate_path, &paths.profiles_dir)
            || (default_lib
                .as_ref()
                .map(|l| is_confined_to_base(&candidate_path, l))
                .unwrap_or(false))
            || (default_appdata
                .as_ref()
                .map(|a| is_confined_to_base(&candidate_path, a))
                .unwrap_or(false));

        if is_allowed {
            if candidate_path.is_dir() {
                return Ok(candidate_path);
            }
            if for_save {
                let _ = fs::create_dir_all(&candidate_path);
                if candidate_path.is_dir() {
                    return Ok(candidate_path);
                }
            }
        }
        return Err(format!(
            "Rejected absolute or drive-prefixed mod_dir '{trimmed}'"
        ));
    }

    let subpath_in_ws = if normalized.starts_with("MnB-Mods/") {
        normalized
            .trim_start_matches("MnB-Mods/")
            .trim_start_matches('/')
    } else if normalized == "MnB-Mods" {
        ""
    } else {
        trimmed
    };

    // 1. Try workspace_mods_dir
    if let Some(ref ws) = ws_dir {
        if normalized == "MnB-Mods" && ws.is_dir() && is_confined_to_base(ws, ws) {
            return Ok(ws.clone());
        }

        if !subpath_in_ws.is_empty() {
            let candidate = ws.join(subpath_in_ws);
            if candidate.is_dir() && is_confined_to_base(&candidate, ws) {
                return Ok(candidate);
            }
        }

        let direct_in_ws = ws.join(trimmed);
        if direct_in_ws.is_dir() && is_confined_to_base(&direct_in_ws, ws) {
            return Ok(direct_in_ws);
        }
    }

    // 2. Try library_dir
    let lib_candidate = library_dir.join(trimmed);
    if lib_candidate.is_dir() && is_confined_to_base(&lib_candidate, library_dir) {
        return Ok(lib_candidate);
    }
    if !subpath_in_ws.is_empty() && subpath_in_ws != trimmed {
        let lib_cand_stripped = library_dir.join(subpath_in_ws);
        if lib_cand_stripped.is_dir() && is_confined_to_base(&lib_cand_stripped, library_dir) {
            return Ok(lib_cand_stripped);
        }
    }

    // 3. Search installed mods in library_dir
    for installed in paths.list_installed_mods() {
        if (installed.manifest.id == trimmed
            || installed.manifest.id == subpath_in_ws
            || installed.install_path.ends_with(trimmed))
            && is_confined_to_base(&installed.install_path, library_dir)
        {
            return Ok(installed.install_path);
        }
    }

    // 4. If for_save is true, allow creating the directory under workspace_mods_dir
    if for_save {
        if let Some(ref ws) = ws_dir {
            let target = if normalized == "MnB-Mods" {
                ws.clone()
            } else if !subpath_in_ws.is_empty() {
                ws.join(subpath_in_ws)
            } else {
                ws.join(trimmed)
            };

            let _ = fs::create_dir_all(&target);
            if target.is_dir() && is_confined_to_base(&target, ws) {
                return Ok(target);
            }
        }
    }

    Err(format!("Mod directory not found: '{trimmed}'"))
}

/// Lists internal files in a mod directory, returning categorized `FileInfo` entries.
pub fn list_mod_files(mod_dir: &Path) -> Result<Vec<FileInfo>, String> {
    if !mod_dir.is_dir() {
        return Err(format!(
            "Mod directory does not exist: {}",
            mod_dir.display()
        ));
    }

    let mut files = Vec::new();
    for entry in WalkDir::new(mod_dir).into_iter().filter_map(|e| e.ok()) {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }

        // Skip VCS directories and hidden metadata files
        if path
            .components()
            .any(|c| c.as_os_str().to_string_lossy().starts_with('.'))
        {
            continue;
        }

        let rel = match path.strip_prefix(mod_dir) {
            Ok(r) => r.to_string_lossy().replace('\\', "/"),
            Err(_) => path.to_string_lossy().replace('\\', "/"),
        };

        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();

        let file_type = match ext.as_str() {
            "lua" => "lua",
            "json" => "json",
            "toml" => "toml",
            _ => "other",
        }
        .to_string();

        let size_bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);

        files.push(FileInfo {
            relative_path: rel,
            file_type,
            size_bytes,
        });
    }

    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(files)
}

/// Reads an internal mod file as UTF-8 string with strict path traversal checking.
pub fn read_mod_file(mod_dir: &Path, file_path: &str) -> Result<String, String> {
    let clean_rel = validate_safe_relative_path(file_path)?;
    let target = mod_dir.join(&clean_rel);
    if !target.is_file() {
        return Err(format!("File not found: '{}'", clean_rel.display()));
    }
    fs::read_to_string(&target)
        .map_err(|e| format!("Failed to read file '{}': {e}", target.display()))
}

/// Writes content to an internal mod file with strict path traversal checking.
pub fn save_mod_file(mod_dir: &Path, file_path: &str, content: &str) -> Result<PathBuf, String> {
    let clean_rel = validate_safe_relative_path(file_path)?;
    let target = mod_dir.join(&clean_rel);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory '{}': {e}", parent.display()))?;
    }
    qm_core::handshake::write_file_atomic(&target, content.as_bytes())?;
    Ok(target)
}

/// The crash part of the prefilled issue: the suspect, the error, what it means, the findings,
/// the values on the failing line and the traceback, passed through `redact`.
fn crash_issue_md(c: &CrashReport, redact: &dyn Fn(&str) -> String) -> String {
    let mut md = String::new();
    md.push_str("### Most Recent Crash Attribution\n");
    md.push_str(&format!(
        "- **Suspected Mod**: `{}`\n",
        c.suspected_mod_id.as_deref().unwrap_or("Unknown")
    ));
    md.push_str(&format!(
        "- **Suspected Patch**: `{}` (`{}`)\n",
        c.suspected_patch_name.as_deref().unwrap_or("N/A"),
        c.suspected_patch_id.as_deref().unwrap_or("N/A")
    ));
    md.push_str(&format!("- **Error**: `{}`\n", redact(&c.error_message)));
    if let Some(hint) = &c.hint {
        md.push_str(&format!("- **What it means**: {hint}\n"));
    }
    for f in &c.findings {
        md.push_str(&format!(
            "- **Finding ({})**: {}\n",
            f.confidence,
            redact(&f.text)
        ));
    }
    for v in c.values.iter().filter(|v| v.scope == "expr").take(8) {
        let from = if v.from.is_empty() {
            String::new()
        } else {
            format!(" (in {})", v.from.join("; "))
        };
        md.push_str(&format!(
            "- **Value**: `{} = {}` {}{}\n",
            redact(&v.expr),
            redact(&v.value),
            v.value_type,
            redact(&from)
        ));
    }
    if !c.runtime_content.is_empty() {
        md.push_str("- **Mods' content besides patches**:\n");
        for line in &c.runtime_content {
            md.push_str(&format!("  - {}\n", redact(line)));
        }
    }
    md.push_str("```text\n");
    md.push_str(&redact(&c.traceback));
    md.push_str("\n```\n");
    md
}

#[cfg(test)]
mod tests {

    /// The issue text carries the crash's hint, findings and the values on its line.
    #[test]
    fn crash_issue_text_has_findings_and_values() {
        use qm_core::handshake::{CrashFinding, CrashValue};
        let c = CrashReport {
            error_message: "x.lua:3: boom".into(),
            hint: Some("What it means.".into()),
            findings: vec![CrashFinding {
                kind: "mod_value".into(),
                confidence: "high".into(),
                text: "example_mod gives that name.".into(),
                ..CrashFinding::default()
            }],
            values: vec![
                CrashValue {
                    expr: "t[k]".into(),
                    scope: "expr".into(),
                    value_type: "nil".into(),
                    ..CrashValue::default()
                },
                CrashValue {
                    expr: "secret".into(),
                    scope: "local".into(),
                    value_type: "string".into(),
                    value: "kept out".into(),
                    ..CrashValue::default()
                },
            ],
            traceback: "trace".into(),
            runtime_content: vec!["example_mod: faction.toml".into()],
            ..CrashReport::default()
        };
        let md = crash_issue_md(&c, &|s: &str| s.replace("boom", "[R]"));
        assert!(md.contains("- **Error**: `x.lua:3: [R]`"), "{md}");
        assert!(md.contains("- **What it means**: What it means."));
        assert!(md.contains("- **Finding (high)**: example_mod gives that name."));
        assert!(md.contains("- **Value**: `t[k] = ` nil"));
        assert!(!md.contains("kept out"), "locals stay in the bundle only");
        assert!(md.contains("  - example_mod: faction.toml\n"));
        assert!(md.ends_with("```text\ntrace\n```\n"));
    }

    /// QM.Obstacles, a mark's obstacle, QM.Particles and QM.Decals each ask for their feature.
    #[test]
    fn obstacle_and_layer_features() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[map_types.example_town.groups.rocks]\nmembers = [{ rock = 1 }]\nmark = { obstacle = true }\n",
        )
        .unwrap();
        fs::write(
            m.path().join("main.lua"),
            "QM.Particles.spawn('x', 1, 2)\nQM.Decals.add('y', 1, 2)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        for f in ["\"obstacles\"", "\"particles\"", "\"decals\""] {
            assert!(d.iter().any(|x| x.message.contains(f)), "{f}: {d:?}");
        }
        for keys in [
            "fixed = [{ rock = 1, x = 900, y = 300 }]",
            "areas = [{ from = 900, to = 950 }]",
        ] {
            let m = tempfile::tempdir().unwrap();
            fs::write(
                m.path().join("qm.toml"),
                format!("[map_types.example_town]\n{keys}\n"),
            )
            .unwrap();
            let d = lua_feature_diagnostics(m.path(), &[]);
            assert!(
                d.iter().any(|x| x.message.contains("\"map_groups\"")),
                "{keys}: {d:?}"
            );
        }
        let all = ["obstacles", "particles", "decals", "map_groups"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &all);
        for f in ["\"obstacles\"", "\"particles\"", "\"decals\""] {
            assert!(!d.iter().any(|x| x.message.contains(f)), "{f}: {d:?}");
        }
    }

    /// QM.Draw's newer layers and places ask for draw_layers, the others for particles or decals.
    #[test]
    fn draw_layer_features() {
        let m = tempfile::tempdir().unwrap();
        let lint = |lua: &str, listed: &[&str]| {
            fs::write(m.path().join("main.lua"), lua).unwrap();
            let listed: Vec<String> = listed.iter().map(|f| f.to_string()).collect();
            lua_feature_diagnostics(m.path(), &listed)
        };
        for lua in [
            "QM.Draw.take('soldiers', f)",
            "QM.Draw.take(\"planes\", f)",
            "QM.Draw.at(\"sky\", f)",
        ] {
            let d = lint(lua, &["particles"]);
            assert!(
                d.len() == 1 && d[0].message.contains("Add \"draw_layers\""),
                "{lua}: {d:?}"
            );
            assert!(lint(lua, &["draw_layers"]).is_empty(), "{lua}");
        }
        let lua = "QM.Draw.take(\"decals\", f)";
        assert_eq!(lint(lua, &[]).len(), 1);
        assert!(lint(lua, &["decals"]).is_empty());
    }

    /// Zones, spawns and objectives on a map type each ask for their feature, and
    /// [[spawn_zones]] are checked; a zone named by spawns is no zone.
    #[test]
    fn zone_features() {
        let m = tempfile::tempdir().unwrap();
        let qm = |t: &str| fs::write(m.path().join("qm.toml"), t).unwrap();
        qm("[[map_types.example_town.areas]]\nzone = {}\nobjective = { kind = \"hold\", seconds = 60 }\n\
            spawns = { units = [{ unit = \"base\" }] }\n\n[[spawn_zones]]\nunits = [{ unit = \"para\" }]\n");
        let d = lua_feature_diagnostics(m.path(), &[]);
        for f in [
            "\"zones\"",
            "\"spawn_zones\"",
            "\"objectives\"",
            "spawn_zones[0].units[0].unit: \"para\"",
        ] {
            assert!(d.iter().any(|x| x.message.contains(f)), "{f}: {d:?}");
        }
        qm("[[map_types.example_town.areas]]\nspawns = { units = [{ unit = \"base\" }], zone = \"farm\" }\n");
        let d = lua_feature_diagnostics(m.path(), &["spawn_zones".to_string()]);
        assert!(
            !d.iter().any(|x| x.message.contains("The mod has")),
            "{d:?}"
        );
    }

    /// A structures.toml: the feature asked for, and the file checked by lint.
    #[test]
    fn structures_toml_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("structures.toml"),
            "[[church.zones]]
kind = \"wall\"
cover = 300
box = [0, 0, 5, 5]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert!(
            d.iter().any(|x| x.message.contains("\"structures\"")),
            "{d:?}"
        );
        let d = lua_feature_diagnostics(m.path(), &["structures".to_string()]);
        assert!(
            !d.iter().any(|x| x.message.contains("\"structures\"")),
            "{d:?}"
        );
        let f = qm_schema::structures::check_structures_dir(m.path());
        assert!(
            f.iter().any(|x| x
                .message
                .starts_with("structures.toml.church.zones[0]: cover")),
            "{f:?}"
        );
    }

    /// qm.toml's [[ordnance]]: checked as a faction's (errors name qm.toml), and the features
    /// it needs.
    #[test]
    fn qm_toml_ordnance_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"m67\"
sprite = \"grenades/missing.png\"
wall_pass = 50
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter()
                .any(|t| t.starts_with("qm.toml: ") && t.contains("missing.png")),
            "{text:?}"
        );
        assert!(
            text.iter().any(|t| t.contains("\"ordnance_tables\"")),
            "{text:?}"
        );
        assert!(
            text.iter().any(|t| t.contains("\"ordnance_walls\"")),
            "{text:?}"
        );
        let d = lua_feature_diagnostics(
            m.path(),
            &["ordnance_tables".to_string(), "ordnance_walls".to_string()],
        );
        assert!(
            d.iter().all(|x| !x.message.contains("qm_features")),
            "{d:?}"
        );
    }

    #[test]
    fn qm_toml_ordnance_it_cannot_use_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("a.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"tube\"
kind = \"mortar\"
explosion = \"smoke\"

[[ordnance]]
id = \"atgm\"
kind = \"rifle\"
sprite = \"a.png\"
guided = true

[abilities.tubes]
name = \"Tubes\"
ordnance = \"tube\"

[abilities.missile]
name = \"Missile\"
ordnance = \"atgm\"

[conditions.shelled]
title = \"SHELLED\"
ordnance = [{ id = \"tube\" }]

[[weapons]]
reskin = \"m1\"

[units.base]
sprites = \"base\"
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance_tables".to_string()]);
        let has = |t: &str| d.iter().any(|x| x.message.contains(t));
        assert!(
            has("abilities.tubes.ordnance: \"tube\" is a mortar ordnance"),
            "{d:?}"
        );
        assert!(has("conditions.shelled.ordnance[0]: \"tube\""), "{d:?}");
        assert!(!has("abilities.missile"), "a guided round is called in");
        // The ordnance in a file in qm/.
        let split = tempfile::tempdir().unwrap();
        fs::write(
            split.path().join("qm.toml"),
            "[manifest]\nversion = \"1.0.0\"\n[abilities.tubes]\nname = \"Tubes\"\nordnance = \"tube\"\n",
        )
        .unwrap();
        fs::create_dir(split.path().join("qm")).unwrap();
        fs::write(
            split.path().join("qm/guns.toml"),
            "[manifest]\nversion = \"1.0.0\"\n[[ordnance]]\nid = \"tube\"\nkind = \"mortar\"\n",
        )
        .unwrap();
        let s = lua_feature_diagnostics(split.path(), &["ordnance_tables".to_string()]);
        assert!(
            s.iter().any(|x| x
                .message
                .contains("abilities.tubes.ordnance: \"tube\" is a mortar ordnance")),
            "{s:?}"
        );
        assert!(has("\"ordnance_effects\""), "{d:?}");
        for t in ["[[weapons]]", "[units]"] {
            let w = d
                .iter()
                .find(|x| x.message.starts_with(&format!("qm.toml: {t} does nothing")))
                .unwrap_or_else(|| panic!("{t}: {d:?}"));
            assert_eq!(w.severity, DiagnosticSeverity::Warning);
        }
    }

    #[test]
    fn wave_tables_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[waves]]
wave = [10, 30]
units = [{ unit = \"ss\", count = [2, 4] }, { unit = \"para\" }]
vehicles = [{ tag = \"sherman\" }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: waves[0].units[1].unit: \"para\" is not one of the enemy's units",
            "qm.toml: waves[0].vehicles[0].tag: \"sherman\" is the player's side's",
            "qm.toml has [[waves]]. Add \"wave_tables\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[waves]]
units = [{ unit = \"volks\", count = [1, 3], weapon = \"mp40\" }]
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Waves.soldier(\"ss\", 9000, 300)
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert!(
            d.iter().any(|x| x.message.contains("uses QM.Waves")),
            "{d:?}"
        );
        let d = lua_feature_diagnostics(m.path(), &["wave_tables".to_string()]);
        assert!(d.iter().all(|x| !x.message.contains("Add \"")), "{d:?}");
    }

    #[test]
    fn drone_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("fpv.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"fpv\"
kind = \"loiter\"
sprite = \"fpv.png\"
radius = 5
drops = { id = \"nothing\" }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance_tables".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            ".radius",
            "there is no [[ordnance]] \"nothing\"",
            "qm.toml has a drone ([[ordnance]] kind = \"loiter\"). Add \"loiter_ordnance\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"drones\"
name = \"Drones\"
replaces = \"allied\"

[[ordnance]]
id = \"fpv\"
kind = \"loiter\"
sprite = \"fpv.png\"
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Ordnance.register({ id = \"x:fpv\", kind = \"loiter\", sprite = \"frag\" })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance".to_string()]);
        for want in [
            "faction.toml has a drone",
            "The mod's Lua registers a drone",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
        let d = lua_feature_diagnostics(
            m.path(),
            &["ordnance".to_string(), "loiter_ordnance".to_string()],
        );
        assert!(
            d.iter().all(|x| !x.message.contains("loiter_ordnance")),
            "{d:?}"
        );
    }

    #[test]
    fn aircraft_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("heli.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"heli\"
kind = \"lands\"
sprite = \"heli.png\"
speed = 220
soldiers = [{ count = 2 }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance_tables".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter()
                .any(|t| t.contains("qm.toml has an aircraft") && t.contains("aircraft_ordnance")),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|t| t.contains("ordnance_speed")),
            "an aircraft's speed needs no ordnance_speed: {text:?}"
        );
        let d = lua_feature_diagnostics(
            m.path(),
            &[
                "ordnance_tables".to_string(),
                "aircraft_ordnance".to_string(),
            ],
        );
        assert!(
            !d.iter().any(|x| x.message.contains("aircraft_ordnance")),
            "{d:?}"
        );
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"air\"
name = \"Air\"
replaces = \"allied\"

[[ordnance]]
id = \"heli\"
kind = \"lands\"
sprite = \"heli.png\"
speed = 220
cargo = 2

[[vehicles]]
reskin = \"sherman\"
overlays = [{ file = \"heli.png\" }]
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Air.call(\"air:heli\", 400, 300)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "faction.toml has an aircraft ([[ordnance]] kind = \"lands\"). Add \"aircraft_ordnance\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0",
            "faction.toml has a vehicle's overlays. Add \"vehicle_overlays\" to \"qm_features\" in mod.json: a QuarterMaster older than 2.4.0",
            "The mod's Lua registers or calls in an aircraft",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        assert!(
            !text.iter().any(|t| t.contains("ordnance_speed")),
            "{text:?}"
        );
        // An aircraft's overlays in Lua are not a vehicle's.
        fs::remove_file(m.path().join("faction.toml")).unwrap();
        let lua = "QM.Ordnance.register({ id = \"heli\", kind = \"lands\", sprite = \"heli\", overlays = { { image = \"rotor\", spin = 900 } } })\nlocal t = QM.Vehicles.get(\"sherman\")\n";
        fs::write(m.path().join("lua/main.lua"), lua).unwrap();
        let gives = |d: &[ManifestDiagnostic]| {
            d.iter()
                .any(|x| x.message.contains("Lua gives vehicles overlays"))
        };
        let feats = ["ordnance".to_string(), "aircraft_ordnance".to_string()];
        assert!(!gives(&lua_feature_diagnostics(m.path(), &feats)));
        fs::write(
            m.path().join("lua/main.lua"),
            format!("{lua}QM.Vehicles.set(\"sherman\", {{ overlays = {{ {{ image = \"hatch\" }} }} }})\n"),
        )
        .unwrap();
        assert!(gives(&lua_feature_diagnostics(m.path(), &feats)));
    }

    #[test]
    fn civilians_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("civ/man")).unwrap();
        fs::write(m.path().join("civ/man/idle.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[civilians]]
looks = [{ id = \"man\", folder = \"civ/man\" }, { id = \"ghost\", folder = \"civ/ghost\" }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: civilians[0].looks[1].folder: no frames in \"civ/ghost\"",
            "qm.toml: civilians[0].looks[0]: has no scared frame",
            "qm.toml has [[civilians]]. Add \"civilians\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        let d = lua_feature_diagnostics(m.path(), &["civilians".to_string()]);
        assert!(
            !d.iter().any(|x| x.message.contains("Add \"civilians\"")),
            "{d:?}"
        );
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Events.on(\"civilian_killed\", function(c, by) end)\nQM.Civilians.scare(100, 100)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert!(
            d.iter()
                .any(|x| x.message.contains("The mod's Lua uses QM.Civilians")),
            "{d:?}"
        );
    }

    #[test]
    fn vehicle_fires_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"tow\"
kind = \"rifle\"

[[ordnance]]
id = \"shell\"
kind = \"mortar\"

[vehicles.halfTrack]
fires = \"tow\"

[vehicles.m5]
fires = \"shell\"

[vehicles.kubel]
fires = \"nothing\"

[vehicles.jeep]
fires = \"other_mod:rocket\"
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "vehicles.m5.fires: [[ordnance]] shell is kind = \"mortar\"",
            "vehicles.kubel.fires: \"nothing\" is not an [[ordnance]] id",
            "qm.toml has a vehicle's fires. Add \"vehicle_shots\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        assert!(
            !text
                .iter()
                .any(|t| t.contains("vehicles.halfTrack") || t.contains("vehicles.jeep")),
            "{text:?}"
        );
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"guns\"
name = \"Guns\"
replaces = \"allied\"

[[vehicles]]
reskin = \"m5\"
fires = \"other_mod:javelin\"
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Vehicles.set(\"pak38\", { fires = \"other_mod:atgm\" })\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        for want in [
            "faction.toml has a vehicle's fires",
            "The mod's Lua gives a vehicle fires",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
        let d = lua_feature_diagnostics(
            m.path(),
            &["vehicles".to_string(), "vehicle_shots".to_string()],
        );
        assert!(
            !d.iter().any(|x| x.message.contains("vehicle_shots")),
            "{d:?}"
        );
        // The word in a comment is not the key.
        fs::write(
            m.path().join("lua/main.lua"),
            "-- a copy, each time the game fires a wave\nQM.Vehicles.spawn(\"panzer4\")\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        assert!(
            !d.iter()
                .any(|x| x.message.contains("The mod's Lua gives a vehicle fires")),
            "{d:?}"
        );
    }

    #[test]
    fn vehicle_turrets_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("cupola.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"shell\"
kind = \"mortar\"

[vehicles.sherman]
turrets = [
  { id = \"cmdr\", parent = \"turret\", file = \"cupola.png\", gun = { fires = \"shell\" } },
  { id = \"loader\", parent = \"turret\", file = \"gone.png\", gun = { fires = \"nothing\" } },
  { id = \"pod\", gun = { fires = \"other_mod:rocket\" } },
]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "vehicles.sherman.turrets[1].file: there is no file gone.png",
            "vehicles.sherman.turrets[0].gun.fires: [[ordnance]] shell is kind = \"mortar\"",
            "vehicles.sherman.turrets[1].gun.fires: \"nothing\" is not an [[ordnance]] id in this qm.toml; give another mod's as \"<mod id>:<id>\", or the gun fires nothing",
            "qm.toml has vehicle turrets. Add \"vehicle_turrets\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        assert!(
            !text.iter().any(|t| t.contains("turrets[0].file")
                || t.contains("turrets[2]")
                || t.contains("vehicle_shots")),
            "{text:?}"
        );
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"armour\"
name = \"Armour\"
replaces = \"allied\"

[[vehicles]]
reskin = \"sherman\"
turrets = [{ id = \"cmdr\", parent = \"turret\" }]
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Events.on(\"turret_fired\", function(v, id, t) end)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        for want in [
            "faction.toml has a vehicle's turrets",
            "The mod's Lua gives vehicles turrets or listens for turret_fired",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
        let d = lua_feature_diagnostics(
            m.path(),
            &["vehicles".to_string(), "vehicle_turrets".to_string()],
        );
        assert!(
            !d.iter().any(|x| x.message.contains("vehicle_turrets")),
            "{d:?}"
        );
    }

    #[test]
    fn vehicle_overlays_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("hatch.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[vehicles.sherman]
overlays = [{ file = \"hatch.png\", follows = \"turret\" }, { file = \"gone.png\" }]

[vehicles.allied]
overlays = [{ file = \"hatch.png\", when = \"sometimes\" }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "vehicles.sherman.overlays[1].file: there is no file gone.png",
            "vehicles.allied.overlays[0].when: \"sometimes\"",
            "qm.toml has vehicle overlays. Add \"vehicle_overlays\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        assert!(
            !text
                .iter()
                .any(|t| t.contains("overlays[0].file: there is no file")),
            "{text:?}"
        );
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"armour\"
name = \"Armour\"
replaces = \"allied\"

[[vehicles]]
reskin = \"sherman\"
overlays = [{ file = \"hatch.png\" }]
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Vehicles.set(\"jeep\", { overlays = { { image = \"hatch\" } } })
QM.Events.on(\"vehicle_fired\", function(v, t) end)
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["vehicles".to_string()]);
        for want in [
            "faction.toml has a vehicle's overlays",
            "The mod's Lua gives vehicles overlays",
            "The mod's Lua listens for vehicle_fired",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
        let d = lua_feature_diagnostics(
            m.path(),
            &["vehicles".to_string(), "vehicle_overlays".to_string()],
        );
        assert!(
            d.iter()
                .all(|x| !x.message.contains("vehicle_overlays")
                    && !x.message.contains("vehicle_shots")),
            "{d:?}"
        );
    }

    #[test]
    fn guided_ordnance_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("javelin.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"javelin\"
kind = \"rifle\"
sprite = \"javelin.png\"
guided = { turn_rate = 0, targets = \"planes\" }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance_tables".to_string()]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "guided.turn_rate",
            "guided.targets",
            "qm.toml has an [[ordnance]] guided. Add \"guided_ordnance\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        fs::remove_file(m.path().join("qm.toml")).unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "schema = 1
id = \"guided\"
name = \"Guided\"
replaces = \"allied\"

[[ordnance]]
id = \"javelin\"
kind = \"rifle\"
sprite = \"javelin.png\"
guided = true
",
        )
        .unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.Ordnance.register({ id = \"x:atgm\", sprite = \"frag\", guided = true })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["ordnance".to_string()]);
        for want in [
            "faction.toml has an [[ordnance]] guided",
            "The mod's Lua registers ordnance with guided",
        ] {
            assert!(d.iter().any(|x| x.message.contains(want)), "{want}: {d:?}");
        }
        let d = lua_feature_diagnostics(
            m.path(),
            &["ordnance".to_string(), "guided_ordnance".to_string()],
        );
        assert!(
            d.iter().all(|x| !x.message.contains("guided_ordnance")),
            "{d:?}"
        );
    }

    #[test]
    fn objectives_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[conditions.workshop]
title = \"WORKSHOP\"
objective = { kind = \"destroy\", target = { object = \"car\", image = \"props/none.png\" } }

[conditions.hold]
title = \"HOLD\"
objective = { kind = \"hold\", target = \"front\" }
",
        )
        .unwrap();
        let features = ["conditions".to_string()];
        let d = lua_feature_diagnostics(m.path(), &features);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: conditions.hold.objective.seconds: hold needs the seconds",
            "qm.toml: conditions.workshop.objective.target.image: there is no file props/none.png",
            "Add \"objectives\"",
            "Add \"placed_objects\"",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        let features = [
            "conditions".to_string(),
            "objectives".to_string(),
            "placed_objects".to_string(),
        ];
        let d = lua_feature_diagnostics(m.path(), &features);
        assert!(d.iter().all(|x| !x.message.contains("Add \"")), "{d:?}");
    }

    #[test]
    fn sprite_variants_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("art")).unwrap();
        fs::write(m.path().join("art/sedan.png"), b"png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[sprites.car]
weight = 1
variants = [{ file = \"art/sedan.png\" }, { file = \"art/none.png\", weight = -2 }]

[sprites.church]
variants = [{ file = \"art/sedan.png\" }]

[sprites.mosque]
variants = [{ file = \"art/sedan.png\" }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: [sprites.car].variants[1].weight: a number, 0 or more.",
            "qm.toml: [sprites.car].variants[1].file: there is no file art/none.png in the mod",
            "qm.toml: [sprites.church].variants[0]: church is a building",
            "qm.toml: [sprites.mosque]: ",
            "Add \"map_variants\"",
        ] {
            assert!(
                text.iter().any(|t| t.starts_with(want) || t.contains(want)),
                "{want}: {text:?}"
            );
        }
        // A building's base name is known; a size rule's check doesn't ask for one.
        assert!(
            !text
                .iter()
                .any(|t| t.starts_with("qm.toml: [sprites.church]: ")),
            "{text:?}"
        );
        let features = ["map_variants".to_string()];
        let d = lua_feature_diagnostics(m.path(), &features);
        assert!(
            d.iter().all(|x| !x.message.contains("map_variants")),
            "{d:?}"
        );

        // A faction's variants need the feature too.
        let f = tempfile::tempdir().unwrap();
        fs::write(
            f.path().join("faction.toml"),
            "[sprites]
car = { variants = [{ file = \"art/sedan.png\" }] }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(f.path(), &["faction_sprite_sizes".to_string()]);
        assert!(
            d.iter().any(|x| x
                .message
                .contains("faction.toml has a [sprites] entry with variants")),
            "{d:?}"
        );
    }

    #[test]
    fn qm_toml_place_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("art")).unwrap();
        fs::write(m.path().join("art/logs.png"), b"png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[map.place]]
object = \"sandBags\"
image = \"art/logs.png\"
count = 0

[[map.place]]
image = \"art/none.png\"
destroyed = \"car_destroyed\"

[conditions.wire]
title = \"WIRE\"
place = [{ object = \"barbWire\", destroyed = \"art/gone.png\", aura = { buff = \"steady\" } }]
",
        )
        .unwrap();
        let features = ["conditions"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: map.place[0].count: at least 1.",
            "qm.toml: map.place[1].image: there is no file art/none.png in the mod",
            "qm.toml: conditions.wire.place[0].destroyed: there is no file art/gone.png in the mod",
            "Add \"placed_objects\"",
        ] {
            assert!(
                text.iter().any(|t| t.starts_with(want) || t.contains(want)),
                "{want}: {text:?}"
            );
        }
        // A placed object's aura is not a buff's.
        assert!(!text.iter().any(|t| t.contains("buff_auras")), "{text:?}");
        // A game image's name is not a file, and art/logs.png is there.
        assert!(
            !text
                .iter()
                .any(|t| t.contains("car_destroyed") || t.contains("logs")),
            "{text:?}"
        );
        let features = ["conditions", "placed_objects"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        assert!(
            d.iter().all(|x| !x.message.contains("placed_objects")),
            "{d:?}"
        );
    }

    #[test]
    fn campaign_where_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[conditions.car_bombs]
title = \"CAR BOMBS\"
where = { sectors = { 6 = \"always\" } }
",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[conditions.night]
title = \"NIGHT\"
where = { steps = [5, 30] }
",
        )
        .unwrap();
        let features = ["conditions"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        for want in [
            "qm.toml has a condition with a where",
            "faction.toml has a condition with a where",
        ] {
            assert!(
                d.iter().any(|x| x.message.starts_with(want)),
                "{want}: {d:?}"
            );
        }
        let with = ["conditions", "campaign_where"].map(String::from);
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("campaign_where")));
        // Every other table with one, at any depth.
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[waves]]
where = { sectors = [\"aachen\"] }
units = { grunt = 1 }

[[map.place]]
object = \"sandbag\"
looks = [{ file = \"a.png\", where = { steps = [1, 5] } }]
",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[[campaign.maps]]
where = { steps = [5, 30] }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        for want in [
            "qm.toml has a where block in [map], [waves]. Add \"campaign_where\"",
            "faction.toml has a where block in [campaign]. Add \"campaign_where\"",
        ] {
            assert!(
                d.iter().any(|x| x.message.starts_with(want)),
                "{want}: {d:?}"
            );
        }
    }

    #[test]
    fn condition_call_ins_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[conditions.mortars]
title = \"MORTARS\"
ordnance = [{ id = \"t:mortar\", every = 60, by = \"axis\" }]
",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[conditions.watched]
title = \"WATCHED\"
ordnance = [{ id = \"mortar\", at = \"squad\" }]
",
        )
        .unwrap();
        let features = ["conditions", "ordnance"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        for want in [
            "qm.toml has a condition's call-ins",
            "faction.toml has a condition's call-ins",
        ] {
            assert!(
                d.iter().any(|x| x.message.starts_with(want)),
                "{want}: {d:?}"
            );
        }
        let with = ["conditions", "ordnance", "condition_call_ins"].map(String::from);
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("condition_call_ins")));
    }

    /// 3.1.0's keys ask for their features, in qm.toml, faction.toml and Lua.
    #[test]
    fn newest_features_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]\nversion = \"1.0.0\"\n[vehicles.m10]\nfixed_gun = true\n[buffs.cheer]\nmorale_per_second = 1\n[map]\nplace = [{ object = \"fire\", at = \"front\" }]\n",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[weapon_kinds.spike.pose]\nname = \"thrust\"\n[standard_issue]\ndefault = \"m1\"\n",
        )
        .unwrap();
        let features = [
            "vehicle_guns",
            "fire",
            "steady_morale",
            "weapon_poses",
            "standard_issue",
        ];
        let d = lua_feature_diagnostics(m.path(), &[]);
        for f in features {
            let want = format!("Add \"{f}\"");
            assert_eq!(
                d.iter().filter(|x| x.message.contains(&want)).count(),
                1,
                "{f}"
            );
        }
        let d = lua_feature_diagnostics(m.path(), &features.map(String::from));
        assert!(!d.iter().any(|x| features
            .iter()
            .any(|f| x.message.contains(&format!("\"{f}\"")))));
    }

    #[test]
    fn image_names_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]\nversion = \"1.0.0\"\n\n[sprites.jeep]\nscale = 0.5\n\n[sprites.cloudl]\nscale = 0.5\n\n[sprites.example_badge]\nscale = 0.25\nnew = true\n\n[sprites.cloud1]\nscale = 2\n",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[sprites]\nexample_flag = { file = \"misc/flag.png\", new = true }\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter().any(|t| t.starts_with(
                "qm.toml: [sprites.jeep]: the game has no image \"jeep\" (near: jeepBody, jeep_husk, jeepDriver, jeepGunner, jeepTurret)"
            )),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|t| t.contains("[sprites.cloudl]") && t.contains("cloud1")),
            "{text:?}"
        );
        assert!(!text.iter().any(|t| t.contains("[sprites.example_badge]")));
        assert!(!text.iter().any(|t| t.contains("[sprites.cloud1]")));
        assert!(text
            .iter()
            .any(|t| t.starts_with("faction.toml has a [sprites] entry with new")));
        let with = ["new_images".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("new_images")));
    }

    #[test]
    fn ordnance_vehicle_damage_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[[ordnance]]
id = \"shell\"
kind = \"artillery\"
vehicle_damage = { default = 2 }
",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[[ordnance]]
id = \"shell\"
kind = \"artillery\"
vehicle_damage = { tiger = 0.5 }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter()
                .any(|t| t.starts_with("qm.toml has an [[ordnance]] vehicle_damage")),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|t| t.contains("faction.toml has an [[ordnance]] vehicle_damage")),
            "{text:?}"
        );
        let with = ["ordnance_vehicle_damage".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("ordnance_vehicle_damage")));
    }

    #[test]
    fn crew_looks_and_dismounts_lint() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("looks")).unwrap();
        fs::write(dir.path().join("looks/bailout.png"), "png").unwrap();
        let asks = |toml: &str, feature: &str| {
            fs::write(dir.path().join("faction.toml"), toml).unwrap();
            let ask = format!("Add \"{feature}\" to");
            let count = |listed: &[String]| {
                lua_feature_diagnostics(dir.path(), listed)
                    .iter()
                    .filter(|d| d.message.contains(&ask))
                    .count()
            };
            assert_eq!(count(&[feature.to_string()]), 0, "listed: {toml}");
            count(&[]) == 1
        };
        for toml in [
            "[units.base]\nfolder = \"looks\"\n",
            "[[units.base.variants]]\nid = \"a\"\nfolder = \"looks\"\n",
            "[classes.medic]\nfolder = \"looks\"\n",
            "[classes.medic.frames]\nbailout = \"looks/bailout.png\"\n",
            "[classes.medic]\nunits = [\"tank_crew\"]\n",
        ] {
            assert!(asks(toml, "crews"), "{toml}");
        }
        assert!(!asks("[classes.medic]\nunits = [\"para\"]\n", "crews"));
        let riders = "reskin = \"opel\"\ndismounts = { unit = \"ss\" }\n";
        for toml in [
            format!("[[vehicles]]\n{riders}"),
            format!("[[axis.vehicles]]\n{riders}"),
            "[[vehicle_variants]]\nof = \"opel\"\ndismounts = { unit = \"ss\" }\n".to_string(),
        ] {
            assert!(asks(&toml, "vehicles"), "{toml}");
        }
        assert!(!asks("[[vehicles]]\nreskin = \"opel\"\nname = \"Truck\"\n", "vehicles"));
    }

    #[test]
    fn unit_own_size_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[units.base]
folder = \"units/base\"
own_size = true
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert!(
            d.iter()
                .any(|x| x.message.starts_with("faction.toml has own_size on a unit")),
            "{d:?}"
        );
        let with = ["unit_own_size".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("unit_own_size")));
    }

    #[test]
    fn campaign_maps_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("art")).unwrap();
        fs::write(m.path().join("art/sand1.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[campaign]
snow = false

[[campaign.maps]]
where = { steps = [1, 1] }
builder = \"ruined\"

[[campaign.maps]]
builder = \"moon\"

[[campaign.maps]]
sprites = { bg1 = \"art/sand1.png\", bg2 = \"art/gone.png\" }
",
        )
        .unwrap();
        fs::write(
            m.path().join("faction.toml"),
            "[campaign]
snow = false
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "qm.toml: [campaign].maps[1].builder: \"moon\" is not one of the game's map builders",
            "qm.toml has [campaign]. Add \"campaign_maps\"",
            "faction.toml has [campaign]. Add \"campaign_maps\"",
        ] {
            assert!(text.iter().any(|t| t.starts_with(want)), "{want}: {text:?}");
        }
        // The missing file is named; the one that is there is not.
        assert!(text
            .iter()
            .any(|t| t.contains("[campaign] maps[2] sprites.bg2: there is no file art/gone.png")));
        assert!(!text.iter().any(|t| t.contains("sprites.bg1")));
        let with = ["campaign_maps".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("Add \"campaign_maps\"")));
        // No length: campaign_length isn't asked for.
        assert!(!text.iter().any(|t| t.contains("campaign_length")));
    }

    #[test]
    fn campaign_length_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]\nversion = \"1.0.0\"\n\n[campaign]\nlength = 200\ndays = 150\n",
        )
        .unwrap();
        let maps = ["campaign_maps".to_string()];
        let d = lua_feature_diagnostics(m.path(), &maps);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter()
                .any(|t| t.starts_with("[campaign] sets length or days. Add \"campaign_length\"")),
            "{text:?}"
        );
        assert!(text.iter().any(|t| t.contains("can't be won")), "{text:?}");
        let both = ["campaign_maps".to_string(), "campaign_length".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &both)
            .iter()
            .all(|x| !x.message.contains("Add \"campaign_length\"")));
        // setLength from Lua asks for it too.
        let l = tempfile::tempdir().unwrap();
        fs::write(
            l.path().join("main.lua"),
            "QM.Campaign.setLength(\"example_mod\", 120)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(l.path(), &maps);
        assert!(
            d.iter()
                .any(|x| x.message.contains("QM.Campaign.setLength")),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(l.path(), &both)
            .iter()
            .all(|x| !x.message.contains("Add \"campaign_length\"")));
    }

    #[test]
    fn era_weapons_lint() {
        let asks = |files: &[(&str, &str)]| -> bool {
            let m = tempfile::tempdir().unwrap();
            for (name, text) in files {
                fs::write(m.path().join(name), text).unwrap();
            }
            lua_feature_diagnostics(m.path(), &[])
                .iter()
                .any(|x| x.message.contains("Add \"era_weapons\""))
        };
        let faction = "schema = 1\nid = \"example_army\"\nreplaces = \"allied\"\n\n[weapon_kinds.blade]\nranged = false\n";
        assert!(
            asks(&[("faction.toml", faction)]),
            "a faction's hand-to-hand weapon"
        );
        let qm =
            "[manifest]\nversion = \"1.0.0\"\n\n[[explosions]]\nid = \"arrow\"\nimpact = true\n";
        assert!(asks(&[("qm.toml", qm)]), "an impact explosion in qm.toml");
        let volley = "[manifest]\nversion = \"1.0.0\"\n\n[abilities.fire_by_rank]\nname = \"Fire\"\nvolley = true\n";
        assert!(asks(&[("qm.toml", volley)]), "a volley ability in qm.toml");
        let lua = "QM.Events.on(\"soldier_fired\", function() end, \"example_mod\")\n";
        assert!(asks(&[("main.lua", lua)]), "soldier_fired in Lua");
        let plain =
            "[manifest]\nversion = \"1.0.0\"\n\n[[explosions]]\nid = \"big\"\nfrag_damage = 90\n";
        assert!(!asks(&[("qm.toml", plain)]), "an ordinary explosion");
    }

    #[test]
    fn condition_sprites_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("art")).unwrap();
        fs::write(m.path().join("art/smoke.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[conditions.oil_fires]
title = \"OIL FIRES\"
sprites = { cloud1 = \"art/smoke.png\", cloud2 = { file = \"art/gone.png\", scale = 2 } }
",
        )
        .unwrap();
        let features = ["conditions"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter().any(|t| t
                .contains("[conditions.oil_fires] sprites.cloud2: there is no file art/gone.png")),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|t| t.contains("sprites.cloud1")),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|t| t.starts_with("qm.toml has a condition with sprites")),
            "{text:?}"
        );
        fs::write(
            m.path().join("faction.toml"),
            "[conditions.night]
title = \"NIGHT\"
sprites = { cloud1 = \"art/smoke.png\" }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &features);
        assert!(
            d.iter().any(|x| x
                .message
                .starts_with("faction.toml has a condition with sprites")),
            "{d:?}"
        );
        let with = ["conditions", "condition_sprites"].map(String::from);
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("condition_sprites")));
    }

    #[test]
    fn qm_toml_icon_files_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("icons")).unwrap();
        fs::write(m.path().join("icons/party.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[perks.party]
name = \"Party\"
text = \"Party.\"
icon = \"icons/party.png\"

[conditions.mud]
title = \"MUD\"
icon = \"icons/mud.png\"

[abilities.reinforcements]
icon = \"abilityIcon1\"
",
        )
        .unwrap();
        let features = ["perks", "conditions", "abilities"].map(String::from);
        let d = lua_feature_diagnostics(m.path(), &features);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        assert!(
            text.iter()
                .any(|t| t.contains("[conditions.mud] icon: there is no file icons/mud.png")),
            "{text:?}"
        );
        assert!(
            !text
                .iter()
                .any(|t| t.contains("[perks.party] icon: there is no file")),
            "{text:?}"
        );
        assert!(
            text.iter().any(|t| t
                .contains("[perks.party], [conditions.mud] take an icon from a file")
                && t.contains("\"icon_files\"")),
            "{text:?}"
        );
        assert!(
            !text.iter().any(|t| t.contains("reinforcements")),
            "an image name: {text:?}"
        );
        let mut with = features.to_vec();
        with.push("icon_files".into());
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("icon_files")));
    }

    #[test]
    fn vehicle_wrecks_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("vehicles/m20")).unwrap();
        fs::write(m.path().join("vehicles/m20/wreck.png"), "png").unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[manifest]
version = \"1.0.0\"

[vehicles.m20]
wreck = \"vehicles/m20/wreck.png\"

[vehicles.churchill]
wreck = \"vehicles/churchill/wreck.png\"

[vehicles.axis]
wreck = \"vehicles/m20/wreck.png\"

[vehicles.jeep]
wreck = \"vehicles/jeep.txt\"
",
        )
        .unwrap();
        let features = ["vehicles".to_string()];
        let d = lua_feature_diagnostics(m.path(), &features);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        assert!(
            has("vehicles.churchill.wreck: there is no file vehicles/churchill/wreck.png"),
            "{text:?}"
        );
        assert!(!has("vehicles.m20.wreck: there is no file"), "{text:?}");
        assert!(
            has("vehicles.axis.wreck: a wreck is one vehicle's"),
            "{text:?}"
        );
        assert!(
            has("vehicles.jeep.wreck: \"vehicles/jeep.txt\" is not an image"),
            "{text:?}"
        );
        assert!(has("Add \"vehicle_wrecks\""), "{text:?}");
        let with = ["vehicles".to_string(), "vehicle_wrecks".to_string()];
        assert!(lua_feature_diagnostics(m.path(), &with)
            .iter()
            .all(|x| !x.message.contains("\"vehicle_wrecks\"")));
    }
    use super::*;

    #[test]
    fn feature_asks_are_read_and_folded_into_one() {
        let ask = |n: &str| {
            ManifestDiagnostic::warning(format!(
                "qm.toml has [x]. Add \"{n}\" to \"qm_features\" in mod.json: why."
            ))
        };
        assert_eq!(
            requested_feature(&ask("civilians").message),
            Some("civilians")
        );
        // A name this QuarterMaster doesn't have, and a maybe, are not asks.
        assert_eq!(requested_feature(&ask("teleport").message), None);
        assert_eq!(
            requested_feature(
                "If an ordnance has it, add \"ordnance_vehicle_damage\" to \"qm_features\"."
            ),
            None
        );
        let mut d = vec![
            ask("civilians"),
            ManifestDiagnostic::error("something else"),
            ask("item_pools"),
            ask("civilians"),
        ];
        let names = fold_requested_features(&mut d, "Run qm lint --fix to add them.");
        assert_eq!(names, ["civilians", "item_pools"]);
        assert_eq!(d.len(), 2, "{d:?}");
        assert_eq!(d[0].message, "something else");
        assert!(
            d[1].message.contains("lacks \"civilians\", \"item_pools\""),
            "{}",
            d[1].message
        );
        // Nothing asked: nothing added.
        let mut none = vec![ManifestDiagnostic::error("x")];
        assert!(fold_requested_features(&mut none, "").is_empty());
        assert_eq!(none.len(), 1);
    }

    #[test]
    fn lint_warns_when_the_short_form_is_used_without_its_feature_name() {
        let tmp = tempfile::tempdir().unwrap();
        let short = "[manifest]\nversion = \"1.0.0\"\n\n[[pattern]]\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"after\"\npayload = \"y\"\n\n[[copy]]\ntarget = \"main.lua\"\nposition = \"append\"\npayload = \"z\"\n";
        fs::write(tmp.path().join("qm.toml"), short).unwrap();
        let d = short_form_diagnostic(tmp.path(), &[]).unwrap();
        assert!(d.message.contains("[[pattern]], [[copy]]"), "{}", d.message);
        assert!(d.message.contains("short_patches"));
        // Listed: nothing to say.
        assert!(short_form_diagnostic(tmp.path(), &["short_patches".to_string()]).is_none());
        // The long form needs no feature.
        let long = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = \"x\"\nposition = \"after\"\npayload = \"y\"\n";
        fs::write(tmp.path().join("qm.toml"), long).unwrap();
        assert!(short_form_diagnostic(tmp.path(), &[]).is_none());
    }

    #[test]
    fn lint_warns_when_manifest_priority_is_set_beside_mod_json() {
        let tmp = tempfile::tempdir().unwrap();
        let json =
            r#"{"id": "example_mod", "name": "Example", "version": "1.0.0", "load_priority": 20}"#;
        let manifest = qm_schema::ModManifest::from_json_str(json).unwrap();
        fs::write(tmp.path().join("mod.json"), json).unwrap();
        fs::write(tmp.path().join("qm.toml"), "[manifest]\npriority = 5\n").unwrap();
        let d = unused_manifest_priority(tmp.path(), &manifest);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(
            d[0].message
                .starts_with("qm.toml: [manifest] priority 5 is not used"),
            "{}",
            d[0].message
        );
        // The same number: nothing changes.
        fs::write(tmp.path().join("qm.toml"), "[manifest]\npriority = 20\n").unwrap();
        assert!(unused_manifest_priority(tmp.path(), &manifest).is_empty());
        // Without mod.json it is the mod's priority.
        fs::write(tmp.path().join("qm.toml"), "[manifest]\npriority = 5\n").unwrap();
        fs::remove_file(tmp.path().join("mod.json")).unwrap();
        assert!(unused_manifest_priority(tmp.path(), &manifest).is_empty());
    }

    #[test]
    fn lint_warns_when_a_submenu_is_used_without_its_feature_name() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = r#"
[[options]]
id = "advanced"
label = "Advanced"
type = "submenu"

[[options]]
id = "flag"
label = "Flag"
type = "checkbox"
default = true
submenu = "advanced"
"#;
        fs::write(tmp.path().join("config.toml"), cfg).unwrap();
        let d = submenu_diagnostic(tmp.path(), &[]).unwrap();
        assert!(d.message.contains("config_submenus"), "{}", d.message);
        assert!(submenu_diagnostic(tmp.path(), &["config_submenus".to_string()]).is_none());
        // No submenu, or no options at all: nothing to say.
        let plain = r#"
[[options]]
id = "flag"
label = "Flag"
"#;
        fs::write(tmp.path().join("config.toml"), plain).unwrap();
        assert!(submenu_diagnostic(tmp.path(), &[]).is_none());
        fs::remove_file(tmp.path().join("config.toml")).unwrap();
        assert!(submenu_diagnostic(tmp.path(), &[]).is_none());
    }

    #[test]
    fn lint_warns_when_an_option_overwrites_a_setting_of_the_games() {
        let config = "[[options]]\nid = \"music\"\nlabel = \"Music\"\n\n[[options]]\nid = \"text_cues\"\nlabel = \"Cues\"\n\n[[options]]\nid = \"waves\"\nlabel = \"Waves\"\naliases = [\"maxWave\"]\n\n[[options]]\nid = \"fps\"\nlabel = \"Frames\"\ntype = \"separator\"\n\n[[options]]\nid = \"my_music\"\nlabel = \"My music\"\n";
        let (_m, r) = linted(&[("qm.toml", EMPTY_TOML), ("config.toml", config)]);
        let text: Vec<_> = said(&r)
            .into_iter()
            .filter(|m| m.contains("overwrites"))
            .collect();
        assert_eq!(text.len(), 3, "{text:?}");
        assert!(text[0].contains("\"music\"") && text[0].contains("(player.option_music)"));
        assert!(text[1].contains("(player.option_textCues)"));
        assert!(text[2].contains("\"waves\"") && text[2].contains("(mnb3Tomnb2_maxWave)"));

        // The list is the game's.
        let base = qm_schema::dev_decompile!();
        if !base.join("main.lua").is_file() {
            eprintln!("skipping: decompiled game sources not found");
            return;
        }
        let re = regex::Regex::new(r"\b(?:player\.option_|mnb3Tomnb2_)([A-Za-z]+)").unwrap();
        let mut game = std::collections::BTreeSet::new();
        for dir in [base.clone(), base.join("includes")] {
            for file in fs::read_dir(dir).unwrap().flatten() {
                if file.path().extension().is_some_and(|e| e == "lua") {
                    let code = fs::read(file.path()).unwrap();
                    let code = String::from_utf8_lossy(&code);
                    game.extend(re.captures_iter(&code).map(|c| c[1].to_string()));
                }
            }
        }
        assert_eq!(game, GAME_OPTIONS.iter().map(|s| s.to_string()).collect());
    }

    #[test]
    fn lint_warns_when_a_text_option_is_used_without_its_feature_name() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("config.toml"),
            "[[options]]\nid = \"name\"\nlabel = \"Name\"\ntype = \"text\"\ndefault = \"\"\n",
        )
        .unwrap();
        let d = text_option_diagnostic(tmp.path(), &[]).unwrap();
        assert!(d.message.contains("config_text"), "{}", d.message);
        assert!(text_option_diagnostic(tmp.path(), &["config_text".to_string()]).is_none());
        fs::write(
            tmp.path().join("config.toml"),
            "[[options]]\nid = \"flag\"\nlabel = \"Flag\"\nlocked = true\n",
        )
        .unwrap();
        assert!(text_option_diagnostic(tmp.path(), &[]).is_none());
    }

    #[test]
    fn sound_lines_are_checked_with_their_files_and_want_their_feature() {
        let tmp = tempfile::tempdir().unwrap();
        fs::create_dir_all(tmp.path().join("vo")).unwrap();
        fs::write(tmp.path().join("vo/a.ogg"), b"x").unwrap();
        fs::write(
            tmp.path().join("qm.toml"),
            "[manifest]\nversion = \"1.0.0\"\n\n[sound_lines.contact]\nfiles = [\"vo/a.ogg\", \"vo/gone.ogg\"]\nreplaces = [\"contact\"]\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(tmp.path(), &[]);
        let text: Vec<&str> = d.iter().map(|d| d.message.as_str()).collect();
        assert!(
            text.iter().any(|m| m.contains(
                "qm.toml [sound_lines].contact: there is no file vo/gone.ogg in the mod"
            )),
            "{text:?}"
        );
        assert!(
            text.iter()
                .any(|m| m.starts_with("qm.toml has [sound_lines]. Add \"sound_lines\"")),
            "{text:?}"
        );
        // A sounds.toml alone wants the feature too; the directory lint checks its lines.
        let s = tempfile::tempdir().unwrap();
        fs::write(
            s.path().join("sounds.toml"),
            "[sound_lines.q]\nfiles = []\nreplaces = [\"crateJoke\"]\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(s.path(), &[]);
        assert!(
            d.iter()
                .any(|d| d.message.starts_with("The mod has a sounds.toml")),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(s.path(), &["sound_lines".to_string()]).is_empty());
    }

    #[test]
    fn lint_warns_when_a_lua_api_is_used_without_its_feature_name() {
        let tmp = tempfile::tempdir().unwrap();
        fs::write(
            tmp.path().join("events.lua"),
            "QM.Events.on(\"battle_start\", function() end)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(tmp.path(), &[]);
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("\"events\""), "{}", d[0].message);
        assert!(lua_feature_diagnostics(tmp.path(), &["events".to_string()]).is_empty());
        fs::write(
            tmp.path().join("grenade.lua"),
            "QM.Ordnance.register({ id = \"x\" })\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(tmp.path(), &["events".to_string()]);
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("\"ordnance\""), "{}", d[0].message);
        assert!(lua_feature_diagnostics(
            tmp.path(),
            &["events".to_string(), "ordnance".to_string()]
        )
        .is_empty());
        // A combat event.
        let c = tempfile::tempdir().unwrap();
        fs::write(
            c.path().join("payouts.lua"),
            "-- promoted soldiers earn more\nQM.Events.on('soldier_killed', function(v, k, w) end)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(c.path(), &["events".to_string()]);
        assert_eq!(d.len(), 1);
        assert!(
            d[0].message.contains("\"combat_events\""),
            "{}",
            d[0].message
        );
        assert!(lua_feature_diagnostics(
            c.path(),
            &["events".to_string(), "combat_events".to_string()]
        )
        .is_empty());
        fs::write(
            c.path().join("payouts.lua"),
            "-- promoted soldiers earn more\nQM.Events.on(\"battle_start\", function() end)\n",
        )
        .unwrap();
        assert!(lua_feature_diagnostics(c.path(), &["events".to_string()]).is_empty());
        // soldier_spawned.
        fs::write(
            c.path().join("payouts.lua"),
            "QM.Events.on(\"soldier_spawned\", function(s, kind) end)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(c.path(), &["events".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"soldier_events\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(
            c.path(),
            &["events".to_string(), "soldier_events".to_string()]
        )
        .is_empty());
        // QM.Save.
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("tally.lua"),
            "QM.Save.set(\"tally\", \"kills\", 3)
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("\"mod_save\""), "{}", d[0].message);
        assert!(lua_feature_diagnostics(m.path(), &["mod_save".to_string()]).is_empty());
        // QM.Files.
        fs::write(
            m.path().join("tally.lua"),
            "local text = QM.Files.read(\"example_mod\", \"names.txt\")\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        assert_eq!(d.len(), 1);
        assert!(d[0].message.contains("\"mod_files\""), "{}", d[0].message);
        assert!(lua_feature_diagnostics(m.path(), &["mod_files".to_string()]).is_empty());
        // QuarterMaster's buff numbers, in qm.toml or the Lua.
        let b = tempfile::tempdir().unwrap();
        fs::write(
            b.path().join("qm.toml"),
            "[buffs.iotv]
time = \"lasting\"
plates = 2
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(b.path(), &["buffs".to_string()]);
        assert_eq!(d.len(), 1, "{d:?}");
        assert!(
            d[0].message.contains("\"buff_numbers\""),
            "{}",
            d[0].message
        );
        assert!(lua_feature_diagnostics(
            b.path(),
            &["buffs".to_string(), "buff_numbers".to_string()]
        )
        .is_empty());
        fs::remove_file(b.path().join("qm.toml")).unwrap();
        fs::write(
            b.path().join("armour.lua"),
            "QM.Buffs.define(\"x:vest\", { morale_resist = 0.5 })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(b.path(), &["buffs".to_string()]);
        assert_eq!(d.len(), 1, "{d:?}");
        // Auras and held_by, in qm.toml or the Lua.
        let a = tempfile::tempdir().unwrap();
        fs::write(
            a.path().join("qm.toml"),
            "[buffs.lead]
pin_resist = 10
aura = { radius = 150 }
held_by = { classes = [\"officer\"] }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(a.path(), &["buffs".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"buff_auras\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(
            a.path(),
            &["buffs".to_string(), "buff_auras".to_string()]
        )
        .is_empty());
        fs::remove_file(a.path().join("qm.toml")).unwrap();
        fs::write(
            a.path().join("lead.lua"),
            "QM.Buffs.define(\"x:lead\", { pin_resist = 10, held_by = { ranks = { 3 } } })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(a.path(), &["buffs".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"buff_auras\""),
            "{d:?}"
        );
        // Buffs on objects: in a [buffs] entry; a place entry's cover is not one.
        let o = tempfile::tempdir().unwrap();
        let feats = |more: &[&str]| -> Vec<String> {
            ["buffs", "buff_auras"]
                .iter()
                .chain(more)
                .map(|s| s.to_string())
                .collect()
        };
        fs::write(
            o.path().join("qm.toml"),
            "[map]
place = [{ object = \"sandBags\", cover = 40 }]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(o.path(), &feats(&[]));
        assert!(
            !d.iter().any(|x| x.message.contains("object_buffs")),
            "{d:?}"
        );
        fs::write(
            o.path().join("qm.toml"),
            "[buffs.thicket]
move_bonus = -10
held_by = { objects = [\"example_mod:bush\"] }
aura = { radius = 60, scale = 0.5 }
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(o.path(), &feats(&[]));
        assert!(
            d.len() == 1 && d[0].message.contains("\"object_buffs\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(o.path(), &feats(&["object_buffs"])).is_empty());
        fs::write(
            o.path().join("qm.toml"),
            "[buffs.hard]
cover = 20
held_by = { classes = [\"engy\"] }
",
        )
        .unwrap();
        assert_eq!(lua_feature_diagnostics(o.path(), &feats(&[])).len(), 1);
        // A condition's keys, in qm.toml.
        let c = tempfile::tempdir().unwrap();
        fs::write(
            c.path().join("qm.toml"),
            "[conditions.dark]
title = \"Dark\"
darkness = 0.5
blocks = [\"artillery\"]
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(c.path(), &["conditions".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"condition_keys\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(
            c.path(),
            &["conditions".to_string(), "condition_keys".to_string()]
        )
        .is_empty());
        // An ability's kinds, in Lua.
        let k = tempfile::tempdir().unwrap();
        fs::write(
            k.path().join("ambulance.lua"),
            "QM.Abilities.define(\"x:air_ambulance\", { name = \"Air ambulance\", heal = { radius = 200 }, uses = 2 })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(k.path(), &["abilities".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"ability_kinds\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(
            k.path(),
            &["abilities".to_string(), "ability_kinds".to_string()]
        )
        .is_empty());
        // Unit variants in a faction's Axis half, and a class look; QM.Art in Lua.
        let u = tempfile::tempdir().unwrap();
        fs::write(
            u.path().join("faction.toml"),
            "schema = 1\n\n[classes.medic]\nfolder = \"units/medic\"\n\n[axis.units.base]\n\n[[axis.units.base.variants]]\nid = \"desert\"\n",
        )
        .unwrap();
        let sides = ["faction_sides".to_string()];
        let d = lua_feature_diagnostics(u.path(), &sides);
        assert!(
            d.len() == 1 && d[0].message.contains("\"unit_art\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(
            u.path(),
            &["faction_sides".to_string(), "unit_art".to_string()]
        )
        .is_empty());
        let l = tempfile::tempdir().unwrap();
        fs::write(
            l.path().join("looks.lua"),
            "QM.Art.variant(\"sarge\", \"desert\", { images = { idle = \"desert_idle\" } })\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(l.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"unit_art\""),
            "{d:?}"
        );
        // Held launchers: hold points on a unit and [launchers]; QM.Art.launcher alone in Lua.
        let h = tempfile::tempdir().unwrap();
        fs::write(
            h.path().join("faction.toml"),
            "schema = 1\n\n[launchers.faust]\nimage = \"l/faust.png\"\n\n[units.base]\nhold = { bazooka1 = [40, 30] }\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(h.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"held_launchers\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(h.path(), &["held_launchers".to_string()]).is_empty());
        let hl = tempfile::tempdir().unwrap();
        fs::write(
            hl.path().join("held.lua"),
            "QM.Art.launcher(\"faust\", { image = \"my_faust\" })\nQM.Art.hold(\"allied\", { bazooka1 = { 40, 30 } })\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(hl.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"held_launchers\""),
            "{d:?}"
        );
        // A faction's ordnance.
        let f = tempfile::tempdir().unwrap();
        fs::write(
            f.path().join("faction.toml"),
            "schema = 1\n\n[[ ordnance ]]  # grenades\nid = \"g\"\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(f.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("faction.toml has [[ordnance]]"),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(f.path(), &["ordnance".to_string()]).is_empty());
        // A faction's skills.
        let k = tempfile::tempdir().unwrap();
        fs::write(
            k.path().join("faction.toml"),
            "schema = 1\n\n[[skills]]\nclass = \"rifle\"\nslot = 1\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(k.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("faction.toml has [[skills]]"),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(k.path(), &["skills".to_string()]).is_empty());
        // A faction's rank names and sized sprites.
        let r = tempfile::tempdir().unwrap();
        fs::write(
            r.path().join("faction.toml"),
            "schema = 1

[ranks]
soldier = [\"A\"]

[sprites]
rank_1 = { file = \"r.png\", size = [18, 22] }
flag = \"f.png\"
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(r.path(), &[]);
        assert!(d.len() == 2, "{d:?}");
        assert!(
            d.iter()
                .any(|m| m.message.contains("faction.toml has [ranks]")),
            "{d:?}"
        );
        assert!(
            d.iter()
                .any(|m| m.message.contains("\"faction_sprite_sizes\"")),
            "{d:?}"
        );
        // In [[faction]] blocks, a side's [[skills]] and ranks are found too.
        let blocks = tempfile::tempdir().unwrap();
        fs::write(
            blocks.path().join("faction.toml"),
            "schema = 1\n\n[[faction]]\nid = \"a\"\nname = \"A\"\nreplaces = \"allied\"\n\n[[faction]]\nid = \"b\"\nname = \"B\"\nreplaces = \"axis\"\n\n[faction.ranks]\nsoldier = [\"A\"]\n\n[[faction.skills]]\nclass = \"rifle\"\nslot = 1\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(blocks.path(), &[]);
        assert!(
            d.iter()
                .any(|m| m.message.contains("faction.toml has [ranks]"))
                && d.iter()
                    .any(|m| m.message.contains("faction.toml has [[skills]]")),
            "{d:?}"
        );
        let both = ["ranks".to_string(), "faction_sprite_sizes".to_string()];
        assert!(lua_feature_diagnostics(r.path(), &both).is_empty());
        // Grenade reskins and skill backdrops.
        let g = tempfile::tempdir().unwrap();
        fs::write(
            g.path().join("faction.toml"),
            "schema = 1

[[ordnance]]
reskin = \"contact_frag\"

[[ordnance]]
id = \"x\"
skill = { class = \"rifle\", slot = 1, sprite_icon = true }
",
        )
        .unwrap();
        let feats = ["ordnance".to_string()];
        let d = lua_feature_diagnostics(g.path(), &feats);
        assert!(d.len() == 2, "{d:?}");
        assert!(
            d.iter().any(|m| m.message.contains("\"grenade_reskins\"")),
            "{d:?}"
        );
        assert!(
            d.iter().any(|m| m.message.contains("\"skill_backdrops\"")),
            "{d:?}"
        );
        fs::write(
            g.path().join("faction.toml"),
            "schema = 1

[[skills]]
class = \"medic\"
slot = 4
backdrop = true
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(g.path(), &["skills".to_string()]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"skill_backdrops\""),
            "{d:?}"
        );
        let all = [
            "ordnance".to_string(),
            "grenade_reskins".to_string(),
            "skill_backdrops".to_string(),
        ];
        assert!(lua_feature_diagnostics(g.path(), &all).is_empty());
        // The units added in 2.4.0 and keep_game.
        let u = tempfile::tempdir().unwrap();
        for (text, warned) in [
            (
                "[units.base]
folder = \"u\"
",
                false,
            ),
            (
                "[units.ss]
folder = \"u\"
",
                true,
            ),
            (
                "[units.french]
keep_game = true
",
                true,
            ),
            (
                "[units.sarge]
copy_from = \"grunt\"
",
                true,
            ),
        ] {
            fs::write(
                u.path().join("faction.toml"),
                format!(
                    "schema = 1

{text}"
                ),
            )
            .unwrap();
            let d = lua_feature_diagnostics(u.path(), &[]);
            assert_eq!(
                d.iter()
                    .any(|m| m.message.contains("\"faction_unit_tags\"")),
                warned,
                "{text}: {d:?}"
            );
            assert!(
                lua_feature_diagnostics(u.path(), &["faction_unit_tags".to_string()]).is_empty()
            );
        }
        // tank_crew and a bailout frame ask for crews.
        for (text, warned) in [
            ("[units.tank_crew]\nfolder = \"x\"\n", true),
            ("[units.base]\nframes = { bailout = \"b.png\" }\n", true),
            (
                "[[units.crew.variants]]\nid = \"v\"\nframes = { bailout = \"b.png\" }\n",
                true,
            ),
            ("[units.base]\nframes = { idle = \"b.png\" }\n", false),
        ] {
            fs::write(
                u.path().join("faction.toml"),
                format!("schema = 1\n\n{text}"),
            )
            .unwrap();
            let d = lua_feature_diagnostics(u.path(), &["faction_unit_tags".to_string()]);
            assert_eq!(
                d.iter().any(|m| m.message.contains("Add \"crews\"")),
                warned,
                "{text}: {d:?}"
            );
            let both = ["faction_unit_tags".to_string(), "crews".to_string()];
            let d = lua_feature_diagnostics(u.path(), &both);
            assert!(
                !d.iter().any(|m| m.message.contains("Add \"crews\"")),
                "{text}: {d:?}"
            );
        }
        // [intro], promotion_skill and weapon traits.
        let t = tempfile::tempdir().unwrap();
        fs::write(
            t.path().join("faction.toml"),
            "schema = 1

[intro]
date = \"1943\"

[ranks]
promotion_skill = [5, 5, 5]

[weapon_kinds.at_rifle]
like = \"boysRifle\"
ammo = \"magazine\"

[[weapons]]
tag = \"ptrd\"
based_on = \"boysRifle\"
kind = \"at_rifle\"
suppressed = true
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(t.path(), &["ranks".to_string()]);
        assert!(d.len() == 4, "{d:?}");
        for f in [
            "faction_intro",
            "promotion_skill",
            "weapon_traits",
            "weapon_kinds",
        ] {
            assert!(
                d.iter().any(|m| m.message.contains(&format!("\"{f}\""))),
                "{f}: {d:?}"
            );
        }
        let all = [
            "ranks".to_string(),
            "faction_intro".to_string(),
            "promotion_skill".to_string(),
            "weapon_traits".to_string(),
            "weapon_kinds".to_string(),
        ];
        assert!(lua_feature_diagnostics(t.path(), &all).is_empty());
        // Halves, side words and speed.
        let h = tempfile::tempdir().unwrap();
        fs::write(
            h.path().join("faction.toml"),
            "schema = 1
replaces = \"allied\"

[[ordnance]]
id = \"pwm\"
replaces = \"contact_frag\"
sides = \"both\"
speed = 450

[[ordnance]]
id = \"rg\"
replaces_frag = true
explosion = \"molotov\"

[axis]
name = \"Wehrmacht\"
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(h.path(), &["ordnance".to_string()]);
        for f in [
            "faction_sides",
            "ordnance_replaces",
            "ordnance_speed",
            "ordnance_effects",
        ] {
            assert!(
                d.iter().any(|m| m.message.contains(&format!("\"{f}\""))),
                "{f}: {d:?}"
            );
        }
        assert_eq!(d.len(), 4, "{d:?}");
        let all = [
            "ordnance".to_string(),
            "faction_sides".to_string(),
            "ordnance_replaces".to_string(),
            "ordnance_speed".to_string(),
            "ordnance_effects".to_string(),
        ];
        assert!(lua_feature_diagnostics(h.path(), &all).is_empty());
        // QM.Weapons in Lua.
        let l = tempfile::tempdir().unwrap();
        fs::write(
            l.path().join("main.lua"),
            "QM.Weapons.set(\"m1\", { night_sight = true })
",
        )
        .unwrap();
        let d = lua_feature_diagnostics(l.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"weapon_kinds\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(l.path(), &["weapon_kinds".to_string()]).is_empty());
        // 2.3.0 weapon keys.
        let w = tempfile::tempdir().unwrap();
        fs::write(
            w.path().join("faction.toml"),
            "schema = 1
replaces = \"allied\"

[weapon_kinds.bayonet]
melee_damage = [10, 50]

[[weapons]]
reskin = \"m1\"
prone = true
vehicle_damage = { armor_1 = [20, 40] }
buff = { penetration = 20 }

[pools.loot]
remove = [\"loot_contactFrag\"]

[strings]
\"OMAHA BEACH\" = \"KURSK\"

[[vehicles]]
reskin = \"sherman\"
deflect = 30

[[ordnance]]
id = \"satchel\"
sprite = \"satchel.png\"
wall_pass = 50
scatter = 0.1

[perks.avenger]
remove = true

[abilities.mortars]
remove = true

[conditions.rainy_day]
weight = 2

[[vehicle_variants]]
of = \"sherman\"
id = \"t34\"
",
        )
        .unwrap();
        fs::write(
            w.path().join("main.lua"),
            "QM.Buffs.give(dude, \"rally\")\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(w.path(), &["weapon_kinds".to_string()]);
        for f in [
            "weapon_prone",
            "weapon_melee",
            "vehicle_damage",
            "buffs",
            "item_pools",
            "strings",
            "vehicles",
            "ordnance_walls",
            "ordnance_scatter",
            "perks",
            "abilities",
            "conditions",
            "vehicle_variants",
        ] {
            assert!(
                d.iter().any(|m| m.message.contains(&format!("\"{f}\""))
                    && m.message.contains("2.3.0")),
                "{f}: {d:?}"
            );
        }
        assert_eq!(d.len(), 15, "{d:?}"); // and "ordnance" for [[ordnance]]
                                          // qm.toml sprite rules: a size alone needs nothing; a place needs sprite_transforms.
        let p = tempfile::tempdir().unwrap();
        fs::write(
            p.path().join("qm.toml"),
            "[sprites.top_m1]\nsize = [40, 12]\n",
        )
        .unwrap();
        assert!(lua_feature_diagnostics(p.path(), &[]).is_empty());
        fs::write(
            p.path().join("qm.toml"),
            "[sprites.top_m1]\nsize = [40, 12]\ndraw_size = [44, 12]\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(p.path(), &[]);
        assert!(
            d.len() == 1 && d[0].message.contains("\"sprite_transforms\""),
            "{d:?}"
        );
        assert!(lua_feature_diagnostics(p.path(), &["sprite_transforms".to_string()]).is_empty());
    }

    /// A condition's inline buff with move_bonus asks for "buffs", whose hooks make it work in
    /// every mode; "buff_numbers" also adds them.
    #[test]
    fn lint_asks_for_buffs_when_a_buff_moves_or_bursts() {
        let m = tempfile::tempdir().unwrap();
        fs::write(
            m.path().join("qm.toml"),
            "[conditions.mud]\ntitle = \"Mud\"\nbuffs = { both = { move_bonus = -15 } }\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &["conditions".to_string()]);
        assert!(
            d.iter()
                .any(|x| requested_feature(&x.message) == Some("buffs")
                    && x.message.contains("move_bonus")),
            "{d:?}"
        );
        for listed in ["buffs", "buff_numbers"] {
            let d =
                lua_feature_diagnostics(m.path(), &["conditions".to_string(), listed.to_string()]);
            assert!(!d.iter().any(|x| x.message.contains("move_bonus")), "{d:?}");
        }
    }

    /// A folder with a launcher, its loader and (when given) a staged pair, as an update finds it.
    #[cfg(windows)]
    struct SwapDir {
        _tmp: tempfile::TempDir,
        launcher: PathBuf,
        staged: PathBuf,
        old: PathBuf,
        loader: PathBuf,
        staged_loader: PathBuf,
        old_loader: PathBuf,
        cli: CliSwap,
        script: PathBuf,
    }

    #[cfg(windows)]
    impl SwapDir {
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            // A folder name with a space and a percent sign, as a user's folder may have.
            let dir = tmp.path().join("Quarter Master 100%");
            fs::create_dir_all(dir.join("cache")).unwrap();
            let d = SwapDir {
                launcher: dir.join("qm-launcher.exe"),
                staged: dir.join("cache").join(STAGED_EXE),
                old: dir.join("qm-launcher.old.exe"),
                loader: dir.join(LOADER_DLL),
                staged_loader: dir.join("cache").join(STAGED_DLL),
                old_loader: dir.join(OLD_LOADER_DLL),
                cli: CliSwap {
                    exe: dir.join(CLI_EXE),
                    staged: dir.join("cache").join(STAGED_CLI),
                    old: dir.join(OLD_CLI),
                },
                script: dir.join("cache").join("swap.bat"),
                _tmp: tmp,
            };
            fs::write(&d.launcher, "launcher 1").unwrap();
            fs::write(&d.loader, "loader 1").unwrap();
            d
        }

        fn run(&self, script: String) {
            fs::write(&self.script, script).unwrap();
            let status = std::process::Command::new("cmd")
                .arg("/C")
                .arg(&self.script)
                .status()
                .unwrap();
            assert!(status.success());
        }

        fn swap(&self) {
            self.run(swap_script(
                &self.launcher,
                &self.staged,
                &self.old,
                &self.loader,
                &self.staged_loader,
                &self.old_loader,
                &self.cli,
                false,
            ));
        }

        fn rollback(&self) {
            self.run(rollback_script(
                &self.launcher,
                &self.old,
                &self.loader,
                &self.old_loader,
                &self.cli,
                false,
            ));
        }

        fn text(p: &Path) -> Option<String> {
            fs::read_to_string(p).ok()
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_swap_replaces_the_launcher_and_the_loader_and_keeps_the_old_pair() {
        let d = SwapDir::new();
        fs::write(&d.staged, "launcher 2").unwrap();
        fs::write(&d.staged_loader, "loader 2").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 2"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 2"));
        assert_eq!(SwapDir::text(&d.old).as_deref(), Some("launcher 1"));
        assert_eq!(SwapDir::text(&d.old_loader).as_deref(), Some("loader 1"));
        assert!(!d.staged.exists() && !d.staged_loader.exists());

        // A second update keeps only the pair it replaced.
        fs::write(&d.staged, "launcher 3").unwrap();
        fs::write(&d.staged_loader, "loader 3").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 3"));
        assert_eq!(SwapDir::text(&d.old).as_deref(), Some("launcher 2"));
        assert_eq!(SwapDir::text(&d.old_loader).as_deref(), Some("loader 2"));

        // Going back restores that pair together.
        d.rollback();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 2"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 2"));
        assert!(!d.old.exists() && !d.old_loader.exists());
    }

    /// The way the launcher really runs it: hidden, through `cmd /C`, from a folder with a space
    /// and a percent sign. The swap happens and the script deletes itself afterwards.
    #[cfg(windows)]
    #[test]
    fn a_hidden_swap_runs_and_removes_its_script() {
        let d = SwapDir::new();
        fs::write(&d.staged, "launcher 2").unwrap();
        fs::write(&d.staged_loader, "loader 2").unwrap();
        let script = swap_script(
            &d.launcher,
            &d.staged,
            &d.old,
            &d.loader,
            &d.staged_loader,
            &d.old_loader,
            &d.cli,
            false,
        );
        fs::write(&d.script, script).unwrap();
        let status = spawn_hidden_script(&d.script, d.script.parent().unwrap())
            .unwrap()
            .wait()
            .unwrap();
        assert!(status.success());
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 2"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 2"));
        assert!(!d.script.exists(), "the script deletes itself");
    }

    #[cfg(windows)]
    #[test]
    fn the_command_line_tool_is_swapped_only_where_one_is_installed() {
        // Installed: replaced with the launcher, the old one kept, and put back on a rollback.
        let d = SwapDir::new();
        fs::write(&d.cli.exe, "qm 1").unwrap();
        fs::write(&d.staged, "launcher 2").unwrap();
        fs::write(&d.staged_loader, "loader 2").unwrap();
        fs::write(&d.cli.staged, "qm 2").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.cli.exe).as_deref(), Some("qm 2"));
        assert_eq!(SwapDir::text(&d.cli.old).as_deref(), Some("qm 1"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 2"));
        d.rollback();
        assert_eq!(SwapDir::text(&d.cli.exe).as_deref(), Some("qm 1"));
        assert!(!d.cli.old.exists());

        // Not installed (the user left it out): none appears, and the staged copy is dropped.
        let d = SwapDir::new();
        fs::write(&d.staged, "launcher 2").unwrap();
        fs::write(&d.staged_loader, "loader 2").unwrap();
        fs::write(&d.cli.staged, "qm 2").unwrap();
        d.swap();
        assert!(!d.cli.exe.exists() && !d.cli.staged.exists() && !d.cli.old.exists());
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 2"));

        // Staged without a launcher: nothing moves.
        let d = SwapDir::new();
        fs::write(&d.cli.exe, "qm 1").unwrap();
        fs::write(&d.cli.staged, "qm 2").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.cli.exe).as_deref(), Some("qm 1"));
    }

    #[cfg(windows)]
    #[test]
    fn a_swap_with_only_a_launcher_staged_leaves_the_loader() {
        let d = SwapDir::new();
        fs::write(&d.staged, "launcher 2").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 2"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 1"));
        assert!(!d.old_loader.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_swap_with_nothing_staged_changes_nothing() {
        let d = SwapDir::new();
        // A loader alone must never go in under the old launcher.
        fs::write(&d.staged_loader, "loader 2").unwrap();
        d.swap();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 1"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 1"));
        assert!(!d.old.exists() && !d.old_loader.exists());
    }

    #[cfg(windows)]
    #[test]
    fn a_rollback_with_no_previous_launcher_changes_nothing() {
        let d = SwapDir::new();
        fs::write(&d.old_loader, "loader 0").unwrap();
        d.rollback();
        assert_eq!(SwapDir::text(&d.launcher).as_deref(), Some("launcher 1"));
        assert_eq!(SwapDir::text(&d.loader).as_deref(), Some("loader 1"));
    }

    #[test]
    fn links_and_modpacks_open_in_the_launcher_when_it_is_there() {
        let launcher = Path::new(r"C:\QM\qm-launcher.exe");
        let (url, pack) = protocol_commands(launcher);
        assert_eq!(url, r#""C:\QM\qm-launcher.exe" "%1""#);
        assert_eq!(pack, url);
        let (url, pack) = protocol_commands(Path::new(r"C:\QM\qm.exe"));
        assert_eq!(url, r#""C:\QM\qm.exe" "--url" "%1""#);
        assert_eq!(pack, r#""C:\QM\qm.exe" "--import-pack" "%1""#);
    }

    #[test]
    fn share_codes_round_trip_and_old_codes_still_read() {
        let mut settings = ModSettingsStore::default();
        settings.mods.insert(
            "example_mod".into(),
            HashMap::from([("speed".to_string(), qm_schema::ConfigValue::Number(2.0))]),
        );
        let pack = ModpackManifest {
            schema_version: PACK_FORMAT,
            qm_version: Some("2.0.0".into()),
            name: "Example Pack".to_string(),
            description: "Two mods".to_string(),
            mods: vec![
                ModpackModEntry {
                    id: "example_mod".to_string(),
                    name: "Example Mod".to_string(),
                    version: "1.0.0".to_string(),
                    priority: 5,
                    sha256: Some("ab".repeat(32)),
                    download_url: Some("https://github.com/o/r/releases/download/v1/a.zip".into()),
                    ..Default::default()
                },
                ModpackModEntry {
                    id: "other_mod".to_string(),
                    name: "Other Mod".to_string(),
                    version: "0.3.0".to_string(),
                    ..Default::default()
                },
            ],
            mod_priorities: HashMap::from([("example_mod".to_string(), 5)]),
            mod_settings: settings.clone(),
            ..Default::default()
        };
        let code = encode_profile_code(&pack).unwrap();
        assert!(code.starts_with("QM2-"), "{code}");
        let back = decode_profile_code(&format!("  {code}\n")).unwrap();
        assert_eq!(back.name, "Example Pack");
        assert_eq!(back.description, "Two mods");
        assert_eq!(back.qm_version.as_deref(), Some(env!("CARGO_PKG_VERSION")));
        let ids: Vec<_> = back
            .mods
            .iter()
            .map(|m| (m.id.as_str(), m.version.as_str()))
            .collect();
        assert_eq!(ids, [("example_mod", "1.0.0"), ("other_mod", "0.3.0")]);
        // Only the profile's own priorities travel; no checksums or addresses do.
        assert_eq!(
            back.mod_priorities,
            HashMap::from([("example_mod".to_string(), 5)])
        );
        assert!(back
            .mods
            .iter()
            .all(|m| m.sha256.is_none() && m.download_url.is_none()));
        assert_eq!(back.mod_settings, settings);

        // A code from before 2.5.0 is the pack as JSON.
        let old = format!(
            "QM1-{}",
            base64url_encode(&serde_json::to_vec(&pack).unwrap())
        );
        assert_eq!(decode_profile_code(&old).unwrap().mods.len(), 2);

        for bad in [
            "",
            "QM3-abc",
            "QM2-!!",
            "QM2-AAAA",
            &format!("QM2-{}", "A".repeat(70_000)),
        ] {
            assert!(decode_profile_code(bad).is_err(), "{bad:.20}");
        }
        // A small code that unpacks to more than a code can hold is refused.
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
        z.write_all(&vec![b' '; 2 * 1024 * 1024]).unwrap();
        let bomb = format!("QM2-{}", base64url_encode(&z.finish().unwrap()));
        assert!(bomb.len() < MAX_CODE_CHARS);
        assert!(decode_profile_code(&bomb)
            .unwrap_err()
            .contains("too large"));
    }

    #[test]
    fn a_pack_from_a_newer_quartermaster_is_refused() {
        let mut pack = ModpackManifest {
            schema_version: PACK_FORMAT,
            ..Default::default()
        };
        assert!(check_pack_version(&pack).is_ok(), "no version: format 1");
        pack.qm_version = Some("1.0.0".into());
        assert!(check_pack_version(&pack).is_ok());
        pack.qm_version = Some(env!("CARGO_PKG_VERSION").into());
        assert!(check_pack_version(&pack).is_ok());
        pack.qm_version = Some("999.0.0".into());
        assert!(check_pack_version(&pack).unwrap_err().contains("999.0.0"));
        pack.qm_version = None;
        pack.schema_version = PACK_FORMAT + 1;
        assert!(check_pack_version(&pack).is_err());
    }

    /// `qm pack` puts every entry under one folder named after the mod, leaves out
    /// leftovers, and the loader reads the zip as the mod.
    /// A modpack from anyone cannot pick a profile folder outside the profiles folder, and
    /// cannot replace a profile that is there.
    #[test]
    fn a_modpack_profile_id_is_plain_and_unused() {
        let temp = tempfile::TempDir::new().unwrap();
        let paths = QuarterMasterPaths::resolve(Some(temp.path()));
        let pack = ModpackManifest {
            schema_version: 1,
            name: "..\\..\\Evil Pack".into(),
            ..Default::default()
        };
        for bad in ["", "..", "..\\..\\evil", "a/b", "a b", "C:x"] {
            assert!(
                paths.apply_modpack_as_profile(&pack, bad).is_err(),
                "{bad:?}"
            );
        }
        assert!(!temp.path().join("evil").exists());

        let id = paths.free_profile_id(&pack.name);
        assert_eq!(id, "evil-pack");
        paths.apply_modpack_as_profile(&pack, &id).unwrap();
        let err = paths.apply_modpack_as_profile(&pack, &id).unwrap_err();
        assert!(err.contains("already exists"), "{err}");
        assert_eq!(paths.free_profile_id(&pack.name), "evil-pack-2");
        assert_eq!(paths.free_profile_id("///"), "modpack");
        assert_eq!(paths.free_profile_id(crate::VANILLA_ID), "modpack");
    }

    #[test]
    fn pack_puts_the_mod_in_one_folder_named_after_it() {
        let temp = tempfile::TempDir::new().unwrap();
        let mod_dir = temp.path().join("ExampleMod");
        fs::create_dir_all(mod_dir.join("qm")).unwrap();
        fs::write(
            mod_dir.join("mod.json"),
            r#"{"id": "example_mod", "name": "Example", "version": "1.2.3"}"#,
        )
        .unwrap();
        fs::write(
            mod_dir.join("qm.toml"),
            "[manifest]\nversion = \"1.2.3\"\n\n[[patches]]\n[patches.copy]\ntarget = \"main.lua\"\nposition = \"append\"\nsources = [\"inject.lua\"]\n",
        )
        .unwrap();
        fs::write(mod_dir.join("inject.lua"), "-- example").unwrap();
        fs::write(
            mod_dir.join("qm").join("extra.toml"),
            "[manifest]\nversion = \"1.2.3\"\n",
        )
        .unwrap();
        fs::write(mod_dir.join("old.bak"), "").unwrap();
        fs::write(mod_dir.join(".qm-integrity.json"), "{}").unwrap();

        let out = temp.path().join("dist");
        let (zip_path, entry) = package_mod_release(&mod_dir, &out).unwrap();
        assert_eq!(zip_path, out.join("ExampleMod.zip"));
        assert_eq!(
            (entry.id.as_str(), entry.asset_name.as_str()),
            ("example_mod", "ExampleMod.zip")
        );

        let mut archive = zip::ZipArchive::new(fs::File::open(&zip_path).unwrap()).unwrap();
        let mut names: Vec<String> = (0..archive.len())
            .map(|i| archive.by_index(i).unwrap().name().to_string())
            .collect();
        names.sort();
        assert_eq!(
            names,
            [
                "ExampleMod/inject.lua",
                "ExampleMod/mod.json",
                "ExampleMod/qm.toml",
                "ExampleMod/qm/extra.toml",
            ]
        );

        // Dropped into a Mods folder as is, the zip loads as the mod.
        let mods = temp.path().join("Mods");
        fs::create_dir_all(&mods).unwrap();
        fs::copy(&zip_path, mods.join("ExampleMod.zip")).unwrap();
        let patches = qm_core::patch::loader::load_patches_new(&mods).unwrap();
        assert_eq!(patches.len(), 1);
        assert_eq!(patches[0].0.mod_id(), Some("example_mod"));

        // An id the site's mod list would refuse is not packed.
        fs::write(
            mod_dir.join("mod.json"),
            r#"{"id": "exampleMod", "name": "Example", "version": "1.2.3"}"#,
        )
        .unwrap();
        let err = package_mod_release(&mod_dir, &temp.path().join("dist2")).unwrap_err();
        assert!(err.contains("'exampleMod' cannot be listed"), "{err}");
        assert!(!temp.path().join("dist2").exists());
    }

    #[test]
    fn qm_new_writes_catalog_templates_and_old_names_still_work() {
        let temp = tempfile::tempdir().unwrap();
        for (i, old) in [
            "empty",
            "patch",
            "module",
            "settings",
            "assets",
            "faction",
            "faction_mod",
            "gmenu_settings",
        ]
        .iter()
        .enumerate()
        {
            let dir = scaffold_new_mod(
                temp.path(),
                &format!("test-mod-{i}"),
                &format!("Test Mod {i}"),
                "Tester",
                old,
            )
            .unwrap();
            assert!(
                dir.join("mod.json").is_file() && dir.join("README.md").is_file(),
                "{old}"
            );
            let manifest = qm_schema::ModManifest::from_path(&dir.join("mod.json")).unwrap();
            assert_eq!(manifest.id, format!("test-mod-{i}"), "{old}");
            assert_eq!(manifest.authors, vec!["Tester".to_string()], "{old}");
        }
        // A removed template and a mistyped one say what to use instead.
        let gone = scaffold_new_mod(temp.path(), "x", "Gone", "T", "custom_weapon").unwrap_err();
        assert!(
            gone.contains("was removed") && gone.contains("module"),
            "{gone}"
        );
        let typo = scaffold_new_mod(temp.path(), "x", "Typo", "T", "modul").unwrap_err();
        assert!(
            typo.contains("Unknown template") && !temp.path().join("Typo").exists(),
            "{typo}"
        );
    }

    #[test]
    fn the_faction_template_scaffolds_a_valid_faction() {
        let temp = tempfile::tempdir().unwrap();
        let dir = scaffold_new_mod(
            temp.path(),
            "eastern-front",
            "Eastern Front",
            "Tester",
            "faction",
        )
        .unwrap();
        let report = qm_schema::faction::load_faction(&dir);
        assert!(!report.has_errors(), "{:?}", report.diagnostics);
        let f = report.faction.unwrap();
        assert_eq!(f.id, "eastern_front");
        assert_eq!(f.name, "Eastern Front");
    }

    #[test]
    fn test_mod_file_operations_and_traversal_guards() {
        let temp_dir = std::env::temp_dir().join(format!(
            "qm_file_ops_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let _ = fs::create_dir_all(&temp_dir);

        // 1. Save valid files
        let lua_res = save_mod_file(&temp_dir, "config.lua", "return { enabled = true }");
        assert!(lua_res.is_ok());
        let toml_res = save_mod_file(&temp_dir, "qm.toml", "[manifest]\nversion = \"1.0.0\"");
        assert!(toml_res.is_ok());
        let json_res = save_mod_file(&temp_dir, "mod.json", "{\"id\": \"test\"}");
        assert!(json_res.is_ok());
        let nested_res = save_mod_file(&temp_dir, "scripts/helper.lua", "print('nested')");
        assert!(nested_res.is_ok());
        let zero_res = save_mod_file(&temp_dir, "empty.txt", "");
        assert!(zero_res.is_ok());

        // 2. Reject path traversal on save
        assert!(save_mod_file(&temp_dir, "../escape.txt", "hack").is_err());
        assert!(save_mod_file(&temp_dir, "../../escape.txt", "hack").is_err());
        assert!(save_mod_file(&temp_dir, "CON", "hack").is_err());

        // 3. List mod files
        let files = list_mod_files(&temp_dir).unwrap();
        assert_eq!(files.len(), 5);
        let types: std::collections::HashSet<_> =
            files.iter().map(|f| f.file_type.as_str()).collect();
        assert!(types.contains("lua"));
        assert!(types.contains("toml"));
        assert!(types.contains("json"));
        assert!(types.contains("other"));

        let config_file = files
            .iter()
            .find(|f| f.relative_path == "config.lua")
            .unwrap();
        assert!(config_file.size_bytes > 0);

        // 4. Read mod file
        let content = read_mod_file(&temp_dir, "config.lua").unwrap();
        assert_eq!(content, "return { enabled = true }");

        let nested_content = read_mod_file(&temp_dir, "scripts/helper.lua").unwrap();
        assert_eq!(nested_content, "print('nested')");

        // 5. Read non-existent
        assert!(read_mod_file(&temp_dir, "nonexistent.lua").is_err());

        // 6. Reject path traversal on read
        assert!(read_mod_file(&temp_dir, "../../../../windows/system32/cmd.exe").is_err());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_resolve_mod_dir_traversal_and_drive_rejection() {
        let temp_dir = std::env::temp_dir().join(format!(
            "qm_resolve_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis()
        ));
        let paths = QuarterMasterPaths::resolve(Some(&temp_dir));
        let ws_mods = temp_dir.join("workspace_mods");
        let _ = fs::create_dir_all(&ws_mods);

        let mut settings = paths.load_settings();
        settings.workspace_mods_dir = Some(ws_mods.clone());
        let _ = paths.save_settings(&settings);

        // 1. Rejects drive letters and absolute paths
        assert!(resolve_mod_dir("C:\\", &paths, false).is_err());
        assert!(resolve_mod_dir("C:\\Windows", &paths, false).is_err());
        assert!(resolve_mod_dir("C:/Windows", &paths, false).is_err());
        assert!(resolve_mod_dir("D:\\test", &paths, false).is_err());
        assert!(resolve_mod_dir("/etc/passwd", &paths, false).is_err());
        assert!(resolve_mod_dir("\\Windows\\System32", &paths, false).is_err());

        // 2. Rejects path traversal tokens
        assert!(resolve_mod_dir("../../", &paths, false).is_err());
        assert!(resolve_mod_dir("/..", &paths, false).is_err());
        assert!(resolve_mod_dir("../..", &paths, false).is_err());
        assert!(resolve_mod_dir("foo/../../bar", &paths, false).is_err());
        assert!(resolve_mod_dir(".", &paths, false).is_err());
        assert!(resolve_mod_dir("./", &paths, false).is_err());

        // 3. Rejects empty string
        assert!(resolve_mod_dir("", &paths, false).is_err());
        assert!(resolve_mod_dir("   ", &paths, false).is_err());

        // 4. Resolves valid directory inside workspace
        let sample_mod = ws_mods.join("sample_mod");
        let _ = fs::create_dir_all(&sample_mod);
        let resolved = resolve_mod_dir("sample_mod", &paths, false);
        assert!(resolved.is_ok());
        assert_eq!(resolved.unwrap(), sample_mod);

        // 5. Creating mod under workspace when for_save is true
        let save_mod = resolve_mod_dir("new_saved_mod", &paths, true);
        assert!(save_mod.is_ok());
        assert!(save_mod.unwrap().is_dir());

        // 6. Accepts absolute path when it is safely inside workspace_mods_dir
        assert!(resolve_mod_dir(sample_mod.to_str().unwrap(), &paths, false).is_ok());

        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn a_mods_translations_are_checked() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| {
            let p = dir.path().join("languages").join(name);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        assert!(translation_diagnostics(dir.path()).is_empty());
        put("de.json", r#"{"Hello":"Hallo","{1#} men":"Mann"}"#);
        put("german.json", "{}");
        put("fr.json", "{");
        let mut found: Vec<String> = translation_diagnostics(dir.path())
            .into_iter()
            .map(|d| d.message)
            .collect();
        found.sort();
        assert_eq!(found.len(), 3, "{found:?}");
        assert!(
            found[0].contains("de.json: \"{1#} men\" needs the same values"),
            "{found:?}"
        );
        assert!(found[1].starts_with("languages/fr.json: "), "{found:?}");
        assert!(found[2].contains("german.json is never read"), "{found:?}");
    }

    #[test]
    fn lint_refuses_an_id_that_is_a_path() {
        let temp = tempfile::TempDir::new().unwrap();
        let mod_dir = temp.path().join("downloaded");
        fs::create_dir_all(&mod_dir).unwrap();
        let escaped = temp.path().join("escaped");
        let id = escaped.to_string_lossy().replace('\\', "/");
        let json = serde_json::json!({ "id": id, "name": "X", "version": "1.0.0" });
        fs::write(mod_dir.join("mod.json"), json.to_string()).unwrap();
        fs::write(mod_dir.join("qm.toml"), "[manifest]\nversion = \"1.0.0\"\n").unwrap();
        let err = lint_mod_directory(&mod_dir, &HashMap::new()).unwrap_err();
        assert!(err.contains("not a valid folder name"), "{err}");
        assert!(
            !escaped.exists(),
            "the mod was copied to the path in its id"
        );
    }

    /// A mod folder with these files, and what the full check says of it.
    fn linted(files: &[(&str, &str)]) -> (tempfile::TempDir, ModLintReport) {
        let m = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = m.path().join("Mod").join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let game = HashMap::from([("main.lua".to_string(), "one\ntwo\n".to_string())]);
        let report = lint_mod_directory(&m.path().join("Mod"), &game).unwrap();
        (m, report)
    }

    fn said(report: &ModLintReport) -> Vec<&str> {
        report.diagnostics.iter().map(|d| d.message.as_str()).collect()
    }

    const EMPTY_TOML: &str = "[manifest]\nversion = \"1.0.0\"\n";

    /// The files in `qm/` are checked as qm.toml is, a finding names its file, and what one file
    /// names may stand in another.
    #[test]
    fn lint_reads_every_patch_file() {
        let whole = "[manifest]\nversion = \"1.0.0\"\n[resources.grit]\nlabel = \"Grit\"\nmax = 10\nscope = \"commander\"\n";
        let more = "[manifest]\nversion = \"1.0.0\"\n[strings]\n\"a\" = \"b\"\n[abilities.rush]\nname = \"Rush\"\ncooldown = 5\ncost = { grit = 1 }\n[[pattern]]\ntarget = \"main.lua\"\npattern = \"three\"\nposition = \"after\"\npayload = \"x\"\n";
        let (_m, r) = linted(&[("qm.toml", whole), ("qm/more.toml", more)]);
        let text = said(&r);
        let has = |start: &str| text.iter().any(|m| m.starts_with(start));
        assert!(has("qm/more.toml has [strings]. Add \"strings\""), "{text:?}");
        assert!(has("qm/more.toml has [abilities]. Add \"abilities\""), "{text:?}");
        assert!(has("qm/more.toml writes patches in the short form"), "{text:?}");
        assert!(!text.iter().any(|m| m.contains("grit")), "{text:?}");
        assert!(
            text.iter().any(|m| m.contains("had 0 matches") && m.ends_with("It is in qm/more.toml.")),
            "{text:?}"
        );
    }

    /// The names of the features patches need, and of `QM.Map`, `QM.Sprites` and the events.
    #[test]
    fn lint_asks_for_the_features_of_patches() {
        let toml = "[manifest]\nversion = \"1.0.0\"\n[sprites.top_m1]\nscale = 0.5\n[[patches]]\n[patches.pattern]\ntarget = \"main.lua\"\npattern = \"one\"\nposition = \"at\"\npayload = \"one\\nmore\"\napply_as = \"edits\"\nstack = \"last\"\n[[patches]]\n[patches.regex]\ntarget = \"main.lua\"\npattern = \"two\"\nposition = \"after\"\npayload = \"x\"\nanchors = [{ pattern = \"one\" }]\n[[overrides]]\npatch = \"a:b\"\nstack_below = \"c:d\"\n[[asset_choices]]\nkey = \"sounds/a\"\nwinner = \"a\"\n";
        let lua = "QM.Map.place({})\nQM.Sprites.setSize(a, 1, 1)\nQM.Events.on(\"skill_level\", f)\n";
        let (_m, r) = linted(&[("qm.toml", toml), ("lua/a.lua", lua)]);
        let asked: Vec<&str> = said(&r).into_iter().filter_map(requested_feature).collect();
        for f in [
            "anchors", "regex_anchors", "stack_hint", "apply_as", "overrides", "stack_rules",
            "asset_choices", "sprite_sizes", "placed_objects", "combat_events",
        ] {
            assert!(asked.contains(&f), "{f}: {asked:?}");
        }
        // QM.Maps is another module, and soldier_fired comes with combat_events.
        let lua = "QM.Maps.define({})\nQM.Events.on(\"soldier_fired\", f)\n";
        let m = tempfile::tempdir().unwrap();
        fs::write(m.path().join("a.lua"), lua).unwrap();
        let listed = ["combat_events".to_string()];
        let d = lua_feature_diagnostics(m.path(), &listed);
        let asked: Vec<&str> = d.iter().filter_map(|d| requested_feature(&d.message)).collect();
        assert!(!asked.contains(&"placed_objects") && !asked.contains(&"era_weapons"), "{asked:?}");
    }

    /// A wrong `times`, an ignored key and a config.toml that cannot be read.
    #[test]
    fn lint_reports_times_keys_and_config_mistakes() {
        let toml = "[manifest]\nversion = \"1.0.0\"\n[[patches]]\n[patches.pattern]\nid = \"m:a\"\nname = \"A\"\ntarget = \"main.lua\"\npattern = \"one\"\nposition = \"after\"\npayload = \"x\"\ntimes = 2\nanchors = [{ witin = \"a:b\", pattern = \"two\" }]\n";
        let config = "name = \"E\"\n\n[[options]]\nid = \"a\"\ntype = \"checkbox\"\n";
        let (_m, r) = linted(&[("qm.toml", toml), ("config.toml", config)]);
        let text = said(&r);
        assert!(!r.passed);
        assert!(text.contains(&"Patch 'A' (m:a): matches on 'main.lua': 1, times: 2. Set times to the number of places you mean, or change the pattern."), "{text:?}");
        assert!(text.contains(&"qm.toml: Unknown key `patches.0.pattern.anchors.0.witin`: the loader ignores it."), "{text:?}");
        assert!(text.iter().any(|m| m.starts_with("config.toml, line 3: missing field `label`")), "{text:?}");
        // `[config]` in qm.toml is no unknown key, and its mistakes are found too.
        let own = format!("{EMPTY_TOML}[config]\nname = \"E\"\n[[config.options]]\nid = \"a\"\n");
        let (_m, r) = linted(&[("qm.toml", &own)]);
        let text = said(&r);
        assert_eq!(text.iter().filter(|m| m.contains("config")).count(), 1, "{text:?}");
        assert!(text.iter().any(|m| m.starts_with("[config] in qm.toml, line 5:")), "{text:?}");
    }

    /// Every Lua file is compiled with the game's Lua; a copy's file may hold a `[vars]` name.
    #[test]
    fn lint_compiles_the_lua_files() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let Some(lua) = [qm_schema::dev_game!(), root.join("../../game")]
            .iter()
            .find_map(|d| qm_core::compile::LuaCompiler::find(d))
            .and_then(|p| qm_core::compile::LuaCompiler::load(&p).ok())
        else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let toml = format!("{EMPTY_TOML}[vars]\nLIMIT = \"5\"\n[[patches]]\n[patches.copy]\ntarget = \"main.lua\"\nposition = \"append\"\nsources = [\"lua/add.lua\"]\n");
        let good = [
            ("qm.toml", toml.as_str()),
            ("lua/add.lua", "local limit = {{qm:LIMIT}}\n"),
            ("lua/ok.lua", "return 1\n"),
        ];
        let (m, mut r) = linted(&good);
        assert!(r.passed, "{:?}", said(&r));
        lint_mod_lua(&m.path().join("Mod"), &lua, &mut r);
        assert!(r.passed, "{:?}", said(&r));
        fs::write(m.path().join("Mod/lua/ok.lua"), "return 1\nif x then\n").unwrap();
        lint_mod_lua(&m.path().join("Mod"), &lua, &mut r);
        assert!(!r.passed);
        assert!(
            said(&r).iter().any(|m| m.starts_with("lua/ok.lua, line 2: this Lua does not compile: ")
                || m.starts_with("lua/ok.lua, line 3: this Lua does not compile: ")),
            "{:?}",
            said(&r)
        );
    }

    #[test]
    fn lints_and_watches_asset_only_mod() {
        let temp = tempfile::TempDir::new().unwrap();
        let paths = QuarterMasterPaths::resolve(Some(temp.path()));
        let ws_mods = temp.path().join("ws_mods");
        let mod_dir = ws_mods.join("AssetOnlyMod");
        fs::create_dir_all(mod_dir.join("assets/sounds")).unwrap();
        fs::write(mod_dir.join("assets/sounds/garand1.wav"), b"RIFF_GARAND").unwrap();

        let mut settings = paths.load_settings();
        settings.workspace_mods_dir = Some(ws_mods.clone());
        paths.save_settings(&settings).unwrap();

        let mut vanilla_files = HashMap::new();
        vanilla_files.insert(
            "main.lua".to_string(),
            "function love.load()\n  setOptionVolume()\nend\n".to_string(),
        );

        let report = lint_mod_directory(&mod_dir, &vanilla_files).unwrap();
        assert!(report.passed, "Diagnostics: {:?}", report.diagnostics);
        assert_eq!(report.patch_count, 1);
        assert_eq!(report.matched_patches, 1);
        assert!(report.zero_match_patches.is_empty());

        let poll = paths.poll_dev_watch_changes(1);
        assert_eq!(poll["changed"], serde_json::json!(true));
        let changed_files = poll["changed_files"].as_array().unwrap();
        assert!(changed_files
            .iter()
            .any(|v| v.as_str() == Some("AssetOnlyMod/assets/sounds/garand1.wav")));
    }

    /// QM.AI: the feature warning, a hook's rate outside what it takes, and a pose
    /// `QM.AI.state` doesn't hold; rates and poses it takes, and ones it can't read, pass.
    #[test]
    fn ai_hook_lint() {
        let m = tempfile::tempdir().unwrap();
        fs::create_dir_all(m.path().join("lua")).unwrap();
        fs::write(
            m.path().join("lua/main.lua"),
            "QM.AI.on({ side = 2 }, function(s, dt)\n  QM.AI.state(s, \"observe\", 3)\nend, 2)\n\
             QM.AI.on({ class = \"sniper\" }, function(s) QM.AI.state(s, 'kneel') end, 60)\n\
             QM.AI.vehicle({ tag = \"halftrack\" }, function(v) end, 0.05) -- QM.AI.on(x, f, 99)\n\
             QM.AI.vehicle({ side = 1 }, function(v) end, RATE)\n\
             QM.AI.on ({}, function(s) QM.AI.state(s, pose) end, 0.1)\n",
        )
        .unwrap();
        let d = lua_feature_diagnostics(m.path(), &[]);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        for want in [
            "Add \"ai_hook\" to \"qm_features\"",
            "QM.AI.on: a rate of 60 calls a second is outside 0.1 to 30",
            "QM.AI.vehicle: a rate of 0.05 calls a second is outside 0.1 to 30",
            "QM.AI.state: \"kneel\" is not one of the poses it holds",
        ] {
            assert!(text.iter().any(|t| t.contains(want)), "{want}: {text:?}");
        }
        assert!(!text.iter().any(|t| t.contains("99")), "{text:?}");
        assert!(!text.iter().any(|t| t.contains("\"observe\"")), "{text:?}");
        assert_eq!(
            text.iter().filter(|t| t.contains("calls a second")).count(),
            2,
            "{text:?}"
        );
        let d = lua_feature_diagnostics(m.path(), &["ai_hook".to_string()]);
        assert!(
            !d.iter().any(|x| x.message.contains("Add \"ai_hook\"")),
            "{d:?}"
        );
    }

    #[test]
    fn bodies_lint() {
        let qm: toml::Value =
            toml::from_str("[bodies.sarge]\nradius = 900\n[bodies.sarg]\nring = 2\n").unwrap();
        let none = |_: &str| false;
        let all = |_: &str| true;
        let text = |d: Vec<ManifestDiagnostic>| -> String {
            d.into_iter().map(|d| d.message + "\n").collect()
        };
        let d = text(body_diagnostics(Some(&qm), None, &none, true));
        for want in [
            "qm.toml: bodies.sarge.radius: a number from 0 to 300, not 900",
            "qm.toml: bodies.sarg: \"sarg\" is not one",
            "qm.toml has [bodies]. Add \"bodies\"",
        ] {
            assert!(d.contains(want), "{want}: {d}");
        }
        let typo: toml::Value = toml::from_str("[bodies.sarge]\nsize = 2\n").unwrap();
        assert!(text(body_diagnostics(Some(&typo), None, &all, false)).contains("`size`"));
        assert!(
            text(body_diagnostics(None, Some(&typo), &none, false)).contains("faction.toml has")
        );
        assert!(text(body_diagnostics(None, None, &none, true)).contains("uses QM.Bodies"));
        assert!(body_diagnostics(None, None, &none, false).is_empty());
        assert!(body_diagnostics(None, Some(&typo), &all, true).is_empty());
    }

    #[test]
    fn resources_lint() {
        let qm: toml::Value = toml::from_str(
            r#"
[resources.battery]
max = 60
regen = -1

[resources.command]
scope = "commander"
max = 10

[resources.bad]
shown = "dial"

[abilities.cas]
name = "CAS"
reveal = 30
cost = { battery = 2, command = 3, fuel = 1 }

[buffs.nods]
night_sight = 1
drain = { battery = 0 }
"#,
        )
        .unwrap();
        let none = |_: &str| false;
        let d = resource_diagnostics(Some(&qm), None, &none, false);
        let text: Vec<&str> = d.iter().map(|x| x.message.as_str()).collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        assert!(has("qm.toml: resources.bad.shown"), "{text:?}");
        assert!(
            has("abilities.cas.cost.battery: the resource is the soldier's"),
            "{text:?}"
        );
        assert!(!has("abilities.cas.cost.command"), "{text:?}");
        assert!(
            has("abilities.cas.cost.fuel: not a [resources] key"),
            "{text:?}"
        );
        assert!(
            has("buffs.nods.drain.battery: an amount more than 0"),
            "{text:?}"
        );
        assert!(
            has("qm.toml has [resources]. Add \"resources\""),
            "{text:?}"
        );

        let faction: toml::Value =
            toml::from_str("[[skills]]\nclass = \"sniper\"\nslot = 2\ncost = { stamina = 5 }\n")
                .unwrap();
        let d = resource_diagnostics(None, Some(&faction), &none, false);
        assert!(
            d.iter()
                .any(|x| x.message.starts_with("faction.toml has a cost")),
            "{d:?}"
        );
        let d = resource_diagnostics(None, None, &none, true);
        assert!(
            d.iter()
                .any(|x| x.message.starts_with("The mod's Lua uses QM.Resources")),
            "{d:?}"
        );
        let all = |_: &str| true;
        assert!(resource_diagnostics(None, Some(&faction), &all, true).is_empty());
    }
}
