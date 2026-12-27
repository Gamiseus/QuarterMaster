//! Plugins of QM Engine: a view of its own for the things QM Engine doesn't know. A mod brings
//! one with `editor/plugin.toml`, or it is a folder by itself with a `plugin.toml`. This part
//! finds them, adds and removes them, remembers which project uses which, and makes the runtime
//! they run in: the game's own LOVE without the game.
use crate::error::{ErrorKind, QmError, QmResult};
use crate::service::Service;
use qm_manager::library::{extract_zip_safely, validate_safe_relative_path};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The version of the interface a plugin is written for.
pub const EDITOR_API: u32 = 1;

/// The folder in the workspace for plugins that belong to no mod.
const FOLDER: &str = "_plugins";

const TEMPLATE_TOML: &str = include_str!("plugin_template/plugin.toml");
const TEMPLATE_MAIN: &str = include_str!("plugin_template/main.lua");

/// A kind of thing a plugin works on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(deny_unknown_fields)]
pub struct PluginKind {
    pub id: String,
    pub name: String,
    /// The files that are such things: a path in the mod, with a star in place of the thing's
    /// name. Two stars and a slash before a file's name find it in every folder; the folder is
    /// the name then.
    pub files: String,
    /// Files that make a folder another kind's: what lies beside one of them is not a thing of this.
    #[serde(default)]
    pub unless: Vec<String>,
    /// New offers one.
    #[serde(default)]
    pub new: bool,
    /// What New says about it.
    #[serde(default)]
    pub about: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PluginFile {
    editor_api: u32,
    name: String,
    main: String,
    /// Unset for a mod's plugin, which has the mod's.
    id: Option<String>,
    version: Option<String>,
    #[serde(default)]
    about: String,
    #[serde(default)]
    kinds: Vec<PluginKind>,
}

/// Where a plugin comes from. When two have the same id, the first of these is used.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PluginFrom {
    /// A mod in the workspace.
    Workspace,
    /// The plugins folder.
    Folder,
    /// A folder somewhere else that was added.
    Linked,
    /// An installed mod.
    Library,
}

/// A plugin that can be turned on for a project.
#[derive(Debug, Clone, Serialize, Deserialize, specta::Type)]
pub struct PluginInfo {
    /// Its own, else the one of the mod it comes with, else its folder's name.
    pub id: String,
    pub name: String,
    pub version: String,
    pub about: String,
    pub from: PluginFrom,
    pub path: String,
    pub kinds: Vec<PluginKind>,
    pub on: bool,
    /// On for every mod.
    pub everywhere: bool,
    /// Why it can't be used.
    pub problem: Option<String>,
}

/// What a plugin is started with.
#[derive(Debug, Clone)]
pub struct PluginStart {
    /// The mod's folder.
    pub own: PathBuf,
    /// Its program, a path in that folder.
    pub main: String,
    /// The open mod.
    pub project: PathBuf,
    pub game: PathBuf,
    pub runtime: PathBuf,
    /// Where it keeps its own settings.
    pub home: PathBuf,
    /// It is told when its files change: not an installed one, whose files don't.
    pub watch: bool,
}

struct Found {
    info: PluginInfo,
    dir: PathBuf,
    main: String,
}

const FILES: [&str; 2] = ["editor/plugin.toml", "plugin.toml"];

fn has_plugin(dir: &Path) -> bool {
    FILES.iter().any(|f| dir.join(f).is_file())
}

fn read(dir: &Path) -> Option<Result<PluginFile, String>> {
    let (file, text) = FILES
        .iter()
        .find_map(|f| Some((f, std::fs::read_to_string(dir.join(f)).ok()?)))?;
    Some(
        toml::from_str::<PluginFile>(&text)
            .map_err(|e| format!("{file}: {}", e.message()))
            .and_then(|p| {
                if p.editor_api != EDITOR_API {
                    return Err(format!(
                        "{file} asks for editor_api {}; this QuarterMaster has {EDITOR_API}.",
                        p.editor_api
                    ));
                }
                let main = validate_safe_relative_path(&p.main)
                    .map_err(|e| format!("{file}: main: {e}"))?;
                if !dir.join(&main).is_file() {
                    return Err(format!("{file}: there is no {}", p.main));
                }
                Ok(p)
            }),
    )
}

/// Small letters, digits and dashes.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// The folder in `dir` that is the plugin: a zip often holds it in a folder of its own.
fn plugin_root(dir: &Path) -> Option<PathBuf> {
    let mut at = dir.to_path_buf();
    for _ in 0..3 {
        if has_plugin(&at) {
            return Some(at);
        }
        let mut folders = std::fs::read_dir(&at)
            .ok()?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir());
        let only = folders.next()?;
        if folders.next().is_some() {
            return None;
        }
        at = only;
    }
    None
}

fn taken(id: &str) -> QmError {
    invalid(format!(
        "There is a plugin '{id}' already. Remove it, or give this one another id in its plugin.toml."
    ))
}

/// The id a plugin gets on its own: its file's, else its folder's name.
fn own_id(dir: &Path) -> String {
    read(dir)
        .and_then(|p| p.ok()?.id.as_deref().map(slug))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| slug(&dir.file_name().unwrap_or_default().to_string_lossy()))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// Where a program's own bytes end: what follows is the game's archive.
fn program_end(exe: &[u8]) -> Option<usize> {
    let u16_at = |i: usize| Some(u16::from_le_bytes(exe.get(i..i + 2)?.try_into().ok()?) as usize);
    let u32_at = |i: usize| Some(u32::from_le_bytes(exe.get(i..i + 4)?.try_into().ok()?) as usize);
    let pe = u32_at(0x3c)?;
    if exe.get(pe..pe + 4)? != b"PE\0\0" {
        return None;
    }
    let first = pe + 24 + u16_at(pe + 20)?;
    let mut end = 0;
    for i in 0..u16_at(pe + 6)? {
        let section = first + i * 40;
        end = end.max(u32_at(section + 20)? + u32_at(section + 16)?);
    }
    (end > 0 && end <= exe.len()).then_some(end)
}

impl Service {
    fn plugins_dir(&self) -> PathBuf {
        self.paths().root_dir.join("plugins")
    }

    /// The workspace's folder for plugins without a mod. It may not be there yet.
    fn plugins_folder(&self) -> QmResult<PathBuf> {
        Ok(self.engine_workspace()?.join(FOLDER))
    }

    /// What `plugins/<name>.json` remembers.
    pub(super) fn plugins_read<T: serde::de::DeserializeOwned + Default>(&self, name: &str) -> T {
        std::fs::read_to_string(self.plugins_dir().join(name))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default()
    }

    pub(super) fn plugins_write<T: Serialize>(&self, name: &str, what: &T) -> QmResult<()> {
        let text = serde_json::to_string_pretty(what).map_err(|e| internal(e.to_string()))?;
        let dir = self.plugins_dir();
        std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(dir.join(name), text))
            .map_err(|e| internal(format!("{}: {e}", dir.display())))
    }

    /// The projects and the plugins that are on for them; `*` stands for every project.
    fn plugins_on(&self) -> BTreeMap<String, BTreeSet<String>> {
        self.plugins_read("on.json")
    }

    /// Every plugin there is.
    fn plugins_found(&self, folder: &str) -> Vec<Found> {
        let mut all = self.plugins_on();
        let on = all.remove(folder).unwrap_or_default();
        let everywhere = all.remove("*").unwrap_or_default();
        // (from, id, name, version, folder)
        type Place = (PluginFrom, Option<String>, String, String, PathBuf);
        let mut places: Vec<Place> = Vec::new();
        for p in self.engine_projects().map_or(Vec::new(), |p| p.projects) {
            if let Ok(dir) = self.engine_project_dir(&p.folder) {
                let version = p.version.unwrap_or_default();
                places.push((PluginFrom::Workspace, p.id, p.name, version, dir));
            }
        }
        let alone = |from: PluginFrom, dir: PathBuf| {
            let name = dir.file_name().unwrap_or_default().to_string_lossy();
            (from, None, name.into_owned(), String::new(), dir)
        };
        let inside = self.plugins_folder().and_then(|d| {
            std::fs::read_dir(d).map_err(|e| QmError::new(ErrorKind::NotFound, e.to_string()))
        });
        for entry in inside.into_iter().flatten().flatten() {
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            if entry.path().is_dir() && !hidden {
                places.push(alone(PluginFrom::Folder, entry.path()));
            }
        }
        for dir in self.plugins_read::<Vec<PathBuf>>("added.json") {
            places.push(alone(PluginFrom::Linked, dir));
        }
        for m in self.paths().list_installed_mods() {
            let from = match m.is_workspace_linked {
                true => PluginFrom::Workspace,
                false => PluginFrom::Library,
            };
            let (id, name, version) = (m.manifest.id, m.manifest.name, m.manifest.version);
            places.push((from, Some(id), name, version, m.install_path));
        }

        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for (from, mod_id, folder_name, mod_version, dir) in places {
            let file = match read(&dir) {
                Some(file) => file,
                // One that was added is still listed when it is gone, to be taken off.
                None if from == PluginFrom::Linked => {
                    Err("There is no plugin in this folder any more.".to_string())
                }
                None => continue,
            };
            let own = file.as_ref().ok();
            let id = mod_id
                .or_else(|| own?.id.as_deref().map(slug))
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| slug(&folder_name));
            if id.is_empty() || !seen.insert(id.clone()) {
                continue;
            }
            let info = PluginInfo {
                on: on.contains(&id) || everywhere.contains(&id),
                everywhere: everywhere.contains(&id),
                id,
                name: own.map_or(folder_name, |p| p.name.clone()),
                version: own.and_then(|p| p.version.clone()).unwrap_or(mod_version),
                about: own.map(|p| p.about.clone()).unwrap_or_default(),
                from,
                path: dir.display().to_string(),
                kinds: own.map(|p| p.kinds.clone()).unwrap_or_default(),
                problem: file.as_ref().err().cloned(),
            };
            out.push(Found {
                info,
                dir,
                main: file.map(|p| p.main).unwrap_or_default(),
            });
        }
        out.sort_by_cached_key(|f| f.info.name.to_lowercase());
        out
    }

    pub fn engine_plugins(&self, folder: &str) -> QmResult<Vec<PluginInfo>> {
        self.engine_project_dir(folder)?;
        Ok(self
            .plugins_found(folder)
            .into_iter()
            .map(|f| f.info)
            .collect())
    }

    /// Turns a plugin on or off, for a project or for every one.
    pub fn engine_plugin_set(
        &self,
        folder: &str,
        id: &str,
        on: bool,
        everywhere: bool,
    ) -> QmResult<Vec<PluginInfo>> {
        self.engine_project_dir(folder)?;
        let mut all = self.plugins_on();
        for key in [folder, "*"] {
            let ids = all.entry(key.to_string()).or_default();
            // Off is off for this project too, and one that is no longer on everywhere stays on here.
            if on && (key == "*") == everywhere {
                ids.insert(id.to_string());
            } else {
                ids.remove(id);
            }
        }
        all.retain(|_, ids| !ids.is_empty());
        self.plugins_write("on.json", &all)?;
        self.engine_plugins(folder)
    }

    /// Adds the plugin in a zip, which is unpacked into the plugins folder, or in a folder, which
    /// stays where it is. Returns its id.
    pub fn engine_plugin_add(&self, folder: &str, path: &str) -> QmResult<String> {
        self.engine_project_dir(folder)?;
        let mut path = PathBuf::from(path);
        let none = || invalid("There is no plugin in it: a plugin has a plugin.toml.".to_string());
        if path.is_file() && path.file_name().is_some_and(|n| n == "plugin.toml") {
            path.pop();
            if path.file_name().is_some_and(|n| n == "editor") {
                path.pop();
            }
        }
        let known = self.plugins_found(folder);
        let dir = if path.is_dir() {
            let dir = plugin_root(&path).ok_or_else(none)?;
            if !known.iter().any(|f| same_folder(&f.dir, &dir)) {
                let id = own_id(&dir);
                if known.iter().any(|f| f.info.id == id) {
                    return Err(taken(&id));
                }
                let mut added = self.plugins_read::<Vec<PathBuf>>("added.json");
                added.push(dir.clone());
                self.plugins_write("added.json", &added)?;
            }
            dir
        } else {
            let into = self.plugins_folder()?;
            let part = into.join(".new");
            let clear = || match std::fs::remove_dir_all(&part) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    log::debug!("{}: {e}", part.display())
                }
                _ => {}
            };
            clear();
            let done = (|| {
                std::fs::create_dir_all(&part).map_err(|e| internal(e.to_string()))?;
                extract_zip_safely(&path, &part).map_err(invalid)?;
                let root = plugin_root(&part).ok_or_else(none)?;
                let file = read(&root).ok_or_else(none)?.map_err(invalid)?;
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let id = file.id.as_deref().map(slug).unwrap_or_else(|| slug(&name));
                let dir = into.join(&id);
                if id.is_empty() || dir.exists() || known.iter().any(|f| f.info.id == id) {
                    return Err(taken(&id));
                }
                std::fs::rename(&root, &dir).map_err(|e| internal(e.to_string()))?;
                Ok(dir)
            })();
            clear();
            done?
        };
        self.plugins_found(folder)
            .into_iter()
            .find(|f| same_folder(&f.dir, &dir))
            .map(|f| f.info.id)
            .ok_or_else(|| {
                invalid("Another plugin with the same id is used in its place.".to_string())
            })
    }

    /// Makes a plugin that works, to start from: in the plugins folder, or in the open mod. Returns
    /// its id.
    pub fn engine_plugin_new(&self, folder: &str, name: &str, in_mod: bool) -> QmResult<String> {
        let project = self.engine_project_dir(folder)?;
        let id = slug(name);
        if id.is_empty() {
            return Err(invalid(
                "Give it a name with letters or digits in it.".to_string(),
            ));
        }
        let (root, at, main) = match in_mod {
            true => (project.clone(), project.join("editor"), "editor/main.lua"),
            false => {
                let dir = self.plugins_folder()?.join(&id);
                (dir.clone(), dir, "main.lua")
            }
        };
        if has_plugin(&root) || at.join("main.lua").exists() {
            return Err(invalid(format!(
                "There is a plugin in {} already.",
                root.display()
            )));
        }
        if !in_mod && self.plugins_found(folder).iter().any(|f| f.info.id == id) {
            return Err(taken(&id));
        }
        let name = name.trim().replace(['"', '\\'], "'");
        let mut toml = TEMPLATE_TOML
            .replace("@NAME@", &name)
            .replace("main = \"main.lua\"", &format!("main = \"{main}\""));
        let of_mod = "id = \"@ID@\"\n";
        toml = match in_mod {
            // the mod's id and version are the plugin's
            true => toml
                .replace(of_mod, "")
                .replace("version = \"0.1.0\"\n", ""),
            false => toml.replace("@ID@", &id),
        };
        std::fs::create_dir_all(&at)
            .and_then(|()| std::fs::write(at.join("plugin.toml"), toml))
            .and_then(|()| std::fs::write(at.join("main.lua"), TEMPLATE_MAIN))
            .map_err(|e| internal(format!("{}: {e}", at.display())))?;
        self.engine_plugin_add(folder, &root.display().to_string())
    }

    /// Takes a plugin off: one from the plugins folder goes to the recycle bin, one from another
    /// folder is forgotten. A mod's plugin goes with its mod.
    pub fn engine_plugin_remove(&self, folder: &str, id: &str) -> QmResult<Vec<PluginInfo>> {
        let found = self.plugin_named(folder, id)?;
        match found.info.from {
            PluginFrom::Folder => crate::recycle::to_recycle_bin(&found.dir).map_err(internal)?,
            PluginFrom::Linked => {
                let mut added = self.plugins_read::<Vec<PathBuf>>("added.json");
                added.retain(|d| *d != found.dir);
                self.plugins_write("added.json", &added)?;
            }
            PluginFrom::Workspace | PluginFrom::Library => {
                return Err(invalid("This plugin comes with a mod.".to_string()));
            }
        }
        let mut all = self.plugins_on();
        all.values_mut().for_each(|ids| {
            ids.remove(id);
        });
        all.retain(|_, ids| !ids.is_empty());
        self.plugins_write("on.json", &all)?;
        self.engine_plugins(folder)
    }

    fn plugin_named(&self, folder: &str, id: &str) -> QmResult<Found> {
        self.plugins_found(folder)
            .into_iter()
            .find(|f| f.info.id == id)
            .ok_or_else(|| QmError::new(ErrorKind::NotFound, format!("There is no plugin '{id}'.")))
    }

    /// The folder of a plugin, or the plugins folder.
    pub fn engine_plugin_folder(&self, folder: &str, id: Option<&str>) -> QmResult<PathBuf> {
        if let Some(id) = id {
            return Ok(self.plugin_named(folder, id)?.dir);
        }
        let dir = self.plugins_folder()?;
        std::fs::create_dir_all(&dir).map_err(|e| internal(format!("{}: {e}", dir.display())))?;
        Ok(dir)
    }

    /// A file of the open mod, for the program Windows opens it with.
    pub fn engine_plugin_file(&self, folder: &str, path: &str) -> QmResult<PathBuf> {
        let (file, shown) = Self::engine_file_path(&self.engine_project_dir(folder)?, path)?;
        let kind = file.extension().and_then(|e| e.to_str()).unwrap_or("");
        // Nothing that would run.
        let safe = ["ogg", "wav", "mp3", "txt", "md"];
        let kind = kind.to_ascii_lowercase();
        let known = |list: &[&str]| list.contains(&kind.as_str());
        let painted = known(&super::painters::PICTURES) || known(&super::painters::DRAWINGS);
        if !file.is_file() || !(known(&safe) || painted) {
            return Err(invalid(format!("'{shown}' can't be opened.")));
        }
        Ok(file)
    }

    /// Writes into `mod.json` that the project needs another mod, unless it does already.
    pub fn engine_plugin_require(&self, folder: &str, id: &str, range: &str) -> QmResult<()> {
        let path = self.engine_project_dir(folder)?.join("mod.json");
        let _held = crate::ops::studio::MOD_JSON.lock();
        let text = std::fs::read_to_string(&path).map_err(|e| invalid(format!("mod.json: {e}")))?;
        let new =
            with_requirement(text.trim_start_matches('\u{feff}'), id, range).map_err(invalid)?;
        if let Some(new) = new {
            std::fs::write(&path, new).map_err(|e| internal(format!("mod.json: {e}")))?;
        }
        Ok(())
    }

    /// What it takes to start a plugin that is on for the project.
    pub fn engine_plugin_start(&self, folder: &str, id: &str) -> QmResult<PluginStart> {
        let project = self.engine_project_dir(folder)?;
        let found = self
            .plugins_found(folder)
            .into_iter()
            .find(|f| f.info.id == id && f.info.on)
            .ok_or_else(|| invalid(format!("The plugin '{id}' is not on for this mod.")))?;
        if let Some(problem) = found.info.problem {
            return Err(invalid(problem));
        }
        let game = self.game_dir()?;
        Ok(PluginStart {
            runtime: self.plugin_runtime(&game)?,
            home: self.plugins_dir().join("home"),
            watch: found.info.from != PluginFrom::Library,
            own: found.dir,
            main: found.main,
            project,
            game,
        })
    }

    /// The game's program without the game's files, made again when the game was updated.
    fn plugin_runtime(&self, game: &Path) -> QmResult<PathBuf> {
        let from = game.join("mnb.exe");
        let failed = |e: String| internal(format!("The plugins' runtime could not be made. {e}"));
        let meta = std::fs::metadata(&from).map_err(|e| failed(e.to_string()))?;
        let stamp = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
        let dir = self.plugins_dir().join("runtime");
        let exe = dir.join(format!("plugin-{}-{stamp}.exe", meta.len()));
        if exe.is_file() {
            return Ok(exe);
        }
        let bytes = std::fs::read(&from).map_err(|e| failed(e.to_string()))?;
        let end = program_end(&bytes).ok_or_else(|| failed("mnb.exe can't be read.".into()))?;
        std::fs::create_dir_all(&dir).map_err(|e| failed(e.to_string()))?;
        for old in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            if let Err(e) = std::fs::remove_file(old.path()) {
                log::debug!("{} stays for now: {e}", old.path().display());
            }
        }
        let part = exe.with_extension("part");
        std::fs::write(&part, &bytes[..end])
            .and_then(|()| std::fs::rename(&part, &exe))
            .map_err(|e| failed(e.to_string()))?;
        Ok(exe)
    }
}

/// The version a range like `>=1.2.0` starts at.
fn least(range: &str) -> Option<Vec<u32>> {
    let version = range.trim().strip_prefix(">=")?.trim();
    version.split('.').map(|n| n.parse().ok()).collect()
}

/// `mod.json` with `id` under `relationships.requires`, from `range` on; `None` when it is there.
/// What else is in the file stays as it is written.
fn with_requirement(text: &str, id: &str, range: &str) -> Result<Option<String>, String> {
    let json: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("mod.json: {e}"))?;
    let relations = json.get("relationships");
    let requires = relations.and_then(|r| r.get("requires"));
    if json.get("id").is_some_and(|x| x == id) {
        return Ok(None);
    }
    if let Some(now) = requires.and_then(|r| r.get(id)) {
        return Ok(now
            .as_str()
            .filter(|now| least(range) > least(now) && least(now).is_some())
            .and_then(|now| {
                let quoted = |v: &str| serde_json::json!(v).to_string();
                let mut at = text.find("\"requires\"")?;
                at += text[at..].find(&quoted(id))?;
                at += text[at..].find(&quoted(now))?;
                let rest = &text[at + quoted(now).len()..];
                Some(format!("{}{}{rest}", &text[..at], quoted(range)))
            }));
    }
    let line = format!("{}: {}", serde_json::json!(id), serde_json::json!(range));
    let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let empty =
        |v: Option<&serde_json::Value>| v.and_then(|v| v.as_object()).is_none_or(|o| o.is_empty());
    // The brace the new line goes behind.
    let after = |key: &str, from: usize| {
        let at = from + text[from..].find(&format!("\"{key}\""))?;
        Some(at + text[at..].find('{')? + 1)
    };
    let (at, new, comma) = match (relations, requires) {
        (Some(_), Some(r)) => (
            after("relationships", 0).and_then(|at| after("requires", at)),
            format!("{end}      {line}"),
            !empty(Some(r)),
        ),
        (Some(r), None) => (
            after("relationships", 0),
            format!("{end}    \"requires\": {{{end}      {line}{end}    }}"),
            !empty(Some(r)),
        ),
        _ => (
            text.find('{').map(|at| at + 1),
            format!("{end}  \"relationships\": {{{end}    \"requires\": {{{end}      {line}{end}    }}{end}  }}"),
            !empty(Some(&json)),
        ),
    };
    let at = at.ok_or("mod.json can't be read.")?;
    let rest = &text[at..];
    let close = if comma { "," } else { "" };
    let gap = if rest.starts_with(['\r', '\n']) {
        ""
    } else {
        end
    };
    let out = format!("{}{new}{close}{gap}{rest}", &text[..at]);
    let back: serde_json::Value =
        serde_json::from_str(&out).map_err(|e| format!("mod.json: {e}"))?;
    match back
        .pointer("/relationships/requires")
        .and_then(|r| r.get(id))
    {
        Some(_) => Ok(Some(out)),
        None => Err("mod.json can't be read.".to_string()),
    }
}

fn invalid(message: String) -> QmError {
    QmError::new(ErrorKind::InvalidInput, message)
}

fn internal(message: String) -> QmError {
    QmError::new(ErrorKind::Internal, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_requirement_is_added_to_any_mod_json() {
        for text in [
            "{ \"id\": \"a\" }",
            "{\n  \"id\": \"a\",\n  \"relationships\": {\n    \"load_after\": [\"b\"]\n  }\n}\n",
            "{\r\n  \"relationships\": {\r\n    \"requires\": {\r\n      \"b\": \">=1\"\r\n    }\r\n  }\r\n}",
        ] {
            let new = with_requirement(text, "c", ">=2").unwrap().unwrap();
            let json: serde_json::Value = serde_json::from_str(&new).unwrap();
            assert_eq!(json["relationships"]["requires"]["c"], ">=2");
            assert_eq!(with_requirement(&new, "c", ">=1.9").unwrap(), None);
            let raised = with_requirement(&new, "c", ">=2.10.0").unwrap().unwrap();
            assert_eq!(raised, new.replace(">=2", ">=2.10.0"));
        }
    }

    #[test]
    fn the_template_is_a_plugin() {
        let dir = std::env::temp_dir().join(format!("qm-plugin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("plugin.toml"), TEMPLATE_TOML).unwrap();
        std::fs::write(dir.join("main.lua"), TEMPLATE_MAIN).unwrap();
        let plugin = read(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(plugin.unwrap().kinds.len(), 1);
    }
}
