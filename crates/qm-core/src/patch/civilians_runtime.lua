-- QuarterMaster: civilians (QM.Civilians)
-- [[civilians]] in qm.toml and a faction: people of neither side on the battle map. Each entry is
-- a group: count of them each battle (a number or { min, max }; none when its chance in 100
-- fails), in the Campaign battles its
-- where holds (every battle without one), starting in and around the map's buildings (spawn =
-- "houses") or anywhere. They wander near where they started and run from gunfire and blasts.
-- Each is drawn with one of the group's looks, picked by weight, as the game draws its soldiers:
-- frames named and sized as theirs (idle, pinned, dead, deadBBQ, buringMan1-4, each shown at the
-- game's frame's size, so art made for a soldier's frame fits), plus scared, sized as idle. Only
-- idle is needed: they walk in it, as soldiers do, and run in it without scared; deadBBQ and
-- buringMan1-4 are the soldiers' own unless a look has its own. scale (1) sizes them against
-- the soldiers. The living cast the soldiers' shadow.
--   What they do differently: they wander, run from gunfire and blasts, drop (pinned, for a
--   look with that frame) when it is close, and burn as soldiers do in fire and a flamethrower's
--   flame, ending as the soldiers' burnt body.
--   What hurts them: a missed shot passing close (stray in 100 that it hits the first one on
--   its line), explosions (as they hurt the game's animals), air bursts and fire. The soldier
--   who kills one (with a flamethrower too) loses penalty_xp experience. A hidden fighter
--   (hidden = { unit, class, chance, range }) is drawn as a civilian until one of the player's
--   soldiers comes within range: then he may show himself, an enemy soldier of unit
--   (QM.Waves.soldier) where he stood.
--   QM.Civilians.add(owner, list[, first]) and .load(mod_id, list) take the groups;
--   QM.Civilians.list() -> those on the map (each with x, y, health, look, dead, hidden);
--   QM.Civilians.spawn(x, y[, owner[, look]]) -> one more; QM.Civilians.hurt(c, amount[, by]);
--   QM.Civilians.scare(x, y[, radius]); QM.Civilians.burn(c[, by]) sets one on fire;
--   QM.Civilians.reveal(c) -> the fighter.
-- Events: civilian_hit (civilian, by, damage), civilian_killed (civilian, by, how: "shot",
-- "explosion" or "fire"), civilian_revealed (civilian, soldier). by is the soldier or vehicle that did it, nil when none did.
-- They are kept in player.qmCivilians, plain data the save keeps; the game itself never reads
-- it, so a save loads without QuarterMaster (with no civilians). The game's drawing code asks
-- __qm_civ_draw() where it draws its animals; the game's own update functions move them.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Civilians then
    local C = { groups = {}, byKey = {}, installed = false }
    _G.QM.Civilians = C

    C.FLEE = 3            -- how much faster a scared one runs
    C.SCARE_SHOT = 150    -- shots scare those this close to the shooter or the target
    C.SCARE_BLAST = 300
    C.LINE = 18           -- a stray hits one this close to the shot's line
    C.PAST = 150          -- a missed shot flies on this far past its target
    C.PIN = 100           -- gunfire or a blast this close drops one with a pinned frame
    -- Their frames: the game's soldier frames of the same names, and each shown at the size of
    -- that frame (scared at idle's); the game draws them at half that.
    C.FRAMES = { "idle", "scared", "pinned", "dead", "deadBBQ", "buringMan1", "buringMan2", "buringMan3", "buringMan4" }
    C.BOX = { idle = { 100, 100 }, scared = { 100, 100 }, pinned = { 67, 115 }, dead = { 94, 116 },
      deadBBQ = { 119, 138 }, buringMan1 = { 104, 63 }, buringMan2 = { 123, 54 }, buringMan3 = { 119, 45 },
      buringMan4 = { 104, 63 } }

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Civilians", tostring(msg)) else print("[QM][Civilians] " .. tostring(msg)) end
    end

    local atan2 = math.atan2 or math.atan
    local unpack = table.unpack or unpack
    local function random(n)
      n = math.max(1, math.floor(n))
      local r = rawget(_G, "randNbr")
      if type(r) == "function" then return r(n) end
      return math.random(1, n)
    end

    local function emit(name, ...)
      local E = _G.QM and _G.QM.Events
      if E and E.emit then pcall(E.emit, name, ...) end
    end

    local function game(name, ...)
      local f = rawget(_G, name)
      if type(f) ~= "function" then return nil end
      local ok, r = pcall(f, ...)
      if ok then return r end
      return nil
    end

    local function plist(key)
      local p = rawget(_G, "player")
      local t = type(p) == "table" and p[key]
      return type(t) == "table" and t or {}
    end

    local function image(v)
      if type(v) == "string" then v = rawget(_G, v) end
      if (type(v) == "table" or type(v) == "userdata") and v.getWidth then return v end
      return nil
    end

    -- A frame: an image or a game image's name, or (from qm.toml) a file path; the first of a
    -- list.
    local function frameImage(v, file)
      if type(v) == "table" and not v.getWidth then v = v[1] end
      if v == nil then return nil end
      if file then
        local D = _G.QM and _G.QM.Data
        return D and D.image and D.image(v) or nil
      end
      return image(v)
    end

    function C.look(l)
      local look = { id = tostring(l.id or "look"), weight = tonumber(l.weight) or 1, frames = {} }
      local S = _G.QM and _G.QM.Sprites
      for _, name in ipairs(C.FRAMES) do
        local img
        if type(l.frames) == "table" and l.frames[name] ~= nil then img = frameImage(l.frames[name], false) end
        if not img and type(l.files) == "table" and l.files[name] ~= nil then img = frameImage(l.files[name], true) end
        if img then
          -- Shown at the game's frame's size, as a unit's art is.
          if S and S.setSize then pcall(S.setSize, img, C.BOX[name][1], C.BOX[name][2]) end
          look.frames[name] = img
        end
      end
      if not look.frames.idle then
        warn("look " .. look.id .. " has no idle frame; left out")
        return nil
      end
      return look
    end

    local function pair(v, lo, hi)
      if type(v) == "table" then
        return math.floor(tonumber(v[1]) or lo), math.floor(tonumber(v[2]) or tonumber(v[1]) or hi)
      end
      local n = tonumber(v)
      if n then return math.floor(n), math.floor(n) end
      return lo, hi
    end

    function C.group(owner, i, d)
      local g = { owner = owner, key = tostring(owner) .. "#" .. i, where = d.where,
        spawn = d.spawn == "anywhere" and "anywhere" or "houses",
        speed = tonumber(d.speed) or 30, health = tonumber(d.health) or 100,
        stray = tonumber(d.stray) or 30, scale = tonumber(d.scale) or 1, chance = tonumber(d.chance) or 100,
        looks = {}, lookById = {} }
      g.count = { pair(d.count, 8, 8) }
      local pen = d.penalty_xp
      if pen == nil and type(d.penalty) == "table" then pen = d.penalty.xp end
      g.penalty = tonumber(pen)
      if type(d.hidden) == "table" then
        g.hidden = { unit = d.hidden.unit or "base", class = d.hidden.class,
          chance = tonumber(d.hidden.chance) or 0, range = tonumber(d.hidden.range) or 250 }
      end
      for _, l in ipairs(d.looks or {}) do
        local look = C.look(l)
        if look then
          g.looks[#g.looks + 1] = look
          g.lookById[look.id] = look
        end
      end
      if #g.looks == 0 then
        warn(g.key .. ": no look can be drawn; left out")
        return nil
      end
      return g
    end

    function C.add(owner, list, first)
      if type(list) ~= "table" then return end
      if list.looks then list = { list } end
      local n = 0
      for i, d in ipairs(list) do
        local g = type(d) == "table" and C.group(owner, i, d)
        if g then
          local old = C.byKey[g.key]
          local at
          for j, gg in ipairs(C.groups) do if gg == old then at = j end end
          if at then
            C.groups[at] = g  -- the same owner's group again (a faction on both sides): once
          elseif first then
            table.insert(C.groups, 1 + n, g)
          else
            C.groups[#C.groups + 1] = g
          end
          C.byKey[g.key] = g
          n = n + 1
        end
      end
      if n > 0 then C.install() end
    end

    function C.load(mod_id, list) C.add(mod_id, list, false) end

    function C.list()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return {} end
      if type(p.qmCivilians) ~= "table" then p.qmCivilians = {} end
      return p.qmCivilians
    end

    local function weighted(looks)
      local total = 0
      for _, l in ipairs(looks) do total = total + math.max(0, l.weight) end
      if total <= 0 then return looks[1] end
      local r = random(1000) / 1000 * total
      for _, l in ipairs(looks) do
        r = r - math.max(0, l.weight)
        if r <= 0 then return l end
      end
      return looks[#looks]
    end

    local function mapEnd()
      local p = rawget(_G, "player")
      return math.max(1280, tonumber(type(p) == "table" and p.endLine) or 3000)
    end

    local function high() return type(__qm_h) == "function" and __qm_h() or 720 end
    local function clampY(y) return math.max(30, math.min(high() - 30, y)) end
    local function clampX(x) return math.max(10, math.min(mapEnd() - 10, x)) end

    -- The map's buildings: player.groundType's floors of houses, churches, city blocks and ruins
    -- (wood, cover 40 and up; the trucks are wood of 30, and a boxcar's floor, wood of 40, is left
    -- out by its building) and of workshops and ruins (concrete under 75; its bunkers, gun pits
    -- and tombs are 75 and up).
    function C.houses()
      local out = {}
      local wagons = {}
      for _, b in ipairs(plist("buildings")) do
        if type(b) == "table" and b.name == "boxCar" and b.cheeseID ~= nil then wagons[b.cheeseID] = true end
      end
      for _, gt in ipairs(plist("groundType")) do
        local w, l = tonumber(gt.width) or 0, tonumber(gt.length) or 0
        local cover = tonumber(gt.cover) or 0
        local house = (gt.name == "wood" and cover >= 40 and not (gt.cheeseID ~= nil and wagons[gt.cheeseID]))
          or (gt.name == "concrete" and cover > 40 and cover < 75)
        if w > 20 and l > 20 and house and type(gt.x) == "number" and type(gt.y) == "number" then
          out[#out + 1] = gt
        end
      end
      return out
    end

    local function startX()
      local front = game("alliedFrontLine")
      return (tonumber(front) or 0) + 300
    end

    local function spot(g, houses)
      if g.spawn == "houses" and #houses > 0 then
        local h = houses[random(#houses)]
        local w, l = tonumber(h.width), tonumber(h.length)
        if random(100) <= 70 then
          return clampX(h.x + 10 + random(math.max(1, w - 20))), clampY(h.y + 10 + random(math.max(1, l - 20)))
        end
        local a = math.rad(random(360))
        local r = 40 + random(80)
        return clampX(h.x + w / 2 + math.cos(a) * (w / 2 + r)), clampY(h.y + l / 2 + math.sin(a) * (l / 2 + r))
      end
      local x0 = math.min(startX(), mapEnd() - 200)
      return clampX(x0 + random(math.max(1, mapEnd() - x0 - 100))), clampY(30 + random(high() - 60))
    end

    local function make(g, x, y, look)
      local c = { key = g.key, look = look.id, x = x, y = y, tx = x, ty = y, hx = x, hy = y,
        health = g.health, fear = 0, rot = math.rad(random(360)), wait = random(4), t = 0 }
      if g.hidden and g.hidden.chance > 0 and random(100) <= g.hidden.chance then c.hidden = true end
      local l = C.list()
      l[#l + 1] = c
      return c
    end

    function C.spawn(x, y, owner, lookId)
      local g
      for _, gg in ipairs(C.groups) do
        if owner == nil or gg.owner == owner then g = gg break end
      end
      if not g then
        warn("spawn: no civilians" .. (owner and (" of " .. tostring(owner)) or "") .. " to make one from")
        return nil
      end
      C.install()
      local look = lookId and g.lookById[lookId] or weighted(g.looks)
      return make(g, tonumber(x) or 0, tonumber(y) or 0, look)
    end

    -- The groups that hold in this battle: those without a where everywhere, those with one
    -- only in the Campaign battles it names.
    function C.holding()
      local out = {}
      local W = _G.QM and _G.QM.Where
      for _, g in ipairs(C.groups) do
        local holds
        if g.where == nil then holds = true
        else holds = W ~= nil and W.check(g.where) ~= nil end
        if holds then out[#out + 1] = g end
      end
      return out
    end

    function C.populate()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      p.qmCivilians = {}
      local houses = C.houses()
      local n = 0
      for _, g in ipairs(C.holding()) do
        local lo, hi = g.count[1], g.count[2]
        local count = lo + random(math.max(1, hi - lo + 1)) - 1
        if g.chance < 100 and random(100) > g.chance then count = 0 end
        for _ = 1, count do
          local x, y = spot(g, houses)
          make(g, x, y, weighted(g.looks))
          n = n + 1
        end
      end
      p.qmCivSpawned = 1
      if n > 0 then print("[QM][Civilians] " .. n .. " on the map") end
    end

    local function living(c) return c and not c.dead and not c.gone end

    local function lookOf(c)
      local g = C.byKey[c.key]
      return g, g and (g.lookById[c.look] or g.looks[1])
    end

    -- A game sound, as loud as the game plays it at the civilian.
    local function sound(name, c)
      local snd = rawget(_G, name)
      if not (snd and snd.clone) then return end
      pcall(function()
        local x = snd:clone()
        x:setVolume((tonumber(game("stepScale", c)) or 1) / 2.3)
        x:play()
      end)
    end

    -- Runs from (x, y); one close to it with a pinned frame drops first, as soldiers do.
    function C.scare(x, y, radius, nopin)
      radius = tonumber(radius) or C.SCARE_BLAST
      for _, c in ipairs(C.list()) do
        if living(c) and not c.burn then
          local dx, dy = c.x - x, c.y - y
          local d = math.sqrt(dx * dx + dy * dy)
          if d < radius then
            local _, look = lookOf(c)
            if not nopin and d < C.PIN and look and look.frames.pinned and not (c.pin and c.pin > 0) then
              c.pin = 2 + random(3)
            end
            c.fear = (c.pin or 0) + 5 + random(5)
            local a = d > 1 and atan2(dy, dx) or math.rad(random(360))
            local run = 200 + random(150)
            c.tx, c.ty = clampX(c.x + math.cos(a) * run), clampY(c.y + math.sin(a) * run)
            c.wait = 0
          end
        end
      end
    end

    -- Who set each burning one alight, for the penalty; not kept in the save.
    local burners = setmetatable({}, { __mode = "k" })

    local function kill(c, by, how)
      c.dead = true
      c.fear, c.pin = 0, nil
      if c.burn or how == "fire" then c.bbq, c.burn = true, nil end
      local g = C.byKey[c.key]
      local pen = g and g.penalty
      if pen and pen > 0 and not c.hidden and type(by) == "table" and type(by.xp) == "number" then
        by.xp = math.max(0, by.xp - pen)
        game("floatyText", by, "-" .. pen .. " XP")
      end
      emit("civilian_killed", c, by, how)
    end

    function C.hurt(c, amount, by, how)
      if not living(c) then return end
      amount = tonumber(amount) or 0
      if amount <= 0 then return end
      c.health = (tonumber(c.health) or 0) - amount
      if how ~= "fire" then game("spawnBlood", c) end
      emit("civilian_hit", c, by, amount)
      if how ~= "fire" then C.scare(c.x, c.y, 80) end
      if c.health <= 0 then kill(c, by, how) end
    end

    -- On fire, as a soldier: runs about, burning, until it dies or the fire does.
    function C.burn(c, by)
      if not living(c) or c.burn then return end
      c.burn, c.pin, c.bt, c.bf = true, nil, 0, random(4)
      burners[c] = type(by) == "table" and by or nil
      c.tx, c.ty, c.wait = clampX(random(mapEnd())), clampY(random(high())), 0
      sound("burning" .. random(4), c)
      sound("fireSound" .. random(4), c)
    end

    function C.reveal(c)
      if not living(c) then return nil end
      local g = C.byKey[c.key]
      local h = g and g.hidden or { unit = "base" }
      local Wv = _G.QM and _G.QM.Waves
      if not (Wv and Wv.soldier) then
        warn("this QuarterMaster has no QM.Waves; a hidden fighter stays a civilian")
        c.hidden = nil
        return nil
      end
      local ok, s = pcall(Wv.soldier, h.unit, c.x, c.y, h.class)
      if not ok then
        warn("a hidden fighter could not be made: " .. tostring(s))
        c.hidden = nil
        return nil
      end
      c.gone = true
      c.hidden = nil
      emit("civilian_revealed", c, s)
      return s
    end

    local function alliedNear(x, y, range)
      for _, d in ipairs(plist("deployedTroops")) do
        if type(d) == "table" and d.faction == "allied" and (tonumber(d.health) or 0) > 0 and d.dead ~= 1
          and type(d.x) == "number" and d.x ~= 10000 then
          local dx, dy = d.x - x, d.y - y
          if dx * dx + dy * dy < range * range then return d end
        end
      end
      return nil
    end

    function C.step(c, dt)
      local g = C.byKey[c.key]
      if c.dead or c.gone then return end
      if c.fear > 0 then c.fear = math.max(0, c.fear - dt) end
      -- Burning, as the game's soldiers burn: a new frame and a little hurt a few times a
      -- second, now and then a new way to run.
      if c.burn then
        c.bt = (c.bt or 0) - dt
        if c.bt <= 0 then
          c.bt = random(10) / 20
          c.bf = random(4)
          c.health = (tonumber(c.health) or 0) - (random(4) - 1)
          if c.health <= 0 then kill(c, burners[c], "fire") return end
          if random(100) <= 10 then c.tx, c.ty = clampX(random(mapEnd())), clampY(random(high())) end
        end
        c.fear = math.max(c.fear, 1)
      end
      -- Pinned: down where it is, then up and running.
      if c.pin and c.pin > 0 then
        c.pin = c.pin - dt
        if c.pin > 0 then
          c.moving = false
          return
        end
        c.pin = nil
      end
      -- A hidden fighter, once a second.
      if c.hidden and g and g.hidden then
        c.check = (c.check or 0) - dt
        if c.check <= 0 then
          c.check = 1
          if alliedNear(c.x, c.y, g.hidden.range) and random(100) <= 25 then
            C.reveal(c)
            return
          end
        end
      end
      local dx, dy = c.tx - c.x, c.ty - c.y
      local d = math.sqrt(dx * dx + dy * dy)
      if d >= 4 then
        local sp = (g and g.speed or 30) * (c.fear > 0 and C.FLEE or 1)
        c.rot = atan2(dy, dx) - math.pi / 2
        local step = math.min(d, sp * dt)
        c.x, c.y = c.x + dx / d * step, c.y + dy / d * step
        c.moving = true
      else
        c.moving = false
        c.wait = (c.wait or 0) - dt
        if c.wait <= 0 then
          if c.burn then
            c.tx, c.ty, c.wait = clampX(random(mapEnd())), clampY(random(high())), 0
          elseif c.fear > 0 then
            local a = math.rad(random(360))
            c.tx, c.ty = clampX(c.x + math.cos(a) * 150), clampY(c.y + math.sin(a) * 150)
            c.wait = 0
          else
            c.wait = 2 + random(5)
            c.tx, c.ty = clampX(c.hx + 80 - random(160)), clampY(c.hy + 80 - random(160))
          end
        end
      end
    end

    -- Fire, once a second as the game burns its soldiers: in a fire's reach hurt, and maybe
    -- set alight; nearer, a body burns to the soldiers' burnt one. Those near run from it.
    function C.fires()
      for _, f in ipairs(plist("fire")) do
        local size = type(f) == "table" and tonumber(f.size) or 0
        if size > 0.2 and type(f.x) == "number" and type(f.y) == "number" then
          local near = false
          for _, c in ipairs(C.list()) do
            if not c.gone then
              local dx, dy = c.x - f.x, c.y - f.y
              local d = math.sqrt(dx * dx + dy * dy)
              if c.dead then
                if not c.bbq and d < size * 50 then c.bbq = true end
              elseif d < size * 75 then
                C.hurt(c, random(size * 10 + 1), nil, "fire")
                if living(c) and not c.burn and random(100) < size * 15 then C.burn(c, nil) end
              end
              if living(c) and not c.burn and d < size * 150 then near = true end
            end
          end
          if near then C.scare(f.x, f.y, size * 150, true) end
        end
      end
    end

    -- A flamethrower's flame, as it sets the game's soldiers alight: within 300, in its cone.
    function C.flames()
      for _, s in ipairs(plist("deployedTroops")) do
        if type(s) == "table" and (tonumber(s.flaming) or 0) > 0 and (tonumber(s.health) or 0) > 10
          and (tonumber(s.pinned) or 0) < 1 and (tonumber(s.onFire) or 0) < 1 and type(s.x) == "number" then
          for _, c in ipairs(C.list()) do
            if living(c) and not c.burn and (c.x - s.x) ^ 2 + (c.y - s.y) ^ 2 < 300 * 300
              and game("coneOfVision", s, c, 30) then
              C.burn(c, s)
            end
          end
        end
      end
    end

    function C.update(dt)
      dt = tonumber(dt) or 0
      if dt <= 0 then return end
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(p.qmCivilians) ~= "table" then return end
      C.flames()
      C.fireT = (C.fireT or 0) + dt
      if C.fireT >= 1 then
        C.fireT = C.fireT - 1
        C.fires()
      end
      for _, c in ipairs(p.qmCivilians) do
        local ok, err = pcall(C.step, c, dt)
        if not ok then
          warn(tostring(err))
          c.gone = true
        end
      end
    end

    -- Shots: a miss flies on past its target; the first civilian close to its line may be hit.
    function C.shot(sx, sy, tx, ty, by, missed, stray)
      if not (sx and sy and tx and ty) then return end
      C.scare(tx, ty, C.SCARE_SHOT)
      C.scare(sx, sy, C.SCARE_SHOT * 0.5)
      if not missed then return end
      local dx, dy = tx - sx, ty - sy
      local len = math.sqrt(dx * dx + dy * dy)
      if len < 1 then return end
      local ux, uy = dx / len, dy / len
      local best, bestAlong
      for _, c in ipairs(C.list()) do
        if living(c) then
          local cx, cy = c.x - sx, c.y - sy
          local along = cx * ux + cy * uy
          if along > 20 and along < len + C.PAST then
            local off = math.abs(cx * uy - cy * ux)
            if off < C.LINE and (bestAlong == nil or along < bestAlong) then best, bestAlong = c, along end
          end
        end
      end
      if best then
        local g = C.byKey[best.key]
        local chance = stray or (g and g.stray) or 30
        if random(100) <= chance then C.hurt(best, 25 + random(35), by, "shot") end
      end
    end

    local function troop(id)
      local conv = rawget(_G, "convertedId")
      local i = id
      if type(conv) == "function" then
        local ok, r = pcall(conv, id)
        if ok then i = r end
      end
      return plist("deployedTroops")[i]
    end

    local function pos(u)
      if type(u) == "table" and type(u.x) == "number" and type(u.y) == "number" then return u.x, u.y end
      return nil
    end

    -- An explosion, as the game's animals take one: inside half its blast killed, in its
    -- fragments' reach hurt (a third of that twice as far), when it can see them.
    function C.blast(e)
      if type(e) ~= "table" or type(e.x) ~= "number" or type(e.y) ~= "number" then return end
      local blast = (tonumber(e.blastRadius) or 0) / 2
      local frag = tonumber(e.fragRadius) or 0
      local fd = tonumber(e.fragDamage) or 0
      local by = type(e.dad) == "table" and e.dad or nil
      if by == nil then
        local CE = _G.QM and _G.QM.Events and _G.QM.Events.combat
        by = CE and type(CE.shooter) == "table" and CE.shooter or nil
      end
      local any = false
      for _, c in ipairs(C.list()) do
        if living(c) then
          local dx, dy = c.x - e.x, c.y - e.y
          local d = math.sqrt(dx * dx + dy * dy)
          local seen = d < 2 * frag and (rawget(_G, "los") == nil or game("los", e.x, c.x, e.y, c.y) ~= false)
          if seen then
            if d < blast then C.hurt(c, c.health + 1, by, "explosion")
            elseif d < frag and fd > 0 then C.hurt(c, random(fd), by, "explosion")
            elseif fd >= 3 then C.hurt(c, random(math.floor(fd / 3)), by, "explosion") end
          end
          if d < C.SCARE_BLAST then any = true end
        end
      end
      if any then C.scare(e.x, e.y, C.SCARE_BLAST) end
    end

    local function wrap(name, make)
      if type(rawget(_G, name)) ~= "function" then return false end
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then w(name, make) else rawset(_G, name, make(rawget(_G, name))) end
      return true
    end

    local function guarded(f, ...)
      local ok, err = pcall(f, ...)
      if not ok then warn(tostring(err)) end
    end

    function C.install()
      if C.installed or type(rawget(_G, "neutralsUpdate")) ~= "function" then return end
      C.installed = true
      wrap("neutralsUpdate", function(orig) return function(dt, ...)
        local r = { orig(dt, ...) }
        guarded(C.update, dt)
        return unpack(r)
      end end)
      wrap("mapReset", function(orig) return function(...)
        local r = { orig(...) }
        local p = rawget(_G, "player")
        if type(p) == "table" then p.qmCivilians, p.qmCivSpawned = {}, nil end
        return unpack(r)
      end end)
      -- soldierMissed / soldierHit (shooter id, target id): a soldier's shot at a soldier.
      wrap("soldierMissed", function(orig) return function(a1, a2, ...)
        local s, t = troop(a1), troop(a2)
        local sx, sy = pos(s)
        local tx, ty = pos(t)
        guarded(C.shot, sx, sy, tx, ty, s, true)
        return orig(a1, a2, ...)
      end end)
      wrap("soldierHit", function(orig) return function(a1, a2, ...)
        local s, t = troop(a1), troop(a2)
        local sx, sy = pos(s)
        local tx, ty = pos(t)
        guarded(C.shot, sx, sy, tx, ty, s, false)
        return orig(a1, a2, ...)
      end end)
      -- soldierMissed2 / soldierHit2 (vehicle index, target index): a vehicle's machine gun.
      wrap("soldierMissed2", function(orig) return function(a1, a2, ...)
        local v, t = plist("deployedVehicles")[a1], plist("deployedTroops")[a2]
        local sx, sy = pos(v)
        local tx, ty = pos(t)
        guarded(C.shot, sx, sy, tx, ty, v, true)
        return orig(a1, a2, ...)
      end end)
      wrap("soldierHit2", function(orig) return function(a1, a2, ...)
        local v, t = plist("deployedVehicles")[a1], plist("deployedTroops")[a2]
        local sx, sy = pos(v)
        local tx, ty = pos(t)
        guarded(C.shot, sx, sy, tx, ty, v, false)
        return orig(a1, a2, ...)
      end end)
      wrap("createExplosion", function(orig) return function(...)
        local before = #plist("explosions")
        local r = { orig(...) }
        local list = plist("explosions")
        if #list > before then guarded(C.blast, list[#list]) end
        return unpack(r)
      end end)
      wrap("airBurst", function(orig) return function(x, y, ...)
        local r = { orig(x, y, ...) }
        if type(x) == "number" and type(y) == "number" then
          guarded(function()
            for _, c in ipairs(C.list()) do
              if living(c) and (c.x - x) ^ 2 + (c.y - y) ^ 2 < 300 * 300 then C.hurt(c, random(35), nil, "explosion") end
            end
            C.scare(x, y, 300)
          end)
        end
        return unpack(r)
      end end)
      local E = _G.QM and _G.QM.Events
      if E and E.on then
        E.on("battle_start", function()
          local p = rawget(_G, "player")
          if type(p) == "table" and p.qmCivSpawned ~= 1 then C.populate() end
        end, "qm:civilians")
      end
    end

    -- The frame it is in, and whether an idle frame lies down for a missing dead one. deadBBQ
    -- and buringMan1-4 are the soldiers' own unless the look has its own.
    local function frame(look, c)
      local f = look.frames
      if c.dead then
        if c.bbq then return f.deadBBQ or image("allied_deadBBQ") or f.dead or f.idle, false end
        if f.dead then return f.dead, false end
        return f.idle, true
      elseif c.burn then
        local name = "buringMan" .. (c.bf or 1)
        return f[name] or image("allied_" .. name) or f.idle, false
      elseif c.pin and c.pin > 0 and f.pinned then
        return f.pinned, false
      elseif c.moving and c.fear > 0 then
        return f.scared or f.idle, false
      end
      return f.idle, false
    end

    function C.draw()
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(p.qmCivilians) ~= "table" or #p.qmCivilians == 0 then return end
      local gr = _G.love and _G.love.graphics
      if not gr then return end
      gr.setColor(1, 1, 1, 1)
      -- The dead first, under the living.
      for pass = 1, 2 do
        for _, c in ipairs(p.qmCivilians) do
          if not c.gone and ((pass == 1) == (c.dead == true)) then
            local g = C.byKey[c.key]
            local look = g and (g.lookById[c.look] or g.looks[1])
            if look then
              local img, lying = frame(look, c)
              if img then
                -- At half, as the game draws its soldiers' frames.
                local s = 0.5 * (g.scale or 1)
                local r = (c.rot or 0) + (lying and math.pi / 2 or 0)
                local ox, oy = img:getWidth() / 2, img:getHeight() / 2
                if not c.dead and not c.burn then
                  -- The shadow the game's soldiers cast: the frame in black, 2 px down and right.
                  gr.setColor(0, 0, 0, 100 / 255)
                  gr.draw(img, c.x + 2, c.y + 2, r, s, s, ox, oy)
                  gr.setColor(1, 1, 1, 1)
                end
                gr.draw(img, c.x, c.y, r, s, s, ox, oy)
              end
            end
          end
        end
      end
    end

    if _G.QM.Events and type(_G.QM.Events.on) == "function" then
      _G.QM.Events.on("world_moved", function(by)
        for _, c in ipairs(C.list()) do c.x, c.tx, c.hx = c.x - by, c.tx - by, c.hx - by end
      end, "qm:civilians")
    end

    _G.__qm_civ_draw = function()
      local ok, err = pcall(C.draw)
      if not ok then warn(tostring(err)) end
    end
  end
end
