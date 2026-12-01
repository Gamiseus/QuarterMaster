-- Example Mod: qm.toml adds this file to the end of the game's includes/urb_engine.lua.
-- Define functions here; code outside a function runs as the game file loads.

function exampleExtraFunction(dude)
  -- a helper the game's code or your patches can call
  return dude ~= nil and dude.health ~= nil and dude.health > 0
end
