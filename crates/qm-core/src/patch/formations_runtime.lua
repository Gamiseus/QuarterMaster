-- QuarterMaster: formations (QM.Formations, [formations], feature formations)
-- A pattern of places a mod designs, and soldiers who take them, turn with their leader and keep
-- them as they go. Built on QM.AI's plans: a man in a formation has a plan that follows its leader.
--   QM.Formations.define(name, def)   def: shape (a name of SHAPES) or slots: rows of text, the top
--       the front, a letter a place, "." or a space none; or { forward, right, role } numbers in
--       spacings; or a function(n) that returns such numbers. spacing (pixels, or { across, deep };
--       40), roles { letter = "any" | "leader" | a class or unit | a list of them }, overflow
--       ("last_row": more men than places stand in further rows as the last one, "whole": in the
--       whole pattern again, behind), obstruction (times what men close together take off their aim)
--   QM.Formations.places(name, who, x, y, facing[, opts])  the places for so many men, or for these
--       (then each with its man): { x, y, man }, the leader's first, at x, y. Nobody moves
--   QM.Formations.form(men, name[, opts])  men take it up behind men[1] and keep it: whatever moves
--       him moves them. opts: x, y (he goes there), facing (degrees on the map: 0 right, 90 down),
--       spacing, now = true (they stand there at once), and a plan's: contact, calm, hear, retreat,
--       morale, sight, fire. Returns the leader
--   QM.Formations.of(man)     { name, leader, men, facing }, or nil
--   QM.Formations.leave(man)  he goes his own way; the others close up
--   QM.Formations.player(name | nil)  the player's orders to several soldiers at once put them in it
-- Too few men: the leader, the places whose role somebody has, then the rest from the front. When
-- somebody falls the places are dealt again; whoever still has one that counts keeps it. When the
-- leader falls the nearest man takes over his place and his plan. The slowest sets the pace: the
-- others walk slower, and the leader waits for those who fell behind.
-- A formation is plain values on its men (qmPlan, and the leader's qmForm), so the save keeps it.
do
  local A = _G.QM and _G.QM.AI
  if A and A.plan and not _G.QM.Formations then
    local F = { defs = {}, SHAPES = {} }
    _G.QM.Formations = F
    local RATE = 4      -- looks a second at each formation
    local LATE = 72     -- pixels behind his place at which the leader stands and waits
    local GIVE_UP = 12  -- seconds he waits for a man who gets no nearer to his place
    local weak = { __mode = "k" }
    local groups, clock, watching = {}, 0, false
    local member, pace, scaled = setmetatable({}, weak), setmetatable({}, weak), {}
    local cos, sin, sqrt, abs, max, min, pi, floor = math.cos, math.sin, math.sqrt, math.abs, math.max, math.min, math.pi, math.floor
    local atan2 = math.atan2 or math.atan

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Formations", tostring(msg)) else print("[QM][Formations] " .. tostring(msg)) end end
    local function num(v) return type(v) == "number" and v == v and v or nil end
    F.member = member
    local function troops() local p = rawget(_G, "player") return type(p) == "table" and type(p.deployedTroops) == "table" and p.deployedTroops or {} end
    local function alive(d) return type(d) == "table" and d.dead ~= 1 and (num(d.health) or 0) > 0 end
    local function wrap_pi(a) return (a + pi) % (2 * pi) - pi end

    -- Patterns -----------------------------------------------------------------------------------

    -- The k-th place out from the middle, right and left in turn: 0, 1, -1, 2, -2 ...
    local function out(k) return (k % 2 == 1 and 1 or -1) * floor((k + 1) / 2) end
    local S = F.SHAPES
    function S.line(k) return 0, out(k) end
    function S.file(k) return -k, 0 end
    function S.column(k) return -floor(k / 2), k % 2 end
    function S.wedge(k) return -abs(out(k)), out(k) end
    function S.vee(k) return abs(out(k)), out(k) end
    function S.echelon_right(k) return -k, k end
    function S.echelon_left(k) return -k, -k end
    F.OVERFLOW = { last_row = true, whole = true }

    local function role_of(r, at)
      if r == nil or r == "any" then return nil end
      if r == "leader" then return { leader = true } end
      local set = {}
      for _, c in ipairs(type(r) == "table" and r or { r }) do
        if type(c) ~= "string" then warn(at .. ": a role is any, leader, a class, a unit or a list of them") return nil end
        set[c] = true
      end
      return { is = set }
    end

    -- Rows of text as places { forward, right, role, row } in spacings, the front row first and in
    -- a row the middle first.
    local function read_rows(rows, roles, at)
      local wide, slots = 0, {}
      for _, r in ipairs(rows) do wide = max(wide, #r) end
      for y, r in ipairs(rows) do
        local row = {}
        for x = 1, #r do
          local c = r:sub(x, x)
          if c ~= "." and c ~= " " then row[#row + 1] = { 1 - y, x - (wide + 1) / 2, role_of(roles[c], at .. ".roles." .. c), y } end
        end
        table.sort(row, function(a, b)
          if abs(a[2]) ~= abs(b[2]) then return abs(a[2]) < abs(b[2]) end
          return a[2] > b[2]
        end)
        for _, s in ipairs(row) do slots[#slots + 1] = s end
      end
      return slots, #rows
    end
    local function read_places(list, at)
      local slots, deep = {}, 0
      for i, s in ipairs(list) do
        local f, r = type(s) == "table" and num(s[1]), type(s) == "table" and num(s[2])
        if f and r then
          slots[#slots + 1] = { f, r, role_of(s[3], at), f }
          deep = max(deep, 1 - floor(f))
        else warn(at .. ": place " .. i .. " is { forward, right, role }; left out") end
      end
      return slots, deep
    end
    local function spacing_of(v)
      if type(v) == "table" then v = { num(v[1]), num(v[2]) or num(v[1]) } else v = { num(v), num(v) } end
      return v[1] and v[1] > 0 and v[2] > 0 and v or nil
    end

    function F.define(name, def, owner)
      if type(name) ~= "string" or name == "" or type(def) ~= "table" then warn("define: a name and a table") return nil end
      local d = { name = name, owner = owner, obstruction = num(def.obstruction), spacing = spacing_of(def.spacing) or { 40, 40 }, overflow = def.overflow or "last_row" }
      if def.spacing ~= nil and not spacing_of(def.spacing) then warn(name .. ".spacing is pixels, or { across, deep }; 40 is used") end
      if not F.OVERFLOW[d.overflow] then warn(name .. ".overflow is last_row or whole, not " .. tostring(d.overflow)) d.overflow = "last_row" end
      local roles = type(def.roles) == "table" and def.roles or {}
      if type(def.slots) == "function" then d.fn = def.slots
      elseif type(def.slots) == "table" and def.slots[1] ~= nil then
        if type(def.slots[1]) == "string" then d.slots, d.deep = read_rows(def.slots, roles, name)
        else d.slots, d.deep = read_places(def.slots, name) end
        if #d.slots == 0 then warn(name .. ".slots has no place in it") return nil end
      elseif S[def.shape] then d.shape = S[def.shape]
      else warn(name .. " needs a shape (line, file, column, wedge, vee, echelon_left, echelon_right) or slots") return nil end
      if d.obstruction and _G.QM.Weapons then _G.QM.Weapons.watch_obstruction() end
      F.defs[name] = d
      return d
    end
    for name in pairs(S) do F.define(name, { shape = name }) end
    function F.load(mod_id, t) for name, def in pairs(t or {}) do F.define(name, def, mod_id) end end
    local function def_of(name)
      local d = F.defs[name]
      if not d then warn("there is no formation " .. tostring(name)) end
      return d
    end

    -- The pattern for n men: places in pixels from the leader's, which comes first.
    local function layout(def, n, spacing)
      local list, deep = def.slots, def.deep
      if def.fn then
        local ok, r = pcall(def.fn, n)
        if ok and type(r) == "table" then list, deep = read_places(r, def.name) else warn(def.name .. ": its slots function failed: " .. tostring(r)) list = {} end
        if #list == 0 then list, deep = { { 0, 0 } }, 1 end
      elseif def.shape then
        list = {}
        for k = 0, n - 1 do list[k + 1] = { def.shape(k) } end
      end
      local places = {}
      for i, s in ipairs(list) do places[i] = s end
      if #places < n then
        -- Further rows, behind: the last one again, or all of them.
        local again, step = list, max(1, deep)
        if def.overflow == "last_row" then
          again, step = {}, 1
          for _, s in ipairs(list) do if s[4] == list[#list][4] then again[#again + 1] = s end end
        end
        local k = 0
        while #places < n do
          k = k + 1
          for _, s in ipairs(again) do places[#places + 1] = { s[1] - k * step, s[2] } end
        end
      end
      local lead = 1
      for i = #places, 1, -1 do if places[i][3] and places[i][3].leader then lead = i end end
      if not (places[lead][3] and places[lead][3].leader) then
        for i = #places, 1, -1 do if not places[i][3] then lead = i end end
      end
      local first = table.remove(places, lead)
      table.insert(places, 1, first)
      local out_ = {}
      for i, s in ipairs(places) do
        out_[i] = { (s[1] - first[1]) * spacing[2], (s[2] - first[2]) * spacing[1], s[3] and s[3].is or nil }
      end
      return out_
    end

    -- Who stands where: men[1] has the first place. `had`: the place each had, kept where it still
    -- counts. x, y, way: where the leader's place is and which way it looks.
    local function deal(men, places, x, y, way, had)
      local place_of, taken = { [men[1]] = 1 }, { true }
      local c, s = cos(way), sin(way)
      local left = #men - 1
      -- Of these places, each to who is nearest to it, the nearest pair first.
      local function match(list, by_role)
        local pairs_ = {}
        for _, i in ipairs(list) do
          local p = places[i]
          local px, py = x + p[1] * c - p[2] * s, y + p[1] * s + p[2] * c
          for k = 2, #men do
            local d = men[k]
            if not place_of[d] and (not by_role or p[3][d.spec] or p[3][d.tag]) then
              pairs_[#pairs_ + 1] = { had and had[d] == i and -1 or (px - d.x) ^ 2 + (py - d.y) ^ 2, i, k }
            end
          end
        end
        table.sort(pairs_, function(a, b)
          if a[1] ~= b[1] then return a[1] < b[1] end
          if a[2] ~= b[2] then return a[2] < b[2] end
          return a[3] < b[3]
        end)
        for _, q in ipairs(pairs_) do
          local d = men[q[3]]
          if not place_of[d] and not taken[q[2]] then place_of[d], taken[q[2]], left = q[2], true, left - 1 end
        end
      end
      local roles, free = {}, {}
      for i = 2, #places do if places[i][3] then roles[#roles + 1] = i end end
      match(roles, true)
      -- Where the others stand: the front ones, those for a class nobody has last.
      for pass = 1, 2 do
        for i = 2, #places do
          if not taken[i] and #free < left and (places[i][3] ~= nil) == (pass == 2) then free[#free + 1] = i end
        end
      end
      match(free)
      return place_of
    end

    -- The ground ----------------------------------------------------------------------------------
    local blocks, blocks_at = {}, -1
    -- What nobody is put in: fire, wire, vehicles. The map's edge and QM.Obstacles are asked for apart.
    local function hazards()
      if blocks_at == clock then return blocks end
      blocks, blocks_at = {}, clock
      local p = rawget(_G, "player") or {}
      for _, f in ipairs(p.fire or {}) do
        if (f.size or 0) > 0 and (not f.burnTime or f.burnTime > 0) then blocks[#blocks + 1] = { f.x, f.y, f.size * 75 + 10 } end
      end
      for _, g in ipairs(p.groundType or {}) do
        if g.name == "wire" or g.name == "entanglement" then
          if (g.radius or 0) > 0 then blocks[#blocks + 1] = { g.x, g.y, g.radius }
          elseif (g.width or 0) > 0 and (g.length or 0) > 0 then blocks[#blocks + 1] = { g.x + g.width / 2, g.y + g.length / 2, nil, g.width / 2, g.length / 2 } end
        end
      end
      for _, v in ipairs(p.deployedVehicles or {}) do if num(v.x) then blocks[#blocks + 1] = { v.x, v.y, 55 } end end
      return blocks
    end
    local function map_height()
      local M = _G.QM.Maps
      return M and M.size and M.size().height or 720
    end
    local function blocked(x, y, side, high)
      if x < 16 or y < 16 or y > high - 16 then return true end
      for _, b in ipairs(hazards()) do
        local dx, dy = x - b[1], y - b[2]
        if b[3] then if dx * dx + dy * dy < b[3] * b[3] then return true end
        elseif abs(dx) < b[4] and abs(dy) < b[5] then return true end
      end
      local O = _G.QM.Obstacles
      for _, e in ipairs(O and O.at and O.at(x, y) or {}) do if e.side == nil or e.side == side then return true end end
      return false
    end
    -- The nearest clear spot to a place: itself, else round it, half a spacing out and then further.
    local function clear_spot(x, y, side, step)
      local high = map_height()
      if not blocked(x, y, side, high) then return x, y end
      for ring = 1, 4 do
        for k = 0, 7 do
          local cx, cy = x + cos(k * pi / 4) * ring * step / 2, y + sin(k * pi / 4) * ring * step / 2
          if not blocked(cx, cy, side, high) then return cx, cy end
        end
      end
      return max(16, x), max(16, min(high - 16, y))
    end

    function F.places(name, who, x, y, facing, opts)
      local def = def_of(name)
      local men = type(who) == "table" and who or nil
      local n = men and #men or num(who)
      if not def or not n or n < 1 or not num(x) or not num(y) then return {} end
      local spacing = spacing_of(type(opts) == "table" and opts.spacing) or def.spacing
      blocks_at = -1
      local way = math.rad(num(facing) or 0)
      local c, s, out_ = cos(way), sin(way), {}
      local list = layout(def, n, spacing)
      local man_at = {}
      if men then for d, i in pairs(deal(men, list, x, y, way)) do man_at[i] = d end end
      for i, p in ipairs(list) do
        if not men and i <= n or man_at[i] then
          local px, py = clear_spot(x + p[1] * c - p[2] * s, y + p[1] * s + p[2] * c, men and men[1].faction, min(spacing[1], spacing[2]))
          out_[#out_ + 1] = { x = px, y = py, man = man_at[i] }
        end
      end
      return out_
    end

    -- Formations on the field ----------------------------------------------------------------------
    local function plan_of(d) return type(d.qmPlan) == "table" and d.qmPlan or nil end
    -- The way a man looks as an angle on the map (as QM.AI.sight_of's facing).
    local function looks(d) return (num(d.rotation) or 0) + pi / 2 end

    -- Everybody given his place, on his plan (dx ahead of the leader, dy to his right).
    local function settle(g, had)
      g.places = layout(g.def, #g.men, g.spacing)
      g.dealt = g.way
      local place_of = deal(g.men, g.places, g.lead.x, g.lead.y, g.way, had)
      for d, i in pairs(place_of) do
        local p = d ~= g.lead and plan_of(d)
        if p then p.slot, p.dx, p.dy = i, g.places[i][1], g.places[i][2] end
      end
    end
    local function store(g)
      g.lead.qmForm = { name = g.def.name, spacing = g.spacing, way = g.way, face = g.face }
      for _, d in ipairs(g.men) do member[d] = g end
    end

    function F.leave(d)
      local g = type(d) == "table" and member[d]
      if not g then return false end
      member[d], pace[d], d.qmForm = nil, nil, nil
      if d ~= g.lead then d.qmPlan = nil end
      A.clear(d)
      return true
    end

    local PLAN = { "contact", "calm", "hear", "retreat", "morale", "sight", "fire" }
    function F.form(men, name, opts)
      local def = def_of(name)
      if not def or type(men) ~= "table" then return nil end
      local o = type(opts) == "table" and opts or {}
      if men.x ~= nil then men = { men } end
      local list = {}
      for _, d in ipairs(men) do if alive(d) and num(d.x) and not A.is_vehicle(d) then list[#list + 1] = d end end
      local lead = list[1]
      if not lead then return nil end
      local x, y = num(o.x), num(o.y)
      if not (x and y) then x, y = nil, nil end
      local own = plan_of(lead)
      if own and own.form then own = nil end
      for _, d in ipairs(list) do F.leave(d) end
      if own == nil then lead.qmPlan = nil end
      local way = num(o.facing) and math.rad(o.facing) or x and not o.now and (x - lead.x) ^ 2 + (y - lead.y) ^ 2 > 24 * 24 and atan2(y - lead.y, x - lead.x) or looks(lead)
      local g = { lead = lead, men = list, def = def, spacing = spacing_of(o.spacing) or def.spacing, way = way, face = num(o.facing) and math.rad(o.facing) or nil }
      local how = {}
      for _, k in ipairs(PLAN) do how[k] = o[k] end
      if x and o.now then lead.x, lead.y, lead.targetx, lead.targety = x, y, x, y
      elseif x then A.plan(lead, { { move = { x, y } } }, how) end
      for i = 2, #list do
        A.follow(list[i], lead, { dx = 0, dy = 0, turns = true, contact = how.contact, calm = how.calm, hear = how.hear, retreat = how.retreat,
          morale = how.morale, sight = how.sight, fire = how.fire })
        list[i].qmPlan.form = lead.id
      end
      settle(g)
      if o.now then
        local c, s, step = cos(way), sin(way), min(g.spacing[1], g.spacing[2])
        for _, d in ipairs(list) do
          local p = d ~= lead and plan_of(d)
          if p then
            d.x, d.y = clear_spot(lead.x + p.dx * c - p.dy * s, lead.y + p.dx * s + p.dy * c, d.faction, step)
            d.targetx, d.targety = d.x, d.y
          end
          d.rotation = way - pi / 2
        end
      end
      store(g)
      groups[#groups + 1] = g
      F.watch()
      return lead
    end

    function F.of(d)
      local g = type(d) == "table" and member[d]
      if not g then return nil end
      local men = {}
      for i, m in ipairs(g.men) do men[i] = m end
      return { name = g.def.name, leader = g.lead, men = men, facing = math.deg(g.way) % 360 }
    end
    function F.obstruction(d) local g = member[d] return g and g.def.obstruction or 1 end

    -- Each man's walking speed as the game works it out (his own less his weapon's bulk).
    local function speed_of(d) return max(10, (num(d.speed) or 75) - (type(d.weapon) == "table" and num(d.weapon.bulk) or 0)) end
    -- To x, y: the order he is on already goes there now, so he isn't stopped anew each time.
    local function steer(d, x, y)
      local o = A.orders[d]
      if o and o.move and not o.move.route then
        o.move.x, o.move.y, d.targetx, d.targety = x, y, x, y
      else A.move(d, x, y, false) end
    end

    -- The leader is gone: the man nearest to where he was leads on, on the plan or order he had.
    local function promote(g)
      local best, bd
      for _, d in ipairs(g.men) do
        local r = (d.x - g.x) ^ 2 + (d.y - g.y) ^ 2
        if not bd or r < bd then best, bd = d, r end
      end
      for i, d in ipairs(g.men) do if d == best then table.remove(g.men, i) table.insert(g.men, 1, d) break end end
      g.lead = best
      A.clear(best)
      best.qmPlan = g.plan
      if g.plan then g.plan.going = nil
      elseif g.goal then A.move(best, g.goal.x, g.goal.y, g.goal.force) end
      for i = 2, #g.men do local p = plan_of(g.men[i]) if p then p.lead, p.form = best.id, best.id end end
      store(g)
    end

    local function step(g, dt, here)
      local men, had, lost = {}, {}, false
      for _, d in ipairs(g.men) do
        local p = plan_of(d)
        if member[d] == g and here[d] and alive(d) and (d == g.lead or p and p.form) then
          men[#men + 1] = d
          if p then had[d] = p.slot end
        else
          lost = true
          if member[d] == g then member[d], pace[d] = nil, nil end
        end
      end
      g.men = men
      if #men == 0 then return false end
      if men[1] ~= g.lead then promote(g) end
      local lead = g.lead
      if #men == 1 then
        lead.qmForm, member[lead], pace[lead] = nil, nil, nil
        return false
      end
      local lp, lo = plan_of(lead), A.orders[lead]
      g.x, g.y, g.plan, g.goal = lead.x, lead.y, lp, lo and lo.move
      if lost then settle(g, had) end

      -- The way it looks: the way the leader goes, and where he was told to look once he is there.
      local tx, ty = (num(lead.targetx) or lead.x) - lead.x, (num(lead.targety) or lead.y) - lead.y
      local far = sqrt(tx * tx + ty * ty)
      local calm = not lp or lp.mood == "calm"
      local going = far > 14
      if calm and far > 24 then g.way = atan2(ty, tx) elseif not going and g.face then g.way = g.face end
      lead.qmForm.way = g.way
      -- Turned about: the places are dealt anew, so a line doesn't change its ends.
      if abs(wrap_pi(g.way - g.dealt)) > math.rad(100) then settle(g) end

      -- They walk to a spot ahead of their place while the leader walks, so nobody stops and starts.
      local c, s, ahead = cos(g.way), sin(g.way), going and min(60, far) * (g.pace or 1) or 0
      local slowest, late = speed_of(lead), 0
      for i = 2, #men do
        local d, p = men[i], men[i].qmPlan
        if not p.astray then slowest = min(slowest, speed_of(d)) end
        if p.mood ~= "calm" then
          -- Fighting, searching or falling back: his plan has him, and the leader waits near by.
          pace[d] = nil
          p.lost = (p.lost or 0) + dt
          if p.lost < GIVE_UP then late = max(late, sqrt((d.x - lead.x) ^ 2 + (d.y - lead.y) ^ 2) - 200) end
        else
          local x, y = clear_spot(lead.x + p.dx * c - p.dy * s, lead.y + p.dx * s + p.dy * c, d.faction, min(g.spacing[1], g.spacing[2]))
          local dx, dy = x - d.x, y - d.y
          local off = sqrt(dx * dx + dy * dy)
          if off < 40 then p.astray, p.off, p.lost = nil, nil, nil
          elseif not p.astray then
            if not p.off or off < p.off - 6 then p.off, p.lost = off, 0 else p.lost = (p.lost or 0) + dt end
            p.astray = p.lost > GIVE_UP or nil
          end
          if not p.astray then late = max(late, off) end
          if going or off > 10 then
            steer(d, x + c * ahead, y + s * ahead)
            -- In front of his place he walks slower until it has caught up.
            local before = -(dx * c + dy * s)
            pace[d] = ahead > 0 and before > 4 and before > 0.7 * off and max(0.3, 1 - before / 40) or nil
          else
            pace[d] = nil
            local o = A.orders[d]
            if not (o and o.hold) then
              A.hold(d, 2)
              if (num(d.targetPointer) or 0) == 0 then d.rotation = g.way - pi / 2 end
            end
          end
        end
      end
      if going then
        local k = slowest / speed_of(lead) * max(0, min(1, 1 - (late - 14) / (LATE - 14)))
        pace[lead], g.pace = k < 1 and k or nil, min(1, k)
        -- His plan passes over a spot he gets no nearer to: not while he waits.
        if k == 0 and lp then lp.stuck = 0 end
      else pace[lead], g.pace = nil, nil end
      return true
    end

    local function tick(dt)
      clock = clock + dt
      local here
      for i = #groups, 1, -1 do
        local g = groups[i]
        g.due = g.due or clock + (i % 8) / 8 / RATE
        if clock >= g.due then
          g.due = clock + 1 / RATE
          if not here then
            here = {}
            for _, d in ipairs(troops()) do here[d] = true end
          end
          local ok, on = pcall(step, g, 1 / RATE, here)
          if not ok then warn("a formation failed and is given up: " .. tostring(on)) for _, d in ipairs(g.men) do F.leave(d) end end
          if not ok or not on then table.remove(groups, i) end
        end
      end
    end

    -- The player's orders ----------------------------------------------------------------------------
    -- A click sends every selected soldier, the first to the spot and the others round it: those take
    -- up the formation. One sent alone leaves his.
    local function chosen(d) return d.selected == true or d.selected == 1 end
    local function around_click(game) return function(...)
      local p = rawget(_G, "player")
      local name = type(p) == "table" and p.gameState == 0 and p.qmFormation
      if not name then return game(...) end
      local was = {}
      for _, d in ipairs(troops()) do if chosen(d) then was[#was + 1] = { d, d.targetx, d.targety } end end
      local r = { game(...) }
      local sent = {}
      for _, w in ipairs(was) do
        local d = w[1]
        if not chosen(d) and (d.targetx ~= w[2] or d.targety ~= w[3]) then sent[#sent + 1] = d end
      end
      if #sent == 1 then F.leave(sent[1])
      elseif #sent > 1 then
        local x, y = sent[1].targetx, sent[1].targety
        for _, d in ipairs(sent) do F.leave(d) end
        local at = {}
        if F.form(sent, name, { x = x, y = y }) then
          local g = member[sent[1]]
          for _, d in ipairs(sent) do
            local q = d ~= sent[1] and plan_of(d)
            at[d.id] = q and { x + q.dx * cos(g.way) - q.dy * sin(g.way), y + q.dx * sin(g.way) + q.dy * cos(g.way) } or { x, y }
          end
          for _, dot in ipairs(p.particles or {}) do
            local to = dot.typez == "moveDot" and at[dot.faction]
            if to then dot.x, dot.y = to[1], to[2] end
          end
        end
      end
      return (table.unpack or unpack)(r)
    end end
    function F.player(name)
      if name ~= nil and not def_of(name) then return false end
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return false end
      p.qmFormation = name
      F.watch()
      return true
    end

    function F.watch()
      if watching or type(rawget(_G, "infantryUpdate")) ~= "function" then return end
      watching = true
      A.watch_plans()
      local w = rawget(_G, "__qm_wrap")
      local function wrap(name, make)
        if type(rawget(_G, name)) ~= "function" then return end
        if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
      end
      -- His pace is his speed for the game's own step, and his own again after it.
      wrap("infantryUpdate", function(game) return function(dt, ...)
        for d, k in pairs(pace) do
          if num(d.speed) then
            -- The game takes his weapon's bulk off it.
            local bulk = type(d.weapon) == "table" and num(d.weapon.bulk) or 0
            local v = bulk + (d.speed - bulk) * k
            scaled[d] = { d.speed, v }
            d.speed = v
          end
        end
        local r = { pcall(game, dt, ...) }
        for d, v in pairs(scaled) do
          if d.speed == v[2] then d.speed = v[1] end
          scaled[d] = nil
        end
        if not r[1] then error(r[2], 0) end
        if #groups > 0 then tick(num(dt) or 0) end
        return (table.unpack or unpack)(r, 2)
      end end)
      wrap("mapReset", function(game) return function(...)
        for d in pairs(member) do F.leave(d) end
        groups = {}
        return game(...)
      end end)
      if love and type(love.mousereleased) == "function" then love.mousereleased = around_click(love.mousereleased) end
    end

    -- Those of a loaded battle.
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        local p = rawget(_G, "player")
        if type(p) == "table" and p.qmFormation then F.watch() end
        for _, lead in ipairs(troops()) do
          local f = type(lead) == "table" and lead.qmForm
          local def = type(f) == "table" and not member[lead] and F.defs[f.name]
          if def then
            local g = { lead = lead, men = { lead }, def = def, spacing = spacing_of(f.spacing) or def.spacing, way = num(f.way) or looks(lead), face = num(f.face) }
            local had = {}
            for _, d in ipairs(troops()) do
              local q = plan_of(d)
              if d ~= lead and q and q.form == lead.id then g.men[#g.men + 1] = d had[d] = q.slot end
            end
            settle(g, had)
            store(g)
            groups[#groups + 1] = g
            F.watch()
          end
        end
      end, "qm:formations")
    end
  end
end
