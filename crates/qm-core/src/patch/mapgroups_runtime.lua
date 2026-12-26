-- QuarterMaster: groups in map types (QM.Maps.Groups)
-- A map type's groups put down sets of objects, trees, rocks and decals by rules, after the
-- map type's own keys (roads, buildings, trees, objects ...) are built as before, and on random
-- numbers of their own: each group's from the battle's seed and its full name, so the game's
-- random numbers, and with them the old keys' maps, stay as they were.
--   [map_types.<id>.groups.<name>] = {
--     members = { { id, object | tree | rock | image, as = "object" | "tree" | "decal",
--                   weight, cover, destroyed, rotation, side, radius, where, parents, buffs,
--                   prefab = { { object | tree | rock | image, as, dx, dy, rotation, size, cover } } } },
--       a prefab member puts its pieces down together, at their offsets, turned as one
--     count | density (per 1000 of length) | neither (as many as the spacing allows),
--     area = { from, to, top, bottom }, spacing = n | { average, min, max },
--     scale = n | { average, min, max }, rotation = "random" | degrees | { face = "<group>" },
--     rotation_jitter, edge_distance = { min, max }, end_distance = { min, max },
--     edge_weight, centre_weight, start_weight, end_weight, middle_weight (-10 to 10),
--     falloff = "smooth" | "linear", keep_start_clear (600), near = { { group, weight, range } },
--     noise = { size, threshold, weight }, clumps = { count, radius },
--     overlap = true | { "road", "object", "tree", "rock", "building" }, priority (50),
--     where, buffs = { "<buff>" }, children = { <name> = { ...the same keys,
--       per_parent = n | { min, max }, parent_distance = { min, max }, on_parent = true } } }
--     mark = { kind = "impassable" | "<a mod's own>", radius, effects = { "<buff>" } }: each member
--       leaves an area of that kind (its box, or a circle of radius), kept with the map;
--       effects are buffs held by the soldiers inside one. obstacle = true also puts each
--       area on QM.Obstacles (margin: px kept clear round it), for the game's steering.
--   Lines across or along the map: span = "across" | "along", count (1), span_by = "repeat" |
--     "scale", span_from = "top" | "bottom" | "start" | "end" | "centre", span_bounds = "inside"
--     | "overflow", span_fit = "edges" | "scale", pieces = { start, middle, ending } (member ids),
--     road = true | "dirt" | "cobble" (a road of the game's: drawn, cleared and driven on as its
--     roads), width, junction = "<member id>" | { cross, t, l } (where it meets another road
--     span: crossing it, one ending at the other, both ending), junction_spacing, junction_clear;
--     curve (0 to 10: how much it wanders), span_start, span_end (a distance, or a span group it
--     starts or ends at), pieces.bend (laid where it turns).
--   Buildings along a line: along = { group = "<span group>", side = "both" | "left" | "right",
--     setback = { min, max }, gap }, members buildings (or any object), turned to face it.
--   QM.Maps.areas(kind) -> { { kind, x, y, r, box, group, effects } }   the map's marked areas
--   QM.Maps.size() -> { height, length, start }   the map's size, read by every rule
--   QM.Maps.Groups.report() -> { { group, wanted, placed, ms } }   the last build's groups
-- Weights run from -10 to 10: 0 is no effect, above 0 up to ten times as likely where it holds,
-- below 0 down to never at -10. A near-rule at 10 is a hard rule: always within the range.
do
  _G.QM = _G.QM or {}
  local M = _G.QM.Maps
  if M and not M.Groups then
    local G = { last = {} }
    M.Groups = G

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Maps", tostring(msg)) else print("[QM][Maps] " .. tostring(msg)) end
    end

    -- The map's size: every rule reads it, so a taller or longer map changes it, not them.
    M.HEIGHT, M.START_CLEAR = 720, 600
    function M.size()
      local p = rawget(_G, "player")
      local L = type(p) == "table" and tonumber(p.endLine) or M.LENGTH
      local h = type(p) == "table" and tonumber(p.qmMapHeight) or M.HEIGHT
      return { height = h, length = L, start = M.START_CLEAR }
    end

    -- Random numbers ------------------------------------------------------------------------
    -- A string's hash, 1 .. 2^31 - 2.
    local function hash(s)
      local h = 5381
      for i = 1, #s do h = (h * 33 + s:byte(i)) % 2147483647 end
      return h == 0 and 1 or h
    end
    G.hash = hash
    -- Park-Miller, as QM.Maps.rng: a float in [0, 1).
    function G.random(seed)
      local s = math.floor(tonumber(seed) or 1) % 2147483647
      if s <= 0 then s = s + 2147483646 end
      local r = {}
      function r.float()
        s = (s * 48271) % 2147483647
        return (s - 1) / 2147483646
      end
      function r.range(a, b) return a + (b - a) * r.float() end
      function r.int(n) return 1 + math.floor(r.float() * math.max(1, n)) % math.max(1, n) end
      -- Triangular between lo and hi, peaking at mode.
      function r.tri(lo, mode, hi)
        if hi <= lo then return lo end
        local u, c = r.float(), (mode - lo) / (hi - lo)
        if u < c then return lo + math.sqrt(u * (hi - lo) * (mode - lo)) end
        return hi - math.sqrt((1 - u) * (hi - lo) * (hi - mode))
      end
      return r
    end
    function G.seed_of(seed, name) return (hash(tostring(name)) + math.floor(tonumber(seed) or 0)) % 2147483647 end
    -- Dice for a key that draws only a few numbers (a group's chance, a placement's pick): the
    -- generator's first numbers follow its seed closely, and seeds one apart give nearly the
    -- same first number, so its first two are thrown away.
    function G.dice(seed, name)
      local r = G.random(G.seed_of(seed, name))
      r.float()
      r.float()
      return r
    end

    -- Value noise in [0, 1], smooth between lattice points `size` apart.
    local function noise_fn(seed, size)
      size = math.max(1, tonumber(size) or 400)
      local function lattice(i, j) return (hash(seed .. ":" .. i .. ":" .. j) % 10007) / 10006 end
      local function smooth(t) return t * t * (3 - 2 * t) end
      return function(x, y)
        local fx, fy = x / size, y / size
        local i, j = math.floor(fx), math.floor(fy)
        local u, v = smooth(fx - i), smooth(fy - j)
        local a, b = lattice(i, j), lattice(i + 1, j)
        local c, d = lattice(i, j + 1), lattice(i + 1, j + 1)
        return (a + (b - a) * u) + ((c + (d - c) * u) - (a + (b - a) * u)) * v
      end
    end
    G.noise = noise_fn

    -- Weights ---------------------------------------------------------------------------------
    -- A weight w (-10..10) where its rule holds by share s (0..1): above 0 up to ten times as
    -- likely, below 0 down to never.
    local function factor(w, s)
      w = math.max(-10, math.min(10, tonumber(w) or 0))
      if w >= 0 then return 1 + 0.9 * w * s end
      return math.max(0, 1 + 0.1 * w * s)
    end
    G.factor = factor
    local function falloff(t, kind)
      t = math.max(0, math.min(1, t))
      if kind == "linear" then return t end
      return t * t * (3 - 2 * t)
    end

    -- A spec's min and max (and average) from a number or a table.
    local function span(v, dmin, dmax)
      if type(v) == "number" then return v * 0.8, v, v * 1.4 end
      if type(v) ~= "table" then return dmin, (dmin + dmax) / 2, dmax end
      local avg = tonumber(v.average)
      local lo = tonumber(v.min) or (avg and avg * 0.8) or dmin
      local hi = tonumber(v.max) or (avg and avg * 1.4) or math.max(lo * 2, dmax)
      return lo, avg or (lo + hi) / 2, math.max(lo, hi)
    end
    G.span = span

    -- The occupancy grid (D10): boxes by kind, in cells of 128. ---------------------------------
    local CELL = 128
    local function new_grid() return { cells = {}, n = 0 } end
    local function grid_add(g, box, kind, e)
      local it = { box, kind, e }
      for i = math.floor(box[1] / CELL), math.floor(box[3] / CELL) do
        for j = math.floor(box[2] / CELL), math.floor(box[4] / CELL) do
          local k = i * 100000 + j
          local c = g.cells[k]
          if not c then c = {} g.cells[k] = c end
          c[#c + 1] = it
        end
      end
      g.n = g.n + 1
    end
    G.grid_add = grid_add
    -- An entry gone from the map (destroyed as it was put down): it blocks nothing.
    local function grid_drop(g, e)
      for _, c in pairs(g.cells) do
        for _, it in ipairs(c) do if it[3] == e then it[2] = "gone" end end
      end
    end
    -- Whether box meets nothing of the kinds blocked (blocks[kind] = true), pad apart; skip: an
    -- entry, or a test of one, that does not count. Else false and what it met.
    local function grid_clear(g, box, blocks, pad, skip)
      pad = pad or 0
      local seen = {}
      for i = math.floor((box[1] - pad) / CELL), math.floor((box[3] + pad) / CELL) do
        for j = math.floor((box[2] - pad) / CELL), math.floor((box[4] + pad) / CELL) do
          for _, it in ipairs(g.cells[i * 100000 + j] or {}) do
            if not seen[it] then
              seen[it] = true
              local c = it[1]
              local q = it[2] == "road" and 0 or pad
              if blocks[it[2]] and it[3] ~= skip and not (type(skip) == "function" and skip(it[3])) and box[1] < c[3] + q and box[3] > c[1] - q and box[2] < c[4] + q and box[4] > c[2] - q then
                return false, it[3]
              end
            end
          end
        end
      end
      return true
    end
    G.grid_clear = grid_clear
    -- The distance from (x, y) to the nearest box of a kind (or a group's), looking out to reach.
    local function grid_nearest(g, x, y, test, reach)
      local best = math.huge
      local r = math.ceil(reach / CELL)
      local ci, cj = math.floor(x / CELL), math.floor(y / CELL)
      for i = ci - r, ci + r do
        for j = cj - r, cj + r do
          for _, it in ipairs(g.cells[i * 100000 + j] or {}) do
            if test(it) then
              local c = it[1]
              local dx = math.max(c[1] - x, 0, x - c[3])
              local dy = math.max(c[2] - y, 0, y - c[4])
              local d = math.sqrt(dx * dx + dy * dy)
              if d < best then best = d end
            end
          end
        end
      end
      return best
    end
    G.grid_nearest = grid_nearest

    -- The map as it stands before the groups: QM.Map's occupied boxes, the trees and rocks.
    local function occupancy(p)
      local g = new_grid()
      local Map = _G.QM.Map
      for _, o in ipairs(Map and Map.occupied and Map.occupied() or {}) do grid_add(g, o[1], o[2], o[3]) end
      for _, t in ipairs(type(p.forest) == "table" and p.forest or {}) do
        if type(t) == "table" and tonumber(t.x) then
          local r = (tonumber(t.radius) or 40) * 0.3
          grid_add(g, { t.x - r, t.y - r, t.x + r, t.y + r }, "tree", t)
        end
      end
      for _, t in ipairs(type(p.rocks) == "table" and p.rocks or {}) do
        if type(t) == "table" and tonumber(t.x) then
          local r = 5 * (tonumber(t.size) or 5)
          grid_add(g, { t.x - r, t.y - r, t.x + r, t.y + r }, "rock", t)
        end
      end
      return g
    end

    -- What each kind of member may not overlap, unless the group's overlap allows it.
    G.BLOCKS = {
      object = { building = true, road = true, object = true, tree = true, rock = true, water = true },
      tree = { building = true, road = true, object = true, tree = true, rock = true, water = true },
      rock = { building = true, road = true, object = true, tree = true, rock = true, water = true },
      decal = { building = true },
      ground = {},
      over = { building = true },
    }
    -- A group name the near-rules know without a group of that name: the map's own pieces.
    G.KINDS = { roads = "road", buildings = "building", objects = "object", trees = "tree", rocks = "rock" }

    -- Members --------------------------------------------------------------------------------
    -- The game's trees: radius and size by type (createTree in mapBuild.lua).
    local function tree_shape(kind, scale)
      local base = kind <= 7 and 4 or 7
      local size = math.max(1, base * scale)
      local r
      if kind <= 2 then r = 65 elseif kind <= 5 then r = 40 elseif kind <= 7 then r = 20 else r = 50 * base / 10 end
      return size, r * scale
    end

    -- layer = "ground" (the ground patches, under everything), "flat" (a decal), "standing" (an
    -- object), "over" (over the soldiers, as a tree's crown, with no shadow, no sight blocked):
    -- the member's kind unless given.
    local LAYERS = { ground = "ground", flat = "decal", standing = "object", over = "over" }
    local function kind_of(m)
      if LAYERS[m.layer] then return LAYERS[m.layer] end
      if m.as == "ground" then return "ground" end
      if m.as == "tree" or m.tree ~= nil then return "tree" end
      if m.rock ~= nil then return "rock" end
      if m.as == "decal" then return "decal" end
      return "object"
    end
    G.kind_of = kind_of

    local function pick(r, members)
      local total = 0
      for _, m in ipairs(members) do total = total + math.max(0, tonumber(m.weight) or 1) end
      if total <= 0 then return nil end
      local roll = r.float() * total
      for _, m in ipairs(members) do
        roll = roll - math.max(0, tonumber(m.weight) or 1)
        if roll < 0 then return m end
      end
      return members[#members]
    end

    -- The image a member draws with: its own (loaded at define), registered under a name.
    local function art(m, like)
      local Map = _G.QM.Map
      if not (m.qmImage and Map and Map.image_name) then return nil end
      return Map.image_name(m.qmImage, m.qmImageKey, like)
    end

    -- A ground picture made from a mod's file: repeated over tile = { width, height } (its own
    -- size unless given), then blend: its edges faded over that many pixels, or "round" (faded
    -- from 70% of the way out to the oval's edge). nil if the file can't be read.
    function G.ground_image(path, tile, blend)
      local D = _G.QM.Data
      local src = D and D.image_data and D.image_data(path)
      if not src then return nil end
      local sw, sh = src:getWidth(), src:getHeight()
      local w = math.max(1, math.floor(tonumber(type(tile) == "table" and tile.width) or sw))
      local h = math.max(1, math.floor(tonumber(type(tile) == "table" and tile.height) or sh))
      local out = love.image.newImageData(w, h)
      for ty = 0, h - 1, sh do
        for tx = 0, w - 1, sw do out:paste(src, tx, ty, 0, 0, math.min(sw, w - tx), math.min(sh, h - ty)) end
      end
      if blend == "round" then
        local cx, cy = (w - 1) / 2, (h - 1) / 2
        out:mapPixel(function(x, y, r, g, b, a)
          local d = math.sqrt(((x - cx) / math.max(cx, 1)) ^ 2 + ((y - cy) / math.max(cy, 1)) ^ 2)
          if d >= 1 then a = 0 elseif d > 0.7 then a = a * (1 - d) / 0.3 end
          return r, g, b, a
        end)
      elseif tonumber(blend) and tonumber(blend) > 0 then
        local f = tonumber(blend)
        out:mapPixel(function(x, y, r, g, b, a)
          local d = math.min(x, y, w - 1 - x, h - 1 - y)
          if d < f then a = a * d / f end
          return r, g, b, a
        end)
      end
      return love.graphics.newImage(out)
    end

    -- looks: a member's other looks, one picked as each piece goes down, by weight among those
    -- that hold: where (QM.Where), snow (the battle's) and factions (either side's, a faction
    -- replacement's id). None holds: its own look.
    function G.look_of(m, r)
      if type(m.looks) ~= "table" or #m.looks == 0 then return m end
      local p = rawget(_G, "player")
      local snowy = type(p) == "table" and p.snowDay == 1
      local fac = type(p) == "table" and type(p.qmFaction) == "table" and p.qmFaction or {}
      local W = _G.QM.Where
      local fit, total = {}, 0
      for _, lk in ipairs(m.looks) do
        local ok = type(lk) == "table"
        if ok and lk.snow ~= nil then ok = (lk.snow == true) == snowy end
        if ok and type(lk.factions) == "table" then
          local any = false
          for _, f in ipairs(lk.factions) do if fac.allied == f or fac.axis == f then any = true end end
          ok = any
        end
        if ok and type(lk.where) == "table" and W and W.check then ok = W.check(lk.where) ~= nil end
        local w = ok and (tonumber(lk.weight) or 1) or 0
        if w > 0 then fit[#fit + 1] = { lk, w } total = total + w end
      end
      if total <= 0 then return m end
      r = r or G.look_r
      local roll = (r and r.float() or love.math.random()) * total
      local lk = fit[#fit][1]
      for _, q in ipairs(fit) do
        roll = roll - q[2]
        if roll < 0 then lk = q[1] break end
      end
      local c = setmetatable({}, { __index = m })
      c.image, c.qmImage, c.qmImageKey = lk.image, lk.qmImage, lk.qmImageKey
      -- A game image's name on an object: as QM.Map.prepare leaves one.
      if c.qmImage == nil and type(lk.image) == "string" and kind_of(m) == "object" then c.qmImage = lk.image end
      if lk.qmDestroyedImage then c.qmDestroyedImage, c.qmDestroyedKey = lk.qmDestroyedImage, lk.qmDestroyedKey end
      return c
    end

    -- A building with no rotation written: its builder turns it with the floors it lays, which are
    -- never at a slant.
    local function builder_turned(m)
      local Map = _G.QM.Map
      return m.rotation == nil and kind_of(m) == "object" and Map ~= nil and (Map.OBJECTS[m.object or "prop"] or {}).list == "buildings"
    end

    -- Put one member down at (x, y): its entry and its list, or nil. rot nil: a building as its
    -- builder turned it.
    local function build_one(p, m, x, y, scale, rot, gname, owner, side)
      m = G.look_of(m)
      local kind = kind_of(m)
      local e, list
      if kind == "tree" then
        local tp = math.max(1, math.min(10, math.floor(tonumber(m.tree) or 3)))
        local size, r = tree_shape(tp, scale)
        e = { type = tp, x = x, y = y, size = size, radius = tonumber(m.radius) and m.radius * scale or r, rotation = math.rad(rot) }
        if m.qmImage then
          -- A tree of the mod's own image: drawn at its own size, its reach 40% of its width.
          e.qmArt = art(m)
          if e.qmArt then
            e.size = 10 * scale
            if not tonumber(m.radius) then e.radius = 0.4 * m.qmImage:getWidth() * scale end
          end
        end
        list = "forest"
      elseif kind == "rock" then
        local n = math.max(1, math.min(5, math.floor(tonumber(m.rock) or 1)))
        e = { name = "rock" .. n, x = x, y = y, size = 5 * scale, rotation = math.rad(rot) }
        if m.qmImage then
          e.qmArt = art(m)
          if e.qmArt then e.size = 10 * scale end
        end
        list = "rocks"
      elseif kind == "ground" then
        -- A ground patch, drawn at its scale under the roads, as the game's are.
        e = { name = type(m.image) == "string" and m.image or "bg1", x = x, y = y, rotation = math.rad(rot), scale = scale }
        if m.qmImage then
          e.name = "bg1"
          e.qmArt = art(m)
        end
        list = "bgPatch"
      elseif kind == "over" then
        -- Over the soldiers: a tree's entry that hides no one (no reach) and casts no shadow; a
        -- blast leaves its destroyed image, or nothing.
        local Map = _G.QM.Map
        e = { type = 1, x = x, y = y, size = 10 * scale, radius = 0, rotation = math.rad(rot), qmNoShadow = true }
        if m.qmImage then e.qmArt = art(m)
        elseif type(m.image) == "string" and Map and Map.image_name then e.qmArt = Map.image_name(m.image) end
        if m.qmDestroyedImage and Map and Map.image_name then
          e.qmDestroyed = Map.image_name(m.qmDestroyedImage, m.qmDestroyedKey)
        elseif Map and Map.blank_name then
          e.qmDestroyed = Map.blank_name()
        end
        if e.qmDestroyed then Map.wrap() end
        list = "forest"
      elseif kind == "decal" then
        local name = type(m.image) == "string" and m.image or "dirt1"
        e = { name = name, x = x, y = y, size = 10 * scale, rotation = math.rad(rot), imunity = 1 }
        if m.qmImage then
          e.name = "dirt1"
          e.qmArt = art(m)
        end
        list = "deco"
      else
        local Map = _G.QM.Map
        if not Map then return nil end
        local opts = { image = m.qmImage, image_key = m.qmImageKey, destroyed = m.qmDestroyedImage,
          -- No side unless the member gives one: an object of no side holds the buff's side's buffs.
          destroyed_key = m.qmDestroyedKey, cover = m.cover, rotation = rot, side = m.side,
          id = "map_group" }
        -- Scale on the object's own size as the game draws it (sandbags 14, most 10).
        local base = tonumber((Map.OBJECTS[m.object or "prop"] or {}).size) or 10
        if scale ~= 1 then opts.size = base * scale end
        if m.size then opts.size = m.size end
        -- A building centred on its floors at the spot, as a map type's own buildings are.
        if (Map.OBJECTS[m.object or "prop"] or {}).list == "buildings" then opts.center = true end
        e = Map.place(m.object or "prop", x, y, opts)
        if not e then return nil end
        list = (Map.OBJECTS[m.object or "prop"] or {}).list or "placeables"
      end
      if kind ~= "object" then
        local l = p[list]
        l[#l + 1] = e
      end
      e.qmMapGroup = gname
      e.qmMapMember = gname .. ":" .. tostring(m.id)
      -- What it sets off when destroyed, and the light it gives at night: kept on the entry, so a
      -- save keeps them.
      if type(m.on_destroyed) == "table" then
        local od = {}
        for k, v in pairs(m.on_destroyed) do od[k] = v end
        if type(od.spawn) == "string" and not od.spawn:find(":", 1, true) then
          od.spawn = gname:match("^(.*):[^:]+$") .. ":" .. od.spawn
        end
        e.qmOnDestroyed = od
        G.watching = true
      end
      -- Keys for what isn't built yet (spawn zones, AI orders, zones): kept on the piece, for
      -- QM.Maps.with(key) and the mods that act on them.
      for _, k in ipairs(G.KEPT) do
        if m[k] ~= nil then
          e.qmKept = e.qmKept or {}
          e.qmKept[k] = m[k]
        end
      end
      if type(m.light) == "table" and tonumber(m.light.size) then
        e.qmLight = tonumber(m.light.size)
        G.watching = true
      end
      if m.id ~= nil and m.named then e.qmId = tostring(owner) .. ":" .. tostring(m.id) end
      if m.side and kind ~= "object" then e.qmSide = m.side end
      return e, list, kind
    end

    -- The box an entry takes, for the occupancy grid.
    local function box_of(e, list, kind)
      if kind == "ground" or kind == "over" then
        local img = e.qmArt and rawget(_G, e.qmArt) or rawget(_G, e.name or "")
        local k = kind == "ground" and (tonumber(e.scale) or 1) or (tonumber(e.size) or 10) / 10
        local w = (img and img.getWidth and img:getWidth() or 100) * k / 2
        local h = (img and img.getHeight and img:getHeight() or 100) * k / 2
        return { e.x - w, e.y - h, e.x + w, e.y + h }
      end
      if kind == "tree" then
        local r = (tonumber(e.radius) or 40) * 0.3
        return { e.x - r, e.y - r, e.x + r, e.y + r }
      end
      if kind == "rock" then
        local r = 5 * (tonumber(e.size) or 5)
        return { e.x - r, e.y - r, e.x + r, e.y + r }
      end
      local Map = _G.QM.Map
      local b = Map and Map.footprint and Map.footprint(e, list)
      if b then return b end
      return { e.x - 10, e.y - 10, e.x + 10, e.y + 10 }
    end

    local function take_back(p, e, list, kind)
      if kind == "object" then
        local Map = _G.QM.Map
        if Map and Map.undo then Map.undo(e) return end
      end
      local l = p[list]
      for i = #l, 1, -1 do if l[i] == e then table.remove(l, i) break end end
    end

    -- Groups in order -------------------------------------------------------------------------
    -- Each group's spec, with its full name and its children's.
    local function collect(t)
      local out = {}
      local function walk(groups, prefix, parent)
        local names = {}
        for name in pairs(type(groups) == "table" and groups or {}) do names[#names + 1] = name end
        table.sort(names)
        for _, name in ipairs(names) do
          local g = groups[name]
          if type(g) == "table" then
            local full = prefix .. ":" .. name
            out[#out + 1] = { spec = g, name = name, full = full, parent = parent }
            walk(g.children, full, out[#out])
          end
        end
      end
      walk(t.groups, t.id, nil)
      return out
    end

    -- The groups a group's own state and its members' name for their rubble: { name, group, member,
    -- radius } each, member by its id (nil: the group's, for every member with none of its own).
    local function rubble_sources(g)
      local out = {}
      local function add(state, member)
        local rb = type(state) == "table" and type(state.rubble) == "table" and state.rubble or nil
        if rb and type(rb.group) == "string" then
          out[#out + 1] = { name = rb.group, group = g.full, member = member, radius = tonumber(rb.radius) }
        end
      end
      for i, m in ipairs(type(g.spec.members) == "table" and g.spec.members or {}) do
        if type(m) == "table" then add(m.state, tostring(m.id or i)) end
      end
      add(g.spec.state, nil)
      return out
    end

    -- Top-level groups by priority (higher first), a group a near-rule names before the group
    -- naming it, ties by name; each group's children after it, depth first.
    function G.order(t)
      local all = collect(t)
      local top, by_name = {}, {}
      for _, g in ipairs(all) do
        if not g.parent then top[#top + 1] = g end
        by_name[g.name] = by_name[g.name] or g
        by_name[g.full] = g
      end
      -- Spans first (90), shelling last (10), the rest between (50).
      local function prio(s) return tonumber(s.priority) or (s.span and 90 or (type(s.shelling) == "table" and 10 or 50)) end
      table.sort(top, function(a, b)
        local pa, pb = prio(a.spec), prio(b.spec)
        if pa ~= pb then return pa > pb end
        return a.name < b.name
      end)
      local out, done, visiting = {}, {}, {}
      local function add(g)
        if done[g] then return end
        if visiting[g] then warn(t.id .. ": groups " .. g.name .. " and another name each other in near; the order is by priority") return end
        visiting[g] = true
        for _, n in ipairs(type(g.spec.near) == "table" and g.spec.near or {}) do
          local other = type(n) == "table" and by_name[n.group]
          if other and other ~= g and not other.parent then add(other) end
        end
        local al = type(g.spec.along) == "table" and by_name[g.spec.along.group]
        if al and al ~= g and not al.parent then add(al) end
        local ar = type(g.spec.line) == "table" and by_name[g.spec.line.around]
        if ar and ar ~= g and not ar.parent then add(ar) end
        for _, o in ipairs(all) do
          for _, src in ipairs(rubble_sources(o)) do
            local top_o = o
            while top_o.parent do top_o = top_o.parent end
            if src.name == g.name and top_o ~= g then add(top_o) end
          end
        end
        for _, k in ipairs({ "span_start", "span_end" }) do
          local v = g.spec[k]
          local other = type(v) == "string" and by_name[v]
          if other and other ~= g and not other.parent then add(other) end
        end
        visiting[g] = nil
        done[g] = true
        out[#out + 1] = g
        local kids = {}
        for _, c in ipairs(all) do if c.parent == g then kids[#kids + 1] = c end end
        for _, c in ipairs(kids) do add(c) end
      end
      for _, g in ipairs(top) do add(g) end
      return out, by_name
    end

    -- Poisson-disc points (Bridson) over a box: no two closer than lo, new ones lo..hi from one.
    function G.poisson(r, x0, y0, x1, y1, lo, hi, most)
      lo = math.max(4, lo)
      hi = math.max(lo * 1.01, hi)
      local cell = lo / math.sqrt(2)
      local grid, pts, active = {}, {}, {}
      local function key(x, y) return math.floor((x - x0) / cell) * 100000 + math.floor((y - y0) / cell) end
      local function ok(x, y)
        if x < x0 or x > x1 or y < y0 or y > y1 then return false end
        local ci, cj = math.floor((x - x0) / cell), math.floor((y - y0) / cell)
        for i = ci - 2, ci + 2 do
          for j = cj - 2, cj + 2 do
            local q = grid[i * 100000 + j]
            if q and (q[1] - x) ^ 2 + (q[2] - y) ^ 2 < lo * lo then return false end
          end
        end
        return true
      end
      local function add(x, y)
        local q = { x, y }
        pts[#pts + 1] = q
        active[#active + 1] = q
        grid[key(x, y)] = q
      end
      add(r.range(x0, x1), r.range(y0, y1))
      while #active > 0 and #pts < most do
        local i = r.int(#active)
        local q = active[i]
        local found = false
        for _ = 1, 30 do
          local a = r.float() * 2 * math.pi
          local d = r.range(lo, hi)
          local x, y = q[1] + math.cos(a) * d, q[2] + math.sin(a) * d
          if ok(x, y) then add(x, y) found = true break end
        end
        if not found then table.remove(active, i) end
      end
      return pts
    end

    -- How likely a spot is for a group, 0 when a hard rule rules it out.
    local function density(spec, ctx, x, y)
      local H, L = ctx.size.height, ctx.size.length
      local f = 1
      local fo = spec.falloff
      -- Across the height: 1 at an edge, 0 in the middle (and the reverse).
      local t = falloff(math.min(y, H - y) / (H / 2), fo)
      if spec.edge_weight then f = f * factor(spec.edge_weight, 1 - t) end
      if spec.centre_weight then f = f * factor(spec.centre_weight, t) end
      -- Along the length.
      local u = math.max(0, math.min(1, x / L))
      if spec.start_weight then f = f * factor(spec.start_weight, falloff(1 - 2 * u, fo)) end
      if spec.end_weight then f = f * factor(spec.end_weight, falloff(2 * u - 1, fo)) end
      if spec.middle_weight then f = f * factor(spec.middle_weight, falloff(1 - math.abs(2 * u - 1), fo)) end
      if ctx.noise then
        local n = ctx.noise(x, y)
        local th = tonumber(spec.noise.threshold) or 0
        if n < th then return 0 end
        f = f * factor(tonumber(spec.noise.weight) or 10, (n - th) / math.max(0.001, 1 - th))
      end
      if ctx.mask then
        local mk = ctx.mask
        local u = (x - mk.x0) / math.max(1, mk.x1 - mk.x0)
        local v = (y - mk.y0) / math.max(1, mk.y1 - mk.y0)
        local s = mk.m(u, v)
        if s <= 0 then return 0 end
        f = f * s
      end
      if ctx.clumps then
        local best = math.huge
        for _, c in ipairs(ctx.clumps) do
          local d = math.sqrt((c[1] - x) ^ 2 + (c[2] - y) ^ 2)
          if d < best then best = d end
        end
        local cr = ctx.clump_radius
        if best > cr then return 0 end
        f = f * (1 - falloff(best / cr, fo) * 0.9)
      end
      for _, n in ipairs(ctx.near) do
        local d = n.distance(x, y)
        local w, range = n.weight, n.range
        if w >= 10 and d > range then return 0 end
        if w <= -10 and d <= range then return 0 end
        local s = d <= range and 1 or (d < 2 * range and (2 * range - d) / range or 0)
        f = f * factor(w, s)
      end
      return f
    end
    G.density = density

    -- Hard limits on a spot: the area, edge and end distances, the start kept clear.
    local function within(spec, ctx, x, y)
      local H, L = ctx.size.height, ctx.size.length
      local a = type(spec.area) == "table" and spec.area or {}
      if x < (tonumber(a.from) or 0) or x > (tonumber(a.to) or L) then return false end
      if y < (tonumber(a.top) or 0) or y > (tonumber(a.bottom) or H) then return false end
      local ed = type(spec.edge_distance) == "table" and spec.edge_distance or {}
      local de = math.min(y, H - y)
      if de < (tonumber(ed.min) or 0) or (ed.max and de > tonumber(ed.max)) then return false end
      local nd = type(spec.end_distance) == "table" and spec.end_distance or {}
      local dn = math.min(x, L - x)
      if dn < (tonumber(nd.min) or 0) or (nd.max and dn > tonumber(nd.max)) then return false end
      if x < ctx.clear then return false end
      if ctx.shape and not ctx.shape(x, y) then return false end
      return true
    end

    -- A group's near-rules as distance functions over what is already down.
    local function near_rules(spec, ctx, by_name)
      local out = {}
      for _, n in ipairs(type(spec.near) == "table" and spec.near or {}) do
        if type(n) == "table" and type(n.group) == "string" then
          local range = math.max(1, tonumber(n.range) or 150)
          local kind = G.KINDS[n.group]
          local other = by_name[n.group]
          local test
          if other then
            local full = other.full
            test = function(it) return type(it[3]) == "table" and it[3].qmMapGroup == full end
          elseif kind then
            test = function(it) return it[2] == kind end
          else
            warn(ctx.full .. ": near names " .. n.group .. ", no group of this map type nor roads, buildings, objects, trees or rocks")
          end
          if test then
            out[#out + 1] = { weight = math.max(-10, math.min(10, tonumber(n.weight) or 0)), range = range,
              distance = function(x, y) return grid_nearest(ctx.grid, x, y, test, 2 * range) end }
          end
        end
      end
      return out
    end

    local function face_toward(ctx, by_name, spec, x, y)
      local f = type(spec.rotation) == "table" and spec.rotation.face
      local other = f and by_name[f]
      local full = other and other.full
      local kind = not other and f and G.KINDS[f]
      if not (full or kind) then return nil end
      local best, bx, by = math.huge, nil, nil
      local ci, cj = math.floor(x / CELL), math.floor(y / CELL)
      for i = ci - 4, ci + 4 do
        for j = cj - 4, cj + 4 do
          for _, it in ipairs(ctx.grid.cells[i * 100000 + j] or {}) do
            if (full and type(it[3]) == "table" and it[3].qmMapGroup == full) or (kind and it[2] == kind) then
              local c = it[1]
              local mx, my = (c[1] + c[3]) / 2, (c[2] + c[4]) / 2
              local d = (mx - x) ^ 2 + (my - y) ^ 2
              if d < best then best, bx, by = d, mx, my end
            end
          end
        end
      end
      if not bx then return nil end
      -- The game turns things to face a spot at atan2 + 90 degrees.
      return math.deg((math.atan2 or math.atan)(by - y, bx - x)) + 90
    end

    -- How many a group wants: count, density per 1000 of length, or nil (all it can).
    local function wanted(spec, ctx)
      if tonumber(spec.count) then return math.max(0, math.floor(spec.count)) end
      -- density is per 1000 pixels of length of a 720-high strip: a taller map holds more.
      if tonumber(spec.density) then return math.max(0, math.floor(spec.density * ctx.size.length / 1000 * (ctx.size.height / 720))) end
      return nil
    end

    local function allowed(m)
      if m.where == nil then return true end
      local W = _G.QM.Where
      return not (W and W.check) or W.check(m.where) ~= nil
    end

    local SHELL_HOLE = { id = "crater", as = "decal", image = "crater", named = false }
    local HILL_GROUND = { id = "hill", layer = "ground", image = "bg2", named = false }
    local function members_of(spec)
      local out = {}
      for _, m in ipairs(type(spec.members) == "table" and spec.members or {}) do
        if type(m) == "table" and allowed(m) then out[#out + 1] = m end
      end
      -- A shelling group's holes: the game's crater unless it gives its own; a hill's ground: a
      -- patch of the game's.
      if #out == 0 and type(spec.shelling) == "table" and spec.members == nil then out[1] = SHELL_HOLE end
      if #out == 0 and type(spec.hill) == "table" and spec.members == nil then out[1] = HILL_GROUND end
      return out
    end

    -- The image a member is drawn with, for a piece's length: its own, a game image's, or its
    -- object's.
    local function image_of(m)
      -- QM.Map.prepare leaves a game image's name in qmImage as it is: looked up below.
      if m.qmImage and type(m.qmImage) ~= "string" then return m.qmImage end
      local name = type(m.qmImage) == "string" and m.qmImage or (type(m.image) == "string" and m.image or nil)
      if not name and m.object then
        local def = (_G.QM.Map and _G.QM.Map.OBJECTS or {})[m.object] or {}
        name = def.image or (def.images and def.images[1])
      end
      local img = name and rawget(_G, name)
      if type(img) == "userdata" or (type(img) == "table" and img.getHeight) then return img end
      return nil
    end
    G.image_of = image_of

    -- Where n pieces of length len go along 0..total: their middles and a scale for each, by
    -- span_from, span_bounds and span_fit.
    function G.span_pieces(total, len, from, bounds, fit)
      len = math.max(1, len)
      local n = math.max(1, math.ceil(total / len - 1e-9))
      local out = {}
      if bounds == "overflow" then
        local start = (from == "end" or from == "bottom") and (total - n * len) or (from == "centre" and (total - n * len) / 2 or 0)
        for i = 1, n do out[i] = { start + (i - 0.5) * len, 1 } end
        return out
      end
      if fit == "scale" then
        local k = total / (n * len)
        for i = 1, n do out[i] = { (i - 0.5) * len * k, k } end
        return out
      end
      -- edges: whole pieces from the start side; the end piece, at full size (the game scales
      -- both ways at once), moved back to end at the edge over its neighbour.
      local whole = math.floor(total / len + 1e-9)
      local rest = total - whole * len
      if rest <= 1 then
        for i = 1, whole do out[i] = { (i - 0.5) * len, 1 } end
        return out
      end
      if from == "end" or from == "bottom" then
        out[1] = { len / 2, 1 }
        for i = 1, whole do out[#out + 1] = { rest + (i - 0.5) * len, 1 } end
      elseif from == "centre" and whole > 0 then
        out[1] = { len / 2, 1 }
        for i = 1, whole do out[#out + 1] = { rest / 2 + (i - 0.5) * len, 1 } end
        out[#out + 1] = { total - len / 2, 1 }
      else
        for i = 1, whole do out[i] = { (i - 0.5) * len, 1 } end
        out[#out + 1] = { total - len / 2, 1 }
      end
      return out
    end

    -- A prefab: its pieces at their offsets from (x, y), turned together; all of it fits, or
    -- none of it goes down.
    function G.place_prefab(p, spec, g, ctx, m, x, y, skip, r, slo, savg, shi, pad, placed, mine, lo)
      local scale = r.tri(slo, savg, shi)
      local turn
      if type(spec.rotation) == "number" then turn = spec.rotation
      elseif spec.rotation == nil or spec.rotation == "random" then turn = r.float() * 360
      else turn = 0 end
      if tonumber(m.rotation) then turn = tonumber(m.rotation) end
      if tonumber(spec.rotation_jitter) then turn = turn + r.range(-spec.rotation_jitter, spec.rotation_jitter) end
      local c, s = math.cos(math.rad(turn)), math.sin(math.rad(turn))
      local H = ctx.size.height
      local made = {}
      local function undo_all()
        for i = #made, 1, -1 do take_back(p, made[i].e, made[i].list, made[i].kind) end
      end
      for _, piece in ipairs(m.prefab) do
        if type(piece) == "table" then
          local dx, dy = (tonumber(piece.dx) or 0) * scale, (tonumber(piece.dy) or 0) * scale
          local px, py = x + dx * c - dy * s, y + dx * s + dy * c
          piece.id = piece.id or m.id
          piece.named = m.named
          local kind = kind_of(piece)
          local e, list = build_one(p, piece, px, py, scale, turn + (tonumber(piece.rotation) or 0), g.full, ctx.owner, ctx.side)
          if not e then undo_all() return nil end
          e.qmMapMember = g.full .. ":" .. tostring(m.id)
          local b = box_of(e, list, kind)
          local blocks = {}
          for k, v in pairs(G.BLOCKS[kind]) do blocks[k] = v end
          if spec.overlap == true then blocks = {}
          elseif type(spec.overlap) == "table" then for _, k in ipairs(spec.overlap) do blocks[k] = nil end end
          local fits = kind == "decal" or (b[2] >= 0 and b[4] <= H)
          if fits and next(blocks) ~= nil then fits = grid_clear(ctx.grid, b, blocks, pad, skip) end
          made[#made + 1] = { e = e, list = list, kind = kind, box = b }
          if not fits then undo_all() return nil end
        end
      end
      if #made == 0 then return nil end
      local box = { math.huge, math.huge, -math.huge, -math.huge }
      for _, it in ipairs(made) do
        grid_add(ctx.grid, it.box, it.kind, it.e)
        box[1], box[2] = math.min(box[1], it.box[1]), math.min(box[2], it.box[2])
        box[3], box[4] = math.max(box[3], it.box[3]), math.max(box[4], it.box[4])
      end
      G.mark(p, spec, g.full, x, y, box)
      local rec = { e = made[1].e, list = made[1].list, kind = made[1].kind, member_id = m.id, box = box, pieces = made }
      placed[#placed + 1] = rec
      local k = math.floor(x / lo) * 100000 + math.floor(y / lo)
      mine[k] = mine[k] or {}
      table.insert(mine[k], { x, y })
      return rec
    end

    -- An area on the map's list, and with obstacle on QM.Obstacles too.
    function G.add_area(p, a, how)
      p.qmAreas = p.qmAreas or {}
      p.qmAreas[#p.qmAreas + 1] = a
      if type(how.effects) == "table" then a.effects = how.effects end
      if how.obstacle ~= true then return end
      a.obstacle, a.margin = true, tonumber(how.margin) or 0
      local O = _G.QM.Obstacles
      if O and O.add then
        local spec = { tag = a.kind, margin = a.margin, group = a.group }
        if a.r then spec.x, spec.y, spec.r = a.x, a.y, a.r else spec.box = a.box end
        O.add(spec, "map")
      end
    end

    -- A group's mark: an area round one of its pieces (a circle of radius, else the box).
    function G.mark(p, spec, group, x, y, box)
      local mk = spec.mark
      if type(mk) ~= "table" then return end
      local r = tonumber(mk.radius)
      local a = { kind = tostring(mk.kind or "impassable"), x = x, y = y, group = group }
      if r then a.r = r else a.box = { box[1], box[2], box[3], box[4] } end
      G.add_area(p, a, mk)
    end

    -- The areas drawn on the map type (areas): a box by its sides, or a circle.
    function G.place_areas(p, t, ctx)
      local full = tostring(t.id) .. ":areas"
      for i, d in ipairs(t.areas) do
        if type(d) == "table" and (d.where == nil or allowed(d)) then
          local c = tonumber(d.chance)
          if not c or G.dice(ctx.seed, full .. ":" .. tostring(d.name or i)).float() * 100 < c then
            local a = { kind = tostring(d.kind or "area"), group = full, name = d.name, index = i }
            if tonumber(d.radius) then a.x, a.y, a.r = tonumber(d.x) or 0, tonumber(d.y) or 0, tonumber(d.radius)
            else
              a.box = { tonumber(d.from) or 0, tonumber(d.top) or 0, tonumber(d.to) or ctx.size.length, tonumber(d.bottom) or ctx.size.height }
              a.x, a.y = (a.box[1] + a.box[3]) / 2, (a.box[2] + a.box[4]) / 2
            end
            for _, k in ipairs(G.KEPT) do a[k] = d[k] end
            G.add_area(p, a, d)
          end
        end
      end
    end

    -- One group placed: its spots weighed and thinned (a child's: round each parent), then each
    -- member put down where it fits.
    -- chance: whether the group is on this map at all; vacant: each of its places left empty.
    -- Each on dice of its own, drawn only when the key is set, so no other group's moves.
    local function on_map(spec, ctx, full)
      local c = tonumber(spec.chance)
      if not c or c >= 100 then return true end
      return G.dice(ctx.seed, full .. ":chance").float() * 100 < c
    end
    G.on_map = on_map
    local function vacancy(spec, ctx, full, rep)
      local v = tonumber(spec.vacant)
      if not v or v <= 0 then return nil end
      local vr = G.dice(ctx.seed, full .. ":vacant")
      return function()
        if vr.float() * 100 < v then
          rep.vacant = (rep.vacant or 0) + 1
          return true
        end
        return false
      end
    end
    G.vacancy = vacancy

    local function place_group(g, ctx, by_name, p)
      local spec = g.spec
      local clock = os.clock()
      local rep = { group = g.full, wanted = 0, placed = 0, ms = 0 }
      ctx.report[#ctx.report + 1] = rep
      -- Hand placements this group fills are among its pieces already (its children go round
      -- them, its rooftops on them); they don't count toward what its own rules put down.
      local placed = ctx.placed[g.full] or {}
      ctx.placed[g.full] = placed
      rep.slots = #placed
      if spec.where ~= nil and not allowed(spec) then rep.skipped = "where" return placed end
      if not on_map(spec, ctx, g.full) then rep.skipped = "chance" return placed end
      local empty = vacancy(spec, ctx, g.full, rep)
      local members = members_of(spec)
      -- A road or river span may have none: the game's image is its piece.
      if #members == 0 and not (spec.span and (spec.road or spec.river == true)) then return placed end
      local r = G.random(G.seed_of(ctx.seed, g.full))
      local gctx = { size = ctx.size, grid = ctx.grid, full = g.full, clear = ctx.clear, empty = empty }
      if spec.keep_start_clear ~= nil then gctx.clear = tonumber(spec.keep_start_clear) or 0 end
      if g.parent then gctx.clear = 0 end
      gctx.near = near_rules(spec, gctx, by_name)
      if type(spec.noise) == "table" then gctx.noise = noise_fn(G.seed_of(ctx.seed, g.full .. ":noise"), spec.noise.size) end
      local L, H = ctx.size.length, ctx.size.height
      local a = type(spec.area) == "table" and spec.area or {}
      local x0, x1 = math.max(tonumber(a.from) or 0, gctx.clear), math.min(tonumber(a.to) or L, L)
      local y0, y1 = math.max(tonumber(a.top) or 0, 0), math.min(tonumber(a.bottom) or H, H)
      if type(spec.clumps) == "table" then
        gctx.clumps, gctx.clump_radius = {}, math.max(1, tonumber(spec.clumps.radius) or 200)
        for _ = 1, math.max(1, math.floor(tonumber(spec.clumps.count) or 3)) do
          gctx.clumps[#gctx.clumps + 1] = { r.range(x0, math.max(x0, x1)), r.range(y0, math.max(y0, y1)) }
        end
      end
      -- A painted mask over the area: its brightness is density.
      if type(spec.mask_file) == "string" then
        local m = G.mask(spec.mask_file)
        if m then gctx.mask = { m = m, x0 = x0, y0 = y0, x1 = x1, y1 = y1 } end
      end
      -- A shape it is held to, as the area holds it.
      if type(spec.shape) == "table" then gctx.shape = G.shape_test(spec.shape, ctx, r) end
      local lo = span(spec.spacing, 40, 120)
      local slo, savg, shi = span(spec.scale, 1, 1)
      if type(spec.scale) == "number" then slo, savg, shi = spec.scale, spec.scale, spec.scale end
      if spec.scale == nil then slo, savg, shi = 1, 1, 1 end
      local pad = tonumber(spec.pad) or 6
      local mine = {}

      -- m at (x, y), clear of what it may not meet (skip: a parent it may stand on).
      local function try_place(m, x, y, skip)
        if type(m.prefab) == "table" then return G.place_prefab(p, spec, g, ctx, m, x, y, skip, r, slo, savg, shi, pad, placed, mine, lo) end
        local kind = kind_of(m)
        local scale = r.tri(slo, savg, shi)
        local rot
        local fr = type(spec.rotation) == "table" and face_toward(gctx, by_name, spec, x, y)
        if fr then rot = fr
        elseif type(spec.rotation) == "number" then rot = spec.rotation
        elseif spec.rotation == nil or spec.rotation == "random" then rot = r.float() * 360
        else rot = 0 end
        if tonumber(m.rotation) then rot = tonumber(m.rotation) end
        if tonumber(spec.rotation_jitter) then rot = rot + r.range(-spec.rotation_jitter, spec.rotation_jitter) end
        if spec.rotation == nil and builder_turned(m) then rot = nil end
        local blocks = {}
        for k, v in pairs(G.BLOCKS[kind]) do blocks[k] = v end
        if spec.overlap == true then blocks = {}
        elseif type(spec.overlap) == "table" then for _, k in ipairs(spec.overlap) do blocks[k] = nil end end
        -- An object is built through the game's builder: its likely box is checked first, so a
        -- spot that can't take it costs no build and take-back.
        if kind == "object" and next(blocks) ~= nil then
          local img = image_of(m)
          if img then
            local base = tonumber(((_G.QM.Map or {}).OBJECTS or {})[m.object or "prop"] and _G.QM.Map.OBJECTS[m.object or "prop"].size) or 10
            local k = (tonumber(m.size) or base * scale) / 10
            local half = 0.5 * math.min(img:getWidth(), img:getHeight()) * k
            if not grid_clear(ctx.grid, { x - half, y - half, x + half, y + half }, blocks, pad, skip) then return nil end
          end
        end
        local e, list = build_one(p, m, x, y, scale, rot, g.full, ctx.owner, ctx.side)
        if not e then return nil end
        local b = box_of(e, list, kind)
        local fits = kind == "decal" or (b[2] >= 0 and b[4] <= H)
        if fits and next(blocks) ~= nil then fits = grid_clear(ctx.grid, b, blocks, pad, skip) end
        if not fits then take_back(p, e, list, kind) return nil end
        grid_add(ctx.grid, b, kind, e)
        local rec = { e = e, list = list, kind = kind, member_id = m.id, box = b }
        G.mark(p, spec, g.full, e.x, e.y, b)
        placed[#placed + 1] = rec
        local k = math.floor(x / lo) * 100000 + math.floor(y / lo)
        mine[k] = mine[k] or {}
        table.insert(mine[k], { x, y })
        return rec
      end
      -- No member of the group closer than lo: the cells round the spot.
      local function spaced(x, y)
        local ci, cj = math.floor(x / lo), math.floor(y / lo)
        for i = ci - 1, ci + 1 do
          for j = cj - 1, cj + 1 do
            for _, o in ipairs(mine[i * 100000 + j] or {}) do
              if (o[1] - x) ^ 2 + (o[2] - y) ^ 2 < lo * lo then return false end
            end
          end
        end
        return true
      end

      if spec.span == "across" or spec.span == "along" then
        G.place_span(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      elseif type(spec.along) == "table" then
        G.place_along(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      elseif type(spec.line) == "table" then
        G.place_line(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      elseif g.parent or (ctx.rubble_of and ctx.rubble_of[g.name]) then
        -- Children: per_parent of them round each parent member, a few tries each. A group
        -- another names for its rubble: round each of that group's members it left destroyed.
        local pd = type(spec.parent_distance) == "table" and spec.parent_distance or {}
        local dlo, dhi = tonumber(pd.min) or 0, tonumber(pd.max) or 80
        local parents, reach = g.parent and ctx.placed[g.parent.full] or {}, {}
        for _, src in ipairs(not g.parent and ctx.rubble_of[g.name] or {}) do
          for _, rec in ipairs(ctx.destroyed[src.group] or {}) do
            local id = tostring(not rec.slot and rec.fixed or rec.member_id)
            if src.member == id or (src.member == nil and not ctx.own_rubble[src.group .. ":" .. id]) then
              parents[#parents + 1] = rec
              reach[rec] = src.radius
            end
          end
        end
        local cw = { edge = 0, rules = 0, spacing = 0, room = 0 }
          for _, par in ipairs(parents) do
          if os.clock() - ctx.start > ctx.budget then rep.out_of_time = true break end
          -- This parent's own rules (by_parent, by its member's id) over the group's.
          local bp = type(spec.by_parent) == "table" and spec.by_parent[tostring(par.member_id)] or nil
          local rs = type(bp) == "table" and setmetatable(bp, { __index = spec }) or spec
          local fit = {}
          for _, m in ipairs(members) do
            local ok = type(m.parents) ~= "table"
            for _, id in ipairs(type(m.parents) == "table" and m.parents or {}) do
              if tostring(id) == tostring(par.member_id) then ok = true end
            end
            local only = type(bp) == "table" and rawget(bp, "members") or nil
            if type(only) == "table" then
              ok = false
              for _, id in ipairs(only) do if tostring(id) == tostring(m.id) then ok = true end end
            end
            if ok then fit[#fit + 1] = m end
          end
          local n
          if type(rs.per_parent) == "table" then
            local pa, pb = tonumber(rs.per_parent.min) or 1, tonumber(rs.per_parent.max) or 1
            n = math.floor(r.range(pa, pb + 0.999))
          else
            n = math.floor(tonumber(rs.per_parent) or 1)
          end
          local pat = type(bp) == "table" and rawget(bp, "pattern") or nil
          if type(pat) == "string" then n = math.floor(tonumber(rawget(bp, "pattern_count")) or n) end
          local bpd = type(rs.parent_distance) == "table" and rs.parent_distance or {}
          local plo, phi = tonumber(bpd.min) or dlo, tonumber(bpd.max) or reach[par] or dhi
          -- A pattern round the parent: its spots in turn (ring: evenly round pattern_radius;
          -- cluster: close in, within a third of it; scatter: anywhere within it; line: across it
          -- through the parent, evenly).
          local spots
          if type(pat) == "string" then
            spots = {}
            local pr = tonumber(rawget(bp, "pattern_radius")) or phi
            local turn0 = r.float() * 2 * math.pi
            for k = 1, n do
              local ang, d
              if pat == "ring" then ang, d = turn0 + (k - 1) / n * 2 * math.pi, pr
              elseif pat == "cluster" then ang, d = r.float() * 2 * math.pi, r.range(0, pr / 3)
              elseif pat == "line" then ang, d = turn0, (n > 1) and (-pr + 2 * pr * (k - 1) / (n - 1)) or 0
              else ang, d = r.float() * 2 * math.pi, r.range(0, pr) end
              spots[k] = { par.e.x + math.cos(ang) * d, par.e.y + math.sin(ang) * d }
            end
          end
          if empty then
            local kept = 0
            for _ = 1, n do if not empty() then kept = kept + 1 end end
            n = kept
          end
          rep.wanted = rep.wanted + (#fit > 0 and n or 0)
          for k = 1, (#fit > 0 and n or 0) do
            local done = false
            for _ = 1, (rs.on_parent or spots) and 1 or 8 do
              local x, y = par.e.x, par.e.y
              if spots then x, y = spots[k][1], spots[k][2]
              elseif not rs.on_parent then
                local ang, d = r.float() * 2 * math.pi, r.range(plo, phi)
                x, y = x + math.cos(ang) * d, y + math.sin(ang) * d
              end
              if not within(spec, gctx, x, y) then cw.edge = cw.edge + 1
              elseif density(spec, gctx, x, y) <= 0 then cw.rules = cw.rules + 1
              elseif not (rs.on_parent or spots or spaced(x, y)) then cw.spacing = cw.spacing + 1
              elseif try_place(pick(r, fit), x, y, par.e) then done = true break
              else cw.room = cw.room + 1 end
            end
            if not done then rep.short = (rep.short or 0) + 1 end
          end
        end
        if (rep.short or 0) > 0 then
          local top, n = "room", -1
          for _, k in ipairs({ "edge", "rules", "spacing", "room" }) do if cw[k] > n then top, n = k, cw[k] end end
          rep.why = top
        end
      else
        local _, _, hi = span(spec.spacing, 40, 120)
        local want = wanted(spec, ctx)
        -- With a count, spots are sampled finer than the spacing (hard rules may leave little
        -- room) and the spacing is kept as members go down; without one, the spacing is the
        -- sampling, which fills the area.
        local clo, chi = lo, hi
        if want then
          -- At least about 3000 spots over the area, so narrow room left by hard rules is found.
          clo = math.max(8, math.min(lo / 2, math.sqrt((x1 - x0) * (y1 - y0) / 3000)))
          chi = clo * 1.6
        end
        local pts
        if want == 0 then pts = {}
        elseif type(spec.pattern) == "table" then
          pts = G.pattern_points(spec.pattern, r, x0, y0, x1, y1)
        else
          pts = (x1 > x0 and y1 > y0) and G.poisson(r, x0, y0, x1, y1, clo, chi, 20000) or {}
        end
        -- Weigh each spot; keep each by its share of the best.
        local weighed, best = {}, 0
        local why = { edge = 0, rules = 0, spacing = 0, room = 0 }
        for _, q in ipairs(pts) do
          if within(spec, gctx, q[1], q[2]) then
            local f = density(spec, gctx, q[1], q[2])
            if f > 0 then
              weighed[#weighed + 1] = { q[1], q[2], f }
              if f > best then best = f end
            else why.rules = why.rules + 1 end
          else why.edge = why.edge + 1 end
        end
        local keep, rest = {}, {}
        for _, q in ipairs(weighed) do
          if r.float() * best <= q[3] then keep[#keep + 1] = q else rest[#rest + 1] = q end
        end
        -- Random order, so a count takes from all over; then the thinned-out spots, likeliest
        -- first, should a count need more.
        for i = #keep, 2, -1 do
          local j = r.int(i)
          keep[i], keep[j] = keep[j], keep[i]
        end
        if want and #keep < want then
          table.sort(rest, function(u, v) return u[3] > v[3] end)
          for _, q in ipairs(rest) do keep[#keep + 1] = q end
        end
        rep.wanted = want or #keep
        -- With a count, each of its places rolls once for being left empty, before any is
        -- tried (a spot that can't take a piece is no place); with none, each spot rolls.
        local left_empty = 0
        if want and empty then
          for _ = 1, want do if empty() then left_empty = left_empty + 1 end end
        end
        for _, q in ipairs(keep) do
          if want and (#placed - rep.slots) + left_empty >= want then break end
          if os.clock() - ctx.start > ctx.budget then rep.out_of_time = true break end
          if not want and empty and empty() then
            left_empty = left_empty + 1
          elseif not want or spaced(q[1], q[2]) then
            if not try_place(pick(r, members), q[1], q[2], nil) then why.room = why.room + 1 end
          else why.spacing = why.spacing + 1 end
        end
        if want and (#placed - rep.slots) + left_empty < want then
          rep.short = want - (#placed - rep.slots) - left_empty
          -- Why: too few spots left by the edges and area, or by its rules; else most tries
          -- were too near its others, or had no room for the piece.
          if #weighed < want then rep.why = why.rules > why.edge and "rules" or "edge"
          else rep.why = why.spacing > why.room and "spacing" or "room" end
        end
      end
      -- Hills: high ground on each, slopes that slow those walking up.
      if type(spec.hill) == "table" then G.hills(p, g, spec, placed) end
      -- Shelling: round each hole, what stands destroyed or scorched by chance.
      if type(spec.shelling) == "table" then G.shell(p, g, spec, ctx, r, placed) end
      -- States: members put down as a blast left them, or burnt.
      G.apply_states(p, g, spec, ctx, r, placed, members)
      -- A span counts its lines (place_span set it), not their pieces.
      if not spec.span and not spec.line then rep.placed = (#placed - rep.slots) end
      rep.ms = math.floor((os.clock() - clock) * 1000 + 0.5)
      -- Its buffs: held by every object it put down.
      local B = _G.QM.Buffs
      for _, name in ipairs(type(spec.buffs) == "table" and spec.buffs or {}) do
        if B and B.held_by_group then B.held_by_group(name, g.full) end
      end
      -- A member's own buffs: held by that member's pieces only.
      for _, m in ipairs(members) do
        for _, name in ipairs(type(m.buffs) == "table" and m.buffs or {}) do
          if B and B.held_by_group then B.held_by_group(name, g.full .. ":" .. tostring(m.id)) end
        end
      end
      return placed
    end

    local atan2 = math.atan2 or math.atan
    -- A line's points { run, off } from run 0 to total at off c: straight, or wandering by curve
    -- (0 to 10) in steps of step, pulled back toward c and kept within lo..hi.
    function G.path_points(r, total, c, curve, lo, hi, step)
      if not curve or curve <= 0 then return { { 0, c }, { total, c } } end
      step = math.max(40, step)
      if hi < lo then lo, hi = c, c end
      local pts = { { 0, c } }
      local run, off, h = 0, c, 0
      local most = math.rad(8 + curve * 3.5)
      local turn = math.rad(curve * 2)
      -- The most it turns at one bend: pieces laid along it meet with little showing.
      local bend = math.rad(2 + curve * 0.8)
      -- Back toward c: 0.15 degrees a pixel off it, so the random turns (curve * 2 at most)
      -- hold it within about curve * 12.
      local pull = 0.15
      while run < total do
        local was = h
        h = h * 0.9 + r.range(-1, 1) * turn - math.rad((off - c) * pull)
        if h > was + bend then h = was + bend elseif h < was - bend then h = was - bend end
        if h > most then h = most elseif h < -most then h = -most end
        local nr, no = run + step * math.cos(h), off + step * math.sin(h)
        if no < lo or no > hi then no = math.max(lo, math.min(hi, no)) h = -h * 0.5 end
        if nr >= total then
          pts[#pts + 1] = { total, off + (total - run) / (nr - run) * (no - off) }
          break
        end
        run, off = nr, no
        pts[#pts + 1] = { run, off }
      end
      return pts
    end

    -- Points { x, y, run } kept between runs a and b, the ends found on the line.
    function G.cut_path(pts, a, b)
      local out = {}
      local function at(i, v)
        local p0, p1 = pts[i], pts[i + 1]
        local t = (p1[3] == p0[3]) and 0 or (v - p0[3]) / (p1[3] - p0[3])
        return { p0[1] + t * (p1[1] - p0[1]), p0[2] + t * (p1[2] - p0[2]), v }
      end
      for i = 1, #pts - 1 do
        local r0, r1 = pts[i][3], pts[i + 1][3]
        if #out == 0 and a >= r0 and a <= r1 then out[1] = at(i, a) end
        if #out > 0 then
          if b <= r1 then out[#out + 1] = at(i, b) break end
          if r1 > a then out[#out + 1] = pts[i + 1] end
        end
      end
      return out
    end

    -- Where two lines of points cross: { x, y, i, j, t, u } (segment i of a at t, j of b at u).
    function G.crossings(a, b)
      local out = {}
      for i = 1, #a - 1 do
        local p1, p2 = a[i], a[i + 1]
        local rx, ry = p2[1] - p1[1], p2[2] - p1[2]
        for j = 1, #b - 1 do
          local q1, q2 = b[j], b[j + 1]
          local sx, sy = q2[1] - q1[1], q2[2] - q1[2]
          local d = rx * sy - ry * sx
          if math.abs(d) > 1e-9 then
            local t = ((q1[1] - p1[1]) * sy - (q1[2] - p1[2]) * sx) / d
            local u = ((q1[1] - p1[1]) * ry - (q1[2] - p1[2]) * rx) / d
            if t >= -1e-9 and t <= 1 + 1e-9 and u >= -1e-9 and u <= 1 + 1e-9 then
              out[#out + 1] = { p1[1] + t * rx, p1[2] + t * ry, i, j, t, u }
            end
          end
        end
      end
      return out
    end

    -- Pieces of length len along a line of points, segment by segment, each turned along its
    -- segment: { x, y, angle } each. A segment longer than a piece takes whole pieces from its
    -- start, the last moved back to end at its end. One shorter than a piece takes one, kept off
    -- a fixed end (a junction: start_fixed, end_fixed) and run past the map's edge instead.
    -- lap: how much of a piece is its rough ends, which lie over its neighbours and past a line's
    -- ends, but not past a fixed one.
    function G.segment_pieces(pts, len, start_fixed, end_fixed, lap)
      local out = {}
      local whole = len
      len = math.max(1, len - (lap or 0))
      local n = #pts
      for i = 1, n - 1 do
        local x0, y0, x1, y1 = pts[i][1], pts[i][2], pts[i + 1][1], pts[i + 1][2]
        local seg = math.sqrt((x1 - x0) ^ 2 + (y1 - y0) ^ 2)
        if seg > 1e-6 then
          local ux, uy, ang = (x1 - x0) / seg, (y1 - y0) / seg, atan2(y1 - y0, x1 - x0)
          local spots = {}
          if seg >= len - 1e-6 then
            for _, q in ipairs(G.span_pieces(seg, len, "top", "inside", "edges")) do spots[#spots + 1] = q[1] end
          else
            local first, last = i == 1, i == n - 1
            local from_start
            if first and last then
              if start_fixed and not end_fixed then from_start = true
              elseif end_fixed and not start_fixed then from_start = false end
            elseif first then from_start = start_fixed and true or false
            elseif last then from_start = not end_fixed
            end
            if from_start == true then spots[1] = len / 2
            elseif from_start == false then spots[1] = seg - len / 2
            else spots[1] = seg / 2 end
          end
          for q, s in ipairs(spots) do
            local on, off = i == 1 and start_fixed, i == n - 1 and end_fixed
            if on and (seg >= whole or not off) then s = math.max(s, whole / 2) end
            if off and (seg >= whole or not on) then s = math.min(s, seg - whole / 2) end
            spots[q] = s
          end
          for _, s in ipairs(spots) do out[#out + 1] = { x0 + ux * s, y0 + uy * s, ang } end
        end
      end
      return out
    end

    -- What a line of points covers: squares of side w along it, step apart (a turned piece's
    -- own box would hold far more than the line).
    function G.path_boxes(pts, w, step)
      local out = {}
      step = math.max(10, step)
      local function at(x, y) out[#out + 1] = { x - w / 2, y - w / 2, x + w / 2, y + w / 2 } end
      at(pts[1][1], pts[1][2])
      local carry = 0
      for i = 2, #pts do
        local x0, y0, x1, y1 = pts[i - 1][1], pts[i - 1][2], pts[i][1], pts[i][2]
        local seg = math.sqrt((x1 - x0) ^ 2 + (y1 - y0) ^ 2)
        local s = step - carry
        while s <= seg do
          local t = s / seg
          at(x0 + t * (x1 - x0), y0 + t * (y1 - y0))
          s = s + step
        end
        carry = seg - (s - step)
      end
      at(pts[#pts][1], pts[#pts][2])
      return out
    end

    -- The least distance from (x, y) to a line of points.
    function G.path_distance(pts, x, y)
      local best = math.huge
      for i = 1, #pts - 1 do
        local ax, ay, bx, by = pts[i][1], pts[i][2], pts[i + 1][1], pts[i + 1][2]
        local dx, dy = bx - ax, by - ay
        local l2 = dx * dx + dy * dy
        local t = l2 > 0 and math.max(0, math.min(1, ((x - ax) * dx + (y - ay) * dy) / l2)) or 0
        local d = math.sqrt((ax + t * dx - x) ^ 2 + (ay + t * dy - y) ^ 2)
        if d < best then best = d end
      end
      return best
    end

    -- The point across from run v on a line of points { x, y, run }: its off coordinate.
    function G.off_at(pts, v, across)
      for i = 1, #pts - 1 do
        local p0, p1 = pts[i], pts[i + 1]
        if v <= p1[3] or i == #pts - 1 then
          local t = (p1[3] == p0[3]) and 0 or math.max(0, math.min(1, (v - p0[3]) / (p1[3] - p0[3])))
          local o0, o1 = across and p0[1] or p0[2], across and p1[1] or p1[2]
          return o0 + t * (o1 - o0)
        end
      end
      return across and pts[1][1] or pts[1][2]
    end

    -- How much of a game image's length is its rough ends, both together: pieces of it go down
    -- that much over each other, or the road shows gaps (the dirt road's are 120 pixels each).
    G.ROUGH = { dirtRoad = 250, cobbleRoad = 10, railTop = 60, river = 14 }
    local ROAD_IMAGES = { dirt = "dirtRoad", cobble = "cobbleRoad", rail = "railTop" }

    -- Trees, rocks and leaves the map type's own keys left within reach of a line go (the game
    -- clears round its roads and rivers so).
    local function clear_old(p, pts, reach)
      for _, l in ipairs({ "forest", "rocks", "leaves" }) do
        local list = p[l]
        for i = #(type(list) == "table" and list or {}), 1, -1 do
          local o = list[i]
          if type(o) == "table" and tonumber(o.x) and tonumber(o.y) and o.qmMapGroup == nil
            and G.path_distance(pts, o.x, o.y) < reach then
            table.remove(list, i)
          end
        end
      end
    end

    -- A box less another: what is left of it, in up to four boxes.
    function G.box_minus(a, c)
      if c[1] >= a[3] or c[3] <= a[1] or c[2] >= a[4] or c[4] <= a[2] then return { a } end
      local out = {}
      if c[2] > a[2] then out[#out + 1] = { a[1], a[2], a[3], c[2] } end
      if c[4] < a[4] then out[#out + 1] = { a[1], c[4], a[3], a[4] } end
      local y0, y1 = math.max(a[2], c[2]), math.min(a[4], c[4])
      if c[1] > a[1] then out[#out + 1] = { a[1], y0, c[1], y1 } end
      if c[3] < a[3] then out[#out + 1] = { c[3], y0, a[3], y1 } end
      return out
    end

    local function water_entry(box, id, group)
      return { name = "water", incline = 0, x = box[1], y = box[2], radius = 0, width = box[3] - box[1], length = box[4] - box[2],
        offSet = 0, noisy = "yes", noiseRange = 300, slowy = "yes", parts = "no", smoke = "no", water = "no", cover = 0,
        midpoint = 0, cheeseID = id, qmMapGroup = group }
    end

    -- Where a road crosses a river span: a ford by the river's ford_chance (its water stays), or
    -- a bridge: the river's water cut away under the road, a wooden floor there, and the river
    -- group's bridge member (unturned its deck runs down, as a road piece) turned along the road.
    function G.bridge_at(p, ctx, rv, x, y, ang, road_w, r, placed)
      p.qmCrossings = type(p.qmCrossings) == "table" and p.qmCrossings or {}
      if rv.ford > 0 and r.float() * 100 < rv.ford then
        p.qmCrossings[#p.qmCrossings + 1] = { x = x, y = y, shape = "ford" }
        return "ford"
      end
      p.qmCrossings[#p.qmCrossings + 1] = { x = x, y = y, shape = "bridge" }
      local half_l, half_w = rv.width / 2 + 20, road_w / 2
      local c, s = math.abs(math.cos(ang)), math.abs(math.sin(ang))
      local hx, hy = half_l * c + half_w * s, half_l * s + half_w * c
      local deck = { x - hx, y - hy, x + hx, y + hy }
      local gt = p.groundType
      for i = #gt, 1, -1 do
        local w = gt[i]
        if type(w) == "table" and w.cheeseID == rv.id and w.name == "water" then
          local box = { w.x, w.y, w.x + (w.width or 0), w.y + (w.length or 0) }
          local left = G.box_minus(box, deck)
          if #left ~= 1 or left[1] ~= box then
            table.remove(gt, i)
            for _, k in ipairs(left) do
              if k[3] - k[1] > 0.5 and k[4] - k[2] > 0.5 then table.insert(gt, i, water_entry(k, rv.id, rv.group)) end
            end
          end
        end
      end
      gt[#gt + 1] = { name = "wood", incline = 0, x = deck[1], y = deck[2], radius = 0, width = deck[3] - deck[1],
        length = deck[4] - deck[2], offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no", parts = "no", smoke = "no",
        water = "no", cover = 0, midpoint = 0, cheeseID = rv.id, qmMapGroup = rv.group }
      if rv.bridge then
        local e, l, kind = build_one(p, rv.bridge, x, y, 1, math.deg(ang) - 90 + (tonumber(rv.bridge.rotation) or 0), rv.group, ctx.owner, ctx.side)
        if e then placed[#placed + 1] = { e = e, list = l, kind = kind, member_id = rv.bridge.id } end
      end
      return "bridge"
    end

    -- A span: count lines across (or along) the map at spots its rules pick, laid from pieces.
    function G.place_span(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      local H, L = ctx.size.height, ctx.size.length
      local across = spec.span == "across"
      local total = across and H or L
      local by_id = {}
      for _, m in ipairs(members) do by_id[tostring(m.id)] = m end
      local pc = type(spec.pieces) == "table" and spec.pieces or {}
      local special = {}
      for _, k in ipairs({ "start", "ending" }) do if pc[k] then special[tostring(pc[k])] = true end end
      if type(spec.junction) == "table" then
        for _, k in ipairs({ "cross", "t", "l" }) do if spec.junction[k] then special[tostring(spec.junction[k])] = true end end
      elseif spec.junction then special[tostring(spec.junction)] = true end
      if pc.bend then special[tostring(pc.bend)] = true end
      if spec.bridge then special[tostring(spec.bridge)] = true end
      local river = spec.river == true
      local middles = {}
      if pc.middle and by_id[tostring(pc.middle)] then middles = { by_id[tostring(pc.middle)] }
      else for _, m in ipairs(members) do if not special[tostring(m.id)] then middles[#middles + 1] = m end end end
      local road_kind = spec.road == true and "dirt" or (type(spec.road) == "string" and spec.road or nil)
      if river and #middles == 0 then
        middles = { { id = "river", as = "decal", image = "river", named = false } }
      end
      if road_kind and #middles == 0 then
        middles = { { id = "road", as = "decal", image = ROAD_IMAGES[road_kind] or "dirtRoad", named = false } }
      end
      if #middles == 0 then rep.short = 1 return end
      local width = tonumber(spec.width)
      -- Candidate places across the other way, weighed by the group's rules at the line's middle.
      local want = math.max(1, math.floor(tonumber(spec.count) or 1))
      rep.wanted = want
      -- A span's spacing is the least distance between its lines (a number, or its min).
      local apart = type(spec.spacing) == "number" and spec.spacing or span(spec.spacing, 300, 600)
      local a = type(spec.area) == "table" and spec.area or {}
      local c0 = across and math.max(tonumber(a.from) or 0, gctx.clear) or math.max(tonumber(a.top) or 0, 60)
      local c1 = across and math.min(tonumber(a.to) or L, L) or math.min(tonumber(a.bottom) or H, H - 60)
      local cands, best = {}, 0
      for c = c0, c1, 10 do
        local x, y = across and c or L / 2, across and H / 2 or c
        if within(spec, { size = ctx.size, clear = across and gctx.clear or 0 }, x, y) then
          local f = density(spec, gctx, x, y)
          if f > 0 then cands[#cands + 1] = { c, f } if f > best then best = f end end
        end
      end
      -- A pattern lays the lines at regular places (a street every spacing, as a grid of blocks
      -- has them), each moved by up to its jitter, in order; else likelier places first, with
      -- chance: each keyed once (a sort's order must hold still).
      local pat = type(spec.pattern) == "table" and spec.pattern or nil
      local step = pat and (tonumber(pat.spacing) or (type(pat.spacing) == "table" and tonumber(pat.spacing[1]))) or nil
      if pat and step and step > 0 then
        local jit = tonumber(pat.jitter) or 0
        local regular = {}
        for c = c0 + step / 2, c1, step do
          local at = math.floor(c + (jit > 0 and r.range(-jit, jit) or 0))
          regular[#regular + 1] = { at, 1, 1 }
        end
        cands = regular
        if spec.count == nil then want = #cands end
        rep.wanted = want
        apart = math.min(apart, step - 2 * jit)
      else
        for _, q in ipairs(cands) do q[3] = q[2] * (0.5 + r.float()) end
        table.sort(cands, function(u, v) if u[3] ~= v[3] then return u[3] > v[3] end return u[1] < v[1] end)
      end
      -- Bending (curve) or cut short (span_start, span_end): laid along its points; otherwise the
      -- straight line across the whole map, as before.
      local curve = math.max(0, math.min(10, tonumber(spec.curve) or 0))
      local straight_full = curve == 0 and spec.span_start == nil and spec.span_end == nil
      local img0 = image_of(middles[1])
      local w0 = width or (img0 and img0:getWidth()) or 90
      local len0 = (img0 and img0:getHeight()) or 200
      local function xy(run, off) if across then return off, run end return run, off end
      -- Where a line at c runs: points { x, y, run }, its free ends { x, y, dir } (dir into the
      -- line), or nil when a group it should start or end at is nowhere on it.
      local function line_at(c)
        -- It wanders within the map (area only says where its middle goes).
        local w_lo = across and math.max(gctx.clear, 0) or 60
        local w_hi = across and L or H - 60
        local raw = G.path_points(r, total, c, curve, w_lo + w0 / 2, w_hi - w0 / 2, len0)
        local full = {}
        for i, q in ipairs(raw) do local x, y = xy(q[1], q[2]) full[i] = { x, y, q[1] } end
        local function cut_at(v, after)
          if type(v) == "number" then return v end
          local best
          for _, o in ipairs(ctx.spans or {}) do
            if o.group == v or o.name == v then
              for _, k in ipairs(G.crossings(full, o.pts)) do
                local s0, s1 = full[k[3]], full[k[3] + 1]
                local run = s0[3] + k[5] * (s1[3] - s0[3])
                if run > after + 1 and (best == nil or run < best) then best = run end
              end
            end
          end
          return best
        end
        local a, b = 0, total
        if spec.span_start ~= nil then a = cut_at(spec.span_start, -2) if not a then return nil end end
        if spec.span_end ~= nil then b = cut_at(spec.span_end, a) if not b then return nil end end
        a, b = math.max(0, a), math.min(total, b)
        if b - a < 1 then return nil end
        local pts = G.cut_path(full, a, b)
        local ends = {}
        if a > 0 then ends[#ends + 1] = { pts[1][1], pts[1][2], atan2(pts[2][2] - pts[1][2], pts[2][1] - pts[1][1]) } end
        if b < total then
          local n = #pts
          ends[#ends + 1] = { pts[n][1], pts[n][2], atan2(pts[n - 1][2] - pts[n][2], pts[n - 1][1] - pts[n][1]) }
        end
        return pts, ends
      end
      local chosen, lines = {}, {}
      for _, q in ipairs(cands) do
        if #chosen >= want then break end
        local ok = true
        for _, c in ipairs(chosen) do if math.abs(c - q[1]) < apart then ok = false break end end
        local pts, ends
        if ok and straight_full then
          -- The whole line clear of buildings.
          local w = width or 90
          local box = across and { q[1] - w / 2, 0, q[1] + w / 2, H } or { 0, q[1] - w / 2, L, q[1] + w / 2 }
          ok = grid_clear(ctx.grid, box, { building = true }, 0)
          local x0, y0 = xy(0, q[1])
          local x1, y1 = xy(total, q[1])
          pts, ends = { { x0, y0, 0 }, { x1, y1, total } }, {}
        elseif ok then
          -- A bending line: three tries at this place, each wandering its own way.
          for _ = 1, 3 do
          pts, ends = line_at(q[1])
          ok = pts ~= nil
          if ok then
            -- Clear of buildings, and off other roads but where it crosses one.
            local xs = {}
            for _, o in ipairs(ctx.roads or {}) do
              for _, kx in ipairs(G.crossings(pts, o.pts)) do xs[#xs + 1] = kx end
            end
            for _, bx in ipairs(G.path_boxes(pts, w0, w0 * 0.75)) do
              if not grid_clear(ctx.grid, bx, { building = true }, 0) then ok = false break end
              local mx, my = (bx[1] + bx[3]) / 2, (bx[2] + bx[4]) / 2
              local at_cross = false
              for _, kx in ipairs(xs) do
                if math.abs(kx[1] - mx) < 250 and math.abs(kx[2] - my) < 250 then at_cross = true break end
              end
              if not at_cross and not grid_clear(ctx.grid, bx, { road = true }, 0) then ok = false break end
            end
          end
          if ok or curve == 0 then break end
          end
        end
        if ok then chosen[#chosen + 1] = q[1] lines[#lines + 1] = { pts = pts, ends = ends } end
      end
      if #chosen < want then rep.short, rep.why = want - #chosen, "room" end
      ctx.roads = ctx.roads or {}
      local jt = {}
      if type(spec.junction) == "table" then
        jt.cross, jt.T, jt.L = by_id[tostring(spec.junction.cross)], by_id[tostring(spec.junction.t)], by_id[tostring(spec.junction.l)]
      elseif spec.junction ~= nil then
        local jm = by_id[tostring(spec.junction)]
        jt.cross, jt.T, jt.L = jm, jm, jm
      end
      if next(jt) == nil then jt = nil end
      for li, c in ipairs(chosen) do
        local line = lines[li]
        local pts, ends = line.pts, line.ends
        local slo, savg, shi = span(spec.scale, 1, 1)
        if spec.scale == nil then slo, savg, shi = 1, 1, 1 elseif type(spec.scale) == "number" then slo, savg, shi = spec.scale, spec.scale, spec.scale end
        local k = r.tri(slo, savg, shi)
        local len = len0 * k
        local lap = not middles[1].qmImage and type(middles[1].image) == "string" and G.ROUGH[middles[1].image] or 0
        lap = lap * k
        local id = math.floor(r.float() * 9999999999)
        local boxes = {}
        -- A piece: a road piece of the game's image goes in its roads' list, drawn in their
        -- layer; a piece of the mod's own image is a decal (the game draws roads by name alone).
        local function lay(m, x, y, kk, rot)
          if road_kind and m.object == nil and m.as ~= "tree" and not m.qmImage then
            local name = type(m.image) == "string" and m.image or ROAD_IMAGES[road_kind]
            local e = { name = name, x = x, y = y, size = 10 * kk,
              rotation = math.rad(rot), cheeseID = id, qmMapGroup = g.full, qmMapMember = g.full .. ":" .. tostring(m.id) }
            p.road = type(p.road) == "table" and p.road or {}
            p.road[#p.road + 1] = e
            placed[#placed + 1] = { e = e, list = "road", kind = "road", member_id = m.id }
          else
            local e, l, kind = build_one(p, m, x, y, kk, rot, g.full, ctx.owner, ctx.side)
            if e then
              local bx = box_of(e, l, kind)
              grid_add(ctx.grid, bx, kind, e)
              placed[#placed + 1] = { e = e, list = l, kind = kind, member_id = m.id, box = bx }
            end
          end
        end
        local function piece_member(i, n)
          return (i == 1 and pc.start and by_id[tostring(pc.start)]) or (i == n and n > 1 and pc.ending and by_id[tostring(pc.ending)])
            or pick(r, middles)
        end
        local w = width or (img0 and img0:getWidth() * k) or 90
        if straight_full then
          local list
          if spec.span_by == "scale" then
            list = { { total / 2, total / len } }
          else
            list = G.span_pieces(total, len - lap, spec.span_from, spec.span_bounds, spec.span_fit)
          end
          for i, q in ipairs(list) do
            local m = piece_member(i, #list)
            local x, y = across and c or q[1], across and q[1] or c
            lay(m, x, y, k * q[2], (across and 0 or 90) + (tonumber(m.rotation) or 0))
          end
          boxes[1] = across and { c - w / 2, 0, c + w / 2, H } or { 0, c - w / 2, L, c + w / 2 }
        else
          local start_fixed, end_fixed = false, false
          for _, en in ipairs(ends) do
            if en[1] == pts[1][1] and en[2] == pts[1][2] then start_fixed = true else end_fixed = true end
          end
          local list = G.segment_pieces(pts, len, start_fixed, end_fixed, lap)
          for i, q in ipairs(list) do
            local m = piece_member(i, #list)
            lay(m, q[1], q[2], k, math.deg(q[3]) + (across and -90 or 90) + (tonumber(m.rotation) or 0))
          end
          boxes = G.path_boxes(pts, w, w * 0.75)
          -- A bend piece where the line turns.
          local bm = pc.bend and by_id[tostring(pc.bend)]
          if bm then
            for i = 2, #pts - 1 do
              local a1 = atan2(pts[i][2] - pts[i - 1][2], pts[i][1] - pts[i - 1][1])
              local a2 = atan2(pts[i + 1][2] - pts[i][2], pts[i + 1][1] - pts[i][1])
              local d = math.abs(math.deg(a2 - a1))
              if d > 180 then d = 360 - d end
              if d >= 4 then lay(bm, pts[i][1], pts[i][2], k, math.deg((a1 + a2) / 2) + (across and -90 or 90) + (tonumber(bm.rotation) or 0)) end
            end
          end
        end
        for _, box in ipairs(boxes) do G.mark(p, spec, g.full, (box[1] + box[3]) / 2, (box[2] + box[4]) / 2, box) end
        if road_kind then
          for _, box in ipairs(boxes) do
            grid_add(ctx.grid, box, "road", { qmMapGroup = g.full })
            p.groundType[#p.groundType + 1] = { name = road_kind == "cobble" and "concrete" or "", incline = 0,
              x = box[1], y = box[2], radius = 0, width = box[3] - box[1], length = box[4] - box[2], offSet = 0,
              noisy = "yes", noiseRange = 300, slowy = "no", parts = "no", smoke = "no", water = "no", cover = 0, cheeseID = id }
          end
          if straight_full and across then
            if type(rawget(_G, "roadClear")) == "function" then pcall(roadClear, { name = "dirtRoad", x = c, y = H / 2, size = 10, rotation = 0, cheeseID = id }) end
          else
            -- The game's roadClear works across x only.
            clear_old(p, pts, w / 2 + 20)
          end
          if not across and road_kind ~= "rail" then
            -- Vehicles keep to a road along the map: straight, its whole run; bending, each stretch.
            p.qmRoadsAlong = type(p.qmRoadsAlong) == "table" and p.qmRoadsAlong or {}
            if straight_full then p.qmRoadsAlong[#p.qmRoadsAlong + 1] = { 0, L, c }
            else
              -- In stretches of 100 or less, each at the road's height there (vehicles keep within 40).
              for i = 1, #pts - 1 do
                local x0, y0, x1, y1 = pts[i][1], pts[i][2], pts[i + 1][1], pts[i + 1][2]
                local n = math.max(1, math.ceil((x1 - x0) / 100))
                for j = 1, n do
                  local t0, t1 = (j - 1) / n, j / n
                  p.qmRoadsAlong[#p.qmRoadsAlong + 1] = { x0 + t0 * (x1 - x0), x0 + t1 * (x1 - x0), y0 + (t0 + t1) / 2 * (y1 - y0) }
                end
              end
            end
          end
          -- Junctions where it meets another road: a cross, a T where one ends at the other, an L
          -- where both end. Crossings closer than junction_spacing are one.
          local apart_j = tonumber(spec.junction_spacing) or 200
          local function end_near(list, x, y)
            for _, e in ipairs(list or {}) do if math.abs(e[1] - x) + math.abs(e[2] - y) < 6 then return e end end
            return nil
          end
          local found = {}
          for _, o in ipairs(ctx.roads) do
            for _, kx in ipairs(G.crossings(pts, o.pts)) do
              local jx, jy = kx[1], kx[2]
              local close = false
              for _, f in ipairs(found) do if math.abs(f[1] - jx) + math.abs(f[2] - jy) < apart_j then close = true end end
              if not close then
                found[#found + 1] = { jx, jy }
                local mine_end, o_end = end_near(ends, jx, jy), end_near(o.ends, jx, jy)
                local shape = (mine_end and o_end) and "L" or ((mine_end or o_end) and "T" or "cross")
                p.qmCrossings = type(p.qmCrossings) == "table" and p.qmCrossings or {}
                p.qmCrossings[#p.qmCrossings + 1] = { x = jx, y = jy, shape = shape }
                local jm, owner_g = jt and jt[shape], g.full
                if not jm then jm, owner_g = o.junction and o.junction[shape], o.group end
                if jm then
                  -- A T piece's stem points down at rotation 0; an L piece's arms right and down.
                  local rot = 0
                  if shape == "T" then rot = math.deg((mine_end or o_end)[3]) - 90
                  elseif shape == "L" then
                    local d1, d2 = math.deg(mine_end[3]), math.deg(o_end[3])
                    rot = (math.abs(((d2 - d1) % 360) - 90) < 45) and d1 or d2
                  elseif not (straight_full and not o.bent) then
                    local s0, s1 = pts[kx[3]], pts[kx[3] + 1]
                    rot = math.deg(atan2(s1[2] - s0[2], s1[1] - s0[1])) + (across and -90 or 90)
                  end
                  local e, l, kind = build_one(p, jm, jx, jy, 1, rot + (tonumber(jm.rotation) or 0), owner_g, ctx.owner, ctx.side)
                  if e then placed[#placed + 1] = { e = e, list = l, kind = kind, member_id = jm.id } end
                end
                local jc = tonumber(spec.junction_clear)
                if jc and jc > 0 then grid_add(ctx.grid, { jx - jc / 2, jy - jc / 2, jx + jc / 2, jy + jc / 2 }, "road", { qmMapGroup = g.full }) end
              end
            end
          end
          for _, rv in ipairs(ctx.rivers or {}) do
            for _, kx in ipairs(G.crossings(pts, rv.pts)) do
              local s0, s1 = pts[kx[3]], pts[kx[3] + 1]
              G.bridge_at(p, ctx, rv, kx[1], kx[2], atan2(s1[2] - s0[2], s1[1] - s0[1]), w, r, placed)
            end
          end
          ctx.roads[#ctx.roads + 1] = { across = across, at = c, width = w, group = g.full, name = g.name,
            junction = jt, pts = pts, ends = ends, bent = not straight_full }
        end
        if river then
          -- Water along it, in squares (a bridge cuts its deck out of them), the old keys'
          -- trees and rocks beside it cleared, and the roads already down bridged.
          local rv = { pts = pts, width = w, id = id, group = g.full, ford = tonumber(spec.ford_chance) or 0,
            bridge = spec.bridge and by_id[tostring(spec.bridge)] or nil }
          for _, box in ipairs(G.path_boxes(pts, w, w * 0.75)) do
            p.groundType[#p.groundType + 1] = water_entry(box, id, g.full)
            grid_add(ctx.grid, box, "water", { qmMapGroup = g.full })
          end
          clear_old(p, pts, w / 2 + 20)
          for _, o in ipairs(ctx.roads) do
            for _, kx in ipairs(G.crossings(o.pts, pts)) do
              local s0, s1 = o.pts[kx[3]], o.pts[kx[3] + 1]
              G.bridge_at(p, ctx, rv, kx[1], kx[2], atan2(s1[2] - s0[2], s1[1] - s0[1]), o.width or 90, r, placed)
            end
          end
          ctx.rivers = ctx.rivers or {}
          ctx.rivers[#ctx.rivers + 1] = rv
        end
        ctx.spans = ctx.spans or {}
        ctx.spans[#ctx.spans + 1] = { group = g.full, name = g.name, across = across, at = c, width = w,
          pts = pts, ends = ends, bent = not straight_full }
      end
      rep.placed = #chosen
    end

    -- A line round each member of another group: its box, padded, walked side by side. Straight
    -- pieces go end to end (a piece's length is its image's height; unturned it runs down, as a
    -- span's), a corner piece at each corner (unturned its arms go right and down), a tower in
    -- place of every tower_every-th straight piece. Where a road crosses a side, a gate piece
    -- (turned along the side) or a gap; where a piece meets a group the line joins, its end
    -- piece; where it meets anything else, a gap.
    function G.place_line(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      local ln = spec.line
      local target = ln.around ~= nil and by_name[ln.around] or nil
      if ln.shape == nil and not target then warn(g.full .. ": line.around names " .. tostring(ln.around) .. ", no group of this map type") return end
      local by_id = {}
      for _, m in ipairs(members) do by_id[tostring(m.id)] = m end
      local pc = type(ln.pieces) == "table" and ln.pieces or {}
      local function mem(k) return pc[k] ~= nil and by_id[tostring(pc[k])] or nil end
      local straight = mem("straight")
      if not straight then
        local special = {}
        for _, k in ipairs({ "corner", "tower", "gate", "ending" }) do if pc[k] then special[tostring(pc[k])] = true end end
        for _, m in ipairs(members) do if not special[tostring(m.id)] then straight = m break end end
      end
      if not straight then rep.short = 1 return end
      local corner, tower, gate, ending = mem("corner"), mem("tower"), mem("gate"), mem("ending")
      local img = image_of(straight)
      local len = tonumber(ln.piece_length) or (img and img:getHeight()) or 60
      local lpad = tonumber(ln.pad) or 30
      local every = tonumber(ln.tower_every)
      local gap = tonumber(ln.gap) or 0
      local joins = {}
      for _, n in ipairs(type(ln.joins) == "table" and ln.joins or {}) do
        local jg = by_name[n]
        if jg then joins[jg.full] = true end
      end
      local blocks = { building = true, object = true, road = true, tree = true, rock = true, water = true }
      if spec.overlap == true then blocks = { road = true }
      elseif type(spec.overlap) == "table" then for _, k in ipairs(spec.overlap) do if k ~= "road" then blocks[k] = nil end end end
      local ANY = { building = true, object = true, road = true, tree = true, rock = true, decal = true }
      local count = 0
      local H, L = ctx.size.height, ctx.size.length
      local function put(m, x, y, rot, set_box)
        -- Nothing off the map (a member near an edge has its line there run off it).
        if x < 0 or x > L or y < 0 or y > H then return nil end
        local e, l, kind = build_one(p, m, x, y, 1, rot + (tonumber(m.rotation) or 0), g.full, ctx.owner, ctx.side)
        if not e then return nil end
        local bx = box_of(e, l, kind)
        if set_box then grid_add(ctx.grid, bx, kind, e) end
        placed[#placed + 1] = { e = e, list = l, kind = kind, member_id = m.id, box = bx }
        return e, l, kind, bx
      end
      local lines = 0
      -- What it goes round: each member of the group it goes round (their boxes, padded), or
      -- its own shape's edge (a rect, an ellipse in 24 sides, a polygon).
      local rings = {}
      if target then
        for _, rec in ipairs(ctx.placed[target.full] or {}) do
          local b = rec.box
          if b then
            local x0, y0, x1, y1 = b[1] - lpad, b[2] - lpad, b[3] + lpad, b[4] + lpad
            rings[#rings + 1] = { skip = rec.e, mark = { x0, y0, x1, y1 }, pts = { { x0, y0 }, { x1, y0 }, { x1, y1 }, { x0, y1 } } }
          end
        end
      else
        local sh = ln.shape
        local pts = {}
        if sh.kind == "rect" then
          local a, c, d, e = tonumber(sh.x0) or 0, tonumber(sh.y0) or 0, tonumber(sh.x1) or 0, tonumber(sh.y1) or 0
          pts = { { a, c }, { d, c }, { d, e }, { a, e } }
        elseif sh.kind == "ellipse" then
          local cx, cy, rx = tonumber(sh.x) or 0, tonumber(sh.y) or 0, tonumber(sh.rx) or 100
          local ry = tonumber(sh.ry) or rx
          for i = 0, 23 do pts[#pts + 1] = { cx + rx * math.cos(i / 24 * 2 * math.pi), cy + ry * math.sin(i / 24 * 2 * math.pi) } end
        elseif sh.kind == "polygon" then
          for _, q in ipairs(type(sh.points) == "table" and sh.points or {}) do
            if type(q) == "table" and tonumber(q[1]) then pts[#pts + 1] = { q[1], q[2] } end
          end
        end
        if #pts >= 3 then
          local bx = { math.huge, math.huge, -math.huge, -math.huge }
          for _, q in ipairs(pts) do bx = { math.min(bx[1], q[1]), math.min(bx[2], q[2]), math.max(bx[3], q[1]), math.max(bx[4], q[2]) } end
          rings[1] = { mark = bx, pts = pts }
        end
      end
      for _, ring in ipairs(rings) do
        do
          lines = lines + 1
          local rec = { e = ring.skip }
          local x0, y0, x1, y1 = ring.mark[1], ring.mark[2], ring.mark[3], ring.mark[4]
          local sides = {}
          for k = 1, #ring.pts do
            local a, c = ring.pts[k], ring.pts[k % #ring.pts + 1]
            sides[k] = { a[1], a[2], c[1], c[2] }
          end
          local mine = {}
          for si, s in ipairs(sides) do
            local pts = { { s[1], s[2] }, { s[3], s[4] } }
            local ang = atan2(s[4] - s[2], s[3] - s[1])
            -- Where roads cross this side: a gate there, and no pieces within the road's width.
            local cuts = {}
            for _, o in ipairs(ctx.roads or {}) do
              for _, kx in ipairs(G.crossings(pts, o.pts)) do
                cuts[#cuts + 1] = { kx[1], kx[2], (o.width or 90) / 2 + gap / 2 + len / 2 }
              end
            end
            for _, q in ipairs(G.segment_pieces(pts, len, true, true)) do
              local cut = false
              for _, c in ipairs(cuts) do
                if math.abs(q[1] - c[1]) + math.abs(q[2] - c[2]) < c[3] then cut = true break end
              end
              if not cut then
                count = count + 1
                local m = (every and every > 0 and tower and count % every == 0) and tower or straight
                local rot = math.deg(q[3]) - 90
                local e, l, kind, bx = put(m, q[1], q[2], rot, false)
                if e then
                  local ok = grid_clear(ctx.grid, bx, blocks, 0, rec.e)
                  -- Against a line it joins (whatever its pieces are): its end piece there.
                  local joined = next(joins) ~= nil and not grid_clear(ctx.grid, bx, ANY, 0,
                    function(o) return not (type(o) == "table" and joins[o.qmMapGroup]) end)
                  if not ok or joined then
                    take_back(p, e, l, kind)
                    placed[#placed] = nil
                    if joined and ending then put(ending, q[1], q[2], rot, true) end
                  else
                    mine[#mine + 1] = { bx, kind, e }
                  end
                end
              end
            end
            for _, c in ipairs(cuts) do
              if gate then put(gate, c[1], c[2], math.deg(ang) - 90, false) end
            end
            -- The corner where this side starts, turned to it (unturned its arms go right and
            -- down, as on a box's top left).
            if corner then
              local e, l, kind, bx = put(corner, s[1], s[2], math.deg(ang), false)
              if e then mine[#mine + 1] = { bx, kind, e } end
            end
          end
          -- Into the grid once the whole line is down (its own pieces meet at the corners).
          for _, it in ipairs(mine) do grid_add(ctx.grid, it[1], it[2], it[3]) end
          G.mark(p, spec, g.full, (x0 + x1) / 2, (y0 + y1) / 2, { x0, y0, x1, y1 })
        end
      end
      rep.wanted, rep.placed = lines, lines
    end

    -- Buildings (or any objects) set along a span's sides, turned toward it.
    function G.place_along(g, spec, ctx, gctx, by_name, p, r, members, placed, rep, pad)
      local empty = gctx.empty
      local al = spec.along
      local try_at
      local target = by_name[al.group]
      local H, L = ctx.size.height, ctx.size.length
      local Map = _G.QM.Map
      if not (target and Map) then warn(g.full .. ": along names " .. tostring(al.group) .. ", no span group of this map type") return end
      local sides = al.side == "left" and { -1 } or (al.side == "right" and { 1 } or { -1, 1 })
      local sb = type(al.setback) == "table" and al.setback or {}
      local s_lo, s_hi = tonumber(sb.min) or 20, tonumber(sb.max) or 40
      local gap = tonumber(al.gap) or 40
      local want = tonumber(spec.count) and math.floor(spec.count) or nil
      local roads, boxes = {}, {}
      for _, s in ipairs(ctx.spans or {}) do
        roads[#roads + 1] = s.across and { along = false, x = s.at, y = H / 2, length = H } or { along = true, x = L / 2, y = s.at, length = L }
      end
      local function size_of(m)
        local F = M.FOOT[m.object or ""]
        if F then return F[1], F[2] end
        local img = image_of(m)
        if img then return img:getWidth(), img:getHeight() end
        return 100, 100
      end
      local blocks = { building = true, object = true, road = true, tree = true, rock = true, water = true }
      -- no_room: what to try where a member doesn't fit ("shift" along the line, the default;
      -- "smaller", the group's smallest member; "widen", set right at the line's edge; "skip",
      -- an empty lot). fill: members one behind another away from the line ("one", the default;
      -- "fill", as many as fit; or a number).
      local no_room = type(al.no_room) == "table" and al.no_room or { al.no_room or "shift" }
      local shift, shift_max = false, tonumber(al.shift_max)
      for _, how in ipairs(no_room) do if how == "shift" then shift = true end end
      local rows = al.fill == "fill" and 10 or math.max(1, math.floor(tonumber(al.fill) or 1))
      local smallest, least = nil, math.huge
      for _, m in ipairs(members) do
        local w, l = size_of(m)
        if w * l < least then smallest, least = m, w * l end
      end
      -- The room between a line and the next one beside it on this side (nil if none).
      local function room_to(s, side)
        local best
        for _, o in ipairs(ctx.spans or {}) do
          if o ~= s and o.across == s.across and (o.at - s.at) * side > 0 then
            local d = math.abs(o.at - s.at) - s.width / 2 - o.width / 2
            if not best or d < best then best = d end
          end
        end
        return best
      end
      -- One member at a spot beside the line, set back set; then fill's rows behind it. True and
      -- the length it takes along the line, or false.
      local function one(m, side, cursor, set, s, along_len)
        local w, l = size_of(m)
        local out_len = s.across and w or l
        local off = s.width / 2 + set + out_len / 2
        -- The line's middle across from this spot: where it is there, on a bending line.
        local mid = s.bent and G.off_at(s.pts, cursor + along_len / 2, s.across) or s.at
        local cx = s.across and (mid + side * off) or (cursor + along_len / 2)
        local cy = s.across and (cursor + along_len / 2) or (mid + side * off)
        local al_l = s.across and l or w
        local box = { cx - (s.across and out_len or al_l) / 2, cy - (s.across and al_l or out_len) / 2,
          cx + (s.across and out_len or al_l) / 2, cy + (s.across and al_l or out_len) / 2 }
        local fits = box[2] >= 0 and box[4] <= H and box[1] >= gctx.clear and box[3] <= L
          and grid_clear(ctx.grid, box, blocks, gap / 2) and density(spec, gctx, cx, cy) > 0
        if not fits then return false end
        local e = Map.place(m.object or "prop", cx, cy, { center = true, id = "map_group", image = m.qmImage,
          image_key = m.qmImageKey, cover = m.cover, side = m.side })
        if not e then return false end
        local list = (Map.OBJECTS[m.object or "prop"] or {}).list or "placeables"
        local bx = e.qmBox or Map.footprint(e, list) or box
        if not grid_clear(ctx.grid, bx, blocks, 0) then take_back(p, e, list, "object") return false end
        e.qmMapGroup, e.qmMapMember = g.full, g.full .. ":" .. tostring(m.id)
        grid_add(ctx.grid, bx, list == "buildings" and "building" or "object", e)
        boxes[#boxes + 1] = bx
        placed[#placed + 1] = { e = e, list = list, kind = "object", member_id = m.id, box = bx }
        G.mark(p, spec, g.full, e.x, e.y, bx)
        return true, off + out_len / 2
      end
      function try_at(m, side, cursor, set, s)
        local w, l = size_of(m)
        local along_len = s.across and l or w
        local ok, depth = one(m, side, cursor, set, s, along_len)
        if not ok then return false end
        for _ = 2, rows do
          if want and (#placed - rep.slots) >= want then break end
          local m2 = pick(r, members)
          -- Set back so it starts gap behind the one before.
          local ok2, d2 = one(m2, side, cursor, depth + gap - s.width / 2, s, along_len)
          if not ok2 then break end
          depth = d2
        end
        return true, along_len
      end
      local shifted = {}
      for _, s in ipairs(ctx.spans or {}) do
        if s.group == target.full then
          -- Each side its own cursor; the sides take turns, so a count is shared between them.
          local start = s.across and 30 or math.max(gctx.clear, tonumber(type(spec.area) == "table" and spec.area.from) or 0)
          local stop = s.across and H - 30 or math.min(L - 100, tonumber(type(spec.area) == "table" and spec.area.to) or L)
          -- Within the line's own run (one cut short starts and ends where it does).
          if s.pts and #s.pts >= 2 then
            start = math.max(start, s.pts[1][3])
            stop = math.min(stop, s.pts[#s.pts][3])
          end
          local cursors = {}
          for i in ipairs(sides) do cursors[i] = start end
          local tries, turn = 0, 0
          while tries < 400 and not (want and (#placed - rep.slots) + (rep.vacant or 0) >= want) do
            turn = turn % #sides + 1
            local side, cursor = sides[turn], cursors[turn]
            local open = false
            for _, c in ipairs(cursors) do if c < stop then open = true end end
            if not open then break end
            if cursor < stop then
              tries = tries + 1
              local m = pick(r, members)
              local w, l = size_of(m)
              local along_len = s.across and l or w
              local set = r.range(s_lo, s_hi)
              -- align: set against this line (near), centred between it and the next line on this
              -- side, or against that one (far).
              local room = room_to(s, side)
              local function set_for(mm, base)
                local mw, ml = size_of(mm)
                local out_len = s.across and mw or ml
                if room and (al.align == "centre" or al.align == "far") and out_len <= room - 2 * s_lo then
                  return al.align == "centre" and (room - out_len) / 2 or room - out_len - s_lo
                end
                return base
              end
              -- Each place rolls once: a member shifted along to fit is the same place.
              local vacant_here = empty ~= nil and (shifted[turn] or 0) == 0 and empty()
              local ok, used = false, nil
              if not vacant_here then ok, used = try_at(m, side, cursor, set_for(m, set), s) end
              if not ok and not vacant_here then
                -- no_room, at this spot: a smaller member, then right at the line's edge.
                for _, how in ipairs(no_room) do
                  if how == "smaller" and smallest ~= m then ok, used = try_at(smallest, side, cursor, set_for(smallest, set), s)
                  elseif how == "widen" then ok, used = try_at(m, side, cursor, 0, s) end
                  if ok then break end
                end
              end
              if ok then
                cursor = cursor + used + gap
                shifted[turn] = 0
              elseif shift and not vacant_here and (not shift_max or (shifted[turn] or 0) + 40 <= shift_max) then
                cursor = cursor + 40
                shifted[turn] = (shifted[turn] or 0) + 40
              else
                -- An empty lot: a building's length on.
                cursor = cursor + along_len + gap
                shifted[turn] = 0
              end
              cursors[turn] = cursor
            end
          end
        end
      end
      for _, rec in ipairs(placed) do
        if rec.list == "buildings" and M.face then pcall(M.face, rec.e, roads, boxes) end
      end
      rep.wanted = want or (#placed - rep.slots)
      if want and (#placed - rep.slots) + (rep.vacant or 0) < want then rep.short = want - (#placed - rep.slots) - (rep.vacant or 0) end
    end

    -- One object as a blast leaves it: the game's destruction on it alone (its wreck, a mod's
    -- destroyed image through QuarterMaster's wrap, loot it drops), without the blast's flying
    -- debris, sounds or the blasts it sets off later. True if it was destroyed: a rock or a ground
    -- patch never is.
    function G.destroy_one(p, e, list)
      local fn = rawget(_G, "destruction")
      if type(fn) ~= "function" or not (list == "forest" or list == "placeables" or list == "buildings" or list == "deco") then return false end
      -- It walks these (and neutrals, kept out) and adds to the rest: each a table for it.
      local lists = { "forest", "placeables", "buildings", "deco", "neutrals" }
      local keep = {}
      for _, l in ipairs(lists) do keep[l] = p[l] p[l] = {} end
      local made_lists = {}
      for _, l in ipairs({ "particles", "topParticles", "delayedAction", "lootables", "groundType" }) do
        if type(p[l]) ~= "table" then p[l] = {} made_lists[l] = true end
      end
      p[list] = { e }
      local marks = {}
      -- (deployedVehicles: the gun a bunker's next stage may get.)
      for _, l in ipairs({ "particles", "topParticles", "delayedAction", "deployedVehicles" }) do
        marks[l] = type(p[l]) == "table" and #p[l] or nil
      end
      -- Silent and still: the blast's sounds take their volume from stepScale and gunScale, and
      -- its flying debris (dropped after) is never made.
      local loud = {}
      for _, n in ipairs({ "stepScale", "gunScale", "addParticle" }) do
        loud[n] = rawget(_G, n)
        if type(loud[n]) == "function" then rawset(_G, n, n == "addParticle" and function() end or function() return 0 end) end
      end
      -- Classic counts the buildings brought down in battle.
      local count = p.mnb2BuildDestroyed
      local ok = pcall(fn, e.x, e.y, 5)
      -- A concrete bunker goes by stages, each a new building: down to its ruin.
      for _ = 1, 3 do
        local left = list == "buildings" and ok and p[list][1]
        if not left or left == e then break end
        ok = pcall(fn, left.x, left.y, 5)
      end
      p.mnb2BuildDestroyed = count
      for n, f in pairs(loud) do rawset(_G, n, f) end
      local made = {}
      for _, l in ipairs(lists) do made[l] = type(p[l]) == "table" and p[l] or {} p[l] = keep[l] end
      for l, n in pairs(marks) do
        local t = p[l]
        if type(t) == "table" then for i = #t, n + 1, -1 do t[i] = nil end end
      end
      for l in pairs(made_lists) do if #p[l] == 0 then p[l] = nil end end
      local gone = true
      for _, o in ipairs(made[list]) do if o == e then gone = false end end
      if gone then
        local own = p[list]
        for i = #own, 1, -1 do if own[i] == e then table.remove(own, i) break end end
      end
      for _, l in ipairs({ "forest", "placeables", "buildings", "deco" }) do
        if type(p[l]) ~= "table" then p[l] = {} end
        for _, o in ipairs(made[l]) do if o ~= e then table.insert(p[l], o) end end
      end
      return ok and gone
    end

    -- Hills: round each piece, within radius, a marked area "hill" whose effect is high ground
    -- (a buff like the game's highGround: damage resist, detection and damage 10 each); its
    -- slopes (between crest and radius, either side across the map) ground entries of the game's
    -- with an incline, which slow those walking up them.
    function G.hills(p, g, spec, placed)
      local h = spec.hill
      local radius = tonumber(h.radius) or 200
      local crest = math.max(0, math.min(radius, tonumber(h.crest) or radius / 3))
      local B = _G.QM.Buffs
      local buff = type(h.buff) == "string" and h.buff or "qm:high_ground"
      if buff == "qm:high_ground" and B and B.define and not (B.defs and B.defs[buff]) then
        B.define(buff, { like = "highGround", name = "High ground", time = "lasting", stack = false })
      end
      p.qmAreas = p.qmAreas or {}
      for _, rec in ipairs(placed) do
        local x, y = rec.e.x, rec.e.y
        p.qmAreas[#p.qmAreas + 1] = { kind = "hill", x = x, y = y, r = radius, group = g.full, effects = { buff } }
        -- A ridge: its crest blocks sight across it for those not on it.
        if h.ridge == true then
          p.qmRidges = type(p.qmRidges) == "table" and p.qmRidges or {}
          p.qmRidges[#p.qmRidges + 1] = { x = x, y = y, r = radius, crest = math.max(crest, 20), group = g.full }
        end
        for _, side in ipairs({ -1, 1 }) do
          -- West slope (side -1): uphill walking toward +x (incline 1); east: toward -x.
          local x0 = side < 0 and x - radius or x + crest
          p.groundType[#p.groundType + 1] = { name = "dirt", incline = -side, x = x0, y = y - radius, radius = 0,
            width = radius - crest, length = 2 * radius, offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no",
            parts = "no", smoke = "no", water = "no", cover = 0, midpoint = 0, qmMapGroup = g.full }
        end
      end
    end

    -- Old shelling: round each hole a group put down, objects and trees within radius destroyed
    -- by destroyed chances in 100 (as a blast leaves them), the ground scorched by scorch.
    function G.shell(p, g, spec, ctx, r, placed)
      local sh = spec.shelling
      local radius = tonumber(sh.radius) or 80
      local dch, sch = tonumber(sh.destroyed) or 50, tonumber(sh.scorch) or 30
      ctx.destroyed[g.full] = ctx.destroyed[g.full] or {}
      for _, hole in ipairs(placed) do
        local hx, hy = hole.e.x, hole.e.y
        for _, l in ipairs({ "placeables", "forest" }) do
          local list = p[l]
          local hit = {}
          for _, o in ipairs(type(list) == "table" and list or {}) do
            if type(o) == "table" and tonumber(o.x) and o.qmMapGroup ~= g.full
              and (o.x - hx) ^ 2 + (o.y - hy) ^ 2 < radius * radius then hit[#hit + 1] = o end
          end
          for _, o in ipairs(hit) do
            if r.float() * 100 < dch and G.destroy_one(p, o, l) then
              grid_drop(ctx.grid, o)
              table.insert(ctx.destroyed[g.full], { e = o, list = l, kind = l == "forest" and "tree" or "object" })
            end
          end
        end
        if sch > 0 and r.float() * 100 < sch then
          table.insert(p.deco, 1, { name = "burnedSpot", x = hx, y = hy, size = 10 * 2 * radius / 211,
            rotation = math.rad(r.float() * 360), imunity = 1, qmMapGroup = g.full })
        end
      end
    end

    -- A group's states: each member it put down destroyed by state.destroyed chances in 100, or
    -- else burnt by state.burnt (a burnt patch under it, as a fire leaves); a member's own state
    -- over the group's.
    function G.apply_states(p, g, spec, ctx, r, placed, members)
      local gs = type(spec.state) == "table" and spec.state or nil
      local any = gs ~= nil
      for _, m in ipairs(members) do if type(m.state) == "table" then any = true end end
      if not any then return end
      local by_id = {}
      for _, m in ipairs(members) do by_id[tostring(m.id)] = m end
      for _, rec in ipairs(placed) do
        local m = by_id[tostring(rec.member_id)]
        local st = (m and type(m.state) == "table") and m.state or gs
        if st and rec.e and rec.kind ~= "road" then
          local dch, bch = tonumber(st.destroyed) or 0, tonumber(st.burnt) or 0
          if dch > 0 and r.float() * 100 < dch and G.destroy_one(p, rec.e, rec.list) then
            grid_drop(ctx.grid, rec.e)
            rec.destroyed = true
            ctx.destroyed[g.full] = ctx.destroyed[g.full] or {}
            table.insert(ctx.destroyed[g.full], rec)
          elseif bch > 0 and r.float() * 100 < bch then
            local b = rec.box or { rec.e.x - 40, rec.e.y - 40, rec.e.x + 40, rec.e.y + 40 }
            local reach = math.max(b[3] - b[1], b[4] - b[2])
            -- Under it: first in the decals, which draw in order.
            table.insert(p.deco, 1, { name = "burnedSpot", x = (b[1] + b[3]) / 2, y = (b[2] + b[4]) / 2,
              size = 10 * 1.2 * reach / 211, rotation = math.rad(r.float() * 360), imunity = 1, qmMapGroup = g.full })
            rec.burnt = true
          end
        end
      end
    end

    G.KEPT = { "spawns", "garrison", "zone", "objective" }
    -- The pieces of the battle's map carrying one of those keys: { entry, list, value } each.
    function G.with(key)
      local p, out = rawget(_G, "player"), {}
      if type(p) ~= "table" then return out end
      for _, l in ipairs({ "placeables", "deco", "buildings", "forest", "rocks" }) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(e) == "table" and type(e.qmKept) == "table" and e.qmKept[key] ~= nil then
            out[#out + 1] = { entry = e, list = l, value = e.qmKept[key] }
          end
        end
      end
      return out
    end

    -- Sight on a grid ---------------------------------------------------------------------------
    -- The game's sight checks ask these at each step (QuarterMaster's sight hooks): a tree within
    -- its trunk (its radius; a quarter of it for type 8) or a rock within 5 x its size blocks, the
    -- game's own test, on the trees and rocks in the step's cell of a grid (64) built from the
    -- lists and built again when they change or a map is made. A map type's ridges also block
    -- a step on their crest, unless whoever looks or is looked at stands on that hill.
    local SC = 64
    local sight = { trees = {}, rocks = {} }
    G.sight_version = 0
    local function bucket(cells, x, y, r, item)
      for i = math.floor((x - r) / SC), math.floor((x + r) / SC) do
        for j = math.floor((y - r) / SC), math.floor((y + r) / SC) do
          local k = i * 100000 + j
          local c = cells[k]
          if not c then c = {} cells[k] = c end
          c[#c + 1] = item
        end
      end
    end
    local function sight_grid(p)
      local f, rk = type(p.forest) == "table" and p.forest or {}, type(p.rocks) == "table" and p.rocks or {}
      -- Asked at every step of every sight line: compared, not made into a text.
      if sight.f == f and sight.rk == rk and sight.nf == #f and sight.nr == #rk and sight.version == G.sight_version then return sight end
      sight = { f = f, rk = rk, nf = #f, nr = #rk, version = G.sight_version, trees = {}, rocks = {} }
      for _, t in ipairs(f) do
        if type(t) == "table" and tonumber(t.x) and tonumber(t.y) and tonumber(t.radius) then
          local r = t.type == 8 and t.radius / 4 or t.radius
          if r > 0 then bucket(sight.trees, t.x, t.y, r, { t.x, t.y, r }) end
        end
      end
      for _, o in ipairs(rk) do
        if type(o) == "table" and tonumber(o.x) and tonumber(o.y) and tonumber(o.size) then
          local r = (50 * o.size) / 10
          if r > 0 then bucket(sight.rocks, o.x, o.y, r, { o.x, o.y, r }) end
        end
      end
      return sight
    end
    local function hit(cells, x, y)
      local c = cells[math.floor(x / SC) * 100000 + math.floor(y / SC)]
      if not c then return false end
      for i = 1, #c do
        local it = c[i]
        local ax, ay = math.abs(x - it[1]), math.abs(y - it[2])
        if math.sqrt(ax * ax + ay * ay) < it[3] then return true end
      end
      return false
    end
    local look = { 0, 0, 0, 0 }
    function G.los_begin(sx, sy, tx, ty) look[1], look[2], look[3], look[4] = sx or 0, sy or 0, tx or 0, ty or 0 end
    local function on_ridge(x, y)
      local p = rawget(_G, "player")
      local rs = type(p) == "table" and p.qmRidges
      if type(rs) ~= "table" then return false end
      for _, rd in ipairs(rs) do
        if math.abs(x - rd.x) < rd.crest and math.abs(y - rd.y) < rd.r then
          local function on(px, py) return (px - rd.x) ^ 2 + (py - rd.y) ^ 2 < rd.r * rd.r end
          if not (on(look[1], look[2]) or on(look[3], look[4])) then return true end
        end
      end
      return false
    end
    function G.los_trees(x, y)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or x == nil or y == nil then return false end
      return hit(sight_grid(p).trees, x, y) or on_ridge(x, y)
    end
    function G.los_rocks(x, y)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or x == nil or y == nil then return false end
      return hit(sight_grid(p).rocks, x, y)
    end
    _G.__qm_los_trees, _G.__qm_los_rocks, _G.__qm_los_begin = G.los_trees, G.los_rocks, G.los_begin

    -- Behaviour in battle ---------------------------------------------------------------------
    -- A destroyed member's on_destroyed, after the game's own destruction: an explosion of that
    -- tag at its spot (the game's, or one a mod registered), a fire of that size (the game's
    -- createFire), pieces of a group of its map type round the spot (per_parent of them, within
    -- parent_distance), and a buff held by what it left. Blasts setting off blasts stop five deep.
    local depth = 0
    local function battle_random()
      local r = {}
      function r.float() return love.math.random() end
      function r.range(a, b) return a + (b - a) * love.math.random() end
      return r
    end
    function G.spawn_at(full, x, y)
      -- The map type is what is left without the group's name, or without its parents' too.
      local map, name = tostring(full):match("^(.*):([^:]+)$")
      local types = _G.QM.Maps.types or {}
      while map and not types[map] do map = map:match("^(.*):[^:]+$") end
      local t = map and types[map]
      if not t then return 0 end
      local g
      for _, c in ipairs(collect(t)) do if c.full == full or c.name == name then g = c break end end
      if not g then return 0 end
      local spec = g.spec
      local members = members_of(spec)
      if #members == 0 then return 0 end
      local r = battle_random()
      local n = 1
      if type(spec.per_parent) == "table" then
        n = math.floor(r.range(tonumber(spec.per_parent.min) or 1, (tonumber(spec.per_parent.max) or 1) + 0.999))
      elseif tonumber(spec.per_parent) then n = math.floor(spec.per_parent) end
      local pd = type(spec.parent_distance) == "table" and spec.parent_distance or {}
      local lo, hi = tonumber(pd.min) or 0, tonumber(pd.max) or 80
      local p, made = player, 0
      for _ = 1, n do
        local ang, d = r.float() * 2 * math.pi, r.range(lo, hi)
        local e = build_one(p, pick(r, members), x + math.cos(ang) * d, y + math.sin(ang) * d, 1, r.float() * 360,
          g.full, t.owner, "allied")
        if e then made = made + 1 end
      end
      return made
    end
    function G.set_off(p, o, wrecks)
      local od = o.qmOnDestroyed
      if type(od) ~= "table" then return end
      if type(od.buff) == "string" then
        -- Its buff, held by what it left (the game's wreck, or a mark where it stood).
        local holder = o.qmMapGroup .. ":wrecks"
        if #wrecks == 0 then
          local mark = { name = "dirt1", x = o.x, y = o.y, size = 0.01, rotation = 0, imunity = 1 }
          table.insert(p.deco, mark)
          wrecks = { mark }
        end
        for _, w in ipairs(wrecks) do w.qmMapGroup = holder end
        local B = _G.QM.Buffs
        if B and B.held_by_group then B.held_by_group(od.buff, holder) end
        if B and B.objects_changed then B.objects_changed() end
      end
      if tonumber(od.fire) and type(rawget(_G, "createFire")) == "function" and type(p.fire) == "table" then
        pcall(createFire, o.x, o.y, tonumber(od.fire))
      end
      if type(od.spawn) == "string" then pcall(G.spawn_at, od.spawn, o.x, o.y) end
      if type(od.explosion) == "string" and type(rawget(_G, "createExplosion")) == "function" then
        local X = _G.QM.Explosions
        pcall(createExplosion, X and X.tag(od.explosion) or od.explosion, o.x, o.y)
      end
    end

    -- A lamp's light at night: counted as a fire of its size, near the screen, while the game
    -- sums the night's light; no flames, no harm, no spreading.
    local lit, lit_sig = {}, nil
    local function lights(p)
      local sig = ""
      for _, l in ipairs({ "placeables", "deco", "buildings", "forest" }) do sig = sig .. ":" .. (type(p[l]) == "table" and #p[l] or 0) end
      if sig ~= lit_sig then
        lit, lit_sig = {}, sig
        for _, l in ipairs({ "placeables", "deco", "buildings", "forest" }) do
          for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
            if type(e) == "table" and tonumber(e.qmLight) then lit[#lit + 1] = { x = e.x, y = e.y, size = e.qmLight / 10, qmLamp = true } end
          end
        end
      end
      return lit
    end
    G.lights = lights

    function G.watch()
      if G.wrapped then return end
      local function wrap(name, make)
        local w = rawget(_G, "__qm_wrap")
        if type(w) == "function" then return w(name, make) end
        if type(rawget(_G, name)) == "function" then rawset(_G, name, make(rawget(_G, name))) end
      end
      if type(rawget(_G, "destruction")) ~= "function" then return end
      G.wrapped = true
      wrap("destruction", function(orig) return function(x, y, radius, ...)
        local p = rawget(_G, "player")
        local watch = {}
        if G.watching and type(p) == "table" then
          local reach = ((tonumber(radius) or 0) + 100) ^ 2
          for _, l in ipairs({ "placeables", "forest", "deco", "buildings" }) do
            for _, o in ipairs(type(p[l]) == "table" and p[l] or {}) do
              if type(o) == "table" and o.qmOnDestroyed and tonumber(o.x) and (o.x - x) ^ 2 + (o.y - y) ^ 2 < reach then
                watch[#watch + 1] = { o, l }
              end
            end
          end
        end
        local nd = type(p) == "table" and type(p.deco) == "table" and #p.deco or 0
        local res = { pcall(orig, x, y, radius, ...) }
        if #watch > 0 then
          -- Five deep at most: what a blast past that destroys sets nothing off, then or later.
          local capped = depth >= 5
          depth = depth + 1
          for _, w in ipairs(watch) do
            local o, l = w[1], w[2]
            local still = false
            for _, q in ipairs(p[l]) do if q == o then still = true break end end
            if not still and not o.qmSetOff then
              o.qmSetOff = true
              if not capped then
                -- What it left: the game's decals at its spot from this blast.
                local wrecks = {}
                for i = nd + 1, #p.deco do
                  local d = p.deco[i]
                  if type(d) == "table" and d.x == o.x and d.y == o.y then wrecks[#wrecks + 1] = d end
                end
                pcall(G.set_off, p, o, wrecks)
              end
            end
          end
          depth = depth - 1
        end
        if not res[1] then error(res[2], 0) end
        return (table.unpack or unpack)(res, 2)
      end end)
      wrap("updateLight", function(orig) return function(...)
        local p = rawget(_G, "player")
        if not (G.watching and type(p) == "table" and type(p.fire) == "table") then return orig(...) end
        local ls = lights(p)
        if #ls == 0 then return orig(...) end
        local n = #p.fire
        for i, l in ipairs(ls) do p.fire[n + i] = l end
        local res = { pcall(orig, ...) }
        for i = #p.fire, n + 1, -1 do p.fire[i] = nil end
        if not res[1] then error(res[2], 0) end
        return (table.unpack or unpack)(res, 2)
      end end)
    end

    -- A painted mask: a sampler (u, v from 0 to 1 over the area) of its brightness, 0 to 1. The
    -- Maps view hands its pixels in (QM_MASKS); in the game it is read once with LÖVE, made
    -- 256 across at most.
    G.masks = {}
    function G.mask(file)
      if G.masks[file] ~= nil then return G.masks[file] or nil end
      local w, h, at
      -- The Maps view's: by the file's path in the mod (the end of its full path).
      local given = rawget(_G, "QM_MASKS")
      local m = type(given) == "table" and given[file] or nil
      if type(given) == "table" and m == nil then
        for rel, v in pairs(given) do
          if #file > #rel and file:sub(-#rel - 1) == "/" .. rel then m = v break end
        end
      end
      if type(m) == "table" then
        w, h = m.w, m.h
        local data = m.data
        at = function(i, j) return (string.byte(data, j * w + i + 1) or 0) / 255 end
      else
        local D = _G.QM.Data
        local img = D and D.image_data and D.image_data(file)
        if not img then G.masks[file] = false return nil end
        local sw, sh = img:getWidth(), img:getHeight()
        local k = math.max(1, sw / 256)
        w, h = math.max(1, math.floor(sw / k)), math.max(1, math.floor(sh / k))
        local cells = {}
        for j = 0, h - 1 do
          for i = 0, w - 1 do
            local cr, cg, cb, ca = img:getPixel(math.min(sw - 1, math.floor(i * k)), math.min(sh - 1, math.floor(j * k)))
            cells[j * w + i + 1] = ((cr + cg + cb) / 3) * (ca or 1)
          end
        end
        at = function(i, j) return cells[j * w + i + 1] or 0 end
      end
      local fn = function(u, v)
        local i = math.max(0, math.min(w - 1, math.floor(u * w)))
        local j = math.max(0, math.min(h - 1, math.floor(v * h)))
        return at(i, j)
      end
      G.masks[file] = fn
      return fn
    end

    -- A shape a group is held to: rect { x0, y0, x1, y1 }, ellipse { x, y, rx, ry }, polygon
    -- { points = { { x, y }, ... } }, blob { x, y, radius, roughness } (a circle with a ragged
    -- edge, on the group's random numbers), band { group, width } (within width / 2 of that
    -- span group's lines). A test of a spot.
    function G.shape_test(sh, ctx, r)
      local kind = sh.kind
      if kind == "rect" then
        local a, c, d, e = tonumber(sh.x0) or 0, tonumber(sh.y0) or 0, tonumber(sh.x1) or 0, tonumber(sh.y1) or 0
        return function(x, y) return x >= a and x <= d and y >= c and y <= e end
      elseif kind == "ellipse" then
        local cx, cy = tonumber(sh.x) or 0, tonumber(sh.y) or 0
        local rx, ry = math.max(1, tonumber(sh.rx) or 1), math.max(1, tonumber(sh.ry) or tonumber(sh.rx) or 1)
        return function(x, y) return ((x - cx) / rx) ^ 2 + ((y - cy) / ry) ^ 2 <= 1 end
      elseif kind == "polygon" then
        local pts = {}
        for _, q in ipairs(type(sh.points) == "table" and sh.points or {}) do
          if type(q) == "table" and tonumber(q[1]) and tonumber(q[2]) then pts[#pts + 1] = { q[1], q[2] } end
        end
        return function(x, y)
          local inside, n = false, #pts
          for i = 1, n do
            local a, c = pts[i], pts[i % n + 1]
            if ((a[2] > y) ~= (c[2] > y)) and x < (c[1] - a[1]) * (y - a[2]) / (c[2] - a[2]) + a[1] then inside = not inside end
          end
          return inside
        end
      elseif kind == "blob" then
        local cx, cy = tonumber(sh.x) or 0, tonumber(sh.y) or 0
        local rad = math.max(1, tonumber(sh.radius) or 200)
        local rough = math.max(0, math.min(1, tonumber(sh.roughness) or 0.3))
        -- Its edge: the radius at 16 bearings, each off by up to roughness, eased between.
        local edge = {}
        for i = 1, 16 do edge[i] = rad * (1 - rough + rough * 2 * (r and r.float() or 0.5)) end
        return function(x, y)
          local ang = (atan2(y - cy, x - cx) % (2 * math.pi)) / (2 * math.pi) * 16
          local i = math.floor(ang)
          local t = ang - i
          local e = edge[i % 16 + 1] * (1 - t) + edge[(i + 1) % 16 + 1] * t
          return (x - cx) ^ 2 + (y - cy) ^ 2 <= e * e
        end
      elseif kind == "band" then
        local width = tonumber(sh.width) or 200
        return function(x, y)
          for _, s in ipairs(ctx.spans or {}) do
            if (s.group == sh.group or s.name == sh.group) and s.pts and G.path_distance(s.pts, x, y) <= width / 2 then return true end
          end
          return false
        end
      end
      return function() return true end
    end

    -- A pattern's spots over a box: grid (rows and columns), rows (a row every dy, spots
    -- every dx), staggered (every other row moved half a step), spacing = { dx, dy }, turned
    -- by angle about the box's middle, each moved by up to jitter.
    function G.pattern_points(pt, r, x0, y0, x1, y1)
      local sp = type(pt.spacing) == "table" and pt.spacing or {}
      local dx = math.max(8, tonumber(sp[1]) or tonumber(pt.spacing) or 80)
      local dy = math.max(8, tonumber(sp[2]) or dx)
      local jitter = tonumber(pt.jitter) or 0
      local ang = math.rad(tonumber(pt.angle) or 0)
      local c, s = math.cos(ang), math.sin(ang)
      local mx, my = (x0 + x1) / 2, (y0 + y1) / 2
      -- Enough of the turned pattern to cover the box.
      local half = math.sqrt((x1 - x0) ^ 2 + (y1 - y0) ^ 2) / 2
      local out = {}
      local row = 0
      for v = -half, half, dy do
        row = row + 1
        local shift = (pt.kind == "staggered" and row % 2 == 0) and dx / 2 or 0
        for u = -half, half, dx do
          local lu = u + shift
          local x = mx + lu * c - v * s
          local y = my + lu * s + v * c
          if jitter > 0 then x, y = x + r.range(-jitter, jitter), y + r.range(-jitter, jitter) end
          if x >= x0 and x <= x1 and y >= y0 and y <= y1 then out[#out + 1] = { x, y } end
        end
      end
      return out
    end

    -- Fixed placements (placed by hand): each a member (or a prefab) at its x, y, rotation and
    -- scale, put down before the groups, which keep off them; nothing keeps them off anything.
    -- One may instead be a slot a group fills (group: one of its members, by their weights),
    -- go down only at its chance in 100, be moved up to spread pixels and turned up to
    -- rotation_jitter degrees either way, and be linked to another (link: beside the other's
    -- piece as it went down). Each entry's dice are its own, drawn only for those keys, so a
    -- placement with none of them goes down exactly where it is written.
    G.LINK_SIDES = { right = true, left = true, above = true, below = true }
    function G.place_fixed(p, t, ctx, by_name)
      local full = tostring(t.id) .. ":fixed"
      ctx.placed[full] = {}
      local list = t.fixed
      -- Each placement once whatever it links to is down (or can't be): a name to its index.
      local named = {}
      for i, f in ipairs(list) do
        if type(f) == "table" and type(f.name) == "string" then named[f.name] = i end
      end
      local done = {}   -- index -> { recs, box, member, rot } once down; false if not put down
      -- One member (a prefab's pieces each) at x, y: its records and the box round all of them.
      local function put(f, m, x, y, rot, scale, i)
        local as_built = f.rotation == nil and f.rotation_jitter == nil and not (type(f.link) == "table" and f.link.rotation)
        local recs, box = {}, nil
        local c, s = math.cos(math.rad(rot)), math.sin(math.rad(rot))
        for _, pc in ipairs(type(m.prefab) == "table" and m.prefab or { m }) do
          if type(pc) == "table" then
            local dx, dy = (tonumber(pc.dx) or 0) * scale, (tonumber(pc.dy) or 0) * scale
            if pc ~= m then
              pc.id = pc.id or m.id or tostring(i)
              pc.named = m.named
            end
            local r2 = rot + (pc ~= m and (tonumber(pc.rotation) or 0) or 0)
            if pc == m and as_built and builder_turned(m) then r2 = nil end
            local e, l = build_one(p, pc, x + dx * c - dy * s, y + dx * s + dy * c, scale, r2, full, ctx.owner, ctx.side)
            if e then
              local kind = kind_of(pc)
              local bx = box_of(e, l, kind)
              recs[#recs + 1] = { e = e, list = l, kind = kind, member_id = pc.id, box = bx, fixed = i }
              box = box and { math.min(box[1], bx[1]), math.min(box[2], bx[2]), math.max(box[3], bx[3]), math.max(box[4], bx[4]) } or { bx[1], bx[2], bx[3], bx[4] }
            end
          end
        end
        return recs, box
      end
      local function place(i)
        local f = list[i]
        if type(f) ~= "table" or not (tonumber(f.x) and tonumber(f.y)) or not allowed(f) then done[i] = false return end
        local dicey = f.chance ~= nil or f.spread ~= nil or f.rotation_jitter ~= nil or f.group ~= nil or type(f.link) == "table"
        local r = dicey and G.dice(ctx.seed, full .. ":" .. (type(f.name) == "string" and f.name or tostring(i))) or nil
        if tonumber(f.chance) and r.float() * 100 >= tonumber(f.chance) then done[i] = false return end
        local link = type(f.link) == "table" and f.link or nil
        local to = link and named[link.to] and done[named[link.to]] or nil
        -- What goes here: its own piece, or a member of the group it names.
        local m = f
        if type(f.group) == "string" then
          local g = by_name and by_name[f.group]
          local members = g and members_of(g.spec) or {}
          if #members == 0 then
            warn(full .. "[" .. i .. "]: the group " .. f.group .. " has no members to put here")
            done[i] = false
            return
          end
          local pickm = link and link.pick or "any"
          local same = to and to.member
          if pickm == "same" and same then
            for _, c in ipairs(members) do if c == same then m = c end end
            if m == f then for _, c in ipairs(members) do if c.id ~= nil and c.id == same.id then m = c end end end
          end
          if m == f then
            local pool = members
            if pickm == "different" and same and #members > 1 then
              pool = {}
              for _, c in ipairs(members) do if c ~= same then pool[#pool + 1] = c end end
            end
            m = pick(r, pool)
          end
        end
        local scale = tonumber(f.scale) or 1
        local rot = tonumber(f.rotation) or 0
        if to and link and tonumber(link.rotation) then rot = to.rot + tonumber(link.rotation) end
        if tonumber(f.rotation_jitter) then rot = rot + r.range(-f.rotation_jitter, f.rotation_jitter) end
        local x, y = tonumber(f.x), tonumber(f.y)
        if tonumber(f.spread) and f.spread > 0 then
          local a, d = r.float() * 2 * math.pi, math.sqrt(r.float()) * f.spread
          x, y = x + math.cos(a) * d, y + math.sin(a) * d
        end
        local recs, box = put(f, m, x, y, rot, scale, i)
        -- Linked: measured where it fell, then moved beside the other's piece.
        if to and to.box and box and link then
          local side = G.LINK_SIDES[link.side] and link.side or "right"
          local gap, off = tonumber(link.gap) or 0, tonumber(link.offset) or 0
          local tb = to.box
          local tcx, tcy = (tb[1] + tb[3]) / 2, (tb[2] + tb[4]) / 2
          local nx, ny
          if side == "right" then nx, ny = tb[3] + gap + (x - box[1]), tcy + off
          elseif side == "left" then nx, ny = tb[1] - gap - (box[3] - x), tcy + off
          elseif side == "below" then nx, ny = tcx + off, tb[4] + gap + (y - box[2])
          else nx, ny = tcx + off, tb[2] - gap - (box[4] - y) end
          for _, rec in ipairs(recs) do take_back(p, rec.e, rec.list, rec.kind) end
          recs, box = put(f, m, nx, ny, rot, scale, i)
        end
        for _, rec in ipairs(recs) do
          grid_add(ctx.grid, rec.box, rec.kind, rec.e)
          table.insert(ctx.placed[full], rec)
          -- One of a group's: a piece of that group too, for what goes by its pieces.
          local g = type(f.group) == "string" and by_name and by_name[f.group]
          if g then
            local also = {}
            for k, v in pairs(rec) do also[k] = v end
            also.slot = true
            ctx.placed[g.full] = ctx.placed[g.full] or {}
            table.insert(ctx.placed[g.full], also)
            G.mark(p, g.spec, g.full, rec.e.x, rec.e.y, rec.box)
          end
        end
        done[i] = { recs = recs, box = box, member = m, rot = rot }
      end
      -- In turn, a linked one once its other is settled; a loop of links goes down unlinked.
      local left = {}
      for i = 1, #list do left[#left + 1] = i end
      while #left > 0 do
        local wait, moved = {}, false
        for _, i in ipairs(left) do
          local f = list[i]
          local l = type(f) == "table" and type(f.link) == "table" and f.link or nil
          local j = l and named[l.to]
          if j and j ~= i and done[j] == nil then wait[#wait + 1] = i
          else
            place(i)
            moved = true
          end
        end
        if not moved then
          warn(full .. ": placements linked in a loop go down where they are written")
          for _, i in ipairs(wait) do
            local f = list[i]
            local keep = f.link
            f.link = nil
            place(i)
            f.link = keep
          end
          wait = {}
        end
        left = wait
      end
      -- Its own state and buffs, as a group's member's: a prefab's state is its first piece's, and
      -- a slot's piece has its group's.
      local B = _G.QM.Buffs
      for i, f in ipairs(list) do
        local recs = done[i] and f.group == nil and done[i].recs or {}
        if type(f.state) == "table" and recs[1] then
          G.apply_states(p, { full = full }, { state = f.state }, ctx, G.dice(ctx.seed, full .. ":" .. (type(f.name) == "string" and f.name or tostring(i)) .. ":state"), { recs[1] }, {})
        end
        if type(f.buffs) == "table" and #f.buffs > 0 and recs[1] then
          -- By its place when it has no id of its own: a slot's piece can have the same number.
          local holder = full .. ":" .. (f.named and tostring(f.id) or "#" .. i)
          for _, rec in ipairs(recs) do rec.e.qmMapMember = holder end
          for _, name in ipairs(f.buffs) do
            if B and B.held_by_group then B.held_by_group(name, holder) end
          end
        end
      end
    end

    -- rooftops on a group: the map type's rooftop table, on its buildings that have a roof
    -- (QM.Maps.FOOT), at its chance in 100 (50), on dice of their own.
    function G.rooftops(g, ctx, p)
      local rt = g.spec.rooftops
      if not M.put_rooftop then return end
      local rr = G.dice(ctx.seed, g.full .. ":rooftops")
      local chance = tonumber(rt.chance) or 50
      local only
      if type(rt.on) == "table" then
        only = {}
        for _, o in ipairs(rt.on) do only[o] = true end
      end
      for _, rec in ipairs(ctx.placed[g.full] or {}) do
        local e = rec.e
        local name = type(e) == "table" and e.qmObject or nil
        local foot = name and M.FOOT and M.FOOT[name]
        if rec.list == "buildings" and not rec.destroyed and foot and foot[3] and (not only or only[name]) and rr.float() * 100 < chance then
          M.put_rooftop(p, rt, e, e.x, e.y, name)
        end
      end
    end

    -- Why a group's pieces found no room, as the log says it.
    G.WHY = { edge = "mostly its edges and area", rules = "mostly its rules", spacing = "mostly too near its others",
      room = "mostly no room for the piece", time = "the map's time ran out" }

    -- Every group of a map type, after its own keys. seed: the battle's.
    function G.build(t, seed, owner)
      local p = rawget(_G, "player")
      if type(t) ~= "table" or (type(t.groups) ~= "table" and type(t.fixed) ~= "table" and type(t.areas) ~= "table") or type(p) ~= "table" then return {} end
      for _, l in ipairs({ "forest", "rocks", "deco", "placeables" }) do
        if type(p[l]) ~= "table" then p[l] = {} end
      end
      local size = M.size()
      local ctx = { seed = seed, size = size, grid = occupancy(p), placed = {}, report = {},
        owner = owner or t.owner, side = "allied", clear = size.start, start = os.clock(),
        budget = tonumber(t.budget) or 2.0, destroyed = {}, rubble_of = {}, own_rubble = {} }
      local order, by_name = G.order(t)
      -- Looks are picked on random numbers of their own, as the groups' places are.
      G.look_r = G.random(G.seed_of(seed, tostring(t.id) .. ":looks"))
      if type(t.areas) == "table" then
        local ok, err = pcall(G.place_areas, p, t, ctx)
        if not ok then warn(tostring(t.id) .. ":areas: " .. tostring(err)) end
      end
      if type(t.fixed) == "table" then
        local ok, err = pcall(G.place_fixed, p, t, ctx, by_name)
        if not ok then warn(tostring(t.id) .. ":fixed: " .. tostring(err)) end
      end
      local sources = {}
      for _, g in ipairs(order) do sources[#sources + 1] = rubble_sources(g) end
      for i, f in ipairs(type(t.fixed) == "table" and t.fixed or {}) do
        -- By its place in fixed, not its id: ids there are the mod's to repeat.
        sources[#sources + 1] = type(f) == "table" and rubble_sources({ full = tostring(t.id) .. ":fixed", spec = { members = { { id = i, state = f.state } } } }) or nil
      end
      for _, list in ipairs(sources) do
        for _, src in ipairs(list) do
          ctx.rubble_of[src.name] = ctx.rubble_of[src.name] or {}
          table.insert(ctx.rubble_of[src.name], src)
          if src.member then ctx.own_rubble[src.group .. ":" .. src.member] = true end
        end
      end
      -- Groups a member's (or a fixed placement's) on_destroyed spawns: put down only then, in battle.
      local spawn_only = {}
      local function spawns(list)
        for _, m in ipairs(type(list) == "table" and list or {}) do
          if type(m) == "table" and type(m.on_destroyed) == "table" and type(m.on_destroyed.spawn) == "string" then
            spawn_only[m.on_destroyed.spawn] = true
          end
        end
      end
      for _, g in ipairs(order) do spawns(g.spec.members) end
      spawns(t.fixed)
      for _, g in ipairs(order) do
        if not (spawn_only[g.name] and not g.parent) then
          local ok, err = pcall(place_group, g, ctx, by_name, p)
          if not ok then warn(g.full .. ": " .. tostring(err)) end
          if ok and type(g.spec.rooftops) == "table" then
            local ok2, err2 = pcall(G.rooftops, g, ctx, p)
            if not ok2 then warn(g.full .. ":rooftops: " .. tostring(err2)) end
          end
        end
      end
      for _, rep in ipairs(ctx.report) do
        if rep.out_of_time then rep.why = "time" end
        if rep.short and rep.short > 0 then
          warn(rep.group .. ": " .. rep.short .. " of " .. rep.wanted .. " found no room" .. (rep.why and (" (" .. G.WHY[rep.why] .. ")") or ""))
        end
        if rep.out_of_time then warn(rep.group .. ": the map's time ran out; the rest left out") end
      end
      G.last = ctx.report
      -- Every piece the groups put down, for the Maps view: its group, member and box.
      local pieces = {}
      for full, recs in pairs(ctx.placed) do
        for _, rec in ipairs(recs) do
          if #pieces < 6000 and not rec.slot and rec.e and tonumber(rec.e.x) then
            local bx = rec.box or { rec.e.x - 20, rec.e.y - 20, rec.e.x + 20, rec.e.y + 20 }
            pieces[#pieces + 1] = { group = full, member = tostring(rec.member_id), box = bx, fixed = rec.fixed }
          end
        end
      end
      table.sort(pieces, function(a, c)
        if a.group ~= c.group then return a.group < c.group end
        if a.box[1] ~= c.box[1] then return a.box[1] < c.box[1] end
        return a.box[2] < c.box[2]
      end)
      G.last_pieces = pieces
      G.look_r = nil
      G.sight_version = G.sight_version + 1
      if G.watching then G.watch() end
      for _, a in ipairs(type(p.qmAreas) == "table" and p.qmAreas or {}) do
        if a.effects and G.hold_areas then G.hold_areas() break end
      end
      local Map = _G.QM.Map
      if Map then Map.cache = nil end
      local B = _G.QM.Buffs
      if B and B.objects_changed then B.objects_changed() end
      return ctx.report
    end

    -- Marked areas ---------------------------------------------------------------------------
    local function inside(a, x, y)
      if a.r then return (x - a.x) ^ 2 + (y - a.y) ^ 2 <= a.r * a.r end
      local c = a.box
      return c ~= nil and x >= c[1] and x <= c[3] and y >= c[2] and y <= c[4]
    end
    G.inside = inside
    -- QM.Maps.with(key): the map's pieces carrying a group member's spawns, garrison, zone or
    -- objective key (QM.Zones starts them with the battle).
    function M.with(key) return G.with(key) end

    function M.areas(kind)
      local p = rawget(_G, "player")
      local out = {}
      for _, a in ipairs(type(p) == "table" and type(p.qmAreas) == "table" and p.qmAreas or {}) do
        if kind == nil or a.kind == kind then
          local c = {}
          for k, v in pairs(a) do c[k] = v end
          if a.box then c.box = { a.box[1], a.box[2], a.box[3], a.box[4] } end
          out[#out + 1] = c
        end
      end
      return out
    end
    -- Areas with effects, in cells, found again when the list changes.
    local area_cells, area_of, area_n = nil, nil, -1
    local function effect_cells(p)
      local list = p.qmAreas
      if list == area_of and #list == area_n then return area_cells end
      area_of, area_n, area_cells = list, #list, {}
      for _, a in ipairs(list) do
        if a.effects then
          local x0, y0, x1, y1
          if a.r then x0, y0, x1, y1 = a.x - a.r, a.y - a.r, a.x + a.r, a.y + a.r
          else x0, y0, x1, y1 = a.box[1], a.box[2], a.box[3], a.box[4] end
          for i = math.floor(x0 / CELL), math.floor(x1 / CELL) do
            for j = math.floor(y0 / CELL), math.floor(y1 / CELL) do
              local k = i * 100000 + j
              area_cells[k] = area_cells[k] or {}
              table.insert(area_cells[k], a)
            end
          end
        end
      end
      return area_cells
    end
    -- A soldier inside an area holds its effects (QM.Buffs asks once a second).
    function G.area_effects(dude, out)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(p.qmAreas) ~= "table" or #p.qmAreas == 0 then return end
      local x, y = tonumber(dude.x), tonumber(dude.y)
      if not (x and y) then return end
      local cells = effect_cells(p)
      for _, a in ipairs(cells[math.floor(x / CELL) * 100000 + math.floor(y / CELL)] or {}) do
        if inside(a, x, y) then
          for _, name in ipairs(a.effects) do out[name] = true end
        end
      end
    end
    local B = _G.QM.Buffs
    if B and B.hold_with then
      -- Registered once a map with effects is built or loaded, so a mod without them pays nothing.
      G.hold_areas = function()
        if not G.holding then
          G.holding = true
          B.hold_with(G.area_effects)
        end
      end
    end

    -- The last map's pieces: { group, member, box, fixed } each (fixed: its index in fixed).
    function G.pieces() return G.last_pieces or {} end

    function G.report()
      local out = {}
      for i, r in ipairs(G.last or {}) do
        local c = {}
        for k, v in pairs(r) do c[k] = v end
        out[i] = c
      end
      return out
    end

    local E = _G.QM.Events
    if E and E.on then
      local function again()
        local p = rawget(_G, "player")
        if type(p) == "table" and not G.watching then
          for _, l in ipairs({ "placeables", "deco", "buildings", "forest" }) do
            for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
              if type(e) == "table" and (e.qmOnDestroyed or e.qmLight) then G.watching = true break end
            end
            if G.watching then break end
          end
          if G.watching then G.watch() end
        end
        for _, a in ipairs(type(p) == "table" and type(p.qmAreas) == "table" and p.qmAreas or {}) do
          if a.effects and G.hold_areas then G.hold_areas() break end
        end
      end
      E.on("battle_start", again, "qm:mapgroups")
      E.on("game_loaded", again, "qm:mapgroups")
    end

    -- A map type's members as QM.Map takes place entries: images loaded, ids remembered.
    function G.prepare(t)
      local Map = _G.QM.Map
      local D = _G.QM.Data
      local function walk(groups, prefix)
        for name, g in pairs(type(groups) == "table" and groups or {}) do
          if type(g) == "table" then
            local full = prefix .. ":" .. name
            local list = type(g.members) == "table" and g.members or {}
            for i, m in ipairs(list) do
              if type(m) == "table" then
                -- Named by the mod, or by its place (kept so a second define reads the same).
                if m.named == nil then m.named = m.id ~= nil end
                if m.id == nil then m.id = tostring(i) end
                local kind = kind_of(m)
                if type(m.prefab) == "table" then
                  -- A prefab's pieces, each as a member of its own.
                  for j, piece in ipairs(m.prefab) do
                    if type(piece) == "table" then
                      if kind_of(piece) == "object" then
                        if Map and Map.prepare then Map.prepare({ piece }, full .. ":" .. tostring(m.id) .. ":" .. j) end
                      elseif type(piece.image_file) == "string" then
                        piece.qmImage = D and D.image and D.image(piece.image_file) or nil
                        piece.qmImageKey = piece.image_key or (full .. ":" .. piece.image_file)
                        if piece.qmImage and Map and Map.image_name then Map.image_name(piece.qmImage, piece.qmImageKey) end
                      end
                    end
                  end
                elseif kind == "object" then
                  if Map and Map.prepare then Map.prepare({ m }, full .. ":" .. tostring(m.id)) end
                elseif type(m.image_file) == "string" and kind == "ground" and (m.tile ~= nil or m.blend ~= nil) then
                  -- A ground picture tiled over its size, its edges soft: made once, here.
                  m.qmImage = G.ground_image(m.image_file, m.tile, m.blend)
                  m.qmImageKey = m.image_key or (full .. ":" .. m.image_file)
                  if not m.qmImage then warn(full .. ": " .. m.image_file .. " is missing; the game's image stays") end
                  if m.qmImage and Map and Map.image_name then Map.image_name(m.qmImage, m.qmImageKey) end
                elseif type(m.image_file) == "string" then
                  m.qmImage = D and D.image and D.image(m.image_file) or nil
                  m.qmImageKey = m.image_key or (full .. ":" .. m.image_file)
                  if not m.qmImage then warn(full .. ": " .. m.image_file .. " is missing; the game's image stays") end
                  -- Named now, so a saved map's trees and decals find it again on load; at its
                  -- own size, with no game image to match.
                  if m.qmImage and Map and Map.image_name then Map.image_name(m.qmImage, m.qmImageKey) end
                end
                -- Its looks' images, loaded as its own.
                for j, lk in ipairs(type(m.looks) == "table" and m.looks or {}) do
                  if type(lk) == "table" then
                    if type(lk.image_file) == "string" then
                      lk.qmImage = D and D.image and D.image(lk.image_file) or nil
                      lk.qmImageKey = lk.image_key or (full .. ":look" .. j .. ":" .. lk.image_file)
                      if lk.qmImage and Map and Map.image_name then Map.image_name(lk.qmImage, lk.qmImageKey) end
                    end
                    if type(lk.destroyed_file) == "string" then
                      lk.qmDestroyedImage = D and D.image and D.image(lk.destroyed_file) or nil
                      lk.qmDestroyedKey = lk.destroyed_key or (full .. ":look" .. j .. ":" .. lk.destroyed_file)
                    end
                  end
                end
                -- A piece over the soldiers: what a blast leaves of it.
                if kind ~= "object" and type(m.destroyed_file) == "string" then
                  m.qmDestroyedImage = D and D.image and D.image(m.destroyed_file) or nil
                  m.qmDestroyedKey = full .. ":" .. m.destroyed_file
                end
              end
            end
            -- Its rooftops' image, as the map type's.
            if type(g.rooftops) == "table" and Map and Map.prepare then Map.prepare({ g.rooftops }, full .. ":rooftops") end
            walk(g.children, full)
          end
        end
      end
      walk(t.groups, t.id)
      -- Fixed placements are members too: their images loaded the same way.
      if type(t.fixed) == "table" then walk({ fixed = { members = t.fixed } }, t.id) end
    end
  end
end
