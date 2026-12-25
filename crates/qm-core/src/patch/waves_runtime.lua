-- QuarterMaster: the enemy's waves (QM.Waves)
-- [[waves]] in qm.toml and in an Axis faction: the enemy's soldiers and vehicles, by Classic wave
-- and by where in the Campaign, added to the game's own or in their place.
--   waves = { { wave = 12 | { 10, 30 }, where = { steps, sectors, not_in }, units = { { unit =
--     "ss", count = 4 | { 2, 5 }, class = "gunner", weapon = "stg44" } }, vehicles = { { tag =
--     "panzer", count = 1 } }, mode = "add" | "replace", chance = 50 } }
--   QM.Waves.load(mod_id, list)   qm.toml's (through QM.Data); QM.Waves.add(owner, list, first)
--                                 for a faction's (first: ahead of the mods')
--   QM.Waves.soldier(unit, x, y[, class[, weapon]]) -> an enemy soldier of a unit, made as the
--                                 game makes its own (SS, Fallschirmjager, Volkssturm ...)
--   QM.Waves.spawn(entry[, x, y]) -> the soldiers and vehicles of an entry, made now (around x, y,
--                                 or where the game sends the enemy)
--   QM.Waves.spawn_at(entry, spot[, top[, most]]) -> the same, each at spot() -> x, y; top:
--                                 only up to its counts, less those of it alive; most: no more
--                                 than this many in all
--   An entry's formation (a name of QM.Formations) puts its soldiers in it round where the first
--   comes, facing the other side, and they keep it
--   QM.Waves.matching([wave])     the entries for a Classic wave, or with none the Campaign
--                                 battle now
--   QM.Waves.UNITS                unit -> the tag the game gives it
-- Classic: every wave the game sends (spawnMNB2Wave: Classic and its modes, Trench Warfare
-- aside) is numbered from 1, and an entry's soldiers come where the game sends that wave's.
-- Campaign: the enemy the game puts on the map as a battle starts (resetEnemies: 30 soldiers,
-- 45 in an assault) and tops up when it is fought again (replenishEnemies, which tops up each
-- entry's soldiers and vehicles to its count). An entry with wave holds only in Classic, with
-- where only in the Campaign, with neither in both. replace leaves the game's soldiers out when
-- the entry has units, and its vehicles when it has vehicles (a Campaign battle's tanks come with
-- its conditions, and stay).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Waves then
    local M = { sources = {}, installed = false }
    _G.QM.Waves = M

    M.UNITS = {
      base = "axis", officer = "officer", volks = "volks", ss = "ss", fj = "fj", feld = "feld",
      luft = "luft", jager = "jager", vg = "vg", crew = "crew", frie = "frie",
    }
    -- The game's function that makes a soldier of the unit from a plain one.
    local MAKERS = {
      officer = "officify", volks = "volksify", feld = "feldefy", luft = "luftefy",
      jager = "jagerify", vg = "grenify",
    }
    -- ... or that makes the first plain soldiers of its list ones of the unit.
    local GROUPS = { ss = "createSS", fj = "createFJs" }

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Waves", tostring(msg)) else print("[QM][Waves] " .. tostring(msg)) end end

    local function random(n)
      n = math.max(1, math.floor(n))
      if type(rawget(_G, "randNbr")) == "function" then return randNbr(n) end
      return math.random(1, n)
    end
    -- A random height for one who comes in: near the squad on a taller map (tall_runtime.lua).
    local function height() return type(__qm_y) == "function" and type(rawget(_G, "randNbr")) == "function" and __qm_y(720) or random(720) end

    local function game_player()
      local p = rawget(_G, "player")
      return type(p) == "table" and p or nil
    end

    local function campaign()
      local W = _G.QM.Where
      if W and W._campaign_rules then return W._campaign_rules() end
      local p = game_player()
      return p ~= nil and p.gameType == 0 and type(p.mazocore) ~= "table" and not rawget(_G, "__qm_in_mazocore")
    end

    -- A count: a number, or { min, max } drawn each time.
    local function draw(c)
      if type(c) == "number" then return math.max(0, math.floor(c)) end
      if type(c) ~= "table" then return 1 end
      local lo = math.floor(tonumber(c[1]) or 1)
      local hi = math.floor(tonumber(c[2]) or lo)
      if hi <= lo then return math.max(0, lo) end
      return lo + random(hi - lo + 1) - 1
    end

    local function wave_range(w)
      if type(w) == "number" then return w, w end
      if type(w) == "table" then
        local a = tonumber(w[1])
        return a, tonumber(w[2]) or a
      end
      return nil
    end

    -- A class, as the game gives one to its own: the gunner's machine gun, the sniper's rifle.
    local function give_class(d, class, weapon)
      local make = rawget(_G, "weaponCreator")
      if class == "gunner" then
        d.spec = "gunner"
        if not weapon and type(make) == "function" and type(d.weapon) == "table" then
          make(d.weapon, random(100) < 70 and "mg42" or "mg34")
        end
      elseif class == "sniper" then
        d.spec = "sniper"
        d.detectRange = (tonumber(d.detectRange) or 1000) + 2000
        d.skill = (tonumber(d.skill) or 6) + 10
        if not weapon and type(make) == "function" and type(d.weapon) == "table" then
          make(d.weapon, "scopedK98")
        end
      elseif class ~= nil then
        warn("there is no enemy class " .. tostring(class))
      end
    end

    -- fn run on a list that holds only d, so the game's maker changes only it.
    local function only(d, fn, ...)
      local p = game_player()
      local list = p.deployedTroops
      p.deployedTroops = { d }
      local ok, err = pcall(fn, ...)
      p.deployedTroops = list
      if not ok then warn(err) end
    end

    function M.soldier(unit, x, y, class, weapon)
      local p = game_player()
      local spawn = rawget(_G, "spawnAxisTroops")
      if not p or type(p.deployedTroops) ~= "table" or type(spawn) ~= "function" then return nil end
      unit = unit or "base"
      local tag = M.UNITS[unit]
      if not tag then warn("there is no enemy unit " .. tostring(unit)) return nil end
      x = tonumber(x) or 12000
      y = tonumber(y) or height()
      local before = #p.deployedTroops
      local crew = rawget(_G, "createAxisCrew")
      local ok, err
      if unit == "crew" and type(crew) == "function" then
        ok, err = pcall(crew, x, y)
      else
        ok, err = pcall(spawn, x, y, "")
      end
      if not ok then warn(err) end
      if #p.deployedTroops <= before then return nil end
      local d = p.deployedTroops[#p.deployedTroops]
      if unit ~= "crew" then
        -- The game's own one in sixty officers: a plain soldier here (a table lists its officers).
        d.tag, d.name, d.germRank = "axis", "Wehrmacht soldier", nil
        local fn = MAKERS[unit] and rawget(_G, MAKERS[unit])
        local group = GROUPS[unit] and rawget(_G, GROUPS[unit])
        if type(fn) == "function" then
          local good, e = pcall(fn, d)
          if not good then warn(e) end
        elseif type(group) == "function" then
          only(d, group, x, y, 1)
        elseif unit == "frie" then
          d.name = "Brandenburg Soldier"
        end
        d.tag = tag
      end
      give_class(d, class, weapon)
      if weapon then
        local make = rawget(_G, "weaponCreator")
        if type(make) == "function" and type(d.weapon) == "table" then
          local good, e = pcall(make, d.weapon, weapon)
          if not good then warn("weapon " .. tostring(weapon) .. ": " .. tostring(e)) end
        end
      end
      return d
    end

    -- Where the game sends a Classic wave (spawnMNB2Wave's own reckoning, with the wave counted
    -- from 1).
    local function wave_x(wave)
      local front = type(rawget(_G, "alliedFrontLine")) == "function" and alliedFrontLine() or 1000
      local done = wave - 1
      local x = done <= 10 and front + 750 or front + 1500 + random(done * 100)
      return math.min(x, 14000)
    end

    -- Where the game puts the enemy as a Campaign battle starts: over the map, past the beach's
    -- water on the first step.
    local function field_spot()
      local p = game_player()
      if p and tonumber(p.gainz) == 1 then return random(9800) + 3000, height() end
      return random(10800) + 2000, height()
    end

    -- An entry's soldiers and vehicles: up to its counts less those of it still alive when top
    -- is set (a battle fought again). Vehicles come where their game spawn puts them, or at
    -- spot when at is set (a place given to QM.Waves.spawn).
    local function spawn_entry(e, spot, top, at, most)
      most = most or math.huge
      local p = game_player()
      local soldiers, vehicles = {}, {}
      if not p then return soldiers, vehicles end
      local function alive(list, key)
        local n = 0
        for _, t in ipairs(type(list) == "table" and list or {}) do
          if t.qmWave == key and (tonumber(t.health) or 0) > 0 and t.dead ~= 1 then n = n + 1 end
        end
        return n
      end
      -- The player's side (side = "allied"): the game's own Allied soldiers, led by the AI.
      local allied = e.side == "allied" and _G.QM.Abilities and _G.QM.Abilities.make_soldier or nil
      for j, u in ipairs(type(e.units) == "table" and e.units or {}) do
        local key = e.id .. ":u" .. j
        local n = draw(u.count)
        if top then n = n - alive(p.deployedTroops, key) end
        n = math.min(n, most - #soldiers)
        for _ = 1, n do
          local x, y = spot()
          local d
          if allied then
            d = allied(u.unit, u.class, x, y)
            if d and u.weapon and type(rawget(_G, "weaponCreator")) == "function" then weaponCreator(d.weapon, u.weapon) end
          else d = M.soldier(u.unit, x, y, u.class, u.weapon) end
          if d then
            d.qmWave = key
            soldiers[#soldiers + 1] = d
          end
        end
      end
      local V = _G.QM.Vehicles
      for j, v in ipairs(type(e.vehicles) == "table" and e.vehicles or {}) do
        local key = e.id .. ":v" .. j
        local n = draw(v.count)
        if top then n = n - alive(p.deployedVehicles, key) end
        n = math.min(n, most - #soldiers - #vehicles)
        for _ = 1, n do
          local vx, vy
          if at then vx, vy = spot() end
          local veh = V and V.spawn and V.spawn(v.tag, vx, vy)
          if veh then
            veh.qmWave = key
            vehicles[#vehicles + 1] = veh
          else
            warn(tostring(e.id) .. ": no " .. tostring(v.tag) .. " came")
          end
        end
      end
      if e.formation and _G.QM.Formations and #soldiers > 1 then
        local d = soldiers[1]
        _G.QM.Formations.form(soldiers, e.formation, { x = d.x, y = d.y, now = true, facing = d.faction == "axis" and 180 or 0 })
      end
      return soldiers, vehicles
    end

    function M.spawn(e, x, y)
      if type(e) ~= "table" then return {}, {} end
      e.id = e.id or "lua"
      local spot
      if tonumber(x) then
        spot = function() return x + random(120) - 60, tonumber(y) and (y + random(120) - 60) or height() end
      elseif campaign() then
        spot = field_spot
      else
        local p = game_player()
        local wx = wave_x(((p and tonumber(p.currentWave)) or 0) + 1)
        spot = function() return wx, height() end
      end
      return spawn_entry(e, spot, false, tonumber(x) ~= nil)
    end

    function M.spawn_at(e, spot, top, most)
      if type(e) ~= "table" or type(spot) ~= "function" then return {}, {} end
      e.id = e.id or "lua"
      return spawn_entry(e, spot, top == true, true, most)
    end

    function M.matching(wave)
      local out = {}
      local W = _G.QM.Where
      for _, s in ipairs(M.sources) do
        for _, e in ipairs(s.list) do
          local holds
          if wave then
            local a, b = wave_range(e.wave)
            -- Outside the Campaign a where block counts by its modes alone; an entry with
            -- no wave range holds only when it gives modes and no Campaign keys.
            if a then holds = wave >= a and wave <= b and (e.where == nil or (W ~= nil and W.check(e.where, nil, true) ~= nil))
            else holds = e.where == nil or (W ~= nil and W.check(e.where) ~= nil) end
          else
            if e.where ~= nil then holds = W ~= nil and W.check(e.where) ~= nil
            else holds = e.wave == nil end
          end
          if holds then out[#out + 1] = e end
        end
      end
      return out
    end

    local function roll(e)
      local c = tonumber(e.chance)
      return c == nil or (c > 0 and random(100) <= c)
    end

    -- What the entries leave out of the game's own: its soldiers, its vehicles.
    local function replaced(list)
      local troops, vehicles = false, false
      for _, e in ipairs(list) do
        if e.mode == "replace" then
          if type(e.units) == "table" and #e.units > 0 then troops = true end
          if type(e.vehicles) == "table" and #e.vehicles > 0 then vehicles = true end
        end
      end
      return troops, vehicles
    end

    -- Classic: the game's wave, with the hooks in it (waves.rs) asking what is left out.
    local held = nil
    _G.__qm_wave_troops = function(n)
      if held and held.troops then return 0 end
      return n
    end
    _G.__qm_wave_vehicles = function()
      return not (held and held.vehicles)
    end

    function M.wave(game, ...)
      local p = game_player()
      if not p then return game(...) end
      local wave = (tonumber(p.currentWave) or 0) + 1
      local picked = {}
      for _, e in ipairs(M.matching(wave)) do
        if roll(e) then picked[#picked + 1] = e end
      end
      local troops, vehicles = replaced(picked)
      held = { troops = troops, vehicles = vehicles }
      local r = { pcall(game, ...) }
      held = nil
      if not r[1] then error(r[2], 0) end
      for _, e in ipairs(picked) do
        local x = wave_x(wave)
        local ok, err = pcall(spawn_entry, e, function() return x, height() end)
        if not ok then warn(tostring(e.id) .. ": " .. tostring(err)) end
      end
      return (table.unpack or unpack)(r, 2)
    end

    -- A fresh battle's vehicles wait here while the game starts it (menu_goButton): it puts the
    -- enemy on the map first, then empties the map and its vehicles (mapReset).
    local waiting = nil
    function M.go(game, ...)
      waiting = {}
      local r = { game(...) }
      local list = waiting
      waiting = nil
      for _, e in ipairs(list) do
        local ok, err = pcall(spawn_entry, { id = e.id, vehicles = e.vehicles }, field_spot)
        if not ok then warn(tostring(e.id) .. ": " .. tostring(err)) end
      end
      return (table.unpack or unpack)(r)
    end

    local function bare()
      local Mode = _G.QM.Mode
      return Mode ~= nil and Mode.off ~= nil and Mode.off("enemies")
    end

    -- Campaign: the battle's enemy as it starts (fresh), and again when it is fought again.
    local function battle(game, retry, ...)
      local p = game_player()
      if not p or not campaign() then return game(...) end
      local picked = {}
      if retry and type(p.qmWaves) == "table" then
        local came = {}
        for _, id in ipairs(p.qmWaves) do came[id] = true end
        for _, s in ipairs(M.sources) do
          for _, e in ipairs(s.list) do
            if came[e.id] then picked[#picked + 1] = e end
          end
        end
      else
        local ids = {}
        for _, e in ipairs(M.matching(nil)) do
          -- A battle of a mod's mode without the game's enemy has only what names the mode.
          if (not bare() or (e.where and e.where.modes)) and roll(e) then
            picked[#picked + 1] = e
            ids[#ids + 1] = e.id
          end
        end
        p.qmWaves = ids
      end
      local troops = replaced(picked) or bare()
      local r = { n = 0 }
      if not troops then r = { game(...) } end
      for _, e in ipairs(picked) do
        local now = e
        if waiting and not retry then
          now = { id = e.id, side = e.side, units = e.units }
          waiting[#waiting + 1] = e
        end
        local ok, err = pcall(spawn_entry, now, field_spot, retry)
        if not ok then warn(tostring(e.id) .. ": " .. tostring(err)) end
      end
      return (table.unpack or unpack)(r)
    end
    function M.fresh(game, ...) return battle(game, false, ...) end
    function M.again(game, ...) return battle(game, true, ...) end

    local function wrap(name, fn)
      if type(rawget(_G, name)) ~= "function" then return end
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(...) return fn(game, ...) end end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    function M.install()
      if M.installed or type(rawget(_G, "spawnAxisTroops")) ~= "function" then return end
      M.installed = true
      wrap("spawnMNB2Wave", M.wave)
      wrap("resetEnemies", M.fresh)
      wrap("replenishEnemies", M.again)
      wrap("menu_goButton", M.go)
    end

    -- list: the entries; first: a faction's, ahead of the mods'.
    function M.add(owner, list, first)
      if type(list) ~= "table" then return end
      local entries = {}
      for i, e in ipairs(list) do
        if type(e) == "table" then
          local c = {}
          for k, v in pairs(e) do c[k] = v end
          c.id = tostring(owner) .. "#" .. i
          c.mode = c.mode or "add"
          entries[#entries + 1] = c
        end
      end
      for i = #M.sources, 1, -1 do
        if M.sources[i].owner == owner then table.remove(M.sources, i) end
      end
      local s = { owner = owner, list = entries }
      if first then table.insert(M.sources, 1, s) else M.sources[#M.sources + 1] = s end
      M.install()
    end

    function M.load(mod_id, list) M.add(mod_id, list, false) end

    function M.list()
      local out = {}
      for _, s in ipairs(M.sources) do
        for _, e in ipairs(s.list) do out[#out + 1] = e end
      end
      return out
    end
  end
end
