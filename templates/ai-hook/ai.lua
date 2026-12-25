-- Example Mod: the AI hook. Loaded by qm.toml.
-- In a battle, Axis snipers pick out an Allied officer or radioman they can see and stay where
-- they are to shoot him; Axis officers stop to watch when the Allies come close; at the start of
-- each wave a few Axis riflemen rush the nearest Allied soldier; Axis tanks go for the nearest
-- Allied vehicle.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

local function alive(e, least) return e.dead ~= 1 and e.health > (least or 0) end

-- Snipers: once a second, an officer or a radioman in sight, held for 20 s.
QM.AI.on({ side = "axis", class = "sniper" }, function(s)
  local now = QM.AI.order(s)
  if now and now.target then return end
  for _, e in ipairs(player.deployedTroops) do
    if e.faction == "allied" and (e.spec == "officer" or e.spec == "comms") and alive(e, 10) and los3(s, e) then   -- at 10 health he is down
      QM.AI.target(s, e)
      QM.AI.hold(s, 20)
      return
    end
  end
end, 1)

-- Officers: an Ally within 400 px, and he watches for 3 s (he does not fire meanwhile).
QM.AI.on({ side = "axis", class = "officer" }, function(s)
  if QM.AI.order(s) then return end
  for _, e in ipairs(player.deployedTroops) do
    if e.faction == "allied" and alive(e, 10) and (e.x - s.x) ^ 2 + (e.y - s.y) ^ 2 < 400 ^ 2 then
      QM.AI.state(s, "observe", 3)
      return
    end
  end
end)

-- Tanks: the nearest Allied vehicle, looked for every 2 s.
QM.AI.vehicle({ side = "axis" }, function(v)
  local best, bd
  for _, e in ipairs(player.deployedVehicles) do
    if e.faction == "allied" and alive(e) then
      local d = (e.x - v.x) ^ 2 + (e.y - v.y) ^ 2
      if not best or d < bd then best, bd = e, d end
    end
  end
  if best then QM.AI.target(v, best) end
end, 0.5)

-- Smoke doesn't stop the eyes of Axis snipers.
QM.AI.on_sight(function(from, to)
  if from.faction == "axis" and from.spec == "sniper" then return "through_smoke" end
end, "example_mod")

-- A rush: at each wave, every fourth Axis rifleman runs at the nearest Ally, not stopping.
QM.Events.on("wave_start", function(wave)
  local n = 0
  for _, s in ipairs(player.deployedTroops) do
    if s.faction == "axis" and (s.spec == "" or s.spec == "rifle") and alive(s, 10) then
      n = n + 1
      if n % 4 == 0 then
        local best, bd
        for _, e in ipairs(player.deployedTroops) do
          if e.faction == "allied" and alive(e, 10) then
            local d = (e.x - s.x) ^ 2 + (e.y - s.y) ^ 2
            if not best or d < bd then best, bd = e, d end
          end
        end
        if best then QM.AI.move(s, best.x, best.y, true) end
      end
    end
  end
end, "example_mod")

-- A section: at each wave, up to seven soldiers go on together in formation, and hold their
-- fire until they are shot at.
QM.Events.on("wave_start", function()
  local men = {}
  for _, s in ipairs(player.deployedTroops) do
    if #men < 7 and s.faction == "axis" and s.spec ~= "sniper" and alive(s) and not QM.Formations.of(s) then
      men[#men + 1] = s
    end
  end
  if #men > 2 then
    QM.Formations.form(men, "example_section", { x = men[1].x - 1200, y = men[1].y, fire = "return" })
  end
end, "example_mod")

return ExampleMod
