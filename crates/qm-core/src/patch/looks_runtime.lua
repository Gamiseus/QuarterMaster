-- QuarterMaster: what a shot looks like (feature weapon_looks): the keys beam, tracer and casing
-- of a weapon (QM.Weapons), of a vehicle's guns (machine_gun, main_gun) and of its turrets' guns.
--   beam    { colour = { r, g, b }, width = 2, time = 0.12, glow = true }  a line from the muzzle
--           to where the shot ended, on hits and misses
--   tracer  what a miss leaves: { image, scale, colour } of the mod's own, one of the game's by
--           name, or "none"
--   casing  what drops out of the gun: { image, scale }, one of the game's by name, or "none"
-- All of it is drawn from QuarterMaster's own particle lists (draw_runtime.lua), which the game
-- doesn't read, so a save with some of it on the ground loads without QuarterMaster.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Looks then
    local L = { warned = {} }
    _G.QM.Looks = L
    local sqrt, cos, sin, min, max, pi = math.sqrt, math.cos, math.sin, math.min, math.max, math.pi
    local atan2 = math.atan2 or math.atan

    L.TRACERS = { normal = "tracer", red = "tracerRed", armor_piercing = "tracerAP", incendiary = "tracerInc", heavy = "tracerAA" }
    L.CASINGS = { shell = "shell", small_shell = "smallShell", big_shell = "bigShell", shotgun_shell = "shotGunShell" }
    -- As far as the game's own tracer flies past the target: 950 pixels a second for 0.2 s.
    L.PAST = 190

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Weapons", tostring(msg)) else print("[QM][Weapons] " .. tostring(msg)) end end
    local function num(v, lo, hi) return type(v) == "number" and v >= lo and v <= hi and v or nil end
    local function colour_of(c, at)
      if c == nil then return nil end
      if type(c) == "table" and num(c[1], 0, 255) and num(c[2], 0, 255) and num(c[3], 0, 255) then return { c[1] / 255, c[2] / 255, c[3] / 255 } end
      warn(at .. ".colour is { r, g, b }, each 0 to 255; left out")
    end
    local function known(t, keys, at)
      for k in pairs(t) do if not keys[k] then warn(at .. ": " .. tostring(k) .. " is not one of its keys; left out") end end
    end

    local BEAM = { colour = true, width = true, time = true, glow = true }
    function L.beam(v, at)
      if type(v) ~= "table" then warn(at .. " is a table: colour, width, time, glow; left out") return nil end
      known(v, BEAM, at)
      return { colour = colour_of(v.colour, at) or { 1, 1, 1 }, width = num(v.width, 0.5, 40) or 2, time = num(v.time, 0.02, 5) or 0.12, glow = v.glow == true }
    end

    -- A tracer or casing: a name in `names`, "none", or a picture of the mod's. The picture is an
    -- image, a global's name, or a file by its full path (image_file); it is kept as a global named
    -- by `at`, the same in every session, since what lies on the ground is saved by that name.
    local LOOK = { image = true, image_file = true, scale = true, colour = true }
    function L.look(v, at, names)
      if v == "none" or names[v] then return v end
      if type(v) ~= "table" then warn(at .. " = " .. tostring(v) .. " is not one of its values; left out") return nil end
      known(v, LOOK, at)
      local img, name = v.image, nil
      if v.image_file then
        local D = _G.QM.Data
        img = D and D.image and D.image(v.image_file) or nil
      end
      if type(img) == "string" then name = img
      elseif img ~= nil then
        name = "qmlook:" .. at
        rawset(_G, name, img)
      end
      if v.image_file and not img then warn(at .. ": its image is not loaded; the game's is drawn") end
      return { image = name, scale = num(v.scale, 0.01, 20) or 1, colour = colour_of(v.colour, at) }
    end

    -- { beam, tracer, casing, muzzle } of a vehicle's or a turret's gun.
    function L.gun(v, at)
      if type(v) ~= "table" then warn(at .. " is a table: beam, tracer, casing, muzzle; left out") return nil end
      known(v, { beam = true, tracer = true, casing = true, muzzle = true }, at)
      local m = v.muzzle
      return {
        beam = v.beam ~= nil and L.beam(v.beam, at .. ".beam") or nil,
        tracer = v.tracer ~= nil and L.look(v.tracer, at .. ".tracer", L.TRACERS) or nil,
        casing = v.casing ~= nil and L.look(v.casing, at .. ".casing", L.CASINGS) or nil,
        muzzle = type(m) == "table" and tonumber(m[1]) and tonumber(m[2]) and { m[1], m[2] } or nil,
      }
    end

    -- Drawing ----------------------------------------------------------------------------------
    local function draw_beam(p)
      local g = love.graphics
      local k = max(0, min(1, (p.lifeSpan or 0) / p.life))
      local x2, y2 = p.x + p.dx, p.y + p.dy
      if p.glow then
        g.setBlendMode("add")
        g.setColor(p.r, p.g, p.b, 0.2 * k) g.setLineWidth(p.width * 6) g.line(p.x, p.y, x2, y2)
        g.setColor(p.r, p.g, p.b, 0.45 * k) g.setLineWidth(p.width * 2.5) g.line(p.x, p.y, x2, y2)
        g.setColor((p.r + 1) / 2, (p.g + 1) / 2, (p.b + 1) / 2, k)
      else g.setColor(p.r, p.g, p.b, k) end
      g.setLineWidth(p.width) g.line(p.x, p.y, x2, y2)
      g.setLineWidth(1)
      g.setBlendMode("alpha")
    end
    local function draw_tracer(p, img)
      local g = love.graphics
      if p.r then g.setColor(p.r, p.g, p.b, 1) else g.setColor(1, 1, 1, 1) end
      if img then g.draw(img, p.x, p.y, p.innerRotation, p.size, p.size, img:getWidth() / 2, 0)
      else g.setLineWidth(p.size) g.line(p.x, p.y, p.x - sin(p.innerRotation) * 73, p.y + cos(p.innerRotation) * 73) g.setLineWidth(1) end
    end

    local function dice(n) return type(rawget(_G, "randNbr")) == "function" and randNbr(n) or math.random(n) end
    local ready = false
    local function particles()
      local P = _G.QM.Particles
      if not P then return nil end
      if not ready then
        ready = true
        P.register("qm_beam", { live = true, top = true, setup = function(p) p.life, p.dx, p.dy = 1, 0, 0 end, draw = draw_beam })
        P.register("qm_tracer", { live = true, draw = draw_tracer, setup = function(p) p.velocity, p.lifeSpan, p.size = 950, 0.2, 1 end })
        -- The game's own numbers for a casing (particlesSystem.lua).
        P.register("qm_casing", { setup = function(p, _, _, rotation)
          p.velocity = 50 + dice(70)
          p.rotationz = rotation + math.rad(110 - dice(40))
          p.targetRotation = p.rotationz
          p.innerRotation, p.spin, p.drag = dice(360), (10 - dice(20)) / 10, 1
          p.lifeSpan = 30 * (type(player) == "table" and tonumber(player.option_maxParticles) or 1)
        end })
      end
      return P
    end

    function L.draw_line(beam, x, y, x2, y2)
      local P = particles()
      if not P then return end
      local p = P.spawn("qm_beam", x, y, 0)
      p.dx, p.dy, p.width, p.glow = x2 - x, y2 - y, beam.width, beam.glow
      p.r, p.g, p.b = beam.colour[1], beam.colour[2], beam.colour[3]
      p.lifeSpan, p.life = beam.time, beam.time
      _G.QM.Draw.reach("mod_top_particles", sqrt(p.dx * p.dx + p.dy * p.dy))
      return p
    end

    -- A shot past (x, y) along the unit way (ux, uy): how far it gets, up to `far`. Buildings'
    -- and bunkers' walls stop it, going in or out, and trees and rocks, as they stop the game's
    -- line of sight. What he stands in himself doesn't.
    function L.stops(x, y, ux, uy, far)
      local p = type(player) == "table" and player or {}
      local function circle(cx, cy, r)
        local dx, dy = cx - x, cy - y
        if dx * dx + dy * dy <= r * r then return end
        local along = dx * ux + dy * uy
        local off = dx * dx + dy * dy - along * along
        if along > 0 and off < r * r then far = min(far, max(0, along - sqrt(r * r - off))) end
      end
      for _, t in ipairs(p.forest or {}) do circle(t.x, t.y, t.type == 8 and t.radius / 4 or t.radius) end
      for _, r in ipairs(p.rocks or {}) do circle(r.x, r.y, 5 * r.size) end
      for _, g in ipairs(p.groundType or {}) do
        local w, h, cover = tonumber(g.width) or 0, tonumber(g.length) or 0, tonumber(g.cover) or 0
        if (g.radius or 0) ~= 0 then
          if g.name == "concrete" and cover > 50 and cover ~= 62 then circle(g.x, g.y, g.radius) end
        elseif w ~= 0 and (g.name == "wood" and w ~= 89 or g.name == "concrete" and cover > 40) then
          local t0, t1 = -math.huge, math.huge
          for _, a in ipairs({ { x, ux, g.x, w }, { y, uy, g.y, h } }) do
            if a[2] == 0 then
              if a[1] < a[3] or a[1] > a[3] + a[4] then t0, t1 = 1, 0 end
            else
              local n, f = (a[3] - a[1]) / a[2], (a[3] + a[4] - a[1]) / a[2]
              t0, t1 = max(t0, min(n, f)), min(t1, max(n, f))
            end
          end
          if t0 <= t1 and t1 > 0 then far = min(far, t0 > 0 and t0 or t1) end
        end
      end
      return far
    end

    -- A shot from a muzzle at a target: to him on a hit; on a miss past him, 25 to 50 pixels to
    -- one side, until something stops it.
    function L.draw_shot(beam, x, y, target, hit)
      if type(target) ~= "table" or not (tonumber(target.x) and tonumber(target.y)) then return end
      local tx, ty = target.x, target.y
      if not hit then
        local a = atan2(ty - y, tx - x) + (dice(2) == 1 and pi / 2 or -pi / 2)
        local off = 25 + dice(25)
        tx, ty = tx + cos(a) * off, ty + sin(a) * off
        local d = max(1, sqrt((tx - x) ^ 2 + (ty - y) ^ 2))
        local ux, uy = (tx - x) / d, (ty - y) / d
        local far = L.stops(tx, ty, ux, uy, L.PAST)
        tx, ty = tx + ux * far, ty + uy * far
      end
      return L.draw_line(beam, x, y, tx, ty)
    end

    -- The muzzle of a gun at (x, y) that points at a target: `ahead` pixels towards him, or at the
    -- spot `muzzle` gives, as fires' muzzle does (the game's vehicles point down in their images).
    function L.muzzle(x, y, target, ahead, muzzle)
      local a = atan2(y - target.y, x - target.x) + pi / 2
      local mx, my = 0, ahead
      if muzzle then mx, my = muzzle[1], muzzle[2] end
      return x + mx * cos(a) - my * sin(a), y + mx * sin(a) + my * cos(a)
    end

    function L.draw_casing(look, x, y, rotation)
      if look == "none" then return end
      if type(look) == "string" then
        local part = {}
        addParticle(part, L.CASINGS[look], x, y, rotation)
        table.insert(player.particles, part)
        return part
      end
      local P = particles()
      if not P then return end
      local p = P.spawn("qm_casing", x, y, rotation)
      p.sprite, p.scale = look.image or "shell", look.scale
      local img = rawget(_G, p.sprite)
      if type(img) == "userdata" or type(img) == "table" then p.xoffset, p.yoffset = img:getWidth() / 2, img:getHeight() / 2 end
      return p
    end

    -- The tracers the game put on its list after the n-th: each is this look instead.
    local GAME = { tracer = true, tracerRed = true, tracerAP = true, tracerInc = true, tracerAA = true }
    local function retrace(n, look, only)
      local list = player.particles
      for i = n + 1, #list do
        local t = list[i]
        if type(t) == "table" and (only and t.typez == only or not only and GAME[t.typez]) then
          if L.TRACERS[look] then t.typez, t.sprite = L.TRACERS[look], L.TRACERS[look]
          else
            -- Left on the game's list, which reads it, and over at once.
            t.alpha, t.lifeSpan = 0, 0
            if type(look) == "table" then
              local P = particles()
              local p = P and P.spawn("qm_tracer", t.x, t.y, t.innerRotation)
              if p then
                p.sprite, p.size = look.image or "", look.scale
                if look.colour then p.r, p.g, p.b = look.colour[1], look.colour[2], look.colour[3] end
              end
            end
          end
        end
      end
    end

    -- A weapon's or gun's tracer: its own, none with a beam, nil for the game's.
    function L.read_tracer(b) return b and (b.tracer or b.beam and "none") or nil end

    -- The game's misses, wrapped once a mod sets a look: smallArmMiss(shooter, target, angle),
    -- vehicleMissed(shooter id ...) by soldiers, the other two by a vehicle (its place in the list).
    function L.install()
      if L.installed or type(rawget(_G, "smallArmMiss")) ~= "function" then return end
      L.installed = true
      local function around(name, look_of)
        if type(rawget(_G, name)) ~= "function" then return end
        local make = function(game) return function(...)
          local look, only = look_of(...)
          if not look then return game(...) end
          local n = #player.particles
          game(...)
          retrace(n, look, only)
        end end
        if type(rawget(_G, "__qm_wrap")) == "function" then __qm_wrap(name, make) else rawset(_G, name, make(rawget(_G, name))) end
      end
      local function weapon(d)
        local W = _G.QM.Weapons
        return type(d) == "table" and L.read_tracer(W and W.of(d.weapon))
      end
      around("smallArmMiss", function(d)
        local look = weapon(d)
        -- The game's own five go through the weapon hooks.
        if L.TRACERS[look] then return nil end
        return look, "tracer"
      end)
      around("vehicleMissed", function(id) return weapon(player.deployedTroops[convertedId(id)]), "tracer" end)
      local function vehicle(i)
        local V = _G.QM.Vehicles
        return V and V.tracer and V.tracer(player.deployedVehicles[i])
      end
      around("soldierMissed2", vehicle)
      around("vehicleMissed2", vehicle)
    end
    local E = _G.QM.Events
    if E and type(E.on) == "function" then E.on("battle_start", function() if L.wanted then L.install() end end, "qm:looks") end
    function L.use() L.wanted = true L.install() end
  end
end
