-- QuarterMaster: resources (QM.Resources)
-- Amounts a mod names, kept for each soldier or for the commander: a scope's battery,
-- stamina, command points. Skills, commander abilities and weapons (each shot) cost them, and
-- buffs drain them while held. Short of one, the skill or ability is refused, the gun does not
-- fire and the buff comes off.
--   QM.Resources.define(id, t)      t: max (100), start (max), regen (a second; below 0 it
--                                   drains), shown ("bar" or "none"), colour { r, g, b }, label,
--                                   scope ("soldier" or "commander"), side, classes, units;
--                                   keep: the commander's goes on from battle to battle
--   QM.Resources.get(who, name)     the amount; who is a soldier, or nil for the commander; nil
--                                   when the resource is not his
--   QM.Resources.set(who, name, n)  0 to max; returns the amount
--   QM.Resources.give(who, name, n) adds n (taken away when below 0); returns the amount
--   QM.Resources.can(who, cost)     true when every amount of cost ({ [name] = n }) is there;
--                                   false and the first one short when not
--   QM.Resources.spend(who, cost)   all or nothing: true when paid
--   QM.Resources.has(who, name)     whether the resource is his
--   QM.Resources.find(name)         a resource by its id or its plain name
-- Kept in the save: a soldier's in soldier.qmRes, the commander's in player.qmRes. Each battle
-- starts at start (a battle loaded from a save keeps what it had).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Resources then
    local R = { defs = {}, list = {}, installed = false, clock = 0, acc = 0 }
    R.pending = {}
    R.told = setmetatable({}, { __mode = "k" })
    _G.QM.Resources = R

    local unpack = table.unpack or unpack
    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Resources", tostring(msg)) else print("[QM][Resources] " .. tostring(msg)) end end

    R.SHOWN = { bar = true, none = true }
    R.SCOPES = { soldier = true, commander = true }
    R.STEP = 0.25           -- seconds between regen and drain steps
    R.BACK_ON = 5           -- a drained buff comes back once its drain for this long is there
    R.COLOUR = { 90, 170, 255 }

    local function set_of(v, what, id)
      if v == nil then return nil end
      local out = {}
      if type(v) == "table" then for _, x in ipairs(v) do out[tostring(x)] = true end
      elseif type(v) == "string" then out[v] = true
      else warn(id .. ": " .. what .. " is a name or a list of names") return nil end
      return out
    end

    function R.define(id, t)
      if type(id) ~= "string" or id == "" then warn("define: a resource needs an id") return nil end
      if t ~= nil and type(t) ~= "table" then warn(id .. ": define takes a table") return nil end
      t = t or {}
      local known = { max = true, start = true, regen = true, shown = true, colour = true, label = true,
        scope = true, side = true, classes = true, units = true, keep = true }
      for k in pairs(t) do
        if not known[k] then warn(id .. ": " .. tostring(k) .. " is not a resource key; left out") end
      end
      local max = tonumber(t.max) or 100
      if max <= 0 then warn(id .. ": max is more than 0; 100 is used") max = 100 end
      local d = { id = id, label = t.label ~= nil and tostring(t.label) or id, max = max,
        regen = tonumber(t.regen) or 0, shown = t.shown or "bar", scope = t.scope or "soldier",
        side = t.side, classes = set_of(t.classes, "classes", id), units = set_of(t.units, "units", id) }
      local start = t.start == nil and max or tonumber(t.start)
      if start == nil then warn(id .. ": start is a number") start = max end
      d.start = math.max(0, math.min(max, start))
      if not R.SHOWN[d.shown] then warn(id .. ": shown is \"bar\" or \"none\"") d.shown = "bar" end
      if not R.SCOPES[d.scope] then warn(id .. ": scope is \"soldier\" or \"commander\"") d.scope = "soldier" end
      d.keep = t.keep == true
      if d.keep and d.scope ~= "commander" then warn(id .. ": keep is for the commander's (scope = \"commander\")") d.keep = false end
      local c = t.colour
      if type(c) == "table" and tonumber(c[1]) and tonumber(c[2]) and tonumber(c[3]) then
        d.colour = { tonumber(c[1]), tonumber(c[2]), tonumber(c[3]) }
      else
        if c ~= nil then warn(id .. ": colour is { r, g, b }, each 0 to 255") end
        d.colour = R.COLOUR
      end
      local at
      for i, x in ipairs(R.list) do if x.id == id then at = i end end
      R.list[at or (#R.list + 1)] = d
      R.defs[id] = d
      R.install()
      return d
    end

    -- From a mod's [resources] in qm.toml (or a faction's): each named <owner>:<key>, and by its
    -- plain key too when no other resource has it.
    function R.load(owner, t, side)
      for key, fields in pairs(t or {}) do
        local f = fields
        if side and type(fields) == "table" and fields.side == nil then
          f = {}
          for k, v in pairs(fields) do f[k] = v end
          f.side = side
        end
        local d = R.define(tostring(owner) .. ":" .. tostring(key), f)
        if d then
          if type(fields) ~= "table" or fields.label == nil then d.label = tostring(key) end
          if not R.defs[key] or R.defs[key].id == d.id then R.defs[key] = d end
        end
      end
    end

    function R.find(name) return R.defs[name] end

    local function player() local p = rawget(_G, "player") return type(p) == "table" and p or nil end
    local function commander(who) return who == nil or who == "commander" or (who == player() and who ~= nil) end
    local function unit_of(s)
      local u = s.tag
      if u == nil or u == s.faction then return "base" end
      return tostring(u)
    end

    function R.has(who, name)
      local d = R.defs[name]
      if not d then return false end
      if commander(who) then return d.scope == "commander" end
      if type(who) ~= "table" or d.scope ~= "soldier" then return false end
      if d.side and who.faction ~= d.side then return false end
      if d.classes and not d.classes[tostring(who.spec)] then return false end
      if d.units and not d.units[unit_of(who)] then return false end
      return true
    end

    local function store(who)
      local holder = commander(who) and player() or who
      if type(holder) ~= "table" then return nil end
      local s = holder.qmRes
      if type(s) ~= "table" then s = {} holder.qmRes = s end
      return s
    end

    function R.get(who, name)
      if not R.has(who, name) then return nil end
      local d = R.defs[name]
      local s = store(who)
      if not s then return nil end
      local v = tonumber(s[d.id])
      if v == nil then v = d.start s[d.id] = v end
      return v
    end

    function R.set(who, name, n)
      local v = R.get(who, name)
      if v == nil then return nil end
      local d = R.defs[name]
      v = math.max(0, math.min(d.max, tonumber(n) or v))
      store(who)[d.id] = v
      return v
    end

    function R.give(who, name, n)
      local v = R.get(who, name)
      if v == nil then return nil end
      return R.set(who, name, v + (tonumber(n) or 0))
    end

    -- A cost the mod wrote, by resource: { [name] = n } (or a name and n).
    local function cost_of(cost, n)
      if type(cost) == "string" then return { [cost] = tonumber(n) or 0 } end
      if type(cost) == "table" then return cost end
      return nil
    end
    R.cost_of = cost_of

    -- A cost times k (a drain for a step, several shots).
    function R.scale(cost, k)
      local out = {}
      for name, n in pairs(cost_of(cost) or {}) do out[name] = (tonumber(n) or 0) * k end
      return out
    end

    function R.can(who, cost, n)
      cost = cost_of(cost, n)
      if not cost then return true end
      for name, amount in pairs(cost) do
        local a = tonumber(amount) or 0
        if a > 0 then
          local v = R.get(who, name)
          if v ~= nil and v < a then return false, name end
        end
      end
      return true
    end

    -- Taken away, down to 0 (a cost already earned: the shot was fired).
    function R.take(who, cost, n)
      for name, amount in pairs(cost_of(cost, n) or {}) do
        local v = R.get(who, name)
        if v ~= nil then R.set(who, name, v - (tonumber(amount) or 0)) end
      end
    end

    function R.spend(who, cost, n)
      cost = cost_of(cost, n)
      if not R.can(who, cost) then return false end
      R.take(who, cost)
      return true
    end

    -- "<label> too low" over a soldier (or the commander's line), at most every 2 s each.
    function R.refuse(who, name)
      local d = R.defs[name]
      if not d then return end
      local key = (type(who) == "table" and who) or R
      local last = R.told[key]
      if last and R.clock - last < 2 then return end
      R.told[key] = R.clock
      local text = d.label .. " too low"
      if type(who) == "table" and not commander(who) and type(floatyText) == "function" then
        pcall(floatyText, who, text)
      elseif type(anounceStuff) == "function" then
        pcall(anounceStuff, text)
      end
    end

    -- A skill paid for once it fires: its timer starts (the game sets it, or QuarterMaster's
    -- cooldown). Dropped after 30 s without (a grenade skill armed and never thrown), counted
    -- from when he is no longer at it (QM.Skills.busy: a click waited for, a radio call tried).
    function R.pend(dude, slot, cost)
      for _, p in ipairs(R.pending) do
        if p.dude == dude and p.slot == slot then p.cost, p.at = cost, R.clock return end
      end
      R.pending[#R.pending + 1] = { dude = dude, slot = slot, cost = cost, at = R.clock }
    end

    local function settle()
      for i = #R.pending, 1, -1 do
        local p = R.pending[i]
        local t = tonumber(p.dude["skill" .. p.slot .. "Timer"]) or 0
        if t > 0 then
          R.take(p.dude, p.cost)
          table.remove(R.pending, i)
        elseif _G.QM.Skills and _G.QM.Skills.busy and _G.QM.Skills.busy(p.dude) then
          p.at = R.clock
        elseif R.clock - p.at > 30 then
          table.remove(R.pending, i)
        end
      end
    end

    local function alive(s) return type(s) == "table" and (tonumber(s.health) or 0) > 0 and (tonumber(s.dead) or 0) ~= 1 end

    -- Buffs that drain: paid each step; short, the buff comes off (a held one stays off until
    -- its drain for R.BACK_ON seconds is there again).
    local function drain(dude, step)
      local B = _G.QM.Buffs
      if not (B and B.drains) or type(dude.buff) ~= "table" then return end
      for i = #dude.buff, 1, -1 do
        local b = dude.buff[i]
        local d = b and b.qmBuff and B.defs[b.qmBuff]
        if d and d.drain then
          local due = R.scale(d.drain, step)
          if not R.spend(dude, due) then
            local _, short = R.can(dude, due)
            table.remove(dude.buff, i)
            if b.qmHeld then
              dude.qmResOff = dude.qmResOff or {}
              dude.qmResOff[d.id] = true
            end
            R.refuse(dude, short)
          end
        end
      end
      if type(dude.qmResOff) == "table" then
        for id in pairs(dude.qmResOff) do
          local d = B.defs[id]
          if not d or not d.drain or R.can(dude, R.scale(d.drain, R.BACK_ON)) then dude.qmResOff[id] = nil end
        end
        if next(dude.qmResOff) == nil then dude.qmResOff = nil end
      end
    end

    function R.step(step)
      local p = player()
      local troops = p and type(p.deployedTroops) == "table" and p.deployedTroops or {}
      for _, d in ipairs(R.list) do
        if d.regen ~= 0 then
          if d.scope == "commander" then
            if p then R.give(nil, d.id, d.regen * step) end
          else
            for _, s in ipairs(troops) do
              if alive(s) and R.has(s, d.id) then R.give(s, d.id, d.regen * step) end
            end
          end
        end
      end
      for _, s in ipairs(troops) do
        if alive(s) then drain(s, step) end
      end
    end

    function R.tick(dt)
      dt = tonumber(dt) or 0
      R.clock = R.clock + dt
      if #R.pending > 0 then settle() end
      R.acc = R.acc + dt
      if R.acc >= R.STEP then
        local step = R.acc
        R.acc = 0
        R.step(step)
      end
    end

    -- Bars: under each of the player's soldiers, over his health in the squad's row of faces
    -- (where the game draws it), and the commander's at the right above the abilities.
    local function colour(c, a)
      local g = love and love.graphics
      if not g then return end
      local m = love.math and love.math.colorFromBytes
      if m then g.setColor(m(c[1], c[2], c[3], a or 255)) else g.setColor(c[1] / 255, c[2] / 255, c[3] / 255, (a or 255) / 255) end
    end

    local function bar(x, y, w, h, frac, c)
      local g = love.graphics
      colour({ 0, 0, 0 }, 200)
      g.rectangle("fill", x - 1, y - 1, w + 2, h + 2)
      colour(c)
      g.rectangle("fill", x, y, w * math.max(0, math.min(1, frac)), h)
    end

    -- where: "map" for the bars under soldiers, "screen" for the commander's and the portraits'.
    local function draw(where)
      local p = player()
      if not (p and love and love.graphics) then return end
      local troops = type(p.deployedTroops) == "table" and p.deployedTroops or {}
      local screen = where == "screen"
      local sx = screen and 0 or tonumber(p.screenx) or 0
      local shown = {}
      for _, d in ipairs(R.list) do if d.shown == "bar" then shown[#shown + 1] = d end end
      if #shown == 0 then return end
      local hidden = rawget(_G, "__qm_hud_off")
      local faces = rawget(_G, "showFaces") == 1 and p.gameType ~= 1 and not (hidden and hidden.faces)
      local peeps = 0
      for _, s in ipairs(troops) do
        if s.playerControlled == 1 then
          peeps = peeps + 1
          local k = 0
          for _, d in ipairs(shown) do
            if d.scope == "soldier" and R.has(s, d.id) then
              local v = R.get(s, d.id) or 0
              if not screen and alive(s) then bar((tonumber(s.x) or 0) - 15, (tonumber(s.y) or 0) + 24 + k * 5, 30, 2, v / d.max, d.colour) end
              if where ~= "map" and faces then bar(peeps * 60 + sx, 659 - k * 5, 40, 2, v / d.max, d.colour) end
              k = k + 1
            end
          end
        end
      end
      local k = 0
      for _, d in ipairs(where == "map" and {} or shown) do
        if d.scope == "commander" then
          local v = R.get(nil, d.id) or 0
          local hud = _G.QM.Hud
          local x, y = 1040 + sx, math.min(652, (hud and hud._top or 664) - 12) - k * 14
          colour({ 255, 255, 255 })
          if love.graphics.print then love.graphics.print(d.label, x - 1, y - 12) end
          bar(x + 70, y - 8, 120, 4, v / d.max, d.colour)
          k = k + 1
        end
      end
      colour({ 255, 255, 255 })
    end

    -- A shot from a weapon with a cost: refused, as the game's gun not ready to fire, when it
    -- can't be paid; paid for each round it took.
    local function shot(game, idz, ...)
      local p = player()
      local dude = p and type(p.deployedTroops) == "table" and p.deployedTroops[idz]
      local W = _G.QM.Weapons
      local b = type(dude) == "table" and W and W.of and W.of(dude.weapon)
      local cost = type(b) == "table" and b.cost
      if not cost then return game(idz, ...) end
      local ok, short = R.can(dude, cost)
      if not ok then
        dude.aim = 0
        dude.state = (dude.bipod == 1) and "proneAim" or "idle"
        local gat = rawget(_G, "getActionTimer")
        local okt, t = pcall(function() return type(gat) == "function" and gat(dude) or 1 end)
        dude.actionTimer = okt and tonumber(t) or 1
        dude.stateTimer = dude.actionTimer
        R.refuse(dude, short)
        return
      end
      local w = dude.weapon
      local before = type(w) == "table" and tonumber(w.ammo) or nil
      local state = dude.state
      local r = { game(idz, ...) }
      local after = type(w) == "table" and tonumber(w.ammo) or nil
      local shots = (before and after and before > after) and (before - after) or 0
      if shots == 0 and dude.state ~= state and (dude.state == "fire" or dude.state == "proneFire") then shots = 1 end
      if shots > 0 then R.take(dude, R.scale(cost, shots)) end
      return unpack(r)
    end

    local function wrap(name, fn)
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(...) return fn(game, ...) end end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    -- Each battle starts at start (but for what the commander keeps): the amounts the soldiers and the commander kept are dropped
    -- as a battle begins (they are read again at start), unless the battle came from a save.
    function R.reset()
      local p = player()
      if not p then return end
      local function clear(t)
        if type(t) ~= "table" or type(t.qmRes) ~= "table" then return end
        for _, d in ipairs(R.list) do if not d.keep then t.qmRes[d.id] = nil end end
        if next(t.qmRes) == nil then t.qmRes = nil end
      end
      clear(p)
      for _, s in ipairs(type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
        clear(s)
        if type(s) == "table" then s.qmResOff = nil end
      end
      R.pending = {}
    end

    R.wrapped = {}
    function R.install()
      if next(R.list) == nil then return end
      local W = R.wrapped
      local E = _G.QM.Events
      if not W.events and type(E) == "table" and type(E.on) == "function" then
        W.events = true
        E.on("battle_start", function() if not E._resumed() then R.reset() end end, "quartermaster")
      end
      if not W.infantryUpdate and type(rawget(_G, "infantryUpdate")) == "function" then
        W.infantryUpdate = true
        wrap("infantryUpdate", function(game, dt, ...)
          local r = { game(dt, ...) }
          local ok, err = pcall(R.tick, dt)
          if not ok then warn(tostring(err)) end
          return unpack(r)
        end)
      end
      if not W.draw and type(rawget(_G, "displayMousePromptIcons")) == "function" then
        W.draw = true
        wrap("displayMousePromptIcons", function(game, ...)
          local r = { game(...) }
          -- A scene's map has no battle interface.
          if _G.QM.Scenes and _G.QM.Scenes.on_map() then return unpack(r) end
          local C = _G.QM.Camera
          local ok, err
          if C and C.installed then
            -- Each part where it belongs, whatever the camera does.
            ok, err = C.draw("map", draw, "map")
            if ok ~= false then ok, err = C.draw("screen", draw, "screen") end
            ok = ok ~= false
          else ok, err = pcall(draw) end
          if not ok and not R.draw_failed then R.draw_failed = true warn("bars: " .. tostring(err)) end
          return unpack(r)
        end)
      end
      for _, name in ipairs({ "weaponFiring", "weaponFiring2" }) do
        if not W[name] and type(rawget(_G, name)) == "function" then
          W[name] = true
          wrap(name, shot)
        end
      end
      R.installed = W.infantryUpdate and W.draw and W.weaponFiring and W.weaponFiring2 or false
    end
  end
end

-- QuarterMaster: Classic's TP (QM.TP), the commander's points the game's buttons cost.
--   QM.TP.get()      the TP now
--   QM.TP.give(n)    n TP through the game's giveTp: its cap, its ribbons, none in Last stand
--   QM.TP.cap(n)     the cap before ribbons add to it (the game's 20); nil puts the game's
--                    back. Returns the cap now. Needs tp_cap in qm_features (the hook in giveTp).
-- Trench mode has no cap, as in the game.
do
  _G.QM = _G.QM or {}
  if not _G.QM.TP then
    local T = { GAME_CAP = 20 }
    _G.QM.TP = T
    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("TP", tostring(msg)) else print("[QM][TP] " .. tostring(msg)) end end

    function T.get()
      local p = rawget(_G, "player")
      return type(p) == "table" and tonumber(p.tp) or 0
    end

    function T.give(n)
      n = tonumber(n)
      if not n then warn("give takes a number") return T.get() end
      local give = rawget(_G, "giveTp")
      if type(give) == "function" then give(n) end
      return T.get()
    end

    function T.cap(n)
      if n ~= nil then
        n = tonumber(n)
        if not n or n < 0 then warn("cap takes a number, 0 or more, or nil") return T.base() end
        n = math.floor(n)
      end
      _G.__qm_tp_cap = n
      return T.base()
    end

    function T.base()
      return tonumber(rawget(_G, "__qm_tp_cap")) or T.GAME_CAP
    end
  end
end
