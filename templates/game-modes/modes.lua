-- Example Mod: changes kept to one game mode. Loaded by qm.toml.
-- QM.Mode.name() says which mode the battle is in. One handler makes the M1 Carbine quiet in
-- Trench mode only, and a wrapper doubles the tactical points given through giveTp in
-- Special operation.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

-- The M1 Carbine is suppressed in Trench mode, and itself again after the battle.
QM.Events.on("battle_start", function()
  if QM.Mode.name() == "trench" then
    QM.Weapons.set("m1Carbine", { suppressed = true })
  end
end, "example_mod")

QM.Events.on("battle_end", function()
  QM.Weapons.clear("m1Carbine")
end, "example_mod")

-- In Special operation, each tactical point given through giveTp counts twice.
local give_tp = giveTp
function giveTp(nbr, ...)
  if QM.Mode.name() == "special_operation" then
    nbr = nbr * 2
  end
  return give_tp(nbr, ...)              -- always call the original
end

return ExampleMod
