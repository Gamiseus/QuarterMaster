-- The Mod Engine's Vehicles view, in action: a vehicle's turrets stepped against target markers
-- by QM.Vehicles (vehicles_runtime.lua, the code the game runs), and the game's own turret by
-- copies of the game's code (below; vehicle_run::the_game_copies_match_the_decompile keeps them
-- the game's). The service puts RUN (data only: the vehicle, its turrets, the markers) at the
-- top and the runtime at the marker line below. Returns the frames as lines of numbers.
local said = {}
love = { timer = { getTime = function() return 0 end } }
player = { deployedVehicles = {}, deployedTroops = {} }
QM = { Log = { warn = function(_, text) said[#said + 1] = tostring(text) end } }
function standarize() end
--RUNTIME--
local V = QM.Vehicles
local atan2 = math.atan2 or math.atan

-- game copy: turretManned (begin)
function turretManned(veh)
  if(veh.armor == 2 and veh.tag ~= "greyHound" and veh.tag ~= "flakPanzer" and veh.tag ~= "sdkfz" and veh.tag ~= "sdkfz222") then
    return true
  elseif(veh.armor == 2 and (veh.tag == "greyHound" or veh.tag == "m20" or veh.tag == "flakPanzer" or veh.tag == "sdkfz" or veh.tag == "sdkfz222")) then
    if(veh.gunner > 0) then
      return true
    end
    if(veh.tag == "greyHound" or veh.tag == "m20") then
      if(veh.gunner + veh.driver > 0) then
        return true
      end
    end
  elseif(veh.armor == 1 and (veh.tag ~= "pak38" or veh.tag ~= "pak88" or veh.tag ~= "pak36" or veh.tag ~= "flak30" or veh.tag ~= "m5")) then
    if(veh.gunner > 0 or (veh.tag == "m10" and (veh.gunner + veh.driver) > 0)) then
      return true
    end
  end
  return false
end
-- game copy: turretManned (end)

-- game copy: cone (begin)
function turretConeOfVision(watcher, watchee, fov)
  if(watcher ~= nil and watchee ~= nil) then 
    bearToEnemy = math.deg(math.atan2(watchee.y -watcher.y, watchee.x-watcher.x))-90
    if(bearToEnemy < 0) then
      bearToEnemy =  bearToEnemy + 360
    end
    --print("bearing to enemy is  "..bearToEnemy)
    curBear = math.deg(watcher.turretCurrentAngle)
    if(curBear < 0) then
      curBear =  curBear + 360
    end
    local maluses = 0
    if(math.abs(curBear - bearToEnemy) < fov) then 
      --print("Sees the enemy "..watchee.id.."!!")
      return true
    end
  end
  return false
end
-- game copy: cone (end)

-- Whether the vehicle has a main cannon, as the game asks before its main gun fires.
local function has_cannon(veh)
-- game copy: cannon (begin)
      if(veh.tag ~= "jeep" and veh.tag ~= "sdkfz" and veh.tag ~= "halfTrack" and veh.tag ~= "kubel" and veh.tag ~= "zb60" and veh.tag ~= "m20" and veh.tag ~= "m2hb" and veh.tag ~= "benz" and veh.tag ~= "bofor" and veh.tag ~= "flak30" and veh.tag ~= "sdkfz222" and veh.tag ~= "flak38" and veh.tag ~= "flakPanzer") then 
-- game copy: cannon (end)
    return true
  end
  return false
end

-- How the game sets the turret's aim at a vehicle, tgt (urb_engine.lua): with the gunner in, but
-- for two vehicles.
local function game_aim_vehicle(veh, tgt)
-- game copy: aim vehicle (begin)
      if(veh.turret == 1 and (veh.gunner > 0 or (veh.tag == "bofor" and veh.gunner + veh.driver > 0) or (veh.tag == "m10" and veh.gunner + veh.driver > 0))) then
        veh.turretTargetAngle = math.atan2(veh.y -(tgt.y), veh.x-(tgt.x)) + 1.5
        if(math.deg(veh.turretTargetAngle) < 0) then
          veh.turretTargetAngle = veh.turretTargetAngle + math.rad(360)
        end
        if(math.deg(veh.turretTargetAngle) > 360) then
          veh.turretTargetAngle = veh.turretTargetAngle - math.rad(360)
        end
-- game copy: aim vehicle (end)
    return true
  end
  return false
end

-- How the game sets the turret's aim at a soldier, tgt (urb_engine.lua).
local function game_aim(veh, tgt)
-- game copy: aim (begin)
    if(veh.turret == 1 and veh.gunner+veh.driver > 0) then
      veh.turretTargetAngle = math.atan2(veh.y -(tgt.y), veh.x-(tgt.x)) + 1.5
      if(math.deg(veh.turretTargetAngle) < 0) then
        veh.turretTargetAngle = veh.turretTargetAngle + math.rad(360)
      end
      if(math.deg(veh.turretTargetAngle) > 360) then
        veh.turretTargetAngle = veh.turretTargetAngle - math.rad(360)
      end
      if(math.deg(veh.turretCurrentAngle) < 0) then
        veh.turretCurrentAngle = veh.turretCurrentAngle + math.rad(360)
      end
      if(math.deg(veh.turretTargetAngle) > 360) then
        veh.turretCurrentAngle = veh.turretCurrentAngle - math.rad(360)
      end
      math.deg(veh.turretCurrentAngle)
-- game copy: aim (end)
  end
end

-- How the game turns the turret each frame (ai.lua, vehicleUpdate).
local function game_turn(veh, dt)
-- game copy: turn (begin)
      local turretMoving = 0
      local dAngle = 0
      local currentRotation = 0
      local v = veh
      if v.turret == 1 and turretManned(v) then
          local current = v.turretCurrentAngle or 0        -- radians
          local target  = v.turretTargetAngle or 0         -- radians

          -- normalize current into [-pi, pi] just to keep numbers sane
          current = ((current + math.pi) % (2 * math.pi)) - math.pi
          target  = ((target  + math.pi) % (2 * math.pi)) - math.pi

          -- shortest signed angle from current -> target, in [-pi, pi]
          local diff = ((target - current + math.pi) % (2 * math.pi)) - math.pi

          -- how much we can move this frame (radians)
          local maxStep = v.turretSpeed * dt

          if math.abs(diff) > math.rad(1) then   -- 1 degree tolerance
              local step
              if math.abs(diff) <= maxStep then
                  step = diff                    -- we can reach the target this frame
              else
                  step = (diff > 0 and maxStep) or -maxStep
              end

              v.turretCurrentAngle = current + step
              turretMoving = 1
          else
              -- close enough, snap / stay
              v.turretCurrentAngle = target
          end
      end
-- game copy: turn (end)
  return turretMoving
end

local function wrap_pi(a) return (a + math.pi) % (2 * math.pi) - math.pi end
local function num(x) return string.format("%.4f", x) end

V.set(RUN.tag, { turrets = RUN.turrets }, "preview")
local foe = RUN.side == "allied" and "axis" or "allied"
local speed, armor = RUN.turret_speed, RUN.armor
local start = math.rad(RUN.hull + RUN.turret)
local veh = { tag = RUN.tag, faction = RUN.side, x = 0, y = 0, rotation = math.rad(RUN.hull),
  health = 100, dead = 0, noFireTimer = 0, turret = RUN.game_turret and 1 or 0, secondTurret = 0,
  turretCurrentAngle = start, turretTargetAngle = start, turretSpeed = speed, armor = armor,
  gunner = RUN.gunner and 1 or 0, driver = RUN.driver and 1 or 0 }
player.deployedVehicles = { veh }

-- The markers are enemies on the field, so a turret that cannot take its own may turn to
-- another, as in a battle. One per turret: each is ordered at its own (QM.Vehicles.aim). One
-- shared: none is ordered, and each picks as the runtime picks.
local markers, own, game_marker = {}, {}, nil
for i, m in ipairs(RUN.markers) do
  local u = { x = m.x, y = m.y, faction = foe, health = 100, dead = 0, qmMarker = i }
  markers[i] = u
  local list = RUN.vehicles and player.deployedVehicles or player.deployedTroops
  list[#list + 1] = u
end
for i, m in ipairs(RUN.markers) do
  if m.of == nil or m.of == "turret" then game_marker = game_marker or markers[i] end
  if m.of ~= nil and m.of ~= "turret" then own[m.of] = markers[i] V.aim(veh, m.of, markers[i]) end
end
local shared = RUN.markers[1] and RUN.markers[1].of == nil and markers[1] or nil

local list = V.turret_list(veh) or {}
V.turrets(veh)
local st = V.tstate[veh]
for id, d in pairs(RUN.turned) do
  if st.by[id] then st.by[id].rel = math.rad(d) end
end
-- Carried on from the last run: the clock, and where each gun is in its bursts and rounds.
local carry = RUN.carry or {}
V.ttime = carry.time or 0
for id, g in pairs(carry.guns or {}) do
  local ts = st.by[id]
  if ts then ts.left, ts.next, ts.ammo = g.left, g.next, g.ammo end
end
local index = {}
for i, t in ipairs(RUN.turrets) do index[t.id] = i end

local fired = {}
V.turret_shot = function(_, c) fired[c.id] = true return true end

local out = {}
local dt = 1 / 30
for _ = 1, math.max(1, math.floor(RUN.seconds / dt + 0.5)) do
  V.ttime = V.ttime + dt
  -- The game checks its main gun's lock as it aims. At a soldier both angles were just put into 0
  -- to 360 there; at a vehicle only the aim's was, and its turn leaves the turret's within -180
  -- to 180, so the game never locks on a vehicle to its right.
  local locked = 0
  if veh.turret == 1 and game_marker then
    local aims = true
    if RUN.vehicles then aims = game_aim_vehicle(veh, game_marker) else game_aim(veh, game_marker) end
    if aims and turretManned(veh) and has_cannon(veh) and math.abs(math.deg(veh.turretTargetAngle) - math.deg(veh.turretCurrentAngle)) < 1 then locked = 1 end
  end
  if veh.turret == 1 then game_turn(veh, dt) end
  fired = {}
  if #list > 0 then V.step_turrets(veh, list, dt) end
  -- The game's turret: its marker in the coax's cone (15 degrees, 5 at a vehicle) with the
  -- gunner in; and its main gun within a degree of its aim, when it has one (above).
  local sights = 0
  if veh.turret == 1 and game_marker and turretManned(veh) then
    if veh.gunner > 0 and turretConeOfVision(veh, game_marker, RUN.vehicles and 5 or 15) then sights = 1 end
  end
  out[#out + 1] = "F " .. num(math.deg(veh.turretCurrentAngle) - RUN.hull) .. " " .. sights .. " " .. locked
  for _, c in ipairs(list) do
    local ts = st.by[c.id]
    out[#out + 1] = "T " .. index[c.id] .. " " .. num(math.deg(ts.rel)) .. " "
      .. (ts.target and ts.target.qmMarker or 0) .. " " .. (fired[c.id] and 1 or 0) .. " " .. (ts.ammo or -1)
  end
end
out[#out + 1] = "C " .. num(V.ttime)
for _, c in ipairs(list) do
  local ts = st.by[c.id]
  if c.gun then
    out[#out + 1] = "K " .. index[c.id] .. " " .. (ts.left or 0) .. " " .. num(ts.next or 0) .. " " .. (ts.ammo or -1)
  end
end

-- Why a turret does not hold the marker meant for it, by the runtime's own numbers.
local function why(c, ts, m)
  local dx, dy = m.x - ts.x, m.y - ts.y
  if dx * dx + dy * dy > c.range * c.range then return "range" end
  if c.targets ~= "any" and (c.targets == "vehicles") ~= (RUN.vehicles == true) then return "kind" end
  local rel = wrap_pi(atan2(ts.y - m.y, ts.x - m.x) + math.pi / 2 - ts.rest)
  if c.aims == "target" then
    if c.arc and (rel < c.arc[1] or rel > c.arc[2]) then return "arc" end
  elseif c.gun and c.gun.flame then
    if not V.bears(ts, c.gun, m) then return "cone" end
  elseif math.abs(rel) > (c.gun and c.gun.cone or 0) then
    return "cone"
  end
  return "none"
end
for _, c in ipairs(list) do
  local ts = st.by[c.id]
  local m = own[c.id] or shared
  if c.aims == "target" or c.gun then
    if m and ts.target ~= m then
      out[#out + 1] = "R " .. index[c.id] .. " " .. why(c, ts, m)
    elseif ts.target and c.gun and not V.can_fire(veh, c.gun.crew) then
      out[#out + 1] = "R " .. index[c.id] .. " gunner"
    end
  end
end
if veh.turret == 1 and game_marker then
  if veh.gunner + veh.driver <= 0 then out[#out + 1] = "G crew"
  elseif not turretManned(veh) then out[#out + 1] = "G unmanned"
  elseif RUN.vehicles and not game_aim_vehicle(veh, game_marker) then out[#out + 1] = "G gunner" end
end
for _, w in ipairs(said) do out[#out + 1] = "W " .. w:gsub("[\r\n]", " ") end
return table.concat(out, "\n")
