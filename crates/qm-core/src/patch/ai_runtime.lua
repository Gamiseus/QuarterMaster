-- QuarterMaster: the AI hook (QM.AI)
-- A mod's Lua steers soldiers and vehicles past the game's own AI: a hook called a few times a
-- second for each soldier (or vehicle) a filter picks, and orders that hold against the game's
-- AI until they are done or cleared.
--   QM.AI.on(filter, fn[, rate])       fn(soldier, dt) for each living soldier filter picks
--                                      ({ side, unit, class }, each a name or a list), rate
--                                      calls a second (2); returns a handle
--   QM.AI.vehicle(filter, fn[, rate])  the same for vehicles ({ side, tag })
--   QM.AI.off(handle)                  stops a hook
--   QM.AI.target(who, enemy)           who fires at enemy (a soldier or a vehicle) whenever he
--                                      can; nil clears it. For a soldier, a vehicle the game's
--                                      soldiers would not fire at (no one aboard) is refused,
--                                      and the order ends when it empties; a soldier who is
--                                      down (10 health or less) is refused the same way
--   QM.AI.worth(vehicle)               whether the game's soldiers fire at that vehicle
--   QM.AI.move(who, x, y[, force])     who goes to x, y; force: no stopping on the way
--   QM.AI.on_route(fn, owner)          fn(who, x, y) -> { { x, y }, ... } or nil: the spots a
--                                      move goes through first (a mod that finds paths); the
--                                      first hook giving a route wins, none: straight there
--   QM.AI.on_sight(fn, owner)          fn(from, to) whenever the game asks whether somebody or a
--                                      vehicle sees another: false, he doesn't; "through_smoke",
--                                      smoke is no hindrance to him; nil, as the game has it. to
--                                      may be a bare spot, { x, y }. nil for fn takes it away
--   QM.AI.hold(who[, seconds])         who stays where he is, still fighting
--   QM.AI.state(soldier, state[, seconds])  a pose of the game's: idle, aim, proneAim, observe,
--                                      call, analyze, brief (he does not fight in the last
--                                      four); false when he has no picture for it, as the
--                                      game's Germans for analyze and brief
--   QM.AI.clear(who)                   every order on who; QM.AI.order(who) the orders now
-- How it holds: infantryUpdate and vehicleUpdate run as the game's, then the hooks and the
-- orders; a target goes through the game's own choice of target (a soldier prefers the enemy
-- marked for him, as the player's marks do; a machine gunner keeps to the ordered one once his
-- own look around finds him) and the vehicles' engage functions. Orders are
-- not saved: after a load the hooks give them again.
do
  _G.QM = _G.QM or {}
  if not _G.QM.AI then
    local M = { hooks = {}, vhooks = {}, clock = 0, installed = false, next_handle = 0 }
    M.orders = setmetatable({}, { __mode = "k" })
    _G.QM.AI = M

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("AI", tostring(msg)) else print("[QM][AI] " .. tostring(msg)) end end

    M.RATE = { 0.1, 30 }
    M.DEFAULT_RATE = 2
    -- The game's poses an order can hold; true: he goes on fighting in it.
    M.STATES = { idle = true, aim = true, proneAim = true, observe = false,
      call = false, analyze = false, brief = false }

    local no_frame = {}   -- pictures already told of

    local function set_of(v)
      if v == nil then return nil end
      local out = {}
      if type(v) == "table" then for _, x in ipairs(v) do out[tostring(x)] = true end
      else out[tostring(v)] = true end
      return out
    end

    local function alive(e)
      return type(e) == "table" and (tonumber(e.dead) or 0) ~= 1 and (tonumber(e.health) or 0) > 0
    end

    local function troops() local p = rawget(_G, "player") return type(p) == "table" and type(p.deployedTroops) == "table" and p.deployedTroops or {} end
    local function vehicles() local p = rawget(_G, "player") return type(p) == "table" and type(p.deployedVehicles) == "table" and p.deployedVehicles or {} end

    local function index_in(list, e)
      for i, x in ipairs(list) do if x == e then return i end end
      return nil
    end
    local function is_vehicle(e) return index_in(vehicles(), e) ~= nil end
    M.is_vehicle = is_vehicle

    -- A vehicle worth firing at, by the game's rule (ai.lua's soldierAI): someone aboard, or
    -- one of the armed kinds it always fires at; a horse cart only while its gunner is aboard.
    local ARMED = { m10 = true, greyHound = true, m20 = true, halfTrack = true, flakPanzer = true, sdkfz222 = true }
    local function worth(v)
      if v.tag == "horseCart" and (tonumber(v.gunner) or 0) <= 0 then return false end
      local aboard = (tonumber(v.driver) or 0) + (tonumber(v.gunner) or 0) + (tonumber(v.pax) or 0)
      return aboard > 0 or ARMED[v.tag] == true
    end
    M.worth = worth

    -- The game fires at no soldier who is down.
    local function down(e) return (tonumber(e.health) or 0) <= 10 end

    -- Hooks ----------------------------------------------------------------------------------

    local function rate_of(rate)
      if rate == nil then return M.DEFAULT_RATE end
      local r = tonumber(rate)
      if not r then warn("rate is a number of calls a second") return M.DEFAULT_RATE end
      if r < M.RATE[1] or r > M.RATE[2] then
        warn("rate " .. r .. " is outside " .. M.RATE[1] .. " to " .. M.RATE[2] .. "; " .. math.max(M.RATE[1], math.min(M.RATE[2], r)) .. " is used")
        r = math.max(M.RATE[1], math.min(M.RATE[2], r))
      end
      return r
    end

    local function add(list, filter, fn, rate, keys)
      if type(fn) ~= "function" then warn("a hook needs a function") return nil end
      if filter ~= nil and type(filter) ~= "table" then warn("a hook's filter is a table") return nil end
      local f = {}
      for k, v in pairs(filter or {}) do
        if keys[k] then f[k] = set_of(v) else warn("filter key " .. tostring(k) .. " is not one of " .. table.concat(keys.list, ", ")) end
      end
      M.next_handle = M.next_handle + 1
      local h = { id = M.next_handle, filter = f, fn = fn, rate = rate_of(rate),
        due = setmetatable({}, { __mode = "k" }), last = setmetatable({}, { __mode = "k" }) }
      list[#list + 1] = h
      M.install()
      return h.id
    end

    local SOLDIER_KEYS = { side = true, unit = true, class = true, list = { "side", "unit", "class" } }
    local VEHICLE_KEYS = { side = true, tag = true, list = { "side", "tag" } }

    function M.on(filter, fn, rate) return add(M.hooks, filter, fn, rate, SOLDIER_KEYS) end
    function M.vehicle(filter, fn, rate) return add(M.vhooks, filter, fn, rate, VEHICLE_KEYS) end

    function M.off(handle)
      for _, list in ipairs({ M.hooks, M.vhooks }) do
        for i = #list, 1, -1 do
          if list[i].id == handle then table.remove(list, i) return true end
        end
      end
      return false
    end

    local function unit_of(s)
      local u = s.tag
      if u == nil or u == s.faction then return "base" end
      return u
    end

    local function picks(f, e, vehicle)
      if f.side and not f.side[tostring(e.faction)] then return false end
      if vehicle then
        if f.tag and not f.tag[tostring(e.tag)] then return false end
      else
        if f.unit and not f.unit[unit_of(e)] then return false end
        if f.class and not f.class[tostring(e.spec)] then return false end
      end
      return true
    end
    --- For the other AI runtimes: a function saying whether a soldier is one the filter means.
    function M.filter(filter)
      if type(filter) ~= "table" then return nil end
      local f = {}
      for k, v in pairs(filter) do
        if not SOLDIER_KEYS[k] or k == "list" then
          warn("filter key " .. tostring(k) .. " is not one of side, unit, class")
          return nil
        end
        f[k] = set_of(v)
      end
      return function(e) return picks(f, e, false) end
    end

    local function run(list, things, vehicle)
      local now = M.clock
      for _, h in ipairs(list) do
        local step = 1 / h.rate
        for i, e in ipairs(things) do
          if alive(e) and picks(h.filter, e, vehicle) then
            local due = h.due[e]
            -- Spread over the period, so not every soldier is called on the same frame.
            if due == nil then due = now + step * ((i % 16) / 16) h.due[e] = due end
            if now >= due then
              local last = h.last[e]
              h.last[e] = now
              h.due[e] = (now - due < step) and (due + step) or (now + step)
              local ok, err = pcall(h.fn, e, last and (now - last) or step)
              if not ok then warn("a hook failed: " .. tostring(err)) end
            end
          end
        end
      end
    end

    -- Orders ---------------------------------------------------------------------------------

    local function order_of(who)
      if type(who) ~= "table" then return nil end
      local o = M.orders[who]
      if not o then o = {} M.orders[who] = o end
      o.vehicle = o.vehicle or is_vehicle(who)
      return o
    end

    function M.target(who, enemy)
      if type(who) ~= "table" then return false end
      if enemy == nil then
        if M.orders[who] then M.orders[who].target = nil end
        return true
      end
      if not alive(enemy) then return false end
      if enemy.faction == who.faction then warn("a target is of the other side") return false end
      local enemy_vehicle = is_vehicle(enemy)
      if enemy_vehicle and not is_vehicle(who) and not worth(enemy) then return false end
      if not enemy_vehicle and down(enemy) then return false end
      local o = order_of(who)
      o.target = enemy
      o.target_vehicle = enemy_vehicle
      M.install()
      return true
    end

    function M.move(who, x, y, force)
      x, y = tonumber(x), tonumber(y)
      if type(who) ~= "table" or not x or not y then return false end
      local o = order_of(who)
      o.move = { x = x, y = y, force = force == true, route = M.route(who, x, y), leg = 1 }
      o.hold = nil
      -- As the player's own order: walk now, aim at nothing.
      if (tonumber(who.pinned) or 0) == 0 and not o.vehicle then who.state = "idle" who.aim = 0 end
      who.stateTimer = 0.3
      who.targetPointer = 0
      who.temporaryStop = 0
      if o.vehicle then who.actionTimer = 1 end
      local first = o.move.route and o.move.route[1]
      who.targetx, who.targety = first and first[1] or x, first and first[2] or y
      M.install()
      return true
    end

    -- Route hooks: the first that gives spots for a move.
    M.routes = {}
    function M.on_route(fn, owner)
      if type(fn) ~= "function" then return nil end
      for i = #M.routes, 1, -1 do
        if owner ~= nil and M.routes[i].owner == owner then table.remove(M.routes, i) end
      end
      M.routes[#M.routes + 1] = { fn = fn, owner = owner }
      return fn
    end
    -- Who sees whom. The game asks los2 or los3 for each pair it looks at, for soldiers and vehicles.
    M.sights = {}
    local sights_wrapped = false
    local function look(game, from, to, ...)
      local through, i = false, 1
      while i <= #M.sights do
        local h = M.sights[i]
        local ok, answer = pcall(h.fn, from, to)
        if ok and answer == false then return false end
        if ok and type(answer) == "string" and answer ~= "through_smoke" then
          ok, answer = false, "it returned \"" .. answer .. "\", not false, \"through_smoke\" or nil"
        end
        if ok then
          through = through or answer == "through_smoke"
          i = i + 1
        else
          table.remove(M.sights, i)
          warn("a sight hook failed and is taken away (" .. tostring(h.owner or "?") .. "): " .. tostring(answer))
        end
      end
      local p = rawget(_G, "player")
      local all = through and p.losBlockers
      if not all or #all == 0 then return game(from, to, ...) end
      local rest = {}
      for _, b in ipairs(all) do if b.type ~= "smoke" then rest[#rest + 1] = b end end
      p.losBlockers = rest
      local ok, sees = pcall(game, from, to, ...)
      p.losBlockers = all
      if not ok then error(sees, 0) end
      return sees
    end
    local function wrap_sights()
      if sights_wrapped or #M.sights == 0 or type(rawget(_G, "los2")) ~= "function" then return end
      sights_wrapped = true
      local w = rawget(_G, "__qm_wrap") or function(name, make) _G[name] = make(_G[name]) end
      for _, name in ipairs({ "los2", "los3" }) do
        if rawget(_G, name) then
          w(name, function(game) return function(from, to, ...)
            if #M.sights == 0 then return game(from, to, ...) end
            return look(game, from, to, ...)
          end end)
        end
      end
    end
    function M.on_sight(fn, owner)
      for i = #M.sights, 1, -1 do
        if owner ~= nil and M.sights[i].owner == owner then table.remove(M.sights, i) end
      end
      if fn == nil then return nil end
      if type(fn) ~= "function" then warn("on_sight needs a function") return nil end
      M.sights[#M.sights + 1] = { fn = fn, owner = owner }
      wrap_sights()
      return fn
    end
    if _G.QM.Events and type(_G.QM.Events.on) == "function" then _G.QM.Events.on("battle_start", wrap_sights, "qm:ai") end

    function M.route(who, x, y)
      for _, r in ipairs(M.routes) do
        local ok, list = pcall(r.fn, who, x, y)
        if not ok then
          warn("a route hook failed: " .. tostring(list))
        elseif type(list) == "table" and #list > 0 then
          local out = {}
          for _, q in ipairs(list) do
            local qx, qy = tonumber(q[1] or q.x), tonumber(q[2] or q.y)
            if qx and qy then out[#out + 1] = { qx, qy } end
          end
          if #out > 0 then return out end
        end
      end
      return nil
    end
    -- Where a move heads now: the next spot of its route, then its end. reach: how near counts.
    local function heading(m, s, reach)
      while m.route and m.leg <= #m.route do
        local q = m.route[m.leg]
        local dx, dy = (tonumber(s.x) or 0) - q[1], (tonumber(s.y) or 0) - q[2]
        if dx * dx + dy * dy >= reach then return q[1], q[2] end
        m.leg = m.leg + 1
      end
      return m.x, m.y
    end

    function M.hold(who, seconds)
      if type(who) ~= "table" then return false end
      local o = order_of(who)
      o.hold = { x = who.x, y = who.y, till = tonumber(seconds) and (M.clock + tonumber(seconds)) or nil }
      o.move = nil
      -- At once, so he takes no step on the next frame.
      local stop = o.vehicle and 0.5 or 1
      if (tonumber(who.temporaryStop) or 0) < stop then who.temporaryStop = stop end
      who.targetx, who.targety = who.x, who.y
      M.install()
      return true
    end

    function M.state(who, name, seconds)
      if type(who) ~= "table" then return false end
      if name == nil then
        if M.orders[who] then M.orders[who].state = nil end
        return true
      end
      if M.STATES[name] == nil then
        local names = {}
        for k in pairs(M.STATES) do names[#names + 1] = k end
        table.sort(names)
        warn("state " .. tostring(name) .. " is not one of " .. table.concat(names, ", "))
        return false
      end
      local o = order_of(who)
      if o.vehicle then warn("a vehicle has no states") return false end
      -- The game stops at drawing a frame that is not there.
      local Art = _G.QM.Art
      local frame = Art and Art.name(who, "_" .. name, true) or tostring(who.tag) .. "_" .. name
      if _G[frame] == nil then
        if not no_frame[frame] then
          no_frame[frame] = true
          warn("state " .. name .. ": a " .. tostring(who.tag) .. " soldier has no picture for it (" .. frame .. "); refused")
        end
        return false
      end
      o.state = { name = name, x = who.x, y = who.y, till = tonumber(seconds) and (M.clock + tonumber(seconds)) or nil }
      who.state = name
      if name == "aim" or name == "proneAim" then who.aim = 0 end
      if not M.STATES[name] and (tonumber(who.actionTimer) or 0) < 0.2 then who.actionTimer = 0.2 end
      M.install()
      return true
    end

    function M.clear(who)
      if type(who) == "table" then M.orders[who] = nil end
    end

    local function empty(o) return not (o.target or o.move or o.hold or o.state) end

    -- An order's target is gone: dead, or for a soldier a vehicle no longer worth firing at.
    local function over(o)
      return not alive(o.target) or (o.target_vehicle and not o.vehicle and not worth(o.target)) or false
    end

    -- One to fire at now. While a soldier is down the order waits, for the game fires at none:
    -- he may get up, and a mod that finishes the wounded goes by the order.
    local function standing(o)
      return not over(o) and (o.target_vehicle or not down(o.target))
    end

    function M.order(who)
      local o = type(who) == "table" and M.orders[who]
      if not o or empty(o) then return nil end
      return {
        target = o.target,
        move = o.move and { x = o.move.x, y = o.move.y, force = o.move.force, route = o.move.route } or nil,
        hold = o.hold ~= nil,
        state = o.state and o.state.name or nil,
      }
    end

    -- After the game's update: each order put back where the game moved it.
    local function apply_soldier(s, o)
      if o.target and over(o) then o.target = nil end
      if o.state then
        local st = o.state
        local pinned = (tonumber(s.pinned) or 0) ~= 0
        if st.till and M.clock >= st.till then
          o.state = nil
          if not pinned then
            s.state = "idle"
            s.stateTimer = 0.3
          end
        elseif not pinned then
          -- A pinned soldier takes cover as the game has him; the pose comes back after.
          s.state = st.name
          if (tonumber(s.stateTimer) or 0) < 0.2 then s.stateTimer = 0.2 end
          if not M.STATES[st.name] and (tonumber(s.actionTimer) or 0) < 0.2 then s.actionTimer = 0.2 end
          s.targetx, s.targety = st.x, st.y
        end
      end
      if o.hold then
        local h = o.hold
        if h.till and M.clock >= h.till then
          o.hold = nil
        else
          if (tonumber(s.temporaryStop) or 0) < 1 then s.temporaryStop = 1 end
          if (tonumber(s.patrolTimer) or 0) < 1 then s.patrolTimer = 1 end
          s.targetx, s.targety = h.x, h.y
        end
      end
      if o.move then
        local m = o.move
        local dx, dy = (tonumber(s.x) or 0) - m.x, (tonumber(s.y) or 0) - m.y
        if dx * dx + dy * dy < 100 then
          o.move = nil
        else
          s.targetx, s.targety = heading(m, s, 100)
          if (tonumber(s.patrolTimer) or 0) < 2 then s.patrolTimer = 2 end
          if m.force then s.temporaryStop = 0 end
        end
      end
    end

    local function apply_vehicle(v, o)
      if o.target and over(o) then o.target = nil end
      if o.hold then
        local h = o.hold
        if h.till and M.clock >= h.till then
          o.hold = nil
        else
          if (tonumber(v.temporaryStop) or 0) < 0.5 then v.temporaryStop = 0.5 end
          v.targetx, v.targety = h.x, h.y
        end
      end
      if o.move then
        local m = o.move
        local dx, dy = (tonumber(v.x) or 0) - m.x, (tonumber(v.y) or 0) - m.y
        if dx * dx + dy * dy < 400 then
          o.move = nil
        else
          v.targetx, v.targety = heading(m, v, 400)
          v.idleness = 0
          if m.force then v.temporaryStop = 0 end
        end
      end
    end

    local function apply(things, vehicle)
      for who, o in pairs(M.orders) do
        if (o.vehicle == true) == vehicle then
          if not alive(who) then
            M.orders[who] = nil
          else
            if vehicle then apply_vehicle(who, o) else apply_soldier(who, o) end
            if empty(o) then M.orders[who] = nil end
          end
        end
      end
    end

    -- An enemy the game's choice of target can give a soldier (ai.lua's soldierAI): in his line
    -- of sight, and within the distance he sees enemies at (half at night, but with an IR
    -- StG 44) or spotted within 1280 px (a sniper: any distance).
    local function can_take(s, e)
      local d = math.sqrt(((tonumber(s.x) or 0) - (tonumber(e.x) or 0)) ^ 2 + ((tonumber(s.y) or 0) - (tonumber(e.y) or 0)) ^ 2)
      local spotted = (tonumber(e.flagged) or 0) > 0 and (d < 1280 or s.spec == "sniper")
      if not spotted then
        local ok, range = pcall(function()
          local adj, bc = rawget(_G, "adjustedDetect"), rawget(_G, "bcDetectBonus")
          local r = (type(bc) == "function" and bc(s) or 0) + (type(adj) == "function" and adj(s) or 600)
          local p = rawget(_G, "player")
          if type(p) == "table" and (tonumber(p.bcModNight) or 0) > 0
              and not (type(s.weapon) == "table" and s.weapon.tag == "irstg44") then
            r = r / 2
          end
          return r
        end)
        if not ok or d >= (tonumber(range) or 0) then return false end
      end
      local los2 = rawget(_G, "los2")
      if type(los2) ~= "function" then return true end
      local ok, seen = pcall(los2, s, e)
      return ok and seen == true
    end

    -- A machine gunner takes his targets from the enemies his own look around found
    -- (targetOpportunities), not from marks, and weaponFiring switches among them shot by shot.
    -- When the game has him aiming at soldiers and the ordered one is among them, that one is
    -- the only one he keeps.
    local function pin_gunner(soldier, e)
      if soldier.spec ~= "gunner" or (tonumber(soldier.aim) or 0) ~= 1
          or (tonumber(soldier.vehicleTarget) or 0) ~= 0 then
        return
      end
      local list = soldier.targetOpportunities
      if type(list) ~= "table" then return end
      for _, id in ipairs(list) do
        if id == e.id then
          soldier.targetOpportunities = { e.id }
          soldier.targetPointer = e.id
          soldier.rotation = (math.atan2 or math.atan)(soldier.y - e.y, soldier.x - e.x) + 1.5
          return
        end
      end
    end

    -- A soldier's turn to decide: an enemy ordered as his target is the one the game's choice
    -- of target prefers, as an enemy the player marked for him.
    local function ordered_turn(game, soldier, i, ...)
      local o = M.orders[soldier]
      local e = o and o.target
      if not e or not standing(o) then return game(soldier, i, ...) end
      if o.target_vehicle then
        if (tonumber(soldier.aim) or 0) == 1 and (tonumber(soldier.vehicleTarget) or 0) == 1 and soldier.targetPointer == e.id then
          return game(soldier, i, ...)
        end
        local los3 = rawget(_G, "los3")
        if (tonumber(soldier.moving) or 0) == 0 and (tonumber(soldier.pinned) or 0) == 0
            and type(los3) == "function" and los3(soldier, e) then
          soldier.targetPointer = e.id
          soldier.vehicleTarget = 1
          soldier.aim = 1
          soldier.state = soldier.bipod == 1 and "proneAim" or "aim"
          soldier.rotation = (math.atan2 or math.atan)(soldier.y - e.y, soldier.x - e.x) + 1.5
          return
        end
        return game(soldier, i, ...)
      end
      local aiming = (tonumber(soldier.aim) or 0) == 1
      if aiming and (tonumber(soldier.vehicleTarget) or 0) == 0 and soldier.targetPointer == e.id then
        return game(soldier, i, ...)
      end
      -- Aiming at another: he lets go of it to look again only when the ordered one is one the
      -- game would let him take, and not more often than every 2 s; else he goes on firing.
      if aiming then
        if M.clock - (o.tried or -99) < 2 or not can_take(soldier, e) then
          return game(soldier, i, ...)
        end
        o.tried = M.clock
        soldier.aim = 0
      end
      local marked = e.marked
      e.marked = soldier.id
      local r = { pcall(game, soldier, i, ...) }
      e.marked = marked
      if not r[1] then error(r[2], 0) end
      return (table.unpack or unpack)(r, 2)
    end

    local function soldier_turn(game, soldier, i, ...)
      -- A target lost to nil (outside code aiming him with no look around) is no target: the
      -- game's own check compares it with 0.
      if soldier.targetPointer == nil then
        soldier.targetPointer = 0
        soldier.aim = 0
      end
      local o = M.orders[soldier]
      local e = o and o.target
      if not e or not standing(o) or o.target_vehicle then return ordered_turn(game, soldier, i, ...) end
      local r = { ordered_turn(game, soldier, i, ...) }
      pin_gunner(soldier, e)
      return (table.unpack or unpack)(r)
    end

    -- A vehicle engaging: the target ordered when it is there and in sight.
    local function engage(veh)
      local o = M.orders[veh]
      local e = o and o.target
      if not e or not standing(o) then return nil end
      local los3 = rawget(_G, "los3")
      if type(los3) ~= "function" or not los3(veh, e) then return nil end
      if o.target_vehicle then
        local k = index_in(vehicles(), e)
        if not k then return nil end
        veh.targetPointer, veh.vehicleTarget = e.id, 1
        return "vehicle", k
      end
      local k = index_in(troops(), e)
      if not k then return nil end
      veh.targetPointer, veh.vehicleTarget = e.id, 0
      return "infantry", k
    end

    local function wrap(name, fn)
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(...) return fn(game, ...) end end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    -- A fix to the game's own code, put in whenever QuarterMaster loads mods (the end of
    -- love.load). A machine gunner takes his target from targetOpportunities, the enemies his
    -- last look around found. With that list empty (outside code aimed him, or he aimed at a
    -- vehicle before), weaponFiring took list[randNbr(0)] and infantryVsInfantry list[0], both
    -- nil, so targetPointer became nil while he still aimed and soldierAI stopped the game on
    -- comparing it with 0. Now an empty list holds his own target for the call, so he keeps
    -- it, and a target left nil is none. Where the list is not empty the game runs as it was.
    local function keep_target(game, s, ...)
      local list = type(s) == "table" and s.spec == "gunner" and s.targetOpportunities
      local held = type(list) == "table" and #list == 0 and s.targetPointer ~= 0 and s.targetPointer or nil
      if held ~= nil then list[1] = held end
      local r = { pcall(game, ...) }
      if held ~= nil and s.targetOpportunities == list and #list == 1 and list[1] == held then list[1] = nil end
      if type(s) == "table" and s.targetPointer == nil then
        s.targetPointer = 0
        s.aim = 0
      end
      if not r[1] then error(r[2], 0) end
      return (table.unpack or unpack)(r, 2)
    end

    function M.fix_gunners()
      if M.gunners_fixed then return end
      if type(rawget(_G, "weaponFiring")) ~= "function" or type(rawget(_G, "infantryVsInfantry")) ~= "function" then
        return
      end
      M.gunners_fixed = true
      wrap("weaponFiring", function(game, idz, ...) return keep_target(game, troops()[idz], idz, ...) end)
      wrap("infantryVsInfantry", function(game, dude, ...) return keep_target(game, dude, dude, ...) end)
    end

    function M.install()
      if M.installed then return end
      for _, n in ipairs({ "infantryUpdate", "vehicleUpdate", "soldierAI", "vehicleVsInfantry", "vehicleVsVehicle" }) do
        if type(rawget(_G, n)) ~= "function" then return end
      end
      M.installed = true
      local E = _G.QM.Events
      if E and type(E.on) == "function" then
        E.on("world_moved", function(by)
          for _, o in pairs(M.orders) do
            if o.move then
              o.move.x = o.move.x - by
              for _, s in ipairs(o.move.route or {}) do s[1] = s[1] - by end
            end
            if o.hold then o.hold.x = o.hold.x - by end
          end
        end, "qm:ai")
      end
      local vs = { infantry = rawget(_G, "vehicleVsInfantry"), vehicle = rawget(_G, "vehicleVsVehicle") }
      wrap("infantryUpdate", function(game, dt, ...)
        local r = { game(dt, ...) }
        M.clock = M.clock + (tonumber(dt) or 0)
        if #M.hooks > 0 then run(M.hooks, troops(), false) end
        if next(M.orders) then apply(troops(), false) end
        return (table.unpack or unpack)(r)
      end)
      wrap("vehicleUpdate", function(game, dt, ...)
        local list = vehicles()
        local before = {}
        for who, o in pairs(M.orders) do
          if o.vehicle and o.target then before[who] = tonumber(who.actionTimer) or 0 end
        end
        local r = { game(dt, ...) }
        if #M.vhooks > 0 then run(M.vhooks, list, true) end
        -- A vehicle that chose no target of its own on its turn engages the one ordered.
        for who, at in pairs(before) do
          local o = M.orders[who]
          if o and (tonumber(who.actionTimer) or 0) > at and o.engaged ~= M.clock then
            local kind, k = engage(who)
            if kind then vs[kind](who, k) end
          end
        end
        if next(M.orders) then apply(list, true) end
        return (table.unpack or unpack)(r)
      end)
      wrap("soldierAI", soldier_turn)
      local function vs_wrap(game, veh, tgt, ...)
        local o = M.orders[veh]
        if o and o.target then
          local kind, k = engage(veh)
          if kind then
            o.engaged = M.clock
            return vs[kind](veh, k, ...)
          end
        end
        return game(veh, tgt, ...)
      end
      -- An ordered target of the other kind (a vehicle where the game chose a soldier) goes to
      -- the game's own function for it, not to the wrapper again.
      wrap("vehicleVsInfantry", function(game, ...) vs.infantry = game return vs_wrap(game, ...) end)
      wrap("vehicleVsVehicle", function(game, ...) vs.vehicle = game return vs_wrap(game, ...) end)
    end
  end
end
