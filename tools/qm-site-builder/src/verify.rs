//! The publishing rule (spec 8.2): a repository is a mod source only when it is registered or has
//! the topic, a `qm.toml` `[publish]` table names it exactly, and its latest release holds an
//! archive with that mod's id.
use crate::scan::{scan_archive, Action, ArchiveScan};
use crate::site::{image_type, CardImage};
use crate::source::{Asset, Release, RepoInfo, Source};
use qm_schema::{
    IndexEntry, IndexFile, IndexVersion, Listing, ModManifest, ParsedVersion, PublishInfo,
    SecurityCapability,
};
use serde::Deserialize;
use std::io::Read;

pub const TOPIC: &str = "quartermaster-mod";
/// `qm.toml` files deeper than this are not looked at (`<Mod>/<version>/qm.toml` is the deepest
/// common layout).
const MAX_DEPTH: usize = 3;

#[derive(Debug, Clone)]
pub struct Candidate {
    pub full_name: String,
    pub registered: bool,
    /// Scan findings the site's owner allows for this repository (its registry entry's `allow`).
    pub allow: Vec<String>,
}

impl Candidate {
    pub fn new(full_name: impl Into<String>, registered: bool) -> Self {
        Self {
            full_name: full_name.into(),
            registered,
            allow: Vec::new(),
        }
    }
}

/// One mod a repository publishes.
#[derive(Debug, Clone)]
pub struct Published {
    pub entry: IndexEntry,
    /// Where its `qm.toml` sits (for README lookup).
    pub dir: String,
    /// `(mod id, version range)` from `mod.json` `relationships`, sorted by id.
    pub requires: Vec<(String, String)>,
    pub conflicts: Vec<(String, String)>,
    /// The `[publish]` table's `image`, when it is a picture the site can show.
    pub image: Option<CardImage>,
    /// What the mod's code is able to do, by QuarterMaster's ratings.
    pub capabilities: Vec<SecurityCapability>,
}

/// A mod that met the publishing rule but that the safety scan keeps off the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub id: String,
    pub name: String,
    pub version: String,
    pub asset: String,
    /// The archive that was scanned.
    pub sha256: String,
    /// A finding rejects it outright; otherwise it waits for the site's owner.
    pub reject: bool,
    /// Each finding, in words (at most `MAX_REASONS`, then a count of the rest).
    pub reasons: Vec<String>,
    /// The finding kinds, for the `allow` list.
    pub kinds: Vec<String>,
}

/// The most findings spelled out for one mod.
pub const MAX_REASONS: usize = 12;

/// The picture `[publish] image` names, or why it cannot be used. The mod is listed either way.
fn card_image(
    src: &dyn Source,
    repo: &RepoInfo,
    tree: &[String],
    dir: &str,
    image: &str,
) -> Result<CardImage, String> {
    let path = join(dir, image);
    if !tree.contains(&path) {
        return Err(format!(
            "`{path}` (the `image`) is not in the repository, so the mod's card has no picture."
        ));
    }
    let bytes = src
        .bytes(repo, &path, qm_schema::publish::MAX_IMAGE_BYTES)
        .and_then(|b| b.ok_or_else(|| format!("{path}: not found")))
        .map_err(|e| format!("The `image` could not be used: {e}."))?;
    match image_type(&bytes) {
        Some(ext) => Ok(CardImage { ext, bytes }),
        None => Err(format!(
            "`{path}` (the `image`) is not a PNG, JPEG, WebP or GIF picture."
        )),
    }
}

fn sorted_pairs(m: &std::collections::HashMap<String, String>) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = m.iter().map(|(k, r)| (k.clone(), r.clone())).collect();
    v.sort();
    v
}

/// What the builder found for one repository.
#[derive(Debug, Clone, Default)]
pub struct RepoReport {
    pub full_name: String,
    pub repo: Option<RepoInfo>,
    pub mods: Vec<Published>,
    /// The latest release's notes (Markdown).
    pub release_notes: String,
    /// Why mods (or the whole repository) were not listed, in words an author can act on.
    pub problems: Vec<String>,
    /// Mods the safety scan keeps off the list. Each also has a line in `problems`.
    pub held: Vec<Held>,
    /// Other releases (`versions`) the safety scan keeps out, the latest still listed: the
    /// site's owner hears of them, and a registration is not held for them.
    pub held_versions: Vec<Held>,
}

#[derive(Deserialize)]
struct QmToml {
    publish: Option<PublishInfo>,
}

/// A description's first line as the list's summary: whole when it fits, else cut after the
/// last word that fits, with an ellipsis, so it never ends mid-word.
fn short_summary(line: &str) -> String {
    let max = qm_schema::publish::MAX_SUMMARY_CHARS;
    let line = line.trim();
    if line.chars().count() <= max {
        return line.to_string();
    }
    let head: String = line.chars().take(max - 1).collect();
    let cut = match head.rfind(' ') {
        Some(i) if i > 0 => &head[..i],
        _ => head.as_str(),
    };
    format!("{}\u{2026}", cut.trim_end_matches([',', ';', ':', ' ']))
}

fn depth(path: &str) -> usize {
    path.matches('/').count()
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

/// The mods an archive holds: every `mod.json` in it (a `.qmpack` keeps them under `mods/<id>/`).
fn archive_mods(bytes: &[u8]) -> Result<Vec<ModManifest>, String> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|e| format!("not a zip archive ({e})"))?;
    let mut out = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i).map_err(|e| e.to_string())?;
        if !f
            .name()
            .rsplit('/')
            .next()
            .is_some_and(|n| n.eq_ignore_ascii_case("mod.json"))
            || f.size() > 1024 * 1024
        {
            continue;
        }
        let mut raw = String::new();
        if f.read_to_string(&mut raw).is_ok() {
            if let Ok(m) = ModManifest::from_json_str(&raw) {
                out.push(m);
            }
        }
    }
    Ok(out)
}

/// A downloaded asset: its hash and size, the `mod.json` of each mod in it, and its scan.
struct Archive {
    sha256: String,
    size: u64,
    ids: Vec<ModManifest>,
    scan: ArchiveScan,
}

/// The site builder that wrote an index: a listed version scanned by another is scanned again.
pub const BUILDER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A release the scan keeps out, with the findings that do it.
fn held(
    id: &str,
    name: &str,
    version: &str,
    asset: &str,
    sha256: &str,
    blocking: &[&crate::scan::Finding],
) -> Held {
    let reject = blocking.iter().any(|f| f.action == Action::Reject);
    let mut reasons: Vec<String> = blocking
        .iter()
        .take(MAX_REASONS)
        .map(|f| f.text())
        .collect();
    if blocking.len() > MAX_REASONS {
        reasons.push(format!("and {} more.", blocking.len() - MAX_REASONS));
    }
    let mut kinds: Vec<String> = blocking.iter().map(|f| f.kind.to_string()).collect();
    kinds.sort();
    kinds.dedup();
    Held {
        id: id.to_string(),
        name: name.to_string(),
        version: version.to_string(),
        asset: asset.to_string(),
        sha256: sha256.to_string(),
        reject,
        reasons,
        kinds,
    }
}

fn fetch_archive(src: &dyn Source, url: &str) -> Result<Archive, String> {
    let bytes = src.download(url)?;
    Ok(Archive {
        sha256: qm_schema::sha256_hex(&bytes),
        size: bytes.len() as u64,
        ids: archive_mods(&bytes)?,
        scan: scan_archive(&bytes),
    })
}

/// The asset of `release` that holds the mod: the one `[publish] asset` names, else the first
/// .zip or .qmpack.
fn pick_asset<'a>(release: &'a Release, publish: &PublishInfo) -> Option<&'a Asset> {
    match &publish.asset {
        Some(name) => release.assets.iter().find(|a| &a.name == name),
        None => release.assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.ends_with(".zip") || n.ends_with(".qmpack")
        }),
    }
}

/// The most releases a mod's `versions` are taken from (the latest stable one included).
pub const MAX_RELEASES: usize = 10;

/// The releases besides `latest` that a player can pick for `id`, newest first: each one's asset
/// must hold the mod and pass the safety scan. One the previous index already listed is taken
/// from it without downloading again, but only when this builder scanned it, its asset is the
/// same size, and the repository is still allowed every finding it was listed with; otherwise
/// it is downloaded and scanned again. A release the scan keeps out goes to `held`; one that
/// lacks the mod is left out quietly. The mod is listed by its latest release either way.
#[allow(clippy::too_many_arguments)]
fn other_versions(
    src: &dyn Source,
    c: &Candidate,
    releases: &[Release],
    latest: &Release,
    publish: &PublishInfo,
    id: &str,
    previous: Option<&IndexEntry>,
    downloaded: &mut std::collections::HashMap<String, Result<Archive, String>>,
    held_out: &mut Vec<Held>,
) -> Vec<IndexVersion> {
    let mut out = Vec::new();
    for rel in releases.iter().filter(|r| r.tag != latest.tag) {
        let Some(asset) = pick_asset(rel, publish) else {
            continue;
        };
        let known = previous.and_then(|p| {
            p.versions
                .iter()
                .find(|v| {
                    v.release_tag == rel.tag
                        && v.download_url == asset.url
                        && v.scanned_with == BUILDER_VERSION
                        && (asset.size == 0 || v.size_bytes == asset.size)
                        && v.allowed_findings
                            .iter()
                            .all(|k| c.allow.iter().any(|a| a.eq_ignore_ascii_case(k)))
                })
                .cloned()
        });
        if let Some(v) = known {
            out.push(v);
            continue;
        }
        let got = downloaded
            .entry(asset.url.clone())
            .or_insert_with(|| fetch_archive(src, &asset.url));
        let Ok(archive) = got else { continue };
        let Some(released) = archive.ids.iter().find(|m| m.id == id) else {
            continue;
        };
        let blocking = archive.scan.blocking(&c.allow);
        if !blocking.is_empty() {
            held_out.push(held(
                id,
                &released.name,
                &released.version,
                &asset.name,
                &archive.sha256,
                &blocking,
            ));
            continue;
        }
        let mut allowed_findings: Vec<String> = archive
            .scan
            .findings
            .iter()
            .map(|f| f.kind.to_string())
            .collect();
        allowed_findings.sort();
        allowed_findings.dedup();
        let beta = rel.prerelease
            || ParsedVersion::parse(&released.version).is_ok_and(|v| v.is_prerelease());
        out.push(IndexVersion {
            version: released.version.clone(),
            release_tag: rel.tag.clone(),
            released_at: rel.published_at.clone(),
            prerelease: beta,
            asset_name: asset.name.clone(),
            download_url: asset.url.clone(),
            sha256: archive.sha256.clone(),
            size_bytes: archive.size,
            min_qm: released.min_qm.clone(),
            qm_features: released.qm_features.clone(),
            scanned_with: BUILDER_VERSION.to_string(),
            allowed_findings,
        });
    }
    out
}

pub fn verify(src: &dyn Source, c: &Candidate, page_base: &str) -> RepoReport {
    verify_with(src, c, page_base, None)
}

/// `verify`, with the previous build's index: releases it listed are not downloaded again.
pub fn verify_with(
    src: &dyn Source,
    c: &Candidate,
    page_base: &str,
    previous: Option<&IndexFile>,
) -> RepoReport {
    let mut r = RepoReport {
        full_name: c.full_name.clone(),
        ..Default::default()
    };
    let repo = match src.repo(&c.full_name) {
        Ok(Some(repo)) => repo,
        Ok(None) => {
            r.problems
                .push("The repository was not found (it may be private or renamed).".into());
            return r;
        }
        Err(e) => {
            r.problems.push(format!("GitHub could not be read: {e}"));
            return r;
        }
    };
    if !c.registered && !repo.topics.iter().any(|t| t == TOPIC) {
        r.problems.push(format!(
            "It is not registered and does not have the `{TOPIC}` topic."
        ));
        r.repo = Some(repo);
        return r;
    }
    let tree = match src.tree(&repo) {
        Ok(t) => t,
        Err(e) => {
            r.problems
                .push(format!("The file list could not be read: {e}"));
            r.repo = Some(repo);
            return r;
        }
    };
    let mut claims: Vec<(String, PublishInfo, ModManifest)> = Vec::new();
    for path in tree
        .iter()
        .filter(|p| p.rsplit('/').next() == Some("qm.toml") && depth(p) <= MAX_DEPTH)
    {
        let Ok(Some(raw)) = src.file(&repo, path) else {
            continue;
        };
        let publish = match toml::from_str::<QmToml>(&raw) {
            Ok(QmToml { publish: Some(p) }) => p,
            Ok(_) => continue,
            Err(e) => {
                r.problems.push(format!("`{path}` is not valid TOML: {e}"));
                continue;
            }
        };
        if !publish.names(&repo.full_name) {
            r.problems.push(format!(
                "`{path}` publishes `{}`, not `{}`. A fork or mirror is listed only once its own `[publish]` table names it.",
                publish.repository, repo.full_name
            ));
            continue;
        }
        let problems = publish.problems();
        if !problems.is_empty() {
            r.problems
                .extend(problems.into_iter().map(|p| format!("`{path}`: {p}")));
            continue;
        }
        let mod_json = join(dir_of(path), "mod.json");
        let Some(manifest) = src
            .file(&repo, &mod_json)
            .ok()
            .flatten()
            .and_then(|raw| ModManifest::from_json_str(&raw).ok())
        else {
            r.problems.push(format!(
                "`{mod_json}` is missing or not valid, so the mod's id is unknown."
            ));
            continue;
        };
        // The id becomes a folder of the site (`mods/<id>/`) and a key of the mod index.
        if !plain_mod_id(&manifest.id) {
            r.problems.push(format!(
                "`{mod_json}`: the id `{}` cannot be listed. An id is 1 to 64 lowercase letters, digits, `_` or `-`.",
                manifest.id.escape_default()
            ));
            continue;
        }
        claims.push((dir_of(path).to_string(), publish, manifest));
    }
    if claims.is_empty() {
        if r.problems.is_empty() {
            r.problems
                .push("No `qm.toml` has a `[publish]` table naming this repository.".into());
        }
        r.repo = Some(repo);
        return r;
    }
    let release = match src.latest_release(&repo.full_name) {
        Ok(Some(rel)) => rel,
        Ok(None) => {
            r.problems.push(
                "It has no release yet. Publish a release with the mod archive attached.".into(),
            );
            r.repo = Some(repo);
            return r;
        }
        Err(e) => {
            r.problems
                .push(format!("The latest release could not be read: {e}"));
            r.repo = Some(repo);
            return r;
        }
    };
    let mut downloaded: std::collections::HashMap<String, Result<Archive, String>> =
        Default::default();
    // The other releases a player can pick; none when GitHub cannot list them this time.
    let releases = src
        .releases(&repo.full_name, MAX_RELEASES)
        .unwrap_or_default();
    for (dir, publish, manifest) in claims {
        let asset = pick_asset(&release, &publish);
        let Some(asset) = asset else {
            r.problems.push(match &publish.asset {
                Some(n) => format!("The release `{}` has no asset named `{n}`.", release.tag),
                None => format!(
                    "The release `{}` has no .zip or .qmpack asset.",
                    release.tag
                ),
            });
            continue;
        };
        let got = downloaded
            .entry(asset.url.clone())
            .or_insert_with(|| fetch_archive(src, &asset.url));
        let Archive {
            sha256,
            size,
            ids,
            scan,
        } = match got {
            Ok(x) => x,
            Err(e) => {
                r.problems
                    .push(format!("`{}` could not be read: {e}", asset.name));
                continue;
            }
        };
        let Some(released) = ids.iter().find(|m| m.id == manifest.id) else {
            r.problems.push(format!(
                "`{}` does not hold the mod `{}` (it holds {}).",
                asset.name,
                manifest.id,
                if ids.is_empty() {
                    "no mod.json".to_string()
                } else {
                    ids.iter()
                        .map(|m| format!("`{}`", m.id))
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            ));
            continue;
        };
        let version = &released.version;
        let blocking = scan.blocking(&c.allow);
        if !blocking.is_empty() {
            let h = held(
                &manifest.id,
                &manifest.name,
                version,
                &asset.name,
                sha256,
                &blocking,
            );
            r.problems.push(format!(
                "`{}` {} {} the safety check ({}), so it is not listed.",
                manifest.id,
                version,
                if h.reject { "fails" } else { "is held by" },
                h.kinds.join(", ")
            ));
            r.held.push(h);
            continue;
        }
        let mut entry = IndexEntry {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            repository: repo.full_name.clone(),
            authors: manifest.authors.clone(),
            summary: publish.summary.clone().unwrap_or_else(|| {
                let d = if manifest.description.is_empty() {
                    repo.description.clone()
                } else {
                    manifest.description.clone()
                };
                short_summary(d.lines().next().unwrap_or_default())
            }),
            topics: repo
                .topics
                .iter()
                .filter(|t| *t != TOPIC)
                .cloned()
                .collect(),
            license: repo.license.clone(),
            latest_version: version.clone(),
            release_tag: release.tag.clone(),
            released_at: release.published_at.clone(),
            asset_name: asset.name.clone(),
            download_url: asset.url.clone(),
            sha256: sha256.clone(),
            size_bytes: *size,
            page_url: format!("{}/mods/{}/", page_base.trim_end_matches('/'), manifest.id),
            listing: if c.registered {
                Listing::Registered
            } else {
                Listing::Discovered
            },
            min_qm: released.min_qm.clone(),
            qm_features: released.qm_features.clone(),
            versions: Vec::new(),
        };
        let capabilities = scan.capabilities.clone();
        let earlier = previous
            .and_then(|p| p.find(&manifest.id))
            .filter(|e| e.repository.eq_ignore_ascii_case(&repo.full_name));
        entry.versions = other_versions(
            src,
            c,
            &releases,
            &release,
            &publish,
            &manifest.id,
            earlier,
            &mut downloaded,
            &mut r.held_versions,
        );
        let image = publish.image.as_deref().and_then(|i| {
            card_image(src, &repo, &tree, &dir, i)
                .map_err(|e| r.problems.push(e))
                .ok()
        });
        r.mods.push(Published {
            entry,
            dir,
            image,
            capabilities,
            requires: sorted_pairs(&manifest.relationships.requires),
            conflicts: sorted_pairs(&manifest.relationships.conflicts),
        });
    }
    r.release_notes = release.notes.clone();
    r.repo = Some(repo);
    r
}

/// Whether a mod id is safe as a folder name on the site; QuarterMaster's lint and packing use the same rule.
pub use qm_schema::manifest::plain_mod_id;

#[cfg(test)]
mod id_tests {
    use super::plain_mod_id;

    #[test]
    fn an_id_that_could_be_read_as_a_path_is_not_plain() {
        for ok in ["example_mod", "example-mod", "a", "mod2"] {
            assert!(plain_mod_id(ok), "{ok}");
        }
        let long = "a".repeat(65);
        for bad in [
            "",
            "..",
            "../wiki",
            "a/b",
            r"a\b",
            "Example",
            "a b",
            "a.b",
            long.as_str(),
        ] {
            assert!(!plain_mod_id(bad), "{bad}");
        }
    }
}

#[cfg(test)]
mod summary_tests {
    use super::short_summary;
    use qm_schema::publish::MAX_SUMMARY_CHARS;

    #[test]
    fn a_long_description_is_cut_at_a_word() {
        assert_eq!(short_summary("  Short enough. "), "Short enough.");
        let long = format!(
            "{} tail, and more words",
            "word ".repeat(MAX_SUMMARY_CHARS / 5)
        );
        let s = short_summary(&long);
        assert!(
            s.chars().count() <= MAX_SUMMARY_CHARS,
            "{}",
            s.chars().count()
        );
        assert!(s.ends_with("word\u{2026}"), "{s}");
        let one = "x".repeat(MAX_SUMMARY_CHARS + 10);
        assert_eq!(short_summary(&one).chars().count(), MAX_SUMMARY_CHARS);
    }
}
