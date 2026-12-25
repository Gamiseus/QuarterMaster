-- QuarterMaster: ground that is held, and where the enemy comes from (QM.Zones, QM.Spawns)
-- Zones: an area with a side that holds it, taken by standing in it with none of the other side
-- there. Spawn zones: an area enemy groups come out of while the battle goes on, by rules.
--   QM.Zones.define(id, { area, owner = "axis" | "allied", name, take = 15, need = 1,
--       show = true, taken_text, lost_text, where })
--   QM.Zones.get(id), QM.Zones.list(), QM.Zones.at(x, y)   copies: id, name, owner, by, held,
--       take and x, y, r or box = { x0, y0, x1, y1 }
--   QM.Zones.owner(id), QM.Zones.set(id, side), QM.Zones.remove(id)
--   QM.Spawns.add(id, { area, units, vehicles, every = 45, first = every, max_alive = 8, total,
--       chance = 100, clear = 600, unseen, off_screen, orders = "hold" | "attack", zone, where })
--   QM.Spawns.run(id) -> soldiers, vehicles   one group now, whatever its rules
--   QM.Spawns.list(), QM.Spawns.remove(id)
--   area: { from, to, top, bottom } (its sides, as a map group's area; the whole map unless
--       set), { x, y, radius }, or either's keys beside the rest.
-- In Mazocore a spawn zone sends nothing once its ground is behind the squad.
-- Defined before a battle, both hold in every battle after; defined in one, from then on.
-- qm.toml's [[spawn_zones]] come through QM.Data. A map type's areas, and its groups' pieces,
-- carry the same as zone, spawns, garrison and objective: a battle starts those it finds on its
-- map. A piece's go when it is destroyed; spawns beside a zone come only while the enemy holds it.
-- Events: zone_taken(id, side, was), zone_spawned(id, soldiers, vehicles). What a battle has
-- come to is in the save (player.qmGround) and gone when it ends.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Zones then
    local Z = { defs = {}, live = {}, TICK = 0.5 }
    local S = { defs = {}, live = {} }
    _G.QM.Zones, _G.QM.Spawns = Z, S

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Zones", tostring(msg)) else print("[QM][Zones] " .. tostring(msg)) end
    end
    local function game() local p = rawget(_G, "player") return type(p) == "table" and p or nil end
    local function in_battle() local p = game() return p ~= nil and p.gameState == 0 end
    local function now() local p = game() return p and tonumber(p.missionTime) or 0 end
    local function rnd(a, b)
      return a + (b - a) * (love and love.math and love.math.random or math.random)()
    end
    local function list_of(name)
      local p = game()
      return p and type(p[name]) == "table" and p[name] or {}
    end
    local function alive(d) return type(d) == "table" and (tonumber(d.health) or 0) > 0 and d.dead ~= 1 end
    local function squad(d) return alive(d) and d.faction == "allied" and d.playerControlled == 1 end

    local function size()
      local M = _G.QM.Maps
      if M and M.size then return M.size() end
      return { length = 12600, height = 720 }
    end

    -- An area as { x, y, r } or { box }.
    local function shape_of(t)
      if type(t) ~= "table" then return nil end
      if type(t.area) == "table" then t = t.area end
      if type(t.box) == "table" then return { box = { t.box[1], t.box[2], t.box[3], t.box[4] } } end
      local r = tonumber(t.radius) or tonumber(t.r)
      if r and tonumber(t.x) and tonumber(t.y) then return { x = t.x, y = t.y, r = r } end
      local s = size()
      return { box = { tonumber(t.from) or 0, tonumber(t.top) or 0, tonumber(t.to) or s.length, tonumber(t.bottom) or s.height } }
    end
    Z.shape_of = shape_of

    local function inside(s, x, y)
      x, y = tonumber(x) or 0, tonumber(y) or 0
      if s.r then return (x - s.x) ^ 2 + (y - s.y) ^ 2 <= s.r * s.r end
      local b = s.box
      return x >= b[1] and x <= b[3] and y >= b[2] and y <= b[4]
    end

    local function middle(s)
      if s.r then return s.x, s.y end
      return (s.box[1] + s.box[3]) / 2, (s.box[2] + s.box[4]) / 2
    end

    -- A spot in it, on the map.
    local function spot_in(s)
      local m = size()
      local x, y
      if s.r then
        local a, d = rnd(0, 2 * math.pi), math.sqrt(rnd(0, 1)) * s.r
        x, y = s.x + math.cos(a) * d, s.y + math.sin(a) * d
      else
        x, y = rnd(s.box[1], s.box[3]), rnd(s.box[2], s.box[4])
      end
      return math.max(20, math.min(m.length, x)), math.max(20, math.min(m.height - 20, y))
    end

    -- The battle's state, in the save: what each zone and spawn zone has come to, by its id.
    local function state()
      local p = game()
      return p and type(p.qmGround) == "table" and p.qmGround or nil
    end

    local function allowed(def)
      local W = _G.QM.Where
      return def.where == nil or (W ~= nil and W.check(def.where) ~= nil)
    end

    -- How far Mazocore's world has moved back in this battle (world_moved): a definition's
    -- coordinates are those of the world as it was when it started (its state's at).
    local function moved() return state() and tonumber(state().moved) or 0 end
    local function shift(s, by)
      if s.x then s.x = s.x - by end
      if s.box then s.box[1], s.box[3] = s.box[1] - by, s.box[3] - by end
      return s
    end
    local function shape_now(def, kept)
      return shift(shape_of(def), moved() - (type(kept) == "table" and tonumber(kept.at) or moved()))
    end

    -- What stands for one zone or spawn zone: its id, definition and shape, and its state.
    local function live(list, kept, id, def, shape, fresh, piece)
      local st = kept[id]
      if type(st) ~= "table" then
        st = fresh
        st.at = moved()
        kept[id] = st
      end
      for i = #list, 1, -1 do if list[i].id == id then table.remove(list, i) end end
      list[#list + 1] = { id = id, def = def, shape = shape, state = st, piece = piece }
      return list[#list]
    end
    local function find(list, id)
      for i, z in ipairs(list) do if z.id == id then return z, i end end
      return nil
    end

    -- Whether a piece still stands (its entry is in its list).
    local function standing(z)
      if not z.piece then return true end
      for _, e in ipairs(list_of(z.piece.list)) do if e == z.piece.entry then return true end end
      return false
    end

    local function side_of(v) return (v == "axis" or v == "allied") and v or nil end

    -- Zones --------------------------------------------------------------------------------------
    local function start_zone(id, def, shape, piece)
      local st = state()
      if not st or not allowed(def) then return nil end
      return live(Z.live, st.zones, id, def, shape, { owner = side_of(def.owner), held = 0 }, piece)
    end

    function Z.define(id, def)
      if type(id) ~= "string" or type(def) ~= "table" then warn("define needs an id and a table") return false end
      Z.defs[id] = def
      if in_battle() and state() then
        local z = start_zone(id, def, shape_of(def))
        if z then z.state.at = moved() end
        Z.run()
      end
      return true
    end

    function Z.remove(id)
      Z.defs[id] = nil
      local z, i = find(Z.live, id)
      if not z then return false end
      table.remove(Z.live, i)
      local st = state()
      if st then st.zones[id] = nil end
      return true
    end

    local function copy(z)
      local out = { id = z.id, name = z.def.name or z.id, owner = z.state.owner, by = z.state.by, held = z.state.held,
        take = tonumber(z.def.take) or 15, x = z.shape.x, y = z.shape.y, r = z.shape.r }
      if z.shape.box then
        out.box = { z.shape.box[1], z.shape.box[2], z.shape.box[3], z.shape.box[4] }
        out.x, out.y = middle(z.shape)
      end
      return out
    end
    function Z.get(id) local z = find(Z.live, id) return z and copy(z) or nil end
    function Z.list() local out = {} for i, z in ipairs(Z.live) do out[i] = copy(z) end return out end
    function Z.owner(id) local z = find(Z.live, id) return z and z.state.owner or nil end
    function Z.at(x, y)
      local out = {}
      for _, z in ipairs(Z.live) do if inside(z.shape, x, y) then out[#out + 1] = copy(z) end end
      return out
    end

    local function change(z, side)
      local was = z.state.owner
      z.state.owner, z.state.by, z.state.held = side, nil, 0
      if was == side then return end
      if z.def.show ~= false then
        local name = z.def.name or z.id
        local text = side == "allied" and (z.def.taken_text or (name .. " taken")) or (was == "allied" and (z.def.lost_text or (name .. " lost"))) or nil
        if text and type(rawget(_G, "anounceStuff")) == "function" then pcall(anounceStuff, text) end
      end
      local E = _G.QM.Events
      if E and E.emit then E.emit("zone_taken", z.id, side, was) end
    end
    function Z.set(id, side)
      local z = find(Z.live, id)
      if not z then return false end
      change(z, side_of(side))
      return true
    end

    -- retake: soldiers of the side a zone began with (or its owner's enemy) sent to win it back
    -- some seconds after it is lost, and again while it is not. true, a count, or a table:
    -- { count, delay, within }.
    local function retake(z, t)
      local st, r = z.state, z.def.retake
      local side = st.first
      if not r or not side or st.owner == side then st.again = nil return end
      if type(r) ~= "table" then r = { count = tonumber(r) } end
      local delay = math.max(1, tonumber(r.delay) or 20)
      if not st.again then st.again = t + delay return end
      if t < st.again then return end
      st.again = t + delay
      local A = _G.QM.AI
      if not (A and A.plan) then return end
      local x, y = middle(z.shape)
      local within, free, coming = tonumber(r.within) or 2500, {}, 0
      for _, d in ipairs(list_of("deployedTroops")) do
        if alive(d) and d.faction == side and d.playerControlled ~= 1 then
          if d.qmRetake == z.id and A.plan_of(d) then coming = coming + 1
          elseif d.qmHold ~= 1 then
            local far = math.sqrt((d.x - x) ^ 2 + (d.y - y) ^ 2)
            if far <= within then free[#free + 1] = { d, far } end
          end
        end
      end
      table.sort(free, function(a, b) return a[2] < b[2] end)
      local sent = 0
      for i = 1, math.min(#free, math.max(0, (tonumber(r.count) or 4) - coming)) do
        local d = free[i][1]
        local tx, ty = spot_in(z.shape)
        d.qmRetake = z.id
        A.plan(d, { { move = { tx, ty } }, { hold = 30 } }, { calm = 3 })
        sent = sent + 1
      end
      local E = _G.QM.Events
      if sent > 0 and E and E.emit then E.emit("zone_retake", z.id, side, sent) end
    end

    -- The side alone in a zone with enough soldiers takes it in take seconds; both there, it
    -- waits; nobody there, what was taken of it goes back.
    function Z.check(dt)
      for i = #Z.live, 1, -1 do
        if not standing(Z.live[i]) then Z.remove(Z.live[i].id) end
      end
      if #Z.live == 0 then return end
      local troops = list_of("deployedTroops")
      for _, z in ipairs(Z.live) do
        local n = { allied = 0, axis = 0 }
        for _, d in ipairs(troops) do
          if n[d.faction] and alive(d) and inside(z.shape, d.x, d.y) then n[d.faction] = n[d.faction] + 1 end
        end
        local st, need = z.state, math.max(1, tonumber(z.def.need) or 1)
        if st.first == nil then st.first = side_of(z.def.owner) or "axis" end
        if z.def.retake then retake(z, now()) end
        z.contested = n.allied > 0 and n.axis > 0
        if not z.contested then
          local side = n.allied >= need and "allied" or n.axis >= need and "axis" or nil
          if side and side ~= st.owner then
            if st.by ~= side then st.by, st.held = side, 0 end
            st.held = st.held + dt
            if st.held >= (tonumber(z.def.take) or 15) then change(z, side) end
          elseif st.held > 0 then
            st.held = math.max(0, st.held - dt)
            if st.held == 0 then st.by = nil end
          end
        end
      end
    end

    Z.COLOURS = { allied = { 0.35, 0.6, 1 }, axis = { 1, 0.35, 0.28 }, none = { 0.85, 0.85, 0.8 } }
    -- Drawn on the map (the hook in drawFiles.lua): the edge in its owner's colour, its name,
    -- and how far the other side has taken it.
    function Z.draw()
      if #Z.live == 0 then return end
      local p, g = game(), love.graphics
      if not p then return end
      local x0, y0 = tonumber(p.screenx) or 0, tonumber(p.screeny) or 0
      local x1, y1 = x0 + 1280, y0 + 720
      if _G.QM.Camera and _G.QM.Camera.installed then x0, y0, x1, y1 = _G.QM.Camera.view() end
      local r, gr, b, a = g.getColor()
      local w = g.getLineWidth and g.getLineWidth() or 1
      local font, was = rawget(_G, "tpFont"), g.getFont and g.getFont()
      if font and was then g.setFont(font) end
      if g.setLineWidth then g.setLineWidth(2) end
      for _, z in ipairs(Z.live) do
        local s = z.shape
        local bx = s.box or { s.x - s.r, s.y - s.r, s.x + s.r, s.y + s.r }
        if z.def.show ~= false and bx[3] >= x0 and bx[1] <= x1 and bx[4] >= y0 and bx[2] <= y1 then
          local c = Z.COLOURS[z.state.owner or "none"]
          g.setColor(c[1], c[2], c[3], 0.55)
          if s.r then g.circle("line", s.x, s.y, s.r) else g.rectangle("line", bx[1], bx[2], bx[3] - bx[1], bx[4] - bx[2]) end
          -- The name stays on screen while any of the zone is.
          local tx, ty = math.max(bx[1], x0) + 8, math.max(bx[2], y0) + 6
          g.setColor(0, 0, 0, 0.7)
          g.print(tostring(z.def.name or z.id), tx + 1, ty + 1)
          g.setColor(c[1], c[2], c[3], 1)
          g.print(tostring(z.def.name or z.id), tx, ty)
          if z.state.held > 0 and z.state.by then
            local to = Z.COLOURS[z.state.by]
            g.setColor(0, 0, 0, 0.5)
            g.rectangle("fill", tx, ty + 28, 100, 5)
            g.setColor(to[1], to[2], to[3], 0.9)
            g.rectangle("fill", tx, ty + 28, 100 * math.min(1, z.state.held / (tonumber(z.def.take) or 15)), 5)
          end
        end
      end
      if g.setLineWidth then g.setLineWidth(w) end
      if font and was then g.setFont(was) end
      g.setColor(r, gr, b, a)
    end
    _G.__qm_zones_draw = function()
      local ok, err = pcall(Z.draw)
      if not ok and not Z.draw_failed then Z.draw_failed = true warn("drawing: " .. tostring(err)) end
    end

    -- Spawn zones ---------------------------------------------------------------------------------
    local function start_spawns(id, def, shape, piece, zone)
      local st = state()
      if not st or not allowed(def) then return nil end
      local z = live(S.live, st.spawns, id, def, shape,
        { due = now() + (tonumber(def.first) or tonumber(def.every) or 45), made = 0 }, piece)
      z.zone = def.zone or zone
      return z
    end

    function S.add(id, def)
      if type(id) ~= "string" or type(def) ~= "table" then warn("add needs an id and a table") return false end
      S.defs[id] = def
      if in_battle() and state() then
        local z = start_spawns(id, def, shape_of(def))
        if z then z.state.at = moved() end
        Z.run()
      end
      return true
    end
    function S.load(mod_id, list)
      for i, def in ipairs(type(list) == "table" and list or {}) do
        if type(def) == "table" then S.add(tostring(mod_id) .. ":" .. tostring(def.id or i), def) end
      end
    end
    function S.remove(id)
      S.defs[id] = nil
      local z, i = find(S.live, id)
      if z then table.remove(S.live, i) end
      return z ~= nil
    end
    function S.list()
      local out = {}
      for i, z in ipairs(S.live) do
        out[i] = { id = z.id, made = z.state.made, alive = S.alive(z.id), next = math.max(0, z.state.due - now()), zone = z.zone }
      end
      return out
    end
    function S.alive(id)
      local n = 0
      for _, l in ipairs({ "deployedTroops", "deployedVehicles" }) do
        for _, d in ipairs(list_of(l)) do if d.qmSpawnZone == id and alive(d) then n = n + 1 end end
      end
      return n
    end

    -- Mazocore's ground comes and goes as the squad advances: a side left out of the area is the
    -- map's as it is now, and true when the zone's ground is all behind the squad.
    local function behind(z)
      local p = game()
      local m = p and p.mazocore
      if type(m) ~= "table" or z.def ~= S.defs[z.id] then return false end
      local s, t = z.shape, type(z.def.area) == "table" and z.def.area or z.def
      if s.box and type(t.box) ~= "table" then
        if not tonumber(t.from) then s.box[1] = tonumber(m.floor) or 0 end
        if not tonumber(t.to) then s.box[3] = tonumber(p.endLine) or size().length end
      end
      local rear
      for _, d in ipairs(list_of("deployedTroops")) do
        if squad(d) then rear = math.min(rear or d.x, d.x) end
      end
      return rear ~= nil and (s.box and s.box[3] or s.x + s.r) < rear
    end

    -- A spot in the zone its rules allow: nobody of the squad within clear, none who sees it
    -- (unseen), off the screen (off_screen).
    local function good_spot(z)
      local def, p = z.def, game()
      local clear = tonumber(def.clear) or 600
      local men = {}
      for _, d in ipairs(list_of("deployedTroops")) do if squad(d) then men[#men + 1] = d end end
      for _ = 1, 12 do
        local x, y = spot_in(z.shape)
        local ok = true
        if def.off_screen then
          local x0, y0 = tonumber(p.screenx) or 0, tonumber(p.screeny) or 0
          local x1, y1 = x0 + 1280, y0 + 720
          if _G.QM.Camera and _G.QM.Camera.installed then x0, y0, x1, y1 = _G.QM.Camera.view() end
          ok = x < x0 - 60 or x > x1 + 60 or y < y0 - 60 or y > y1 + 60
        end
        for _, d in ipairs(men) do
          if not ok then break end
          local far = (d.x - x) ^ 2 + (d.y - y) ^ 2
          if far < clear * clear then ok = false
          elseif def.unseen and far < 1500 * 1500 and type(rawget(_G, "los")) == "function" then
            local good, seen = pcall(los, d.x, x, d.y, y)
            if good and seen then ok = false end
          end
        end
        if ok then return x, y end
      end
      return nil
    end

    -- What a group just put down is to do: hold, attack, patrol (between spots in its own area)
    -- or a table: { patrol = { { x, y }, ... } or how many spots, loop, pause, contact, calm,
    -- hear, retreat, morale, sight, track, fire }. The soldiers patrol together, each vehicle by itself.
    local function order_group(men, cars, how, shape)
      local A = _G.QM.AI
      if not A or not A.patrol then return end
      local o = type(how) == "table" and how or {}
      local points = o.patrol
      if type(points) ~= "table" then
        local n = math.max(2, math.min(12, tonumber(points) or 4))
        points = {}
        for i = 1, n do points[i] = { spot_in(shape) } end
      end
      local with = { loop = o.loop, pause = o.pause or 3, contact = o.contact, calm = o.calm, hear = o.hear, retreat = o.retreat, morale = o.morale, sight = o.sight, track = o.track, fire = o.fire }
      if #men > 0 then A.patrol(men, points, with) end
      for _, v in ipairs(cars) do A.patrol(v, points, with) end
    end

    local function order(d, how)
      local A = _G.QM.AI
      if not A then return end
      if how == "hold" then
        d.qmHold = 1
        A.hold(d)
      elseif how == "attack" then
        local best, near
        for _, m in ipairs(list_of("deployedTroops")) do
          if d.faction == "allied" and alive(m) and m.faction == "axis" or d.faction ~= "allied" and squad(m) then
            local far = (m.x - d.x) ^ 2 + (m.y - d.y) ^ 2
            if not best or far < near then best, near = m, far end
          end
        end
        if best then A.move(d, best.x, best.y) end
      end
    end

    local function spawn(z, x, y, most)
      local W = _G.QM.Waves
      if not (W and W.spawn_at) then return {}, {} end
      local m = size()
      local function spot()
        return math.max(20, math.min(m.length, x + rnd(-60, 60))), math.max(20, math.min(m.height - 20, y + rnd(-60, 60)))
      end
      local men, vehicles = W.spawn_at({ id = "zone:" .. z.id, units = z.def.units, vehicles = z.def.vehicles, side = z.def.side, formation = z.def.formation }, spot, false, most)
      local how = z.def.orders
      for _, l in ipairs({ men, vehicles }) do
        for _, d in ipairs(l) do
          d.qmSpawnZone = z.id
          if type(how) == "string" and how ~= "patrol" then order(d, how) end
        end
      end
      if how == "patrol" or type(how) == "table" then order_group(men, vehicles, how, z.shape) end
      z.state.made = z.state.made + #men + #vehicles
      local E = _G.QM.Events
      if E and E.emit and #men + #vehicles > 0 then E.emit("zone_spawned", z.id, men, vehicles) end
      return men, vehicles
    end
    function S.run(id)
      local z = find(S.live, id)
      if not z or behind(z) then return {}, {} end
      return spawn(z, spot_in(z.shape))
    end

    function S.check()
      local t = now()
      for i = #S.live, 1, -1 do
        local z = S.live[i]
        local st, def = z.state, z.def
        if t >= st.due then
          local every = math.max(1, tonumber(def.every) or 45)
          st.due = t + every
          local room = (tonumber(def.max_alive) or 8) - S.alive(z.id)
          if tonumber(def.total) then room = math.min(room, tonumber(def.total) - st.made) end
          if not standing(z) then
            table.remove(S.live, i)
          elseif room > 0 and not behind(z) and not (z.zone and Z.owner(z.zone) ~= (def.side or "axis")) and rnd(0, 100) < (tonumber(def.chance) or 100) then
            local x, y = good_spot(z)
            if x then spawn(z, x, y, room) else st.due = t + math.min(every, 5) end
          end
        end
      end
    end

    -- What a battle's map carries: its areas, and the pieces its groups put down ------------------
    local KEYS = { "zone", "spawns", "garrison", "objective" }
    local function sources()
      local p, out = game(), {}
      local function add(e, kept, shape, piece, name)
        if type(e.qmGroundId) ~= "string" then
          p.qmGroundN = (tonumber(p.qmGroundN) or 0) + 1
          e.qmGroundId = name or ("map:" .. p.qmGroundN)
        end
        out[#out + 1] = { id = e.qmGroundId, kept = kept, shape = shape, piece = piece, name = name, of = e.qmMapMember }
      end
      for _, a in ipairs(list_of("qmAreas")) do
        for _, k in ipairs(KEYS) do
          if a[k] ~= nil then add(a, a, shape_of(a), nil, a.name) break end
        end
      end
      for _, l in ipairs({ "placeables", "deco", "buildings", "forest", "rocks" }) do
        for _, e in ipairs(list_of(l)) do
          local kept = type(e) == "table" and e.qmKept
          if type(kept) == "table" and tonumber(e.x) and tonumber(e.y) then
            add(e, kept, { x = e.x, y = e.y, r = 150 }, { entry = e, list = l })
          end
        end
      end
      return out
    end

    -- A piece's shape for one of its keys: a circle of the key's radius round it. An area's own.
    local function shape_for(s, def)
      if not s.piece then return s.shape end
      return { x = s.shape.x, y = s.shape.y, r = tonumber(def.radius) or s.shape.r }
    end

    -- Soldiers and vehicles put in it as the battle starts, up to their counts (a battle fought
    -- again finds those still alive), staying there unless hold = false.
    local function garrison(s, def)
      local W = _G.QM.Waves
      if not (W and W.spawn_at) then return end
      local shape = shape_for(s, def)
      local men, vehicles = W.spawn_at({ id = "garrison:" .. s.id, units = def.units, vehicles = def.vehicles, side = def.side, formation = def.formation },
        function() return spot_in(shape) end, true)
      if def.orders ~= nil and def.orders ~= "hold" then
        if def.orders == "attack" then
          for _, l in ipairs({ men, vehicles }) do for _, d in ipairs(l) do order(d, "attack") end end
        else order_group(men, vehicles, def.orders, shape) end
      elseif def.hold ~= false then
        for _, l in ipairs({ men, vehicles }) do for _, d in ipairs(l) do order(d, "hold") end end
      end
    end

    -- An objective at it. One on a member of a group is on one of its pieces, not each.
    local begun
    local function objective(s, def)
      local O = _G.QM.Objectives
      if not (O and O.begin) then return end
      if s.of then
        if begun[s.of] then return end
        begun[s.of] = true
      end
      local id = tostring(def.id or s.name or s.id)
      local c = {}
      for k, v in pairs(def) do c[k] = v end
      c.title = def.title or s.name
      local shape = shape_for(s, def)
      if def.kind == "destroy" and s.piece then
        -- The piece is the mark already: begin finds it by its key.
        s.piece.entry.qmObjective = "objective:" .. id
        c.target = { object = s.piece.entry.qmObject or "prop" }
      elseif def.kind ~= "timer" then
        c.target = { middle(shape) }
        c.radius, c.box = shape.r or c.radius, shape.box
      end
      O.begin(c, id)
    end

    -- A battle starts (or one from a save goes on, with its state).
    function Z.start()
      Z.live, S.live, begun = {}, {}, {}
      local p = game()
      if not p or p.gameState ~= 0 then return end
      local fresh = type(p.qmGround) ~= "table"
      if fresh then p.qmGround = { zones = {}, spawns = {} } end
      local found = sources()
      for _, s in ipairs(found) do
        local k = s.kept
        if type(k.zone) == "table" then
          local def = setmetatable({ name = k.zone.name or s.name }, { __index = k.zone })
          start_zone(s.id, def, shape_for(s, k.zone), s.piece)
        end
        if type(k.spawns) == "table" then
          start_spawns(s.id, k.spawns, shape_for(s, k.spawns), s.piece, type(k.zone) == "table" and s.id or nil)
        end
      end
      for id, def in pairs(Z.defs) do start_zone(id, def, shape_now(def, p.qmGround.zones[id])) end
      for id, def in pairs(S.defs) do start_spawns(id, def, shape_now(def, p.qmGround.spawns[id])) end
      if fresh then
        for _, s in ipairs(found) do
          if type(s.kept.garrison) == "table" then garrison(s, s.kept.garrison) end
          if type(s.kept.objective) == "table" then objective(s, s.kept.objective) end
        end
      else
        -- Orders aren't saved: those told to hold are told again.
        for _, l in ipairs({ "deployedTroops", "deployedVehicles" }) do
          for _, d in ipairs(list_of(l)) do if d.qmHold == 1 and alive(d) then order(d, "hold") end end
        end
      end
      Z.running = nil
      Z.run()
    end

    -- Twice a second of battle, while there is anything to look after. One loop at a time: a new
    -- battle's leaves an older one's last call with nothing to do.
    function Z.run()
      local E = _G.QM.Events
      if Z.running or #Z.live + #S.live == 0 or not (E and E.after) then return end
      local me = {}
      Z.running = me
      local last = now()
      local function tick()
        if Z.running ~= me then return end
        Z.running = nil
        local t = now()
        local dt = math.max(0, math.min(5, t - last))
        last = t
        for _, f in ipairs({ Z.check, S.check }) do
          local ok, err = pcall(f, dt)
          if not ok then warn(err) end
        end
        if #Z.live + #S.live > 0 then
          Z.running = me
          E.after(Z.TICK, tick, "qm:zones")
        end
      end
      E.after(Z.TICK, tick, "qm:zones")
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      local function over()
        local p = game()
        -- A battle left to be resumed (ui_gameStarted) keeps its state.
        if p and p.ui_gameStarted ~= 1 then p.qmGround = nil end
        Z.live, S.live, Z.running = {}, {}, nil
      end
      E.on("battle_start", Z.start, "qm:zones")
      E.on("world_moved", function(by)
        local st, done = state(), {}
        if st then st.moved = moved() + by end
        for _, l in ipairs({ Z.live, S.live, list_of("qmAreas") }) do
          for _, z in ipairs(l) do
            local s = z.shape or z
            if not done[s] then done[s] = true shift(s, by) end
          end
        end
      end, "qm:zones")
      E.on("battle_end", over, "qm:zones")
      E.on("game_loaded", function() if not in_battle() then over() end end, "qm:zones")
    end
  end
end
