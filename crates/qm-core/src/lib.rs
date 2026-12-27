#![allow(non_upper_case_globals)]
// The DLL-path items below carry
// `#[cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing))]`
// one by one: an inner attribute here would cover every module of the crate.

use core::slice;
use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::{c_int, CStr};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock, TryLockError};
use std::time::Instant;

use log::*;

use patch::{ModulePatch, Patch};
use regex::Regex;

use sys::{check_lua_string, LuaFunc, LuaLib, LuaState, LuaStateTrait, LUA};

use crate::dump::write_dump;
use crate::handshake::{
    CrashFrame, CrashReport, CrashSnippetLine, LaunchConfig, LoadError, PatchOutcomeStatus,
    PatchReport,
};
use crate::patch::table::{PatchTable, Prepared};
use crate::patch::Target;
use crate::prepare::DllOutcome;

pub mod api;
pub mod chunk_vec_cursor;
pub mod compile;
pub mod crash;
pub mod dump;
pub mod features;
pub use features::QM_FEATURES;
pub mod files;
pub mod guard;
pub mod handshake;
pub mod language;
pub mod lenient;
pub mod live;
pub mod log;
pub mod lua_scan;
pub mod patch;
pub mod prepare;
pub mod sys;
pub mod time;

/// `%APPDATA%`, the roaming application data folder.
pub fn appdata_dir() -> Option<PathBuf> {
    env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod dll_tests;

pub const QM_VERSION: &str = env!("CARGO_PKG_VERSION");

pub static RUNTIME: OnceLock<QuarterMaster> = OnceLock::new();

/// The code QuarterMaster adds at the end of main.lua: crash attribution, the save stamp, its
/// wrappers put back after love.load, its page in the game's menus (`patch/qm_page_runtime.lua`),
/// the pages mods draw (`patch/ui_runtime.lua`) and their scenes (`patch/scenes_runtime.lua`).
pub const QM_RUNTIME_FOOTER_PAYLOAD: &str = concat!(
    r#"
-- Quartermaster: Crash Attribution, Save Fingerprinting & Hot-Reload Hooks
do
  local qm_live = (function()
"#,
    include_str!("patch/live_runtime.lua"),
    r#"
  end)()
  local ok_qm, qm_mod = pcall(require, "qm")
  if ok_qm and qm_mod and love then
    local qm_unpack = unpack or table.unpack
    local function qm_pack(...)
      return { n = select('#', ...), ... }
    end
    -- QM.Log's warnings into patch-report.json, for the launcher's run log (when there are new ones).
    local qm_warnings_saved = 0
    local function qm_record_warnings()
      local qm_t = rawget(_G, "QM")
      local L = type(qm_t) == "table" and rawget(qm_t, "Log") or nil
      if type(L) ~= "table" or type(L.text) ~= "function" or type(qm_mod.record_runtime_warnings) ~= "function" then
        return
      end
      local n = #L.entries + (L.dropped or 0)
      if n == qm_warnings_saved then return end
      local ok_t, text = pcall(L.text)
      if ok_t and type(text) == "string" and pcall(qm_mod.record_runtime_warnings, text) then
        qm_warnings_saved = n
      end
    end
    local orig_errhand = love.errorhandler or love.errhand
    -- The startup code's handler (diag_runtime.lua) covered main.lua's own run: the game's
    -- handler is the one it stood in for.
    if orig_errhand ~= nil and orig_errhand == rawget(_G, "__qm_early_errhand") then
      orig_errhand = rawget(_G, "__qm_errhand_default")
    end
    -- The handler a mod's love.load handler replaced; a re-entered wrapper goes on to it.
    local inner_errhand = nil
    local in_errhand = false
    local function qm_crash_wrapper(msg)
      if in_errhand then
        -- A mod's handler called the wrapper it saw in love.load.
        if type(inner_errhand) == "function" then
          return inner_errhand(msg)
        end
        return
      end
      in_errhand = true
      local trace = debug and debug.traceback and debug.traceback(tostring(msg), 2) or tostring(msg)
      -- What the stack, the failing frame's values and the mods' data say (diag_runtime.lua).
      local evidence = nil
      local collect = rawget(_G, "__qm_crash_evidence")
      if type(collect) == "function" then
        local ok_e, text = pcall(collect, msg)
        if ok_e and type(text) == "string" then evidence = text end
      end
      local ok_attr, attribution = pcall(qm_mod.record_lua_crash, tostring(msg), tostring(trace), evidence)
      pcall(qm_record_warnings)
      local enriched_msg = tostring(msg)
      if ok_attr and type(attribution) == "string" and #attribution > 0 then
        enriched_msg = enriched_msg .. "\n\n[QuarterMaster Crash Attribution]\n" .. attribution
      end
      local r = { n = 0 }
      if type(orig_errhand) == "function" then
        r = qm_pack(orig_errhand(enriched_msg))
      end
      in_errhand = false
      return qm_unpack(r, 1, r.n)
    end
    love.errorhandler = qm_crash_wrapper
    love.errhand = qm_crash_wrapper
    -- After love.load: chain to a handler a mod installed there, then put the wrapper back.
    local function qm_reassert_errhand()
      local now = love.errorhandler
      if now == qm_crash_wrapper then
        now = love.errhand
      end
      if now ~= qm_crash_wrapper and type(now) == "function" then
        inner_errhand = orig_errhand
        orig_errhand = now
      end
      love.errorhandler = qm_crash_wrapper
      love.errhand = qm_crash_wrapper
    end
    -- The game's love.quit runs first, unprotected, so its errors reach the crash handler.
    -- Only a quit that goes ahead (a falsy result) is a clean exit.
    local orig_quit = love.quit
    -- Set in a diagnostic test run: writes what was traced so far.
    local qm_diag_report = nil
    -- The love.quit a mod's love.load replaced; a re-entered wrapper goes on to it.
    local inner_quit = nil
    local in_quit = false
    local function qm_quit_wrapper(...)
      if in_quit then
        -- A mod's love.quit called the wrapper it saw in love.load.
        if type(inner_quit) == "function" then
          return inner_quit(...)
        end
        return
      end
      in_quit = true
      local r = { n = 0 }
      if type(orig_quit) == "function" then
        r = qm_pack(orig_quit(...))
      end
      in_quit = false
      if type(qm_diag_report) == "function" then
        pcall(qm_diag_report)
      end
      if not r[1] then
        pcall(qm_record_warnings)
        pcall(qm_mod.record_clean_exit)
      end
      return qm_unpack(r, 1, r.n)
    end
    love.quit = qm_quit_wrapper
    -- The game wraps some of its own functions as love.load ends (SessionServices.install:
    -- Mazocore, Trench mode's cards and menu, the session's waves). QuarterMaster's part goes
    -- back around those at once, without a word: they are the game's, not a mod's.
    local qm_services = package and package.loaded and package.loaded["includes/sessionServices"]
    if type(qm_services) == "table" and type(qm_services.install) == "function" then
      local game_install = qm_services.install
      qm_services.install = function(...)
        local late = rawget(_G, "__qm_late")
        local held = type(late) == "table" and late.before()
        local r = qm_pack(game_install(...))
        if held then late.after(held) end
        local again = rawget(_G, "__qm_reassert_wrappers")
        if type(again) == "function" then pcall(again, true) end
        return qm_unpack(r, 1, r.n)
      end
    end
    -- Mazocore builds its terrain with the game's own builders on a scratch profile that looks
    -- like the Campaign's: QuarterMaster's Campaign checks know it is Mazocore meanwhile.
    local qm_terrain = package and package.loaded and package.loaded["includes/mazocoreTerrain"]
    if type(qm_terrain) == "table" and type(qm_terrain.build) == "function" then
      local game_build = qm_terrain.build
      qm_terrain.build = function(...)
        local was = rawget(_G, "__qm_in_mazocore")
        rawset(_G, "__qm_in_mazocore", true)
        local r = qm_pack(pcall(game_build, ...))
        rawset(_G, "__qm_in_mazocore", was)
        if not r[1] then error(r[2], 0) end
        return qm_unpack(r, 2, r.n)
      end
    end
    -- The game reads its saves itself (ProfileStore.load, which recovers a damaged one from
    -- its backups), not through love.filesystem.load: QM.Events hears of each profile read.
    local qm_store = package and package.loaded and package.loaded["includes/profileStore"]
    if type(qm_store) == "table" and type(qm_store.load) == "function" then
      local game_store_load = qm_store.load
      qm_store.load = function(slot, ...)
        local r = qm_pack(game_store_load(slot, ...))
        local qm_ev = rawget(_G, "QM") and rawget(_G, "QM").Events
        if type(r[1]) == "table" and type(qm_ev) == "table" and type(qm_ev.loading) == "function" then
          pcall(qm_ev.loading, slot, r[1])
        end
        return qm_unpack(r, 1, r.n)
      end
    end
    local orig_load = love.load
    if type(orig_load) == "function" then
      love.load = function(...)
        local r = qm_pack(orig_load(...))
        qm_reassert_errhand()
        -- QM.Ordnance and QM.Skills: the game functions they wrap, once its own are loaded.
        local qm_ordnance = rawget(_G, "QM") and rawget(_G, "QM").Ordnance
        if type(qm_ordnance) == "table" and type(qm_ordnance.install) == "function" then
          pcall(qm_ordnance.install)
        end
        local qm_skills = rawget(_G, "QM") and rawget(_G, "QM").Skills
        if type(qm_skills) == "table" and type(qm_skills.install) == "function" then
          pcall(qm_skills.install)
        end
        -- QM.AI: the fix to the game's gunner targets, and a hook given before the game's
        -- functions were there.
        local qm_ai = rawget(_G, "QM") and rawget(_G, "QM").AI
        if type(qm_ai) == "table" and type(qm_ai.fix_gunners) == "function" then
          pcall(qm_ai.fix_gunners)
        end
        if type(qm_ai) == "table" and type(qm_ai.install) == "function"
            and (#qm_ai.hooks > 0 or #qm_ai.vhooks > 0 or next(qm_ai.orders) ~= nil) then
          pcall(qm_ai.install)
        end
        -- QM.Resources: resources defined before the game's functions were there.
        local qm_res = rawget(_G, "QM") and rawget(_G, "QM").Resources
        if type(qm_res) == "table" and type(qm_res.install) == "function" and #qm_res.list > 0 then
          pcall(qm_res.install)
        end
        -- QM.Events watches the game once a frame.
        local qm_events = rawget(_G, "QM") and rawget(_G, "QM").Events
        local game_update = love.update
        if type(qm_events) == "table" and type(qm_events.tick) == "function" and type(game_update) == "function" then
          -- Also new QM.Log warnings into patch-report.json every few seconds, so a game that
          -- freezes or is ended from outside still leaves them for the launcher.
          -- And once a second, QuarterMaster's wrappers put back around a game function a mod
          -- replaced while the game runs (a battle start, a menu), as at the end of love.load.
          local qm_frames = 0
          love.update = function(...)
            pcall(qm_events.tick)
            qm_frames = qm_frames + 1
            if qm_frames % 60 == 0 then
              local again = rawget(_G, "__qm_reassert_wrappers")
              if type(again) == "function" then pcall(again) end
            end
            if qm_frames % 300 == 0 then pcall(qm_record_warnings) end
            return game_update(...)
          end
        end
        -- A mod may have replaced a game function QuarterMaster wraps (updateProfile, the
        -- faction's functions) after it was wrapped: put QuarterMaster's part back around it.
        local reassert = rawget(_G, "__qm_reassert_wrappers")
        if type(reassert) == "function" then
          pcall(reassert)
        end
        -- A diagnostic test run: report what the watched globals did while the game loaded,
        -- count who calls the watched functions, and report again as the game runs.
        local diag = rawget(_G, "__qm_diag")
        if type(diag) == "table" and type(qm_mod.record_diagnostics) == "function" then
          local function report()
            local ok_t, text = pcall(diag.text)
            if ok_t and type(text) == "string" then
              pcall(qm_mod.record_diagnostics, text)
            end
          end
          qm_diag_report = report
          pcall(diag.checkpoint)
          pcall(diag.wrap_hooks)
          report()
          local orig_update = love.update
          if type(orig_update) == "function" then
            local frames = 0
            love.update = function(...)
              local u = qm_pack(orig_update(...))
              frames = frames + 1
              if frames == 1 then
                -- The first frame is done: the line hook comes off.
                pcall(diag.stop)
                report()
              elseif frames % 300 == 0 and diag.take_dirty() then
                report()
              end
              return qm_unpack(u, 1, u.n)
            end
          end
        end
        -- Every image is loaded and replaced by now: apply the [sprites] sizes of the mods.
        local sprite_rules = rawget(_G, "__qm_apply_sprite_rules")
        if type(sprite_rules) == "function" then
          pcall(sprite_rules)
        end
        -- And every sound: the mods' sound lines take the game's sounds they replace.
        local qm_sounds = rawget(_G, "QM") and rawget(_G, "QM").Sounds
        if type(qm_sounds) == "table" and type(qm_sounds.apply) == "function" then
          pcall(qm_sounds.apply)
        end
        -- Whose file each replaced asset ended up being (the sound lines' too), for the
        -- launcher's asset list.
        local winner_text = rawget(_G, "__qm_asset_winner_text")
        if type(qm_mod.record_asset_winners) == "function" and type(winner_text) == "function" then
          local ok_w, text = pcall(winner_text)
          if ok_w and type(text) == "string" and #text > 0 then
            pcall(qm_mod.record_asset_winners, text)
          end
        end
        if love.quit ~= qm_quit_wrapper then
          inner_quit = orig_quit
          orig_quit = love.quit
          love.quit = qm_quit_wrapper
        end
        -- Every image and global is there now: check the names the mods gave (QM.Check).
        local qm_check = rawget(_G, "QM") and rawget(_G, "QM").Check
        if type(qm_check) == "table" and type(qm_check.run) == "function" then
          pcall(qm_check.run)
        end
        -- What the mods' data and code set off while the game loaded.
        pcall(qm_record_warnings)
        -- A test of QM Engine's: it runs what is asked of it, first thing in a frame.
        if qm_mod.live then
          local ok_l, live = pcall(qm_live, qm_mod)
          local live_update = love.update
          if ok_l and type(live_update) == "function" then
            love.update = function(...)
              pcall(live.tick)
              return live_update(...)
            end
          end
        end
        return qm_unpack(r, 1, r.n)
      end
    end
  end
end

-- QuarterMaster: the debug dump keys (debug mode) and the game's own developer commands
do
  local ok_qm, qm_mod = pcall(require, "qm")
  if ok_qm and qm_mod and love and (qm_mod.debug or qm_mod.dev) then
    local function cue(text)
      print("[QuarterMaster] " .. text)
      local p = rawget(_G, "player")
      if type(p) == "table" and type(p.textCue) == "table" then
        p.textCue[#p.textCue + 1] = { name = text, x = (p.screenx or 0) + 600, y = 300, alpha = 255 }
      end
    end
    local function dump(label, fn, ...)
      local ok, done, count = pcall(fn, ...)
      if ok and done then
        cue("Dumped " .. tostring(count) .. " " .. label)
      else
        cue("Dump failed: " .. tostring(ok and count or done))
      end
    end
    local actions = {}
    local function add(id, name, category, key, mods, fn)
      actions[#actions + 1] = { id = id, name = name, category = category, key = key, mods = mods, fn = fn }
    end
    -- The GDumper mod binds the same keys; it keeps them when it is loaded.
    if qm_mod.debug and not rawget(_G, "GDumper") then
      add("qm_dump_game_lua", "Dump Game Lua Files", "Debug", "d", { "ctrl", "shift" }, function()
        dump("game Lua files to Mods/qm/game-dump", qm_mod.dump_game_files)
      end)
      add("qm_dump_game_all", "Dump Full Game Archive", "Debug", "d", { "ctrl", "shift", "alt" }, function()
        dump("game files to Mods/qm/game-dump-full", qm_mod.dump_game_files, "qm/game-dump-full", "*")
      end)
      add("qm_dump_patched", "Dump Patched Lua Files", "Debug", "p", { "ctrl", "shift" }, function()
        dump("patched Lua files to Mods/qm/dump", qm_mod.dump_patched)
      end)
    end
    if qm_mod.dev then
      add("qm_dev_ai", "Toggle AI Debug Overlay", "Developer", "f1", nil, function()
        showAI = (showAI == 1) and 0 or 1
        cue(showAI == 1 and "AI debug ON" or "AI debug OFF")
      end)
      add("qm_dev_blast", "Toggle Dev Blast", "Developer", "f5", nil, function()
        devBlast = (devBlast == 1) and 0 or 1
        cue(devBlast == 1 and "Dev blast ON (right-click: air strike)" or "Dev blast OFF")
      end)
    end

    local qm_table = rawget(_G, "QM")
    local input = type(qm_table) == "table" and qm_table.Input or nil
    local has_input = type(input) == "table" and type(input.registerAction) == "function"
    if has_input then
      -- Listed and rebindable on the Controls screen.
      for _, a in ipairs(actions) do
        input.registerAction({
          id = a.id, name = a.name, category = a.category, tab = "quartermaster",
          tabName = "QuarterMaster", default = a.key, modifiers = a.mods, onTrigger = a.fn,
        })
      end
    elseif #actions > 0 then
      local orig_keypressed = love.keypressed
      love.keypressed = function(key, ...)
        local down = love.keyboard.isDown
        local held = {
          ctrl = down("lctrl") or down("rctrl"),
          shift = down("lshift") or down("rshift"),
          alt = down("lalt") or down("ralt"),
        }
        for _, a in ipairs(actions) do
          if key == a.key then
            local want = { ctrl = false, shift = false, alt = false }
            for _, m in ipairs(a.mods or {}) do want[m] = true end
            if want.ctrl == held.ctrl and want.shift == held.shift and want.alt == held.alt then
              local ok, err = pcall(a.fn)
              if not ok then print("[QuarterMaster] " .. a.id .. " failed: " .. tostring(err)) end
              return
            end
          end
        end
        if type(orig_keypressed) == "function" then
          return orig_keypressed(key, ...)
        end
      end
    end

    if qm_mod.dev then
      -- The game's dev blast: with it on, a right-click calls an air strike on the spot. The
      -- GConsole mod has its own right-click handling and keeps it.
      local function blast(x, y, button)
        local p = rawget(_G, "player")
        if button == 2 and devBlast == 1 and not rawget(_G, "GConsole")
          and type(p38Strike) == "function" and type(p) == "table" and p.gameState == 0 then
          pcall(p38Strike, x + (p.screenx or 0), y + (p.screeny or 0), 6)
        end
      end
      if has_input then
        -- The input shim owns love.mousereleased and calls this one.
        local orig_released = input.origMouseReleased
        input.origMouseReleased = function(x, y, button, ...)
          if type(orig_released) == "function" then orig_released(x, y, button, ...) end
          blast(x, y, button)
        end
      else
        local orig_released = love.mousereleased
        love.mousereleased = function(x, y, button, ...)
          if type(orig_released) == "function" then orig_released(x, y, button, ...) end
          blast(x, y, button)
        end
      end
    end
  end
end
"#,
    "(function()\n",
    include_str!("patch/qm_page_runtime.lua"),
    "\nend)()\nif QM.UI and QM.UI.start then QM.UI.start() end\nif QM.Hud and QM.Hud._start then QM.Hud._start() end\nif QM.Scenes then QM.Scenes.start_up() end\n"
);

/// Printed (to the game console and log) by the first chunk after mods were turned off.
pub const DEGRADED_NOTICE: &str =
    "QuarterMaster turned mods off after an internal error; see patch-report.json";

/// `luaL_loadbuffer`'s syntax error code.
const LUA_ERRSYNTAX: u32 = 3;

type LoadBuffer =
    dyn Fn(*mut LuaState, *const u8, usize, *const u8, *const u8) -> u32 + Send + Sync + 'static;

// Every Lua callback body runs in `guard::unguarded`: a panic in it cannot be caught, so the
// panic hook must report it and abort (see guard.rs).
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
unsafe extern "C" fn reload_patches(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let Some(qm) = RUNTIME.get() else {
            state.push(false);
            state.push("QuarterMaster runtime not initialized");
            return 2;
        };
        match qm.reload() {
            Ok(()) => {
                state.push(true);
                1
            }
            Err(e) => {
                state.push(false);
                state.push(e);
                2
            }
        }
    })
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
unsafe extern "C" fn getvar(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let key = check_lua_string(state, 1);
        let Some(qm) = RUNTIME.get() else {
            return 0;
        };
        let vars = qm.lua_vars.read().unwrap_or_else(PoisonError::into_inner);
        let val = vars.get(&key);
        if let Some(val) = val {
            state.push(val);
            return 1;
        }
        0
    })
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
unsafe extern "C" fn setvar(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let key = check_lua_string(state, 1);
        let val = check_lua_string(state, 2);
        let Some(qm) = RUNTIME.get() else {
            return 0;
        };
        qm.set_var(key, val);
        0
    })
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
unsafe extern "C" fn removevar(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let key = check_lua_string(state, 1);
        let Some(qm) = RUNTIME.get() else {
            return 0;
        };
        let val = qm.remove_var(&key);
        if let Some(val) = val {
            state.push(val);
            return 1;
        }
        0
    })
}

/// `qm.dump_vanilla(target, filter)` (also `dump_game_files`): copies the game's files out.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn dump_vanilla(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let qm = match RUNTIME.get() {
            Some(q) => q,
            None => {
                state.push(false);
                state.push("QuarterMaster runtime not initialized");
                return 2;
            }
        };

        if !qm.debug {
            state.push(false);
            state.push(DUMP_NEEDS_DEBUG);
            return 2;
        }

        let target_dir = sys::opt_lua_string(state, 1);
        let filter = sys::opt_lua_string(state, 2);

        let target_path = target_dir.as_deref().map(Path::new);
        let filter_str = filter.as_deref();

        match dump::dump_vanilla_files(&qm.mod_dir, target_path, filter_str) {
            Ok((count, path)) => {
                state.push(true);
                state.push(count as isize);
                state.push(path.to_string_lossy().to_string());
                3
            }
            Err(e) => {
                state.push(false);
                state.push(e);
                2
            }
        }
    })
}

/// What a dump command returns outside debug mode.
pub const DUMP_NEEDS_DEBUG: &str =
    "the dump commands need debug mode: start the game with -debug or turn on Debug mode in the launcher";

/// `qm.dump_patched()`: writes every game Lua file as the game loads it, patches applied, to
/// `Mods/qm/dump`, also the files the game has not loaded yet. Debug mode only.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn dump_patched(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let result = match RUNTIME.get() {
            None => Err("QuarterMaster runtime not initialized".to_string()),
            Some(qm) if !qm.debug => Err(DUMP_NEEDS_DEBUG.to_string()),
            Some(qm) => qm.dump_patched_files(),
        };
        match result {
            Ok((count, path)) => {
                state.push(true);
                state.push(count as isize);
                state.push(path.to_string_lossy().to_string());
                3
            }
            Err(e) => {
                state.push(false);
                state.push(e);
                2
            }
        }
    })
}

/// `qm.set_dump_all(enabled)`: dump every file the game loads (default true).
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn set_dump_all(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let enabled = if sys::lua_gettop(state) >= 1 {
            sys::lua_toboolean(state, 1) != 0
        } else {
            true
        };
        if let Some(qm) = RUNTIME.get() {
            qm.dump_all
                .store(enabled, std::sync::atomic::Ordering::Relaxed);
        }
        state.push(true);
        1
    })
}

/// `qm.is_dump_all()`: whether every loaded file is dumped.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn is_dump_all(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        if let Some(qm) = RUNTIME.get() {
            state.push(qm.dump_all.load(std::sync::atomic::Ordering::Relaxed));
            1
        } else {
            state.push(false);
            1
        }
    })
}

/// `qm.record_lua_crash(msg, trace[, evidence])`: saves a crash report and returns the text
/// for the crash screen. `evidence` is `__qm_crash_evidence`'s rows (`crash.rs`).
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn record_lua_crash(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let msg = sys::opt_lua_string(state, 1).unwrap_or_else(|| "Unknown Lua error".to_string());
        let trace = sys::opt_lua_string(state, 2).unwrap_or_else(|| msg.clone());
        let evidence = sys::opt_lua_string(state, 3);

        if let Some(qm) = RUNTIME.get() {
            let report = qm.build_crash_report("lua_runtime", &msg, &trace, evidence.as_deref());
            let summary = report.summary.unwrap_or_default();
            state.push(summary);
            return 1;
        }

        state.push("");
        1
    })
}

/// `qm.record_runtime_warnings(text)`: `QM.Log.text()`'s rows into patch-report.json. Returns
/// whether it was saved.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn record_runtime_warnings(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let text = sys::opt_lua_string(state, 1).unwrap_or_default();
        let saved = match RUNTIME.get() {
            Some(qm) => qm.record_runtime_warnings(&text),
            None => Err("QuarterMaster runtime not initialized".to_string()),
        };
        if let Err(e) = &saved {
            error!("Could not record the runtime warnings: {e}");
        }
        state.push(saved.is_ok());
        1
    })
}

/// `qm.crash_line_exprs(file, line[, text])`: the variables and index chains on a line, one
/// per line of the result (`crash::line_exprs`). The line is read from the text the game loaded
/// when QuarterMaster changed the file, else `text` is used.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn crash_line_exprs(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let file = sys::opt_lua_string(state, 1).unwrap_or_default();
        let line = sys::opt_lua_string(state, 2)
            .and_then(|s| s.trim().parse::<usize>().ok())
            .unwrap_or(0);
        let given = sys::opt_lua_string(state, 3);
        let text = RUNTIME
            .get()
            .and_then(|qm| qm.loaded_line(&file, line))
            .or(given);
        let exprs = text.map(|t| crash::line_exprs(&t)).unwrap_or_default();
        state.push(exprs.join("\n"));
        1
    })
}

/// `qm.mod_at(at)`: the id of the mod whose code is at `at` ("source:line", as
/// `QM.Log.where` gives it), or "" when it is no mod's: the game's, QuarterMaster's.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn mod_at(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let at = sys::opt_lua_string(state, 1).unwrap_or_default();
        let id = RUNTIME
            .get()
            .and_then(|qm| crash::RawFrame::at(&at).map(|raw| qm.resolve_frame(&raw)))
            .and_then(|f| f.mod_id)
            .unwrap_or_default();
        state.push(id);
        1
    })
}

/// `qm.record_clean_exit()`: the footer's love.quit wrapper calls it when the quit goes ahead
/// (D66). Returns whether patch-report.json was saved.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn record_clean_exit(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let saved = match RUNTIME.get() {
            Some(qm) => qm.record_clean_exit(),
            None => Err("QuarterMaster runtime not initialized".to_string()),
        };
        if let Err(e) = &saved {
            error!("Could not record the clean exit: {e}");
        }
        state.push(saved.is_ok());
        1
    })
}

/// `qm.record_diagnostics(text)`: the footer of a diagnostic test run calls it with the lines
/// of `__qm_diag.text()` (Phase E D89, D90). Returns whether patch-report.json was saved.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn record_diagnostics(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let text = sys::opt_lua_string(state, 1).unwrap_or_default();
        let saved = match RUNTIME.get() {
            Some(qm) => qm.record_diagnostics(&text),
            None => Err("QuarterMaster runtime not initialized".to_string()),
        };
        if let Err(e) = &saved {
            error!("Could not record the diagnostic trace: {e}");
        }
        state.push(saved.is_ok());
        1
    })
}

/// `qm.record_asset_winners(text)`: the footer calls it after love.load with the
/// "slot<TAB>source" lines of `__qm_asset_winner_text` (Phase E D77). Returns whether
/// patch-report.json was saved.
///
/// # Safety
/// Lua calls it with a valid state.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
pub unsafe extern "C" fn record_asset_winners(state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let text = sys::opt_lua_string(state, 1).unwrap_or_default();
        let saved = match RUNTIME.get() {
            Some(qm) => qm.record_asset_winners(&text),
            None => Err("QuarterMaster runtime not initialized".to_string()),
        };
        if let Err(e) = &saved {
            error!("Could not record the asset winners: {e}");
        }
        state.push(saved.is_ok());
        1
    })
}

/// The most asset winners one report keeps (the game has under 7,000 asset files).
const MAX_ASSET_WINNERS: usize = 20_000;
/// The most lines of a diagnostic trace that are read.
const MAX_DIAGNOSTIC_LINES: usize = 50_000;

/// The plan and order parts of patch-report.json (§3.9).
fn report_fields_of(r: &crate::patch::plan::PlanReport) -> PatchReport {
    let mut report = PatchReport {
        plan_error: r.plan_error.clone(),
        plan_warnings: r.plan_warnings.clone(),
        load_warnings: r.warnings.clone(),
        fix_bindings: r.bindings.clone(),
        ..Default::default()
    };
    set_order_fields(&mut report, r);
    report
}

/// Copies the order results (overridden rules, unknown ids, suspended and invalid rungs) and
/// the compat override reports.
fn set_order_fields(report: &mut PatchReport, r: &crate::patch::plan::PlanReport) {
    report.overrides = r.overrides.clone();
    report.overridden_rules = r.overridden_rules.clone();
    report.unknown_ids = r.unknown_ids.clone();
    report.suspended_rungs = r.suspended_rungs.clone();
    report.invalid_rungs = r.invalid_rungs.clone();
}

/// Chunks whose builtin edits are safety edits: they never load without them (D34). Root
/// files by canonical path (D44); a name that is not UTF-8 is read lossily.
fn is_safety_chunk(name: &[u8]) -> bool {
    let file = prepare::chunk_file(&String::from_utf8_lossy(name));
    file.is_root(prepare::MAIN_LUA) || file.is_root(prepare::EXTERNAL_LUA)
}

/// What init loads: the table, its `Prepared`, the Lua vars and the first patch report.
struct InitLoad {
    table: PatchTable,
    lua_vars: HashMap<String, String>,
    prepared: Option<Prepared>,
    report: PatchReport,
    /// A panic caught while loading: mods are off for the session (D34).
    panic: Option<String>,
}

/// Loads the Mods folder for init and builds the first report, under the panic guard (D34).
/// Init runs inside DllMain. The plan, the fingerprint binding and `prepare` (ladders, drift,
/// order) run here and not at the first buffer as D32 has it, because the load report needs
/// the order; the guard keeps a panic here from aborting the game, as at the first buffer.
#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
fn load_for_init(
    mod_dir: &Path,
    is_vanilla: bool,
    profile_id: Option<String>,
    launch_config_error: Option<String>,
) -> InitLoad {
    let loaded = guard::guarded(|| {
        #[cfg(test)]
        inject_test_panic(INIT_PANIC_NAME);
        // A mod that fails to load is skipped with its requirers (D15). Only an unreadable
        // Mods folder fails here: run without mods, and say so (no message box, D32). A
        // broken launch-config.json runs without mods too, never vanilla (D65).
        let mut mods_folder_error = None;
        let (table, lua_vars, prep) = if !is_vanilla && launch_config_error.is_none() {
            match PatchTable::load_prepared(mod_dir) {
                Ok((table, prep)) => {
                    let lua_vars = table.vars.clone();
                    (table, lua_vars, Some(prep))
                }
                Err(e) => {
                    error!(
                        "Failed to load patches from mod directory, running without mods: {e:#}"
                    );
                    mods_folder_error = Some(LoadError {
                        mod_id: String::new(),
                        folder: mod_dir.display().to_string(),
                        message: format!("Could not read the Mods folder: {e:#}"),
                        skipped_dependents: Vec::new(),
                    });
                    (PatchTable::default(), HashMap::new(), None)
                }
            }
        } else {
            (PatchTable::default(), HashMap::new(), None)
        };

        let prep = prep.unwrap_or_else(|| table.prepare());
        let ordered = prep.order();
        let mut load_errors = table.load_errors.clone();
        load_errors.extend(mods_folder_error);
        let report = PatchReport {
            qm_version: QM_VERSION.to_string(),
            timestamp: crate::time::LocalTime::now().to_string(),
            profile_id: profile_id.clone(),
            order_cycles: ordered.cycles.clone(),
            load_errors,
            order_degraded: ordered.degraded,
            launch_config_error: launch_config_error.clone(),
            ..report_fields_of(prep.report())
        };
        InitLoad {
            table,
            lua_vars,
            prepared: Some(prep),
            report,
            panic: None,
        }
    });
    loaded.unwrap_or_else(|message| InitLoad {
        table: PatchTable::default(),
        lua_vars: HashMap::new(),
        prepared: None,
        report: PatchReport {
            qm_version: QM_VERSION.to_string(),
            timestamp: crate::time::LocalTime::now().to_string(),
            profile_id,
            launch_config_error,
            ..Default::default()
        },
        panic: Some(message),
    })
}

/// launch-config.json as init uses it: the defaults when it is missing, and the defaults with
/// the error when it cannot be read or parsed (D65).
fn read_launch_config(mod_dir: &Path) -> (LaunchConfig, Option<String>) {
    match LaunchConfig::load_from_mod_dir(mod_dir) {
        Ok(config) => {
            let mut config = config.unwrap_or_default();
            live::use_once(&mut config, mod_dir);
            (config, None)
        }
        Err(e) => (LaunchConfig::default(), Some(e)),
    }
}

/// The name `load_for_init` passes to the test panic injector.
#[cfg(test)]
const INIT_PANIC_NAME: &str = "@qm-init";

#[cfg(test)]
thread_local! {
    /// Test-only panic injector: the guarded apply panics on a chunk name ending with this.
    static PANIC_IN: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
    /// Test-only: the builtin-only fallback panics too.
    static PANIC_IN_FALLBACK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[cfg(test)]
thread_local! {
    /// Test-only: the lines `show_load_errors_once` printed on this thread.
    static PRINTED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// The log level of a load notice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Notice {
    Error,
    Warn,
    Info,
}

#[cfg(test)]
fn inject_test_panic(name: &str) {
    let hit = PANIC_IN.with(|p| p.borrow().as_deref().is_some_and(|s| name.ends_with(s)));
    if hit {
        panic!("injected test panic in {name}");
    }
}

/// The DLL's patch state: the table and what `PatchTable::prepare` built from it. Init keeps
/// the `Prepared` it built for the load report (`load_for_init`); after a reload, or a panic
/// caught at init, it is built at the first buffer. A reload replaces the whole `Runtime`, so it never outlives its table.
struct Runtime {
    table: PatchTable,
    prepared: OnceLock<Prepared>,
    /// What `QM.Files` has read of the mods' folders and zips.
    files: Mutex<files::Files>,
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
impl Runtime {
    fn new(table: PatchTable) -> Self {
        Self {
            table,
            prepared: OnceLock::new(),
            files: Mutex::default(),
        }
    }

    /// With the `Prepared` already built from `table`.
    fn with_prepared(table: PatchTable, prepared: Prepared) -> Self {
        Self {
            table,
            prepared: OnceLock::from(prepared),
            files: Mutex::default(),
        }
    }

    /// Built on first use, then shared by every buffer.
    fn prepared(&self) -> &Prepared {
        self.prepared.get_or_init(|| self.table.prepare())
    }
}

pub struct QuarterMaster {
    pub mod_dir: PathBuf,
    pub is_vanilla: bool,
    pub launch_config: LaunchConfig,
    loadbuffer: &'static LoadBuffer,
    runtime: Arc<RwLock<Runtime>>,
    pub dump_all: std::sync::atomic::AtomicBool,
    /// Debug mode (`LaunchConfig::debug`, `-debug`, `QM_DEBUG=1`): Lua sees it as `qm.debug`.
    pub debug: bool,
    /// The game's developer commands are unlocked (`dev_commands`, `-dev`, `QM_DEV=1`):
    /// `qm.dev` in Lua.
    pub dev: bool,
    /// What `qm.get_var` reads: the mods' `[vars]` and what Lua changed.
    lua_vars: Arc<RwLock<HashMap<String, String>>>,
    /// What `qm.set_var` set, shared with the table, which puts it into payloads.
    set_vars: Arc<RwLock<HashMap<String, String>>>,
    patch_report: Arc<RwLock<PatchReport>>,
    debug_by_file: Arc<RwLock<HashMap<String, FileDebug>>>,
    /// Set by the first caught panic: from then on every chunk gets only the builtin edits
    /// (D34).
    degraded: AtomicBool,
    /// The degraded notice was printed.
    degraded_notice_shown: AtomicBool,
    /// The load errors were printed at the first main.lua load.
    load_errors_shown: AtomicBool,
    /// The game's language, checked and ready for the runtime.
    language: Option<language::Ready>,
}

pub type QM = QuarterMaster;

/// What the DLL keeps of a patched chunk for crash attribution.
#[derive(Debug, Clone, Default)]
pub struct FileDebug {
    /// The text the game loaded.
    pub text: String,
    /// Per line, the index in `owners` of the record that wrote it, or `linemap::NO_RECORD`.
    pub line_records: Vec<u32>,
    pub owners: Vec<RecordOwner>,
}

/// The patch of one record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecordOwner {
    pub mod_id: String,
    pub patch_id: String,
    pub patch_name: String,
    /// The profile fixes that changed the patch.
    pub fix_ids: Vec<String>,
    /// The patch is an adjusted copy: its fix, not its mod, is the suspect (D58).
    pub adjusted_copy: bool,
}

/// The most runtime warnings patch-report.json keeps (QM.Log keeps 300).
const MAX_RUNTIME_WARNINGS: usize = 400;

/// A patch as texts name it: its name, or its id when the name is the one the loader made up
/// (`<mod>:<file>:<n>`).
fn patch_label(o: &RecordOwner) -> String {
    let made_up = o.patch_name.is_empty()
        || o.patch_name
            .strip_prefix(&format!("{}:", o.mod_id))
            .and_then(|rest| rest.rsplit_once(':'))
            .is_some_and(|(file, n)| {
                n.chars().all(|c| c.is_ascii_digit())
                    && file.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
            });
    if made_up && !o.patch_id.is_empty() {
        o.patch_id.clone()
    } else {
        o.patch_name.clone()
    }
}

/// The loaded mod whose folder holds `file` (a path Lua gives: forward or back slashes, maybe
/// cut short with "..." in front), and the file's path inside that folder.
fn mod_of_path<'a>(
    mods: &'a [crate::patch::plan::ModMeta],
    file: &str,
) -> Option<(&'a crate::patch::plan::ModMeta, String)> {
    let norm = file.replace('\\', "/").to_ascii_lowercase();
    mods.iter().find_map(|m| {
        let folder = m.folder.replace('\\', "/").to_ascii_lowercase();
        let base = m
            .base
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let base = base.trim_end_matches('/').to_string();
        let rest = if !base.is_empty() && norm.starts_with(&format!("{base}/")) {
            norm.get(base.len() + 1..).map(str::to_string)
        } else if !folder.is_empty() {
            let seg = format!("/mods/{folder}/");
            norm.find(&seg)
                .and_then(|at| norm.get(at + seg.len()..))
                .map(str::to_string)
        } else {
            None
        }?;
        // Keep the file's own case in the label.
        let rel = file
            .replace('\\', "/")
            .get(file.len() - rest.len()..)
            .map_or(rest.clone(), str::to_string);
        Some((m, rel))
    })
}

/// Lines of latest.log a Lua crash report keeps.
const RECENT_LOG_LINES: usize = 30;

/// A file's debug entry by the name a crash gives: the same key, or one ends with the other.
fn find_file_debug<'a>(map: &'a HashMap<String, FileDebug>, file: &str) -> Option<&'a FileDebug> {
    let file = file.trim_start_matches('@');
    map.get(file).or_else(|| {
        map.iter()
            .find(|(k, _)| k.ends_with(file) || file.ends_with(k.as_str()))
            .map(|(_, d)| d)
    })
}

impl FileDebug {
    /// The patch that wrote 1-based `line`, if any.
    pub fn owner_of_line(&self, line: usize) -> Option<&RecordOwner> {
        let record = *self.line_records.get(line.checked_sub(1)?)?;
        self.owners.get(record as usize)
    }
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
impl QuarterMaster {
    /// `--mod-dir <dir>` (or `--mod-dir=<dir>`) and `--vanilla` from the game's arguments;
    /// anything else is the game's own, and `--` ends the options.
    fn read_cli_args(
        args: impl IntoIterator<Item = String>,
        mut mod_dir: PathBuf,
    ) -> (PathBuf, bool) {
        let mut vanilla = false;
        let mut args = args.into_iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--" => break,
                "--vanilla" => vanilla = true,
                "--mod-dir" => mod_dir = args.next().map_or(mod_dir, PathBuf::from),
                _ => {
                    if let Some(dir) = arg.strip_prefix("--mod-dir=") {
                        mod_dir = PathBuf::from(dir);
                    }
                }
            }
        }
        (mod_dir, vanilla)
    }

    /// Locate the active `Mods` directory prior to full initialization.
    pub fn resolve_default_mod_dir() -> PathBuf {
        if let Some(env_path) = env::var_os("QM_MOD_DIR") {
            return PathBuf::from(env_path);
        }
        // Without the game's own path, use `Mods` in the working directory.
        let Ok(cur_exe) = env::current_exe() else {
            return PathBuf::from("Mods");
        };
        let exe_dir = cur_exe.parent().unwrap_or(Path::new("."));
        let local_mods = exe_dir.join("Mods");

        if local_mods.is_dir() {
            local_mods
        } else {
            let game_name = cur_exe
                .file_stem()
                .map(|s| s.to_string_lossy().replace('.', "_"))
                .unwrap_or_else(|| "mnb".to_string());
            match appdata_dir() {
                Some(data) => data.join(game_name).join("Mods"),
                None => local_mods,
            }
        }
    }

    /// Initialize the QuarterMaster patch runtime.
    pub fn init(loadbuffer: &'static LoadBuffer, lualib: LuaLib, dump_all: bool) -> &'static Self {
        if let Some(qm) = RUNTIME.get() {
            warn!("QuarterMaster was initialized twice; keeping the first runtime.");
            return qm;
        }

        let lua_already_set = LUA.set(lualib).is_err();

        let start = Instant::now();

        let (mod_dir, cli_vanilla) =
            Self::read_cli_args(std::env::args().skip(1), Self::resolve_default_mod_dir());

        let (launch_config, launch_config_error) = read_launch_config(&mod_dir);
        let all_args: Vec<String> = std::env::args().collect();
        let debug = launch_config.debug || handshake::launch_flag(&all_args, "debug", "QM_DEBUG");
        let dev = launch_config.dev_commands || handshake::launch_flag(&all_args, "dev", "QM_DEV");
        let effective_dump_all = dump_all || launch_config.dump_all || debug;

        let log_dir = mod_dir.join("qm").join("log");

        if let Err(e) = log::init(&log_dir) {
            let _ = writeln!(
                std::io::stderr(),
                "QuarterMaster: could not start the logger: {e:?}"
            );
        }

        info!("========================================================");
        info!(
            "QuarterMaster (QM) v{} — Mod Loader for Mud and Blood",
            QM_VERSION
        );
        info!("Active Mod Directory: {}", mod_dir.display());
        if let Some(ref prof) = launch_config.profile_name {
            info!("Active Profile: {}", prof);
        }
        if debug {
            info!("Debug mode: on (console, full dumps, dump commands)");
        }
        if dev {
            info!("Developer commands: on");
        }
        info!("========================================================");
        if lua_already_set {
            warn!("The Lua library bindings were already set; keeping them.");
        }

        let (qm, panic) = Self::start_runtime(
            mod_dir,
            cli_vanilla,
            launch_config,
            launch_config_error,
            effective_dump_all,
            debug || dev || effective_dump_all,
            &language::save_dirs(),
            loadbuffer,
        );
        let qm = QuarterMaster { debug, dev, ..qm };
        let qm = RUNTIME.get_or_init(|| qm);
        if let Some(message) = &panic {
            let _ = guard::guarded(|| qm.record_degrade(message));
        }

        info!(
            "QuarterMaster initialized in {:.2}ms",
            start.elapsed().as_secs_f64() * 1000.0
        );

        qm
    }

    /// The init steps after the logger: loads the mods (none when `launch_config_error` is
    /// set, D65), writes the first report and builds the runtime. Also returns the panic
    /// caught while loading, if any (D34).
    ///
    /// Vanilla mode with a language (`language.rs`) loads no mods either. Every file of the game
    /// then loads as it is, Steam's functions included, unless `achievement_blockers` finds
    /// something (`developer` and `save_dirs` are for it): then the game gets QuarterMaster's
    /// safety edits, as with mods.
    #[allow(clippy::too_many_arguments)]
    fn start_runtime(
        mod_dir: PathBuf,
        cli_vanilla: bool,
        launch_config: LaunchConfig,
        launch_config_error: Option<String>,
        dump_all: bool,
        developer: bool,
        save_dirs: &[PathBuf],
        loadbuffer: &'static LoadBuffer,
    ) -> (Self, Option<String>) {
        // A broken launch-config.json is never read as vanilla: it runs without mods and
        // keeps the builtins (D65).
        let is_vanilla = cli_vanilla || launch_config.vanilla_mode;
        if let Some(e) = &launch_config_error {
            error!("Running without mods: {e}");
        }
        if is_vanilla {
            info!("Vanilla mode enabled, ignoring patches.");
        }
        let mut loaded = load_for_init(
            &mod_dir,
            is_vanilla,
            launch_config.profile_id.clone(),
            launch_config_error,
        );
        loaded.report.run_id = launch_config.run_id.clone();
        let mut achievements_off = Vec::new();
        let mut language = None;
        if let Some(code) = &launch_config.language {
            let mods: Vec<(String, PathBuf)> = loaded
                .table
                .mods
                .iter()
                .map(|m| (m.id.clone(), m.base.clone()))
                .collect();
            let checked = guard::guarded(|| language::ready(&mod_dir, code, &mods));
            let (ready, mut report) = checked.unwrap_or_else(|e| {
                (
                    None,
                    language::LanguageReport {
                        code: code.clone(),
                        error: Some(e),
                        ..Default::default()
                    },
                )
            });
            if is_vanilla && ready.is_some() {
                achievements_off = language::achievement_blockers(&mod_dir, save_dirs, developer);
                report.achievements_off = achievements_off.clone();
            }
            match &report.error {
                Some(e) => error!("The game stays in English: {e}"),
                None => info!(
                    "Language: {} ({}), {} texts",
                    report.name, code, report.entries
                ),
            }
            for l in &report.left_out {
                warn!("Language: left out {l}");
            }
            for w in &achievements_off {
                warn!("Steam achievements are off for this run: {w}");
            }
            loaded.report.language = Some(report);
            language = ready;
        }
        let is_vanilla = is_vanilla && achievements_off.is_empty();
        let _ = loaded.report.save_to_mod_dir(&mod_dir);
        let runtime = match loaded.prepared {
            Some(prep) => Runtime::with_prepared(loaded.table, prep),
            None => Runtime::new(loaded.table),
        };
        let set_vars = Arc::clone(&runtime.table.set_vars);
        let qm = QuarterMaster {
            mod_dir,
            is_vanilla,
            launch_config,
            loadbuffer,
            runtime: Arc::new(RwLock::new(runtime)),
            dump_all: std::sync::atomic::AtomicBool::new(dump_all),
            debug: false,
            dev: false,
            lua_vars: Arc::new(RwLock::new(loaded.lua_vars)),
            set_vars,
            patch_report: Arc::new(RwLock::new(loaded.report)),
            debug_by_file: Arc::new(RwLock::new(HashMap::new())),
            degraded: AtomicBool::new(loaded.panic.is_some()),
            degraded_notice_shown: AtomicBool::new(false),
            load_errors_shown: AtomicBool::new(false),
            language,
        };
        (qm, loaded.panic)
    }

    /// Writes the patched text of every game Lua file to `qm/dump`, loaded yet or not, with
    /// the same sidecar the load-time dump writes. Returns the file count and the folder.
    pub fn dump_patched_files(&self) -> Result<(usize, PathBuf), String> {
        let runtime = self.runtime.read().unwrap_or_else(PoisonError::into_inner);
        let mut count = 0usize;
        dump::for_each_game_lua(|name, text| {
            let outcome = prepare::dll_transform(
                &runtime.table,
                runtime.prepared(),
                &self.launch_config,
                name,
                text,
                true,
            );
            let (patched, debug) = match outcome {
                DllOutcome::Passthrough => (text.to_string(), None),
                DllOutcome::Prepared(t) => (t, None),
                DllOutcome::Patched { text: t, debug, .. } => (t, Some(debug)),
                DllOutcome::SyntaxError(e) => {
                    warn!("Not dumping {name}: {e}");
                    return;
                }
            };
            write_dump(&self.mod_dir, "dump", name, &patched, debug.as_ref());
            count += 1;
        })?;
        let dir = self.mod_dir.join("qm").join("dump");
        info!("Dumped {count} patched Lua files to {}", dir.display());
        Ok((count, dir))
    }

    /// True once a caught panic turned mods off for this session (D34).
    pub fn is_degraded(&self) -> bool {
        self.degraded.load(Ordering::SeqCst)
    }

    /// Marks the run as a clean exit in patch-report.json, with the run id (D66, D67). The
    /// save is atomic.
    pub fn record_clean_exit(&self) -> Result<(), String> {
        let mut report = self
            .patch_report
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        report.clean_exit = true;
        report.run_id = self.launch_config.run_id.clone();
        report.save_to_mod_dir(&self.mod_dir)
    }

    /// Stores the source that ended up owning each asset slot in patch-report.json (D77).
    /// `text` is one "slot<TAB>source" line per slot; other lines are ignored. The save is
    /// atomic.
    pub fn record_asset_winners(&self, text: &str) -> Result<(), String> {
        let winners: Vec<crate::handshake::AssetWinner> = text
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .filter(|(slot, source)| !slot.trim().is_empty() && !source.trim().is_empty())
            .take(MAX_ASSET_WINNERS)
            .map(|(slot, source)| crate::handshake::AssetWinner {
                slot: slot.trim().to_string(),
                source: source.trim().to_string(),
            })
            .collect();
        let mut report = self
            .patch_report
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        report.asset_winners = winners;
        report.save_to_mod_dir(&self.mod_dir)
    }

    /// The patch that wrote `line` of chunk `source` (`@main.lua`, or a module's
    /// `=[qm <name> "<file>"]`); None for the game's own code.
    fn owner_of_chunk_line(&self, source: &str, line: usize) -> Option<RecordOwner> {
        let name = source.trim_start_matches(['@', '=']);
        if let Some(rest) = name.strip_prefix("[qm ") {
            let (module, file) = rest.split_once(' ')?;
            let file = file.trim_end_matches(']').trim_matches('"');
            return self.module_owner(module, file);
        }
        let map = self
            .debug_by_file
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        map.iter()
            .find(|(k, _)| *k == name || k.ends_with(name) || name.ends_with(k.as_str()))
            .and_then(|(_, dbg)| dbg.owner_of_line(line).cloned())
    }

    /// Reads the lines a diagnostic test run reports and keeps them in patch-report.json:
    /// `G<TAB>name<TAB>type<TAB>value<TAB>source<TAB>line` for a change of a watched global,
    /// `H<TAB>name<TAB>total` for a watched function (-1 when it was not found) and
    /// `C<TAB>name<TAB>source<TAB>line<TAB>calls` for one place that calls it. Each line is
    /// mapped to the patch that wrote it. A later call replaces the earlier result.
    pub fn record_diagnostics(&self, text: &str) -> Result<(), String> {
        use crate::handshake::{GlobalChange, HookCaller, HookCalls};
        let mut trace: Vec<GlobalChange> = Vec::new();
        let mut hooks: Vec<HookCalls> = Vec::new();
        for row in text.lines().take(MAX_DIAGNOSTIC_LINES) {
            let cols: Vec<&str> = row.split('\t').collect();
            match cols.as_slice() {
                ["G", name, value_type, identity, source, line] => {
                    let line: u32 = line.parse().unwrap_or(0);
                    let owner = self.owner_of_chunk_line(source, line as usize);
                    trace.push(GlobalChange {
                        name: (*name).to_string(),
                        patch_id: owner
                            .as_ref()
                            .map(|o| o.patch_id.clone())
                            .unwrap_or_default(),
                        mod_id: owner.map(|o| o.mod_id).unwrap_or_default(),
                        source: (*source).to_string(),
                        line,
                        value_type: (*value_type).to_string(),
                        identity: (*identity).to_string(),
                        seq: u32::try_from(trace.len() + 1).unwrap_or(u32::MAX),
                    });
                }
                ["H", name, total] => hooks.push(HookCalls {
                    name: (*name).to_string(),
                    total: total.parse().unwrap_or(0),
                    missing: *total == "-1",
                    callers: Vec::new(),
                }),
                ["C", name, source, line, calls] => {
                    let line: u32 = line.parse().unwrap_or(0);
                    let owner = self.owner_of_chunk_line(source, line as usize);
                    if let Some(h) = hooks.iter_mut().find(|h| h.name == *name) {
                        h.callers.push(HookCaller {
                            source: (*source).to_string(),
                            line,
                            calls: calls.parse().unwrap_or(0),
                            patch_id: owner.as_ref().map(|o| o.patch_id.clone()),
                            mod_id: owner.map(|o| o.mod_id),
                        });
                    }
                }
                _ => {}
            }
        }
        let mut report = self
            .patch_report
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        report.globals_trace = trace;
        report.hook_calls = hooks;
        report.save_to_mod_dir(&self.mod_dir)
    }

    /// `qm.set_var`: the value for `qm.get_var`, and for the payloads of files loaded from now on.
    fn set_var(&self, key: String, val: String) {
        self.set_vars
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.clone(), val.clone());
        self.lua_vars
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, val);
    }

    /// `qm.remove_var`: payloads go back to the mods' `[vars]` value, if there is one.
    fn remove_var(&self, key: &str) -> Option<String> {
        self.set_vars
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key);
        self.lua_vars
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(key)
    }

    /// Hot reload: loads the Mods folder again and replaces the table and its prepared state
    /// under one write lock. Keeps the old table when any mod fails, as before.
    pub fn reload(&self) -> Result<(), String> {
        // The `Prepared` built for the order dump is kept, as `init` does.
        let (mut table, prep) =
            PatchTable::load_strict_prepared(&self.mod_dir).map_err(|e| format!("{e:?}"))?;
        table.set_vars = Arc::clone(&self.set_vars);
        // A `load_now` module calling this runs under this thread's read lock: waiting would hang.
        let mut runtime = match self.runtime.try_write() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => {
                return Err("cannot reload while a file is loading".to_string())
            }
        };
        *self
            .lua_vars
            .write()
            .unwrap_or_else(PoisonError::into_inner) = table.current_vars().into_owned();
        *runtime = Runtime::with_prepared(table, prep);
        Ok(())
    }

    /// Build an attributed `CrashReport` from an error message and traceback, and write it to `Mods/qm/log/crashes/`.
    pub fn build_and_save_crash_report(
        &self,
        crash_kind: &str,
        error_message: &str,
        traceback: &str,
    ) -> CrashReport {
        self.build_crash_report(crash_kind, error_message, traceback, None)
    }

    /// `build_and_save_crash_report` with the crash handler's evidence (`crash.rs`): the
    /// stack with each frame's owner, the values at the frame that failed, the mods' data that
    /// holds them, and findings from all of it.
    pub fn build_crash_report(
        &self,
        crash_kind: &str,
        error_message: &str,
        traceback: &str,
        evidence: Option<&str>,
    ) -> CrashReport {
        let now = crate::time::LocalTime::now();
        let ts_slug = now.strftime("%Y-%m-%d_%H-%M-%S");
        let crash_id = format!("crash-{ts_slug}");
        let error_message = &*self.whole_module_names(error_message);
        let traceback = &*self.whole_module_names(traceback);

        // Where it failed: the frame whose line failed (the evidence), else the chunk and line
        // the message starts with (any chunk: a game file, a mod's module, a file path), else
        // the first `file.lua:line` in the message or traceback.
        let ev = evidence.map(crash::Evidence::parse);
        let ev_loc = ev
            .as_ref()
            .and_then(|e| e.frames.iter().find(|f| f.crash))
            .map(|f| (Some(f.file().to_string()), f.line));
        let msg_loc = Regex::new(r#"^(\S.*?):(\d+): "#)
            .ok()
            .and_then(|re| re.captures(error_message))
            .map(|c| {
                (
                    c.get(1)
                        .map(|m| m.as_str().trim_start_matches('@').to_string()),
                    c.get(2).and_then(|m| m.as_str().parse::<usize>().ok()),
                )
            });
        let loc_re = Regex::new(r#"([A-Za-z0-9_./\\-]+\.lua):(\d+)"#).ok();
        let (crashing_file, crashing_line) = ev_loc
            .or(msg_loc)
            .or_else(|| {
                loc_re
                    .as_ref()
                    .and_then(|re| {
                        re.captures(error_message)
                            .or_else(|| re.captures(traceback))
                    })
                    .map(|c| {
                        (
                            c.get(1)
                                .map(|m| m.as_str().trim_start_matches('@').to_string()),
                            c.get(2).and_then(|m| m.as_str().parse::<usize>().ok()),
                        )
                    })
            })
            .unwrap_or((None, None));

        let mut suspected_mod_id = None;
        let mut suspected_patch_id = None;
        let mut suspected_patch_name = None;
        let mut suspected_fix_ids = Vec::new();
        let mut suspected_adjusted_copy = false;
        let mut code_snippet = Vec::new();

        if let (Some(ref file_key), Some(line_no)) = (&crashing_file, crashing_line) {
            let dbg_map = self
                .debug_by_file
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(file_dbg) = find_file_debug(&dbg_map, file_key) {
                if let Some(owner) = file_dbg.owner_of_line(line_no) {
                    suspected_mod_id = Some(owner.mod_id.clone());
                    suspected_patch_id = Some(owner.patch_id.clone());
                    suspected_patch_name = Some(patch_label(owner));
                    // An adjusted copy keeps its own id and fix next to its base mod (D58).
                    suspected_fix_ids = owner.fix_ids.clone();
                    suspected_adjusted_copy = owner.adjusted_copy;
                }

                let lines: Vec<&str> = file_dbg.text.lines().collect();
                let start_l = line_no.saturating_sub(4).max(1);
                let end_l = (line_no + 4).min(lines.len());
                for l in start_l..=end_l {
                    let owner = file_dbg.owner_of_line(l);
                    code_snippet.push(CrashSnippetLine {
                        line_number: l,
                        text: lines
                            .get(l.saturating_sub(1))
                            .copied()
                            .unwrap_or("")
                            .to_string(),
                        is_crash_line: l == line_no,
                        attributed_mod_id: owner.map(|o| o.mod_id.clone()),
                        attributed_patch_id: owner.map(|o| o.patch_id.clone()),
                    });
                }
            }
        }
        // A module's or a mod file's lines: no owners, but the reader sees the code.
        if code_snippet.is_empty() {
            if let (Some(file), Some(line_no)) = (&crashing_file, crashing_line) {
                if let Some(text) = self.source_text(file) {
                    let lines: Vec<&str> = text.lines().collect();
                    let start_l = line_no.saturating_sub(4).max(1);
                    let end_l = (line_no + 4).min(lines.len());
                    for l in start_l..=end_l {
                        code_snippet.push(CrashSnippetLine {
                            line_number: l,
                            text: lines
                                .get(l.saturating_sub(1))
                                .copied()
                                .unwrap_or("")
                                .to_string(),
                            is_crash_line: l == line_no,
                            attributed_mod_id: None,
                            attributed_patch_id: None,
                        });
                    }
                }
            }
        }
        let line_owner = suspected_patch_id.clone().map(|p| {
            (
                suspected_mod_id.clone().unwrap_or_default(),
                p,
                suspected_patch_name.clone().unwrap_or_default(),
            )
        });

        // Also check if `[qm mod_name "source.lua"]:line` is where it failed. The traceback is
        // asked only without evidence: with it, the findings below weigh the frames.
        if suspected_mod_id.is_none() {
            let mod_chunk_re = Regex::new(r#"\[qm\s+([^\s"]+)\s+"([^"]+)"\]:(\d+)"#).ok();
            if let Some(cap) = mod_chunk_re.as_ref().and_then(|re| {
                re.captures(error_message)
                    .or_else(|| ev.is_none().then(|| re.captures(traceback)).flatten())
            }) {
                let group = |i: usize| cap.get(i).map_or("", |m| m.as_str());
                // The chunk names the module, not its mod: look the mod up (§6.2).
                if let Some(owner) = self.module_owner(group(1), group(2)) {
                    suspected_mod_id = Some(owner.mod_id);
                    suspected_patch_id = Some(owner.patch_id);
                }
                suspected_patch_name = Some(format!("Module {} ({})", group(1), group(2)));
            }
        }

        // The evidence: frames with their owners, values, and the findings from them.
        // No frame of the evidence failed (out of stack, an error raised again, a file that
        // does not compile, no evidence): the traceback's frames, with the place the message
        // names as the one that failed.
        let mut raw_frames: Vec<crash::RawFrame> =
            ev.as_ref().map(|e| e.frames.clone()).unwrap_or_default();
        if !raw_frames.iter().any(|f| f.crash) && crash_kind == "lua_runtime" {
            let from_tb = crash::frames_from_traceback(traceback);
            if !from_tb.is_empty() {
                raw_frames = from_tb;
            }
            // QuarterMaster's own crash handler is not part of what failed.
            raw_frames.retain(|f| {
                let file = f.file();
                !(file == prepare::MAIN_LUA
                    && f.line.is_some_and(|l| l <= patch::loader::PRELUDE_LINES))
                    && !(f.what == "C" && f.name.as_deref() == Some("pcall"))
            });
            if let (Some(file), Some(line)) = (&crashing_file, crashing_line) {
                match raw_frames
                    .iter_mut()
                    .find(|f| f.line == Some(line) && f.file() == file)
                {
                    Some(f) => f.crash = true,
                    None => raw_frames.insert(
                        0,
                        crash::RawFrame {
                            crash: true,
                            what: "Lua".into(),
                            source: file.clone(),
                            line: Some(line),
                            name: None,
                        },
                    ),
                }
            }
        }
        let frames: Vec<CrashFrame> = raw_frames.iter().map(|f| self.resolve_frame(f)).collect();
        let values = ev.as_ref().map(|e| e.values.clone()).unwrap_or_default();
        let mut hits = ev.as_ref().map(|e| e.hits.clone()).unwrap_or_default();
        // A value a mod's code gave to a QM function: the caller's frame names the mod.
        for (value, at, api) in ev.iter().flat_map(|e| e.owned.iter()) {
            let Some(f) = crash::RawFrame::at(at).map(|raw| self.resolve_frame(&raw)) else {
                continue;
            };
            if let Some(mod_id) = f.mod_id {
                hits.push(crash::DataHit {
                    value: value.clone(),
                    mod_id,
                    path: format!("QM.{api}, called at {}", f.label),
                });
            }
        }
        // The failing line's expressions first, then locals, then upvalues that are not
        // functions (a module's helper functions say nothing about the failure).
        let mut values: Vec<_> = values
            .into_iter()
            .filter(|v| !(v.scope == "upvalue" && v.value_type == "function"))
            .collect();
        values.sort_by_key(|v| match v.scope.as_str() {
            "expr" => 0,
            "local" => 1,
            _ => 2,
        });
        for v in values.iter_mut().filter(|v| v.value_type == "string") {
            for h in hits.iter().filter(|h| h.value == v.value) {
                let from = format!("{}: {}", h.mod_id, h.path);
                if !v.from.contains(&from) {
                    v.from.push(from);
                }
            }
        }
        let recent_log = if crash_kind == "lua_runtime" {
            log::tail_lines(RECENT_LOG_LINES)
        } else {
            Vec::new()
        };
        let mut active: Vec<String> = self.launch_config.active_mods.keys().cloned().collect();
        active.sort();
        let loop_wraps = self.loop_wraps(&frames);
        let findings = crash::findings(&crash::Inputs {
            loop_wraps: &loop_wraps,
            message: error_message,
            line_owner,
            frames: &frames,
            values: &values,
            hits: &hits,
            recent_log: &recent_log,
            active_mods: &active,
            mod_name: &|id: &str| self.mod_name(id),
        });
        // No patch on the line: the strongest finding that names a mod is the suspect.
        if suspected_mod_id.is_none() {
            if let Some(f) = findings.iter().find(|f| {
                f.confidence != "low" && f.mod_id.as_deref().is_some_and(|m| m != "quartermaster")
            }) {
                suspected_mod_id = f.mod_id.clone();
                suspected_patch_id = f.patch_id.clone();
                suspected_patch_name = f.patch_name.clone();
            }
        }
        let hint = crash::hint(error_message);
        let location = match (&crashing_file, crashing_line) {
            (Some(f), Some(l)) => Some(format!("{f}:{l}")),
            (Some(f), None) => Some(f.clone()),
            _ => None,
        };
        let summary = crash::summary(
            hint.map(|h| h.1),
            &findings,
            &values,
            location.as_deref(),
            &crash_id,
        );
        let evidence_level = match &ev {
            None => "none",
            Some(e) if e.partial => "partial",
            Some(_) => "full",
        };

        let report = CrashReport {
            id: crash_id.clone(),
            timestamp: now.to_string(),
            crash_kind: crash_kind.to_string(),
            error_message: error_message.to_string(),
            traceback: traceback.to_string(),
            crashing_file,
            crashing_line,
            suspected_mod_id,
            suspected_patch_id,
            suspected_patch_name,
            code_snippet,
            active_profile_id: self.launch_config.profile_id.clone(),
            active_mods: self.launch_config.active_mods.clone(),
            run_id: self.launch_config.run_id.clone(),
            suspected_fix_ids,
            suspected_adjusted_copy,
            findings,
            frames,
            values,
            recent_log,
            hint_id: hint.map(|h| h.0.to_string()),
            hint: hint.map(|h| h.1.to_string()),
            evidence: Some(evidence_level.to_string()),
            summary: Some(summary),
            runtime_content: if crash_kind == "lua_runtime" {
                self.runtime_content()
            } else {
                Vec::new()
            },
        };

        let crash_dir = self.mod_dir.join("qm").join("log").join("crashes");
        let _ = std::fs::create_dir_all(&crash_dir);
        if let Ok(json) = serde_json::to_string_pretty(&report) {
            let _ = std::fs::write(crash_dir.join(format!("{crash_id}.json")), json);
        }
        log::record_crash(&format!("{error_message}\n\n{traceback}"));

        report
    }

    /// `QM.Log`'s rows (`level area mod at text`, and `dropped n`) into patch-report.json,
    /// each warning with its mod: the one named, else the owner of the code at `at`.
    pub fn record_runtime_warnings(&self, text: &str) -> Result<(), String> {
        use crate::handshake::RuntimeWarning;
        let mut list = Vec::new();
        let mut dropped = 0;
        for row in text.lines().take(MAX_RUNTIME_WARNINGS) {
            let cols: Vec<&str> = row.split('\t').collect();
            match cols.as_slice() {
                ["dropped", n] => dropped = n.parse().unwrap_or(0),
                [level, area, mod_id, at, text] => {
                    let frame = crash::RawFrame::at(at).map(|raw| self.resolve_frame(&raw));
                    // Else the location in an error the text quotes (`.../hooks.lua:12:`).
                    let quoted = || {
                        Regex::new(r#"(\[qm [^\]]+\]|[^\s:'"]+\.lua):(\d+)"#)
                            .ok()?
                            .captures(text)
                            .and_then(|c| crash::RawFrame::at(c.get(0)?.as_str()))
                            .and_then(|raw| self.resolve_frame(&raw).mod_id)
                    };
                    let mod_id = Some(mod_id.to_string())
                        .filter(|m| !m.is_empty())
                        .or_else(|| frame.as_ref().and_then(|f| f.mod_id.clone()))
                        .or_else(|| self.loaded_mod(at))
                        .or_else(quoted);
                    list.push(RuntimeWarning {
                        level: level.to_string(),
                        area: area.to_string(),
                        mod_id,
                        at: frame.map(|f| f.label),
                        text: text.to_string(),
                    });
                }
                _ => {}
            }
        }
        let mut report = self
            .patch_report
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        report.runtime_warnings = list;
        report.runtime_warnings_dropped = dropped;
        report.save_to_mod_dir(&self.mod_dir)
    }

    /// A crash frame with its owner: a mod's module, a mod's patch line, QuarterMaster's own
    /// startup or footer code, the game, or a C function.
    pub fn resolve_frame(&self, raw: &crash::RawFrame) -> CrashFrame {
        let file = raw.file().to_string();
        let mut f = CrashFrame {
            file: file.clone(),
            line: raw.line,
            function: raw.name.clone(),
            owner: "game".into(),
            label: match raw.line {
                Some(l) => format!("{file}:{l}"),
                None => file.clone(),
            },
            crash: raw.crash,
            ..CrashFrame::default()
        };
        if raw.what == "C" {
            f.owner = "c".into();
            f.label = format!("[C] {}", raw.name.as_deref().unwrap_or("function"));
            return f;
        }
        let line = raw.line.unwrap_or(0);
        if let Some(cap) = Regex::new(r#"^\[qm\s+([^\s"]+)\s+"([^"]+)"\]"#)
            .ok()
            .and_then(|re| re.captures(&file))
        {
            let group = |i: usize| cap.get(i).map_or("", |m| m.as_str()).to_string();
            f.owner = "mod".into();
            f.label = format!("{}:{line} (module {})", group(2), group(1));
            if let Some(owner) = self.module_owner(&group(1), &group(2)) {
                f.mod_id = Some(owner.mod_id);
                f.patch_id = Some(owner.patch_id);
            }
            return f;
        }
        let is_main = file == prepare::MAIN_LUA || file.ends_with("/main.lua");
        if is_main && line > 0 && line <= patch::loader::PRELUDE_LINES {
            f.owner = "quartermaster".into();
            f.label = format!("QuarterMaster {}", patch::loader::prelude_label(line));
            return f;
        }
        let dbg_map = self
            .debug_by_file
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(d) = find_file_debug(&dbg_map, &file) {
            if is_main {
                let footer = QM_RUNTIME_FOOTER_PAYLOAD.lines().count();
                if line + footer > d.text.lines().count() {
                    f.owner = "quartermaster".into();
                    f.label = "QuarterMaster crash and quit handlers".into();
                    return f;
                }
            }
            if let Some(o) = d.owner_of_line(line) {
                f.owner = "patch".into();
                f.mod_id = Some(o.mod_id.clone());
                f.patch_id = Some(o.patch_id.clone());
                f.label = format!("{file}:{line} (patch {})", patch_label(o));
            }
            return f;
        }
        drop(dbg_map);
        // A file in a mod's folder that the mod runs itself (a faction's hooks.lua).
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return f,
        };
        if let Some((m, rel)) = mod_of_path(&runtime.table.mods, &file) {
            f.owner = "mod".into();
            f.mod_id = Some(m.id.clone());
            f.label = format!("{}/{rel}:{line}", m.folder);
        }
        f
    }

    /// `id` when it is a loaded mod's id (an event handler's owner names its mod).
    fn loaded_mod(&self, id: &str) -> Option<String> {
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        runtime
            .table
            .mods
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id))
            .map(|m| m.id.clone())
    }

    /// A mod's name from its mod.json, else its id.
    fn mod_name(&self, id: &str) -> String {
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return id.to_string(),
        };
        runtime
            .table
            .mods
            .iter()
            .find(|m| m.id.eq_ignore_ascii_case(id))
            .and_then(|m| m.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| id.to_string())
    }

    /// What each loaded mod gives the game besides text patches: its Lua modules, its qm.toml
    /// data tables, a faction.toml and files in assets/. One line per mod, `<id>: <parts>`.
    /// Empty while the runtime is locked for writing (a crash during a reload).
    fn runtime_content(&self) -> Vec<String> {
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return Vec::new(),
        };
        let table = &runtime.table;
        let mut out = Vec::new();
        for m in &table.mods {
            let mut parts: Vec<String> = Vec::new();
            for (p, _, _) in &table.patches {
                if p.mod_id() != Some(m.id.as_str()) {
                    continue;
                }
                match p {
                    Patch::Module(mp) => parts.push(format!("Lua module {}", mp.name)),
                    _ if p.id().is_some_and(|id| {
                        id == format!("{}_data", m.id) || id.starts_with(&format!("{}_data_", m.id))
                    }) =>
                    {
                        parts.push(p.name().unwrap_or("data tables").to_lowercase())
                    }
                    _ => {}
                }
            }
            if m.base.is_dir() {
                if m.base.join("faction.toml").is_file() {
                    parts.push("faction.toml".into());
                }
                if m.base.join("assets").is_dir() {
                    parts.push("files in assets/".into());
                }
            }
            if !parts.is_empty() {
                out.push(format!("{}: {}", m.id, parts.join(", ")));
            }
        }
        out
    }

    /// Line `line` (1-based) of a file as the game loaded it, when QuarterMaster changed it.
    pub fn loaded_line(&self, file: &str, line: usize) -> Option<String> {
        let text = self.source_text(file)?;
        text.lines().nth(line.checked_sub(1)?).map(str::to_string)
    }

    /// The mods' frames that called the game's own `love.<callback>` (main.lua), or another mod's
    /// that does, so only wrap it.
    fn loop_wraps(&self, frames: &[CrashFrame]) -> Vec<usize> {
        let mut out = Vec::new();
        let mut in_loop = false;
        for (i, f) in frames.iter().enumerate() {
            match f.owner.as_str() {
                "quartermaster" | "c" => {}
                "mod" if in_loop => out.push(i),
                _ => in_loop = f.file == prepare::MAIN_LUA && self.in_love_callback(f),
            }
        }
        out
    }

    /// Whether a frame's line is in one of the game's `function love.<callback>`.
    fn in_love_callback(&self, f: &CrashFrame) -> bool {
        let text = self.source_text(&f.file).unwrap_or_default();
        text.lines()
            .take(f.line.unwrap_or(0))
            .filter(|l| l.starts_with("function ") || l.starts_with("local function "))
            .last()
            .is_some_and(|l| l.starts_with("function love."))
    }

    /// The text of a chunk the game runs, by the name Lua gives it: a game file QuarterMaster
    /// changed (as loaded), a mod's module (`[qm <name> "<file>"]`), or a file in a mod's
    /// folder (a faction's hooks.lua). None for anything else.
    pub fn source_text(&self, file: &str) -> Option<String> {
        let file = file.trim_start_matches(['@', '=']);
        {
            let dbg_map = self
                .debug_by_file
                .read()
                .unwrap_or_else(PoisonError::into_inner);
            if let Some(d) = find_file_debug(&dbg_map, file) {
                return Some(d.text.clone());
            }
        }
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        if let Some(cap) = Regex::new(r#"^\[qm\s+([^\s"]+)\s+"([^"]+)"\]$"#)
            .ok()
            .and_then(|re| re.captures(file))
        {
            let (name, src) = (cap.get(1)?.as_str(), cap.get(2)?.as_str());
            return runtime.table.patches.iter().find_map(|(p, _, _)| match p {
                Patch::Module(m) if m.name == name && m.display_source == src => {
                    Some(m.content.clone())
                }
                _ => None,
            });
        }
        // A file in a mod's folder, by its full path: read from disk.
        let path = Path::new(file);
        if path.is_absolute() && mod_of_path(&runtime.table.mods, file).is_some() {
            return std::fs::read_to_string(path).ok();
        }
        None
    }

    /// `text` with the chunk names of modules whole again: Lua cuts them to 59 characters in
    /// error messages and tracebacks, which takes the `"]` they are known by.
    fn whole_module_names(&self, text: &str) -> String {
        let mut text = text.to_string();
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return text,
        };
        for (p, _, _) in &runtime.table.patches {
            let Patch::Module(m) = p else { continue };
            let name = format!("[qm {} \"{}\"]", m.name, m.display_source);
            if let Some(cut) = name.get(..59).filter(|c| c.len() < name.len()) {
                text = text.replace(&format!("{cut}:"), &format!("{name}:"));
            }
        }
        text
    }

    /// The mod and patch of the module a `=[qm <name> "<source>"]` chunk runs (§6.2). None
    /// when the runtime is locked for writing (a crash during a reload) or has no such module.
    /// `try_read`, because a crash report can be written while this thread reads it.
    fn module_owner(&self, name: &str, source: &str) -> Option<RecordOwner> {
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let order = runtime.prepared.get().map(Prepared::order);
        runtime.table.module_owner(order, name, source)
    }

    /// Runs `f` with what `QM.Files` has read and the loaded mods; None during a reload.
    pub(crate) fn with_files<T>(
        &self,
        f: impl FnOnce(&mut files::Files, &[patch::plan::ModMeta]) -> T,
    ) -> Option<T> {
        let runtime = match self.runtime.try_read() {
            Ok(r) => r,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let mut files = runtime.files.lock().unwrap_or_else(PoisonError::into_inner);
        Some(f(&mut files, &runtime.table.mods))
    }

    /// The detour's entry (D34): `apply_buffer_patches` under the panic guard. On a caught
    /// panic, in this order: mods go off for the session (`degraded`), the crash report is
    /// written with no lock held, and the chunk loads with the builtin edits only, computed
    /// in a second guarded call. If that call panics too, or the chunk is not UTF-8, main.lua
    /// and external.lua fail with a syntax error and other chunks load raw.
    #[allow(clippy::not_unsafe_ptr_arg_deref)] // the game's pointers, as for apply_buffer_patches
    pub fn load_buffer_guarded(
        &self,
        state: *mut LuaState,
        buf_ptr: *const u8,
        size: usize,
        name_ptr: *const u8,
        mode_ptr: *const u8,
    ) -> u32 {
        // LuaJIT takes a null name (shown as "?"); reading it here would fault past the guard.
        if name_ptr.is_null() || buf_ptr.is_null() {
            return (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr);
        }
        let first =
            guard::guarded(|| self.apply_buffer_patches(state, buf_ptr, size, name_ptr, mode_ptr));
        let message = match first {
            Ok(code) => return code,
            Err(message) => message,
        };

        self.degraded.store(true, Ordering::SeqCst);
        let _ = guard::guarded(|| self.record_degrade(&message));

        let prepared =
            guard::guarded(|| self.builtin_text(buf_ptr, size, name_ptr)).and_then(|text| text);
        self.load_prepared(state, prepared, buf_ptr, size, name_ptr, mode_ptr)
    }

    /// The builtin-only text of a chunk: `Ok(None)` when no builtin edit applies (load it
    /// raw), `Err` when a chunk name or buffer is not UTF-8.
    fn builtin_text(
        &self,
        buf_ptr: *const u8,
        size: usize,
        name_ptr: *const u8,
    ) -> Result<Option<String>, String> {
        #[cfg(test)]
        if PANIC_IN_FALLBACK.with(std::cell::Cell::get) {
            panic!("injected test panic in the builtin-only fallback");
        }
        let name = unsafe { CStr::from_ptr(name_ptr as _) }
            .to_str()
            .map_err(|e| format!("the chunk name is not UTF-8: {e}"))?;
        let buf = unsafe { slice::from_raw_parts(buf_ptr, size) };
        let buf_str =
            std::str::from_utf8(buf).map_err(|e| format!("the chunk is not UTF-8: {e}"))?;
        let prepared = prepare::prepare_buffer(name, buf_str, &self.launch_config);
        Ok(prepared.touched.then_some(prepared.text))
    }

    /// Loads the builtin-only text (D34). Without it, main.lua and external.lua fail with a
    /// syntax error (they never load without their safety edits) and other chunks load raw.
    fn load_prepared(
        &self,
        state: *mut LuaState,
        prepared: Result<Option<String>, String>,
        buf_ptr: *const u8,
        size: usize,
        name_ptr: *const u8,
        mode_ptr: *const u8,
    ) -> u32 {
        match prepared {
            Ok(Some(text)) => {
                (self.loadbuffer)(state, text.as_ptr(), text.len(), name_ptr, mode_ptr)
            }
            Ok(None) => (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr),
            Err(why) => {
                let name = unsafe { CStr::from_ptr(name_ptr as _) };
                if is_safety_chunk(name.to_bytes()) {
                    let file = name.to_string_lossy().replace('@', "");
                    error!("QuarterMaster could not prepare {file} safely: {why}");
                    unsafe { state.push(format!("QuarterMaster could not prepare {file} safely")) };
                    return LUA_ERRSYNTAX;
                }
                (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr)
            }
        }
    }

    /// Logs the caught panic and writes the crash report and `dll_degraded` (D34).
    fn record_degrade(&self, message: &str) {
        error!("QuarterMaster caught an internal error and turned mods off for this session: {message}");
        let _ = self.build_and_save_crash_report("rust_panic", message, message);
        let mut report = self
            .patch_report
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if report.dll_degraded.is_none() {
            report.dll_degraded = Some(message.to_string());
        }
        let _ = report.save_to_mod_dir(&self.mod_dir);
    }

    /// Prints a plan error, skipped plan entries, fixes waiting for a mod and the mods
    /// skipped at load to the game console, once (D15, D16, D17, D19, D32).
    fn show_load_errors_once(&self) {
        if self.load_errors_shown.swap(true, Ordering::SeqCst) {
            return;
        }
        for (level, line) in self.load_notices() {
            #[cfg(test)]
            PRINTED.with(|p| p.borrow_mut().push(line.clone()));
            match level {
                Notice::Error => error!("{line}"),
                Notice::Warn => warn!("{line}"),
                Notice::Info => info!("{line}"),
            }
        }
    }

    /// The lines `show_load_errors_once` prints, from the patch report.
    fn load_notices(&self) -> Vec<(Notice, String)> {
        let report = self
            .patch_report
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        let mut out = Vec::new();
        if let Some(e) = &report.launch_config_error {
            out.push((
                Notice::Error,
                format!(
                    "QuarterMaster loaded no mods: {e}. The game uses its default save folder. See patch-report.json."
                ),
            ));
        }
        if let Some(e) = &report.plan_error {
            out.push((
                Notice::Error,
                format!("QuarterMaster loaded no mods: {e}. See patch-report.json."),
            ));
        }
        for w in &report.plan_warnings {
            out.push((Notice::Warn, format!("QuarterMaster: {w}.")));
        }
        for b in &report.fix_bindings {
            out.push((Notice::Info, format!("QuarterMaster: {}.", b.detail)));
        }
        for r in &report.overridden_rules {
            out.push((Notice::Info, format!("QuarterMaster: patch order: {r}.")));
        }
        for r in &report.suspended_rungs {
            out.push((Notice::Warn, format!("QuarterMaster: {}.", r.reason)));
        }
        for r in &report.invalid_rungs {
            out.push((
                Notice::Warn,
                format!("QuarterMaster: {} ({}).", r.detail, r.patch_id),
            ));
        }
        for o in &report.overrides {
            let level = if o.status == "applied" {
                Notice::Info
            } else {
                Notice::Warn
            };
            out.push((level, format!("QuarterMaster: {}.", o.detail)));
        }
        for e in &report.load_errors {
            // The Mods-folder error (init) has no mod.
            if e.mod_id.is_empty() && e.folder == self.mod_dir.display().to_string() {
                out.push((
                    Notice::Error,
                    format!(
                        "QuarterMaster loaded no mods: {} ({}). See patch-report.json.",
                        e.message, e.folder
                    ),
                ));
                continue;
            }
            let also = if e.skipped_dependents.is_empty() {
                String::new()
            } else {
                format!(
                    " Also skipped, because they require it: {}.",
                    e.skipped_dependents.join(", ")
                )
            };
            out.push((
                Notice::Error,
                format!(
                    "QuarterMaster skipped mod '{}' ({}): {}.{also} See patch-report.json.",
                    e.mod_id, e.folder, e.message
                ),
            ));
        }
        out
    }

    /// Runs the language runtime, just before main.lua loads. An error leaves the game in
    /// English. The pack goes in as arguments; the only code is QuarterMaster's own.
    unsafe fn run_language(&self, state: *mut LuaState) {
        let Some(ready) = &self.language else {
            return;
        };
        let top = sys::lua_gettop(state);
        let code = language::LANGUAGE_RUNTIME;
        let mut rc = (self.loadbuffer)(
            state,
            code.as_ptr(),
            code.len(),
            c"=[qm language]".as_ptr() as _,
            std::ptr::null(),
        );
        if rc == 0 {
            let bytes = |b: &[u8]| sys::lua_pushlstring(state, b.as_ptr().cast(), b.len());
            bytes(&ready.packed);
            sys::lua_pushboolean(state, c_int::from(!self.is_vanilla));
            for font in &ready.fonts {
                bytes(font);
            }
            let args = 2 + c_int::try_from(ready.fonts.len()).unwrap_or(0);
            rc = sys::lua_pcall(state, args, 0, 0) as u32;
        }
        if rc != 0 {
            let why = state.to_string(-1);
            error!("The language could not be set up, so the game is in English: {why}");
        }
        sys::lua_settop(state, top);
    }

    /// The Lua side of the main.lua load: the print override and the `qm` module.
    unsafe fn inject_builtins(
        &self,
        state: *mut LuaState,
        patch_table: &PatchTable,
        order: Option<&patch::order::OrderResult>,
    ) {
        self.run_language(state);
        let closure: LuaFunc = sys::override_print;
        state.push(closure);
        sys::lua_setfield(state, sys::LUA_GLOBALSINDEX, c"print".as_ptr());

        patch_table.inject_metadata(state, order);
    }

    /// Degraded mode (D34): the builtin edits only, no mod patches and no mod modules.
    fn load_builtin_only(
        &self,
        state: *mut LuaState,
        buf_ptr: *const u8,
        size: usize,
        name_ptr: *const u8,
        mode_ptr: *const u8,
    ) -> u32 {
        if !self.degraded_notice_shown.swap(true, Ordering::SeqCst) {
            error!("{DEGRADED_NOTICE}");
        }
        let name = unsafe { CStr::from_ptr(name_ptr as _) }
            .to_str()
            .unwrap_or_default();
        if prepare::chunk_file(name).is_root(prepare::MAIN_LUA) {
            self.show_load_errors_once();
            let runtime = self.runtime.read().unwrap_or_else(PoisonError::into_inner);
            unsafe { self.inject_builtins(state, &runtime.table, None) };
        }
        let prepared = self.builtin_text(buf_ptr, size, name_ptr);
        self.load_prepared(state, prepared, buf_ptr, size, name_ptr, mode_ptr)
    }

    /// Apply buffer patches. Intercepts Lua chunks loaded by luaL_loadbuffer / luaL_loadbufferx.
    // Legacy signature: only the detour calls it, with the game's pointers. The text work is
    // in the safe `prepare::dll_transform`; this keeps only the Lua side effects and the reports.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn apply_buffer_patches(
        &self,
        state: *mut LuaState,
        buf_ptr: *const u8,
        size: usize,
        name_ptr: *const u8,
        mode_ptr: *const u8,
    ) -> u32 {
        if self.is_vanilla {
            // Only with a language: without one the DLL does not even start (`DllMain`). The text
            // runtime runs before main.lua, and every file loads exactly as the game has it.
            let name = unsafe { CStr::from_ptr(name_ptr as _) }
                .to_str()
                .unwrap_or_default();
            if prepare::chunk_file(name).is_root(prepare::MAIN_LUA) {
                unsafe { self.run_language(state) };
            }
            return (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr);
        }

        if self.is_degraded() {
            return self.load_builtin_only(state, buf_ptr, size, name_ptr, mode_ptr);
        }

        let runtime = self.runtime.read().unwrap_or_else(PoisonError::into_inner);
        let patch_table = &runtime.table;

        let c_str = unsafe { CStr::from_ptr(name_ptr as _) };
        let name = match c_str.to_str() {
            Ok(x) => x,
            Err(e) => {
                warn!("The chunk name at {name_ptr:?} contains invalid UTF-8, skipping: {e}");
                return (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr);
            }
        };

        // Check if main.lua is loading, inject QuarterMaster APIs and module patches
        let file = prepare::chunk_file(name);
        if file.is_root(prepare::MAIN_LUA) {
            self.show_load_errors_once();
            unsafe {
                self.inject_builtins(state, patch_table, Some(runtime.prepared().order()));

                let module_patches: Vec<_> = runtime
                    .prepared()
                    .order()
                    .order
                    .iter()
                    .filter_map(|&i| patch_table.patches.get(i))
                    .filter_map(|(x, prio, path)| match x {
                        Patch::Module(patch) => Some((patch, *prio, path)),
                        _ => None,
                    })
                    .filter(|(x, _, _)| !x.load_now && !x.disabled)
                    .collect();

                for (patch, prio, path) in module_patches {
                    info!(
                        "Preloading module '{}' from {} (Priority: {})",
                        patch.name,
                        path.display(),
                        prio
                    );
                    let patch: &ModulePatch = patch;
                    let _ = patch.apply("", state, path);
                }
            }
        }

        // Prepare buffer for inspection and patching
        let buf = unsafe { slice::from_raw_parts(buf_ptr, size) };
        let buf_str = match std::str::from_utf8(buf) {
            Ok(s) => s,
            Err(e) => {
                warn!("The byte buffer for target {name} contains invalid UTF-8: {e:?}");
                return (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr);
            }
        };

        // The text decision: QuarterMaster's edits, then the mod patches (D1).
        let outcome = prepare::dll_transform(
            patch_table,
            runtime.prepared(),
            &self.launch_config,
            name,
            buf_str,
            self.dump_all.load(std::sync::atomic::Ordering::Relaxed),
        );
        let pretty_name = prepare::pretty_name(name);

        let (patched, debug) = match outcome {
            DllOutcome::Passthrough => {
                return (self.loadbuffer)(state, buf_ptr, size, name_ptr, mode_ptr);
            }
            DllOutcome::Prepared(text) => {
                write_dump(&self.mod_dir, "game-dump", &pretty_name, buf_str, None);
                // No patch wrote a line, but a crash still reads the text (crash_line_exprs).
                let key = file
                    .game_path()
                    .map_or_else(|| pretty_name.clone(), str::to_string);
                self.debug_by_file
                    .write()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(
                        key,
                        FileDebug {
                            text: text.clone(),
                            ..FileDebug::default()
                        },
                    );
                (text, None)
            }
            DllOutcome::SyntaxError(err_msg) => {
                write_dump(&self.mod_dir, "game-dump", &pretty_name, buf_str, None);
                // The load_now modules run before the text, as they always have.
                let err_msg = match unsafe {
                    patch_table.apply_load_now_modules(runtime.prepared(), name, state)
                } {
                    Ok(()) => err_msg,
                    Err(module_err) => module_err,
                };
                let _ = self.build_and_save_crash_report("lua_syntax", &err_msg, &err_msg);
                unsafe { state.push(err_msg) };
                return LUA_ERRSYNTAX;
            }
            DllOutcome::Patched {
                text: p,
                debug: d,
                records,
                line_records,
            } => {
                write_dump(&self.mod_dir, "game-dump", &pretty_name, buf_str, None);
                if let Err(err_msg) =
                    unsafe { patch_table.apply_load_now_modules(runtime.prepared(), name, state) }
                {
                    let _ = self.build_and_save_crash_report("lua_syntax", &err_msg, &err_msg);
                    unsafe { state.push(err_msg) };
                    return LUA_ERRSYNTAX;
                }

                // Record debug regions for runtime crash attribution
                {
                    let mut dbg_map = self
                        .debug_by_file
                        .write()
                        .unwrap_or_else(PoisonError::into_inner);
                    let owners = records
                        .iter()
                        .map(|r| RecordOwner {
                            mod_id: r.mod_id.clone(),
                            patch_id: r.patch_id.clone(),
                            patch_name: r.patch_name.clone(),
                            fix_ids: r.fix_ids.clone(),
                            adjusted_copy: patch_table.is_adjusted_copy(&r.mod_id, &r.patch_id),
                        })
                        .collect();
                    // Keyed by the canonical path the crash lookup compares.
                    let key = file
                        .game_path()
                        .map_or_else(|| pretty_name.clone(), str::to_string);
                    dbg_map.insert(
                        key,
                        FileDebug {
                            text: p.clone(),
                            line_records,
                            owners,
                        },
                    );
                }

                // Update and persist Mods/qm/patch-report.json
                {
                    let mut report = self
                        .patch_report
                        .write()
                        .unwrap_or_else(PoisonError::into_inner);
                    set_order_fields(&mut report, runtime.prepared().report());
                    for rec in records {
                        match rec.status {
                            PatchOutcomeStatus::Applied => report.total_patches_applied += 1,
                            PatchOutcomeStatus::ZeroMatches | PatchOutcomeStatus::CountMismatch => {
                                report.total_warnings += 1;
                            }
                            PatchOutcomeStatus::SkippedByPolicy | PatchOutcomeStatus::Aborted => {
                                report.total_failures += 1;
                            }
                            PatchOutcomeStatus::SkippedDisabled => {}
                        }
                        if prepare::is_builtin_match(&rec) {
                            report.builtin_matches += 1;
                        }
                        report.records.push(rec);
                    }
                    let _ = report.save_to_mod_dir(&self.mod_dir);
                }

                (p, Some(d))
            }
        };

        write_dump(
            &self.mod_dir,
            "dump",
            &pretty_name,
            &patched,
            debug.as_ref(),
        );

        (self.loadbuffer)(state, patched.as_ptr(), patched.len(), name_ptr, mode_ptr)
    }
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
unsafe extern "C" fn apply_patches(lua_state: *mut LuaState) -> c_int {
    guard::unguarded(|| {
        let buf_name = check_lua_string(lua_state, 1);
        let buf = check_lua_string(lua_state, 2);
        let Some(qm) = RUNTIME.get() else {
            lua_state.push(false);
            lua_state.push("Internal QuarterMaster error: Failed to acquire the QM runtime");
            return 2;
        };
        // Mods are off for the session (D34): the buffer comes back as it is.
        if qm.is_degraded() {
            lua_state.push(buf);
            return 1;
        }
        let result = guard::guarded(|| {
            let runtime = qm.runtime.read().unwrap_or_else(PoisonError::into_inner);
            if runtime.table.needs_patching(&buf_name) {
                runtime
                    .table
                    .apply_prepared_lua(runtime.prepared(), &buf_name, &buf, lua_state)
                    .map(|(patched, _debug, _records)| Some(patched))
            } else {
                Ok(None)
            }
        });
        match result {
            Ok(Ok(Some(patched))) => {
                lua_state.push(patched);
                1
            }
            Ok(Ok(None)) => {
                lua_state.push(buf);
                1
            }
            Ok(Err(err)) => {
                lua_state.push(false);
                lua_state.push(err);
                2
            }
            Err(message) => {
                qm.degraded.store(true, Ordering::SeqCst);
                let _ = guard::guarded(|| qm.record_degrade(&message));
                lua_state.push(false);
                lua_state.push("Internal QuarterMaster error: Failed to acquire the QM runtime");
                2
            }
        }
    })
}

#[cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]
impl Target {
    /// Whether this target names chunk `target`: the legacy suffix rule on canonical forms
    /// (D44, D45), so `./main.lua` and `@main.lua` name `main.lua`.
    pub fn can_apply(&self, target: &str) -> bool {
        let target = prepare::canonical_path(target);
        // As `needs_patching`: an empty target names no file, not every file.
        let names = |t: &String| {
            let t = prepare::canonical_path(t);
            t == target || (!t.is_empty() && target.ends_with(t.as_str()))
        };
        match self {
            Self::Single(t) => names(t),
            Self::Multi(ts) => ts.iter().any(names),
        }
    }

    pub fn insert_into(&self, targets: &mut HashSet<String>) {
        match self {
            Self::Single(str) => {
                targets.insert(str.clone());
            }
            Self::Multi(strs) => {
                for target in strs.iter() {
                    targets.insert(target.clone());
                }
            }
        }
    }
}
