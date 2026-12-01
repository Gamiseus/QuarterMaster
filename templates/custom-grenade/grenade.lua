-- Example Mod: a grenade and a rifle grenade. Loaded by qm.toml.
-- In a Campaign battle, the light infantry's second skill throws the grenade and the riflemen's
-- second skill fires the rifle grenade; Axis soldiers fire it in place of their own.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

QM.Explosions.register({
  id = "example_mod:blast",
  based_on = "frag",                 -- the frag grenade's numbers, then these
  fragRadius = 150,
  fragDamage = 75,
})

ExampleMod.grenade = QM.Ordnance.register({
  id = "example_mod:grenade",
  sprite = "example_mod_grenade",    -- assets/sprites/example_mod_grenade.png
  explosion = "example_mod:blast",
  range = 1000,                      -- the farthest a soldier throws it
  cooldown = 120,                    -- seconds before the skill is ready again
  skill = { class = "light", slot = 2 },   -- the light infantry's second skill throws it
})

QM.Explosions.register({
  id = "example_mod:rifle_blast",
  based_on = "rifle_grenade",             -- the game's rifle grenade numbers, then these
  fragRadius = 140,
})

ExampleMod.rifleGrenade = QM.Ordnance.register({
  id = "example_mod:rifle_grenade",
  kind = "rifle",                         -- fired from a rifle, as the game's rifle grenade
  sprite = "example_mod_rifle_grenade",   -- assets/sprites/example_mod_rifle_grenade.png
  explosion = "example_mod:rifle_blast",
  skill = { class = "rifle", slot = 2 },  -- the riflemen's rifle grenade skill fires it
  replaces = "rifle_grenade", sides = "axis",   -- and Axis soldiers fire it instead of theirs
})

return ExampleMod
