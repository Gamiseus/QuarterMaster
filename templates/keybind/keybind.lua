-- Example Mod: answers the keybind in config.toml. Loaded by qm.toml.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

function ExampleMod.onPing()
  local x = love.mouse.getX() + player.screenx    -- screen position to map position
  local y = love.mouse.getY() + player.screeny
  print("[Example Mod] ping at", x, y)
end

-- An order: the selected soldiers move around the spot under the cursor, spread out, and stay
-- selected. In a battle only, not while paused or before the squad is off the boat.
function ExampleMod.onRally()
  if player.gameState ~= 0 or pause ~= 0 or player.landed ~= 1 then return end
  local x = love.mouse.getX() + player.screenx
  local y = love.mouse.getY() + player.screeny
  for _, s in ipairs(player.deployedTroops) do
    if s.selected and s.playerControlled == 1 and s.onFire <= 0 then
      s.targetx, s.targety = x + 50 - randNbr(100), y + 50 - randNbr(100)
      sanityCheck(s)                                     -- the game's: keeps the spot on the map
      if s.pinned == 0 then s.state = "idle" end
      s.stateTimer, s.targetPointer, s.temporaryStop = 0.3, 0, 0
    end
  end
end

return ExampleMod
