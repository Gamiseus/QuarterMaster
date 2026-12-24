-- Runs QuarterMaster's input runtime outside the game, with the game's input and drawing
-- stubbed. Called by qm-core's input runtime tests:
--   lua input_harness.lua <path to input_runtime.lua>
-- Prints FAIL lines and exits non-zero when a check fails.

local runtime_path = arg[1]
loadstring, unpack = loadstring or load, unpack or table.unpack

local failures = 0
local function check(cond, msg)
  if not cond then
    failures = failures + 1
    print("FAIL: " .. msg)
  end
end

-- Game stubs: no key is down, drawing does nothing.
local noop = function() end
love = {
  graphics = setmetatable({}, { __index = function() return noop end }),
  math = { colorFromBytes = function(r, g, b, a) return r, g, b, a end },
  keyboard = { isDown = function() return false end },
  mouse = { getPosition = function() return 0, 0 end, isDown = function() return false end },
}

dofile(runtime_path)
local input = QM.Input

-- onTrigger before a Lua registerAction of the same id.
local ran = {}
input.onTrigger("example_mod_act", function() ran[#ran + 1] = "act" end)
input.registerAction({ id = "example_mod_act", name = "Act", default = "t" })
check(input.trigger("example_mod_act") == true, "a Lua action registered after onTrigger triggers")
check(ran[1] == "act", "its onTrigger function ran")

-- onTrigger before a config.toml keybind of the same id.
input.onTrigger("example_mod_cfg", function() ran[#ran + 1] = "cfg" end)
input.applyConfigs({
  example_mod = { keybinds = { { id = "example_mod_cfg", name = "Cfg", default = "y", on_trigger = "missing" } } },
})
input.trigger("example_mod_cfg")
check(ran[#ran] == "cfg", "a config keybind registered after onTrigger runs its function")

-- A mod wraps a callback, or puts its own in place of it, between two installs of the hooks.
local CALLBACKS = { keypressed = { "u" }, keyreleased = { "u" }, textinput = { "u" }, mousepressed = { 5, 6, 1 }, mousereleased = { 5, 6, 1 }, wheelmoved = { 0, 1 } }
for name, args in pairs(CALLBACKS) do
  local game, mod = 0, 0
  love[name] = function() game = game + 1 end
  input.installHooks()
  for _ = 1, 3 do
    local was = love[name]
    love[name] = function(...) mod = mod + 1 return was(...) end
    input.installHooks()
    input.installHooks()
  end
  local ok, err = pcall(love[name], unpack(args))
  check(ok, name .. " wrapped by mods runs: " .. tostring(err):sub(1, 80))
  check(game == 1 and mod == 3, name .. ": each wrapper and the game's own once, got " .. mod .. " and " .. game)
  love[name] = function() mod = mod + 1 end
  input.installHooks()
  love[name](unpack(args))
  check(game == 1 and mod == 4, name .. ": one that calls nothing stands for the game's")
end
-- A key's action still runs once, whoever wrapped the callback after the first install.
local fired = 0
input.registerAction({ id = "example_mod_once", name = "Once", default = "u", onTrigger = function() fired = fired + 1 end })
love.keypressed("u")
check(fired == 1, "a keybind under a wrapper runs once, got " .. fired)
-- The game gets each of its own keys as it is, and another key as the one it stands for.
local got
love.keypressed = function(key) got = key end
input.installHooks()
for _, key in ipairs({ "escape", "space" }) do
  love.keypressed(key)
  check(got == key, key .. " reaches the game as itself, got " .. tostring(got))
end
love.keypressed("kp1")
check(got == "1", "a number pad key picks a group, got " .. tostring(got))
input.setBindingSlot("pause", 1, "p", true)
love.keypressed("p")
check(got == "space", "a key put in place of Space pauses, got " .. tostring(got))
-- A control group on a new key: with Ctrl it assigns the group, as the game's own key does.
input.setBindingSlot("group_1", 1, "q", false)
love.keypressed("q")
check(got == "1", "the group's new key picks it, got " .. tostring(got))
local wasDown = input.origIsDown
input.origIsDown = function(k) return k == "lctrl" end
love.keypressed("q")
check(got == "1", "with Ctrl too, so the game assigns it, got " .. tostring(got))
love.keypressed("2")
check(got == "2", "a group left on its key goes to the game as before, got " .. tostring(got))
love.keypressed("w")
check(got == "w", "another key with Ctrl is the game's, got " .. tostring(got))
input.setBindingSlot("group_3", 2, "mouse4", false)
got = nil
love.mousepressed(1, 1, 4)
check(got == "3", "a mouse button too, got " .. tostring(got))
input.origIsDown = wasDown
-- Rebound keys of a mod that is off stay in the file when another key is changed.
do
  local file
  package.loaded["includes/ser"] = function(t) file = t return "return {}" end
  love.filesystem = { write = noop }
  input.savedKeybinds = { off_mod_act = { primary = "f9", secondary = "" }, squad_halt = { primary = "z", secondary = "" } }
  input.setBindingSlot("deselect", 1, "x", false)
  check(file.off_mod_act and file.off_mod_act.primary == "f9", "a mod that is off keeps its key")
  check(file.deselect and file.deselect.primary == "x" and file.squad_halt == nil, "an action that is there is written as it stands")
end
-- The keys held down are asked the same way.
local down = love.keyboard.isDown
love.keyboard.isDown = function(...) return down(...) end
input.installHooks()
local ok, held = pcall(love.keyboard.isDown, "z")
check(ok and held == false, "isDown wrapped by a mod answers")

if failures > 0 then
  print(failures .. " check(s) failed")
  os.exit(1)
end
print("ok")
