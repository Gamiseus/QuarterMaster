-- Example Mod: changes kept to one game mode. Loaded by qm.toml.
-- ExampleMod.mode() says which mode the battle is in. One handler makes the M1 Carbine quiet in
-- advanced trench mode only, and a wrapper doubles the tactical points the game gives in the
-- commandos start mode.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

-- "campaign", "classic", "trench", "rush" or "event" (with the event's name).
function ExampleMod.mode()
  if player.gameType == 0 then return "campaign" end
  local sub = player.mnb2SubGame
  if sub == 8 then return "trench" end
  if sub == 99 then return "event", specialEvent end  -- and which event
  if sub == 9 then return "rush" end
  return "classic"                       -- Classic's other start modes: 0, 2 to 7
end

-- The M1 Carbine is quiet in advanced trench mode, and itself again after the battle.
QM.Events.on("battle_start", function()
  if ExampleMod.mode() == "trench" then
    QM.Weapons.set("m1Carbine", { suppressed = true })
  end
end, "example_mod")

QM.Events.on("battle_end", function()
  QM.Weapons.clear("m1Carbine")
end, "example_mod")

-- In the commandos start mode (sub-game 4), each tactical point the game gives counts twice.
local give_tp = giveTp
function giveTp(nbr, ...)
  if player.gameType == 1 and player.mnb2SubGame == 4 then
    nbr = nbr * 2
  end
  return give_tp(nbr, ...)              -- always call the original
end

return ExampleMod
