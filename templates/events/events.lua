-- Example Mod: answers the game's events. Loaded by qm.toml.
-- Each handler prints to the log (the Mod Engine's Test run panel shows it). The third value
-- of QM.Events.on names the handler in the log if it ever fails. QM.Vehicles changes the
-- vehicles the game sends; qm.toml's [vehicles] does the same without code.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

QM.Events.on("battle_start", function()
  print("[Example Mod] a battle started")
end, "example_mod")

QM.Events.on("wave_start", function(wave)
  print("[Example Mod] wave " .. wave)
end, "example_mod")

QM.Events.on("game_saved", function(file)
  print("[Example Mod] the game saved " .. file)
end, "example_mod")

QM.Events.on("game_loaded", function(file)
  print("[Example Mod] the game loaded " .. file)
end, "example_mod")

QM.Events.on("vehicle_spawned", function(vehicle)
  print("[Example Mod] a " .. vehicle.tag .. " arrived with " .. vehicle.health .. " health")
end, "example_mod")

-- Every Axis soldier made from now on is a little tougher; bodies and crews stay as they are.
QM.Events.on("soldier_spawned", function(soldier, kind)
  if soldier.faction == "axis" and kind == "soldier" then
    soldier.health = soldier.health + 10
    soldier.maxHealth = soldier.maxHealth + 10
  end
end, "example_mod")

-- Vehicles: Tigers tougher, with more anti-tank explosions glancing off, Axis vehicles slower,
-- half the bikes swapped for Kubelwagens and half dropped, and a Sherman of your own as a new
-- battle starts.
QM.Vehicles.set("tiger", { stats = { health = { 400, 500 } }, deflect = 60 })
QM.Vehicles.set("axis", { scale = { speed = 0.9 } })     -- every Axis vehicle
QM.Vehicles.swap("bike", { kubel = 1, none = 1 })

QM.Events.on("battle_start", function()
  if player.missionTime ~= 0 then return end             -- a battle left earlier goes on
  local tank = QM.Vehicles.spawn("sherman", 400, 300)    -- one now, the game's way
  if tank then tank.callSign = "Cobra King" end
end, "example_mod")

-- Later in the battle, by its own clock (paused with the game): two minutes in, a half-track
-- comes up, and only once when the battle is left and resumed.
QM.Events.on("battle_start", function()
  local left = 120 - player.missionTime   -- a resumed battle has seconds behind it
  if left > 0 then
    QM.Events.after(left, function()
      spawnHalfTrack()
    end, "example_mod")
  end
end, "example_mod")

-- A battle condition of the mod's own: fog, with everything the game's Heavy Clouds does, and
-- the soldiers of both sides see less far.
QM.Conditions.define("example_mod:fog", { title = "FOG OF WAR",
  text = "Thick fog: nobody sees far.", like = { "heavy_clouds" }, weight = 2,
  bc_mods = { allies_detect = -30, axis_detect = -30 } })  -- condition_keys

QM.Events.on("condition_start", function(id)
  if id == "example_mod:fog" then print("[Example Mod] the fog rolls in") end
end, "example_mod")

-- Kills, promotions and results: a tally of the battle's kills by weapon, shown when it is won.
local tally = {}

QM.Events.on("battle_start", function()
  tally = {}
end, "example_mod")

QM.Events.on("soldier_killed", function(victim, killer, weapon)
  if victim.faction == "axis" and killer and killer.faction == "allied" then
    local key = weapon or "unknown"
    tally[key] = (tally[key] or 0) + 1
  end
end, "example_mod")

QM.Events.on("vehicle_destroyed", function(vehicle, killer, weapon)
  print("[Example Mod] a " .. vehicle.tag .. " was destroyed with " .. tostring(weapon))
end, "example_mod")

QM.Events.on("promoted", function(soldier, rank)
  print("[Example Mod] " .. soldier.name .. " is now rank " .. rank)
end, "example_mod")

QM.Events.on("battle_won", function(how)
  for weapon, n in pairs(tally) do
    print("[Example Mod] " .. n .. " killed with " .. weapon)
  end
end, "example_mod")

QM.Events.on("battle_lost", function(how)
  print("[Example Mod] the battle was lost: " .. how)
end, "example_mod")

-- Ordnance and civilians: where a mod's grenades, launcher rounds and drones go off (mortars,
-- artillery, air strikes and supply drops send no ordnance_blast), and a line on the screen
-- when an Allied soldier or vehicle kills a civilian.
QM.Events.on("ordnance_blast", function(id, x, y)
  print("[Example Mod] " .. id .. " went off at " .. math.floor(x) .. ", " .. math.floor(y))
end, "example_mod")

QM.Events.on("civilian_killed", function(civilian, killer, how)
  if killer and killer.faction == "allied" then
    anounceStuff("A CIVILIAN WAS KILLED (" .. how .. ")")
  end
end, "example_mod")

return ExampleMod
