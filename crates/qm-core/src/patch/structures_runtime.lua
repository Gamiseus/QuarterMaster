-- QuarterMaster: structures (QM.Structures)
-- A profile describes a structure's parts: zones that block sight, movement or both, give
-- cover, or resist penetration, keyed by the image the structure is drawn with (a building's
-- base name, a map object's image, or "<mod id>:<file>" for a mod's own image). Zones are in
-- the picture's frame: the game's pixels at size 10, centred on the image. Mods give them in
-- structures.toml (handed over through QM.Data) or with define; the later mod's profile wins.
-- Nothing in the game changes unless a profile needs it:
--   sight  (a zone that blocks sight, or a building profile with windows, doors or openings):
--          los, los2 and los3 are blocked by a sight-blocking zone on the line, and a profiled
--          building's floors are left out of the game's inside count while they run.
--   cover  (a zone with cover, or floor_cover): the game's own cover areas (player.groundType),
--          at the front of the list in zone order, tagged qmStructure. Cover is ground a
--          soldier stands on, so a zone that blocks movement gives none, and a cover zone
--          always lets sight and movement pass. The game raises all of a building's cover to 75
--          as it is fortified, so what a profile gives while standing is at least that then;
--          a fortified value or zone of its own counts as written.
--   roll   (a zone with cover, facing or resist): savedByCover leaves out an area for a soldier
--          outside its zone's true shape (the game's areas are upright boxes), turns a facing
--          area off for a shooter on the wrong side, and lowers the shooter's penetration by
--          resist, for the call.
-- Movement is never enforced here; crosses(..., "move") answers a mod that moves soldiers.
--   QM.Structures.define(key, profile | nil, owner)   a profile as structures.toml takes it
--   QM.Structures.profile(key)        the profile in force, or nil
--   QM.Structures.keys(owner)         the keys of the profiles in force, sorted; one mod's with owner
--   QM.Structures.zones(filter)       the zones on the map now, in world coordinates; filter:
--     { near = { x, y, r }, blocks = "sight" | "move", cover = true, key = "church" }
--   QM.Structures.crosses(x1, y1, x2, y2, "sight" | "move")   the first zone on the line that
--     blocks it, and where the line meets it; nil when clear. Zones holding either end don't
--     count (a soldier at a wall sees past it), and a window, door or opening lying over a wall
--     of its own object is a gap in that wall for what it lets through.
--   QM.Structures.at(x, y)            the zones holding a point
--   QM.Structures.doors(object, list) its ways in (door, closed_door and opening zones in the
--     state it is in) in the world: { { x, y, nx, ny, name } }, each zone's middle and the way
--     out from the object; list "buildings" unless given
--   QM.Structures.changed()           a count that goes up each time the zones are rebuilt;
--     the structures_changed event fires with it
--   QM.Structures.rebuild()           match the profiles to the map again now
do
  _G.QM = _G.QM or {}
  if not _G.QM.Structures then
    local S = { profiles = {}, owners = {}, world = {}, count = 0, sig = nil, checked = -1e9,
      dirty = true, need = { sight = false, floors = false, cover = false, roll = false },
      wrapped = {}, hidden = {} }
    _G.QM.Structures = S
    local unpack = rawget(_G, "unpack") or table.unpack
    local sqrt, cos, sin, rad, abs = math.sqrt, math.cos, math.sin, math.rad, math.abs

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Structures", tostring(msg)) else print("[QM][Structures] " .. tostring(msg)) end end
    local function pack(...) return { n = select("#", ...), ... } end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      local f = rawget(_G, name)
      if type(f) == "function" then rawset(_G, name, make(f)) end
    end

    -- (sight passes, movement passes) for each kind.
    S.KINDS = { wall = { false, false }, window = { true, false }, door = { true, true },
      closed_door = { false, true }, opening = { true, true }, obstacle = { true, false },
      cover = { true, true } }
    S.FACINGS = { all = true, out = true, ["in"] = true, left = true, right = true }
    -- The kinds that make a gap in the object's walls where they lie over them, for what they
    -- let through: a window over a wall lets sight through it there.
    S.GAPS = { window = true, door = true, opening = true, closed_door = true }
    S.LISTS = { "buildings", "placeables", "deco", "rocks" }
    S.FORTIFIED = 75

    local function num(v) return type(v) == "number" and v == v and v end
    local function pt(p) return type(p) == "table" and num(p[1]) and num(p[2]) and { p[1], p[2] } or nil end

    -- A zone as written, made ready: its outline (or circle) in the picture's frame.
    local function prepare_zone(z, label)
      if type(z) ~= "table" then warn(label .. ": not a table; left out") return nil end
      local kind = z.kind or "cover"
      local k = S.KINDS[kind]
      if not k then warn(label .. ": kind " .. tostring(kind) .. " is not known; left out") return nil end
      local o = { name = z.name, kind = kind, sight = k[1], move = k[2], cover = 0, resist = 0, facing = "all" }
      if kind == "cover" then
        if z.sight ~= nil or z.move ~= nil then warn(label .. ": a cover zone is ground a soldier stands on; sight and movement always pass it") end
      else
        if z.sight ~= nil then o.sight = z.sight == true end
        if z.move ~= nil then o.move = z.move == true end
      end
      o.cover = math.max(0, math.min(100, num(z.cover) or 0))
      o.resist = math.max(0, math.min(100, num(z.resist) or 0))
      if not o.move and (o.cover > 0 or o.resist > 0) then
        warn(label .. ": soldiers can't stand in a zone that blocks movement; its cover and resist are left out")
        o.cover, o.resist = 0, 0
      end
      if z.facing ~= nil then
        if not S.FACINGS[z.facing] then warn(label .. ": facing " .. tostring(z.facing) .. " is not known; all is used") else o.facing = z.facing end
      end
      local when = z.when
      if when == nil then when = { "standing", "fortified" } elseif type(when) ~= "table" then when = { when } end
      o.states = {}
      for _, s in ipairs(when) do o.states[s] = true end
      if z.line then
        local a, b = pt(z.line[1]), pt(z.line[2])
        if not (a and b) or (a[1] == b[1] and a[2] == b[2]) then warn(label .. ": line needs two points; left out") return nil end
        local h = (num(z.thickness) or 8) / 2
        local dx, dy = b[1] - a[1], b[2] - a[2]
        local l = sqrt(dx * dx + dy * dy)
        local nx, ny = -dy / l * h, dx / l * h
        o.shape = "poly"
        o.pts = { { a[1] + nx, a[2] + ny }, { b[1] + nx, b[2] + ny }, { b[1] - nx, b[2] - ny }, { a[1] - nx, a[2] - ny } }
        o.a, o.b = a, b
        -- Left of the line, seen from its first point to its second (y down): (dy, -dx).
        o.left = { dy / l, -dx / l }
      elseif z.box then
        local x1, y1, x2, y2 = num(z.box[1]), num(z.box[2]), num(z.box[3]), num(z.box[4])
        if not (x1 and y1 and x2 and y2) or x1 == x2 or y1 == y2 then warn(label .. ": box needs two corners; left out") return nil end
        local ax, bx, ay, by = math.min(x1, x2), math.max(x1, x2), math.min(y1, y2), math.max(y1, y2)
        o.shape = "poly"
        o.pts = { { ax, ay }, { bx, ay }, { bx, by }, { ax, by } }
      elseif z.circle then
        local x, y, r = num(z.circle[1]), num(z.circle[2]), num(z.circle[3])
        if not (x and y and r and r > 0) then warn(label .. ": circle needs x, y and a radius; left out") return nil end
        o.shape = "circle"
        o.c, o.r = { x, y }, r
      elseif z.poly then
        o.shape = "poly"
        o.pts = {}
        for _, p in ipairs(z.poly) do
          local q = pt(p)
          if q then o.pts[#o.pts + 1] = q end
        end
        if #o.pts < 3 then warn(label .. ": poly needs three points; left out") return nil end
      else
        warn(label .. ": no shape; left out")
        return nil
      end
      return o
    end

    local function prepare(key, p)
      local out = { zones = {}, raw = p }
      if type(p.floor_cover) == "number" then
        out.floor = { standing = p.floor_cover }
      elseif type(p.floor_cover) == "table" then
        out.floor = { standing = num(p.floor_cover.standing), fortified = num(p.floor_cover.fortified) }
      end
      if out.floor and out.floor.standing and not out.floor.fortified then
        out.floor.fortified = math.max(out.floor.standing, S.FORTIFIED)
      end
      for i, z in ipairs(type(p.zones) == "table" and p.zones or {}) do
        local o = prepare_zone(z, tostring(key) .. " zones[" .. i .. "]")
        if o then
          o.index = i
          out.zones[#out.zones + 1] = o
        end
      end
      return out
    end

    -- What the loaded profiles need from the game.
    local function needs()
      local n = { sight = false, floors = false, cover = false, roll = false }
      for _, p in pairs(S.profiles) do
        -- The roll keeps the areas up to date too, so a floor's cover alone needs it.
        if p.floor then n.cover, n.roll = true, true end
        for _, z in ipairs(p.zones) do
          if not z.sight then n.sight = true end
          if z.kind == "window" or z.kind == "door" or z.kind == "opening" or not z.sight then n.floors = true end
          if z.cover > 0 then n.cover = true end
          if z.resist > 0 or z.cover > 0 then n.roll = true end
        end
      end
      n.sight = n.sight or n.floors
      return n
    end

    -- Match again soon: the lists changed.
    function S.touch() S.dirty = true end

    function S.define(key, p, owner)
      if type(key) ~= "string" or key == "" then warn("define: a key is needed") return false end
      if p == nil then
        S.profiles[key], S.owners[key] = nil, nil
      elseif type(p) ~= "table" then
        warn("define " .. key .. ": a profile is a table") return false
      else
        if S.profiles[key] and S.owners[key] ~= owner then
          warn(key .. ": " .. tostring(owner or "Lua") .. "'s profile is used in place of " .. tostring(S.owners[key] or "Lua") .. "'s")
        end
        S.profiles[key], S.owners[key] = prepare(key, p), owner
      end
      S.need = needs()
      S.install()
      S.dirty = true
      return true
    end

    function S.profile(key)
      local p = S.profiles[key]
      return p and p.raw or nil
    end

    function S.keys(owner)
      local out = {}
      for k in pairs(S.profiles) do
        if owner == nil or S.owners[k] == owner then out[#out + 1] = k end
      end
      table.sort(out)
      return out
    end

    -- structures.toml through QM.Data: every profile, in the order the mods load.
    function S.load(mod_id, t)
      if type(t) ~= "table" then return end
      local keys = {}
      for k in pairs(t) do keys[#keys + 1] = k end
      table.sort(keys)
      for _, k in ipairs(keys) do S.define(k, t[k], mod_id) end
    end

    ---------------------------------------------------------------------------------------
    -- Matching the profiles to what is on the map.

    -- The wrecks the game leaves: wreck image -> the images of what it was.
    local wreck_of
    local function wrecks()
      if wreck_of then return wreck_of end
      wreck_of = {}
      local M = _G.QM and _G.QM.Map
      for name, def in pairs(M and M.OBJECTS or {}) do
        if type(def) == "table" and def.destroyed then
          local list = wreck_of[def.destroyed] or {}
          wreck_of[def.destroyed] = list
          for _, img in ipairs(def.images or { def.image or name }) do list[#list + 1] = img end
        end
      end
      return wreck_of
    end

    -- An object's art key: its variant or placed image ("<mod>:<file>"), else nil.
    local function art_key(o)
      local a = o.qmArt
      if type(a) ~= "string" then return nil end
      return a:match("^qmmap:(.+)$") or a
    end

    -- The profile for an object and the state it is in: its own profile first (standing or
    -- fortified), else, for a wreck, the destroyed zones of what it was: the image of a mod's it
    -- was drawn with (qmWas, which QM.Map keeps on the wreck), then the game's.
    local function profile_of(o, list)
      local fort = o.fortified == 1 and "fortified" or "standing"
      local a = art_key(o)
      if a and S.profiles[a] then return S.profiles[a], a, fort end
      local name = o.name
      if type(name) ~= "string" then return nil end
      if S.profiles[name] then return S.profiles[name], name, fort end
      -- The game gives a ruin another name as it is fortified (fortified_ruins1).
      local ruin = name:match("^fortified_(.+)$")
      if ruin and S.profiles[ruin] then return S.profiles[ruin], ruin, "fortified" end
      if list == "deco" or list == "placeables" then
        local mine = art_key({ qmArt = o.qmWas })
        for _, z in ipairs(mine and S.profiles[mine] and S.profiles[mine].zones or {}) do
          if z.states.destroyed then return S.profiles[mine], mine, "destroyed" end
        end
        local was = name:match("^(.+)_destroyed$")
        if was and S.profiles[was] then return S.profiles[was], was, "destroyed" end
        for _, img in ipairs(wrecks()[name] or {}) do
          if S.profiles[img] then return S.profiles[img], img, "destroyed" end
        end
      end
      return nil
    end

    -- The object's image as the game draws it (a building's floor).
    local function image_of(o, list)
      local base = o.qmArt
      if type(base) ~= "string" or rawget(_G, list == "buildings" and base .. "_floor" or base) == nil then base = o.name end
      if type(base) ~= "string" then return nil end
      return rawget(_G, list == "buildings" and base .. "_floor" or base)
    end

    -- Picture frame -> world: [sprites] place inside the box, then the object's draw.
    local function transform_of(o, list)
      local sc = list == "buildings" and 1 or (num(o.size) or 10) / 10
      local r = num(o.rotation) or 0
      local cr, sr = cos(r), sin(r)
      local fx, fy, pc, ps, dx, dy = 1, 1, 1, 0, 0, 0
      local Sp = _G.QM and _G.QM.Sprites
      local img = image_of(o, list)
      local tf = img ~= nil and Sp and Sp.transformOf and Sp.transformOf(img)
      if tf and type(img) ~= "string" and img.getWidth then
        local bw, bh = img:getWidth(), img:getHeight()
        local w, h = bw, bh
        if type(tf.draw_size) == "table" then w, h = tf.draw_size[1] or bw, tf.draw_size[2] or bh end
        local f = tf.flip or ""
        if f:find("x") then fx = -1 end
        if f:find("y") then fy = -1 end
        local a = rad(tf.rotate or 0)
        pc, ps = cos(a), sin(a)
        local off = tf.offset or { 0, 0 }
        dx, dy = (off[1] or 0) + w / 2 - bw / 2, (off[2] or 0) + h / 2 - bh / 2
      end
      local ox, oy = num(o.x) or 0, num(o.y) or 0
      local function point(x, y)
        x, y = x * fx, y * fy
        x, y = x * pc - y * ps, x * ps + y * pc
        x, y = (x + dx) * sc, (y + dy) * sc
        return ox + x * cr - y * sr, oy + x * sr + y * cr
      end
      local function vector(x, y)
        x, y = x * fx, y * fy
        x, y = x * pc - y * ps, x * ps + y * pc
        x, y = x * sc, y * sc
        return x * cr - y * sr, x * sr + y * cr
      end
      return point, vector, abs(sc)
    end

    local function unit(x, y)
      local l = sqrt(x * x + y * y)
      if l == 0 then return 0, 0 end
      return x / l, y / l
    end

    -- One zone of one object, in the world.
    local function place_zone(z, o, list, key, state, point, vector, sc)
      local w = { key = key, object = o, list = list, state = state, index = z.index, name = z.name,
        kind = z.kind, sight = z.sight, move = z.move, cover = z.cover, resist = z.resist,
        facing = z.facing, shape = z.shape, ox = num(o.x) or 0, oy = num(o.y) or 0 }
      if state == "fortified" and z.states.standing and w.cover > 0 then w.cover = math.max(w.cover, S.FORTIFIED) end
      if z.shape == "circle" then
        w.cx, w.cy = point(z.c[1], z.c[2])
        w.r = z.r * sc
        w.minx, w.miny, w.maxx, w.maxy = w.cx - w.r, w.cy - w.r, w.cx + w.r, w.cy + w.r
      else
        w.pts = {}
        local minx, miny, maxx, maxy, sx, sy = math.huge, math.huge, -math.huge, -math.huge, 0, 0
        for i, p in ipairs(z.pts) do
          local x, y = point(p[1], p[2])
          w.pts[i] = { x, y }
          sx, sy = sx + x, sy + y
          if x < minx then minx = x end
          if y < miny then miny = y end
          if x > maxx then maxx = x end
          if y > maxy then maxy = y end
        end
        w.minx, w.miny, w.maxx, w.maxy = minx, miny, maxx, maxy
        w.cx, w.cy = sx / #z.pts, sy / #z.pts
        if z.a then
          local ax, ay = point(z.a[1], z.a[2])
          local bx, by = point(z.b[1], z.b[2])
          w.line = { { ax, ay }, { bx, by } }
          w.cx, w.cy = (ax + bx) / 2, (ay + by) / 2
        end
      end
      -- The side the cover holds against, as a direction from the zone.
      if z.facing == "left" or z.facing == "right" then
        local nx, ny = unit(vector(z.left[1], z.left[2]))
        if z.facing == "right" then nx, ny = -nx, -ny end
        w.nx, w.ny = nx, ny
      elseif z.facing == "out" or z.facing == "in" then
        local nx, ny
        if w.line then
          local lx, ly = w.line[2][1] - w.line[1][1], w.line[2][2] - w.line[1][2]
          nx, ny = unit(-ly, lx)
          if nx * (w.cx - w.ox) + ny * (w.cy - w.oy) < 0 then nx, ny = -nx, -ny end
        else
          nx, ny = unit(w.cx - w.ox, w.cy - w.oy)
        end
        if z.facing == "in" then nx, ny = -nx, -ny end
        if nx ~= 0 or ny ~= 0 then w.nx, w.ny = nx, ny end
      end
      return w
    end

    local function clock()
      if _G.love and love.timer and love.timer.getTime then return love.timer.getTime() end
      return os.clock()
    end

    -- A cheap look at the map: the lists' lengths and how many are fortified.
    local function signature(p)
      local parts = {}
      local fort = 0
      for _, l in ipairs(S.LISTS) do
        local t = p[l]
        parts[#parts + 1] = type(t) == "table" and #t or -1
        if type(t) == "table" then
          for i = 1, #t do if type(t[i]) == "table" and t[i].fortified == 1 then fort = fort + 1 end end
        end
      end
      parts[#parts + 1] = fort
      return table.concat(parts, ":")
    end

    -- Cover areas: ours out (and floors given back their cover), then laid again.
    local function strip(gt)
      for i = #gt, 1, -1 do
        local g = gt[i]
        if type(g) == "table" then
          if g.qmStructure ~= nil then
            table.remove(gt, i)
          elseif g.qmFloorCover ~= nil then
            -- The game may have changed it since (fortify): then its value stays.
            if g.cover == g.qmFloorSet then g.cover = g.qmFloorCover end
            g.qmFloorCover, g.qmFloorSet = nil, nil
          end
        end
      end
    end
    S.strip = strip

    -- The game knows some of its own ground by a whole cover value (65 is a bunker, 47 an anti-tank
    -- ditch, a circle of 60 a mortar pit, 40, 45, 75 and 76 a trench); an area of ours is none of
    -- them, so a whole value goes a hundredth down, which leaves the roll on whole numbers as it
    -- is. In Classic its engineers blow up dirt between 40 and 75 other than 44, so those two
    -- don't come into it: 44 stays, 75 goes up.
    local function cover_area(w)
      local cover = w.cover
      if cover == 75 then cover = 75.01 elseif cover % 1 == 0 and cover ~= 44 then cover = cover - 0.01 end
      local g = { name = "dirt", incline = 0, offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no",
        parts = "no", smoke = "no", water = "no", cover = cover, midpoint = 0,
        cheeseID = w.object.cheeseID, qmStructure = w.key }
      if w.shape == "circle" then
        g.x, g.y, g.radius, g.width, g.length = w.cx, w.cy, w.r, 0, 0
      else
        g.x, g.y, g.radius = w.minx, w.miny, 0
        g.width, g.length = w.maxx - w.minx, w.maxy - w.miny
      end
      if w.nx then
        g.qmFacing, g.qmNx, g.qmNy, g.qmPx, g.qmPy = w.facing, w.nx, w.ny, w.cx, w.cy
      end
      if w.resist > 0 then g.qmResist = w.resist end
      return g
    end

    function S.rebuild()
      local p = rawget(_G, "player")
      S.dirty = false
      S.world, S.hidden = {}, {}
      S.exact = setmetatable({}, { __mode = "k" })
      if type(p) ~= "table" then return end
      S.sig = signature(p)
      S.checked = clock()
      local gt = type(p.groundType) == "table" and p.groundType or nil
      if gt then strip(gt) end
      local lay = {}
      local floors = {}
      if next(S.profiles) ~= nil then
        for _, list in ipairs(S.LISTS) do
          for _, o in ipairs(type(p[list]) == "table" and p[list] or {}) do
            if type(o) == "table" then
              local prof, key, state = profile_of(o, list)
              if prof then
                local point, vector, sc = transform_of(o, list)
                local sees = false
                local mine, gaps = {}, {}
                for _, z in ipairs(prof.zones) do
                  if z.states[state] then
                    local w = place_zone(z, o, list, key, state, point, vector, sc)
                    S.world[#S.world + 1] = w
                    mine[#mine + 1] = w
                    if S.GAPS[w.kind] then gaps[#gaps + 1] = w end
                    if w.cover > 0 then lay[#lay + 1] = w end
                    if not z.sight or z.kind == "window" or z.kind == "door" or z.kind == "opening" then sees = true end
                  end
                end
                -- The windows, doors and openings of the object: gaps in its walls.
                if #gaps > 0 then
                  for _, w in ipairs(mine) do w.gaps = gaps end
                end
                if list == "buildings" and o.cheeseID ~= nil then
                  if sees then floors[o.cheeseID] = true end
                  local fc = prof.floor and prof.floor[state]
                  if fc and gt then
                    for _, g in ipairs(gt) do
                      if type(g) == "table" and g.cheeseID == o.cheeseID and g.qmStructure == nil then
                        g.qmFloorCover = g.cover
                        g.cover, g.qmFloorSet = fc, fc
                      end
                    end
                  end
                end
              end
            end
          end
        end
      end
      if gt then
        for i, w in ipairs(lay) do
          local g = cover_area(w)
          -- The game's area is the zone's upright box; the roll checks the true shape.
          if w.shape ~= "circle" then S.exact[g] = w end
          table.insert(gt, i, g)
        end
        -- A profiled building's floors: left out of the game's inside count while los runs.
        for _, g in ipairs(gt) do
          if type(g) == "table" and g.qmStructure == nil and floors[g.cheeseID] and (g.name == "wood" or g.name == "concrete") then
            S.hidden[#S.hidden + 1] = g
          end
        end
      end
      S.count = S.count + 1
      local E = _G.QM and _G.QM.Events
      if E and type(E.emit) == "function" then pcall(E.emit, "structures_changed", S.count) end
    end

    -- Rebuilt when the map changed, looked at no more than every 0.2 s.
    function S.refresh()
      if next(S.profiles) == nil and #S.world == 0 then return end
      local now = clock()
      if not S.dirty and now - S.checked < 0.2 then return end
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      if S.dirty or signature(p) ~= S.sig then S.rebuild() else S.checked = now end
    end

    function S.changed() return S.count end

    ---------------------------------------------------------------------------------------
    -- Questions.

    local function in_poly(pts, x, y)
      local inside, j = false, #pts
      for i = 1, #pts do
        local xi, yi, xj, yj = pts[i][1], pts[i][2], pts[j][1], pts[j][2]
        if (yi > y) ~= (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi then inside = not inside end
        j = i
      end
      return inside
    end

    local function holds(w, x, y)
      if x < w.minx or x > w.maxx or y < w.miny or y > w.maxy then return false end
      if w.shape == "circle" then
        local dx, dy = x - w.cx, y - w.cy
        return dx * dx + dy * dy < w.r * w.r
      end
      return in_poly(w.pts, x, y)
    end
    S.holds = holds

    -- The stretches of a-b inside the zone, as { from, to } along it (0 to 1).
    local function passages(w, ax, ay, bx, by)
      if math.max(ax, bx) < w.minx or math.min(ax, bx) > w.maxx or math.max(ay, by) < w.miny or math.min(ay, by) > w.maxy then return nil end
      local rx, ry = bx - ax, by - ay
      local ts = {}
      if holds(w, ax, ay) then ts[1] = 0 end
      if w.shape == "circle" then
        local fx, fy = ax - w.cx, ay - w.cy
        local a = rx * rx + ry * ry
        if a == 0 then return nil end
        local b = 2 * (fx * rx + fy * ry)
        local c = fx * fx + fy * fy - w.r * w.r
        local d = b * b - 4 * a * c
        if d <= 0 then return nil end
        for _, t in ipairs({ (-b - sqrt(d)) / (2 * a), (-b + sqrt(d)) / (2 * a) }) do
          if t > 0 and t < 1 then ts[#ts + 1] = t end
        end
      else
        local pts, n = w.pts, #w.pts
        for i = 1, n do
          local c, d = pts[i], pts[i % n + 1]
          local sx, sy = d[1] - c[1], d[2] - c[2]
          local den = rx * sy - ry * sx
          if den ~= 0 then
            local qx, qy = c[1] - ax, c[2] - ay
            local t = (qx * sy - qy * sx) / den
            local u = (qx * ry - qy * rx) / den
            if t > 0 and t < 1 and u >= 0 and u <= 1 then ts[#ts + 1] = t end
          end
        end
      end
      table.sort(ts)
      -- A line through a corner meets two edges at the same place.
      local out, last = {}, nil
      for _, t in ipairs(ts) do
        if last == nil or t - last > 1e-9 then out[#out + 1] = t end
        last = t
      end
      if #out % 2 == 1 then out[#out + 1] = 1 end
      local list = {}
      for i = 1, #out - 1, 2 do list[#list + 1] = { out[i], out[i + 1] } end
      return list
    end

    -- Where along a-b (0 to 1) the zone first stops `field` ("sight" or "move"), passing
    -- through the gaps its object's windows, doors and openings make in it; nil when it doesn't.
    local function stops(w, ax, ay, bx, by, field)
      local list = passages(w, ax, ay, bx, by)
      if not list then return nil end
      for _, p in ipairs(list) do
        local m = (p[1] + p[2]) / 2
        local mx, my = ax + (bx - ax) * m, ay + (by - ay) * m
        local open = false
        for _, g in ipairs(w.gaps or {}) do
          if g ~= w and g[field] and holds(g, mx, my) then open = true break end
        end
        if not open then return p[1] end
      end
      return nil
    end

    function S.crosses(x1, y1, x2, y2, what)
      S.refresh()
      local field = what == "move" and "move" or "sight"
      local best, bt
      for _, w in ipairs(S.world) do
        if not w[field] and not holds(w, x1, y1) and not holds(w, x2, y2) then
          local t = stops(w, x1, y1, x2, y2, field)
          if t and (bt == nil or t < bt) then best, bt = w, t end
        end
      end
      if not best then return nil end
      return best, x1 + (x2 - x1) * bt, y1 + (y2 - y1) * bt
    end

    function S.doors(o, list)
      local out = {}
      if type(o) ~= "table" then return out end
      list = list or "buildings"
      local prof, key, state = profile_of(o, list)
      if not prof then return out end
      local point, vector, sc = transform_of(o, list)
      for _, z in ipairs(prof.zones) do
        if (z.kind == "door" or z.kind == "closed_door" or z.kind == "opening") and z.states[state] then
          local w = place_zone(setmetatable({ facing = "out" }, { __index = z }), o, list, key, state, point, vector, sc)
          out[#out + 1] = { x = w.cx, y = w.cy, nx = w.nx or 0, ny = w.ny or 0, name = z.name }
        end
      end
      return out
    end

    function S.at(x, y)
      S.refresh()
      local out = {}
      for _, w in ipairs(S.world) do
        if holds(w, x, y) then out[#out + 1] = w end
      end
      return out
    end

    function S.zones(f)
      S.refresh()
      f = f or {}
      local out = {}
      for _, w in ipairs(S.world) do
        local ok = true
        if f.key and w.key ~= f.key then ok = false end
        if ok and f.blocks == "sight" and w.sight then ok = false end
        if ok and f.blocks == "move" and w.move then ok = false end
        if ok and f.cover and w.cover <= 0 then ok = false end
        if ok and type(f.near) == "table" then
          local x, y, r = f.near[1] or f.near.x or 0, f.near[2] or f.near.y or 0, f.near[3] or f.near.r or 0
          if x + r < w.minx or x - r > w.maxx or y + r < w.miny or y - r > w.maxy then ok = false end
        end
        if ok then out[#out + 1] = w end
      end
      return out
    end

    ---------------------------------------------------------------------------------------
    -- The game's functions, wrapped once a profile needs them; the original always runs.

    -- The original, with the profiled buildings' floors out of the inside count.
    -- Depth: a wrapped call inside another (the game's los2 may call los) leaves the floors as
    -- the outer call set them.
    local hiding = 0
    local function without_floors(orig, ...)
      local hidden = S.hidden
      if #hidden == 0 or hiding > 0 then return orig(...) end
      hiding = 1
      for i = 1, #hidden do
        local g = hidden[i]
        g.qmName, g.name = g.name, "qm_hidden"
      end
      local r = pack(pcall(orig, ...))
      hiding = 0
      for i = 1, #hidden do
        local g = hidden[i]
        if g.name == "qm_hidden" then g.name = g.qmName end
        g.qmName = nil
      end
      if not r[1] then error(r[2], 0) end
      return unpack(r, 2, r.n)
    end

    local function sight_wrap(ends)
      return function(orig)
        return function(...)
          if S.need.sight then
            S.refresh()
            local ok, x1, y1, x2, y2 = pcall(ends, ...)
            if ok and num(x1) and num(y1) and num(x2) and num(y2) and S.crosses(x1, y1, x2, y2, "sight") then return false end
            return without_floors(orig, ...)
          end
          return orig(...)
        end
      end
    end

    -- savedByCover: the area the game will use, as it picks it (the first with cover that
    -- holds the soldier; a directional one of its own only from the right side).
    local function roll_wrap(orig)
      return function(dude, shooter, ...)
        local p = rawget(_G, "player")
        if not (S.need.roll and type(dude) == "table" and type(shooter) == "table" and type(p) == "table" and type(p.groundType) == "table") then
          return orig(dude, shooter, ...)
        end
        S.refresh()
        local off, resist = {}, 0
        local dx, dy = num(dude.x) or 0, num(dude.y) or 0
        for _, g in ipairs(p.groundType) do
          if type(g) == "table" and (num(g.cover) or 0) > 0 then
            local inside
            if (num(g.radius) or 0) ~= 0 then
              local ex, ey = dx - g.x, dy - g.y
              inside = sqrt(ex * ex + ey * ey) < g.radius
            elseif (num(g.width) or 0) ~= 0 then
              inside = dx > g.x and dx < g.x + g.width and dy > g.y and dy < g.y + g.length
            end
            local exact = inside and S.exact and S.exact[g]
            if exact and not holds(exact, dx, dy) then
              inside = false
              off[#off + 1] = { g, g.cover }
            end
            if inside then
              local passes = true
              if g.qmFacing then
                local sx, sy = (num(shooter.x) or 0) - g.qmPx, (num(shooter.y) or 0) - g.qmPy
                if sx * g.qmNx + sy * g.qmNy <= 0 then
                  passes = false
                  off[#off + 1] = { g, g.cover }
                end
              elseif (num(g.midpoint) or 0) ~= 0 and g.radius == 0 then
                local opp = rawget(_G, "oppositeOfCover")
                passes = type(opp) ~= "function" or opp(dude, shooter, g) == true
              end
              if passes then
                resist = num(g.qmResist) or 0
                break
              end
            end
          end
        end
        for _, x in ipairs(off) do x[1].cover = 0 end
        local pen = shooter.penetration
        -- Resist takes penetration off, down to none: it never adds cover of its own.
        if resist > 0 and num(pen) then shooter.penetration = math.max(math.min(pen, 0), pen - resist) end
        local r = pack(pcall(orig, dude, shooter, ...))
        if resist > 0 and num(pen) then shooter.penetration = pen end
        for _, x in ipairs(off) do if x[1].cover == 0 then x[1].cover = x[2] end end
        if not r[1] then error(r[2], 0) end
        return unpack(r, 2, r.n)
      end
    end

    local function once(name, make)
      if S.wrapped[name] then return end
      if type(rawget(_G, name)) ~= "function" then return end
      S.wrapped[name] = true
      wrap(name, make)
    end

    local function marks_dirty(orig)
      return function(...)
        local r = pack(orig(...))
        S.dirty = true
        return unpack(r, 1, r.n)
      end
    end

    -- The game raises a building's floors to 75. One a profile had at 75 already looks untouched
    -- to strip, so what it goes back to is raised too.
    local function fortify_wrap(orig)
      return function(...)
        local r = pack(orig(...))
        local p, raised = rawget(_G, "player"), {}
        for _, b in ipairs(type(p) == "table" and p.buildings or {}) do
          if b.fortified == 1 and b.cheeseID ~= nil then raised[b.cheeseID] = true end
        end
        for _, g in ipairs(type(p) == "table" and p.groundType or {}) do
          if g.qmFloorCover ~= nil and raised[g.cheeseID] then g.qmFloorCover = S.FORTIFIED end
        end
        S.rebuild()
        return unpack(r, 1, r.n)
      end
    end

    -- Installs what the profiles need (and never more); safe to call again.
    function S.install()
      if next(S.profiles) == nil then return end
      once("fortify", fortify_wrap)
      once("destruction", marks_dirty)
      once("deleteRelatedCover", marks_dirty)
      if S.need.sight then
        once("los", sight_wrap(function(x1, x2, y1, y2) return x1, y1, x2, y2 end))
        once("los2", sight_wrap(function(a, b) return a.x, a.y, b.x, b.y end))
        once("los3", sight_wrap(function(a, b) return a.x, a.y, b.x, b.y end))
      end
      if S.need.roll then once("savedByCover", roll_wrap) end
    end

    -- A battle or a save: match again. Cover areas saved under a profile that is gone are
    -- taken out (QuarterMaster's own, so a save never keeps them once the mod is off).
    local function fresh()
      S.install()
      local p = rawget(_G, "player")
      if next(S.profiles) == nil then
        if type(p) == "table" and type(p.groundType) == "table" then strip(p.groundType) end
        S.world, S.hidden = {}, {}
        return
      end
      S.rebuild()
    end
    S.fresh = fresh

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", fresh, "qm:structures")
      E.on("game_loaded", fresh, "qm:structures")
      E.on("world_moved", S.touch, "qm:structures")
    end
  end
end
