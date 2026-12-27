-- QuarterMaster: a soldier's size in play (QM.Bodies, [bodies], feature bodies)
--   QM.Bodies.set(who, keys)     who: a soldier, or { side, unit, class } (QM.AI.on's filter) for
--                                everyone like that, now and later. keys:
--     hit_chance    times the chance that a shot aimed at him hits (1)
--     cover_scale   times what cover does for him against shots and blasts (1)
--     radius        blasts, mines, fire and gas are measured from this far round his middle (0)
--     click         side of the square he is hovered and clicked in; 0: he can't be clicked (25)
--     ring          times the size of his selection and panic circles (1)
--     obstruction   times what soldiers of his side within 20 pixels take off his aim (1)
--   QM.Bodies.get(soldier)       the numbers that hold for him: each his own, else the last
--                                rule's that has it, else the game's
--   QM.Bodies.clear(who)         his own keys, or the rule set with that filter
--   QM.Bodies.shape(fn[, owner]) fn(soldier, x, y) returns the point of his body nearest to x, y
--                                and, if it isn't the one on the map, the distance to count; false:
--                                nothing there reaches him; nil: his radius. The last added that
--                                answers counts
--   QM.Bodies.distance(soldier, x, y)   0 inside his body, math.huge out of reach
-- A soldier's own keys are kept as soldier.qmBody, so in the save. The hooks (bodies.rs) ask here
-- wherever the game measures from a soldier's middle. Nobody is moved. Vehicles have no body.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Bodies then
    local B = { rules = {}, shapes = {}, version = 0 }
    _G.QM.Bodies = B

    B.KEYS = {
      hit_chance = { 1, 0, 10 }, cover_scale = { 1, 0, 5 }, radius = { 0, 0, 300 },
      click = { 25, 10, 400, zero = true }, ring = { 1, 0.2, 10 }, obstruction = { 1, 0, 5 },
    }

    local function warn(msg, mod_id) if _G.QM.Log then _G.QM.Log.warn("Bodies", tostring(msg), mod_id) else print("[QM][Bodies] " .. tostring(msg)) end end
    local function is_soldier(s) return type(s) == "table" and type(s.weapon) == "table" end
    local function gap(x1, y1, x2, y2) return math.sqrt((x1 - x2) ^ 2 + (y1 - y2) ^ 2) end

    -- The keys that hold; a wrong one is left out with a line in the log.
    local function checked(keys, at, mod_id)
      if type(keys) ~= "table" then warn(at .. ": the keys are a table", mod_id) return nil end
      local out = {}
      for k, v in pairs(keys) do
        local d = B.KEYS[k]
        if not d then warn(at .. ": " .. tostring(k) .. " is not one of hit_chance, cover_scale, radius, click, ring, obstruction; left out", mod_id)
        elseif type(v) ~= "number" or not (v >= d[2] and v <= d[3] or d.zero and v == 0) then
          warn(at .. ": " .. k .. " is a number from " .. d[2] .. " to " .. d[3] .. (d.zero and ", or 0" or "") .. ", not " .. tostring(v) .. "; left out", mod_id)
        else
          out[k] = v
          if k == "obstruction" and _G.QM.Weapons then _G.QM.Weapons.watch_obstruction() end
        end
      end
      if next(out) == nil then return nil end
      return out
    end

    -- A filter in words: the same one set again changes its rule.
    local function name_of(filter)
      local out = {}
      for _, k in ipairs({ "side", "unit", "class" }) do
        local v, names = filter[k], {}
        for _, x in ipairs(type(v) == "table" and v or { v }) do names[#names + 1] = tostring(x) end
        table.sort(names)
        out[#out + 1] = v ~= nil and k .. " " .. table.concat(names, "/") or nil
      end
      return #out > 0 and table.concat(out, ", ") or "everyone"
    end
    local function take_rule(name)
      for i, r in ipairs(B.rules) do if r.name == name then return table.remove(B.rules, i) end end
    end

    function B.set(who, keys, mod_id)
      if type(who) ~= "table" then warn("set: a soldier, or { side, unit, class }", mod_id) return nil end
      if is_soldier(who) then
        local new = checked(keys, "set", mod_id)
        if not new then return nil end
        local own = {}
        for k, v in pairs(type(who.qmBody) == "table" and who.qmBody or {}) do own[k] = v end
        for k, v in pairs(new) do own[k] = v end
        who.qmBody = own
      else
        local picks = _G.QM.AI.filter(who)
        local name = picks and name_of(who)
        local new = picks and checked(keys, name, mod_id)
        if not new then return nil end
        local old = take_rule(name)
        for k, v in pairs(old and old.keys or {}) do if new[k] == nil then new[k] = v end end
        B.rules[#B.rules + 1] = { name = name, picks = picks, keys = new }
      end
      B.version = B.version + 1
      B.install()
      return true
    end

    function B.clear(who)
      if type(who) ~= "table" then return end
      if is_soldier(who) then who.qmBody = nil else take_rule(name_of(who)) end
      B.version = B.version + 1
    end

    -- What holds for a soldier, kept until something it was read from changes.
    local kept = setmetatable({}, { __mode = "k" })
    local GAME = {}
    for k, d in pairs(B.KEYS) do GAME[k] = d[1] end
    local function numbers(s)
      if not is_soldier(s) or (#B.rules == 0 and s.qmBody == nil) then return GAME end
      local n = kept[s]
      if n and n.version == B.version and n.own == s.qmBody and n.tag == s.tag and n.spec == s.spec and n.faction == s.faction then return n.keys end
      local out = {}
      for k, v in pairs(GAME) do out[k] = v end
      for _, r in ipairs(B.rules) do
        if r.picks(s) then for k, v in pairs(r.keys) do out[k] = v end end
      end
      for k, v in pairs(type(s.qmBody) == "table" and s.qmBody or {}) do if GAME[k] then out[k] = v end end
      kept[s] = { version = B.version, own = s.qmBody, tag = s.tag, spec = s.spec, faction = s.faction, keys = out }
      return out
    end

    function B.get(s)
      local out = {}
      for k, v in pairs(numbers(s)) do out[k] = v end
      return out
    end

    function B.shape(fn, owner)
      if type(fn) ~= "function" then warn("shape needs a function") return nil end
      B.shapes[#B.shapes + 1] = { fn = fn, owner = owner }
      return fn
    end

    -- The point of his body nearest to x, y, and how far it counts as; nil out of reach.
    local function nearest(s, x, y)
      for i = is_soldier(s) and #B.shapes or 0, 1, -1 do
        local h = B.shapes[i]
        local ok, px, py, d = pcall(h.fn, s, x, y)
        if ok and px == false then return nil end
        if ok and type(px) == "number" and type(py) == "number" then return px, py, type(d) == "number" and d or gap(px, py, x, y) end
        if not ok or px ~= nil then
          warn("a shape failed and is taken away (" .. tostring(h.owner or "?") .. "): " .. (ok and "it returns x and y, false or nil" or tostring(px)))
          table.remove(B.shapes, i)
        end
      end
      local d, r = gap(s.x, s.y, x, y), numbers(s).radius
      if r <= 0 then return s.x, s.y, d end
      if d <= r then return x, y, 0 end
      return s.x + (x - s.x) * r / d, s.y + (y - s.y) * r / d, d - r
    end

    function B.distance(s, x, y)
      if type(s) ~= "table" or not (s.x and s.y and x and y) then return math.huge end
      local px, _, d = nearest(s, x, y)
      return px and d or math.huge
    end

    -- The game's hooks -------------------------------------------------------------------------

    local function plain(e) return #B.shapes == 0 and numbers(e).radius == 0 end

    function __qm_body_dist(e, x, y)
      if plain(e) then return distanceCheck(x, y, e.x, e.y) end
      return B.distance(e, x, y)
    end
    function __qm_body_los(s, x, y)
      if plain(s) then return los(x, s.x, y, s.y) end
      local px, py = nearest(s, x, y)
      return px ~= nil and los(x, px, y, py)
    end
    function __qm_body_hit(s, chance) return chance * numbers(s).hit_chance end
    -- A vehicle gun's dice, before the game takes some off for a near target: divided, so the
    -- chance is multiplied whatever comes off.
    function __qm_body_dice(dice, v, index)
      if v.vehicleTarget ~= 0 then return dice end
      return dice / numbers(player.deployedTroops[index]).hit_chance
    end
    function __qm_body_square(s, which)
      local side = numbers(s).click
      if which == 3 then return side end
      return (which == 1 and s.x or s.y) - math.floor(side / 2)
    end
    function __qm_body_boxed(s, x1, y1, x2, y2)
      local side = numbers(s).click
      if side == 0 then return false end
      local r = side == GAME.click and 0 or side / 2
      local x, y = math.max(x1, math.min(x2, s.x)), math.max(y1, math.min(y2, s.y))
      return gap(s.x, s.y, x, y) <= r
    end
    function __qm_body_ring(s, k) return k * numbers(s).ring end

    -- Cover ------------------------------------------------------------------------------------

    -- The percent of the ground whose cover a failed save is rolled again with, nil when the game
    -- gives him none against from: one-sided ground on the wrong side, a sniper's shot unless the
    -- ground is an all-round rectangle.
    local function cover_against(s, from, shot)
      local at = getCoverPointer(s)
      local g = at ~= -1 and player.groundType[at]
      if not g then return nil end
      local sided = g.radius == 0 and g.midpoint ~= 0
      if sided and not oppositeOfCover(s, from, g) then return nil end
      if shot then
        if from.spec == "sniper" and (g.radius ~= 0 or sided) then return nil end
        return g.cover
      end
      if distanceCheck2(s, from) >= from.fragRadius * 2 then return nil end
      -- Classic: no open cover against a blast inside it.
      if s.faction == "allied" and type(ClassicBalance) == "table" and ClassicBalance.active(player) then
        local ok, defenses = pcall(require, "includes/classicDefenses")
        if ok and defenses.blastChance(player, s, from) == 0 then return nil end
      end
      return g.cover
    end

    -- Below 1 a save stands with that chance. Above 1 a failed one may be rolled again, so that the
    -- whole chance is the cover's times cover_scale. shortcut: a shooter's penetration lessens only
    -- the first roll, until the game's own chance can be asked for.
    local function scaled(again, shot)
      return function(game) return function(s, from, ...)
        local saved = game(s, from, ...)
        local k = numbers(s).cover_scale
        if saved and k < 1 then return love.math.random() < k end
        if again and saved == false and k > 1 then
          local c = cover_against(s, from, shot)
          if c then return love.math.random() * (100 - c) < (k - 1) * c end
        end
        return saved
      end end
    end

    function B.install()
      if B.installed or type(rawget(_G, "savedByCover")) ~= "function" then return end
      B.installed = true
      __qm_wrap("savedByCover", scaled(true, true))
      __qm_wrap("blastSave", scaled(true, false))
      __qm_wrap("luftSave", scaled(false))
    end

    -- [bodies.<unit>] in qm.toml, or a faction's (side: its own).
    function B.load(owner, t, side)
      local units = {}
      for unit in pairs(t) do units[#units + 1] = tostring(unit) end
      table.sort(units)
      for _, unit in ipairs(units) do
        local keys, who = {}, { unit = unit, side = side }
        for k, v in pairs(t[unit]) do
          if k == "side" or k == "class" then who[k] = v else keys[k] = v end
        end
        B.set(who, keys, owner)
      end
    end

    -- Rules set before the game's functions were there, and soldiers of a save with keys of their own.
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      local function resume()
        if B.installed then return end
        if #B.rules > 0 then return B.install() end
        for _, s in ipairs(type(player) == "table" and player.deployedTroops or {}) do
          if s.qmBody ~= nil then
            if s.qmBody.obstruction and _G.QM.Weapons then _G.QM.Weapons.watch_obstruction() end
            return B.install()
          end
        end
      end
      E.on("battle_start", resume, "qm:bodies")
      E.on("game_loaded", resume, "qm:bodies")
    end
  end
end
