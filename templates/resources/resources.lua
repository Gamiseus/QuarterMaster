-- Example Mod: resources. Loaded by qm.toml.
-- The scouts get a sprint that costs stamina, the Allies' machine guns take one of the gunner's
-- rounds a shot, and the gunners get their rounds back at the start of each wave.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

-- A sprint for the scouts: faster for 8 seconds, for 40 stamina (refused when he has less).
QM.Skills.add({
  class = "scout",
  name = "Sprint",
  description = "Faster for 8 seconds. Costs 40 stamina.",
  icon = "example_mod_sprint",       -- assets/sprites/example_mod_sprint.png
  buff = { name = "Sprint", time = 8, move_bonus = 40 },
  cooldown = 20,
  cost = { stamina = 40 },
})

-- Each shot of these Allied machine guns takes one of the gunner's rounds; out of rounds, he
-- does not fire.
for _, tag in ipairs({ "bar", "bren", "m1919", "johnson" }) do
  QM.Weapons.set(tag, { cost = { rounds = 1 } })
end

-- Fresh rounds for every gunner as a wave starts.
QM.Events.on("wave_start", function(wave)
  for _, s in ipairs(player.deployedTroops) do
    if QM.Resources.has(s, "rounds") then
      QM.Resources.set(s, "rounds", 300)
    end
  end
end, "example_mod")

return ExampleMod
