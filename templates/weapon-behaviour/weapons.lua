-- Example Mod: weapon behaviour. Loaded by qm.toml.
-- In a battle, a soldier with an M1 Carbine or a Sten under the stealth or camo buff can fire
-- without always giving himself away, and sees through smoke and at night; a PzB 39 smashes the
-- cover it hits, and its hits on vehicles burst like the Boys rifle's. The M1 has a bayonet, and
-- the M1919 damages armoured cars.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

-- A kind with the IR StG 44's night sight and the Sten Mk VI's quiet shots.
QM.Weapons.kind("night_raider", { night_sight = true, suppressed = true, reveal_chance = 2 })

-- The game's M1 Carbine and Sten get it.
QM.Weapons.set("m1Carbine", { kind = "night_raider" })
QM.Weapons.set("sten", { kind = "night_raider", tracer = "red" })

-- The PzB 39 smashes cover, and its hits on vehicles burst like the Boys rifle's.
QM.Weapons.set("pz39", { heavy_hits = true, vehicle_burst = "flakExplosion" })

-- The M1's bayonet, and an M1919 that hurts armoured cars: 4 to 12 a hit on armour 1, 2 on a Puma.
QM.Weapons.set("m1", { melee_damage = { 5, 25 }, melee_skill = 5 })
QM.Weapons.set("m1919", { vehicle_damage = { armor_1 = { 4, 12 }, puma = 2 } })

return ExampleMod
