-- QuarterMaster: a test of QM Engine's that listens (launch setting live). QM Engine writes Lua,
-- the game runs it between two frames and answers. In reach by name, beside all of the game's:
--   me()                     the soldier picked first, else the squad's first man
--   spot()                   where the pointer is on the map
--   enemy(unit[, x, y])      one of the enemy's soldiers;  ally(unit) one of the player's side's, on
--                            his own;  vehicle(tag[, x, y])
--   explode(tag[, x, y])     fire(ordnance[, x, y]) called in, or shot by the picked soldier
--   give(weapon), buff(name), perk(name)   to each picked soldier
--   ability(id[, x, y])      wave(n) the mod's nth of [[waves]];  condition(id, ...)
--   print(...)               into the answer
--   sent(before, now)        QM Engine's own: a mod's tables as they are now, in place of those before
-- Without x and y things come near the pointer, at least 60 from the map's edges.
return function(qm)
  local L = { said = {} }
  local start = qm.live_start
  local wait = 0

  -- A value as one reads it: tables two levels deep, 40 entries of each.
  local function show(v, depth)
    if type(v) == "string" then return depth > 0 and string.format("%q", v) or v end
    if type(v) ~= "table" then return tostring(v) end
    if depth > 1 then return "{...}" end
    local out, n, list = {}, 0, #v
    for i = 1, math.min(list, 40) do out[i] = show(v[i], depth + 1) end
    n = #out
    local keys = {}
    for k in pairs(v) do if not (type(k) == "number" and k >= 1 and k <= list and k % 1 == 0) then keys[#keys + 1] = k end end
    table.sort(keys, function(a, b) return tostring(a) < tostring(b) end)
    for _, k in ipairs(keys) do
      if n >= 40 then break end
      n = n + 1
      out[n] = tostring(k) .. " = " .. show(v[k], depth + 1)
    end
    if list + #keys > n then out[n + 1] = "... " .. (list + #keys - n) .. " more" end
    return "{ " .. table.concat(out, ", ") .. " }"
  end

  -- A mod's own names stand as "<mod id>:<name>" in most lists; the name alone does here.
  local function named(list, name)
    if type(list) ~= "table" or list[name] ~= nil then return name end
    for k in pairs(list) do if type(k) == "string" and k:match(":([^:]+)$") == name then return k end end
    return name
  end

  -- Ordnance that comes from off the map; the rest is shot or thrown by a man.
  local CALLED = { artillery = true, airstrike = true, drop = true, loiter = true, lands = true }

  local T = {}
  local function battle()
    if type(player) ~= "table" or player.gameState ~= 0 then error("no battle is on", 0) end
  end
  function T.print(...)
    local t = {}
    for i = 1, select("#", ...) do t[i] = show((select(i, ...)), 0) end
    L.said[#L.said + 1] = table.concat(t, "  ")
  end
  function T.picked()
    battle()
    local out = {}
    for _, d in ipairs(player.deployedTroops) do if d.playerControlled == 1 and d.selected and d.selected ~= 0 and d.dead ~= 1 then out[#out + 1] = d end end
    if #out == 0 then for _, d in ipairs(player.deployedTroops) do if d.playerControlled == 1 and d.dead ~= 1 then return { d } end end end
    return out
  end
  function T.me()
    return T.picked()[1] or error("the squad has nobody left", 0)
  end
  function T.spot()
    battle()
    local C = QM and QM.Camera
    if C and C.mouse then
      local ok, _, _, x, y = pcall(C.mouse)
      if ok and tonumber(x) and tonumber(y) then return x, y end
    end
    local x, y
    if type(getScaledMouse) == "function" then x, y = getScaledMouse() else x, y = love.mouse.getPosition() end
    return x + (player.screenx or 0), y + (player.screeny or 0)
  end
  local function at(x, y)
    battle()
    if not (x and y) then
      local sx, sy = T.spot()
      x, y = x or sx, y or sy
      local h = tonumber(player.qmMapHeight) or 720
      x, y = math.max(60, x), math.max(60, math.min(h - 60, y))
    end
    return x, y
  end
  function T.enemy(unit, x, y, class, weapon)
    x, y = at(x, y)
    local d = QM.Waves.soldier(unit, x, y, class, weapon) or error("no " .. tostring(unit) .. " came", 0)
    d.x, d.y, d.targetx, d.targety = x, y, x, y
    return d
  end
  function T.ally(unit, x, y, class)
    x, y = at(x, y)
    -- One the game has no pictures of would stop it at its next frame.
    if not rawget(_G, (unit == "base" and "allied" or tostring(unit)) .. "_idle") then error("there is no unit " .. tostring(unit), 0) end
    return QM.Abilities.make_soldier(unit, class, x, y) or error("no " .. tostring(unit) .. " came", 0)
  end
  function T.vehicle(tag, x, y, opts)
    x, y = at(x, y)
    return QM.Vehicles.spawn(tag, x, y, opts) or error("no " .. tostring(tag) .. " came", 0)
  end
  function T.explode(tag, x, y)
    x, y = at(x, y)
    local X = QM.Explosions
    createExplosion(X and X.tag and X.tag(named(X.defs, tag)) or tag, x, y, T.me())
  end
  function T.fire(id, x, y)
    x, y = at(x, y)
    local G = QM.Ordnance
    local g = G.byId[named(G.byId, id)] or error("there is no ordnance " .. tostring(id), 0)
    if CALLED[g.kind] or g.guided then return G.callIn(g, x, y, T.me()) end
    return G.fire(T.me(), g, x, y)
  end
  local function each(what, fn)
    local men, n = T.picked(), 0
    for _, d in ipairs(men) do if fn(d) ~= false then n = n + 1 end end
    if n == 0 then error("nobody took " .. tostring(what), 0) end
    return n .. " of " .. #men
  end
  function T.give(weapon) return each(weapon, function(d) weaponCreator(d.weapon, weapon) end) end
  function T.buff(name) return each(name, function(d) return QM.Buffs.give(d, named(QM.Buffs.defs, name)) end) end
  function T.perk(name) return each(name, function(d) return QM.Perks.give(d, named(QM.Perks.defs, name)) end) end
  function T.ability(id, x, y)
    x, y = at(x, y)
    local d = QM.Abilities.defs[named(QM.Abilities.defs, id)] or error("no mod has an ability " .. tostring(id), 0)
    return QM.Abilities._run(d, x, y)
  end
  function T.wave(id)
    battle()
    for _, e in ipairs(QM.Waves.list()) do
      if e.id == id or tostring(e.id):match("#%d+$") == "#" .. tostring(id) then
        local men, vehicles = QM.Waves.spawn(e)
        return #men .. " soldiers, " .. #vehicles .. " vehicles"
      end
    end
    error("no mod has a wave " .. tostring(id), 0)
  end
  function T.condition(...)
    return QM.Conditions.set({ ... }) or error("nothing changed: it has to be a condition's id, in a battle of the Campaign", 0)
  end

  -- The tables a mod's Lua hands to QM.Data, by mod, without anything being done with them.
  local function tables_of(hand)
    local D = QM.Data
    local mods, readers = D.mods, D.readers
    D.mods, D.readers = {}, setmetatable({}, { __index = function() return function() end end })
    local ok, why = pcall(hand, { Data = D })
    local got = D.mods
    D.mods, D.readers = mods, readers
    if not ok then error(why, 0) end
    return got
  end
  local function same(a, b)
    if type(a) ~= "table" or type(b) ~= "table" then return a == b end
    for k, v in pairs(a) do if not same(v, b[k]) then return false end end
    for k in pairs(b) do if a[k] == nil then return false end end
    return true
  end
  -- A list's entries by their name, a table's by their keys.
  local function entries(t)
    local out = {}
    for k, v in pairs(t) do
      local id = type(k) == "number" and type(v) == "table" and (v.id or v.tag or v.replaces)
      out[type(id) == "string" and id or k] = v
    end
    return out
  end
  -- What was there and is not now, by its path: tables in tables down to `deep`.
  local function gone(was, now, path, deep, out)
    now = entries(now)
    for k, v in pairs(entries(was)) do
      local at = path .. "." .. tostring(k)
      if now[k] == nil then out[#out + 1] = at
      elseif deep > 1 and type(v) == "table" and type(now[k]) == "table" then gone(v, now[k], at, deep - 1, out) end
    end
  end
  -- The loader hands some tables on as lists in a table of its own.
  local function flat(t)
    if type(t) ~= "table" or not t.root then return t end
    local out = {}
    for _, l in ipairs({ t.list or {}, t.explosions or {} }) do for _, e in ipairs(l) do out[#out + 1] = e end end
    return out
  end
  -- How deep a table's reader puts new values over the old ones; 1 where it takes each entry whole.
  local DEEP = { vehicles = 3, vehicle_variants = 3, bodies = 2, perks = 2, abilities = 2, conditions = 2, sound_lines = 2 }
  -- What takes a mod's own out again, for the readers that would add to it.
  local OUT = {
    strings = function(_, t) for from in pairs(t) do QM.Strings.remove(from) end end,
    spawn_zones = function(id, t) for i, z in ipairs(t) do QM.Spawns.remove(id .. ":" .. tostring(z.id or i)) end end,
    map = function(id, t)
      for i = #QM.Map.mods, 1, -1 do if QM.Map.mods[i].id == id then table.remove(QM.Map.mods, i) end end
      if t.types then QM.Maps.classic(id, {}) end
      -- A picture's variants are one list for all mods: the others' come back.
      local mine = t.variants or {}
      for name in pairs(mine) do QM.Map.variants[name] = nil end
      for other, all in pairs(QM.Data.mods) do
        for name, v in pairs(other ~= id and all.map and all.map.variants or {}) do
          if mine[name] then QM.Map.set_variants(name, v.list or {}, v.weight, other) end
        end
      end
    end,
    waves = function(id) QM.Waves.add(id, {}) end,
    campaign = function(id) QM.Campaign.add(id, {}) end,
    civilians = function(id)
      local C = QM.Civilians
      for i = #C.groups, 1, -1 do
        local g = C.groups[i]
        if g.owner == id then C.byKey[g.key] = nil table.remove(C.groups, i) end
      end
    end,
    hud = function(id, t)
      if t.hide then QM.Hud.show(id, t.hide) end
      if t.lines then QM.Hud.lines(id, nil) end
      for name in pairs(t.rows or {}) do QM.Hud.remove(name == "main" and name or id .. ":" .. name) end
      for _, b in ipairs(t.buttons or {}) do QM.Hud.remove(id .. ":" .. tostring(b.id)) end
    end,
    scenes = function(id, t) for key in pairs(t) do QM.Scenes.remove(id .. ":" .. key) end end,
    structures = function(id, t) for key in pairs(t) do QM.Structures.define(key, nil, id) end end,
    ordnance = function(_, t)
      for _, g in ipairs(t.list or {}) do QM.Ordnance.byId[g.id] = nil end
      for _, e in ipairs(t.explosions or {}) do
        if e.replaces then QM.Explosions.changes[QM.Explosions.tag(e.replaces)] = nil end
      end
    end,
    weapons = function(_, t)
      for _, w in ipairs(t) do
        QM.Weapons.clear(w.tag)
        for _, pool in ipairs(w.pools or {}) do
          local add = (QM.Pools.edits[pool] or {}).add or {}
          for i = #add, 1, -1 do if add[i] == w.tag then table.remove(add, i) break end end
        end
      end
    end,
    -- The other mods' come back with it.
    pools = function(id, t)
      for name in pairs(t) do QM.Pools.clear(name) end
      for other, all in pairs(QM.Data.mods) do
        if other ~= id and all.pools then
          local again = {}
          for name in pairs(t) do again[name] = all.pools[name] end
          QM.Pools.load(other, again)
        end
      end
      -- So do the weapons that name a pool themselves.
      for _, all in pairs(QM.Data.mods) do
        for _, w in ipairs(all.weapons or {}) do
          for _, p in ipairs(w.pools or {}) do if t[p] then QM.Pools.edit(p, { add = { w.tag } }) end end
        end
      end
    end,
  }
  local NOTHING_STAYS = { strings = true, spawn_zones = true, map = true, scenes = true, structures = true, pools = true, waves = true, civilians = true, campaign = true, hud = true }

  -- The mod's data tables as they are now, in the game that runs. A line for each: "done" and the
  -- table, or "stays" and what was taken out but holds until the game starts again.
  function T.sent(before, now)
    local old, new, said = tables_of(before), tables_of(now), {}
    for id, all in pairs(old) do new[id] = new[id] or {} end
    for id, all in pairs(new) do
      local was, names = old[id] or {}, {}
      for name in pairs(all) do names[#names + 1] = name end
      for name in pairs(was) do if all[name] == nil then names[#names + 1] = name end end
      table.sort(names)
      -- What others are made of comes first: a perk's buff, a button's ability.
      for _, name in ipairs(names) do
        if not same(was[name], all[name]) then
          if was[name] and OUT[name] then
            local ok, why = pcall(OUT[name], id, was[name])
            if not ok then said[#said + 1] = "stays " .. name .. ": " .. tostring(why) end
          end
          if was[name] and not NOTHING_STAYS[name] then
            local left = {}
            gone(flat(was[name]), flat(all[name]) or {}, name, DEEP[name] or 1, left)
            table.sort(left)
            for _, l in ipairs(left) do said[#said + 1] = "stays " .. l end
          end
          (QM.Data.mods[id] or {})[name] = nil
          if all[name] then QM.Data.apply(id, { [name] = all[name] }) end
          said[#said + 1] = "done " .. name
        end
      end
    end
    return table.concat(said, "\n")
  end

  local env = setmetatable({}, {
    __index = function(_, k)
      local v = T[k]
      if v == nil then v = _G[k] end
      return v
    end,
    __newindex = function(_, k, v) _G[k] = v end,
  })

  -- What a line gives, or what it does.
  local function run(code)
    L.said = {}
    local chunk, why = loadstring("return " .. code, "=console")
    if not chunk then chunk, why = loadstring(code, "=console") end
    if not chunk then return false, why end
    setfenv(chunk, env)
    local r = { pcall(chunk) }
    if not r[1] then return false, tostring(r[2]) end
    local n = 0
    for i in pairs(r) do n = math.max(n, i) end
    for i = 2, n do L.said[#L.said + 1] = show(r[i], 0) end
    return true, ""
  end

  -- Where a test begins: the menus are gone through as a player does, a page each few frames.
  -- Omaha waits for its landing, which stays the player's.
  local STARTS = {
    classic = { function() menu_classicButton() end, function() if player.gameState ~= 0 then mnb2SubDeploy1Button() end end },
    campaign = { function() menu_campaignButton() end, function() if player.gameState ~= 0 then menu_goButton() end end },
    trench = { function() menu_trenchButton() end, function() if player.gameState ~= 0 then require("includes/trenchMenu").start() end end },
  }
  local function begin(name)
    if type(player) ~= "table" then return false end
    local steps = STARTS[name]
    if not steps then return true end
    if not L.step then
      -- Past the logos and the first start's questions.
      player.brutalityWarn, player.gameState, menuPage = 1, 1, 1
      logoFade, textFade, bgFade, uiFade, titleFade, dateFade, logoFadeLoaded = 0, 0, 101, 255, 255, 120, 1
      L.step = 0
      return false
    end
    L.step = L.step + 1
    local ok, why = pcall(steps[L.step])
    if not ok then print("[QuarterMaster] ERROR: the test could not start in " .. name .. ": " .. tostring(why)) return true end
    return L.step >= #steps
  end

  function L.tick()
    wait = wait - 1
    if wait > 0 then return end
    wait = 10
    if start and start ~= "" then
      if begin(start) then start = nil end
      return
    end
    if not L.ready then L.ready = qm.live_say("ready", "") end
    local id, code = qm.live_take()
    if not id then return end
    local ok, why = run(code)
    if not ok then L.said[#L.said + 1] = why end
    qm.live_say(id, (ok and "ok\n" or "error\n") .. table.concat(L.said, "\n"))
    wait = 1
  end
  L.run = run
  return L
end
