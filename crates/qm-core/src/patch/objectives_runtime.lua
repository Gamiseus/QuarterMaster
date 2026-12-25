-- QuarterMaster: objectives (QM.Objectives)
-- What the squad has to do in a battle, and the XP it pays, as the game's own objective
-- conditions do (link_up, gerhardts_pressure, vultures_nest, a_bridge_too_far,
-- secondary_duties, butter_bar): x2 XP when it is met, none when it is not.
--   QM.Objectives.begin(def, id) -> its state: one objective, from now until the battle ends.
--     def = { kind, target, radius = 150, minutes, seconds, reward = 2, fail = 0, text,
--       met_text, failed_text, from, unit, vehicle, name }
--     kind: reach (a soldier of the squad within the radius of the target), hold (the squad
--       there and no enemy, for seconds in all), destroy (the target object destroyed), timer
--       (the battle won within minutes), carry (the game's supply crate, laid at from, brought
--       to the target; with no target, carried to the end of the map), escort (a soldier, or a
--       vehicle, that starts at from and walks to the target; failed if it dies), clear (no
--       enemy within the radius for seconds on end).
--     target: a place (front, enemy, anywhere, start, line), [x, y], or a place entry
--       ({ object, image, at, ... }, as QM.Map's): the object put down there, which is the
--       marker (and what destroy destroys).
--     box: { x0, y0, x1, y1 }, in place of the radius round the target.
--     minutes: the time it has, from the start of the battle (timer's time to win in). It is
--       failed when they run out, and at the end of the battle when it is not met.
--   A condition's objective = { ... } begins as the condition's battle starts.
--   QM.Objectives.list() -> the battle's states; QM.Objectives.get(id)
--   QM.Objectives.complete(id), QM.Objectives.fail(id): met or failed now, for Lua's own kinds.
-- Events: objective_met(id, kind), objective_failed(id, kind). A line on screen as each begins
-- (text), is met and is failed, through the game's anounceStuff. The states are in the save
-- (player.qmObjectives), so a battle loaded from a save goes on with them; a battle's XP is
-- multiplied by each met objective's reward and each failed one's fail, in postMissionAdmin
-- before the XP is added (__qm_objective_xp).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Objectives then
    local O = { defs = {}, clock = 0 }
    _G.QM.Objectives = O

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Objectives", tostring(msg)) else print("[QM][Objectives] " .. tostring(msg)) end
    end

    local function wrap(name, make)
      if type(rawget(_G, name)) ~= "function" then return false end
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then w(name, make) else rawset(_G, name, make(rawget(_G, name))) end
      return true
    end

    O.KINDS = { reach = true, hold = true, destroy = true, timer = true, carry = true, escort = true, clear = true }
    O.RADIUS = 150
    O.CRATE = "loot_supplyBox"

    local function now()
      local p = rawget(_G, "player")
      return type(p) == "table" and tonumber(p.missionTime) or 0
    end

    local function states()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return nil end
      if type(p.qmObjectives) ~= "table" then p.qmObjectives = {} end
      return p.qmObjectives
    end

    function O.list()
      local p = rawget(_G, "player")
      return type(p) == "table" and type(p.qmObjectives) == "table" and p.qmObjectives or {}
    end

    function O.get(id)
      for _, s in ipairs(O.list()) do if s.id == id then return s end end
      return nil
    end

    -- One given up before it was met or failed: it counts for nothing (a condition that ended).
    function O.drop(id)
      local list = O.list()
      for i = #list, 1, -1 do if list[i].id == id and list[i].state == "active" then table.remove(list, i) end end
    end

    local function say(text, good)
      if type(text) ~= "string" or text == "" then return end
      if type(rawget(_G, "anounceStuff")) == "function" then pcall(anounceStuff, text) end
      local sound = rawget(_G, good and "partisantsProc" or "badStuff")
      if good == nil then sound = nil end
      if sound and sound.clone then pcall(function() sound:clone():play() end) end
    end

    local function emit(name, s)
      local E = _G.QM and _G.QM.Events
      if E and E.emit then E.emit(name, s.id, s.kind) end
    end

    -- A finished carry's crate is off its carrier, so the next one starts without it: unless
    -- another carry, or the game's own supply run, still needs it.
    local function drop_crate()
      local p = rawget(_G, "player")
      if type(p) ~= "table" or (tonumber(p.bcModSupply) or 0) > 0 then return end
      for _, s in ipairs(O.list()) do
        if s.kind == "carry" and s.state == "active" then return end
      end
      for _, d in ipairs(type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
        if type(d) == "table" and d.faction == "allied" and (tonumber(d.supplyBox) or 0) > 0 then d.supplyBox = 0 end
      end
    end

    local function finish(s, met, quiet)
      if s.state ~= "active" then return end
      s.state = met and "met" or "failed"
      if s.kind == "carry" then drop_crate() end
      if not quiet then
        if met then say(s.met_text or ("Objective met: " .. (s.title or s.id)), true)
        else say(s.failed_text or ("Objective failed: " .. (s.title or s.id)), false) end
      end
      emit(met and "objective_met" or "objective_failed", s)
    end

    function O.complete(id)
      local s = O.get(id)
      if s then finish(s, true) return true end
      return false
    end

    function O.fail(id)
      local s = O.get(id)
      if s then finish(s, false) return true end
      return false
    end

    -- A spot: a place, [x, y], or where a place entry's object went.
    local function spot(at, by)
      if type(at) == "table" then return tonumber(at[1] or at.x) or 0, tonumber(at[2] or at.y) or 0 end
      local C = _G.QM and _G.QM.Conditions
      if C and C.place then return C.place(at or "front", by or "allied") end
      return 600, 450
    end

    -- The marker: the object put down for the target, tagged with the objective's key.
    local function marker(s)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or not s.mark then return nil end
      for _, l in ipairs({ "placeables", "buildings", "deco", "rocks" }) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(e) == "table" and e.qmObjective == s.key then return e, l end
        end
      end
      return nil
    end

    local function put_marker(s, entry)
      local M = _G.QM and _G.QM.Map
      if not (M and M.place) then warn(s.id .. ": the target's object needs QM.Map") return nil end
      local list = M.prepare and M.prepare({ entry }, "objective:" .. s.id) or { entry }
      local pl = list[1]
      local x, y = spot(pl.at or "front")
      local def = M.OBJECTS and M.OBJECTS[pl.object or "prop"]
      if not def then warn(s.id .. ": there is no map object " .. tostring(pl.object)) return nil end
      local opts = { image = pl.qmImage or pl.image, image_key = pl.qmImageKey, destroyed = pl.qmDestroyedImage or pl.destroyed,
        destroyed_key = pl.qmDestroyedKey, size = pl.size, rotation = pl.rotation, cover = pl.cover,
        aura = pl.aura, side = pl.side or "allied", id = "objective:" .. s.id }
      if type(opts.image) == "string" and opts.image:match("%.%a+$") then opts.image = nil end
      if type(opts.destroyed) == "string" and opts.destroyed:match("%.%a+$") then opts.destroyed = nil end
      local e = M.place(pl.object or "prop", x, y, opts)
      if e then e.qmObjective = s.key end
      return e
    end

    local function alive(d)
      return type(d) == "table" and (tonumber(d.health) or 0) > 0 and d.dead ~= 1 and d.death ~= 1
    end

    local function near(d, s)
      local b = s.box
      if b then
        local x, y = tonumber(d.x) or 0, tonumber(d.y) or 0
        return x >= b[1] and x <= b[3] and y >= b[2] and y <= b[4]
      end
      local dx, dy = (tonumber(d.x) or 0) - s.x, (tonumber(d.y) or 0) - s.y
      return dx * dx + dy * dy <= s.r * s.r
    end

    -- The squad (the player's soldiers) and the enemy within the objective's radius.
    local function count(s)
      local p = rawget(_G, "player")
      local squad, enemy = 0, 0
      for _, d in ipairs(type(p) == "table" and type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
        if alive(d) and near(d, s) then
          if d.faction == "allied" and d.playerControlled == 1 then squad = squad + 1
          elseif d.faction == "axis" then enemy = enemy + 1 end
        end
      end
      return squad, enemy
    end

    local function carrier(s)
      local p = rawget(_G, "player")
      for _, d in ipairs(type(p) == "table" and type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
        if alive(d) and d.faction == "allied" and (tonumber(d.supplyBox) or 0) > 0 and (s == nil or near(d, s)) then return d end
      end
      return nil
    end

    -- The escorted soldier or vehicle, by its tag.
    local function escorted(s)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return nil end
      for _, l in ipairs({ "deployedTroops", "deployedVehicles" }) do
        for _, d in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if type(d) == "table" and d.qmEscort == s.key then return d, l end
        end
      end
      return nil
    end

    local function make_escort(s, def)
      local x, y = spot(def.from or "start")
      local e
      if def.vehicle then
        local V = _G.QM and _G.QM.Vehicles
        e = V and V.spawn and V.spawn(def.vehicle, x, y)
        if not e then warn(s.id .. ": the vehicle " .. tostring(def.vehicle) .. " could not be spawned") return nil end
        e.faction = e.faction or "allied"
      else
        local A = _G.QM and _G.QM.Abilities
        e = A and A.make_soldier and A.make_soldier(def.unit, nil, x, y, s.x)
        if not e then warn(s.id .. ": the escorted soldier could not be made") return nil end
        if type(def.name) == "string" and def.name ~= "" then e.name = def.name end
      end
      e.qmEscort = s.key
      O.watch_escorts()
      return e
    end

    local function lay_crate(def)
      local x, y = spot(def.from or "start")
      local p = rawget(_G, "player")
      if type(rawget(_G, "createLootByName")) == "function" then
        createLootByName(O.CRATE, x, y)
      elseif type(p) == "table" and type(p.lootables) == "table" then
        p.lootables[#p.lootables + 1] = { name = O.CRATE, x = x, y = y, flagged = 1, faction = "allied",
          argument = "", size = 10, rotation = 0 }
      end
      local list = type(p) == "table" and p.lootables
      if type(list) == "table" and list[#list] then list[#list].life = 999 end
    end

    -- One objective from now on; a second begin with the same id in the same battle (a battle
    -- loaded from a save, or battle_start again) goes on with the first.
    function O.begin(def, id)
      if type(def) ~= "table" or not O.KINDS[def.kind] then
        warn(tostring(id) .. ": an objective needs a kind (" .. "reach, hold, destroy, timer, carry, escort or clear)")
        return nil
      end
      id = tostring(id or def.id or def.kind)
      local list = states()
      if not list then return nil end
      local had = O.get(id)
      if had then return had end
      local s = { id = id, key = "objective:" .. id, kind = def.kind, state = "active", r = tonumber(def.radius) or O.RADIUS,
        reward = tonumber(def.reward) or 2, fail = tonumber(def.fail) or 0, start = now(),
        limit = tonumber(def.minutes) and tonumber(def.minutes) * 60 or nil, need = tonumber(def.seconds),
        box = type(def.box) == "table" and { def.box[1], def.box[2], def.box[3], def.box[4] } or nil,
        held = 0, title = def.title, met_text = def.met_text, failed_text = def.failed_text }
      O.defs[id] = def
      if s.kind == "clear" and not s.need then s.need = 10 end
      if s.kind == "hold" and not s.need then s.need = 60 end
      -- The target: a spot, or the marker object put down there.
      local t = def.target
      if type(t) == "table" and (t.object ~= nil or t.image ~= nil or t.image_file ~= nil) then
        s.mark = true
        local e = marker(s) or put_marker(s, t)
        if e then
          s.x, s.y = tonumber(e.x) or 0, tonumber(e.y) or 0
          s.mx, s.my = e.x, e.y
        else s.x, s.y = spot(t.at or "front") s.mark = nil end
      elseif t ~= nil then
        s.x, s.y = spot(t)
      end
      if s.x == nil and s.kind ~= "timer" and s.kind ~= "carry" then
        s.x, s.y = spot("enemy")
      end
      if s.kind == "destroy" and not s.mark then
        warn(id .. ": destroy needs an object as its target; it cannot be met")
      end
      list[#list + 1] = s
      if s.kind == "carry" then lay_crate(def) end
      if s.kind == "escort" then make_escort(s, def) end
      say(def.text, nil)
      O.install()
      return s
    end

    -- Every objective, checked (twice a second).
    function O.check()
      local p = rawget(_G, "player")
      if type(p) ~= "table" or p.gameState ~= 0 or type(p.qmObjectives) ~= "table" then return end
      local t = now()
      local dt = O.last and math.max(0, t - O.last) or 0
      O.last = t
      for _, s in ipairs(p.qmObjectives) do
        if s.state == "active" then
          local k = s.kind
          if k == "reach" then
            local squad = count(s)
            if squad > 0 then finish(s, true) end
          elseif k == "hold" then
            local squad, enemy = count(s)
            if squad > 0 and enemy == 0 then s.held = s.held + dt end
            if s.held >= s.need then finish(s, true) end
          elseif k == "clear" then
            local _, enemy = count(s)
            if enemy == 0 then s.held = s.held + dt else s.held = 0 end
            if s.held >= s.need then finish(s, true) end
          elseif k == "destroy" then
            if s.mark and not marker(s) then
              -- A bunker the game rebuilds as its next stage stands on: the new one is the mark.
              local again = nil
              for _, b in ipairs(type(p.buildings) == "table" and p.buildings or {}) do
                if type(b) == "table" and b.x == s.mx and b.y == s.my and b.qmObjective == nil
                  and type(b.name) == "string" and b.name:match("^bunker2") then again = b break end
              end
              if again then again.qmObjective = s.key else finish(s, true) end
            end
          elseif k == "carry" then
            if s.x and carrier(s) then finish(s, true) end
          elseif k == "escort" then
            local e = escorted(s)
            if not e or not alive(e) then finish(s, false)
            elseif near(e, s) then finish(s, true) end
          end
          if s.state == "active" and s.limit and t - s.start >= s.limit then finish(s, false) end
        end
      end
    end

    -- Whether the battle that is ending was won, as postMissionAdmin is about to show it.
    local function won()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return false end
      if (tonumber(p.ui_squadLostFade) or 0) > 255 or p.ui_sack == 1 then return false end
      return p.ui_mapReset == 1
    end

    -- The battle's XP, at its end: what is still open is decided, then each objective's
    -- multiplier is applied.
    function O.xp(total)
      local p = rawget(_G, "player")
      total = tonumber(total) or 0
      if type(p) ~= "table" or type(p.qmObjectives) ~= "table" or #p.qmObjectives == 0 then return total end
      local w = won()
      for _, s in ipairs(p.qmObjectives) do
        if s.state == "active" then
          if s.kind == "timer" then finish(s, w, true)
          elseif s.kind == "carry" and s.x == nil then finish(s, w and (O.carried or carrier(nil) ~= nil), true)
          else finish(s, false, true) end
        end
      end
      local m = 1
      for _, s in ipairs(p.qmObjectives) do
        if s.state == "met" then m = m * s.reward elseif s.state == "failed" then m = m * s.fail end
      end
      p.qmObjectives = nil
      O.last = nil
      return math.floor(total * m + 0.5)
    end
    _G.__qm_objective_xp = function(total)
      local ok, r = pcall(O.xp, total)
      if ok then return r end
      warn("the battle's XP: " .. tostring(r))
      return total
    end

    -- An escort walks (or drives) to its objective's target by the game's own movement orders,
    -- never more than 100 ahead of the squad's front.
    local function steer(d)
      if type(d) ~= "table" or not d.qmEscort then return end
      for _, s in ipairs(O.list()) do
        if s.key == d.qmEscort and s.state == "active" and s.x then
          local front = type(rawget(_G, "alliedFrontLine")) == "function" and alliedFrontLine() or s.x
          d.targetx = math.min(s.x, front + 100)
          d.targety = s.y
          if d.operationalTimer ~= nil then d.operationalTimer = math.max(tonumber(d.operationalTimer) or 0, 600) end
          return
        end
      end
    end
    O.steer = steer

    function O.watch_escorts()
      if O.escortsWrapped then return end
      O.escortsWrapped = true
      wrap("soldierAI", function(orig) return function(soldier, ...)
        local r = { orig(soldier, ...) }
        if type(soldier) == "table" and soldier.qmEscort then steer(soldier) end
        return (table.unpack or unpack)(r)
      end end)
      wrap("vehicleUpdate", function(orig) return function(...)
        local r = { orig(...) }
        local p = rawget(_G, "player")
        for _, v in ipairs(type(p) == "table" and type(p.deployedVehicles) == "table" and p.deployedVehicles or {}) do
          if type(v) == "table" and v.qmEscort then steer(v) end
        end
        return (table.unpack or unpack)(r)
      end end)
    end

    -- Twice a second, through QM.Events' frame.
    function O.install()
      if O.installed then return end
      local E = _G.QM and _G.QM.Events
      if not E or type(E.tick) ~= "function" then return end
      O.installed = true
      local tick = E.tick
      E.tick = function(...)
        local r = { tick(...) }
        local c = os.clock()
        if c - O.clock >= 0.5 then
          O.clock = c
          local ok, err = pcall(O.check)
          if not ok then warn(tostring(err)) end
        end
        return (table.unpack or unpack)(r)
      end
      -- The game's supply run takes the crates before the battle's XP is asked for.
      wrap("postMissionAdmin", function(orig) return function(...)
        O.carried = carrier(nil) ~= nil
        local r = { orig(...) }
        O.carried = nil
        return (table.unpack or unpack)(r)
      end end)
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("game_loaded", function()
        local p = rawget(_G, "player")
        -- In the menus, a battle left to be resumed (ui_gameStarted) keeps its objectives.
        if type(p) == "table" and p.gameState ~= 0 and p.ui_gameStarted ~= 1 then p.qmObjectives = nil O.last = nil return end
        if type(p) == "table" and type(p.qmObjectives) == "table" and #p.qmObjectives > 0 then
          O.last = nil
          O.install()
          for _, s in ipairs(p.qmObjectives) do
            if s.kind == "escort" and s.state == "active" then O.watch_escorts() end
          end
        end
      end, "qm:objectives")
      E.on("world_moved", function(by)
        local p = rawget(_G, "player")
        for _, s in ipairs(type(p) == "table" and type(p.qmObjectives) == "table" and p.qmObjectives or {}) do
          if s.x then s.x = s.x - by end
          if s.mx then s.mx = s.mx - by end
          if s.box then s.box[1], s.box[3] = s.box[1] - by, s.box[3] - by end
        end
      end, "qm:objectives")
      E.on("battle_end", function()
        local p = rawget(_G, "player")
        if type(p) == "table" and p.ui_gameStarted ~= 1 then p.qmObjectives = nil end
        O.last = nil
      end, "qm:objectives")
    end
  end
end
