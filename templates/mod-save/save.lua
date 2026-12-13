-- Example Mod: values kept in the save with QM.Save. Loaded by qm.toml.
-- A count of the Axis soldiers the squad has killed, over every battle on this save slot, and a
-- record of the battles won and how, with the count shown after each battle. The values go with
-- the slot's save: another slot keeps its own, and the launcher's Saves screen lists them under
-- Mod data.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

QM.Events.on("soldier_killed", function(victim, killer, weapon)
  if victim.faction == "axis" and killer and killer.faction == "allied" then
    local kills = QM.Save.get("example_mod", "kills") or 0
    QM.Save.set("example_mod", "kills", kills + 1)
  end
end, "example_mod")

QM.Events.on("battle_won", function(how)
  local record = QM.Save.get("example_mod", "record") or { wins = 0, by = {} }
  record.wins = record.wins + 1
  record.by[how] = (record.by[how] or 0) + 1
  QM.Save.set("example_mod", "record", record)   -- get gives a copy, so set it again
end, "example_mod")

QM.Events.on("game_loaded", function(file)
  print("[Example Mod] kills on this slot so far: " .. (QM.Save.get("example_mod", "kills") or 0))
end, "example_mod")

-- The count on the screens after a battle, under MISSION SUCCESSFUL or under the tip.
QM.Debrief.add("example_mod", function(result)
  local kills = QM.Save.get("example_mod", "kills") or 0
  if result.won then
    return "AXIS SOLDIERS KILLED ON THIS SLOT: " .. kills
  end
  return { "THE SQUAD IS LOST.", "AXIS SOLDIERS IT KILLED: " .. kills }
end)

-- Start the count again, from a keybind of your own for example (template keybind).
function ExampleMod.resetCount()
  QM.Save.set("example_mod", "kills", nil)       -- nil removes a value
end

return ExampleMod
