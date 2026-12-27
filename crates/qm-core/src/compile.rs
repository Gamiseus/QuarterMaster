//! Compile check for patched Lua files, using the game's own `lua51.dll` (64-bit LuaJIT).
//!
//! The simulation compiles each patched file the way the game will: `luaL_loadbuffer` on a fresh
//! state, which parses and compiles without running anything. The simulation patches the text
//! the DLL prepares (`prepare::prepare_buffer`), so what is compiled here is what the game
//! loads. Nothing here changes what the game runs. `run_chunk` runs a chunk, for tests of
//! QuarterMaster's own Lua (the main.lua footer).
//!
//! Launcher only: nothing on the DLL path calls this module, so it keeps the crate's default
//! lints and carries no deny attributes.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::path::{Path, PathBuf};

use crate::patch::module::ModulePatch;
use crate::patch::origin::{FileTrace, JournalEdit};

type NewState = unsafe extern "C" fn() -> *mut c_void;
type Close = unsafe extern "C" fn(*mut c_void);
type LoadBuffer = unsafe extern "C" fn(*mut c_void, *const c_char, usize, *const c_char) -> c_int;
type ToLString = unsafe extern "C" fn(*mut c_void, c_int, *mut usize) -> *const c_char;
type PCall = unsafe extern "C" fn(*mut c_void, c_int, c_int, c_int) -> c_int;
type OpenLibs = unsafe extern "C" fn(*mut c_void);
type GetTop = unsafe extern "C" fn(*mut c_void) -> c_int;

/// `lua_pcall`'s "all results".
const LUA_MULTRET: c_int = -1;

/// A compile error, with its line in the text that was compiled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompileError {
    pub line: Option<usize>,
    /// LuaJIT's message without the `name:line:` prefix.
    pub message: String,
    /// The line named by "(to close 'x' at line N)", when the message has one.
    pub opened_at: Option<usize>,
}

pub struct LuaCompiler {
    dll: PathBuf,
    new_state: NewState,
    close: Close,
    load_buffer: LoadBuffer,
    to_lstring: ToLString,
    pcall: PCall,
    open_libs: OpenLibs,
    get_top: GetTop,
    // Keeps the library loaded for as long as the function pointers above are used.
    _lib: libloading::Library,
    // The C runtime the game ships beside lua51.dll, loaded first (see `load_runtime`).
    _runtime: Vec<libloading::Library>,
}

// The function pointers are plain C functions and every call uses its own fresh state.
unsafe impl Send for LuaCompiler {}
unsafe impl Sync for LuaCompiler {}

impl std::fmt::Debug for LuaCompiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LuaCompiler")
            .field("dll", &self.dll)
            .finish()
    }
}

impl LuaCompiler {
    /// `lua51.dll` in the game folder, when it is there.
    pub fn find(game_dir: &Path) -> Option<PathBuf> {
        let p = game_dir.join("lua51.dll");
        p.is_file().then_some(p)
    }

    /// Loads the game's `lua51.dll`. Its own dependencies are looked up in System32 only, so
    /// nothing else from the game folder (such as QuarterMaster's `winmm.dll`) is loaded,
    /// except the C runtime the game ships beside it (`load_runtime`).
    pub fn load(dll: &Path) -> Result<Self, String> {
        let runtime = load_runtime(dll);
        let lib = load_library(dll)
            .map_err(|e| format!("could not load {}: {}", dll.display(), error_chain(&e)))?;
        unsafe {
            let sym = |name: &[u8]| -> Result<*const c_void, String> {
                lib.get::<*const c_void>(name).map(|s| *s).map_err(|e| {
                    format!(
                        "{} has no {}: {e}",
                        dll.display(),
                        String::from_utf8_lossy(name)
                    )
                })
            };
            let new_state: NewState = std::mem::transmute(sym(b"luaL_newstate\0")?);
            let close: Close = std::mem::transmute(sym(b"lua_close\0")?);
            let load_buffer: LoadBuffer = std::mem::transmute(sym(b"luaL_loadbuffer\0")?);
            let to_lstring: ToLString = std::mem::transmute(sym(b"lua_tolstring\0")?);
            let pcall: PCall = std::mem::transmute(sym(b"lua_pcall\0")?);
            let open_libs: OpenLibs = std::mem::transmute(sym(b"luaL_openlibs\0")?);
            let get_top: GetTop = std::mem::transmute(sym(b"lua_gettop\0")?);
            Ok(Self {
                dll: dll.to_path_buf(),
                new_state,
                close,
                load_buffer,
                to_lstring,
                pcall,
                open_libs,
                get_top,
                _lib: lib,
                _runtime: runtime,
            })
        }
    }

    pub fn dll(&self) -> &Path {
        &self.dll
    }

    /// Compiles `text` as chunk `name`. Nothing is run.
    pub fn compile(&self, name: &str, text: &str) -> Result<(), CompileError> {
        let chunk = format!("={name}\0");
        unsafe {
            let state = (self.new_state)();
            if state.is_null() {
                return Err(CompileError {
                    line: None,
                    message: "the Lua runtime could not start (out of memory)".into(),
                    opened_at: None,
                });
            }
            let rc = (self.load_buffer)(
                state,
                text.as_ptr().cast(),
                text.len(),
                chunk.as_ptr().cast(),
            );
            let result = if rc == 0 {
                Ok(())
            } else {
                let mut len = 0usize;
                let ptr = (self.to_lstring)(state, -1, &mut len);
                let raw = if ptr.is_null() {
                    format!("error {rc}")
                } else {
                    CStr::from_ptr(ptr).to_string_lossy().into_owned()
                };
                Err(parse_error(name, &raw))
            };
            (self.close)(state);
            result
        }
    }
}

impl LuaCompiler {
    /// Runs `text` as chunk `name` in a fresh state with the standard libraries. Returns the
    /// chunk's first result when it is a string or a number, or the compile or runtime error.
    /// For QuarterMaster's own Lua: its tests, the Vehicles view's turret run, which hands a
    /// mod's turrets in as escaped data literals, and the Maps view's preview, which runs the
    /// game's own cached Lua with a mod's data tables as the loader writes them. Never used
    /// with a mod's own code.
    pub fn run_chunk(&self, name: &str, text: &str) -> Result<Option<String>, String> {
        let chunk = format!("={name}\0");
        unsafe {
            let state = (self.new_state)();
            if state.is_null() {
                return Err("the Lua runtime could not start (out of memory)".into());
            }
            (self.open_libs)(state);
            let mut rc = (self.load_buffer)(
                state,
                text.as_ptr().cast(),
                text.len(),
                chunk.as_ptr().cast(),
            );
            if rc == 0 {
                rc = (self.pcall)(state, 0, LUA_MULTRET, 0);
            }
            // On success the results start at 1; on error the message is on top.
            let first = if (self.get_top)(state) >= 1 {
                self.string_at(state, if rc == 0 { 1 } else { -1 })
            } else {
                None
            };
            (self.close)(state);
            if rc == 0 {
                Ok(first)
            } else {
                Err(first.unwrap_or_else(|| format!("error {rc}")))
            }
        }
    }

    /// The value at stack `index` as a string, when it is a string or a number.
    unsafe fn string_at(&self, state: *mut c_void, index: c_int) -> Option<String> {
        let mut len = 0usize;
        let ptr = (self.to_lstring)(state, index, &mut len);
        if ptr.is_null() {
            return None;
        }
        let bytes = std::slice::from_raw_parts(ptr.cast::<u8>(), len);
        Some(String::from_utf8_lossy(bytes).into_owned())
    }
}

#[cfg(windows)]
fn load_library(dll: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};
    unsafe { Library::load_with_flags(dll, LOAD_LIBRARY_SEARCH_SYSTEM32).map(Into::into) }
}

#[cfg(not(windows))]
fn load_library(dll: &Path) -> Result<libloading::Library, libloading::Error> {
    unsafe { libloading::Library::new(dll) }
}

/// The game's `lua51.dll` needs the Visual C++ 2013 runtime (`msvcr120.dll`), which the game
/// ships in its own folder; System32 has it only where that redistributable is installed.
/// Loading the game's copy by its full path first lets `lua51.dll` bind to it by name, while
/// everything else still comes from System32. A runtime that does not load is left out: the
/// load of `lua51.dll` then reports what is missing.
#[cfg(windows)]
fn load_runtime(dll: &Path) -> Vec<libloading::Library> {
    let Some(dir) = dll.parent() else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            name.ends_with(".dll") && (name.starts_with("msvcr") || name.starts_with("vcruntime"))
        })
        .collect();
    found.sort();
    found.iter().filter_map(|p| load_library(p).ok()).collect()
}

#[cfg(not(windows))]
fn load_runtime(_dll: &Path) -> Vec<libloading::Library> {
    Vec::new()
}

/// An error with its causes, so a failed load names the system's reason.
fn error_chain(e: &dyn std::error::Error) -> String {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(s) = source {
        text.push_str(": ");
        text.push_str(&s.to_string());
        source = s.source();
    }
    text
}

/// LuaJIT's `LUA_IDSIZE`: a `=name` chunk shows at most this many bytes, less one.
const LUA_IDSIZE: usize = 60;

/// Splits `name:12: msg` into line 12 and `msg`, and finds "at line N" in the message.
/// LuaJIT cuts a long chunk name to `LUA_IDSIZE - 1` bytes in its messages.
fn parse_error(name: &str, raw: &str) -> CompileError {
    let shown = name
        .as_bytes()
        .get(..LUA_IDSIZE - 1)
        .unwrap_or(name.as_bytes());
    let shown = String::from_utf8_lossy(shown);
    let rest = raw
        .strip_prefix(shown.as_ref())
        .and_then(|r| r.strip_prefix(':'));
    let (line, message) = match rest.and_then(|r| r.split_once(':')) {
        Some((n, msg)) if n.chars().all(|c| c.is_ascii_digit()) && !n.is_empty() => {
            (n.parse().ok(), msg.trim().to_string())
        }
        _ => (None, raw.trim().to_string()),
    };
    let opened_at = message.find("at line ").and_then(|i| {
        let digits: String = message[i + 8..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse().ok()
    });
    CompileError {
        line,
        message,
        opened_at,
    }
}

/// A compile error in a patched file, mapped back to the file and its patches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCompileError {
    /// 1-based line in the patched file; `None` when the error is in QuarterMaster's own
    /// wrapper (usually: the file ends inside an unclosed block).
    pub line: Option<usize>,
    pub opened_at: Option<usize>,
    pub message: String,
    /// The first patch (record index) after which the file stops compiling.
    pub breaking_record: Option<usize>,
    /// The patch that wrote the error line, when a patch did.
    pub line_record: Option<usize>,
}

/// Compiles the traced file as the game would. `original` is the prepared text the trace
/// starts from and `trace.text` is what the game loads. `to_file` maps a 1-based line of that
/// text to the file's line, `None` for QuarterMaster's own lines. `Ok(None)` when it compiles;
/// `Err` when even the game's own file does not (nothing to report about patches then).
pub fn check_file(
    compiler: &LuaCompiler,
    target: &str,
    original: &str,
    trace: &FileTrace,
    to_file: &dyn Fn(usize) -> Option<usize>,
) -> Result<Option<FileCompileError>, CompileError> {
    let Err(err) = compiler.compile(target, &trace.text) else {
        return Ok(None);
    };
    compiler.compile(target, original)?;
    let total = trace.lines.len();
    let shown = |l: usize| Some(l).filter(|&n| n >= 1 && n <= total && to_file(n).is_some());
    let (game_line, game_opened) = (err.line.and_then(shown), err.opened_at.and_then(shown));
    let line_record = game_line
        .or(game_opened)
        .and_then(|n| trace.lines.get(n - 1))
        .and_then(|o| o.edit())
        .and_then(|e| trace.edits.get(e))
        .map(|e| e.record);
    Ok(Some(FileCompileError {
        line: game_line.and_then(to_file),
        opened_at: game_opened.and_then(to_file),
        message: err.message,
        breaking_record: breaking_record(compiler, target, original, &trace.edits),
        line_record,
    }))
}

/// Compiles a mod module as the game loads it: its own text, unpatched, under its chunk name
/// `=[qm <name> "<source>"]` (D44, §6.2). The error line is the module file's own line.
pub fn check_module(compiler: &LuaCompiler, module: &ModulePatch) -> Result<(), CompileError> {
    let chunk = module.chunk_name();
    let name = chunk.strip_prefix('=').unwrap_or(&chunk);
    compiler.compile(name, &module.content)
}

/// Replays the journal one patch at a time and returns the first patch after which the file
/// no longer compiles.
fn breaking_record(
    compiler: &LuaCompiler,
    target: &str,
    original: &str,
    edits: &[JournalEdit],
) -> Option<usize> {
    let mut text = original.to_string();
    let mut i = 0;
    while i < edits.len() {
        let record = edits[i].record;
        while i < edits.len() && edits[i].record == record {
            let e = &edits[i];
            let start = e.start.min(text.len());
            let end = (start + e.removed).min(text.len());
            text.replace_range(start..end, &e.inserted);
            i += 1;
        }
        if compiler.compile(target, &text).is_err() {
            return Some(record);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handshake::LaunchConfig;
    use crate::patch::origin::trace;
    use crate::prepare::{prepare_buffer, FileView};

    fn compiler() -> Option<LuaCompiler> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        [qm_schema::dev_game!(), root.join("../../game")]
            .iter()
            .find_map(|d| LuaCompiler::find(d))
            .and_then(|p| LuaCompiler::load(&p).ok())
    }

    #[test]
    fn compiles_with_the_games_luajit() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        assert!(c.compile("ok.lua", "local x = 1\nreturn x\n").is_ok());
        let e = c
            .compile("bad.lua", "local x = 1\nif x then\n")
            .unwrap_err();
        assert_eq!(e.line, Some(3));
        assert_eq!(e.opened_at, Some(2));
    }

    #[test]
    fn finds_the_breaking_patch_and_maps_main_lua_lines() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let src = "function a()\n  return 1\nend\n";
        // The simulation compiles the prepared main.lua: QuarterMaster's prefix comes first.
        let prepared = prepare_buffer("main.lua", src, &LaunchConfig::default());
        let at = prepared.text.find(src).expect("the vanilla part");
        let edit = |record: usize, start: usize, removed: usize, inserted: &str| JournalEdit {
            patch_id: format!("p{record}"),
            patch_name: format!("p{record}"),
            mod_id: format!("m{record}"),
            record,
            start: at + start,
            removed,
            inserted: inserted.into(),
            site: 0,
            block: crate::patch::linemap::NO_BLOCK,
        };
        // Record 0 adds a harmless line; record 1 opens an `if` that is never closed.
        let t = trace(
            &prepared.text,
            vec![
                edit(0, 12, 0, "  local y = 2\n"),
                edit(1, 26, 0, "  if y then\n"),
            ],
        );
        let view = FileView::new(&t, &prepared);
        let to_file = |n: usize| view.line(n);
        let err = check_file(&c, "main.lua", &prepared.text, &t, &to_file)
            .unwrap()
            .expect("does not compile");
        assert_eq!(err.breaking_record, Some(1));
        assert_eq!(
            err.opened_at,
            Some(1),
            "file numbering, not the prepared text's"
        );
        let ok = trace(&prepared.text, vec![edit(0, 12, 0, "  local y = 2\n")]);
        let view = FileView::new(&ok, &prepared);
        let to_file = |n: usize| view.line(n);
        assert_eq!(
            check_file(&c, "main.lua", &prepared.text, &ok, &to_file).unwrap(),
            None
        );
    }

    #[test]
    fn the_prepared_main_lua_with_the_footer_compiles() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let src = "local x = 1\nfunction love.load()\nend\nfunction love.quit()\nend\n";
        let prepared = prepare_buffer("main.lua", src, &LaunchConfig::default());
        assert!(prepared.text.ends_with(crate::QM_RUNTIME_FOOTER_PAYLOAD));
        assert_eq!(c.compile("main.lua", &prepared.text), Ok(()));
    }

    /// QM.Sounds in Lua: the game's sounds found and listed as loaded, a set's numbers left
    /// out of a line, one number replaced without its tens (contact1, not contact11), the
    /// winners noted for the launcher, a sound pointed at a line after the game has loaded,
    /// and a line or a game sound played.
    #[test]
    fn qm_sounds_finds_replaces_and_plays() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.wav");
        std::fs::write(&a, b"AAAA").unwrap();
        let chunk = format!(
            r#"
package.loaded.qm = {{}}
local Src = {{}}
Src.__index = Src
function Src:getVolume() return self.vol end
function Src:setVolume(v) self.vol = v end
function Src:isLooping() return self.loop end
function Src:setLooping(l) self.loop = l end
function Src:isPlaying() return self.playing == true end
function Src:play() self.playing = true end
function Src:stop() self.playing = false end
function Src:clone() return setmetatable({{ from = self.from, mode = self.mode, vol = self.vol, loop = self.loop }}, Src) end
love = {{ graphics = {{}}, filesystem = {{ newFileData = function(bytes, name) return {{ bytes = bytes, name = name }} end }},
  sound = {{ newSoundData = function() return {{ silent = true }} end }},
  audio = {{ newSource = function(x, mode) return setmetatable({{ from = x, mode = mode, vol = 1, loop = false }}, Src) end }} }}
{prelude}
local said = {{}}
QM.Log = {{ warn = function(_, text) said[#said + 1] = text end }}
for i = 1, 12 do _G["contact" .. i] = love.audio.newSource("sounds/vo/allied/contact" .. i .. ".wav", "stream") end
for i = 1, 3 do _G["crate" .. i] = love.audio.newSource("sounds/vo/allied/crateJoke" .. i .. ".wav", "static") end
newGuy = love.audio.newSource("sounds/vo/allied/bestOfUs.wav", "stream")
rainSound = love.audio.newSource("sounds/rainSound.mp3", "stream")
local S = QM.Sounds
local f = S.find("contact")
assert(f and f.set and f.count == 12 and f.slot == "sounds/vo/allied/contact1", "a set found")
local g = S.find("newGuy")
assert(g and not g.set and g.slot == "sounds/vo/allied/bestofus", "a single found by its file")
assert(S.find("noSuch") == nil, "none")
local cat = {{}}
for _, s in ipairs(S.catalogue()) do cat[s.name] = s end
assert(cat.contact and cat.contact.set and cat.contact.count == 12 and cat.rainSound and not cat.rainSound.set and not cat.contact11, "the catalogue groups the sets")
local A = "{a}"
S.line("m:one", {{ files = {{ {{ path = A }} }}, replaces = {{ "contact1" }} }}, "m", "m")
S.line("m:crate", {{ files = {{ {{ path = A }} }}, replaces = {{ "crate" }}, except = {{ "crate2" }} }}, "m", "m")
S.line("m:solo", {{ files = {{ {{ path = A }} }} }}, "m", "m")
S.apply()
assert(contact1.from.bytes == "AAAA", "contact1 replaced")
assert(contact11.from == "sounds/vo/allied/contact11.wav", "and not contact11")
assert(crate1.from.bytes == "AAAA" and crate3.from.bytes == "AAAA", "a set's other numbers replaced")
assert(crate2.from == "sounds/vo/allied/crateJoke2.wav", "the number left out keeps the game's")
local winners = __qm_asset_winner_text()
assert(winners:find("sounds/vo/allied/contact1\tm", 1, true) and winners:find("sounds/vo/allied/cratejoke3\tm", 1, true), "winners: " .. winners)
assert(not winners:find("cratejoke2", 1, true), "none for a number left out")
assert(S.replace("rainSound", "m:solo") and rainSound.from.bytes == "AAAA", "a game sound pointed at a line after loading")
local p = S.play("m:solo", 0.3)
assert(p and p.playing and p.from.bytes == "AAAA" and p.vol == 0.3, "a line played")
local q = S.play("contact")
assert(q and q.playing and q ~= contact2, "a set played: a copy of one of its numbers")
assert(S.play("noSuch") == nil and said[#said]:find("no line or game sound noSuch", 1, true), "an unknown name warned")
return "ok"
"#,
            prelude = crate::patch::loader::STEAM_SAFETY_PAYLOAD,
            a = a.to_string_lossy().replace('\\', "/"),
        );
        assert_eq!(c.run_chunk("qm_sounds", &chunk), Ok(Some("ok".into())));
    }

    /// Declared save content (Phase E D87): a weapon of a mod that is not loaded becomes the
    /// base weapon its mod.json names (or the K98 when that is no game weapon); a weapon of
    /// a loaded mod stays, and so does one no mod declared while the game has its art; a
    /// soldier's weapon with no art (the game would stop drawing it) becomes the K98, a game
    /// weapon with none (scopedG43) and a base with none too.
    #[test]
    fn a_weapon_of_a_mod_that_is_off_becomes_its_declared_base() {
        use crate::handshake::{LaunchConfig, SaveContent};
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let content = |pairs: &[(&str, &str)]| {
            SaveContent {
                weapons: pairs
                    .iter()
                    .map(|(t, b)| (t.to_string(), b.to_string()))
                    .collect(),
            }
            .into()
        };
        let cfg = LaunchConfig {
            save_content: [
                (
                    "gone_mod".to_string(),
                    content(&[
                        ("example_rifle", "g43"),
                        ("odd_gun", "not_a_weapon"),
                        ("scoped_gun", "scopedG43"),
                    ]),
                ),
                ("here_mod".to_string(), content(&[("loaded_rifle", "k98")])),
            ]
            .into(),
            ..LaunchConfig::default()
        };
        let info = cfg.save_info_lua(&|id| id == "here_mod");
        assert!(
            info.contains("weapons={") && info.contains("loaded_weapons={"),
            "{info}"
        );
        // With every mod loaded nothing is passed as gone.
        assert!(cfg
            .save_info_lua(&|_| true)
            .starts_with("return {loaded_weapons={"));
        let chunk = format!(
            r#"
package.loaded.qm = {{ save_info = [=====[{info}]=====] }}
{prelude}
weaponCreator = function(t, tag) t.tag = tag; t.rebuilt = true end
updateProfile = function(p) end
top_unknown_rifle = {{ type = "image" }}
top_k98, top_g43 = {{ type = "image" }}, {{ type = "image" }}
local gun = function(tag) return {{ tag = tag, maxAmmo = 5, magSprite = 1 }} end
player = {{
  unlock = {{ rifle = {{ "k98", "example_rifle", "loaded_rifle", "unknown_rifle", "odd_gun", "artless_gun" }} }},
  squad = {{ gun("example_rifle"), gun("loaded_rifle"), gun("unknown_rifle"), gun("odd_gun"), gun("artless_gun"),
    gun("scoped_gun"), gun("scopedG43"), gun("g43") }},
}}
player.squad[1].primarySwap = "example_rifle"
player.squad[2].primarySwap = "loaded_rifle"
updateProfile(player)
local s = player.squad
assert(s[1].tag == "g43" and s[1].rebuilt, "a declared weapon of a mod that is off")
assert(s[1].primarySwap == "g43")
assert(s[2].tag == "loaded_rifle" and not s[2].rebuilt and s[2].primarySwap == "loaded_rifle", "a loaded mod's weapon")
assert(s[3].tag == "unknown_rifle" and not s[3].rebuilt, "a weapon no mod declared, with its art")
assert(s[4].tag == "k98" and s[4].rebuilt, "a base that is no game weapon falls back to the K98")
assert(s[5].tag == "k98" and s[5].rebuilt, "a weapon with no art becomes the K98")
assert(s[6].tag == "k98" and s[6].rebuilt, "a base the game has no art for (scopedG43) falls back to the K98")
assert(s[7].tag == "k98" and s[7].rebuilt, "a game weapon with no art in a save becomes the K98")
assert(s[8].tag == "g43" and not s[8].rebuilt, "a game weapon with its art stays")
-- An unlock is built when it is used, so an artless tag there is left to the game's builder.
assert(table.concat(player.unlock.rifle, ",") == "k98,g43,loaded_rifle,unknown_rifle,k98,artless_gun", table.concat(player.unlock.rifle, ","))
assert(player.qmFactionWeaponBases == nil)
return "ok"
"#,
            prelude = crate::patch::loader::STEAM_SAFETY_PAYLOAD
        );
        assert_eq!(c.run_chunk("save_content", &chunk), Ok(Some("ok".into())));
    }

    /// Mods load: nothing reaches the player's Steam stats, achievements or leaderboards,
    /// including the calls the game itself never makes (`resetAllStats`).
    #[test]
    fn the_prelude_blocks_every_steam_stat_write() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let stubs = r#"
love = { audio = {}, graphics = {}, filesystem = {}, window = {} }
love.audio.newSource = function(a) return { from = a } end
love.graphics.newImage = function(a) return { from = a } end
local reached = {}
local function real(name) return function() reached[#reached + 1] = name; return true end end
Steam = { userStats = {}, apps = {} }
for _, n in ipairs({ "uploadLeaderboardScore", "findLeaderboard", "findOrCreateLeaderboard",
  "setAchievement", "clearAchievement", "setStatInt", "setStatFloat", "storeStats",
  "resetAllStats" }) do
  Steam.userStats[n] = real(n)
end
function __test_reached() return reached end
"#;
        let game = r#"
local answers = {}
Steam.userStats.resetAllStats(true)
Steam.userStats.setAchievement("ACH")
Steam.userStats.setStatInt("kills", 1)
Steam.userStats.storeStats()
Steam.userStats.findOrCreateLeaderboard("board", 1, 1, function(r) answers[#answers + 1] = r.leaderboardFound end)
Steam.userStats.uploadLeaderboardScore(1, 1, 5, nil, function(r) answers[#answers + 1] = r.success end)
local reached = __test_reached()
assert(#reached == 0, "reached Steam: " .. table.concat(reached, ", "))
assert(answers[1] == false and answers[2] == false, "callbacks say no")
return "ok"
"#;
        let chunk = format!(
            "{stubs}\n{}\n{game}",
            crate::patch::loader::STEAM_SAFETY_PAYLOAD
        );
        assert_eq!(
            c.run_chunk("prelude_steam_writes", &chunk),
            Ok(Some("ok".into()))
        );
    }

    /// A stub `love.filesystem` over a real folder. As in LÖVE, loading a file that does not
    /// compile raises an error instead of returning one.
    fn save_folder_stubs(root: &str) -> String {
        format!(
            r#"
local DIR = "{root}"
local function path(name) return DIR .. "/" .. name end
local function slurp(name)
  local f = io.open(path(name), "rb")
  if not f then return nil end
  local s = f:read("*a")
  f:close()
  return s
end
local function put(name, text)
  local f = assert(io.open(path(name), "wb"))
  f:write(text)
  f:close()
  return true
end
love = {{ filesystem = {{
  getSaveDirectory = function() return DIR end,
  getInfo = function(name) return slurp(name) and {{ type = "file" }} or nil end,
  read = function(name, size)
    local s = slurp(name)
    if s and size then s = s:sub(1, size) end
    return s
  end,
  write = put,
  remove = function(name) return os.remove(path(name)) ~= nil end,
  load = function(name)
    local s = slurp(name)
    if not s then return nil, "Could not open file " .. name end
    local chunk, err = loadstring(s, name)
    if not chunk then error("Syntax error: " .. err .. "\n", 0) end
    return chunk
  end,
}} }}
-- As the game's: it takes no argument and fills the global `player`.
function newProfile() player.fresh = true end
player = {{ wave = 7 }}
local printed = {{}}
print = function(s) printed[#printed + 1] = tostring(s) end
"#
        )
    }

    /// The save guard over a real folder.
    #[test]
    fn the_save_guard_survives_damaged_saves_and_keeps_the_previous_copy() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_string_lossy().replace('\\', "/");
        let stubs = save_folder_stubs(&root);
        let checks = r#"
local fs = love.filesystem
local function save(n) return "local _={}\nreturn {wave=" .. n .. "}" end
local zeros = string.rep("\0", 4096)
local function has(text)
  for _, line in ipairs(printed) do if line:find(text, 1, true) then return true end end
  return false
end

-- A good save loads as before.
put("saveMNB3.lua", save(1))
assert(fs.load("saveMNB3.lua")().wave == 1)
assert(#printed == 0, "nothing is said about a good save")

-- A missing file and a file that is not a save go to LÖVE untouched.
local chunk, err = fs.load("saveMNB2.lua")
assert(chunk == nil and err:find("Could not open"), tostring(err))
put("other.lua", "this is not lua")
assert(not pcall(fs.load, "other.lua"), "another file's error is the game's to see")

-- Zero bytes where the save should be, and no other copy: a fresh profile, no error.
put("saveMNB2.lua", zeros)
local t = fs.load("saveMNB2.lua")()
assert(t.fresh == true and t.wave == nil)
assert(player.wave == 7 and player.fresh == nil, "the profile in play is left alone")
assert(slurp("saveMNB2.lua") == nil and slurp("saveMNB2.lua.damaged") == zeros, "the damaged file is set aside")
assert(has("saveMNB2.lua could not be loaded") and has("starting it fresh"))
assert(QM.saveGuard.used[1].file == "saveMNB2.lua" and QM.saveGuard.used[1].from == nil)

-- Each write keeps the copy it replaces.
fs.write("saveMNB2.lua", save(2))
assert(slurp("saveMNB2.lua.prev") == nil, "there was nothing to keep the first time")
fs.write("saveMNB2.lua", save(3))
assert(slurp("saveMNB2.lua") == save(3) and slurp("saveMNB2.lua.prev") == save(2))
fs.write("saveMNB2.lua", save(4))
assert(slurp("saveMNB2.lua.prev") == save(3))

-- The write is lost (zero bytes on disk): the previous copy is loaded.
put("saveMNB2.lua", zeros)
assert(fs.load("saveMNB2.lua")().wave == 3)
assert(has("using saveMNB2.lua.prev in its place"))
-- And a damaged file never replaces a good previous copy.
put("saveMNB2.lua", zeros)
fs.write("saveMNB2.lua", save(5))
assert(slurp("saveMNB2.lua.prev") == save(3) and slurp("saveMNB2.lua") == save(5))

-- saveMNB3.lua: the game's own backup first, then the previous copy.
fs.write("saveMNB3.lua", save(10))
assert(slurp("saveMNB3.lua.prev") == save(1))
put("backUp.lua", save(9))
put("saveMNB3.lua", "return {")
assert(fs.load("saveMNB3.lua")().wave == 9)
put("saveMNB3.lua", zeros)
put("backUp.lua", zeros)
assert(fs.load("saveMNB3.lua")().wave == 1, "backUp.lua is damaged too: the previous copy")
assert(slurp("backUp.lua") == zeros, "only the file that was asked for is set aside")

-- A save that compiles but fails when run, or gives no table.
put("saveMNBclassic.lua", "error('boom')")
assert(fs.load("saveMNBclassic.lua")().fresh == true)
put("saveMNBclassic.lua", "return 5")
assert(fs.load("saveMNBclassic.lua")().fresh == true)

-- A write that never reached the disk: only the previous copy is there. The game is told
-- the save exists, and gets the copy.
os.remove(path("saveMNB2.lua"))
assert(slurp("saveMNB2.lua.prev") == save(3))
assert(fs.getInfo("saveMNB2.lua") ~= nil and fs.getInfo("nothing.lua") == nil)
assert(fs.load("saveMNB2.lua")().wave == 3)
assert(has("saveMNB2.lua could not be loaded: the file is missing"))
assert(fs.read("saveMNB2.lua") == save(3) and fs.read("saveMNB2.lua", 5) == "local", "read gives the copy's text")
assert(fs.read("nothing.lua") == nil and fs.read("other.lua") == "this is not lua")

-- Other files are written as before, and get no copy.
fs.write("saveModSettings.lua", "return {}")
fs.write("saveModSettings.lua", "return {a=1}")
assert(slurp("saveModSettings.lua.prev") == nil)

-- A save the game removes (Reset Classic) stays gone: its previous copy goes with it.
fs.write("saveMNB2.lua", save(6))
assert(slurp("saveMNB2.lua.prev") ~= nil)
assert(fs.remove("saveMNB2.lua"))
assert(fs.getInfo("saveMNB2.lua") == nil and slurp("saveMNB2.lua.prev") == nil)
return "ok"
"#;
        let chunk = format!(
            "{stubs}\n{}\n{checks}",
            include_str!("patch/save_guard.lua")
        );
        assert_eq!(c.run_chunk("save_guard", &chunk), Ok(Some("ok".into())));

        // The guard is part of the code every modded game starts with, and the menu code
        // no longer carries its own.
        assert!(crate::patch::loader::STEAM_SAFETY_PAYLOAD.contains("QM.saveGuard"));
        assert!(!crate::patch::menu::MENU_RUNTIME.contains("origFsLoad"));
    }

    /// The game's side of a crash-evidence test: `diag_runtime.lua` with a stub `qm` whose
    /// `crash_line_exprs` gives crash.rs's expressions for the failing line, mods' data, and a
    /// table and `_G` whose metamethods count any call. `GAME` runs under `xpcall` with the
    /// evidence collector as the handler; the chunk returns the evidence and the count.
    fn crash_evidence(
        c: &LuaCompiler,
        game: &str,
        crash_line: &str,
    ) -> (crate::crash::Evidence, String) {
        let exprs = crate::crash::line_exprs(crash_line).join("\n");
        // The stub and diag_runtime.lua are the "startup code": the chunk's first lines.
        let diag = include_str!("patch/diag_runtime.lua");
        let prelude = 7 + diag.matches('\n').count();
        let text = format!(
            r#"local touched = 0
package.preload.qm = function()
  return {{
    prelude_lines = {prelude},
    crash_line_exprs = function(file, line, text) return [=====[{exprs}]=====] end,
  }}
end
{diag}
QM.Things = {{ define = function(id, t) return id end }}
QM.Log.watch_api()
assert(QM.Things.define("x", {{}}) == "x", "a watched function still returns")
assert(loadstring('QM.Things.define("thing", {{ look = {{ "from_code" }} }})', '=[qm ex "ex.lua"]'))()
QM.Data = {{ mods = {{
  example_mod = {{ pools = {{ supply = {{ add = {{ "loot_ok", "bad_name" }}, weights = {{ heavy = 2 }} }} }} }},
  other_mod = {{ strings = {{ k = "loot_ok" }} }},
}} }}
setmetatable(_G, {{ __index = function(t, k) touched = touched + 1 return nil end }})
local guard = setmetatable({{}}, {{
  __index = function() touched = touched + 1 end,
  __tostring = function() touched = touched + 1 return "g" end,
}})
{game}
local ev = ""
local ok = xpcall(RUN, function(m) touched = 0 ev = __qm_crash_evidence(m) return m end)
assert(not ok, "the game code failed")
return ev .. "\n#touched " .. touched
"#,
        );
        let out = c.run_chunk("crashgame", &text).unwrap().unwrap_or_default();
        let (ev, touched) = out.rsplit_once("\n#touched ").unwrap();
        (crate::crash::Evidence::parse(ev), touched.to_string())
    }

    /// On the game's LuaJIT, in a loop hot enough to be compiled: the handler finds the frame
    /// whose line failed (under a C function), reads its locals and upvalues, evaluates the
    /// chains on the line with rawget only, and finds the bad name in a mod's data.
    #[test]
    fn crash_evidence_reads_the_failing_frame_on_the_games_luajit() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let crash_line =
            "    local s = string.rep(_G[items[n].name] and \"x\" or nil, guard and 1)";
        let game = format!(
            r#"
loot_ok = true
items = {{}}
for i = 1, 3000 do items[i] = {{ name = "loot_ok" }} end
items[#items + 1] = {{ name = "bad_name" }}
RUN = function()
  for n = 1, #items do
{crash_line}
  end
end
"#
        );
        let (ev, touched) = crash_evidence(&c, &game, crash_line);
        assert!(!ev.partial, "{ev:?}");
        let crash = ev.frames.iter().find(|f| f.crash).expect("a crash frame");
        assert_eq!(crash.file(), "crashgame");
        assert_eq!(
            ev.frames.first(),
            Some(crash),
            "frames start at the one that failed"
        );
        let val = |e: &str| {
            ev.values
                .iter()
                .find(|v| v.expr == e)
                .map(|v| (v.value_type.as_str(), v.value.as_str()))
        };
        assert_eq!(val("n"), Some(("number", "3001")));
        assert_eq!(val("items[n].name"), Some(("string", "bad_name")));
        assert_eq!(val("_G[items[n].name]"), Some(("nil", "")));
        assert_eq!(
            val("guard"),
            Some(("table", "")),
            "an upvalue, described without its metamethods"
        );
        assert_eq!(touched, "0", "no metamethod ran");
        let hit = ev
            .hits
            .iter()
            .find(|h| h.value == "bad_name")
            .expect("found in the data");
        assert_eq!(hit.mod_id, "example_mod");
        assert_eq!(hit.path, "qm.toml pools.supply.add[2]");
        assert_eq!(crate::crash::missing_names(&ev.values), vec!["bad_name"]);

        // A name a mod's code gave to a QM function: the caller is noted with the function.
        let game = r#"
RUN = function()
  local look = "from_code"
  return _G[look].x
end
"#;
        let (ev, _) = crash_evidence(&c, game, "  return _G[look].x");
        assert!(
            ev.owned.iter().any(|(v, at, api)| v == "from_code"
                && at == "=[qm ex \"ex.lua\"]:1"
                && api == "Things.define"),
            "{:?}",
            ev.owned
        );
    }

    /// The startup code's crash handler reports a crash while main.lua still runs, and the
    /// footer takes over from it: each crash is reported once, on the game's own screen.
    #[test]
    fn the_startup_code_reports_crashes_before_the_footer() {
        let Some(c) = compiler() else {
            eprintln!("lua51.dll not found; skipped");
            return;
        };
        let text = format!(
            r#"local recorded, shown = 0, {{}}
package.preload.qm = function()
  return {{
    prelude_lines = 0,
    record_lua_crash = function(msg, trace, ev) recorded = recorded + 1 return "S" .. recorded end,
    record_clean_exit = function() end,
  }}
end
love = {{ errorhandler = function(msg) shown[#shown + 1] = msg return "game screen" end }}
local game_handler = love.errorhandler
{diag}
assert(love.errorhandler ~= game_handler and love.errhand == love.errorhandler, "installed at once")
assert(love.errorhandler("x.lua:1: early") == "game screen")
assert(recorded == 1 and shown[1]:find("x.lua:1: early\n\n[QuarterMaster Crash Attribution]\nS1", 1, true), shown[1])
love.load = function() end
{footer}
love.load()
assert(love.errorhandler("x.lua:2: later") == "game screen")
assert(recorded == 2, "reported once, by the footer: " .. recorded)
assert(#shown == 2 and shown[2]:find("[QuarterMaster Crash Attribution]\nS2", 1, true) and not shown[2]:find("S1", 1, true), shown[2])
return "ok"
"#,
            diag = include_str!("patch/diag_runtime.lua"),
            footer = crate::QM_RUNTIME_FOOTER_PAYLOAD,
        );
        assert_eq!(c.run_chunk("early", &text), Ok(Some("ok".into())));
    }
}
