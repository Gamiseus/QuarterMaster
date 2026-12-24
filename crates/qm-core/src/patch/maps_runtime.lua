-- QuarterMaster: map types (QM.Maps)
-- A map type is a kind of battle map built from the game's own pieces: ground spots and mud,
-- roads down and along it, buildings in a layout, empty lots, rooftops, trees, rocks, hedges and objects. [map_types.<id>] in
-- qm.toml, or QM.Maps.define in Lua. The Campaign takes one where [campaign]'s
-- maps name it as their builder; Classic draws one by weight from [map] types in place of the
-- game's open field.
--   QM.Maps.define(id, t[, owner])   a map type (owner: a mod or faction id; id "<owner>:<key>")
--   QM.Maps.add(owner, types)        every type of a table, as qm.toml's [map_types] gives them
--   QM.Maps.classic(owner, list)     [map] types = { { type, weight } }; type "game" is the game's
--   QM.Maps.find(name[, owner])      a type by its full id, or by its key among owner's, then any
--   QM.Maps.plan(t, seed, length[, taken]) where the roads, buildings and rooftops go (no game
--                                    calls); taken: boxes the buildings keep off
--   QM.Maps.build(t[, seed[, snow]]) the map, on the lists mapReset just emptied (snow: the
--                                    battle's, over the type's own)
--   QM.Maps.type()                   the type of the map now, or nil
--   QM.Maps.rooftops()               the rooftops of the map now: { x, y, object }
--   QM.Maps.crossings()              where its roads cross: { x, y }
--   QM.Maps.lots()                   its empty lots: { x, y, w, l }
--   QM.Maps.snow(player, value)      a map's snow: true, "patchy" or false (nil: the game's)
-- The plan uses a random generator of its own (the Park-Miller one: exact in Lua's numbers and
-- in Rust's), seeded from the battle's seed, so the Mod Engine's preview (qm-schema maps.rs)
-- draws the same streets; the rest is the game's dice, from the game's random state seeded the
-- same way and set back afterwards. A map type's sprites are held while it is the map
-- (QM.Images, owner "map_type").
do
  _G.QM = _G.QM or {}
  if not _G.QM.Maps then
    local M = { types = {}, list = {}, classics = {}, installed = false }
    -- The Campaign: game type 0, not Mazocore (its profile has `mazocore`; it builds its terrain
    -- with the game's builders on a scratch profile, under __qm_in_mazocore).
    local function in_campaign(p)
      return type(p) == "table" and p.gameType == 0 and type(p.mazocore) ~= "table"
        and not rawget(_G, "__qm_in_mazocore")
    end
    _G.QM.Maps = M

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Maps", tostring(msg)) else print("[QM][Maps] " .. tostring(msg)) end end

    local function dice(n)
      n = math.max(1, math.floor(n))
      if type(rawget(_G, "randNbr")) == "function" then return randNbr(n) end
      return math.random(1, n)
    end

    -- Width and length of each building's floors (the box the layout keeps clear), and whether
    -- it has a roof (a rooftop goes on one with a roof). Measured in the game; a building the game
    -- turns at random (barn, farmHouse, mediumGermanBuilding) keeps the square either way fits in.
    -- The same table is qm-schema's MAP_BUILDINGS.
    M.FOOT = {
      church = { 870, 300, true }, bigHouse = { 280, 260, true }, barn = { 330, 330, true },
      farmHouse = { 440, 440, true }, smallHouse = { 260, 180, true }, tinyHouse = { 140, 140, true },
      manor = { 440, 660, true }, workshop = { 260, 180, true }, tent = { 130, 130, true },
      woodBunker = { 70, 180, true }, concreteBunker = { 100, 180, true }, ruins = { 240, 240, false },
      ruinedTower = { 200, 200, false }, germanBuilding = { 320, 490, true },
      mediumGermanBuilding = { 430, 430, true }, cityBlock = { 585, 585, true }, boxCar = { 90, 300, true },
      magdeburgHouse = { 240, 200, true },
    }
    M.LAYOUTS = { scatter = true, rows = true, blocks = true }
    M.ROADS = { dirt = "dirtRoad", cobble = "cobbleRoad", rail = "railTop" }
    M.BACKGROUNDS = { bg = "bg", mudBg = "mudBg", bgSnow = "bgSnow", bgCologne = "bgCologne", bgMagdeburg = "bgMagdeburg",
      bgBrest = "bgBrest", bgBrestActual = "bgBrestActual" }
    M.LENGTH = 12600

    -- Park-Miller: s = s * 48271 mod (2^31 - 1); a roll of 1..n is 1 + s mod n.
    function M.rng(seed)
      local s = math.floor(tonumber(seed) or 1) % 2147483647
      if s <= 0 then s = s + 2147483646 end
      return function(n)
        s = (s * 48271) % 2147483647
        n = math.max(1, math.floor(n))
        return 1 + s % n
      end
    end

    local function half(n) return math.floor(n / 2) end

    -- The road image is 1186 long: a road along the map is at least that.
    M.ALONG_MIN = 1186
    M.JOIN = 600

    -- The plan: roads first (each entry in turn), then buildings by entry and layout, then the
    -- rooftops, then where roads cross. Every number is a whole number, so Lua and Rust agree.
    -- A road down the map (the game's) is { kind, x, y = H / 2, length = H } (H the map's
    -- height, 720 unless the type sets one); one along it is { kind, x, y, length, along = true },
    -- x and y its middle. Every height rule reads H, so 720 plans exactly as it always has.
    function M.height_of(t)
      return math.max(720, math.min(65535, math.floor(tonumber(type(t) == "table" and t.height) or 720)))
    end
    function M.plan(t, seed, length, taken)
      local R = M.rng(seed)
      local L = math.floor(tonumber(length) or tonumber(t.length) or M.LENGTH)
      local H = M.height_of(t)
      local out = { roads = {}, buildings = {}, rooftops = {}, crossings = {}, lots = {}, dropped = 0 }
      local rects = {}
      for i, b in ipairs(taken or {}) do rects[i] = b end
      local from   -- { list, index }: the map type's entry a road or building comes from
      local function road_ok(x)
        for _, r in ipairs(out.roads) do
          if not r.along and math.abs(r.x - x) < 300 then return false end
        end
        return true
      end
      local function lane_ok(y, x0, x1)
        for _, r in ipairs(out.roads) do
          if r.along and math.abs(r.y - y) < 200 and x0 < r.x + half(r.length) and x1 > r.x - half(r.length) then return false end
        end
        return true
      end
      -- A road's image is 160 across, its middle at x (or y).
      local function hits(x0, y0, x1, y1, pad, road_pad)
        for _, r in ipairs(rects) do
          if x0 < r[3] + pad and x1 > r[1] - pad and y0 < r[4] + pad and y1 > r[2] - pad then return true end
        end
        -- gap is room between buildings; roads keep at most the default 60 clear (a block's
        -- street is exactly as wide as its road).
        pad = road_pad or math.min(pad, 60)
        for _, r in ipairs(out.roads) do
          if r.along then
            local a = r.x - half(r.length)
            if y0 < r.y + 80 + pad and y1 > r.y - 80 - pad and x0 < a + r.length + pad and x1 > a - pad then return true end
          elseif x0 < r.x + 80 + pad and x1 > r.x - 80 - pad then
            return true
          end
        end
        return false
      end
      local function built(x0, y0, x1, y1)
        for _, r in ipairs(rects) do
          if x0 < r[3] and x1 > r[1] and y0 < r[4] and y1 > r[2] then return true end
        end
        return false
      end
      local function along(kind, x0, x1, y)
        if x1 - x0 < M.ALONG_MIN then
          local m = half(x0 + x1)
          x0 = m - half(M.ALONG_MIN)
          x1 = x0 + M.ALONG_MIN
        end
        out.roads[#out.roads + 1] = { kind = kind, x = half(x0 + x1), y = y, length = x1 - x0, along = true, from = from }
      end
      local function put(object, x0, y0, w, l)
        rects[#rects + 1] = { x0, y0, x0 + w, y0 + l }
        out.buildings[#out.buildings + 1] = { object = object, x = x0 + half(w), y = y0 + half(l), w = w, l = l, from = from }
      end
      local function lot(x0, y0, w, l)
        rects[#rects + 1] = { x0, y0, x0 + w, y0 + l }
        out.lots[#out.lots + 1] = { x = x0 + half(w), y = y0 + half(l), w = w, l = l }
      end
      for i, e in ipairs(type(t.roads) == "table" and t.roads or {}) do
        from = { "roads", i }
        if e.along then
          local a = math.floor(tonumber(e.from) or 0)
          local b = math.floor(tonumber(e.to) or L)
          if b <= a then b = a + 1 end
          local ys = type(e.rows) == "table" and #e.rows > 0 and e.rows or nil
          for i = 1, math.floor(tonumber(e.count) or (ys and #ys or 1)) do
            if ys then
              local y = math.floor(tonumber(ys[((i - 1) % #ys) + 1]) or half(H))
              along(e.kind or "dirt", a, b, y)
            else
              for _ = 1, 30 do
                local y = 120 + R(H - 239) - 1
                if lane_ok(y, a, b) then
                  along(e.kind or "dirt", a, b, y)
                  break
                end
              end
            end
          end
        else
          local a = math.floor(tonumber(e.from) or 700)
          local b = math.floor(tonumber(e.to) or (L - 300))
          if b <= a then b = a + 1 end
          for _ = 1, math.floor(tonumber(e.count) or 1) do
            for _ = 1, 30 do
              local x = a + R(b - a + 1) - 1
              if road_ok(x) then
                out.roads[#out.roads + 1] = { kind = e.kind or "dirt", x = x, y = half(H), length = H, from = from }
                break
              end
            end
          end
        end
      end
      for i, e in ipairs(type(t.buildings) == "table" and t.buildings or {}) do
        from = { "buildings", i }
        -- object: one building, or a list of them, one picked for each place.
        local kinds = {}
        for _, o in ipairs(type(e.object) == "table" and e.object or { e.object }) do
          local f = M.FOOT[o]
          if f then kinds[#kinds + 1] = { o, f[1], f[2] } end
        end
        local count = math.floor(tonumber(e.count) or 1)
        if #kinds > 0 and count > 0 then
          -- The largest of them: a block's grid, and how far a row is kept.
          local w, l = 0, 0
          for _, k in ipairs(kinds) do w, l = math.max(w, k[2]), math.max(l, k[3]) end
          local function pick()
            if #kinds == 1 then return kinds[1] end
            return kinds[R(#kinds)]
          end
          local a = math.floor(tonumber(e.from) or 700)
          local b = math.floor(tonumber(e.to) or (L - 300))
          local gap = math.floor(tonumber(e.gap) or 60)
          local layout = e.layout or "scatter"
          local vacant = math.floor(tonumber(e.vacant) or 0)
          -- An empty lot in place of a building, at the entry's vacant chance in 100.
          local function empty() return vacant > 0 and R(100) <= vacant end
          if layout == "rows" then
            local ys = type(e.rows) == "table" and #e.rows > 0 and e.rows or { half(half(H)), H - half(half(H)) }
            local cur = {}
            for i = 1, #ys do cur[i] = a end
            for k = 1, count do
              local i = ((k - 1) % #ys) + 1
              local o = pick()
              local kw, kl = o[2], o[3]
              local y0 = math.floor(tonumber(ys[i]) or half(H)) - half(kl)
              local done = false
              while cur[i] + kw <= b do
                local x0 = cur[i]
                if not hits(x0, y0, x0 + kw, y0 + kl, 10) then
                  if empty() then lot(x0, y0, kw, kl) else put(o[1], x0, y0, kw, kl) end
                  cur[i] = x0 + kw + gap + R(41) - 1
                  done = true
                  break
                end
                cur[i] = cur[i] + 40
              end
              if not done then out.dropped = out.dropped + 1 end
            end
          elseif layout == "blocks" then
            local street = e.street or "cobble"
            local sw = math.floor(tonumber(e.street_width) or (street == "none" and 80 or 160))
            local section = math.max(1, math.floor(tonumber(e.section) or 1))
            local ys = {}
            if type(e.rows) == "table" and #e.rows > 0 then
              for i, y in ipairs(e.rows) do ys[i] = math.floor(tonumber(y) or half(H)) end
            else
              local n = math.max(1, math.floor((H - 80 + sw) / (l + sw)))
              local top = 40 + half(H - 80 - (n * l + (n - 1) * sw))
              for r = 1, n do ys[r] = top + (r - 1) * (l + sw) + half(l) end
            end
            -- Each building in the middle of its place across, and set toward the street between
            -- its row and the next (the top row's to the bottom of its place, the bottom row's
            -- to the top).
            local ytop, ybot = ys[1], ys[1]
            for _, y in ipairs(ys) do ytop, ybot = math.min(ytop, y), math.max(ybot, y) end
            -- 10 kept clear of other buildings, or less with a smaller gap: 0 puts them wall to wall.
            local clear = math.max(0, math.min(gap, 10))
            local k, col, cur, last = 0, 0, a, nil
            while k < count do
              local x0 = cur
              if x0 + w > b then break end
              for r = 1, #ys do
                if k >= count then break end
                local o = pick()
                local kw, kl = o[2], o[3]
                local top = ys[r] - half(l)
                local y0 = ys[r] - half(kl)
                if #ys > 1 and ys[r] == ytop then y0 = top + l - kl elseif #ys > 1 and ys[r] == ybot then y0 = top end
                local bx = x0 + half(w - kw)
                if hits(bx, y0, bx + kw, y0 + kl, clear, 0) then
                  out.dropped = out.dropped + 1
                elseif empty() then
                  lot(bx, y0, kw, kl)
                else
                  put(o[1], bx, y0, kw, kl)
                end
                k = k + 1
              end
              last = x0 + w
              col = col + 1
              if col % section == 0 then
                if k < count and street ~= "none" then
                  out.roads[#out.roads + 1] = { kind = street, x = x0 + w + half(sw), y = half(H), length = H, from = from }
                end
                cur = x0 + w + sw
              else
                cur = x0 + w + gap
              end
            end
            out.dropped = out.dropped + (count - k)
            -- Streets along the map between the rows of blocks, crossing the streets down it.
            if e.cross_streets and street ~= "none" and last then
              local sorted = {}
              for i, y in ipairs(ys) do sorted[i] = y end
              table.sort(sorted)
              for r = 1, #sorted - 1 do
                local y = half(sorted[r] + sorted[r + 1])
                local x0, x1 = a - half(sw), last + half(sw)
                -- It runs on to meet a road along the map at its height that ends or starts
                -- close by, when no building or lot stands between.
                for _, rd in ipairs(out.roads) do
                  if rd.along and rd.y == y then
                    local s = rd.x - half(rd.length)
                    local en = s + rd.length
                    if en < x0 and x0 - en <= M.JOIN and not built(en, y - 80, x0, y + 80) then x0 = en end
                    if s > x1 and s - x1 <= M.JOIN and not built(x1, y - 80, s, y + 80) then x1 = s end
                  end
                end
                along(street, x0, x1, y)
              end
            end
          else
            for _ = 1, count do
              local done = false
              local o = pick()
              local kw, kl = o[2], o[3]
              for _ = 1, 40 do
                local cx = a + half(kw) + R(math.max(1, b - a - kw + 1)) - 1
                local cy = 40 + half(kl) + R(math.max(1, H - 79 - kl)) - 1
                local x0, y0 = cx - half(kw), cy - half(kl)
                if not hits(x0, y0, x0 + kw, y0 + kl, gap) then
                  if empty() then lot(x0, y0, kw, kl) else put(o[1], x0, y0, kw, kl) end
                  done = true
                  break
                end
              end
              if not done then out.dropped = out.dropped + 1 end
            end
          end
        end
      end
      local rt = t.rooftops
      if type(rt) == "table" then
        local chance = math.floor(tonumber(rt.chance) or 50)
        local on
        if type(rt.on) == "table" then
          on = {}
          for _, o in ipairs(rt.on) do on[o] = true end
        end
        for i, b in ipairs(out.buildings) do
          local f = M.FOOT[b.object]
          if f and f[3] and (on == nil or on[b.object]) then
            if R(100) <= chance then out.rooftops[#out.rooftops + 1] = i end
          end
        end
      end
      -- Crossings: each road along the map with each road down it within its ends.
      for _, a in ipairs(out.roads) do
        if a.along then
          local x0 = a.x - half(a.length)
          for _, d in ipairs(out.roads) do
            if not d.along and d.x >= x0 and d.x <= x0 + a.length then
              out.crossings[#out.crossings + 1] = { x = d.x, y = a.y }
            end
          end
        end
      end
      return out
    end

    -- Types --------------------------------------------------------------------------------

    function M.define(id, t, owner)
      if type(t) ~= "table" or type(id) ~= "string" then return nil end
      owner = owner or id:match("^(.-):") or "lua"
      local full = id:find(":", 1, true) and id or (tostring(owner) .. ":" .. id)
      local d = {}
      for k, v in pairs(t) do d[k] = v end
      d.id, d.owner, d.key = full, owner, full:match(":(.*)$") or full
      -- Images: sprites (game image -> a held image), objects' and rooftops' images.
      local D = _G.QM.Data
      local function load(file)
        if type(file) ~= "string" then return file end
        return D and D.image and D.image(file) or nil
      end
      d.held = {}
      for name, s in pairs(type(t.sprites) == "table" and t.sprites or {}) do
        local file = type(s) == "string" and s or (type(s) == "table" and s.file)
        local img = type(file) == "string" and load(file) or (type(s) ~= "table" and s or (type(s) == "table" and s.image))
        if img ~= nil and type(img) ~= "string" then
          local h = { image = img }
          if type(s) == "table" then for a, b in pairs(s) do if a ~= "file" and a ~= "image" then h[a] = b end end end
          d.held[name] = h
        end
      end
      local Map = _G.QM.Map
      if Map and Map.prepare then
        if type(d.objects) == "table" then Map.prepare(d.objects, full) end
        if type(d.rooftops) == "table" then
          d.rooftops = (function(r) local c = {} for k, v in pairs(r) do c[k] = v end return c end)(d.rooftops)
          local one = { d.rooftops }
          Map.prepare(one, full .. ":rooftops")
        end
      end
      if (type(d.groups) == "table" or type(d.fixed) == "table") and M.Groups then M.Groups.prepare(d) end
      if M.types[full] == nil then M.list[#M.list + 1] = full end
      M.types[full] = d
      M.install()
      return d
    end

    function M.add(owner, types)
      if type(types) ~= "table" then return end
      local keys = {}
      for k in pairs(types) do keys[#keys + 1] = k end
      table.sort(keys)
      for _, k in ipairs(keys) do M.define(tostring(owner) .. ":" .. k, types[k], owner) end
    end
    function M.load(mod_id, t) M.add(mod_id, t) end

    function M.find(name, owner)
      if type(name) ~= "string" then return nil end
      if M.types[name] then return M.types[name] end
      if owner and M.types[tostring(owner) .. ":" .. name] then return M.types[tostring(owner) .. ":" .. name] end
      for _, id in ipairs(M.list) do
        if M.types[id].key == name then return M.types[id] end
      end
      return nil
    end

    -- [map] types: Classic's maps, by weight; "game" is the game's own field.
    function M.classic(owner, list)
      if type(list) ~= "table" then return end
      for i = #M.classics, 1, -1 do
        if M.classics[i].owner == owner then table.remove(M.classics, i) end
      end
      for _, e in ipairs(list) do
        if type(e) == "table" and type(e.type) == "string" then
          M.classics[#M.classics + 1] = { owner = owner, type = e.type, weight = tonumber(e.weight) or 1 }
        end
      end
      M.install()
    end

    function M.type()
      local p = rawget(_G, "player")
      return type(p) == "table" and p.qmMapType or nil
    end

    local function copied(list)
      local p = rawget(_G, "player")
      local out = {}
      for _, r in ipairs(type(p) == "table" and type(p[list]) == "table" and p[list] or {}) do
        local c = {}
        for k, v in pairs(r) do c[k] = v end
        out[#out + 1] = c
      end
      return out
    end
    function M.rooftops() return copied("qmRooftops") end
    function M.crossings() return copied("qmCrossings") end
    function M.lots() return copied("qmLots") end

    -- Building ------------------------------------------------------------------------------

    local function hold(d)
      local I = _G.QM.Images
      if not I then return end
      I.release("map_type")
      if not d then return end
      if type(d.background) == "string" and M.BACKGROUNDS[d.background] and not (d.held and d.held.bg) then
        if not d.bgImage then
          local ok, img = pcall(love.graphics.newImage, "sprites/" .. M.BACKGROUNDS[d.background] .. ".png")
          if ok then d.bgImage = img else warn(d.id .. ": background " .. d.background .. " could not be loaded") end
        end
        if d.bgImage then I.hold("map_type", I.LAYERS.maps, "bg", d.bgImage) end
      end
      I.hold_all("map_type", I.LAYERS.maps, d.held)
    end
    M.hold = hold

    -- A road as the game lays one: the strip, its floor, the ground cleared beside it, pebbles.
    local function lay_road(p, kind, x, H)
      H = H or 720
      local name = M.ROADS[kind] or "dirtRoad"
      local id = dice(9999999999)
      p.road = type(p.road) == "table" and p.road or {}
      local r
      for band = 0, math.ceil(H / 720) - 1 do
        local one = { name = name, x = x, y = 360 + 720 * band, size = 10, rotation = 0, cheeseID = id }
        p.road[#p.road + 1] = one
        r = r or one
      end
      p.groundType[#p.groundType + 1] = { name = kind == "cobble" and "concrete" or "", incline = 0, x = x - 80, y = 0,
        radius = 0, width = 90, length = H, offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no", parts = "no",
        smoke = "no", water = "no", cover = 0, cheeseID = id }
      if type(rawget(_G, "roadClear")) == "function" then pcall(roadClear, r) end
      for _, stem in ipairs({ "roadPebble", "dirt" }) do
        for _ = 1, math.floor(50 * (H / 720)) do
          p.deco[#p.deco + 1] = { name = stem .. dice(3), x = x + dice(160) - 80, y = dice(H), size = dice(20) / 2, imunity = 1 }
        end
      end
      return r
    end

    -- A road along the map: the road image turned, end to end from one end to the other, with
    -- its floor and pebbles. The game's roadClear works across x only, so nothing is cleared
    -- here: clear_roads runs once everything is down.
    local function lay_along(p, kind, x, y, length)
      local name = M.ROADS[kind] or "dirtRoad"
      local id = dice(9999999999)
      local x0 = x - half(length)
      -- The railway's image is shorter than the roads'.
      local piece, every = M.ALONG_MIN, 1100
      if kind == "rail" then piece, every = 822, 760 end
      local n = math.max(1, math.ceil(length / every))
      local step = n > 1 and (length - piece) / (n - 1) or 0
      p.road = type(p.road) == "table" and p.road or {}
      for i = 0, n - 1 do
        local cx = n > 1 and math.floor(x0 + half(piece) + i * step) or x
        p.road[#p.road + 1] = { name = name, x = cx, y = y, size = 10, rotation = math.pi / 2, cheeseID = id }
      end
      p.groundType[#p.groundType + 1] = { name = kind == "cobble" and "concrete" or "", incline = 0, x = x0, y = y - 45,
        radius = 0, width = length, length = 90, offSet = 0, noisy = "yes", noiseRange = 300, slowy = "no", parts = "no",
        smoke = "no", water = "no", cover = 0, cheeseID = id }
      for _, stem in ipairs({ "roadPebble", "dirt" }) do
        for _ = 1, math.max(10, math.floor(length / 25)) do
          p.deco[#p.deco + 1] = { name = stem .. dice(3), x = x0 + dice(length), y = y + dice(160) - 80, size = dice(20) / 2, imunity = 1 }
        end
      end
    end

    -- An empty lot: bare ground, dirt and pebbles where a building could stand.
    local function lay_lot(p, b)
      for _ = 1, 2 do
        p.bgPatch[#p.bgPatch + 1] = { x = b.x + dice(b.w) - half(b.w), y = b.y + dice(b.l) - half(b.l),
          rotation = math.rad(dice(360)), name = "bg" .. dice(6), scale = 2 }
      end
      for _ = 1, math.max(4, math.floor(b.w * b.l / 4000)) do
        p.deco[#p.deco + 1] = { name = (dice(2) == 1 and "dirt" or "roadPebble") .. dice(3),
          x = b.x + dice(b.w) - half(b.w), y = b.y + dice(b.l) - half(b.l), size = dice(20) / 2, imunity = 1 }
      end
    end

    -- Trees, rocks and leaves the scatter put on a road: trees move beside it, the rest go.
    local function clear_roads(p, roads)
      local function on(o, r)
        if r.along then
          return math.abs(o.y - r.y) < 80 and math.abs(o.x - r.x) < half(r.length)
        end
        return math.abs(o.x - r.x) < 80
      end
      -- A rock goes when any of it is on the road, not only its middle.
      local Map = _G.QM.Map
      local function rock_on(o, r)
        local f = Map and Map.footprint and Map.footprint(o, "rocks")
        if not f then return on(o, r) end
        if r.along then
          return f[2] < r.y + 80 and f[4] > r.y - 80 and f[3] > r.x - half(r.length) and f[1] < r.x + half(r.length)
        end
        return f[1] < r.x + 80 and f[3] > r.x - 80
      end
      for _, r in ipairs(roads) do
        for _, l in ipairs({ "leaves", "rocks" }) do
          local list = p[l]
          for i = #list, 1, -1 do
            local o = list[i]
            if type(o) == "table" and tonumber(o.x) and tonumber(o.y) and (l == "rocks" and rock_on(o, r) or on(o, r)) then table.remove(list, i) end
          end
        end
        for _, tr in ipairs(p.forest) do
          if type(tr) == "table" and tonumber(tr.x) and tonumber(tr.y) and on(tr, r) then
            if r.along then
              tr.y = tr.y < r.y and r.y - 100 or r.y + 100
            else
              tr.x = tr.x < r.x and r.x - 100 or r.x + 100
            end
          end
        end
      end
    end

    -- A rooftop kept on its roof: turned a quarter when it fits better across (unless the type
    -- gives its rotation), and made smaller when it still hangs over the walls.
    local function fit_roof(e, roof, turnable)
      local Map = _G.QM.Map
      if type(roof) ~= "table" or not (Map and Map.footprint) then return end
      local def = Map.OBJECTS and Map.OBJECTS[e.qmObject or ""]
      local list = def and def.list or "placeables"
      local rw, rl = roof[3] - roof[1] - 16, roof[4] - roof[2] - 16
      local function over()
        local f = Map.footprint(e, list)
        if not f then return 1 end
        return math.max((f[3] - f[1]) / rw, (f[4] - f[2]) / rl)
      end
      local k = over()
      if turnable and k > 1 then
        local a = e.rotation
        e.rotation = (tonumber(a) or 0) + math.pi / 2
        local k2 = over()
        if k2 < k then k = k2 else e.rotation = a end
      end
      if k > 1 and tonumber(e.size) then e.size = e.size / k end
    end

    -- A rooftop (rt: a rooftops table, its image prepared) on the building e, at x, y: an
    -- object with the high ground's aura, kept on the roof and drawn over it. The map type's
    -- rooftops and a group's (QM.Maps.Groups) both come here.
    function M.put_rooftop(p, rt, building, x, y, name)
      local Map = _G.QM.Map
      if not (Map and Map.place) then return nil end
      local object = rt.object or (rt.qmImage and "prop") or "sandBags"
      local aura = rt.aura
      if aura == nil and rt.buff ~= false then
        aura = { buff = rt.buff or "highGround", radius = tonumber(rt.radius) or 80, targets = "all" }
      end
      local e = Map.place(object, x, y, { image = rt.qmImage, image_key = rt.qmImageKey, size = rt.size,
        rotation = rt.rotation, cover = rt.cover, aura = aura, side = "allied", id = "rooftop" })
      if not e then return nil end
      fit_roof(e, building.qmBox, rt.rotation == nil)
      -- Drawn over the roof it stands on (QM.Map.roofs), with all its builder put down.
      for _, l in ipairs({ "placeables", "deco" }) do
        for _, o in ipairs(p[l]) do
          if o == e or (e.qmGroup ~= nil and o.qmGroup == e.qmGroup) then o.qmOnRoof = building.cheeseID end
        end
      end
      p.qmRooftops = type(p.qmRooftops) == "table" and p.qmRooftops or {}
      p.qmRooftops[#p.qmRooftops + 1] = { x = x, y = y, object = name }
      return e
    end

    -- A building with doors (its QM.Structures profile) is turned, half a turn (or a quarter
    -- when it is square), so a door faces a street within FACE_STREET, else an alley: a building
    -- beside it within FACE_ALLEY with no street between. Unturned when nothing is better.
    M.FACE_STREET, M.FACE_ALLEY = 400, 200
    local function face(e, roads, boxes)
      local St, Map = _G.QM.Structures, _G.QM.Map
      local b = e.qmBox
      if not (b and St and St.doors and Map and Map.turn) then return 0 end
      local doors = St.doors(e, "buildings")
      if #doors == 0 then return 0 end
      local cx, cy = (b[1] + b[3]) / 2, (b[2] + b[4]) / 2
      local function score(x, y, nx, ny)
        if math.abs(nx) >= math.abs(ny) then nx, ny = nx >= 0 and 1 or -1, 0 else nx, ny = 0, ny >= 0 and 1 or -1 end
        local best = 0
        for _, r in ipairs(roads) do
          local d
          if r.along then
            if ny ~= 0 and x >= r.x - half(r.length) and x <= r.x + half(r.length) then
              d = ny > 0 and (r.y - 80) - y or y - (r.y + 80)
            end
          elseif nx ~= 0 then
            d = nx > 0 and (r.x - 80) - x or x - (r.x + 80)
          end
          if d and d >= -40 and d <= M.FACE_STREET then best = math.max(best, 2000 - d) end
        end
        if best > 0 then return best end
        for _, o in ipairs(boxes) do
          if o ~= b then
            local d
            if ny ~= 0 and x > o[1] and x < o[3] then d = ny > 0 and o[2] - y or y - o[4]
            elseif nx ~= 0 and y > o[2] and y < o[4] then d = nx > 0 and o[1] - x or x - o[3] end
            if d and d >= 0 and d <= M.FACE_ALLEY then best = math.max(best, 1000 - d) end
          end
        end
        return best
      end
      local square = math.abs((b[3] - b[1]) - (b[4] - b[2])) <= 10
      local pick, top = 0, -1
      for _, q in ipairs(square and { 0, 2, 1, 3 } or { 0, 2 }) do
        local c, s = ({ [0] = 1, 0, -1, 0 })[q], ({ [0] = 0, 1, 0, -1 })[q]
        local got = 0
        for _, d in ipairs(doors) do
          local dx, dy = d.x - cx, d.y - cy
          got = math.max(got, score(cx + dx * c - dy * s, cy + dx * s + dy * c, d.nx * c - d.ny * s, d.nx * s + d.ny * c))
        end
        if got > top then pick, top = q, got end
      end
      if pick ~= 0 and Map.turn(e, pick) then return pick end
      return 0
    end
    M.face = face

    local function call(name, ...)
      local fn = rawget(_G, name)
      if type(fn) ~= "function" then return false end
      local ok, err = pcall(fn, ...)
      if not ok then warn(name .. ": " .. tostring(err)) end
      return ok
    end

    -- Per 1000 px of map, the most of each scatter (the game's own loops never give up).
    M.CAPS = { trees = 40, rocks = 10, hedges = 2, leaves = 150, flowers = 60, plants = 60, mud = 4, spots = 20, objects = 40 }
    local function capped(what, n, L, H)
      n = math.floor(tonumber(n) or 0)
      local most = math.floor(M.CAPS[what] * L / 1000 * ((H or 720) / 720))
      if n > most then
        warn(what .. ": " .. n .. " is more than this map holds; " .. most .. " are put down")
        n = most
      end
      return math.max(0, n)
    end

    -- The game's own scatter (createTree and the rest) fills 0 to 720 and keeps clear of what
    -- is there. On a taller map it runs once for each 720-high band, with the whole map moved up
    -- by the band's top while it runs, so it keeps clear of what is really there; n is shared
    -- out by the bands' heights.
    local SHIFTED = { "groundType", "deco", "placeables", "buildings", "forest", "rocks", "leaves", "bgPatch", "road", "lootables" }
    local function shift(p, dy)
      for _, l in ipairs(SHIFTED) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(e) == "table" and tonumber(e.y) then e.y = e.y + dy end
        end
      end
    end
    local function banded(p, H, name, n)
      if H <= 720 then return call(name, n) end
      local bands, left = math.ceil(H / 720), n
      for band = 0, bands - 1 do
        local top = band * 720
        local share = band == bands - 1 and left or math.floor(n * math.min(720, H - top) / H + 0.5)
        left = left - share
        if share > 0 then
          shift(p, -top)
          call(name, share)
          shift(p, top)
        end
      end
      return true
    end
    M.banded = banded

    -- The game's hedges, which pull trees and rocks into a line whatever stands there: one pulled
    -- into a building goes back to where it was.
    local function hedges(p, H, n)
      local was = {}
      for _, l in ipairs({ "forest", "rocks" }) do
        for _, o in ipairs(p[l]) do was[o] = o.x end
      end
      banded(p, H, "createHedge", n)
      local Map = _G.QM.Map
      for _, b in ipairs(Map and Map.occupied and Map.occupied() or {}) do
        if b[2] == "building" then
          local c = b[1]
          for o, x in pairs(was) do
            if o.x ~= x and o.x > c[1] and o.x < c[3] and o.y > c[2] and o.y < c[4] then o.x = x end
          end
        end
      end
    end

    function M.build(t, seed, snow)
      if type(t) == "string" then t = M.find(t) end
      local p = rawget(_G, "player")
      if type(t) ~= "table" or type(p) ~= "table" then return false end
      for _, l in ipairs({ "groundType", "deco", "placeables", "buildings", "forest", "rocks", "leaves", "bgPatch", "road", "lootables" }) do
        if type(p[l]) ~= "table" then p[l] = {} end
      end
      if snow == nil then snow = t.snow end
      seed = math.floor(tonumber(seed) or dice(2147483646))
      p.qmAreas, p.qmRidges, p.qmGroupBuffs = nil, nil, nil
      local saved
      if love and love.math and love.math.getRandomState then
        saved = love.math.getRandomState()
        love.math.setRandomSeed(seed)
      end
      -- The length: the type's, stretched by the Campaign battle's own field modifier.
      if tonumber(t.length) then
        local stretch = in_campaign(p) and (tonumber(p.bcModfieldIncrease) or 0) or 0
        p.endLine = math.floor(tonumber(t.length) * (1 + stretch / 100))
        -- Trench mode's five trenches run to 10000 whatever the map: never shorter than the game's.
        if p.gameType == 1 and p.mnb2SubGame == 8 then p.endLine = math.max(p.endLine, M.LENGTH) end
      end
      local L = tonumber(p.endLine) or M.LENGTH
      -- The height: the type's sets the map's (QM.Maps.size); one set by a type before is taken off.
      local H = M.height_of(t)
      if t.height then
        p.qmMapHeight, p.qmMapHeightBy = H, "map_type"
      elseif p.qmMapHeightBy == "map_type" then
        p.qmMapHeight, p.qmMapHeightBy = nil, nil
      end
      local C = _G.QM.Campaign
      if type(t.start) == "string" and C and C.BUILDERS and C.BUILDERS[t.start] then call(C.BUILDERS[t.start][1]) end
      local g = type(t.ground) == "table" and t.ground or {}
      local spots = capped("spots", g.spots or 50, L, H)
      for _ = 1, spots do
        p.bgPatch[#p.bgPatch + 1] = { x = dice(L + 200), y = dice(H), rotation = math.rad(dice(360)), name = "bg" .. dice(6), scale = dice(3) }
      end
      if (tonumber(g.mud) or 0) > 0 then banded(p, H, "createMud", capped("mud", g.mud, L, H)) end
      -- The buildings the start's builder put down, which the type's keep off.
      local taken = {}
      if type(t.start) == "string" and _G.QM.Map then
        for _, o in ipairs(_G.QM.Map.occupied()) do
          if o[2] == "building" then taken[#taken + 1] = o[1] end
        end
      end
      local plan = M.plan(t, seed, L, taken)
      if plan.dropped > 0 then warn(t.id .. ": " .. plan.dropped .. " buildings did not fit") end
      for _, r in ipairs(plan.roads) do
        if r.along then lay_along(p, r.kind, r.x, r.y, r.length) else lay_road(p, r.kind, r.x, H) end
      end
      for _, b in ipairs(plan.lots) do lay_lot(p, b) end
      p.qmCrossings, p.qmLots = plan.crossings, plan.lots
      -- The roads along the map, { from, to, y }: vehicles come onto them (QM.Vehicles.settle).
      p.qmRoadsAlong = {}
      for _, r in ipairs(plan.roads) do
        if r.along and r.kind ~= "rail" then p.qmRoadsAlong[#p.qmRoadsAlong + 1] = { r.x - half(r.length), r.x + half(r.length), r.y } end
      end
      local Map = _G.QM.Map
      local made = {}
      -- What the type's own entries put down, for the Maps view: { list, index, box }.
      local marks = {}
      M.last_entries = marks
      for _, r in ipairs(plan.roads) do
        if r.from then
          local long, wide = half(r.length), 80
          marks[#marks + 1] = { r.from[1], r.from[2], r.along and { r.x - long, r.y - wide, r.x + long, r.y + wide }
            or { r.x - wide, r.y - long, r.x + wide, r.y + long } }
        end
      end
      for i, b in ipairs(plan.buildings) do
        made[i] = Map and Map.place(b.object, b.x, b.y, { center = true, id = "map_type" }) or nil
        if made[i] and b.from then
          marks[#marks + 1] = { b.from[1], b.from[2], made[i].qmBox or { b.x - half(b.w), b.y - half(b.l), b.x + half(b.w), b.y + half(b.l) } }
        end
      end
      local boxes = {}
      for i = 1, #plan.buildings do
        if made[i] and made[i].qmBox then boxes[#boxes + 1] = made[i].qmBox end
      end
      for i = 1, #plan.buildings do
        if made[i] then face(made[i], plan.roads, boxes) end
      end
      p.qmRooftops = {}
      local rt = t.rooftops
      for _, i in ipairs(plan.rooftops) do
        local b = plan.buildings[i]
        if made[i] and type(rt) == "table" then M.put_rooftop(p, rt, made[i], b.x, b.y, b.object) end
      end
      if (tonumber(t.trees) or 0) > 0 then banded(p, H, "createTree", capped("trees", t.trees, L, H)) end
      if (tonumber(t.rocks) or 0) > 0 then banded(p, H, "createRock", capped("rocks", t.rocks, L, H)) end
      if (tonumber(t.hedges) or 0) > 0 then hedges(p, H, capped("hedges", t.hedges, L, H)) end
      for _, k in ipairs({ { "leaves", "createLeave" }, { "flowers", "createFlower" }, { "plants", "createPlant" } }) do
        if (tonumber(g[k[1]]) or 0) > 0 then banded(p, H, k[2], capped(k[1], g[k[1]], L, H)) end
      end
      clear_roads(p, plan.roads)
      -- Objects: each where the whole of it is clear of the buildings and the objects already
      -- down. on_roads = true puts all of an entry on the roads, turned along them; false keeps
      -- them off; unset, things a street has (vehicles, carts, crates, barrels, barricades,
      -- rubble: QM.Map.OBJECTS' roads) stand on one a third of the time, the rest keep off.
      local left = math.floor(M.CAPS.objects * L / 1000 * (H / 720))
      local occ = Map and Map.occupied and Map.occupied() or {}
      local dropped = 0
      for oi, o in ipairs(type(t.objects) == "table" and t.objects or {}) do
        local def = Map and Map.OBJECTS[o.object or "prop"]
        local roads = plan.roads
        local share = o.on_roads == true and 1 or (o.on_roads == nil and def and def.roads and #roads > 0) and 3 or 0
        if def and not (o.on_roads == true and #roads == 0) then
          local on_road = false
          local function spot()
            if not on_road then return 600 + dice(math.max(1, L - 700)), 40 + dice(H - 80) end
            local r = roads[dice(#roads)]
            -- Along the road (vehicles), across it (roadblocks), or as it falls. An image's
            -- long side is its length: a car drawn across the screen, a truck drawn down it.
            local way = def.roads
            if o.on_roads == true and type(way) ~= "string" then way = "along" end
            local deg
            if way == "along" or way == "across" then
              local im = o.qmImage or rawget(_G, def.image or (def.images and def.images[1]) or "")
              local tall = type(im) ~= "string" and im ~= nil and im.getWidth and im:getHeight() > im:getWidth()
              local lengthwise = (r.along and 1 or 0) + (tall and 1 or 0) + (way == "across" and 1 or 0)
              deg = dice(17) - 9 + (lengthwise % 2 == 1 and 0 or 90) + (dice(2) == 1 and 0 or 180)
            end
            if r.along then
              local x0 = math.max(600, r.x - half(r.length))
              local x1 = math.min(L - 100, r.x + half(r.length))
              if x1 <= x0 then return nil end
              return x0 + dice(x1 - x0), r.y + dice(81) - 41, deg
            end
            return r.x + dice(41) - 21, 60 + dice(H - 120), deg
          end
          local function check(e, list)
            local b = Map.footprint(e, list)
            if not b then return true end
            if b[2] < 0 or b[4] > H then return false end
            if not Map.fits_in(occ, b, { roads = on_road, pad = 15 }) then return false end
            occ[#occ + 1] = { b, "object", e }
            marks[#marks + 1] = { "objects", oi, b }
            return true
          end
          for _ = 1, math.max(1, math.floor(tonumber(o.count) or 1)) do
            if left <= 0 then break end
            on_road = share > 0 and dice(share) == 1
            local one = {}
            for k, v in pairs(o) do one[k] = v end
            one.count, one.at, one.spread, one.line, one.on_roads = 1, nil, 0, false, nil
            if Map.place_entry(one, { id = "map_type", side = o.side or "allied", by = "allied",
                spot = spot, check = check, tries = 40 }) == 0 then
              dropped = dropped + 1
            end
            left = left - 1
          end
        end
      end
      if dropped > 0 then warn(t.id .. ": " .. dropped .. " objects found no room") end
      -- Known before the groups, whose looks go by it; M.snow clears the ground after them.
      if snow == true or snow == "patchy" then p.snowDay = 1 elseif snow == false then p.snowDay = 0 end
      -- Groups, after the type's own keys and on random numbers of their own.
      if (type(t.groups) == "table" or type(t.fixed) == "table" or type(t.areas) == "table") and M.Groups then M.Groups.build(t, seed, t.owner) end
      -- Deco to the end, so the game's check for an empty far end keeps the length.
      p.deco[#p.deco + 1] = { name = "dirt1", x = L + 300, y = 360, size = 2, rotation = 0 }
      M.snow(p, snow)
      p.qmMapType, p.qmMapSeed = t.id, seed
      if saved then love.math.setRandomState(saved) end
      hold(t)
      local E = _G.QM.Events
      if E and E.emit then E.emit("map_type_built", t.id, seed) end
      return true
    end

    -- Snow. The game's snowDay only makes snow fall, and only at the Ardennes steps or on a cold
    -- morning (ai.lua); its ground goes by the step (preGameAdmin). A map's snow sets both:
    -- true is snowy ground, snow falling at any step and in any mode, and no grass or mud
    -- patches; "patchy" keeps the builder's patches and mud on the snow; false is the plain
    -- ground where the step's would be snowy, and no snow falling. A map's own background wins.
    -- player.qmSnow keeps it for the map (the game's mapReset clears it, a QuarterMaster hook);
    -- the ground is held under the maps' layer while a battle runs.
    local grounds = {}
    local function ground(name)
      if grounds[name] == nil then
        local ok, img = pcall(function() return love.graphics.newImage("sprites/" .. name .. ".png") end)
        grounds[name] = ok and img or false
      end
      return grounds[name] or nil
    end
    -- The steps whose ground the game draws as snow (menu_goButton, whose ground is the last).
    local function snowy_step(p)
      local g = tonumber(p.gainz) or 0
      local C = _G.QM.Campaign
      if C and C.vanillaStep then g = C.vanillaStep(g) end
      return in_campaign(p) and g > 186 and g < 216
    end
    local function snow_ground()
      local I = _G.QM.Images
      if not I then return end
      I.release("snow")
      local p = rawget(_G, "player")
      local s = type(p) == "table" and p.qmSnow
      local img
      if s == "full" or s == "patchy" then img = ground("bgSnow")
      elseif s == "none" and snowy_step(p) then img = ground("bg") end
      if img then I.hold("snow", I.LAYERS.maps - 1, "bg", img) end
    end
    function M.snow(p, value)
      if value == nil or type(p) ~= "table" then return end
      if value == false then
        p.snowDay, p.qmSnow = 0, "none"
      elseif value == true or value == "patchy" then
        p.snowDay, p.qmSnow = 1, value == true and "full" or "patchy"
        if value == true then
          for i = #(p.bgPatch or {}), 1, -1 do
            local n = p.bgPatch[i].name
            -- The game's ground patches go under the snow; a mod's own pictures stay (their looks
            -- can have snow of their own).
            if type(n) == "string" and n:match("^bg%d$") and p.bgPatch[i].qmArt == nil then table.remove(p.bgPatch, i) end
          end
          for i = #(p.deco or {}), 1, -1 do
            local d = p.deco[i]
            if type(d) == "table" and type(d.name) == "string" and d.name:match("^mudSpot%d$") then
              if d.cheeseID and type(rawget(_G, "deleteRelatedCover")) == "function" then pcall(deleteRelatedCover, d.cheeseID) end
              table.remove(p.deco, i)
            end
          end
        end
      else
        warn("snow is true, \"patchy\" or false, not " .. tostring(value))
        return
      end
      snow_ground()
    end
    _G.__qm_snowing = function()
      local p = rawget(_G, "player")
      return type(p) == "table" and (p.qmSnow == "full" or p.qmSnow == "patchy")
    end

    -- Classic: one of [map] types by weight; "game" is the game's own field.
    function M.pick_classic()
      local pool, total = {}, 0
      for _, c in ipairs(M.classics) do
        local d = c.type == "game" and "game" or M.find(c.type, c.owner)
        if d and c.weight > 0 then
          pool[#pool + 1] = { d = d, w = c.weight }
          total = total + c.weight
        elseif not d then
          warn(tostring(c.owner) .. ": [map] types: there is no map type " .. tostring(c.type))
        end
      end
      if total <= 0 then return nil end
      local r = (dice(1000000) - 1) / 1000000 * total
      for _, c in ipairs(pool) do
        r = r - c.w
        if r < 0 then return c.d end
      end
      return pool[#pool].d
    end

    local function wrap(name, fn)
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(...) return fn(game, ...) end end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    function M.install()
      if M.installed or type(rawget(_G, "createMNB2Map")) ~= "function" then return end
      M.installed = true
      -- Classic's open field.
      wrap("createMNB2Map", function(game, ...)
        local p = rawget(_G, "player")
        local d = #M.classics > 0 and M.pick_classic() or nil
        if type(d) == "table" then
          local ok, err = pcall(M.build, d)
          if ok and err then return end
          warn(d.id .. ": " .. tostring(err) .. "; the game's field instead")
        end
        if type(p) == "table" then p.qmMapType, p.qmRooftops, p.qmCrossings, p.qmLots, p.qmRoadsAlong, p.qmAreas, p.qmRidges, p.qmGroupBuffs = nil, nil, nil, nil, nil, nil, nil, nil end
        hold(nil)
        return game(...)
      end)
      -- The Campaign's builder (QM.Campaign) asks for a map type when its entry names one; a map
      -- the game builds itself lets go of a type's images.
      if type(rawget(_G, "generateBiome")) == "function" then
        wrap("generateBiome", function(game, ...)
          local p = rawget(_G, "player")
          if type(p) == "table" then p.qmMapType, p.qmRooftops, p.qmCrossings, p.qmLots, p.qmRoadsAlong, p.qmAreas, p.qmRidges, p.qmGroupBuffs = nil, nil, nil, nil, nil, nil, nil, nil end
          hold(nil)
          return game(...)
        end)
      end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("game_loaded", function()
        local p = rawget(_G, "player")
        hold(type(p) == "table" and p.qmMapType and M.types[p.qmMapType] or nil)
        snow_ground()
      end, "qm:maps")
      E.on("battle_start", function() snow_ground() end, "qm:maps")
      E.on("battle_end", function()
        local I = _G.QM.Images
        if I then I.release("snow") end
      end, "qm:maps")
    end
  end
end
