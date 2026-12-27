-- Example Mod: changes wounds and hits on vehicles, and gives some of its own, with QM.Damage. Loaded by qm.toml.
-- Change first: who wears the vest, what it lets through, and what the poison takes.
-- Wiki: https://gamiseus.github.io/wiki/events-saves-and-the-ai/#wounds-qmdamage

-- A vest: half the damage of shots and fragments.
QM.Damage.on(function(soldier, amount, source)
  if soldier.exampleVest and (source.kind == "shot" or source.kind == "blast") then return amount / 2 end
end, "example_mod")

-- The player's soldiers wear it from the start of a battle.
QM.Events.on("battle_start", function()
  for _, soldier in ipairs(player.deployedTroops) do
    if soldier.playerControlled == 1 then soldier.exampleVest = true end
  end
end, "example_mod")

-- Poison: whoever a sniper hits loses 5 health a second for ten seconds. If he dies of it, the
-- sniper is the killer and the poison is the weapon.
local function poison(soldier, by, seconds)
  QM.Events.after(1, function()
    if soldier.dead == 1 then return end
    QM.Damage.deal(soldier, 5, { kind = "example_mod_poison", by = by })
    if seconds > 1 then poison(soldier, by, seconds - 1) end
  end, "example_mod")
end

QM.Damage.on(function(soldier, amount, source)
  if source.kind == "shot" and source.by and source.by.spec == "sniper" then poison(soldier, source.by, 10) end
end, "example_mod")

-- Each vehicle can take 100 damage on a shield first. What the shield stops does nothing else either.
QM.Damage.on_vehicle(function(vehicle, amount, source)
  local left = vehicle.exampleShield or 100
  if left <= 0 then return end
  vehicle.exampleShield = left - amount
  if amount <= left then return false end
  return amount - left
end, "example_mod")

QM.Events.on("soldier_killed", function(victim, killer, weapon)
  if weapon == "example_mod_poison" then
    print("[Example Mod] " .. tostring(victim.name) .. " died of poison from " .. tostring(killer and killer.name))
  end
end, "example_mod")
