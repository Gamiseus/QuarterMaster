-- QuarterMaster: combat events (QM.Events, feature combat_events)
--   soldier_killed(victim, killer, weapon)   a soldier of either side dies
--   vehicle_destroyed(vehicle, killer, weapon)
--   promoted(soldier, rank)                  the player promotes a soldier
--   skill_level(soldier, level)              the player gives a soldier his next skill level
--   battle_won(how), battle_lost(how)        a battle ends with a result, before battle_end; after
--                                            a Classic battle `player` is still the battle's
-- killer is the soldier or vehicle that did the last damage (nil when none did, as a mine).
-- weapon is the killer's weapon tag, an ordnance id, "explosion", "vehicle_gun", "melee",
-- "bleed" or "fire", or what a mod gave QM.Damage.deal or kill; nil when the game's code gave
-- no cause.
-- QuarterMaster wraps the game's damage functions once a mod listens for one of these, and
-- remembers the last hit on each soldier and vehicle: the game often lets a soldier die on
-- the frame after the hit, when its update calls death(). A wounded soldier who loses health
-- with no damage running is bleeding, from the wound's maker. A soldier taken off the field
-- (crewing a vehicle, leaving the map's edge) is not a death; a crew member killed in a
-- vehicle is, and so is the body the game puts down for a crew member it has no soldier for.
do
  local E = _G.QM and _G.QM.Events
  if E and not E.combat then
    local C = { installed = false, seq = 0 }
    E.combat = C
    local weak = { __mode = "k" }
    C.last = setmetatable({}, weak)  -- soldier or vehicle -> { killer, weapon, seq }
    C.lastH = setmetatable({}, weak) -- its health just after that damage
    C.done = setmetatable({}, weak)  -- already told dead (or destroyed)
    C.alive = setmetatable({}, weak) -- seen alive on the last frame
    C.over = setmetatable({}, weak)  -- a cause for one soldier while a melee runs
    C.cause = nil                    -- the cause while a game damage function runs
    C.shooter = nil                  -- the shooter a gun's hit passes, while it runs
    C.NAMES = { soldier_killed = true, vehicle_destroyed = true, promoted = true,
      skill_level = true, battle_won = true, battle_lost = true }
    -- The game's queued gun hits: (x, y, rotation, shooter) -> createExplosion(tag, x, y, rotation).
    C.HITS = { "bazookaHit", "bazookaHit2", "shrekHit", "pakHit", "boforHit", "brestHit", "stugHit",
      "nebelHit", "tigerHit", "pantherHit", "stuartHit", "pumaHit", "greyHit" }
    local unpack = table.unpack or unpack

    local function wrap(name, make)
      if type(rawget(_G, name)) ~= "function" then return false end
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then w(name, make) else rawset(_G, name, make(rawget(_G, name))) end
      return true
    end

    local function list(key)
      local p = rawget(_G, "player")
      local t = type(p) == "table" and p[key]
      return type(t) == "table" and t or {}
    end

    -- A soldier off the field: crewing a vehicle or gone past the map's edge.
    local function offField(d) return d.x == 10000 and d.y == 10000 end

    local function weaponOf(u)
      local w = type(u) == "table" and u.weapon
      if type(w) == "table" and type(w.tag) == "string" then return w.tag end
      return nil
    end

    -- A soldier or vehicle. The game's Campaign memorial queues a copy of the shooter for a
    -- launcher's or gun's hit (CampaignMemorial.launch: id, faction, tag and place, no health):
    -- the live one with that id, if it is still there.
    local function unit(t)
      if type(t) ~= "table" or t.faction == nil then return nil end
      -- Whoever fires an ordnance from a vehicle's gun stands for the vehicle.
      if type(t.qmVehicle) == "table" then return t.qmVehicle end
      if t.health == nil and t.id ~= nil then
        for _, key in ipairs(t.vehicle and { "deployedVehicles" } or { "deployedTroops", "deployedVehicles" }) do
          for _, u in ipairs(list(key)) do
            if u.id == t.id and u.faction == t.faction then return u end
          end
        end
      end
      return t
    end

    function C.newCause(killer, weapon)
      C.seq = C.seq + 1
      return { killer = unit(killer), weapon = weapon, seq = C.seq }
    end

    -- The cause of the last damage on u, unless a newer one was kept already.
    local function keep(u, cause)
      if C.done[u] then return end
      local l = C.last[u]
      if cause and (l == nil or l.seq < cause.seq) then C.last[u] = cause end
    end

    -- Told once, then forgotten: two who killed each other would keep one another in memory.
    local function last_of(u)
      local l = C.last[u]
      C.last[u], C.lastH[u] = nil, nil
      return l
    end

    function C.killed(d)
      if C.done[d] then return end
      C.done[d], C.alive[d] = true, nil
      local l = last_of(d)
      E.emit("soldier_killed", d, l and l.killer, l and l.weapon)
    end

    function C.destroyed(v)
      if C.done[v] then return end
      C.done[v], C.alive[v] = true, nil
      local l = last_of(v)
      E.emit("vehicle_destroyed", v, l and l.killer, l and l.weapon)
    end

    -- Each soldier's and vehicle's state before a damage function runs. `only`, when given,
    -- is the soldiers to watch; otherwise every soldier and vehicle.
    local function snapshot(only)
      local s = { u = {}, h = {}, d = {}, off = {}, troop = {}, troops = 0 }
      local function add(u, troop)
        if type(u) ~= "table" then return end
        local i = #s.u + 1
        s.u[i], s.h[i], s.d[i], s.off[i], s.troop[i] = u, tonumber(u.health) or 0, u.dead, offField(u), troop
      end
      if only then
        for _, u in ipairs(only) do add(u, true) end
      else
        local troops = list("deployedTroops")
        s.troops = #troops
        for _, u in ipairs(troops) do add(u, true) end
        for _, v in ipairs(list("deployedVehicles")) do add(v, false) end
        s.all = true
      end
      return s
    end

    -- After the damage function: keep its cause on whoever lost health or died, and tell each
    -- death. New soldiers put down dead were crew the game had no soldier for.
    local function settle(s, cause)
      for i, u in ipairs(s.u) do
        local c = C.over[u] or cause
        local h = tonumber(u.health) or 0
        local isTroop = s.troop[i]
        local died
        if isTroop then
          died = (s.d[i] == 0 and u.dead == 1 and not offField(u))
            or (s.off[i] and not offField(u) and u.dead == 1 and h <= 0)
        else
          died = s.d[i] == 0 and u.dead == 1
        end
        -- A vehicle with no health left dies of what took it, not of the blast it goes up in.
        local late = not isTroop and s.h[i] <= 0 and C.last[u] ~= nil
        if c and not late and (h < s.h[i] or died) then
          keep(u, c)
          C.lastH[u] = h
        end
        if died then
          if isTroop then C.killed(u) else C.destroyed(u) end
        end
      end
      if s.all and cause then
        local troops = list("deployedTroops")
        for i = s.troops + 1, #troops do
          local d = troops[i]
          if type(d) == "table" and d.dead == 1 and not C.done[d] then
            keep(d, cause)
            C.killed(d)
          end
        end
      end
    end

    -- Runs fn under cause, watching `only` (or everyone).
    local function watch(cause, only, fn, ...)
      local s = snapshot(only)
      local prev = C.cause
      C.cause = cause
      local r = { pcall(fn, ...) }
      C.cause = prev
      settle(s, cause)
      if not r[1] then error(r[2], 0) end
      return unpack(r, 2)
    end
    C.watch = watch

    local function troopById(id)
      local f = rawget(_G, "convertedId")
      if type(f) ~= "function" then return nil end
      local ok, i = pcall(f, id)
      return ok and list("deployedTroops")[i] or nil
    end

    -- The ordnance whose explosion is about to be made, if QuarterMaster's G.explode makes it.
    local function ordnanceNow()
      local G = _G.QM and _G.QM.Ordnance
      local now = G and G.now
      if type(now) == "table" and now.g and now.at == #list("explosions") + 1 then return now.g.id end
      return nil
    end

    function C.install()
      if C.installed or type(rawget(_G, "death")) ~= "function" then return end
      C.installed = true
      -- death(dude): the game's own; under the damage that is running, if any.
      -- The game calls it each frame for every dead soldier, which changes nothing about him.
      wrap("death", function(orig) return function(dude, ...)
        if type(dude) ~= "table" or dude.dead == 1 then return orig(dude, ...) end
        local cause = C.over[dude] or C.cause
        local l = C.last[dude]
        if cause == nil and l and C.lastH[dude] and (tonumber(dude.health) or 0) < C.lastH[dude] then
          cause = C.newCause(l.killer, "bleed")
        end
        return watch(cause, { dude }, orig, dude, ...)
      end end)
      -- gib(dude) blows a soldier apart and takes him off the field (x, y = 10000), alive or
      -- not; a living one dies of it, under the damage that is running.
      wrap("gib", function(orig) return function(dude, ...)
        if type(dude) ~= "table" or dude.dead ~= 0 or dude.faction == nil then return orig(dude, ...) end
        local cause = C.over[dude] or C.cause
        local r = { pcall(orig, dude, ...) }
        if dude.dead == 1 then
          keep(dude, cause)
          C.killed(dude)
        end
        if not r[1] then error(r[2], 0) end
        return unpack(r, 2)
      end end)
      -- A bullet: soldierHit(shooter id, target id).
      wrap("soldierHit", function(orig) return function(a1, a2, ...)
        local shooter = troopById(a1)
        return watch(C.newCause(shooter, weaponOf(shooter)), nil, orig, a1, a2, ...)
      end end)
      -- A vehicle's machine gun on a soldier: soldierHit2(vehicle index, target index).
      wrap("soldierHit2", function(orig) return function(a1, a2, ...)
        return watch(C.newCause(list("deployedVehicles")[a1], "vehicle_gun"), nil, orig, a1, a2, ...)
      end end)
      -- Small arms on a vehicle (its crew can die): the shooter is a soldier or a vehicle.
      wrap("vehicleHitBySmallArms", function(orig) return function(shooter, vehicle, ...)
        local w = weaponOf(shooter)
        if w == nil and unit(shooter) then w = "vehicle_gun" end
        return watch(C.newCause(shooter, w), nil, orig, shooter, vehicle, ...)
      end end)
      wrap("pak36Hit", function(orig) return function(veh, target, ...)
        return watch(C.newCause(veh, "vehicle_gun"), nil, orig, veh, target, ...)
      end end)
      -- A solid shot on a vehicle. An explosion's own hits come here too, under its cause.
      wrap("ATdirectHit", function(orig) return function(veh, target, ...)
        if C.cause then return orig(veh, target, ...) end
        return watch(C.newCause(veh, "vehicle_gun"), nil, orig, veh, target, ...)
      end end)
      -- Melee: either one can die, to the other.
      wrap("cqc", function(orig) return function(a, d, ...)
        if type(a) ~= "table" or type(d) ~= "table" then return orig(a, d, ...) end
        local pa, pd = C.over[a], C.over[d]
        C.over[a], C.over[d] = C.newCause(d, "melee"), C.newCause(a, "melee")
        local r = { pcall(watch, nil, { a, d }, orig, a, d, ...) }
        C.over[a], C.over[d] = pa, pd
        if not r[1] then error(r[2], 0) end
        return unpack(r, 2)
      end end)
      -- An explosion: the shooter it names, or the gun's whose hit made it.
      wrap("createExplosion", function(orig) return function(tag, x, y, dad, ...)
        local killer = unit(dad) or C.shooter
        return watch(C.newCause(killer, ordnanceNow() or "explosion"), nil, orig, tag, x, y, dad, ...)
      end end)
      for _, name in ipairs(C.HITS) do
        wrap(name, function(orig) return function(a1, a2, a3, a4, ...)
          local prev = C.shooter
          C.shooter = unit(a4)
          local r = { pcall(orig, a1, a2, a3, a4, ...) }
          C.shooter = prev
          if not r[1] then error(r[2], 0) end
          return unpack(r, 2)
        end end)
      end
      -- Fire on the ground, once a second.
      wrap("fireUpdate", function(orig) return function(...)
        return watch(C.newCause(nil, "fire"), nil, orig, ...)
      end end)
      -- A burning soldier's own update.
      wrap("soldierAI", function(orig) return function(soldier, ...)
        if type(soldier) ~= "table" or (tonumber(soldier.onFire) or 0) <= 0 then return orig(soldier, ...) end
        return watch(C.newCause(nil, "fire"), { soldier }, orig, soldier, ...)
      end end)
      -- A promotion: the rank goes up by one on the soldier the player chose.
      wrap("promoSelectButton", function(orig) return function(...)
        local d = troopById(rawget(_G, "specID"))
        local before = d and tonumber(d.rank)
        local r = { orig(...) }
        if d and before and tonumber(d.rank) and tonumber(d.rank) > before then
          E.emit("promoted", d, tonumber(d.rank))
        end
        return unpack(r)
      end end)
      -- A skill level: the soldier the player chose takes his next skill (the game's three and
      -- QuarterMaster's past them come through the same button).
      wrap("skillSelectButton", function(orig) return function(...)
        local d = troopById(rawget(_G, "specID"))
        local before = d and (tonumber(d.skillUpgrade) or 0)
        local r = { orig(...) }
        if d and tonumber(d.skillUpgrade) and tonumber(d.skillUpgrade) > before then
          E.emit("skill_level", d, tonumber(d.skillUpgrade))
        end
        return unpack(r)
      end end)
      -- The end of a battle, with the result the game is about to show.
      wrap("postMissionAdmin", function(orig) return function(...)
        local p = rawget(_G, "player")
        -- A mod's mode ends its battles itself, and sends these (modes_runtime.lua).
        if type(p) == "table" and type(p.qmMode) == "table" then return orig(...) end
        local won, how
        if type(p) == "table" then
          -- Trench mode's end puts the fade back to 250 before it calls postMissionAdmin
          -- (urb_engine.lua, the ui_squadLostFade branch of the battle's update).
          local trench_end = p.gameType == 1 and p.mnb2SubGame == 8 and rawget(_G, "menuPage") == 20
          if (tonumber(p.ui_squadLostFade) or 0) > 255 or trench_end then
            local miss = tonumber(p.mnb2Miss) or 0
            if p.mnb2SubGame == 8 and miss < 10 then won, how = true, "held"
            -- 10 enemies over the line end any Classic battle (the Campaign keeps an old count).
            elseif miss >= 10 and (p.mnb2SubGame == 8 or p.gameType == 1) then won, how = false, "overrun"
            else won, how = false, "squad_lost" end
          elseif p.ui_sack == 1 then won, how = false, "retreated"
          elseif p.ui_mapReset == 1 then won, how = true, "advanced"
          end
        end
        -- After a Classic battle QM.Events asks for it while the battle's profile is in play.
        E.result = function()
          E.result = nil
          if won == true then E.emit("battle_won", how) elseif won == false then E.emit("battle_lost", how) end
        end
        local r = { orig(...) }
        if E.result then E.result() end
        return unpack(r)
      end end)
    end

    -- Once a frame: deaths the wrapped functions did not see, by any other code.
    function C.frame()
      if not C.installed then
        if C.wanted then C.install() end
        if not C.installed then return end
      end
      for _, d in ipairs(list("deployedTroops")) do
        if type(d) == "table" then
          if d.dead == 0 then
            C.alive[d], C.done[d] = true, nil
          elseif C.alive[d] then
            C.alive[d] = nil
            if not offField(d) then C.killed(d) end
          end
        end
      end
      for _, v in ipairs(list("deployedVehicles")) do
        if type(v) == "table" then
          if v.dead == 0 then
            C.alive[v], C.done[v] = true, nil
          elseif C.alive[v] then
            C.destroyed(v)
          end
        end
      end
    end

    local tick = E.tick
    E.tick = function(...)
      local r = { pcall(tick, ...) }
      pcall(C.frame)
      if not r[1] then error(r[2], 0) end
      return unpack(r, 2)
    end

    -- The wrap goes in once a mod listens for one of the events (at once if the game's
    -- functions are loaded, else on the next frame).
    local on = E.on
    E.on = function(name, fn, owner)
      local id = on(name, fn, owner)
      if id and C.NAMES[name] then
        C.wanted = true
        pcall(C.install)
      end
      return id
    end
  end
end
