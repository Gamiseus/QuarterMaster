//! The Release helper (QM Engine, Stage E): raise a workspace mod's version, write its
//! changelog lines, run the full check and pack the zip. Nothing is uploaded: the author
//! attaches the zip on GitHub's release page, which the UI opens.
//!
//! The zip goes to `<workspace>/_releases/<folder>/`, a folder the loader and QM Engine
//! skip (the `_` rule), never next to the mod's own folder.
use crate::error::{ErrorKind, OrKind, QmError, QmResult};
use crate::ops::engine::{decode_text, encode_text, write_atomic};
use crate::ops::outline::{outline_of, EngineOutline, EngineThing, KeyStep, ThingKind};
use crate::service::Service;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, TableLike, Value};

/// Where the zips of a mod's releases go, inside the workspace folder.
const RELEASES_DIR: &str = "_releases";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReleaseZip {
    pub name: String,
    pub size_bytes: u64,
    pub sha256: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReleaseInfo {
    pub mod_id: String,
    pub name: String,
    /// `version` in `mod.json` (None without the file or the key).
    pub json_version: Option<String>,
    /// `[manifest] version` in `qm.toml`.
    pub toml_version: Option<String>,
    /// The next patch, minor and major versions after the newer of the two.
    pub next: Vec<String>,
    /// `owner/repo`, from `[publish] repository`, else `github` in `mod.json`.
    pub repository: Option<String>,
    /// The mod has a `[publish]` table (it asks to be listed on the site).
    pub has_publish: bool,
    pub has_readme: bool,
    /// The newest section of `CHANGELOG.md`: its heading and lines.
    pub changelog_version: Option<String>,
    pub changelog_lines: Vec<String>,
    /// The zip in `_releases/<folder>`, when one was packed.
    pub last_zip: Option<ReleaseZip>,
    /// What the zip is named (`<folder>.zip`).
    pub asset_name: String,
}

/// A value of a thing that is another one now; empty where it is not set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ChangedValue {
    pub key: String,
    pub was: String,
    pub now: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ChangeHow {
    New,
    Changed,
    Gone,
}

/// A thing of the mod that is not as it is in the last zip.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, specta::Type)]
pub struct ReleaseChange {
    pub kind: ThingKind,
    pub id: String,
    pub name: Option<String>,
    pub how: ChangeHow,
    pub values: Vec<ChangedValue>,
}

impl Service {
    fn release_dir(&self, folder: &str) -> QmResult<PathBuf> {
        let dir = self.engine_project_dir(folder)?;
        let ws = dir
            .parent()
            .ok_or_else(|| QmError::new(ErrorKind::Internal, "The mod has no workspace folder."))?;
        Ok(ws.join(RELEASES_DIR).join(folder))
    }

    /// What the Release view shows for the workspace mod in `folder`.
    pub fn release_info(&self, folder: &str) -> QmResult<ReleaseInfo> {
        let dir = self.engine_project_dir(folder)?;
        let json = read_json(&dir);
        let toml_doc = std::fs::read_to_string(dir.join("qm.toml"))
            .ok()
            .and_then(|t| t.parse::<DocumentMut>().ok());
        let json_str = |k: &str| {
            json.as_ref()
                .and_then(|j| j.get(k))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .filter(|s| !s.trim().is_empty())
        };
        let toml_version = toml_doc.as_ref().and_then(|d| {
            d.get("manifest")?
                .get("version")?
                .as_str()
                .map(str::to_string)
        });
        let publish = toml_doc.as_ref().and_then(|d| d.get("publish"));
        let repository = publish
            .and_then(|p| p.get("repository"))
            .and_then(Item::as_str)
            .map(str::to_string)
            .or_else(|| json_str("github"))
            .map(|r| clean_repository(&r))
            .filter(|r| is_repository(r));
        let json_version = json_str("version");
        let newest = [json_version.as_deref(), toml_version.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(parse_version)
            .max()
            .unwrap_or((0, 0, 0));
        let (changelog_version, changelog_lines) = top_changelog(&dir.join("CHANGELOG.md"));
        let last_zip = self
            .release_dir(folder)
            .ok()
            .and_then(|d| last_zip(&d, folder));
        Ok(ReleaseInfo {
            mod_id: json_str("id").unwrap_or_else(|| folder.to_string()),
            name: json_str("name").unwrap_or_else(|| folder.to_string()),
            json_version,
            toml_version,
            next: next_versions(newest),
            repository,
            has_publish: publish.is_some(),
            has_readme: dir.join("README.md").is_file(),
            changelog_version,
            changelog_lines,
            last_zip,
            asset_name: format!("{folder}.zip"),
        })
    }

    /// Writes `version` to `mod.json` and `qm.toml` (where each has one) and `lines` under a
    /// new `## <version>` at the top of `CHANGELOG.md`.
    pub fn release_prepare(&self, folder: &str, version: &str, lines: &[String]) -> QmResult<()> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let version = version.trim();
        let wanted = parse_version(version).ok_or_else(|| {
            invalid(format!(
                "'{version}' is not a version: write Major.Minor.Patch, such as 1.2.0."
            ))
        })?;
        let info = self.release_info(folder)?;
        let current = [info.json_version.as_deref(), info.toml_version.as_deref()]
            .into_iter()
            .flatten()
            .filter_map(parse_version)
            .max();
        if current.is_some_and(|c| wanted <= c) {
            return Err(invalid(format!(
                "{version} is not newer than the mod's version now."
            )));
        }
        let json_path = dir.join("mod.json");
        if let Ok(bytes) = std::fs::read(&json_path) {
            let f = decode_text("mod.json", &bytes)?;
            if let Some(text) = set_json_version(&f.text, version) {
                write_atomic(&json_path, &encode_text(&text, f.crlf, f.bom))?;
            }
        }
        let toml_path = dir.join("qm.toml");
        if let Ok(bytes) = std::fs::read(&toml_path) {
            let f = decode_text("qm.toml", &bytes)?;
            if let Ok(mut doc) = f.text.parse::<DocumentMut>() {
                if let Some(m) = doc.get_mut("manifest").and_then(Item::as_table_mut) {
                    let decor = m
                        .get("version")
                        .and_then(Item::as_value)
                        .map(|v| v.decor().clone());
                    let mut v = Value::from(version);
                    if let Some(d) = decor {
                        *v.decor_mut() = d;
                    }
                    m.insert("version", Item::Value(v));
                    write_atomic(&toml_path, &encode_text(&doc.to_string(), f.crlf, f.bom))?;
                }
            }
        }
        let clean: Vec<&str> = lines
            .iter()
            .map(|l| l.trim().trim_start_matches(['-', '*']).trim())
            .filter(|l| !l.is_empty())
            .collect();
        if !clean.is_empty() {
            let path = dir.join("CHANGELOG.md");
            let (old, crlf, bom) = match std::fs::read(&path) {
                Ok(bytes) => {
                    let f = decode_text("CHANGELOG.md", &bytes)?;
                    (f.text, f.crlf, f.bom)
                }
                Err(_) => (String::new(), false, false),
            };
            let text = add_changelog_section(&old, version, &clean);
            write_atomic(&path, &encode_text(&text, crlf, bom))?;
        }
        Ok(())
    }

    /// What the mod has that its last zip has not, and the other way round. Nothing without a zip.
    pub fn release_changes(&self, folder: &str) -> QmResult<Vec<ReleaseChange>> {
        let dir = self.engine_project_dir(folder)?;
        let zip = self.release_dir(folder)?.join(format!("{folder}.zip"));
        let Ok(bytes) = std::fs::read(&zip) else {
            return Ok(Vec::new());
        };
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| {
            QmError::new(ErrorKind::Io, "The last zip can't be read.").with_details(e.to_string())
        })?;
        let top = format!("{folder}/");
        let mut old_files = Vec::new();
        let mut sizes = HashMap::new();
        let mut old_texts = HashMap::new();
        for i in 0..zip.len() {
            let Ok(mut f) = zip.by_index(i) else { continue };
            let Some(path) = f.name().strip_prefix(&top).map(str::to_string) else {
                continue;
            };
            sizes.insert(path.clone(), (f.size(), f.crc32()));
            if is_text(&path) {
                let mut raw = Vec::new();
                if f.read_to_end(&mut raw).is_ok() {
                    if let Ok(t) = decode_text(&path, &raw) {
                        old_texts.insert(path.clone(), t.text);
                    }
                }
            }
            old_files.push(path);
        }
        let new_files: Vec<String> = self
            .engine_tree(folder)?
            .entries
            .into_iter()
            .filter(|e| !e.folder)
            .map(|e| e.path)
            .collect();
        // What the Outline leaves out of a mod (a hidden folder) is not gone from it.
        old_files.retain(|p| new_files.contains(p) || !dir.join(p).exists());
        let read_old = |p: &str| old_texts.get(p).cloned();
        let read_new = |p: &str| {
            let bytes = std::fs::read(dir.join(p)).ok()?;
            decode_text(p, &bytes).ok().map(|f| f.text)
        };
        let image = |_: &str| None;
        let old = outline_of(&old_files, &read_old, &image);
        let new = outline_of(&new_files, &read_new, &image);
        let same_file = |p: &str| {
            let Some((size, crc)) = sizes.get(p) else {
                return false;
            };
            let path = dir.join(p);
            std::fs::metadata(&path).is_ok_and(|m| m.len() == *size)
                && std::fs::read(&path).is_ok_and(|b| crc32(&b) == *crc)
        };
        Ok(changes(&old, &read_old, &new, &read_new, &same_file))
    }

    /// Runs the full check and, when it passes, packs the mod into `_releases/<folder>/`.
    pub fn release_pack(&self, folder: &str) -> QmResult<ReleaseZip> {
        self.ensure_no_install()?;
        let dir = self.engine_project_dir(folder)?;
        let lint = self.engine_lint(folder)?;
        if !lint.passed {
            let errors: Vec<String> = lint
                .diagnostics
                .iter()
                .filter(|d| d.severity == crate::ops::engine::EngineSeverity::Error)
                .take(3)
                .map(|d| d.message.clone())
                .collect();
            return Err(invalid(format!(
                "The check found problems, so nothing was packed: {}",
                errors.join(" ")
            )));
        }
        // Lint only warns about the id; a release must be one the site's mod list can take.
        let id = read_json(&dir)
            .and_then(|j| j.get("id")?.as_str().map(str::to_string))
            .unwrap_or_default();
        if let Some(problem) = qm_schema::manifest::unlisted_mod_id(&id) {
            return Err(invalid(format!(
                "Nothing was packed. {problem} Change it in mod.json."
            )));
        }
        let out = self.release_dir(folder)?;
        std::fs::create_dir_all(&out).or_kind(ErrorKind::Io)?;
        let (zip, entry) = qm_manager::devtools::package_mod_release(&dir, &out).map_err(|e| {
            QmError::new(ErrorKind::Io, "The mod could not be packed.").with_details(e)
        })?;
        Ok(ReleaseZip {
            name: zip
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or(entry.asset_name),
            size_bytes: entry.size_bytes,
            sha256: entry.sha256,
            version: entry.version,
        })
    }

    /// The folder the zips go to, made when missing, for opening in Explorer.
    pub fn release_folder(&self, folder: &str) -> QmResult<PathBuf> {
        let out = self.release_dir(folder)?;
        std::fs::create_dir_all(&out).or_kind(ErrorKind::Io)?;
        Ok(out)
    }
}

/// The checksum a zip keeps of a file.
fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut bit = 0;
            while bit < 8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
                bit += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(!0u32, |crc, b| {
        (crc >> 8) ^ TABLE[((crc ^ u32::from(*b)) & 0xFF) as usize]
    })
}

fn is_text(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    [".toml", ".json", ".lua", ".txt"]
        .iter()
        .any(|e| p.ends_with(e))
}

fn changes(
    old: &EngineOutline,
    read_old: &dyn Fn(&str) -> Option<String>,
    new: &EngineOutline,
    read_new: &dyn Fn(&str) -> Option<String>,
    same_file: &dyn Fn(&str) -> bool,
) -> Vec<ReleaseChange> {
    let was = Values::of(old, read_old);
    let is = Values::of(new, read_new);
    let mut out = Vec::new();
    // Files that can't be read now would show all they hold as gone.
    let unread = |t: &EngineThing| old.unread.contains(&t.file) || new.unread.contains(&t.file);
    let entry = |t: &EngineThing, how, values| ReleaseChange {
        kind: t.kind,
        id: t.id.clone(),
        name: t.name.clone(),
        how,
        values,
    };
    for (key, t) in &is.things {
        if t.kind == ThingKind::Mod || unread(t) {
            continue;
        }
        let Some(before) = was.things.get(key) else {
            out.push(entry(t, ChangeHow::New, Vec::new()));
            continue;
        };
        if t.key.is_empty() {
            if t.line == 0 && !same_file(&t.file) {
                out.push(entry(t, ChangeHow::Changed, Vec::new()));
            }
            continue;
        }
        let (a, b) = (was.values(before), is.values(t));
        let keys: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
        let values: Vec<ChangedValue> = keys
            .into_iter()
            .filter(|k| a.get(*k) != b.get(*k))
            .map(|k| ChangedValue {
                key: k.clone(),
                was: a.get(k).cloned().unwrap_or_default(),
                now: b.get(k).cloned().unwrap_or_default(),
            })
            .collect();
        if !values.is_empty() {
            out.push(entry(t, ChangeHow::Changed, values));
        }
    }
    for (key, t) in &was.things {
        if t.kind != ThingKind::Mod && !unread(t) && !is.things.contains_key(key) {
            out.push(entry(t, ChangeHow::Gone, Vec::new()));
        }
    }
    out
}

/// The things of an outline by what they are, with the values written for them.
struct Values<'a> {
    things: BTreeMap<String, &'a EngineThing>,
    docs: HashMap<String, DocumentMut>,
    /// The places of all things: a thing inside another is not a value of that one.
    places: BTreeSet<(String, String)>,
}

impl<'a> Values<'a> {
    fn of(outline: &'a EngineOutline, read: &dyn Fn(&str) -> Option<String>) -> Self {
        let mut things = BTreeMap::new();
        let mut docs = HashMap::new();
        let mut places = BTreeSet::new();
        for t in &outline.things {
            // A thing without an id is known by its place; pictures of one name by their file.
            let id = if t.id.is_empty() || t.key.is_empty() {
                format!("{} {}", t.file, place(&t.key))
            } else {
                t.id.clone()
            };
            things.insert(format!("{:?} {id} {}", t.kind, t.id), t);
            if t.key.is_empty() {
                continue;
            }
            places.insert((t.file.clone(), place(&t.key)));
            if !docs.contains_key(&t.file) {
                if let Some(d) = read(&t.file).and_then(|x| x.parse::<DocumentMut>().ok()) {
                    docs.insert(t.file.clone(), d);
                }
            }
        }
        Values {
            things,
            docs,
            places,
        }
    }

    fn values(&self, t: &EngineThing) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let mut at = self.docs.get(&t.file).map(DocumentMut::as_item);
        for step in &t.key {
            at = at.and_then(|i| match step {
                KeyStep::Key(k) => i.get(k.as_str()),
                KeyStep::Index(n) => i.get(*n as usize),
            });
        }
        if let Some(t2) = at.and_then(Item::as_table_like) {
            self.table(t2, &t.file, &place(&t.key), "", &mut out);
        }
        out
    }

    fn table(
        &self,
        t: &dyn TableLike,
        file: &str,
        at: &str,
        name: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        for (k, item) in t.iter() {
            let here = format!("{at}/{k}");
            if self.places.contains(&(file.to_string(), here.clone()))
                || self
                    .places
                    .contains(&(file.to_string(), format!("{here}/0")))
            {
                continue;
            }
            let name = if name.is_empty() {
                k.to_string()
            } else {
                format!("{name}.{k}")
            };
            if let Some(inner) = item.as_table_like() {
                self.table(inner, file, &here, &name, out);
            } else if let Some(v) = item.as_value() {
                out.insert(name, shown(v));
            } else if let Some(list) = item.as_array_of_tables() {
                for (i, inner) in list.iter().enumerate() {
                    self.table(
                        inner,
                        file,
                        &format!("{here}/{i}"),
                        &format!("{name}.{i}"),
                        out,
                    );
                }
            }
        }
    }
}

fn place(key: &[KeyStep]) -> String {
    key.iter()
        .map(|k| match k {
            KeyStep::Key(k) => format!("/{k}"),
            KeyStep::Index(n) => format!("/{n}"),
        })
        .collect()
}

/// A value as one reads it: a text without its quotes, a list with commas.
fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.value().clone(),
        Value::Integer(n) => n.value().to_string(),
        Value::Float(n) => n.value().to_string(),
        Value::Boolean(b) => b.value().to_string(),
        Value::Array(a) => a.iter().map(shown).collect::<Vec<_>>().join(", "),
        other => other.to_string().trim().to_string(),
    }
}

fn invalid(msg: impl Into<String>) -> QmError {
    QmError::new(ErrorKind::InvalidInput, msg)
}

fn read_json(dir: &Path) -> Option<serde_json::Value> {
    std::fs::read_to_string(dir.join("mod.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
}

/// `Major.Minor.Patch` as numbers; a `-suffix` is not a release version here.
fn parse_version(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    parts.next().is_none().then_some((major, minor, patch))
}

fn next_versions((major, minor, patch): (u32, u32, u32)) -> Vec<String> {
    vec![
        format!("{major}.{minor}.{}", patch + 1),
        format!("{major}.{}.0", minor + 1),
        format!("{}.0.0", major + 1),
    ]
}

/// `owner/repo` from a repository written as a URL or with `.git`.
fn clean_repository(r: &str) -> String {
    r.trim()
        .trim_start_matches("https://")
        .trim_start_matches("github.com/")
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_string()
}

fn is_repository(r: &str) -> bool {
    let mut parts = r.split('/');
    let ok = |p: Option<&str>| {
        p.is_some_and(|s| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

/// `text` with the top-level `"version"` value set, leaving the rest as it is. None when
/// there is no such key.
fn set_json_version(text: &str, version: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let current = value.get("version")?.as_str()?.to_string();
    let quoted = serde_json::to_string(&current).ok()?;
    let mut at = 0;
    while let Some(i) = text[at..].find("\"version\"") {
        let key = at + i;
        let after = &text[key + "\"version\"".len()..];
        let colon = after.find(':')?;
        if !after[..colon].trim().is_empty() {
            at = key + 1;
            continue;
        }
        let rest = &after[colon + 1..];
        let lead = rest.len() - rest.trim_start().len();
        if rest.trim_start().starts_with(&quoted) {
            let start = key + "\"version\"".len() + colon + 1 + lead;
            let replaced = format!(
                "{}{}{}",
                &text[..start],
                serde_json::to_string(version).ok()?,
                &text[start + quoted.len()..]
            );
            // Only a result that reads back with the new version is used.
            let check: serde_json::Value = serde_json::from_str(&replaced).ok()?;
            return (check.get("version")?.as_str()? == version).then_some(replaced);
        }
        at = key + 1;
    }
    None
}

/// The newest `## ` section of a changelog: its heading text and its `- ` lines.
fn top_changelog(path: &Path) -> (Option<String>, Vec<String>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return (None, Vec::new());
    };
    let mut heading = None;
    let mut lines = Vec::new();
    for l in text.lines() {
        if let Some(h) = l.strip_prefix("## ") {
            if heading.is_some() {
                break;
            }
            heading = Some(h.trim().to_string());
        } else if heading.is_some() {
            if let Some(item) = l.trim_start().strip_prefix("- ") {
                lines.push(item.trim().to_string());
            }
        }
    }
    (heading, lines)
}

/// `old` with a `## <version>` section and its lines above the newest section (under the
/// title, when the file has one); a new file gets a title first.
fn add_changelog_section(old: &str, version: &str, lines: &[&str]) -> String {
    let mut section = format!("## {version}\n\n");
    for l in lines {
        section.push_str(&format!("- {l}\n"));
    }
    section.push('\n');
    let old = old.replace("\r\n", "\n");
    if old.trim().is_empty() {
        return format!("# Changelog\n\n{section}");
    }
    match old
        .find("\n## ")
        .map(|i| i + 1)
        .or_else(|| old.starts_with("## ").then_some(0))
    {
        Some(at) => format!("{}{section}{}", &old[..at], &old[at..]),
        None => {
            let mut out = old.trim_end().to_string();
            out.push_str("\n\n");
            out.push_str(&section);
            out
        }
    }
}

fn last_zip(dir: &Path, folder: &str) -> Option<ReleaseZip> {
    let zip = dir.join(format!("{folder}.zip"));
    let bytes = std::fs::read(&zip).ok()?;
    Some(ReleaseZip {
        name: format!("{folder}.zip"),
        size_bytes: bytes.len() as u64,
        sha256: qm_schema::sha256_hex(&bytes),
        version: zip_version(&bytes, folder),
    })
}

/// The version in the zip's `<folder>/mod.json`; empty when it has none.
fn zip_version(bytes: &[u8], folder: &str) -> String {
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return String::new();
    };
    let Ok(mut file) = zip.by_name(&format!("{folder}/mod.json")) else {
        return String::new();
    };
    let mut text = String::new();
    if file.read_to_string(&mut text).is_err() {
        return String::new();
    }
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .and_then(|v| v.get("version")?.as_str().map(str::to_string))
        .unwrap_or_default()
}
