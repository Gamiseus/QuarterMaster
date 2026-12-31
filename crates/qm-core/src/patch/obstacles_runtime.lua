-- QuarterMaster: obstacles for the game's own steering (QM.Obstacles)
-- A list that is empty until a mod or a map type adds to it. The game steers a soldier round
-- fire and wire on the way to his order (includes/infantryHazards.lua); with the `obstacles`
-- feature its search also looks at this list, so soldiers go round what is on it the way they
-- go round a fire. QuarterMaster adds nothing to it on its own.
--   QM.Obstacles.add(spec[, owner])   spec: x, y (the centre) and r (a circle) or w, h (a box,
--                                     full width and height), or box = { x0, y0, x1, y1 };
--                                     margin (px kept clear all round, 0); tag (any name);
--                                     side ("allied" or "axis": only that side's soldiers
--                                     go round it); other plain fields are kept. Returns the
--                                     entry.
--   QM.Obstacles.remove(entry)        takes it off (or by its id)
--   QM.Obstacles.move(entry, x, y)    a new centre
--   QM.Obstacles.changed()            after changing an entry's fields yourself
--   QM.Obstacles.clear([owner])       all of them, or those one owner added
--   QM.Obstacles.list([tag])          the entries (the battle's own table when no tag)
--   QM.Obstacles.at(x, y)             the entries holding a point (margins included)
--   QM.Obstacles.crossing(x1, y1, x2, y2[, soldier])  the nearest entry on the line (for him),
--                                     and its distance
--   QM.Obstacles.ignore(soldier, who) he goes round none (true), or none of one owner's; false
--                                     ends it. Not saved.
--   QM.Obstacles.configure(t)         lookahead (px, the game's 260 unless set, or { share, min, max }: that share of the way left), chain (extra
--                                     steps round touching obstacles, 8), player_soldiers
--                                     (true: the player's soldiers in the Campaign and
--                                     Mazocore are steered too, as the game steers all in
--                                     Classic)
--   QM.Obstacles.config()             the settings now
-- The list is the battle's (player.qmObstacles): saved with it, cleared when the game resets
-- the map, moved with Mazocore's world. Entries are kept in a grid of 128 px cells; a check
-- walks only the cells its line crosses.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Obstacles then
    local O = { version = 0, cfg = { lookahead = nil, chain = 8, player_soldiers = false } }
    _G.QM.Obstacles = O
    local floor, abs, huge, sqrt = math.floor, math.abs, math.huge, math.sqrt
    local CELL = 128
    O.CELL = CELL

    -- Read by the game's steering once QuarterMaster's hooks are in.
    __qm_obstacles_on, __qm_obstacles_chain, __qm_lookahead, __qm_obstacles_player = false, 0, nil, false
    __qm_obstacles_for = nil -- the soldier the game is steering
    local ignoring = setmetatable({}, { __mode = "k" })

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Obstacles", tostring(msg)) else print("[QM][Obstacles] " .. tostring(msg)) end end

    local function list(make)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return nil end
      if make and type(p.qmObstacles) ~= "table" then p.qmObstacles = {} end
      return type(p.qmObstacles) == "table" and p.qmObstacles or nil
    end

    local function num(v) return type(v) == "number" and v == v and abs(v) < huge end

    -- The block the game's steering works with: half sizes, the margin in them.
    local function block_of(e)
      local m = num(e.margin) and e.margin or 0
      if num(e.r) then
        local r = e.r + m
        return { x = e.x, y = e.y, w = r, h = r, radius = r, entry = e }
      end
      return { x = e.x, y = e.y, w = e.w / 2 + m, h = e.h / 2 + m, entry = e }
    end
    local function valid(e)
      return type(e) == "table" and num(e.x) and num(e.y)
        and ((num(e.r) and e.r > 0) or (num(e.w) and num(e.h) and e.w > 0 and e.h > 0))
    end

    -- The grid, built again when the list or the version changes (a save loaded, an edit).
    local grid, built_list, built_version, blocks = {}, nil, -1, 0
    local function key(i, j) return (i + 100000) * 1000000 + (j + 100000) end
    local function index()
      local l = list(false)
      if l == built_list and O.version == built_version then return grid end
      grid, built_list, built_version, blocks = {}, l, O.version, 0
      for _, e in ipairs(l or {}) do
        if valid(e) then
          local b = block_of(e)
          blocks = blocks + 1
          for i = floor((b.x - b.w) / CELL), floor((b.x + b.w) / CELL) do
            for j = floor((b.y - b.h) / CELL), floor((b.y + b.h) / CELL) do
              local k = key(i, j)
              local c = grid[k]
              if not c then c = {} grid[k] = c end
              c[#c + 1] = b
            end
          end
        end
      end
      return grid
    end
    O._index = index

    -- Every block in the cells a line crosses, once each (fn returns true to stop).
    local stamp = 0
    local function on_line(x0, y0, x1, y1, fn)
      local g = index()
      stamp = stamp + 1
      local i, j = floor(x0 / CELL), floor(y0 / CELL)
      local ie, je = floor(x1 / CELL), floor(y1 / CELL)
      local dx, dy = x1 - x0, y1 - y0
      local si, sj = dx > 0 and 1 or -1, dy > 0 and 1 or -1
      local tdx = dx ~= 0 and abs(CELL / dx) or huge
      local tdy = dy ~= 0 and abs(CELL / dy) or huge
      local tmx = dx > 0 and ((i + 1) * CELL - x0) / dx or (dx < 0 and (i * CELL - x0) / dx or huge)
      local tmy = dy > 0 and ((j + 1) * CELL - y0) / dy or (dy < 0 and (j * CELL - y0) / dy or huge)
      local steps = abs(ie - i) + abs(je - j)
      for s = 0, steps do
        if s > 0 then
          if tmx < tmy then tmx, i = tmx + tdx, i + si else tmy, j = tmy + tdy, j + sj end
        end
        local c = g[key(i, j)]
        if c then
          for n = 1, #c do
            local b = c[n]
            if b.seen ~= stamp then
              b.seen = stamp
              if fn(b) then return end
            end
          end
        end
      end
    end

    local function inside(b, x, y)
      x, y = x - b.x, y - b.y
      if b.radius then return x * x + y * y < b.radius * b.radius end
      return abs(x) < b.w and abs(y) < b.h
    end
    -- The game's own test, for crossing() outside its steering.
    local function crosses(b, x, y, tx, ty)
      local dx, dy = tx - x, ty - y
      x, y = x - b.x, y - b.y
      if abs(2 * x + dx) >= 2 * b.w + abs(dx) or abs(2 * y + dy) >= 2 * b.h + abs(dy) then return false end
      if b.radius then
        local t = math.min(1, math.max(0, -(x * dx + y * dy) / math.max(1, dx * dx + dy * dy)))
        return (x + t * dx) ^ 2 + (y + t * dy) ^ 2 < b.radius * b.radius
      end
      return abs(x * dy - y * dx) < b.w * abs(dy) + b.h * abs(dx)
    end

    -- The game's obstacle search asks this (infantryHazards.lua): the nearest of ours on the
    -- line, by the game's crosses and contains. One the soldier stands in does not hold him.
    function __qm_obstacles_near(x, y, tx, ty, nearest, best, cross, contains, clearance)
      local who = __qm_obstacles_for
      local skip = who and ignoring[who]
      if skip == true then return nearest, best end
      on_line(x, y, tx, ty, function(b)
        local e = b.entry
        if who and (skip and e.owner == skip or e.side and e.side ~= who.faction) then return end
        if cross(b, x, y, tx, ty, clearance) and not contains(b, x, y) then
          local d = (x - b.x) ^ 2 + (y - b.y) ^ 2
          if not best or d < best then nearest, best = b, d end
        end
      end)
      return nearest, best
    end

    -- Once per infantry update, after the game's own refresh.
    function __qm_obstacles_refresh(p)
      local l = type(p) == "table" and type(p.qmObstacles) == "table" and p.qmObstacles or nil
      __qm_obstacles_on = l ~= nil and #l > 0
      if __qm_obstacles_on then index() end
      __qm_obstacles_chain = __qm_obstacles_on and (tonumber(O.cfg.chain) or 0) or 0
      local look = O.cfg.lookahead
      __qm_lookahead = look and function(length)
        if type(look) == "number" then return look end
        return math.max(look.min, math.min(look.max, look.share * length))
      end or nil
      __qm_obstacles_player = O.cfg.player_soldiers == true
    end

    local next_id = 0
    function O.add(spec, owner)
      if type(spec) ~= "table" then warn("add: a table is needed") return nil end
      local e = {}
      for k, v in pairs(spec) do
        local t = type(v)
        if t == "number" or t == "string" or t == "boolean" then e[k] = v end
      end
      if type(spec.box) == "table" then
        local b = spec.box
        if not (num(b[1]) and num(b[2]) and num(b[3]) and num(b[4])) then warn("add: box needs four numbers") return nil end
        e.x, e.y = (b[1] + b[3]) / 2, (b[2] + b[4]) / 2
        e.w, e.h = abs(b[3] - b[1]), abs(b[4] - b[2])
      end
      if owner ~= nil then e.owner = tostring(owner) end
      if e.side ~= nil and e.side ~= "allied" and e.side ~= "axis" then warn('add: side is "allied" or "axis"') e.side = nil end
      if not valid(e) then warn("add: needs x, y and r, or w and h, or box (" .. tostring(e.owner or e.tag or "?") .. ")") return nil end
      local l = list(true)
      if not l then return nil end
      next_id = next_id + 1
      e.id = e.id or ((e.owner or "qm") .. ":" .. next_id .. ":" .. #l)
      l[#l + 1] = e
      O.version = O.version + 1
      return e
    end

    function O.remove(entry)
      local l = list(false)
      if not l then return false end
      for i = #l, 1, -1 do
        if l[i] == entry or l[i].id == entry then
          table.remove(l, i)
          O.version = O.version + 1
          return true
        end
      end
      return false
    end

    function O.move(entry, x, y)
      if type(entry) ~= "table" or not num(x) or not num(y) then return false end
      entry.x, entry.y = x, y
      O.version = O.version + 1
      return true
    end

    function O.changed() O.version = O.version + 1 end

    function O.clear(owner)
      local l = list(false)
      if not l then return end
      if owner == nil then
        for i = #l, 1, -1 do l[i] = nil end
      else
        owner = tostring(owner)
        for i = #l, 1, -1 do if l[i].owner == owner then table.remove(l, i) end end
      end
      O.version = O.version + 1
    end

    function O.list(tag)
      local l = list(false) or {}
      if tag == nil then return l end
      local out = {}
      for _, e in ipairs(l) do if e.tag == tag then out[#out + 1] = e end end
      return out
    end

    function O.at(x, y)
      local out = {}
      if not (num(x) and num(y)) then return out end
      on_line(x, y, x, y, function(b) if inside(b, x, y) then out[#out + 1] = b.entry end end)
      return out
    end

    function O.ignore(soldier, who)
      if type(soldier) ~= "table" then return end
      if who == nil or who == false then ignoring[soldier] = nil
      else ignoring[soldier] = who == true or tostring(who) end
    end

    function O.crossing(x1, y1, x2, y2, soldier)
      if not (num(x1) and num(y1) and num(x2) and num(y2)) then return nil end
      local was = __qm_obstacles_for
      __qm_obstacles_for = type(soldier) == "table" and soldier or nil
      local near, best = __qm_obstacles_near(x1, y1, x2, y2, nil, nil, crosses, inside)
      __qm_obstacles_for = was
      return near and near.entry, best and sqrt(best)
    end

    function O.configure(t)
      if type(t) ~= "table" then return end
      if t.lookahead ~= nil then
        local v = t.lookahead
        if type(v) == "table" then
          local share, least, most = tonumber(v.share), tonumber(v.min) or 260, tonumber(v.max) or math.huge
          if not share or share <= 0 or share > 1 or least <= 0 or most < least then
            warn("configure: lookahead takes share (above 0, up to 1), min and max (min above 0, no more than max)")
          else O.cfg.lookahead = { share = share, min = least, max = most } end
        elseif v == false then O.cfg.lookahead = nil
        elseif (tonumber(v) or 0) > 0 then O.cfg.lookahead = tonumber(v)
        else warn("configure: lookahead is a distance above 0, or a table with share, min and max") end
      end
      if t.chain ~= nil then O.cfg.chain = math.max(0, math.floor(tonumber(t.chain) or 0)) end
      if t.player_soldiers ~= nil then O.cfg.player_soldiers = t.player_soldiers == true end
    end

    function O.config()
      return { lookahead = O.cfg.lookahead, chain = O.cfg.chain, player_soldiers = O.cfg.player_soldiers }
    end

    -- A new map: the game's mapReset empties its lists; ours goes too, before the map is built
    -- (a map type's marks go in while it is).
    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      local f = rawget(_G, name)
      if type(f) == "function" then rawset(_G, name, make(f)) end
    end
    function O.install()
      if not O.reset_wrapped and type(rawget(_G, "mapReset")) == "function" then
        O.reset_wrapped = true
        wrap("mapReset", function(game) return function(...)
          local p = rawget(_G, "player")
          if type(p) == "table" then p.qmObstacles = nil end
          O.version = O.version + 1
          return game(...)
        end end)
      end
      -- Mazocore moves every coordinate back as the squad advances (includes/worldOrigin.lua).
      local origin = package.loaded["includes/worldOrigin"]
      if not O.shift_wrapped and type(origin) == "table" and type(origin.shift) == "function" then
        O.shift_wrapped = true
        local shift = origin.shift
        origin.shift = function(p, delta, ...)
          local moved, amount = shift(p, delta, ...)
          if moved and type(p) == "table" and type(p.qmObstacles) == "table" then
            amount = tonumber(amount) or tonumber(delta) or 0
            for _, e in ipairs(p.qmObstacles) do
              if num(e.x) then e.x = e.x - amount end
            end
            O.version = O.version + 1
          end
          return moved, amount
        end
      end
    end
    O.install()

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", O.install, "qm:obstacles")
      E.on("game_loaded", function() O.install() O.version = O.version + 1 end, "qm:obstacles")
    end
  end
end
