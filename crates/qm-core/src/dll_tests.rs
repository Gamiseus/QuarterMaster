//! Tests of the DLL entry (`QuarterMaster::load_buffer_guarded`, Phase C D34). The Lua side runs
//! against stub functions and `loadbuffer` records the text it is given, so the tests see
//! exactly what the game would load.
use super::*;
use std::ffi::{c_char, c_void, CString};
use std::sync::Mutex;

use crate::patch::loader::STEAM_SAFETY_PAYLOAD;

const EMPTY: &[u8] = b"\0";

unsafe extern "C" fn s_call(_: *mut LuaState, _: c_int, _: c_int) {}
unsafe extern "C" fn s_pcall(_: *mut LuaState, _: c_int, _: c_int, _: c_int) -> c_int {
    0
}
unsafe extern "C" fn s_field(_: *mut LuaState, _: c_int, _: *const c_char) {}
unsafe extern "C" fn s_gettop(_: *mut LuaState) -> c_int {
    0
}
unsafe extern "C" fn s_index(_: *mut LuaState, _: c_int) {}
unsafe extern "C" fn s_pushcclosure(_: *mut LuaState, _: LuaFunc, _: c_int) {}
unsafe extern "C" fn s_tolstring(_: *mut LuaState, _: c_int, len: *mut usize) -> *const c_char {
    if !len.is_null() {
        *len = 0;
    }
    EMPTY.as_ptr() as _
}
unsafe extern "C" fn s_type(_: *mut LuaState, _: c_int) -> c_int {
    0
}
unsafe extern "C" fn s_pushstring(_: *mut LuaState, _: *const char) {}
unsafe extern "C" fn s_pushlstring(_: *mut LuaState, _: *const c_char, _: usize) {}
unsafe extern "C" fn s_pushnumber(_: *mut LuaState, _: f64) {}
unsafe extern "C" fn s_pushboolean(_: *mut LuaState, _: c_int) {}
unsafe extern "C" fn s_toboolean(_: *mut LuaState, _: c_int) -> c_int {
    0
}
unsafe extern "C" fn s_createtable(_: *mut LuaState, _: c_int, _: c_int) {}
unsafe extern "C" fn s_error(_: *mut LuaState) -> c_int {
    0
}
unsafe extern "C" fn s_register(_: *mut LuaState, _: *const char, _: *const c_void) {}
unsafe extern "C" fn s_checklstring(_: *mut LuaState, _: c_int, len: *mut usize) -> *const char {
    if !len.is_null() {
        *len = 0;
    }
    EMPTY.as_ptr() as _
}

fn stub_lua() {
    let _ = LUA.set(LuaLib {
        lua_call: s_call,
        lua_pcall: s_pcall,
        lua_getfield: s_field,
        lua_setfield: s_field,
        lua_gettop: s_gettop,
        lua_settop: s_index,
        lua_pushvalue: s_index,
        lua_pushcclosure: s_pushcclosure,
        lua_tolstring: s_tolstring,
        lua_type: s_type,
        lua_pushstring: s_pushstring,
        lua_pushlstring: s_pushlstring,
        lua_pushnumber: s_pushnumber,
        lua_pushboolean: s_pushboolean,
        lua_toboolean: s_toboolean,
        lua_settable: s_index,
        lua_createtable: s_createtable,
        lua_error: s_error,
        lual_register: s_register,
        lual_checklstring: s_checklstring,
    });
}

const MOD_TOML: &str = r#"
[manifest]
version = "1.0.0"
priority = 50

[[patches]]
[patches.pattern]
id = "marker_main"
target = "main.lua"
pattern = "local x = 1"
position = "after"
payload = "-- MOD_MARK main"

[[patches]]
[patches.pattern]
id = "marker_conf"
target = "conf.lua"
pattern = "t.window = nil"
position = "after"
payload = "-- MOD_MARK conf"

[[patches]]
[patches.pattern]
id = "marker_external"
target = "external.lua"
pattern = "send()"
position = "after"
payload = "-- MOD_MARK external"

[[patches]]
[patches.pattern]
id = "marker_other"
target = "includes/other.lua"
pattern = "local y = 2"
position = "after"
payload = "-- MOD_MARK other"
"#;

const MAIN: &str = "local x = 1\nfunction love.load()\nend\n";
const CONF: &str = "function love.conf(t)\n  t.identity = nil\n  t.window = nil\nend\n";
const EXTERNAL: &str = "function uploadScoresHelper(handle, scorez)\n  send()\nend\n";
const OTHER: &str = "local y = 2\n";

struct Rig {
    _dir: tempfile::TempDir,
    mods: PathBuf,
    qm: QuarterMaster,
    loaded: Arc<Mutex<Vec<String>>>,
}

fn rig() -> Rig {
    rig_with_plan(None)
}

/// The rig with `Mods/qm/load-order.json` written first. The report starts as init writes it.
fn rig_with_plan(plan: Option<&str>) -> Rig {
    rig_with(MOD_TOML, plan)
}

/// The rig with ModA's qm.toml `toml`.
fn rig_with(toml: &str, plan: Option<&str>) -> Rig {
    stub_lua();
    let dir = tempfile::TempDir::new().unwrap();
    let mods = dir.path().join("Mods");
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    std::fs::create_dir_all(mods.join("ModA")).unwrap();
    std::fs::write(mods.join("ModA").join("qm.toml"), toml).unwrap();
    if let Some(plan) = plan {
        std::fs::write(mods.join("qm").join("load-order.json"), plan).unwrap();
    }
    let table = PatchTable::load(&mods).unwrap();
    assert!(table.load_errors.is_empty());
    let report = report_fields_of(table.prepare().report());
    let (loadbuffer, loaded) = recording_loadbuffer();
    let qm = QuarterMaster {
        mod_dir: table.mod_dir.clone(),
        is_vanilla: false,
        launch_config: LaunchConfig {
            save_identity_override: Some("qm_test".to_string()),
            ..Default::default()
        },
        loadbuffer,
        lua_vars: Arc::new(RwLock::new(table.vars.clone())),
        set_vars: Arc::clone(&table.set_vars),
        runtime: Arc::new(RwLock::new(Runtime::new(table))),
        dump_all: AtomicBool::new(false),
        debug: false,
        dev: false,
        patch_report: Arc::new(RwLock::new(report)),
        debug_by_file: Arc::new(RwLock::new(HashMap::new())),
        degraded: AtomicBool::new(false),
        degraded_notice_shown: AtomicBool::new(false),
        load_errors_shown: AtomicBool::new(false),
        language: None,
    };
    Rig {
        _dir: dir,
        mods,
        qm,
        loaded,
    }
}

/// A `loadbuffer` that records the text the game would load.
fn recording_loadbuffer() -> (&'static LoadBuffer, Arc<Mutex<Vec<String>>>) {
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&loaded);
    let loadbuffer: &'static LoadBuffer = Box::leak(Box::new(
        move |_s: *mut LuaState, ptr: *const u8, len: usize, _n: *const u8, _m: *const u8| {
            let bytes = unsafe { slice::from_raw_parts(ptr, len) };
            sink.lock()
                .unwrap()
                .push(String::from_utf8_lossy(bytes).to_string());
            0
        },
    ));
    (loadbuffer, loaded)
}

/// The rig built the way `QuarterMaster::init` builds the runtime, after `launch` (when
/// given) was written to `Mods/qm/launch-config.json`.
fn rig_from_init(launch: Option<&str>) -> Rig {
    stub_lua();
    let dir = tempfile::TempDir::new().unwrap();
    let mods = dir.path().join("Mods");
    std::fs::create_dir_all(mods.join("qm")).unwrap();
    std::fs::create_dir_all(mods.join("ModA")).unwrap();
    std::fs::write(mods.join("ModA").join("qm.toml"), MOD_TOML).unwrap();
    if let Some(launch) = launch {
        std::fs::write(mods.join("qm").join("launch-config.json"), launch).unwrap();
    }
    let (config, error) = read_launch_config(&mods);
    let (loadbuffer, loaded) = recording_loadbuffer();
    let (qm, panic) = QuarterMaster::start_runtime(
        mods.clone(),
        false,
        config,
        error,
        false,
        false,
        &[],
        loadbuffer,
    );
    assert!(panic.is_none());
    Rig {
        _dir: dir,
        mods,
        qm,
        loaded,
    }
}

fn printed() -> Vec<String> {
    PRINTED.with(|p| p.borrow().clone())
}

impl Rig {
    /// Loads one chunk through the DLL entry: the return code and the text the game got.
    fn load(&self, name: &str, buf: &str) -> (u32, Option<String>) {
        self.load_bytes(name, buf.as_bytes())
    }

    fn load_bytes(&self, name: &str, buf: &[u8]) -> (u32, Option<String>) {
        let cname = CString::new(name).unwrap();
        let before = self.loaded.lock().unwrap().len();
        let code = self.qm.load_buffer_guarded(
            std::ptr::null_mut(),
            buf.as_ptr(),
            buf.len(),
            cname.as_ptr() as *const u8,
            std::ptr::null(),
        );
        let loaded = self.loaded.lock().unwrap();
        assert!(loaded.len() <= before + 1);
        (code, loaded.get(before).cloned())
    }

    fn saved_report(&self) -> PatchReport {
        PatchReport::load_from_mod_dir(&self.qm.mod_dir)
            .unwrap()
            .expect("patch-report.json written")
    }
}

fn panic_in(name: Option<&str>) {
    PANIC_IN.with(|p| *p.borrow_mut() = name.map(str::to_string));
}

fn fallback_panics(on: bool) {
    PANIC_IN_FALLBACK.with(|p| p.set(on));
}

/// Resets the injectors even when an assertion fails (tests share threads).
struct Reset;
impl Drop for Reset {
    fn drop(&mut self) {
        panic_in(None);
        fallback_panics(false);
    }
}

#[test]
fn normal_load_applies_mods_and_builtins() {
    let r = rig();
    let (code, text) = r.load("@main.lua", MAIN);
    assert_eq!(code, 0);
    let text = text.unwrap();
    assert!(text.starts_with(STEAM_SAFETY_PAYLOAD));
    assert!(text.contains("-- MOD_MARK main"));
    assert!(!r.qm.is_degraded());
    let (_, other) = r.load("@includes/other.lua", OTHER);
    assert!(other.unwrap().contains("-- MOD_MARK other"));
}

#[test]
fn forced_panic_on_main_lua_keeps_steam_safety() {
    let _reset = Reset;
    let r = rig();
    panic_in(Some("main.lua"));
    let (code, text) = r.load("@main.lua", MAIN);
    assert_eq!(code, 0);
    let text = text.expect("main.lua was loaded");
    let builtin = prepare::prepare_buffer("@main.lua", MAIN, &r.qm.launch_config).text;
    assert_eq!(text, builtin);
    assert!(text.contains(STEAM_SAFETY_PAYLOAD));
    assert!(text.contains(QM_RUNTIME_FOOTER_PAYLOAD));
    assert!(!text.contains("MOD_MARK"));
    assert!(r.qm.is_degraded());

    let report = r.saved_report();
    let degraded = report.dll_degraded.expect("dll_degraded is written");
    assert!(
        degraded.contains("injected test panic in @main.lua"),
        "{degraded}"
    );
    let crashes = r.mods.join("qm").join("log").join("crashes");
    assert_eq!(std::fs::read_dir(crashes).unwrap().count(), 1);
}

/// D65: a launch-config.json that does not parse runs without mods, never vanilla, and keeps
/// every builtin edit. Its `vanilla_mode` is not honoured.
#[test]
fn a_broken_launch_config_loads_no_mods_and_keeps_the_builtins() {
    PRINTED.with(|p| p.borrow_mut().clear());
    let r = rig_from_init(Some(
        "{\"vanilla_mode\": true, \"save_identity_override\": \"mnb_x\"",
    ));
    assert!(!r.qm.is_vanilla);
    assert!(!r.qm.is_degraded());
    assert_eq!(r.qm.launch_config.save_identity_override, None);
    let error =
        r.qm.patch_report
            .read()
            .unwrap()
            .launch_config_error
            .clone();
    let error = error.expect("the report carries the error");
    assert!(
        error.starts_with("launch-config.json is not valid: "),
        "{error}"
    );
    assert_eq!(
        r.saved_report().launch_config_error.as_deref(),
        Some(error.as_str())
    );
    assert!(r.qm.runtime.read().unwrap().table.patches.is_empty());

    let (code, main) = r.load("@main.lua", MAIN);
    assert_eq!(code, 0);
    let main = main.expect("main.lua loads");
    assert!(main.starts_with(STEAM_SAFETY_PAYLOAD));
    assert!(main.ends_with(QM_RUNTIME_FOOTER_PAYLOAD));
    assert!(!main.contains("MOD_MARK"));

    let (_, external) = r.load("@includes/external.lua", EXTERNAL);
    let external = external.expect("external.lua loads");
    assert!(external.contains("function uploadScoresHelper(handle, scorez) return false end"));
    assert!(!external.contains("MOD_MARK"));

    // The game's default save identity: conf.lua is not changed.
    let (_, conf) = r.load("@conf.lua", CONF);
    assert_eq!(conf.as_deref(), Some(CONF));
    let (_, other) = r.load("@includes/other.lua", OTHER);
    assert_eq!(other.as_deref(), Some(OTHER));

    // Printed once, on the first main.lua load.
    r.load("@main.lua", MAIN);
    let shown: Vec<_> = printed()
        .into_iter()
        .filter(|l| l.contains("launch-config.json is not valid"))
        .collect();
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert!(
        shown[0].starts_with("QuarterMaster loaded no mods: "),
        "{}",
        shown[0]
    );
    assert!(shown[0].contains("default save folder"), "{}", shown[0]);
}

#[test]
fn hard_plan_error_loads_vanilla_with_the_safety_edits() {
    let rig = rig_with_plan(Some("{\"profile_id\": \"p\""));
    assert!(rig.qm.patch_report.read().unwrap().plan_error.is_some());
    let (code, text) = rig.load("@main.lua", MAIN);
    assert_eq!(code, 0);
    let text = text.expect("main.lua loads");
    assert!(text.contains(STEAM_SAFETY_PAYLOAD));
    assert!(!text.contains("MOD_MARK"));
    let (_, other) = rig.load("@includes/other.lua", OTHER);
    assert_eq!(other.as_deref(), Some(OTHER));
    assert!(rig.qm.load_errors_shown.load(Ordering::SeqCst));
}

/// A crash in a module chunk names the mod that owns the module, not the module name (§6.2).
#[test]
fn a_module_crash_names_the_owning_mod() {
    let r = rig();
    let modb = r.mods.join("ModB");
    std::fs::create_dir_all(&modb).unwrap();
    std::fs::write(modb.join("ser.lua"), "return {}\n").unwrap();
    let toml = r#"
[manifest]
version = "1.0.0"
priority = 60

[[patches]]
[patches.module]
id = "modb_ser"
source = "ser.lua"
before = "main.lua"
name = "includes/ser"
"#;
    std::fs::write(modb.join("qm.toml"), toml).unwrap();
    let modc = r.mods.join("ModC");
    std::fs::create_dir_all(&modc).unwrap();
    std::fs::write(modc.join("other_ser.lua"), "return {}\n").unwrap();
    let toml = r#"
[manifest]
version = "1.0.0"
priority = 70

[[patches]]
[patches.module]
id = "modc_ser"
source = "other_ser.lua"
before = "main.lua"
name = "includes/ser"
"#;
    std::fs::write(modc.join("qm.toml"), toml).unwrap();
    r.qm.reload().unwrap();
    assert!(r.qm.runtime.read().unwrap().table.load_errors.is_empty());

    let trace = "stack traceback:\n\t[qm includes/ser \"ser.lua\"]:3: in function 'f'";
    let report =
        r.qm.build_and_save_crash_report("lua_runtime", "attempt to index nil", trace);
    assert_eq!(report.suspected_mod_id.as_deref(), Some("modb"));
    assert_eq!(report.suspected_patch_id.as_deref(), Some("modb_ser"));
    assert_eq!(
        report.suspected_patch_name.as_deref(),
        Some("Module includes/ser (ser.lua)")
    );

    // The source picks between two modules of one name.
    let msg = "[qm includes/ser \"other_ser.lua\"]:1: boom";
    let report = r.qm.build_and_save_crash_report("lua_runtime", msg, "");
    assert_eq!(report.suspected_mod_id.as_deref(), Some("modc"));

    // A module no loaded mod has names no mod.
    let msg = "[qm gone/mod \"x.lua\"]:1: boom";
    let report = r.qm.build_and_save_crash_report("lua_runtime", msg, "");
    assert_eq!(report.suspected_mod_id, None);
    assert_eq!(
        report.suspected_patch_name.as_deref(),
        Some("Module gone/mod (x.lua)")
    );

    // Also while this thread reads the runtime (a crash report from inside a load).
    let _held = r.qm.runtime.read().unwrap();
    let msg = "[qm includes/ser \"ser.lua\"]:1: boom";
    let report = r.qm.build_and_save_crash_report("lua_syntax", msg, msg);
    assert_eq!(report.suspected_mod_id.as_deref(), Some("modb"));
}

/// Crash evidence through the DLL: each frame gets its owner (QuarterMaster's startup code with
/// its file and line, a C function, a mod's patched line, the footer), and the findings name
/// the mod that called QuarterMaster's code that failed.
#[test]
fn crash_evidence_frames_get_their_owners_and_findings() {
    let toml = "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.pattern]\nid = \"moda_boom\"\nname = \"Boom\"\ntarget = \"main.lua\"\npattern = \"local x = 1\"\nposition = \"after\"\npayload = \"boom()\"\n";
    let r = rig_with(toml, None);
    let (code, text) = r.load("@main.lua", MAIN);
    assert_eq!(code, 0);
    let text = text.unwrap();
    let boom = text.lines().position(|l| l.trim() == "boom()").unwrap() + 1;
    let last = text.lines().count();
    let runtime_line = crate::patch::loader::PRELUDE_LINES - 3;
    let ev = format!(
        "F\t1\tLua\t@main.lua\t{runtime_line}\tapply\nF\t0\tC\t=[C]\t-1\tpcall\nF\t0\tLua\t@main.lua\t{boom}\tf\nF\t0\tLua\t@main.lua\t{last}\twrapper\nF\t0\tLua\t@includes/other.lua\t4\tg\n"
    );
    let report = r.qm.build_crash_report(
        "lua_runtime",
        &format!("main.lua:{runtime_line}: attempt to index a nil value"),
        "",
        Some(&ev),
    );
    let owners: Vec<&str> = report.frames.iter().map(|f| f.owner.as_str()).collect();
    assert_eq!(
        owners,
        ["quartermaster", "c", "patch", "quartermaster", "game"]
    );
    assert!(
        report.frames[0]
            .label
            .starts_with("QuarterMaster diag_install.lua:"),
        "{}",
        report.frames[0].label
    );
    assert_eq!(report.frames[1].label, "[C] pcall");
    assert_eq!(report.frames[2].mod_id.as_deref(), Some("moda"));
    assert_eq!(
        report.frames[2].label,
        format!("main.lua:{boom} (patch Boom)")
    );
    assert_eq!(report.frames[4].label, "includes/other.lua:4");
    assert_eq!(report.findings[0].kind, "qm_runtime");
    assert_eq!(report.findings[0].mod_id.as_deref(), Some("moda"));
    assert_eq!(report.suspected_mod_id.as_deref(), Some("moda"));
    assert_eq!(report.hint_id.as_deref(), Some("index_nil"));
    assert_eq!(report.evidence.as_deref(), Some("full"));
    let summary = report.summary.unwrap();
    assert!(
        summary.contains("Likely cause (medium confidence): QuarterMaster's own code failed"),
        "{summary}"
    );

    // A missing name a mod's data gives is the suspect, even on a game line no patch wrote.
    let ev = "F\t1\tLua\t@includes/other.lua\t9\tdraw\nV\texpr\tlist[n].name\tstring\tno_such\nV\texpr\t_G[list[n].name]\tnil\t\nP\tno_such\tmoda\tqm.toml pools.supply.add[1]\n";
    let report = r.qm.build_crash_report(
        "lua_runtime",
        "includes/other.lua:9: bad argument #1 to 'draw' (Drawable expected, got nil)",
        "",
        Some(ev),
    );
    assert_eq!(report.findings[0].kind, "mod_value");
    assert_eq!(report.findings[0].confidence, "high");
    assert_eq!(report.suspected_mod_id.as_deref(), Some("moda"));
    assert_eq!(report.suspected_patch_id, None);
    assert_eq!(report.values[0].from, ["moda: qm.toml pools.supply.add[1]"]);
    assert_eq!(report.hint_id.as_deref(), Some("missing_value"));

    // A message alone (an older footer) still makes a report, with no findings.
    let report =
        r.qm.build_crash_report("lua_runtime", "includes/other.lua:9: boom", "", None);
    assert!(report.findings.is_empty());
    assert_eq!(report.evidence.as_deref(), Some("none"));
    assert!(report
        .summary
        .unwrap()
        .contains("Nothing ties this crash to a mod"));
}

/// Lua cuts a module's long chunk name in a traceback. An error raised again names its mod, not
/// QuarterMaster, whose menu patch is further up the stack.
#[test]
fn a_module_with_a_long_name_is_found_in_a_traceback() {
    let r = rig();
    let modb = r.mods.join("ModB");
    std::fs::create_dir_all(&modb).unwrap();
    std::fs::write(modb.join("script_vehicles.lua"), "return {}\n").unwrap();
    std::fs::write(
        modb.join("qm.toml"),
        "[manifest]\nversion = \"1.0.0\"\n\n[[patches]]\n[patches.module]\nsource = \"script_vehicles.lua\"\nbefore = \"main.lua\"\nname = \"includes/mods/exampleMod/vehicles\"\n",
    )
    .unwrap();
    r.qm.reload().unwrap();
    let cut = &"[qm includes/mods/exampleMod/vehicles \"script_vehicles.lua\"]"[..59];
    let trace = format!(
        "stack traceback:\n\t[C]: in function 'error'\n\t{cut}:1: in function 'f'\n\tincludes/ai.lua:13: in function 'g'"
    );
    let report = r.qm.build_crash_report(
        "lua_runtime",
        "includes/other.lua:9: attempt to index a nil value",
        &trace,
        Some("E\tpartial\n"),
    );
    assert_eq!(report.findings[0].mod_id.as_deref(), Some("modb"));
    assert_eq!(report.suspected_mod_id.as_deref(), Some("modb"));
}

// ---------------------------------------------------------------- a language and no mods
