-- Runs QuarterMaster's input runtime outside the game, with the game's input and drawing
-- stubbed. Called by qm-core's input runtime tests:
--   lua input_harness.lua <path to input_runtime.lua>
-- Prints FAIL lines and exits non-zero when a check fails.

local runtime_path = arg[1]
loadstring = loadstring or load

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

if failures > 0 then
  print(failures .. " check(s) failed")
  os.exit(1)
end
print("ok")
