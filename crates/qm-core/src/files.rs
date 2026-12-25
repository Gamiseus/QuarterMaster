//! `QM.Files` (`patch/files_runtime.lua`): the mods in the game, and the folders and files of
//! each, from its folder or its zip. Nothing here writes but a zipped mod's file, unpacked to
//! `Mods/qm/zip_files/` before it is read.
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

use std::collections::{BTreeSet, HashMap};
use std::ffi::c_int;
use std::fs;
use std::path::{Component, Path, PathBuf};

use zip::ZipArchive;

use crate::patch::faction::{lua_path, lua_quote};
use crate::patch::loader::{
    is_plain_relative, unpack_entry, zip_files_dir, zip_mod_root, zip_names, zip_time,
    ZIP_UNPACK_MAX,
};
use crate::patch::plan::{ModGraph, ModMeta};
use crate::sys::{self, LuaState, LuaStateTrait};
use crate::{guard, RUNTIME};

/// The mods in the game, in load order: Lua source, which the runtime reads as `qm.mods`.
pub fn mods_lua(mods: &[ModMeta]) -> String {
    let list: Vec<String> = mods
        .iter()
        .map(|m| {
            let needs: Vec<String> = m.requires.iter().map(|id| lua_quote(id)).collect();
            format!(
                "{{id={},name={},version={},needs={{{}}}}}",
                lua_quote(&m.id),
                lua_quote(m.name.as_deref().unwrap_or(&m.id)),
                lua_quote(m.version.as_deref().unwrap_or_default()),
                needs.join(",")
            )
        })
        .collect();
    format!("return {{{}}}", list.join(","))
}

/// The mods in the order they load: as their first patches run (`runs`: the mod of each patch,
/// in order), one without patches before those, and each after the mods it depends on.
pub fn in_load_order<'a>(
    mods: &[ModMeta],
    runs: impl IntoIterator<Item = Option<&'a str>>,
) -> Vec<ModMeta> {
    let mut first: HashMap<String, usize> = HashMap::new();
    for (at, id) in runs.into_iter().enumerate() {
        if let Some(id) = id {
            first.entry(id.to_lowercase()).or_insert(at);
        }
    }
    let mut left: Vec<&ModMeta> = mods.iter().collect();
    left.sort_by_key(|m| first.get(&m.id).copied());
    let graph = ModGraph::build(mods);
    let mut out: Vec<ModMeta> = Vec::new();
    while !left.is_empty() {
        // Mods that need each other are no dependencies of the graph's, so one is always free.
        let free = left
            .iter()
            .position(|m| !left.iter().any(|d| graph.depends_on(&m.id, &d.id)))
            .unwrap_or(0);
        out.push(left.remove(free).clone());
    }
    out
}

/// What has been read of the mods' zips. Kept with the loaded mods, so a reload starts over.
#[derive(Default)]
pub struct Files {
    zips: HashMap<String, Zip>,
}

struct Zip {
    /// Each entry's path from the mod's folder, and its name in the zip.
    entries: Vec<(String, String)>,
    /// What may still be unpacked in this run.
    budget: u64,
    unpacked: HashMap<String, PathBuf>,
}

/// `path` with `/` between its parts, or why it is refused.
fn plain(path: &str) -> Result<String, String> {
    let path = path.replace('\\', "/");
    if !is_plain_relative(&path) || path.contains('\0') {
        return Err("a path starts in the mod's folder and has no drive, \".\" or \"..\"".into());
    }
    let parts: Vec<&str> = Path::new(&path)
        .components()
        .filter_map(|c| match c {
            Component::Normal(s) => s.to_str(),
            _ => None,
        })
        .collect();
    Ok(parts.join("/"))
}

/// Refuses a path whose real place is outside the mod's folder: a link can't lead out. The
/// mod's folder itself may be a link.
fn inside(base: &Path, path: &Path) -> Result<(), String> {
    match (dunce::canonicalize(base), dunce::canonicalize(path)) {
        (Ok(base), Ok(path)) if path.starts_with(&base) => Ok(()),
        _ => Err("it leads out of the mod's folder".into()),
    }
}

/// Sorted without regard to case.
fn sorted(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut names: Vec<String> = names.into_iter().collect();
    names.sort_by_cached_key(|n| (n.to_lowercase(), n.clone()));
    names
}

/// The names in a folder on disk, folders with `/` at the end.
fn folder_names(base: &Path, folder: &str) -> Result<Vec<String>, String> {
    let dir = base.join(folder);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Ok(Vec::new());
    };
    inside(base, &dir)?;
    Ok(sorted(entries.flatten().filter_map(|e| {
        let mut name = e.file_name().into_string().ok()?;
        if e.path().is_dir() {
            name.push('/');
        }
        Some(name)
    })))
}

impl Zip {
    fn read(zip_file: &Path) -> Self {
        let names = fs::File::open(zip_file)
            .ok()
            .and_then(|f| ZipArchive::new(f).ok())
            .map(|mut zip| zip_names(&mut zip))
            .unwrap_or_default();
        let root = zip_mod_root(&names).unwrap_or_default();
        let entries = names
            .iter()
            .filter_map(|name| {
                let rel = name.strip_prefix(&root)?.replace('\\', "/");
                let plain = !rel.is_empty()
                    && is_plain_relative(&rel)
                    && !rel.chars().any(|c| c.is_control());
                plain.then(|| (rel, name.clone()))
            })
            .collect();
        Self {
            entries,
            budget: ZIP_UNPACK_MAX,
            unpacked: HashMap::new(),
        }
    }

    /// The names in a folder of the zip. As on disk, case doesn't count.
    fn names(&self, folder: &str) -> Vec<String> {
        let folder = if folder.is_empty() {
            String::new()
        } else {
            format!("{}/", folder.to_lowercase())
        };
        let inside: BTreeSet<String> = self
            .entries
            .iter()
            .filter(|(rel, _)| rel.to_lowercase().starts_with(&folder))
            .filter_map(|(rel, _)| {
                // Counted in characters: a lowercase letter may take another number of bytes.
                let rest: String = rel.chars().skip(folder.chars().count()).collect();
                match rest.split_once('/') {
                    Some((dir, _)) => Some(format!("{dir}/")),
                    None => (!rest.is_empty()).then_some(rest),
                }
            })
            .collect();
        sorted(inside)
    }

    /// The file on disk, unpacked when it is first asked for.
    fn file(&mut self, zip_file: &Path, rel: &str) -> Result<Option<PathBuf>, String> {
        let key = rel.to_lowercase();
        if let Some(path) = self.unpacked.get(&key) {
            return Ok(Some(path.clone()));
        }
        let Some((rel, name)) = self
            .entries
            .iter()
            .find(|(r, _)| r == rel)
            .or_else(|| self.entries.iter().find(|(r, _)| r.to_lowercase() == key))
        else {
            return if self.names(rel).is_empty() {
                Ok(None)
            } else {
                Err(NOT_A_FILE.into())
            };
        };
        let path = zip_files_dir(zip_file).join(rel);
        let mut unpack = || -> std::io::Result<()> {
            let mut zip = ZipArchive::new(fs::File::open(zip_file)?)?;
            let entry = zip.by_name(name)?;
            unpack_entry(entry, &path, zip_time(zip_file), &mut self.budget)
        };
        unpack().map_err(|e| format!("it can't be unpacked: {e}"))?;
        self.unpacked.insert(key, path.clone());
        Ok(Some(path))
    }
}

const NOT_A_FILE: &str = "it is not a file";

/// The largest file `read` gives.
const READ_MAX: u64 = 64 * 1024 * 1024;

impl Files {
    fn zip(&mut self, m: &ModMeta) -> &mut Zip {
        self.zips
            .entry(m.id.clone())
            .or_insert_with(|| Zip::read(&m.base))
    }

    /// The names in a folder of the mod `id`, folders with `/` at the end: none when the mod
    /// isn't in the game or has no such folder. An error says why the path is refused.
    pub fn list(
        &mut self,
        mods: &[ModMeta],
        id: &str,
        folder: &str,
    ) -> Result<Vec<String>, String> {
        let folder = plain(folder)?;
        let Some(m) = find(mods, id) else {
            return Ok(Vec::new());
        };
        if m.base.is_file() {
            Ok(self.zip(m).names(&folder))
        } else {
            folder_names(&m.base, &folder)
        }
    }

    /// The full path on disk of a file of the mod `id`, or of its folder when `path` is empty
    /// (none for a zip). `None` when it isn't there. An error says why the path is refused.
    pub fn file(
        &mut self,
        mods: &[ModMeta],
        id: &str,
        path: &str,
    ) -> Result<Option<PathBuf>, String> {
        let rel = plain(path)?;
        let Some(m) = find(mods, id) else {
            return Ok(None);
        };
        if rel.is_empty() {
            return Ok(m.base.is_dir().then(|| m.base.clone()));
        }
        if m.base.is_file() {
            return self.zip(m).file(&m.base, &rel);
        }
        let path = m.base.join(&rel);
        let Ok(meta) = fs::metadata(&path) else {
            return Ok(None);
        };
        if !meta.is_file() {
            return Err(NOT_A_FILE.into());
        }
        inside(&m.base, &path)?;
        Ok(Some(path))
    }

    /// The bytes of a file of the mod `id`. `None` and an error are as `file` has them.
    pub fn read(
        &mut self,
        mods: &[ModMeta],
        id: &str,
        path: &str,
    ) -> Result<Option<Vec<u8>>, String> {
        let Some(path) = self.file(mods, id, path)?.filter(|p| p.is_file()) else {
            return Ok(None);
        };
        if fs::metadata(&path).is_ok_and(|m| m.len() > READ_MAX) {
            return Err("it is larger than 64 MB".into());
        }
        fs::read(&path)
            .map(Some)
            .map_err(|e| format!("it can't be read: {e}"))
    }
}

/// The mod with this id, in any case, among those loaded.
fn find<'a>(mods: &'a [ModMeta], id: &str) -> Option<&'a ModMeta> {
    let id = id.trim().to_lowercase();
    mods.iter().find(|m| m.id == id)
}

/// Hands `answer` to Lua: a string, nothing for `None`, or `false` and why the path is refused.
unsafe fn give(state: *mut LuaState, answer: Result<Option<Vec<u8>>, String>) -> c_int {
    match answer {
        Ok(None) => 0,
        Ok(Some(bytes)) => {
            sys::lua_pushlstring(state, bytes.as_ptr().cast(), bytes.len());
            1
        }
        Err(why) => {
            state.push(false);
            state.push(why);
            2
        }
    }
}

/// `qm.mod_list(id, folder)`: the names in a folder of a mod, one a line; `false` and why when
/// the path is refused.
///
/// # Safety
/// Lua calls it with a valid state.
pub unsafe extern "C" fn mod_list(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let id = sys::opt_lua_string(state, 1).unwrap_or_default();
        let folder = sys::opt_lua_string(state, 2).unwrap_or_default();
        let answer = RUNTIME
            .get()
            .and_then(|qm| qm.with_files(|files, mods| files.list(mods, &id, &folder)))
            .unwrap_or_else(|| Ok(Vec::new()));
        give(
            state,
            answer.map(|names| Some(names.join("\n").into_bytes())),
        )
    })
}

/// `qm.mod_file(id, path)`: the full path on disk of a mod's file, nothing when it isn't there,
/// `false` and why when the path is refused.
///
/// # Safety
/// Lua calls it with a valid state.
pub unsafe extern "C" fn mod_file(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let id = sys::opt_lua_string(state, 1).unwrap_or_default();
        let path = sys::opt_lua_string(state, 2).unwrap_or_default();
        let answer = RUNTIME
            .get()
            .and_then(|qm| qm.with_files(|files, mods| files.file(mods, &id, &path)))
            .unwrap_or(Ok(None));
        give(state, answer.map(|p| p.map(|p| lua_path(&p).into_bytes())))
    })
}

/// `qm.mod_read(id, path)`: the bytes of a mod's file, as `mod_file` answers. Lua's own
/// `io.open` can't open a path with letters outside Windows' code page.
///
/// # Safety
/// Lua calls it with a valid state.
pub unsafe extern "C" fn mod_read(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let id = sys::opt_lua_string(state, 1).unwrap_or_default();
        let path = sys::opt_lua_string(state, 2).unwrap_or_default();
        let answer = RUNTIME
            .get()
            .and_then(|qm| qm.with_files(|files, mods| files.read(mods, &id, &path)))
            .unwrap_or(Ok(None));
        give(state, answer)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_added_later_is_in_the_next_list() {
        let dir = tempfile::tempdir().unwrap();
        let mods = [ModMeta {
            id: "example_mod".into(),
            base: dir.path().into(),
            ..ModMeta::default()
        }];
        let mut files = Files::default();
        fs::write(dir.path().join("a.txt"), "").unwrap();
        assert_eq!(files.list(&mods, "example_mod", "").unwrap(), ["a.txt"]);
        fs::create_dir(dir.path().join("b")).unwrap();
        assert_eq!(
            files.list(&mods, "example_mod", "").unwrap(),
            ["a.txt", "b/"]
        );
    }
}
