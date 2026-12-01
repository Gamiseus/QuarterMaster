-- Example Mod: your own code. qm.toml loads it with the game and calls update every frame.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod      -- make it reachable from patches, keybinds and other mods

function ExampleMod.update(dt)
  -- runs every frame once hooked up in qm.toml
end

-- Wrap a game function: every text floating over a soldier is also printed to the log.
local original = floatyText            -- a game function: floatyText(dude, text)
function floatyText(dude, text)
  print("[Example Mod] " .. tostring(text))
  return original(dude, text)          -- always call the original
end

return ExampleMod
