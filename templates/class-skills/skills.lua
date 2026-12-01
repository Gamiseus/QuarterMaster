-- Example Mod: class skills. Loaded by qm.toml.
-- In a Campaign battle, click a rifleman's portrait: the first skill is tungsten rounds, the
-- second a steadying buff, the third the light infantry's charge, and with all three a fourth,
-- Rally, sits above them. Gunners lose their third skill, snipers have head shots from level 1
-- and a steady aim, and medics get two new skills at levels 4 and 5.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

QM.Skills.add({
  class = "rifle",                    -- the class that gets the skill
  name = "Rally",
  description = "charge forward, as the light infantry do",
  icon = "example_mod_rally",         -- assets/sprites/example_mod_rally.png
  cooldown = 90,                      -- seconds before it is ready again
  use = function(soldier)
    buffer(soldier, "charge")         -- the game's own charge buff
    buffSound:clone():play()
  end,
})

-- Change a game skill: the riflemen's armour-piercing rounds, with a new name, icon and cooldown.
QM.Skills.set({ class = "rifle", slot = 1, name = "Tungsten rounds",
  description = "armour-piercing rounds, ready sooner", icon = "example_mod_tungsten", cooldown = 120 })

-- Give a game skill your own code: the riflemen's rifle grenade becomes a steadying buff.
QM.Skills.set({ class = "rifle", slot = 2, name = "Hold fast", description = "steady under fire",
  cooldown = 90, use = function(soldier)
    buffer(soldier, "hold fast")          -- the game's own buff
    buffSound:clone():play()
  end })

-- Another class's game skill: the riflemen's third is the light infantry's charge.
QM.Skills.set({ class = "rifle", slot = 3, game = "light:3" })

-- Remove a skill, and give another an earlier level.
QM.Skills.remove("gunner", 3)                               -- no incendiary rounds
QM.Skills.set({ class = "sniper", slot = 3, unlock = 1 })   -- head shots from the start

-- New skills, as many as you like, at skill levels past 3 too.
QM.Skills.add({ class = "medic", game = "officer:1", unlock = 4 })   -- the officer's rally

-- Buffs: numbers the game adds up on a soldier while they last. Medics inspire the soldiers
-- around them, and every sniper holds a steady aim but moves slower.
QM.Buffs.define("example_mod:inspired", { like = "rally", name = "Inspired", time = 20,
  damage_resist = 10, stack = false })
QM.Buffs.define("example_mod:steady", { skill_bonus = 5, move_bonus = -10 })
QM.Buffs.class("sniper", "example_mod:steady")          -- every sniper holds it

QM.Skills.add({ class = "medic", name = "Second wind", description = "allies near him take less damage",
  unlock = 5, cooldown = 60, use = function(soldier)
    QM.Buffs.near(soldier, "example_mod:inspired", 150, "allies")
    buffSound:clone():play()
  end })

-- Perks: a new one for riflemen and gunners, which holds the steady buff, and Avenger out of
-- the draw. Gaining the new one fills the soldier's morale.
QM.Perks.define("example_mod:party_member", { name = "Party Member", text = "Holds the line under fire.",
  icon = "example_mod_party", buff = "example_mod:steady", classes = { "rifle", "gunner" } })
QM.Perks.change("avenger", { remove = true })

QM.Events.on("perk_gained", function(soldier, id)
  if id == "example_mod:party_member" then soldier.morale = 100 end
end, "example_mod")

return ExampleMod
