-- Example Mod: a mortar, a barrage, an air strike, a supply drop and commander abilities. Loaded by qm.toml.
-- In a Campaign battle the riflemen's third skill fires four heavy mortar rounds where you click,
-- and Axis mortar men fire them too. With all three skills, an officer calls in eight heavy
-- shells, a radio operator three heavy bombs, and a medic a crate of med packs and rations,
-- each as a fourth skill.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

QM.Explosions.register({
  id = "example_mod:heavy_shell",
  based_on = "artillery",                 -- the game's artillery shell, then these
  fragRadius = 150,
})

-- A mortar: the riflemen fire it with their third skill (the game's mortar), and the Axis
-- mortar men fire it too.
ExampleMod.mortar = QM.Ordnance.register({
  id = "example_mod:heavy_mortar",
  kind = "mortar",
  explosion = "hvyExplosion",             -- the game's heavy mortar
  shots = 4,                              -- rounds each time the skill fires it
  skill = { class = "rifle", slot = 3 },
  replaces = "mortar", sides = "axis",
})

-- A barrage the officers call in where you click, as their fourth skill.
ExampleMod.barrage = QM.Ordnance.register({
  id = "example_mod:barrage",
  kind = "artillery",
  name = "Heavy barrage",
  description = "eight heavy shells where you click",
  icon = "example_mod_barrage",           -- assets/sprites/example_mod_barrage.png
  explosion = "example_mod:heavy_shell",
  shots = 8,
  skill = { class = "officer", slot = 4 },
})

QM.Explosions.register({
  id = "example_mod:big_bomb",
  based_on = "bomb",                      -- the game's bomber's bomb, then these
  blastRadius = 150,
})

-- A bomber run the radio operators call in where you click, as their fourth skill.
ExampleMod.bombers = QM.Ordnance.register({
  id = "example_mod:bombers",
  kind = "airstrike",
  name = "Bomber run",
  description = "three heavy bombs where you click",
  explosion = "example_mod:big_bomb",
  shots = 3,                              -- bombs
  spread = 150,                           -- how far each lands from the spot
  interval = 0.5,                         -- seconds between them
  skill = { class = "comms", slot = 4 },
})

-- A supply drop the medics call in, as their fourth skill.
ExampleMod.medicalDrop = QM.Ordnance.register({
  id = "example_mod:medical_drop",
  kind = "drop",
  name = "Medical drop",
  description = "a crate of med packs and rations where you click",
  contents = { "loot_medPack", "loot_ration" },
  shots = 4,                              -- items in the crate
  skill = { class = "medic", slot = 4 },
})

-- Commander abilities: a rocket barrage card, a radio check that is all Lua, and the game's
-- spotter plane offered more often.
ExampleMod.rockets = QM.Ordnance.register({
  id = "example_mod:rockets",
  kind = "artillery",
  explosion = "artyExplosion",
  shots = 12,
  spread = 300,
  interval = 0.2,
})

QM.Abilities.define("example_mod:rockets", { name = "Rocket barrage",
  text = "12 rockets on the spot you click, 4 more for each tier.", icon = "example_mod_rockets",
  ordnance = "example_mod:rockets", per_rarity = { shots = 4 } })

QM.Abilities.define("example_mod:radio_check", { name = "Radio check", cooldown = 300,
  use = function(slot, rarity)
    anounceStuff("All stations, radio check. Rarity " .. rarity)
    return true                           -- false: not used, no cooldown
  end })

QM.Abilities.change("spotter_plane", { weight = 3 })   -- offered three times as often

return ExampleMod
