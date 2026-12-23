-- QuarterMaster: fire (QM.Fire)
-- The game's fires (player.fire) burn 5 to 34 seconds, may grow and spread, and hurt whoever
-- stands in them; its flamethrower sets everyone in a cone alight. QM.Fire starts both from a
-- mod: a turret's flame gun, a placed fire (the map object "fire") and any Lua go through it.
--   QM.Fire.start(x, y[, { size = 4, time = <seconds> | "lasting", spreads = true }])
--       a fire; size as the game's createFire takes it (10: the flame image at its own size).
--       With time it keeps its size and burns that long, without spreading unless spreads; rain
--       and water put it out as they do the game's. Without time it is a fire of the game's.
--       Returns it.
--   QM.Fire.light(soldier[, by])   sets him on fire, as the game's flamethrower does; false
--       when he burns already or is dead
--   QM.Fire.spray({ x, y, rotation, faction[, by] }[, { range = 300, cone = 30, width = 0,
--       chance = 100, friendly = true, flash = true }])
--       one puff of flame from a spot, the way rotation faces (as a soldier's or vehicle's):
--       everyone within range and cone degrees either side (plus width pixels at the nozzle)
--       catches fire at chance in 100. Returns who did.
--   QM.Fire.flash(x, y, rotation[, seconds])   only the flame's picture, from that spot
--   QM.Fire.out(x, y, radius)   puts out the fires there; returns how many
-- Nothing here runs until something calls it.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Fire then
    local F = {}
    _G.QM.Fire = F

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Fire", tostring(msg)) else print("[QM][Fire] " .. tostring(msg)) end end
    local function num(v, default) v = tonumber(v) return v and v == v and v or default end
    local function game() local p = rawget(_G, "player") return type(p) == "table" and p or nil end
    local function rand(n)
      local r = rawget(_G, "randNbr")
      if type(r) == "function" then return r(n) end
      return math.random(1, n)
    end
    local function now() local p = game() return p and num(p.missionTime, 0) or 0 end

    -- A fire with a time of its own keeps it here: qmUntil (a mission time, or false: lasting),
    -- qmSize. The game's fireUpdate runs once a second and takes a second off each fire's
    -- burnTime; it may grow one, let it spread, and in Classic takes one away once it has set
    -- someone alight. Those are put right after it.
    local function wrap()
      if F.wrapped then return end
      local w, orig = rawget(_G, "__qm_wrap"), rawget(_G, "fireUpdate")
      if type(orig) ~= "function" then return end
      F.wrapped = true
      local function make(orig) return function(...)
        local p = game()
        local list = p and type(p.fire) == "table" and p.fire or {}
        local kept, t = nil, now()
        for _, f in ipairs(list) do
          if type(f) == "table" and f.qmUntil ~= nil then
            kept = kept or {}
            kept[#kept + 1] = f
            f.burnTime = f.qmUntil and math.max(1, math.ceil(f.qmUntil - t) + 1) or 1000
            if f.qmUntil and t >= f.qmUntil then f.burnTime = 0 end
            if not f.qmSpreads then f.babies = 1e6 end
          end
        end
        local r = { orig(...) }
        if kept then
          local there = {}
          for _, f in ipairs(p.fire) do there[f] = true end
          for _, f in ipairs(kept) do
            f.size = f.qmSize
            -- Classic's: gone as it lit someone, neither burnt out nor put out by rain or water.
            if not there[f] and p.gameType == 1 and f.burnTime > 0 and num(p.bcModRain, 0) ~= 1 then
              local water = rawget(_G, "inWater")
              if not (type(water) == "function" and water(f)) then p.fire[#p.fire + 1] = f end
            end
          end
        end
        return (table.unpack or unpack)(r)
      end end
      if type(w) == "function" then w("fireUpdate", make) else rawset(_G, "fireUpdate", make(orig)) end
    end

    function F.start(x, y, opts)
      opts = type(opts) == "table" and opts or {}
      local p = game()
      x, y = num(x), num(y)
      if not p or type(p.fire) ~= "table" or not x or not y then return nil end
      local size = math.max(0.1, num(opts.size, 4))
      local make = rawget(_G, "createFire")
      local n = #p.fire
      if type(make) == "function" then make(x, y, size) end
      local f = p.fire[n + 1]
      if type(f) ~= "table" then
        f = { fire = 1, x = x, y = y, size = size / 10, burnTime = 5 + rand(30), babies = 0, followID = 0 }
        p.fire[#p.fire + 1] = f
      end
      if opts.time ~= nil then
        local time = num(opts.time)
        if opts.time ~= "lasting" and not (time and time > 0) then
          warn("start: time is seconds or \"lasting\"; the game's own burning time stays")
        else
          f.qmUntil = time and now() + time or false
          f.qmSize = f.size
          f.qmSpreads = opts.spreads == true or nil
          wrap()
        end
      end
      return f
    end

    function F.out(x, y, radius)
      local p = game()
      x, y, radius = num(x), num(y), num(radius, 50)
      if not p or type(p.fire) ~= "table" or not x or not y then return 0 end
      local n = 0
      for i = #p.fire, 1, -1 do
        local f = p.fire[i]
        if type(f) == "table" and (num(f.x, 0) - x) ^ 2 + (num(f.y, 0) - y) ^ 2 <= radius * radius then
          table.remove(p.fire, i)
          n = n + 1
        end
      end
      return n
    end

    local function sound(name, at, share)
      local s = rawget(_G, name)
      if not (s and s.clone) then return end
      local c = s:clone()
      local scale = rawget(_G, "stepScale")
      if type(scale) == "function" then
        local ok, v = pcall(scale, at)
        if ok and type(v) == "number" then pcall(c.setVolume, c, v / share) end
      end
      pcall(c.play, c)
    end

    function F.light(s, by)
      if type(s) ~= "table" or (num(s.dead, 0)) ~= 0 or num(s.health, 0) <= 0 or num(s.onFire, 0) ~= 0 then return false end
      s.onFire = 1
      local M = rawget(_G, "CampaignMemorial")
      if type(M) == "table" and type(M.ignite) == "function" then pcall(M.ignite, s, "flamer", by) end
      local has, un = rawget(_G, "hasBuffByTag"), rawget(_G, "unstealth")
      if type(has) == "function" and type(un) == "function" and (has("stealth", s) or has("camo", s)) then pcall(un, s) end
      sound("burning" .. rand(4), s, 2.3)
      sound("fireSound" .. rand(4), s, 2.3)
      return true
    end

    -- The game draws its flame some way ahead of the spot, as from the muzzle of a soldier
    -- standing there: given a spot this far behind, it starts at the nozzle.
    F.AHEAD = 40
    function F.flash(x, y, rotation, seconds)
      local p, add = game(), rawget(_G, "addParticle")
      if not p or type(p.particles) ~= "table" or type(add) ~= "function" then return end
      local q, r = {}, num(rotation, 0)
      if not pcall(add, q, "flamerFlash", x + math.sin(r) * F.AHEAD, y - math.cos(r) * F.AHEAD, r) then return end
      if seconds then q.lifeSpan = math.max(num(q.lifeSpan, 0), seconds) end
      p.particles[#p.particles + 1] = q
      return q
    end

    -- Whether u is in the flame from x, y facing r.
    function F.reaches(x, y, r, u, opts)
      local fx, fy = -math.sin(r), math.cos(r)
      local dx, dy = num(u.x, 0) - x, num(u.y, 0) - y
      local ahead = dx * fx + dy * fy
      if ahead <= 0 or ahead > num(opts.range, 300) then return false end
      return math.abs(dx * fy - dy * fx) <= num(opts.width, 0) + ahead * math.tan(math.rad(math.min(85, num(opts.cone, 30))))
    end

    function F.spray(from, opts)
      opts = type(opts) == "table" and opts or {}
      local lit, p = {}, game()
      if type(from) ~= "table" or not p or type(p.deployedTroops) ~= "table" then return lit end
      local x, y, r = num(from.x), num(from.y), num(from.rotation, 0)
      if not x or not y then return lit end
      if opts.flash ~= false then F.flash(x, y, r) end
      local chance = num(opts.chance, 100)
      for _, s in ipairs(p.deployedTroops) do
        if s ~= from and s ~= from.by and num(s.dead, 0) == 0 and num(s.health, 0) > 0 and num(s.onFire, 0) == 0
          and (opts.friendly ~= false or s.faction ~= from.faction) and F.reaches(x, y, r, s, opts)
          and (chance >= 100 or rand(100) <= chance) and F.light(s, from.by) then
          lit[#lit + 1] = s
        end
      end
      return lit
    end

    -- A loaded battle's kept fires need the wrapper too.
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      local function resume()
        local p = game()
        for _, f in ipairs(p and type(p.fire) == "table" and p.fire or {}) do
          if type(f) == "table" and f.qmUntil ~= nil then wrap() return end
        end
      end
      E.on("battle_start", resume, "qm:fire")
      E.on("game_loaded", resume, "qm:fire")
    end
  end
end
