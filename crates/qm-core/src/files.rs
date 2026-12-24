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

/// What has been read of the mods' folders and zips. Kept with the loaded mods, so a reload
/// starts over.
#[derive(Default)]
pub struct Files {
    /// By mod id and lowercase folder.
    folders: HashMap<(String, String), Vec<String>>,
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
        let key = (m.id.clone(), folder.to_lowercase());
        if let Some(names) = self.folders.get(&key) {
            return Ok(names.clone());
        }
        let names = if m.base.is_file() {
            self.zip(m).names(&folder)
        } else {
            folder_names(&m.base, &folder)?
        };
        self.folders.insert(key, names.clone());
        Ok(names)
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
    use std::io::Write as _;
    use tempfile::TempDir;
    use zip::write::SimpleFileOptions;

    fn meta(id: &str, base: PathBuf) -> ModMeta {
        ModMeta {
            id: id.into(),
            base,
            ..ModMeta::default()
        }
    }

    fn put(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn make_zip(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
        for (name, text) in files {
            zip.start_file(*name, SimpleFileOptions::default()).unwrap();
            zip.write_all(text.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn text(path: Result<Option<PathBuf>, String>) -> String {
        fs::read_to_string(path.unwrap().unwrap()).unwrap()
    }

    #[test]
    fn a_folder_is_listed_and_its_files_found() {
        let temp = TempDir::new().unwrap();
        let base = temp.path().join("Example");
        put(&base.join("packs/b.txt"), "b");
        put(&base.join("packs/A.txt"), "a");
        put(&base.join("packs/more/c.txt"), "c");
        put(&base.join("packs/größe 技.txt"), "wide");
        let mods = [meta("example_mod", base.clone())];
        let mut files = Files::default();

        assert_eq!(files.list(&mods, "example_mod", "").unwrap(), ["packs/"]);
        let names = ["A.txt", "b.txt", "größe 技.txt", "more/"];
        for folder in ["packs", "packs/", "packs\\", "PACKS"] {
            assert_eq!(files.list(&mods, "Example_Mod", folder).unwrap(), names);
        }
        assert!(files.list(&mods, "example_mod", "none").unwrap().is_empty());
        assert!(files
            .list(&mods, "example_mod", "packs/b.txt")
            .unwrap()
            .is_empty());

        assert_eq!(text(files.file(&mods, "example_mod", "packs/b.txt")), "b");
        assert_eq!(
            text(files.file(&mods, "example_mod", "packs\\more\\c.txt")),
            "c"
        );
        assert_eq!(
            text(files.file(&mods, "example_mod", "packs/größe 技.txt")),
            "wide"
        );
        assert_eq!(files.file(&mods, "example_mod", "").unwrap(), Some(base));
        assert_eq!(files.file(&mods, "example_mod", "packs/d.txt"), Ok(None));
        assert_eq!(files.file(&mods, "example_mod", "nul"), Ok(None));
        assert_eq!(
            files.file(&mods, "example_mod", "packs"),
            Err(NOT_A_FILE.into())
        );

        assert_eq!(
            files.read(&mods, "example_mod", "packs/größe 技.txt"),
            Ok(Some(b"wide".to_vec()))
        );
        assert_eq!(files.read(&mods, "example_mod", ""), Ok(None));
        fs::File::create(mods[0].base.join("packs/big.bin"))
            .and_then(|f| f.set_len(READ_MAX + 1))
            .unwrap();
        assert!(files.read(&mods, "example_mod", "packs/big.bin").is_err());

        // Read once a run.
        put(&mods[0].base.join("packs/late.txt"), "");
        assert_eq!(files.list(&mods, "example_mod", "packs").unwrap(), names);
    }

    #[test]
    fn a_zip_is_read_as_its_folder_is() {
        let temp = TempDir::new().unwrap();
        for (stem, top) in [("Flat", ""), ("Nested", "Example-1.0/")] {
            let zip = temp.path().join(format!("{stem}.zip"));
            let named: Vec<(String, &str)> = [
                ("qm.toml", ""),
                ("packs/b.txt", "b"),
                ("packs/A.txt", "a"),
                ("packs/more/c.txt", "c"),
                ("packs/größe 技.txt", "wide"),
            ]
            .map(|(n, t)| (format!("{top}{n}"), t))
            .into();
            let mut entries: Vec<(&str, &str)> =
                named.iter().map(|(n, t)| (n.as_str(), *t)).collect();
            entries.push(("../out.txt", "out"));
            make_zip(&zip, &entries);
            let mods = [meta("example_mod", zip.clone())];
            let mut files = Files::default();

            assert_eq!(
                files.list(&mods, "example_mod", "").unwrap(),
                ["packs/", "qm.toml"]
            );
            assert_eq!(
                files.list(&mods, "example_mod", "Packs").unwrap(),
                ["A.txt", "b.txt", "größe 技.txt", "more/"]
            );
            assert!(files.list(&mods, "example_mod", "none").unwrap().is_empty());
            let b = files.file(&mods, "example_mod", "packs/B.txt");
            assert_eq!(text(b.clone()), "b");
            assert_eq!(
                b.unwrap().unwrap(),
                temp.path()
                    .join("qm/zip_files")
                    .join(stem)
                    .join("packs/b.txt")
            );
            assert_eq!(
                text(files.file(&mods, "example_mod", "packs/größe 技.txt")),
                "wide"
            );
            assert_eq!(files.file(&mods, "example_mod", ""), Ok(None));
            assert_eq!(files.file(&mods, "example_mod", "packs/d.txt"), Ok(None));
            assert_eq!(
                files.file(&mods, "example_mod", "packs"),
                Err(NOT_A_FILE.into())
            );
            assert!(files.file(&mods, "example_mod", "../out.txt").is_err());
        }
        assert!(!temp.path().join("out.txt").exists());
    }

    #[test]
    fn no_path_leads_out_of_the_mod() {
        let temp = TempDir::new().unwrap();
        let base = temp.path().join("Mods/Example");
        put(&base.join("in.txt"), "in");
        put(&temp.path().join("secret/key.txt"), "key");
        let whole = temp.path().join("secret/key.txt");
        let mods = [meta("example_mod", base.clone())];
        let mut files = Files::default();
        for path in [
            "..",
            "../../secret/key.txt",
            "in/../../../secret/key.txt",
            "..\\..\\secret\\key.txt",
            "/secret/key.txt",
            "\\secret",
            "C:",
            "C:key.txt",
            "\\\\server\\share\\key.txt",
            whole.to_str().unwrap(),
        ] {
            assert!(files.file(&mods, "example_mod", path).is_err(), "{path}");
            assert!(files.list(&mods, "example_mod", path).is_err(), "{path}");
        }
        assert_eq!(files.file(&mods, "other_mod", "in.txt"), Ok(None));
        assert!(files.list(&mods, "other_mod", "").unwrap().is_empty());
    }

    /// A junction inside the mod leads nowhere; one the mod's folder itself is does no harm.
    #[cfg(windows)]
    #[test]
    fn a_junction_out_of_the_mod_is_refused() {
        let link = |at: &Path, to: &Path| {
            let made = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J"])
                .args([at, to].map(|p| p.to_str().unwrap().replace('/', "\\")))
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        };
        let temp = TempDir::new().unwrap();
        let root = dunce::canonicalize(temp.path()).unwrap();
        put(&root.join("secret/key.txt"), "key");
        put(&root.join("work/in.txt"), "in");
        link(&root.join("work/way_out"), &root.join("secret"));
        link(&root.join("Example"), &root.join("work"));
        let mods = [meta("example_mod", root.join("Example"))];
        let mut files = Files::default();
        assert_eq!(text(files.file(&mods, "example_mod", "in.txt")), "in");
        assert!(files.file(&mods, "example_mod", "way_out/key.txt").is_err());
        assert!(files.list(&mods, "example_mod", "way_out").is_err());
    }

    #[test]
    fn a_mod_comes_after_those_it_needs_and_as_its_patches_run() {
        let needs = |id: &str, ids: &[&str]| ModMeta {
            requires: ids.iter().map(|s| s.to_string()).collect(),
            load_after: ids.iter().map(|s| s.to_string()).collect(),
            ..meta(id, PathBuf::new())
        };
        let mods = [
            needs("a", &["pack"]),
            needs("b", &[]),
            needs("c", &["a"]),
            needs("pack", &[]),
            needs("x", &["y"]),
            needs("y", &["x"]),
        ];
        let ids = |runs: &[&'static str]| -> Vec<String> {
            in_load_order(&mods, runs.iter().map(|r| Some(*r)))
                .into_iter()
                .map(|m| m.id)
                .collect()
        };
        assert_eq!(ids(&[]), ["b", "pack", "a", "c", "x", "y"]);
        assert_eq!(
            ids(&["c", "b", "a", "b", "y", "x"]),
            ["pack", "b", "a", "c", "y", "x"]
        );
    }

    #[test]
    fn the_mods_are_lua_source() {
        let mods = [
            meta("base_mod", PathBuf::new()),
            ModMeta {
                name: Some("Example \"Mod\"".into()),
                version: Some("1.2.0".into()),
                requires: ["base_mod".to_string()].into(),
                ..meta("example_mod", PathBuf::new())
            },
        ];
        assert_eq!(
            mods_lua(&mods),
            concat!(
                r#"return {{id="base_mod",name="base_mod",version="",needs={}},"#,
                r#"{id="example_mod",name="Example \"Mod\"",version="1.2.0",needs={"base_mod"}}}"#
            )
        );
    }
}
