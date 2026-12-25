-- Example Mod: values kept in the save with QM.Save. Loaded by qm.toml.
-- A count of the Axis soldiers your side has killed, over every battle in this save, and a
-- record of the battles won and how, with the count shown after each battle, and a ribbon at 500
-- kills. Each slot has three saves with values of their own: the Campaign's, the one Classic and
-- Trench mode share, and Mazocore's. The battle's end, its lines and the ribbon all go by the save
-- the battle was fought in. The launcher's Saves screen lists the values under Mod data.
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

-- The wins of every mode and profile on this save slot, counted together.
QM.Events.on("battle_won", function()
  local slot = QM.Save.shared("example_mod")
  slot.set("wins", (slot.get("wins") or 0) + 1)
end, "example_mod")

QM.Events.on("game_loaded", function(file)
  print("[Example Mod] kills in this save so far: " .. (QM.Save.get("example_mod", "kills") or 0))
end, "example_mod")

-- The count on the screens after a battle, under MISSION SUCCESSFUL or under the tip.
QM.Debrief.add("example_mod", function(result)
  local kills = QM.Save.get("example_mod", "kills") or 0
  if result.won then
    return "AXIS SOLDIERS KILLED ON THIS SLOT: " .. kills
  end
  return { "THE SQUAD IS LOST.", "AXIS SOLDIERS IT KILLED: " .. kills }
end)

-- A ribbon of the mod's own, given once the squad on this slot has killed 500 Axis soldiers.
QM.Ribbons.define("example_mod:five_hundred", {
  name = "Five Hundred",
  text = "500 Axis soldiers killed on one save slot.",
  image = "example_mod_five_hundred",   -- assets/sprites/example_mod_five_hundred.png, 75 by 28
})

QM.Events.on("battle_end", function()
  if (QM.Save.get("example_mod", "kills") or 0) >= 500 then
    QM.Ribbons.give("example_mod:five_hundred")   -- false, and nothing shown, once it's had
  end
end, "example_mod")

-- Start the count again, from a keybind of your own for example (template keybind).
function ExampleMod.resetCount()
  QM.Save.set("example_mod", "kills", nil)       -- nil removes a value
end

return ExampleMod
