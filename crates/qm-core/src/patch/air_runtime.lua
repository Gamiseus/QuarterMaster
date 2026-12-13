-- QuarterMaster: aircraft that land (QM.Air)
-- An [[ordnance]] of kind "lands" is an aircraft, called in as artillery is (an ability's, a
-- battle condition's or a class skill's ordnance, QM.Ordnance.callIn). It flies in from its
-- side's edge of the map, comes down over the spot, hovers there for hover seconds (or sets
-- down, land = true), delivers what it carries once, then climbs and flies back out. It is drawn
-- as its sprite (its nose at the bottom of the file, as a vehicle's; at size = { width, height } when given) with its overlays
-- (a rotor: spin), bigger the higher it is, over its shadow. The other side's soldiers within their weapon's range shoot at it as at a
-- drone (shot_chance in 100 each, each second; its anti-aircraft guns five times as often, from
-- 900); health hits bring it down: it falls, goes off as its explosion, leaves its wreck (an
-- image laid on the map) and what it had not delivered is lost.
--   What it carries: soldiers = { { unit, class, count } } (its side's, led by the AI); cargo
--   supply crates holding contents, shots items each (the game's own mix without contents); heal
--   = { amount, radius } (the player's soldiers near the spot; the Allies' aircraft only).
--   QM.Air.call(g or its id, x, y, side) -> the aircraft; QM.Air.list() -> those in the air;
--   QM.Air.down(aircraft) brings one down.
-- Events: ordnance_delivered (id, x, y, side) as it delivers; ordnance_downed when shot down.
-- QM.Ordnance moves them each frame (its delayUpdate wrap) and the game's drawing code asks
-- __qm_air_draw() where it draws its planes. They are kept here, not in the save: one in the air
-- when the game is saved is gone when it loads.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Air then
    local A = { flying = {} }
    _G.QM.Air = A

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Air", tostring(msg)) else print("[QM][Air] " .. tostring(msg)) end
    end

    local atan2 = math.atan2 or math.atan
    local function random(n)
      local r = rawget(_G, "randNbr")
      if type(r) == "function" then return r(n) end
      return math.random(1, n)
    end

    A.CRUISE = 1.6      -- how big it is drawn up there
    A.HOVER = 1.25      -- and while it hovers
    A.REACH = 1100      -- how far off the spot it comes in from, and leaves to
    A.AA = { bofor = true, flakPanzer = true, flak30 = true, flak38 = true }
    A.AA_RANGE = 900
    A.DEFAULTS = { speed = 150, hover = 8, health = 6, shot_chance = 2 }

    local function alive(u)
      return type(u) == "table" and type(u.x) == "number" and type(u.y) == "number"
        and (tonumber(u.health) or 0) > 10 and u.dead ~= 1 and u.death ~= 1
    end

    local function image(v)
      if type(v) == "string" then v = rawget(_G, v) end
      if type(v) == "table" and v.getWidth then return v end
      if type(v) == "userdata" and v.getWidth then return v end
      return nil
    end

    local function pair(p)
      if type(p) == "table" and tonumber(p[1]) and tonumber(p[2]) then return { tonumber(p[1]), tonumber(p[2]) } end
      return nil
    end

    -- An aircraft's own keys from its def, kept on g (QM.Ordnance.register, kind lands).
    -- overlays and wreck name images (globals).
    function A.of(def, g)
      local D = A.DEFAULTS
      local function num(k, lo, hi)
        local v = tonumber(def[k])
        if v == nil then return D[k] end
        if v < lo or v > hi then
          warn("ordnance " .. tostring(def.id) .. ": " .. k .. " is " .. lo .. " to " .. hi .. "; it is " .. tostring(D[k]))
          return D[k]
        end
        return v
      end
      g.speed = g.speed or D.speed
      g.hover = num("hover", 0, 600)
      g.health = math.floor(num("health", 1, 100))
      g.shot_chance = num("shot_chance", 0, 100)
      g.land = def.land == true
      g.size = pair(def.size)
      local soldiers = {}
      for _, e in ipairs(type(def.soldiers) == "table" and def.soldiers or {}) do
        if type(e) == "table" then
          soldiers[#soldiers + 1] = { unit = e.unit, class = e.class,
            count = math.max(1, math.floor(tonumber(e.count) or 1)) }
        end
      end
      g.soldiers = #soldiers > 0 and soldiers or nil
      local cargo = tonumber(def.cargo)
      if cargo == nil then cargo = g.contents and 1 or 0 end
      g.cargo = math.max(0, math.floor(cargo))
      if type(def.heal) == "table" then
        local amount = def.heal.amount
        if amount ~= "full" then amount = tonumber(amount) end
        g.heal = { amount = amount or "full", radius = tonumber(def.heal.radius) or 150 }
      end
      if def.wreck ~= nil then
        if type(def.wreck) == "string" and image(def.wreck) then
          g.wreck = def.wreck
        else
          warn("ordnance " .. tostring(def.id) .. ": wreck " .. tostring(def.wreck) .. " is not an image's name; it leaves none")
        end
      end
      local list = {}
      for i, o in ipairs(type(def.overlays) == "table" and def.overlays or {}) do
        local img = type(o) == "table" and image(o.image)
        if img then
          list[#list + 1] = { image = img, size = pair(o.size), offset = pair(o.offset) or { 0, 0 },
            pivot = pair(o.pivot) or { 0, 0 }, spin = tonumber(o.spin) or 0 }
        else
          warn("ordnance " .. tostring(def.id) .. ": overlays[" .. i .. "]: its image is not loaded; left out")
        end
      end
      g.overlays = list
      if not (g.soldiers or g.cargo > 0 or g.heal) then
        warn("ordnance " .. tostring(def.id) .. ": the aircraft carries nothing (soldiers, cargo, contents or heal)")
      end
    end

    -- An aircraft of g's sent to x, y for side ("allied" unless given). Returns it.
    function A.call(g, x, y, side)
      if type(g) == "string" then
        local G = _G.QM.Ordnance
        g = G and G.byId and G.byId[g]
      end
      if type(g) ~= "table" or g.kind ~= "lands" then
        warn("call needs an aircraft (an ordnance of kind lands)")
        return nil
      end
      x, y = tonumber(x) or 0, tonumber(y) or 0
      side = side or "allied"
      -- The Allies come from the left, the Axis from the right.
      local dir = side == "axis" and 1 or -1
      local sx, sy = x + dir * A.REACH, y - 150
      local c = { g = g, side = side, dir = dir, x = sx, y = sy, tx = x, ty = y,
        state = "in", t = 0, hits = 0, shotAt = 0, scale = A.CRUISE,
        heading = atan2(y - sy, x - sx), spun = {}, delivered = false }
      A.flying[#A.flying + 1] = c
      return c
    end

    function A.list()
      local out = {}
      for _, c in ipairs(A.flying) do
        if c.state ~= "gone" then out[#out + 1] = c end
      end
      return out
    end

    -- Towards tx, ty at its speed: true once there.
    local function fly(c, tx, ty, dt)
      local dx, dy = tx - c.x, ty - c.y
      local d = math.sqrt(dx * dx + dy * dy)
      local step = (tonumber(c.g.speed) or A.DEFAULTS.speed) * dt
      if d > 1 then c.heading = atan2(dy, dx) end
      if d <= step then
        c.x, c.y = tx, ty
        return true
      end
      c.x, c.y = c.x + dx / d * step, c.y + dy / d * step
      return false
    end

    -- What it carries, where it is.
    function A.deliver(c)
      if c.delivered then return end
      c.delivered = true
      local g, x, y = c.g, c.x, c.y
      local Q = _G.QM
      local p = _G.player
      for _, e in ipairs(g.soldiers or {}) do
        for _ = 1, e.count do
          local sx, sy = x + random(120) - 60, y + random(120) - 60
          if c.side == "axis" then
            if Q.Waves and Q.Waves.soldier then Q.Waves.soldier(e.unit, sx, sy, e.class) end
          elseif Q.Abilities and Q.Abilities.make_soldier then
            Q.Abilities.make_soldier(e.unit, e.class, sx, sy)
          end
        end
      end
      if g.cargo > 0 and type(p) == "table" and type(p.lootables) == "table" then
        -- The game's supply crate, its item count in argument, as a drop's.
        for i = 1, g.cargo do
          p.lootables[#p.lootables + 1] = { name = "cargoCrate", x = x + (i - (g.cargo + 1) / 2) * 40,
            y = y + 45, flagged = 1, faction = "allied", argument = g.shots or 3, size = 10,
            rotation = math.rad(random(360)), qmDrop = g.contents and g.id or nil }
        end
      end
      if g.heal and c.side == "allied" and Q.Abilities and Q.Abilities.heal then
        Q.Abilities.heal({ radius = g.heal.radius }, x, y, g.heal.amount)
      end
      local E = Q.Events
      if E and E.emit then E.emit("ordnance_delivered", g.id, x, y, c.side) end
    end

    -- Brought down: it falls for a second, then crashes. False when it already was.
    function A.down(c)
      if type(c) ~= "table" or c.state == "down" or c.state == "gone" then return false end
      c.state, c.t = "down", 0
      local E = _G.QM.Events
      if E and E.emit then E.emit("ordnance_downed", c.g.id, c.x, c.y, c.side) end
      return true
    end

    -- Shot at, once a second, by the other side's soldiers in their weapon's range and its
    -- anti-aircraft guns.
    function A.shotAt(c)
      local g = c.g
      if g.shot_chance <= 0 then return end
      local foe = c.side == "allied" and "axis" or "allied"
      local p = _G.player
      local function hit()
        c.hits = c.hits + 1
        local add = rawget(_G, "addParticle")
        if type(add) == "function" and type(p.particles) == "table" then
          for _ = 1, 3 do
            local s = {}
            add(s, "muzzleSpark", c.x, c.y, random(360))
            table.insert(p.particles, s)
          end
        end
        if c.hits >= g.health then
          A.down(c)
          return true
        end
      end
      for _, d in ipairs(p.deployedTroops or {}) do
        if d.faction == foe and alive(d) then
          local range = tonumber(d.weapon and d.weapon.range) or 500
          local dx, dy = d.x - c.x, d.y - c.y
          if dx * dx + dy * dy <= range * range and random(100) <= g.shot_chance and hit() then return end
        end
      end
      for _, v in ipairs(p.deployedVehicles or {}) do
        if v.faction == foe and A.AA[v.tag] and (tonumber(v.health) or 0) > 0 and v.dead ~= 1 then
          local dx, dy = v.x - c.x, v.y - c.y
          if dx * dx + dy * dy <= A.AA_RANGE * A.AA_RANGE
            and random(100) <= math.min(100, g.shot_chance * 5) and hit() then return end
        end
      end
    end

    function A.crash(c)
      c.state = "gone"
      local g = c.g
      local G = _G.QM.Ordnance
      if g.explosion and G and G.explode then
        local ok, e = pcall(G.explode, g, nil, g.explosion, c.x, c.y, nil)
        if ok and type(e) == "table" then e.qmSide = c.side end
      end
      local M = _G.QM.Map
      if g.wreck and M and M.place then
        pcall(M.place, "decal", c.x, c.y, { image = g.wreck, rotation = math.deg(c.heading - math.pi / 2) })
      end
    end

    function A.step(c, dt)
      local g = c.g
      c.t = c.t + dt
      for i, o in ipairs(g.overlays) do
        if o.spin ~= 0 then c.spun[i] = ((c.spun[i] or 0) + o.spin * dt) % 360 end
      end
      if c.state == "down" then
        c.scale = math.max(1, c.scale - dt * 1.2)
        c.heading = c.heading + dt * 4
        if c.t >= 1 then A.crash(c) end
        return
      end
      if c.state ~= "landed" then
        c.shotAt = c.shotAt + dt
        if c.shotAt >= 1 then
          c.shotAt = c.shotAt - 1
          A.shotAt(c)
          if c.state == "down" then return end
        end
      end
      if c.state == "in" then
        if fly(c, c.tx, c.ty, dt) then c.state, c.t = "descend", 0 end
      elseif c.state == "descend" then
        local low = g.land and 1 or A.HOVER
        c.scale = math.max(low, c.scale - dt * (A.CRUISE - low) / 1.5)
        if c.scale <= low then
          c.state, c.t = g.land and "landed" or "hover", 0
          A.deliver(c)
        end
      elseif c.state == "hover" or c.state == "landed" then
        if c.t >= g.hover then c.state, c.t = "climb", 0 end
      elseif c.state == "climb" then
        c.scale = math.min(A.CRUISE, c.scale + dt * (A.CRUISE - 1) / 1.5)
        if c.scale >= A.CRUISE then c.state = "out" end
      elseif c.state == "out" then
        if fly(c, c.tx + c.dir * A.REACH, c.ty - 150, dt) then c.state = "gone" end
      end
    end

    function A.update(dt)
      dt = math.max(0, math.min(0.25, tonumber(dt) or 0))
      if #A.flying == 0 then return end
      local keep = {}
      for _, c in ipairs(A.flying) do
        local ok, err = pcall(A.step, c, dt)
        if not ok then
          warn(tostring(c.g and c.g.id) .. ": " .. tostring(err))
          c.state = "gone"
        end
        if c.state ~= "gone" then keep[#keep + 1] = c end
      end
      A.flying = keep
    end

    function A.reset()
      A.flying = {}
    end

    function A.draw()
      if #A.flying == 0 then return end
      local gr = _G.love and _G.love.graphics
      if not gr then return end
      for _, c in ipairs(A.flying) do
        local g = c.g
        local img = image(g.sprite)
        if img then
          local a = c.heading - math.pi / 2
          local w, h = img:getWidth(), img:getHeight()
          local bx, by = 1, 1
          if g.size and w > 0 and h > 0 then bx, by = g.size[1] / w, g.size[2] / h end
          -- Its shadow, further off the higher it is.
          local lift = (c.scale - 1) * 60
          gr.setColor(0, 0, 0, 0.35)
          gr.draw(img, c.x + lift, c.y + lift, a, bx, by, w / 2, h / 2)
          gr.setColor(1, 1, 1, 1)
          gr.draw(img, c.x, c.y, a, bx * c.scale, by * c.scale, w / 2, h / 2)
          local cs, sn = math.cos(a), math.sin(a)
          for i, o in ipairs(g.overlays) do
            local ow, oh = o.image:getWidth(), o.image:getHeight()
            local kx, ky = 1, 1
            if o.size and ow > 0 and oh > 0 then kx, ky = o.size[1] / ow, o.size[2] / oh end
            local ox, oy = o.offset[1] * c.scale, o.offset[2] * c.scale
            gr.draw(o.image, c.x + ox * cs - oy * sn, c.y + ox * sn + oy * cs, a + math.rad(c.spun[i] or 0),
              kx * c.scale, ky * c.scale, ow / 2 + o.pivot[1] / kx, oh / 2 + o.pivot[2] / ky)
          end
        end
      end
    end

    _G.__qm_air_draw = function()
      local ok, err = pcall(A.draw)
      if not ok then warn(tostring(err)) end
      local gr = _G.love and _G.love.graphics
      if gr and gr.setColor then gr.setColor(1, 1, 1, 1) end
    end
  end
end
