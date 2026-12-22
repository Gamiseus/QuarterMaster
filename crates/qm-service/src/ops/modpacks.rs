//! Modpacks (`.qmpack`) and share codes: a profile's mods, order and settings. A pack names
//! the release each mod in the mod index comes from and carries the files of the others under
//! `mods/<id>/`; a share code names only ids and versions. Both import the same way: mods
//! installed already are used, the pack's own are installed from it, the rest are downloaded
//! through the mod index (checksums checked), and the new profile is pinned to them.
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::events::Scope;
use crate::jobs::{JobCtx, JobId, JobKind};
use crate::net::MAX_DOWNLOAD_BYTES;
use crate::ops::updates::{download_error, MSG_HASH_MISMATCH};
use crate::service::Service;
use qm_manager::devtools::{ModpackManifest, ModpackModEntry};
use qm_manager::library::MAX_ARCHIVE_TOTAL_BYTES;
use qm_manager::{check_pack_version, community, decode_profile_code, encode_profile_code};
use qm_schema::{IndexEntry, IndexFile};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Largest `qmpack.json` read.
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;
/// Files already compressed go into a pack as they are.
const STORED: &[&str] = &["png", "jpg", "jpeg", "webp", "ogg", "mp3", "zip"];

/// Where a mod of a pack or share code comes from on import.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ModpackSource {
    /// Installed already.
    Installed,
    /// The pack carries its files.
    Bundled,
    /// Downloaded from its release, as Browse does.
    Download,
    /// Not installed, not in the pack, not in the mod index: the profile lists it.
    Missing,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ModpackPreviewMod {
    pub id: String,
    pub name: String,
    /// The version the pack names.
    pub version: String,
    pub source: ModpackSource,
    /// The version the profile gets when it is not the pack's: another installed one, or
    /// the one the mod index lists now.
    pub other_version: Option<String>,
    /// Why the game would skip it with this QuarterMaster (its `min_qm` or `qm_features`), as
    /// "needs QuarterMaster 3.0.0 (this is 2.5.0)". Known for installed and carried mods, and
    /// for a download of the version the mod index lists; any other download is checked at
    /// launch.
    pub skipped: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ModpackPreview {
    pub name: String,
    pub description: String,
    pub mods: Vec<ModpackPreviewMod>,
}

/// A share code, and the mods it cannot bring (not in the mod index).
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct ProfileCode {
    pub code: String,
    pub left_out: Vec<String>,
}

/// One mod of an import: where it comes from and the version the profile gets.
struct Planned {
    entry: ModpackModEntry,
    source: ModpackSource,
    version: String,
    /// For `Download`: the release asset and its checksum when one is known.
    download: Option<(String, Option<String>)>,
}

impl Planned {
    fn preview(&self) -> ModpackPreviewMod {
        ModpackPreviewMod {
            id: self.entry.id.clone(),
            name: self.entry.name.clone(),
            version: self.entry.version.clone(),
            source: self.source,
            other_version: (self.version != self.entry.version).then(|| self.version.clone()),
            skipped: None,
        }
    }
}

impl Service {
    /// Write `profile_id` as a modpack to `dest` (a path from the native save dialog) in a job.
    /// Mods the mod index has at the installed version are named by their release and the
    /// others carried, or with `all_files` every mod is carried (a pack for a release, or for
    /// players without the internet).
    pub fn modpack_export(
        &self,
        profile_id: &str,
        dest: PathBuf,
        all_files: bool,
    ) -> QmResult<JobId> {
        self.profile_get(profile_id)?;
        let id = profile_id.to_string();
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::ModpackExport, move |ctx| {
            ctx.progress(0.05, "Collecting the profile's mods");
            let paths = svc.paths();
            let mut manifest = paths
                .export_modpack_manifest(&id)
                .or_kind(ErrorKind::NotFound)?;
            let installed = paths.list_installed_mods();
            let index = svc.index_load(false).file;
            for entry in manifest.mods.iter_mut().filter(|_| !all_files) {
                let Some(m) = installed
                    .iter()
                    .find(|m| m.manifest.id == entry.id && m.manifest.version == entry.version)
                else {
                    continue;
                };
                if let Some((url, sha)) = release_for(&index, m, &svc.net().github_base) {
                    entry.download_url = Some(url);
                    entry.sha256 = Some(sha);
                }
            }
            let tmp = dest.with_extension("qmpack.part");
            let written = (|| -> QmResult<()> {
                let file = std::fs::File::create(&tmp).or_kind(ErrorKind::Io)?;
                let mut zip = zip::ZipWriter::new(file);
                let opts = zip::write::SimpleFileOptions::default();
                let json = serde_json::to_string_pretty(&manifest)
                    .map_err(|e| QmError::new(ErrorKind::Internal, e.to_string()))?;
                zip.start_file("qmpack.json", opts).or_kind_zip()?;
                zip.write_all(json.as_bytes()).or_kind(ErrorKind::Io)?;
                let carried: Vec<_> = manifest
                    .mods
                    .iter()
                    .filter(|e| e.download_url.is_none())
                    .collect();
                let total = carried.len().max(1);
                let mut room = Room::default();
                for (i, entry) in carried.into_iter().enumerate() {
                    ctx.progress(
                        0.1 + 0.85 * i as f32 / total as f32,
                        &format!("Packing {}", entry.name),
                    );
                    let Some(m) = installed
                        .iter()
                        .find(|m| m.manifest.id == entry.id && m.manifest.version == entry.version)
                        .or_else(|| installed.iter().find(|m| m.manifest.id == entry.id))
                    else {
                        continue;
                    };
                    add_dir(
                        &mut zip,
                        &m.install_path,
                        &format!("mods/{}", entry.id),
                        &mut room,
                    )?;
                }
                zip.finish().or_kind_zip()?;
                Ok(())
            })()
            .and_then(|()| std::fs::rename(&tmp, &dest).or_kind(ErrorKind::Io));
            if written.is_err() && tmp.exists() {
                // A failed export leaves nothing in the user's folder.
                if let Err(e) = std::fs::remove_file(&tmp) {
                    log::warn!("could not remove {}: {e}", tmp.display());
                }
            }
            written?;
            Ok(dest.file_name().map(|n| n.to_string_lossy().into_owned()))
        }))
    }

    /// What a modpack holds and where each mod would come from, before importing it.
    pub fn modpack_inspect(&self, path: &Path) -> QmResult<ModpackPreview> {
        let (manifest, bundled) = read_pack(path)?;
        Ok(self.preview(&manifest, &bundled))
    }

    /// What a share code holds and where each mod would come from, before importing it.
    pub fn profile_code_inspect(&self, code: &str) -> QmResult<ModpackPreview> {
        let manifest = read_code(code)?;
        Ok(self.preview(&manifest, &Bundled::new()))
    }

    /// A share code for profile `id`, with the names of the mods it cannot bring.
    pub fn profile_export_code(&self, id: &str) -> QmResult<ProfileCode> {
        let p = self.profile_get(id)?;
        let manifest = self
            .paths()
            .export_modpack_manifest(&p.id)
            .or_kind(ErrorKind::Internal)?;
        let index = self.index_load(false).file;
        let left_out = manifest
            .mods
            .iter()
            .filter(|m| !index.mods.iter().any(|e| e.id == m.id))
            .map(|m| m.name.clone())
            .collect();
        let code = encode_profile_code(&manifest).or_kind(ErrorKind::Internal)?;
        Ok(ProfileCode { code, left_out })
    }

    /// Install what the pack needs (its own mods from the pack, the rest from their releases),
    /// then create a profile named `name` from it. `slot` is an existing save slot, or `None`
    /// for a new slot on first launch. One job; it holds the install lock and is refused while
    /// the game runs.
    pub fn modpack_import(
        &self,
        path: PathBuf,
        name: String,
        slot: Option<String>,
    ) -> QmResult<JobId> {
        self.check_import(&name, slot.as_deref())?;
        let (manifest, _) = read_pack(&path)?;
        self.start_import(manifest, Some(path), name, slot)
    }

    /// `modpack_import` for a share code: every mod not installed is downloaded.
    pub fn profile_import_code(
        &self,
        code: &str,
        name: String,
        slot: Option<String>,
    ) -> QmResult<JobId> {
        self.check_import(&name, slot.as_deref())?;
        let manifest = read_code(code)?;
        self.start_import(manifest, None, name, slot)
    }

    /// The profile name and save slot an import was asked for.
    fn check_import(&self, name: &str, slot: Option<&str>) -> QmResult<()> {
        if name.trim().is_empty() {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                "The profile needs a name.",
            ));
        }
        if slot == Some(qm_manager::VANILLA_ID) {
            return Err(QmError::new(
                ErrorKind::InvalidInput,
                crate::ops::profiles::MSG_VANILLA_SLOT,
            ));
        }
        if let Some(s) = slot {
            if !self.paths().list_save_profiles().iter().any(|p| p.id == s) {
                return Err(QmError::new(
                    ErrorKind::NotFound,
                    format!("Save slot '{s}' does not exist."),
                ));
            }
        }
        Ok(())
    }

    fn start_import(
        &self,
        manifest: ModpackManifest,
        pack: Option<PathBuf>,
        name: String,
        slot: Option<String>,
    ) -> QmResult<JobId> {
        self.ensure_not_running()?;
        let svc = self.clone();
        Ok(self.jobs().spawn(JobKind::ModpackImport, move |ctx| {
            svc.import_job(ctx, &manifest, pack.as_deref(), name.trim(), slot)
        }))
    }

    fn import_job(
        &self,
        ctx: &JobCtx,
        manifest: &ModpackManifest,
        pack: Option<&Path>,
        name: &str,
        slot: Option<String>,
    ) -> QmResult<Option<String>> {
        let _install = self.lock_install();
        self.ensure_not_running()?;
        let bundled = match pack {
            Some(p) => read_pack(p)?.1,
            None => Bundled::new(),
        };
        let plan = self.plan(manifest, &bundled, &self.index_load(false).file);
        let paths = self.paths();
        let carried: Vec<String> = plan
            .iter()
            .filter(|p| p.source == ModpackSource::Bundled)
            .map(|p| p.entry.id.clone())
            .collect();
        // One download for each release asset: a release can hold several mods.
        let mut downloads: BTreeMap<String, (Option<String>, Vec<&Planned>)> = BTreeMap::new();
        for p in &plan {
            if let Some((url, sha)) = &p.download {
                downloads
                    .entry(url.clone())
                    .or_insert_with(|| (sha.clone(), Vec::new()))
                    .1
                    .push(p);
            }
        }
        let steps = (carried.len() + downloads.len()).max(1) as f32;
        let mut new_ids = Vec::new();
        if let (Some(pack), false) = (pack, carried.is_empty()) {
            let names: BTreeMap<&str, &str> = plan
                .iter()
                .map(|p| (p.entry.id.as_str(), p.entry.name.as_str()))
                .collect();
            paths
                .import_pack_mods(pack, &carried, "alongside", &mut |i, id| {
                    let name = names.get(id).copied().unwrap_or(id);
                    ctx.progress(
                        0.05 + 0.85 * i as f32 / steps,
                        &format!("Installing {name}"),
                    );
                })
                .or_kind(ErrorKind::InvalidInput)?;
            new_ids.extend(carried.iter().cloned());
        }
        for (i, (url, (sha, mods))) in downloads.iter().enumerate() {
            let names: Vec<&str> = mods.iter().map(|p| p.entry.name.as_str()).collect();
            ctx.progress(
                0.05 + 0.85 * (carried.len() + i) as f32 / steps,
                &format!("Downloading {}", names.join(", ")),
            );
            self.check_download(url)?;
            let allow = self.net().allow_download.as_ref();
            let zip = community::download_to_temp(paths, url, MAX_DOWNLOAD_BYTES, allow)
                .map_err(download_error)?;
            if let Some(sha) = sha {
                let same = qm_manager::sha256_file(&zip).is_ok_and(|h| h.eq_ignore_ascii_case(sha));
                if !same {
                    if let Err(e) = std::fs::remove_file(&zip) {
                        log::warn!("could not remove {}: {e}", zip.display());
                    }
                    return Err(QmError::new(ErrorKind::Integrity, MSG_HASH_MISMATCH));
                }
            }
            let ids: Vec<String> = mods.iter().map(|p| p.entry.id.clone()).collect();
            community::install_downloaded_ids(paths, &zip, url, Some(ids.clone()), "alongside")
                .map_err(download_error)?;
            new_ids.extend(ids);
        }

        ctx.progress(0.95, "Creating the profile");
        let id = paths.free_profile_id(name);
        let mut profile = paths
            .apply_modpack_as_profile(manifest, &id)
            .or_kind(ErrorKind::Io)?;
        profile.name = name.to_string();
        profile.linked_save_profile_id = slot.unwrap_or_default();
        // Each mod at the version it was planned at, or the one that came when that differs.
        let installed = paths.list_installed_mods();
        for p in plan.iter().filter(|p| p.source != ModpackSource::Missing) {
            let Some(m) = installed.iter().find(|m| m.manifest.id == p.entry.id) else {
                continue;
            };
            let version =
                if m.manifest.version == p.version || m.installed_versions.contains(&p.version) {
                    p.version.clone()
                } else {
                    m.manifest.version.clone()
                };
            profile.pinned_versions.insert(p.entry.id.clone(), version);
        }
        self.save_profile(&profile).or_kind(ErrorKind::Io)?;
        self.after_mod_import(&new_ids)?;
        if !new_ids.is_empty() {
            self.notify(Scope::Catalog);
        }
        self.notify(Scope::Profiles);
        Ok(Some(profile.id))
    }

    fn preview(&self, manifest: &ModpackManifest, bundled: &Bundled) -> ModpackPreview {
        let index = self.index_load(false).file;
        let plan = self.plan(manifest, bundled, &index);
        let installed = self.paths().list_installed_mods();
        let mods = plan
            .iter()
            .map(|p| {
                let mut m = p.preview();
                m.skipped = match p.source {
                    ModpackSource::Installed => installed
                        .iter()
                        .find(|i| i.manifest.id == m.id && i.manifest.version == p.version)
                        .and_then(|i| qm_core::features::gate_error(&i.manifest)),
                    ModpackSource::Bundled => bundled.get(&m.id).cloned().flatten(),
                    // The listed release of that version: the latest or one of the others.
                    ModpackSource::Download => index.find(&m.id).and_then(|e| {
                        if e.latest_version == p.version {
                            return qm_core::features::gate_error_for(
                                &m.id,
                                e.min_qm.as_deref(),
                                &e.qm_features,
                            );
                        }
                        e.versions
                            .iter()
                            .find(|v| v.version == p.version)
                            .and_then(|v| {
                                qm_core::features::gate_error_for(
                                    &m.id,
                                    v.min_qm.as_deref(),
                                    &v.qm_features,
                                )
                            })
                    }),
                    _ => None,
                };
                m
            })
            .collect();
        ModpackPreview {
            name: manifest.name.clone(),
            description: manifest.description.clone(),
            mods,
        }
    }

    /// Where each mod comes from: the pack's version installed already; the pack's files;
    /// that version's release (the mod index's latest or one of its other versions, or the
    /// pack's when it is a release of the repository the index lists for the mod); another
    /// installed version; the version the index lists now; else missing.
    fn plan(
        &self,
        manifest: &ModpackManifest,
        bundled: &Bundled,
        index: &IndexFile,
    ) -> Vec<Planned> {
        let installed = self.paths().list_installed_mods();
        let github = self.net().github_base.as_str();
        manifest
            .mods
            .iter()
            .map(|m| {
                let here = installed.iter().find(|i| i.manifest.id == m.id);
                let listed = index.mods.iter().find(|e| e.id == m.id);
                let at = |source, version: &str, download| Planned {
                    entry: m.clone(),
                    source,
                    version: version.to_string(),
                    download,
                };
                if here.is_some_and(|i| {
                    i.manifest.version == m.version || i.installed_versions.contains(&m.version)
                }) {
                    return at(ModpackSource::Installed, &m.version, None);
                }
                if bundled.contains_key(&m.id) {
                    return at(ModpackSource::Bundled, &m.version, None);
                }
                if let Some(e) = listed {
                    if e.latest_version == m.version {
                        return at(ModpackSource::Download, &m.version, Some(index_asset(e)));
                    }
                    // An older release or a beta the index lists, with its own checksum: what a
                    // share code, which names only versions, needs.
                    if let Some(v) = e.versions.iter().find(|v| v.version == m.version) {
                        let sha = is_sha256(&v.sha256).then(|| v.sha256.to_ascii_lowercase());
                        let asset = (v.download_url.trim().to_string(), sha);
                        return at(ModpackSource::Download, &m.version, Some(asset));
                    }
                    let pack_asset =
                        m.download_url
                            .as_deref()
                            .zip(m.sha256.as_deref())
                            .filter(|(url, sha)| {
                                is_sha256(sha) && is_release_of(url, &e.repository, github)
                            });
                    if let Some((url, sha)) = pack_asset {
                        let asset = (url.trim().to_string(), Some(sha.to_ascii_lowercase()));
                        return at(ModpackSource::Download, &m.version, Some(asset));
                    }
                }
                if let Some(i) = here {
                    return at(ModpackSource::Installed, &i.manifest.version, None);
                }
                match listed {
                    Some(e) => at(
                        ModpackSource::Download,
                        &e.latest_version,
                        Some(index_asset(e)),
                    ),
                    None => at(ModpackSource::Missing, &m.version, None),
                }
            })
            .collect()
    }
}

/// The mod index's asset for its entry, with the checksum when it has one.
fn index_asset(e: &IndexEntry) -> (String, Option<String>) {
    let sha = is_sha256(&e.sha256).then(|| e.sha256.to_ascii_lowercase());
    (e.download_url.trim().to_string(), sha)
}

/// The release an installed mod came from, when a pack can name it instead of carrying the
/// files: the mod index's for the same version, or the release asset it was installed from
/// when that is the listed repository's. A workspace mod is always carried (its files may be
/// ahead of any release), and so is one without a checksum.
fn release_for(
    index: &IndexFile,
    m: &qm_manager::InstalledMod,
    github: &str,
) -> Option<(String, String)> {
    if m.is_workspace_linked {
        return None;
    }
    let e = index.mods.iter().find(|e| e.id == m.manifest.id)?;
    if e.latest_version == m.manifest.version && is_sha256(&e.sha256) {
        return Some((
            e.download_url.trim().to_string(),
            e.sha256.to_ascii_lowercase(),
        ));
    }
    let url = m.integrity.source_url.as_deref()?;
    let sha = m.integrity.archive_sha256.as_deref()?;
    (is_sha256(sha) && is_release_of(url, &e.repository, github))
        .then(|| (url.trim().to_string(), sha.to_ascii_lowercase()))
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether `url` is a release asset of the GitHub repository `repo` (`owner/name`) on
/// `github` (`https://github.com`, a local server in tests).
fn is_release_of(url: &str, repo: &str, github: &str) -> bool {
    let repo = repo.trim().trim_matches('/');
    let prefix = format!("{}/{repo}/releases/download/", github.trim_end_matches('/'));
    let url = url.trim();
    !repo.is_empty()
        && repo.matches('/').count() == 1
        && url.len() > prefix.len()
        && url.is_char_boundary(prefix.len())
        && url[..prefix.len()].eq_ignore_ascii_case(&prefix)
        && !url.contains("..")
        && !url.contains(['?', '#', '\\'])
}

fn read_code(code: &str) -> QmResult<ModpackManifest> {
    let manifest = decode_profile_code(code).or_kind(ErrorKind::InvalidInput)?;
    check_pack_version(&manifest).or_kind(ErrorKind::InvalidInput)?;
    Ok(manifest)
}

trait ZipKind<T> {
    fn or_kind_zip(self) -> QmResult<T>;
}

impl<T> ZipKind<T> for Result<T, zip::result::ZipError> {
    fn or_kind_zip(self) -> QmResult<T> {
        self.map_err(|e| {
            QmError::new(ErrorKind::Io, "The modpack could not be written.")
                .with_details(e.to_string())
        })
    }
}

/// How much of what an import accepts a pack has used.
#[derive(Default)]
struct Room {
    bytes: u64,
}

/// Adds `dir` to the archive under `prefix`, skipping version-control folders. Refuses a pack
/// larger than an import accepts.
fn add_dir(
    zip: &mut zip::ZipWriter<std::fs::File>,
    dir: &Path,
    prefix: &str,
    room: &mut Room,
) -> QmResult<()> {
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for entry in entries.filter_map(|e| e.ok()) {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == ".git" {
                continue;
            }
            if p.is_dir() {
                stack.push(p);
                continue;
            }
            let Ok(rel) = p.strip_prefix(dir) else {
                continue;
            };
            room.bytes += entry.metadata().map(|m| m.len()).unwrap_or(0);
            if room.bytes > MAX_ARCHIVE_TOTAL_BYTES {
                return Err(QmError::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "The modpack would be too large to import: a pack holds at most {} MB of mods it carries.",
                        MAX_ARCHIVE_TOTAL_BYTES / (1024 * 1024)
                    ),
                ));
            }
            let rel = rel.to_string_lossy().replace('\\', "/");
            let ext = p
                .extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let method = if STORED.contains(&ext.as_str()) {
                zip::CompressionMethod::Stored
            } else {
                zip::CompressionMethod::Deflated
            };
            let opts = zip::write::SimpleFileOptions::default().compression_method(method);
            zip.start_file(format!("{prefix}/{rel}"), opts)
                .or_kind_zip()?;
            let mut f = std::fs::File::open(&p).or_kind(ErrorKind::Io)?;
            std::io::copy(&mut f, zip).or_kind(ErrorKind::Io)?;
        }
    }
    Ok(())
}

/// The ids of the mods whose files a pack carries, each with why this QuarterMaster would skip
/// it (from its `mod.json`), if it would.
type Bundled = HashMap<String, Option<String>>;

/// The manifest (from a QuarterMaster no newer than this one) and the mods the pack carries.
fn read_pack(path: &Path) -> QmResult<(ModpackManifest, Bundled)> {
    let bad = |details: String| {
        QmError::new(
            ErrorKind::InvalidInput,
            "This is not a QuarterMaster modpack.",
        )
        .with_details(details)
    };
    let file = std::fs::File::open(path).map_err(|e| {
        QmError::new(
            ErrorKind::NotFound,
            format!("Path does not exist: {}", path.display()),
        )
        .with_details(e.to_string())
    })?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| bad(e.to_string()))?;
    let manifest: ModpackManifest = {
        let entry = zip
            .by_name("qmpack.json")
            .map_err(|_| bad("qmpack.json is missing".into()))?;
        if entry.size() > MAX_MANIFEST_BYTES {
            return Err(bad("qmpack.json is too large".into()));
        }
        let mut raw = String::new();
        entry
            .take(MAX_MANIFEST_BYTES)
            .read_to_string(&mut raw)
            .map_err(|e| bad(e.to_string()))?;
        serde_json::from_str(&raw).map_err(|e| bad(e.to_string()))?
    };
    check_pack_version(&manifest).or_kind(ErrorKind::InvalidInput)?;
    let ids: HashSet<String> = (0..zip.len())
        .filter_map(|i| zip.name_for_index(i).map(str::to_string))
        .filter_map(|n| {
            n.strip_prefix("mods/")
                .and_then(|r| r.split('/').next())
                .map(str::to_string)
        })
        .filter(|id| !id.is_empty())
        .collect();
    let bundled = ids
        .into_iter()
        .map(|id| {
            let gate =
                carried_manifest(&mut zip, &id).and_then(|m| qm_core::features::gate_error(&m));
            (id, gate)
        })
        .collect();
    Ok((manifest, bundled))
}

/// A carried mod's `mod.json`, when it has one that reads; the import checks the rest.
fn carried_manifest(
    zip: &mut zip::ZipArchive<std::fs::File>,
    id: &str,
) -> Option<qm_schema::ModManifest> {
    let entry = zip.by_name(&format!("mods/{id}/mod.json")).ok()?;
    if entry.size() > MAX_MANIFEST_BYTES {
        return None;
    }
    let mut raw = String::new();
    entry
        .take(MAX_MANIFEST_BYTES)
        .read_to_string(&mut raw)
        .ok()?;
    serde_json::from_str(&raw).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GH: &str = "https://github.com";

    #[test]
    fn a_pack_names_only_releases_of_the_listed_repository() {
        let ok = "https://github.com/Owner/Repo/releases/download/v1.0.0/mod.zip";
        assert!(is_release_of(ok, "owner/repo", GH));
        for bad in [
            "https://github.com/owner/other/releases/download/v1/mod.zip",
            "https://github.com/owner/repo/releases/download/",
            "https://github.com/owner/repo/archive/v1.zip",
            "https://github.com/owner/repo/releases/download/../../x/y.zip",
            "https://github.com/owner/repo/releases/download/v1/a.zip?x=1",
            "http://github.com/owner/repo/releases/download/v1/a.zip",
            "https://evil.example/owner/repo/releases/download/v1/a.zip",
        ] {
            assert!(!is_release_of(bad, "owner/repo", GH), "{bad}");
        }
        assert!(!is_release_of(ok, "", GH));
        assert!(!is_release_of(ok, "owner/repo/extra", GH));
        assert!(is_sha256(&"aB".repeat(32)));
        assert!(!is_sha256("abc"));
    }
}
