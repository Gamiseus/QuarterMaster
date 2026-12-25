-- QuarterMaster: orders one after another (QM.AI.plan, patrol, follow), and what those who have
-- them do on meeting the enemy, hearing him or losing heart. Built on QM.AI's single orders
-- (ai_runtime.lua). Nothing runs until something has a plan.
--   QM.AI.plan(who, steps[, opts])     who (a soldier or a vehicle) does the steps in turn:
--                                      { move = { x, y }, force }, { hold = seconds },
--                                      { face = degrees }, { pose = name, seconds },
--                                      { event = name } (sends ai_step(who, name)),
--                                      { fire = "hold" | "return" | "free" }
--   QM.AI.patrol(who, points[, opts])  from spot to spot; who may be a list: the first leads and
--                                      the rest follow him in a loose shape
--   QM.AI.follow(who, leader[, opts])  goes where the leader goes, dx, dy from him; turns = true:
--                                      dx ahead of him and dy to his right, whichever way he
--                                      goes. who may be a list
--   QM.AI.fire(who, how)               who: a soldier, a list of them, or { side, unit, class } for
--                                      everyone like that, now and later in this battle. how:
--                                      "hold" (nobody shoots, throws or launches on his own),
--                                      "return" (until he or one of his side near by is shot at or
--                                      hurt, then 10 s from the last time), "free" (as the game's)
--   QM.AI.fire_of(who)                 what holds for him
--   QM.AI.shoot(who[, enemy])          one shot each now, whatever he was told; returns how many
--   QM.AI.noise(x, y, side[, reach])   a noise side made: the other side's who listen (hear)
--                                      go and look. Shots and explosions are noises of their own
--   QM.AI.mood(who)                    calm, searching, fighting, falling_back; nil: no plan
--   QM.AI.plan_of(who)                 the plan's table; QM.AI.stop(who) ends it
--   opts: loop "round" or "back" (nil: once), pause (s at each spot of a patrol), contact:
--     "engage" (the game's own AI has him while there is an enemy, the default), "hold" (he
--     stands and fights), "fall_back" (he makes room first), "ignore"; calm (s without an enemy
--     before he goes on, 6); hear (pixels, or true for 700); retreat (health in 100 below which
--     he goes back to where he started, and stays), morale (the same, by his morale), sight (as
--     QM.AI.sight's), fire (as QM.AI.fire's, while the plan lasts), track (pixels, or true for 60: he follows the enemy's prints he comes on)
--   QM.AI.sight(who, how)              what a soldier, a list of them or { side, unit, class }
--                                      sees: { angle, near, alert, hear }, an angle, true, or
--                                      false for the game's own all-round sight
--   QM.AI.sees(who, target), sight_of(who)    who: a soldier or a vehicle; target: either, or { x, y }
--   QM.AI.tracks(filter, how)          those soldiers leave prints: { every, life, image, size }
--                                      or false; QM.AI.tracks_at(x, y, reach, side) reads them
-- Events: ai_mood(who, mood, was), ai_plan_done(who), ai_step(who, name).
-- A plan is plain values on the soldier (qmPlan), so the battle's save keeps it, and Mazocore's
-- moving world moves its spots with him.
do
  local A = _G.QM and _G.QM.AI
  if A and not A.plan then
    local RATE = 4 -- looks a second at each who has a plan
    local NEAR = 14
    local clock, noises, watching = 0, {}, false
    local due = setmetatable({}, { __mode = "k" })
    -- Sight cones and prints: nothing of either runs until one is asked for.
    local cones, printers, seeing = {}, {}, false
    local alert, hurt, stood = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
    local PRINTS = 1200 -- kept at most, over all soldiers
    A.CONTACT = { engage = true, hold = true, fall_back = true, ignore = true }

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("AI", tostring(msg)) else print("[QM][AI] " .. tostring(msg)) end end
    local function num(v) return type(v) == "number" and v == v and v or nil end
    local function lists()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return {}, {} end
      return type(p.deployedTroops) == "table" and p.deployedTroops or {}, type(p.deployedVehicles) == "table" and p.deployedVehicles or {}
    end
    local function alive(d) return type(d) == "table" and d.dead ~= 1 and (num(d.health) or 0) > 0 end
    local function emit(...) local E = _G.QM.Events if E and E.emit then E.emit(...) end end
    local function random(n) return type(rawget(_G, "randNbr")) == "function" and randNbr(n) or math.random(n) end
    local function far(d, x, y) return math.sqrt((d.x - x) ^ 2 + (d.y - y) ^ 2) end

    -- Steps as kept: plain values, with a spot's x and y by those names.
    local function step_of(s)
      if type(s) ~= "table" then return nil end
      if type(s.move) == "table" then
        local x, y = num(s.move[1] or s.move.x), num(s.move[2] or s.move.y)
        return x and y and { does = "move", x = x, y = y, force = s.force == true } or nil
      elseif num(s.hold) then return { does = "hold", seconds = s.hold }
      elseif num(s.face) then return { does = "face", degrees = s.face }
      elseif type(s.pose) == "string" then
        if A.STATES[s.pose] == nil then return nil end
        return { does = "pose", pose = s.pose, seconds = num(s.seconds) or num(s[1]) or 3 }
      elseif type(s.event) == "string" then return { does = "event", name = s.event }
      elseif A.FIRE[s.fire] then return { does = "fire", how = s.fire } end
      return nil
    end

    local function start(who, steps, o)
      o = type(o) == "table" and o or {}
      local contact = o.contact or "engage"
      if not A.CONTACT[contact] then
        warn("contact is engage, hold, fall_back or ignore, not " .. tostring(contact))
        contact = "engage"
      end
      A.clear(who)
      who.qmPlan = {
        steps = steps, at = 1, dir = 1, loop = (o.loop == "round" or o.loop == "back") and o.loop or (o.loop == true and "round" or nil),
        contact = contact, calm = num(o.calm) or 6, hear = o.hear == true and 700 or num(o.hear), retreat = num(o.retreat), morale = num(o.morale),
        track = o.track == true and 60 or num(o.track), fire = A.FIRE[o.fire] and o.fire or nil,
        mood = "calm", home = { x = who.x, y = who.y },
      }
      if o.fire ~= nil and not A.FIRE[o.fire] then warn("fire is hold, return or free, not " .. tostring(o.fire)) end
      if o.sight ~= nil then A.sight(who, o.sight) end
      A.watch_plans()
      if who.qmPlan.fire then A.watch_fire(who.qmPlan.fire) end
      return who.qmPlan
    end

    function A.plan(who, steps, opts)
      if type(who) ~= "table" or type(steps) ~= "table" then return false end
      local kept = {}
      for i, s in ipairs(steps) do
        local k = step_of(s)
        if k then kept[#kept + 1] = k else warn("plan: step " .. i .. " is none of move, hold, face, pose, event and fire") end
      end
      if #kept == 0 then return false end
      start(who, kept, opts)
      return true
    end

    -- A loose shape behind the leader: two files, 40 px apart.
    local function place(n) return -30 - 26 * math.floor((n - 1) / 2) - random(10), (n % 2 == 1 and -1 or 1) * (18 + random(12)) end

    function A.follow(who, leader, opts)
      if type(who) == "table" and who.x == nil and who[1] ~= nil then
        local all = true
        for _, d in ipairs(who) do if d ~= leader then all = A.follow(d, leader, opts) and all end end
        return all
      end
      if type(who) ~= "table" or type(leader) ~= "table" or who == leader or leader.id == nil then return false end
      local o = type(opts) == "table" and opts or {}
      local dx, dy = num(o.dx), num(o.dy)
      if not dx or not dy then
        local n = 1
        for _, d in ipairs((lists())) do if type(d.qmPlan) == "table" and d.qmPlan.lead == leader.id then n = n + 1 end end
        local px, py = place(n)
        dx, dy = dx or px, dy or py
      end
      local lp = leader.qmPlan
      if type(lp) == "table" then
        -- His own way of meeting the enemy unless one is given here.
        o = { contact = o.contact or lp.contact, calm = o.calm or lp.calm, hear = o.hear or lp.hear, retreat = o.retreat or lp.retreat, morale = o.morale or lp.morale, fire = o.fire or lp.fire, turns = o.turns }
      end
      local p = start(who, {}, o)
      if o.sight == nil and leader.qmSight then A.sight(who, leader.qmSight) end
      p.lead, p.dx, p.dy, p.turns = leader.id, dx, dy, o.turns == true or nil
      return true
    end

    function A.patrol(who, points, opts)
      if type(who) ~= "table" or type(points) ~= "table" then return false end
      local o = type(opts) == "table" and opts or {}
      local group = who.x == nil and who or { who }
      local steps = {}
      for _, q in ipairs(points) do
        local s = step_of({ move = q })
        if s then
          steps[#steps + 1] = s
          if (num(o.pause) or 0) > 0 then steps[#steps + 1] = { does = "hold", seconds = o.pause } end
        end
      end
      if #steps == 0 or not alive(group[1]) then return false end
      local how = {}
      for k, v in pairs(o) do how[k] = v end
      if how.loop == nil then how.loop = "round" end
      start(group[1], steps, how)
      for i = 2, #group do
        local q = A.plan_of(group[i])
        if q and q.form == group[1].id then
          for _, k in ipairs({ "contact", "calm", "hear", "retreat", "morale", "fire" }) do q[k] = group[1].qmPlan[k] end
        elseif alive(group[i]) then A.follow(group[i], group[1], nil) end
      end
      return true
    end

    function A.plan_of(who) return type(who) == "table" and type(who.qmPlan) == "table" and who.qmPlan or nil end
    function A.mood(who) local p = A.plan_of(who) return p and p.mood or nil end
    function A.stop(who)
      if not A.plan_of(who) then return false end
      who.qmPlan = nil
      A.clear(who)
      return true
    end

    -- Holding fire --------------------------------------------------------------------------------
    A.FIRE = { hold = true, free = true, ["return"] = true }
    local returning, ordering = false, false
    local RETURN, NEAR_BY = 10, 200
    local roused, health_seen = setmetatable({}, { __mode = "k" }), setmetatable({}, { __mode = "k" })
    local rule_picks = setmetatable({}, { __mode = "k" })
    -- The filters told to hold, in the order they were told: kept in the save, over with the battle.
    local function fire_rules(make)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return {} end
      if make and type(p.qmFireRules) ~= "table" then p.qmFireRules = {} end
      return type(p.qmFireRules) == "table" and p.qmFireRules or {}
    end
    local function rule_means(r, d)
      local picks = rule_picks[r]
      if not picks then
        picks = A.filter({ side = r.side, unit = r.unit, class = r.class }) or function() return false end
        rule_picks[r] = picks
      end
      return picks(d)
    end

    function A.fire(who, how)
      if not A.FIRE[how] then warn("fire is hold, return or free, not " .. tostring(how)) return false end
      if type(who) ~= "table" then return false end
      if who.x ~= nil then
        if A.is_vehicle(who) then warn("fire is for soldiers; a vehicle's gun is QM.Vehicles'") return false end
        who.qmFireOrder = how
        -- What he is winding up to throw or launch stays with him.
        if how ~= "free" and (who.state == "fragThrow1" or who.state == "bazooka1" or who.state == "flare1" or who.state == "mortar1") then
          who.state, who.stateTimer = "idle", 0.1
        end
      elseif who[1] ~= nil then
        for _, d in ipairs(who) do A.fire(d, how) end
      else
        if not A.filter(who) then return false end
        local rules, key = fire_rules(true), nil
        local function words(v) return type(v) == "table" and table.concat(v, "/") or tostring(v) end
        key = words(who.side) .. "," .. words(who.unit) .. "," .. words(who.class)
        for i = #rules, 1, -1 do if rules[i].key == key then table.remove(rules, i) end end
        local r = { key = key, side = who.side, unit = who.unit, class = who.class, how = how }
        if how ~= "free" or #rules > 0 then rules[#rules + 1] = r end
        -- A word to everyone is newer than one he had for himself.
        for _, d in ipairs((lists())) do if rule_means(r, d) then d.qmFireOrder = nil end end
      end
      A.watch_plans()
      A.watch_fire(how)
      return true
    end
    function A.fire_of(d)
      if type(d) ~= "table" then return "free" end
      if d.qmFireOrder then return d.qmFireOrder end
      if type(d.qmPlan) == "table" and d.qmPlan.fire then return d.qmPlan.fire end
      local rules = fire_rules()
      for i = #rules, 1, -1 do if rule_means(rules[i], d) then return rules[i].how end end
      return "free"
    end
    -- He, or somebody near him on his side, was shot at: those told to return it do.
    local function rouse(d)
      if (roused[d] or -1) > clock + RETURN - 1 then return end
      for _, o in ipairs((lists())) do
        if o.faction == d.faction and num(o.x) and (o.x - d.x) ^ 2 + (o.y - d.y) ^ 2 <= NEAR_BY * NEAR_BY then roused[o] = clock + RETURN end
      end
    end
    local function holds_fire(d)
      if not ordering or type(d) ~= "table" then return false end
      local W = _G.QM.Weapons
      if W and W.ordered == d then return false end
      local how = A.fire_of(d)
      return how == "hold" or how == "return" and (roused[d] or -1) <= clock
    end
    -- He would have fired: he looks that way and goes on with what he was at.
    local function lower(d)
      d.aim, d.targetPointer, d.vehicleTarget, d.temporaryStop = 0, 0, 0, 0
      if d.state == "aim" or d.state == "fire" then d.state = "idle" end
      if (num(d.actionTimer) or 0) < 0.5 then d.actionTimer = 0.5 + random(50) / 100 end
    end
    function A.shoot(who, enemy)
      local W = _G.QM.Weapons
      return W and W.volley({ who = who, at = enemy }) or 0
    end

    function A.noise(x, y, side, reach)
      if not num(x) or not num(y) then return end
      -- One a second from about the same place is enough: a machine gun is one noise.
      for i = #noises, 1, -1 do
        local n = noises[i]
        if clock - n.at > 3 then table.remove(noises, i)
        elseif n.side == side and clock - n.at < 1 and math.abs(n.x - x) < 80 and math.abs(n.y - y) < 80 then return end
      end
      noises[#noises + 1] = { x = x, y = y, side = side, reach = num(reach) or math.huge, at = clock }
    end

    -- Sight --------------------------------------------------------------------------------------
    local function cone(how)
      if how == true then how = {} elseif num(how) then how = { angle = how } end
      if type(how) ~= "table" then return nil end
      return { angle = math.max(10, math.min(360, num(how.angle) or 110)), near = math.max(0, num(how.near) or 60),
        alert = math.max(0, num(how.alert) or 8), hear = how.hear == false and 0 or num(how.hear) or 500 }
    end
    function A.sight(who, how)
      if type(who) ~= "table" then return false end
      local c = cone(how)
      if not c and how ~= false then warn("sight takes true, false, an angle or { angle, near, alert, hear }") return false end
      if who.x == nil and who[1] == nil then
        local picks = A.filter(who)
        if not picks then return false end
        cones[#cones + 1] = { picks = picks, cone = c or false }
      else
        -- Plain values on the soldier, so the battle's save keeps them.
        for _, d in ipairs(who.x == nil and who or { who }) do d.qmSight = c or { angle = 360, near = 0, alert = 0, hear = 0 } end
      end
      seeing = true
      A.watch_plans()
      return true
    end
    local function cone_of(d)
      if type(d.qmSight) == "table" then return d.qmSight end
      -- The last one that means him counts.
      for i = #cones, 1, -1 do if cones[i].picks(d) then return cones[i].cone or nil end end
    end
    -- The way a soldier faces, as an angle on the map (0: to the right, a quarter turn: down).
    local function facing(d) return (num(d.rotation) or 0) + math.pi / 2 end
    local function in_cone(d, c, x, y)
      if c.angle >= 360 or (alert[d] or -1) > clock then return true end
      local dx, dy = x - d.x, y - d.y
      if dx * dx + dy * dy <= c.near * c.near then return true end
      local off = (math.atan2 or math.atan)(dy, dx) - facing(d)
      off = math.abs((off + math.pi) % (2 * math.pi) - math.pi)
      return off <= math.rad(c.angle) / 2
    end
    -- A soldier (never a vehicle) looking for somebody of the other side.
    local function hidden_from(a, b)
      if type(a) ~= "table" or type(b) ~= "table" or a.faction == b.faction or A.is_vehicle(a) or not (num(a.x) and num(b.x)) then return false end
      local c = cone_of(a)
      return c ~= nil and not in_cone(a, c, b.x, b.y)
    end
    function A.sees(who, target)
      if type(who) ~= "table" or type(target) ~= "table" then return false end
      -- A spot: nobody on a rock, which the game sees over the rocks before him.
      if target.faction == nil then target = { x = num(target.x) or num(target[1]), y = num(target.y) or num(target[2]), onRock = 0 } end
      if not num(target.x) or not num(target.y) or hidden_from(who, target) then return false end
      -- As the game does: to a vehicle, no hull is in the way, its own the least.
      local look = rawget(_G, A.is_vehicle(target) and "los3" or "los2")
      return type(look) ~= "function" or look(who, target) == true
    end
    function A.sight_of(who)
      local c = type(who) == "table" and cone_of(who)
      -- As false leaves it: the game's own all-round sight.
      if not c or c.angle >= 360 and c.near == 0 and c.alert == 0 and c.hear == 0 then return nil end
      return { angle = c.angle, near = c.near, alert = c.alert, hear = c.hear, facing = facing(who), alerted = (alert[who] or -1) > clock }
    end
    -- One who fights, was just hurt or hears a shot near by looks all round for a while.
    local function look_about(d, c)
      local health = num(d.health) or 0
      local roused = hurt[d] and health < hurt[d] or (num(d.targetPointer) or 0) ~= 0
      hurt[d] = health
      if not roused and c.hear > 0 then
        for _, n in ipairs(noises) do
          if n.side ~= d.faction and clock - n.at < 0.6 and far(d, n.x, n.y) < math.min(c.hear, n.reach) then roused = true break end
        end
      end
      if roused then alert[d] = clock + c.alert end
    end

    -- Prints -------------------------------------------------------------------------------------
    local function prints(make)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return {} end
      if type(p.qmTracks) ~= "table" and make then p.qmTracks = {} end
      return type(p.qmTracks) == "table" and p.qmTracks or {}
    end
    function A.tracks(filter, how)
      local picks = A.filter(filter)
      if not picks then return false end
      local o = type(how) == "table" and how or {}
      if o.image ~= nil then
        local C = _G.QM.Decals
        if type(o.image) ~= "string" or not (C and C.register) then warn("tracks: image is an image's name") return false end
        C.register("qm_track:" .. o.image, { image = o.image })
      end
      printers[#printers + 1] = { picks = picks, off = how == false, every = math.max(15, num(o.every) or 40), life = math.max(1, num(o.life) or 90), image = o.image, size = num(o.size) }
      A.watch_plans()
      return true
    end
    function A.tracks_at(x, y, reach, side)
      local out = {}
      for _, t in ipairs(prints()) do
        if (side == nil or t.side == side) and (t.x - x) ^ 2 + (t.y - y) ^ 2 <= reach * reach then out[#out + 1] = t end
      end
      table.sort(out, function(a, b) return a.n > b.n end)
      return out
    end
    local function leave_print(d)
      local how
      for i = #printers, 1, -1 do if printers[i].picks(d) then how = printers[i] break end end
      if not how or how.off or not (num(d.x) and num(d.y)) or d.x < 0 then return end
      local last = stood[d]
      if not last then stood[d] = { d.x, d.y } return end
      if (d.x - last[1]) ^ 2 + (d.y - last[2]) ^ 2 < how.every * how.every then return end
      last[1], last[2] = d.x, d.y
      local l, p = prints(true), rawget(_G, "player")
      p.qmTrackNo = (num(p.qmTrackNo) or 0) + 1
      l[#l + 1] = { x = d.x, y = d.y, who = d.id, side = d.faction, n = p.qmTrackNo, left = how.life }
      if #l > PRINTS then table.remove(l, 1) end
      if how.image then _G.QM.Decals.add("qm_track:" .. how.image, d.x, d.y, d.rotation, how.size, { qmTrack = how.life }) end
    end
    -- Once a second: the old ones go. The pictures leave the list as the game's own decals do, so a
    -- mod that bakes the layer redraws only that part.
    local function fade(list, key, by)
      local kept = 0
      for i = 1, #list do
        local t = list[i]
        if t[key] then t[key] = t[key] - by end
        if not t[key] or t[key] > 0 then
          kept = kept + 1
          list[kept] = t
        end
      end
      for i = #list, kept + 1, -1 do list[i] = nil end
    end
    local swept = 0
    local function sweep()
      if clock - swept < 1 then return end
      local by = clock - swept
      swept = clock
      fade(prints(), "left", by)
      local C = _G.QM.Decals
      if C and C.list then fade(C.list(), "qmTrack", by) end
    end
    -- The freshest print of the other side's within reach that he hasn't lost already; and the one
    -- after it, made by the same man.
    local function trail(who, p)
      local best
      for _, t in ipairs(prints()) do
        if t.side ~= who.faction and t.n > (p.lost or 0) and (not best or t.n > best.n) and far(who, t.x, t.y) <= p.track then best = t end
      end
      return best
    end
    local function onward(at)
      local best
      for _, t in ipairs(prints()) do if t.who == at.who and t.n > at.n and (not best or t.n < best.n) then best = t end end
      return best
    end

    local function feel(who, p, mood)
      if p.mood == mood then return end
      local was = p.mood
      p.mood = mood
      emit("ai_mood", who, mood, was)
    end

    local function fighting(who)
      return (num(who.targetPointer) or 0) ~= 0 or (type(who.targetPointer) == "string" and who.targetPointer ~= "")
    end

    -- What he goes on with, once calm.
    local function next_step(who, p)
      p.going = nil
      local n = #p.steps
      if p.loop == "back" and n > 1 then
        local at = p.at + p.dir
        if at < 1 or at > n then p.dir = -p.dir at = p.at + p.dir end
        p.at = at
      elseif p.at < n then p.at = p.at + 1
      elseif p.loop then p.at = 1
      else
        who.qmPlan = nil
        A.clear(who)
        emit("ai_plan_done", who)
      end
    end

    local function run_step(who, p, dt)
      local s = p.steps[p.at]
      if not s then return next_step(who, p) end
      local reach = A.is_vehicle(who) and 26 or NEAR
      if s.does == "move" then
        local left = far(who, s.x, s.y)
        if left < reach then return next_step(who, p) end
        local o = A.order(who)
        if p.going ~= p.at or not (o and o.move) then
          A.move(who, s.x, s.y, s.force)
          p.going, p.left, p.stuck = p.at, left, 0
        else
          -- No nearer for a while: the spot can't be reached; on to the next.
          p.stuck = (p.stuck or 0) + dt
          if left < (p.left or left) - 12 then p.left, p.stuck = left, 0 end
          if p.stuck > 12 then
            A.clear(who)
            return next_step(who, p)
          end
        end
        return
      end
      if s.does == "fire" then
        A.fire(who, s.how)
        return next_step(who, p)
      end
      if s.does == "event" then
        emit("ai_step", who, s.name)
        return who.qmPlan == p and next_step(who, p)
      end
      if p.going ~= p.at then
        p.going, p.wait = p.at, s.seconds or 0.5
        if s.does == "pose" and not A.is_vehicle(who) then A.state(who, s.pose, s.seconds) else A.hold(who, p.wait) end
      end
      if s.does == "face" then who.rotation = math.rad(s.degrees) end
      p.wait = (p.wait or 0) - dt
      if p.wait <= 0 then next_step(who, p) end
    end

    local function leader_of(p)
      for _, l in ipairs({ lists() }) do
        for _, d in ipairs(l) do if d.id == p.lead then return alive(d) and d or nil end end
      end
    end

    -- Behind the leader, to one side; at his pace he only sets off once he has fallen back a bit.
    local function keep_up(who, p)
      local lead = leader_of(p)
      if not lead then
        -- The first of those who followed him takes over his way.
        p.lead = nil
        if #p.steps == 0 then
          who.qmPlan = nil
          A.clear(who)
        end
        for _, l in ipairs({ lists() }) do
          for _, d in ipairs(l) do
            local q = A.plan_of(d)
            if q and d ~= who and q.was_lead == p.was_lead and q.lead == p.was_lead then q.lead, q.was_lead = who.id, who.id end
          end
        end
        return
      end
      p.was_lead = p.lead
      local lp = A.plan_of(lead)
      if lp and not lp.lead then p.steps, p.at, p.dir, p.loop, p.going = lp.steps, lp.at, lp.dir, lp.loop, nil end
      local x, y
      if p.turns then
        local dx, dy = (num(lead.targetx) or lead.x) - lead.x, (num(lead.targety) or lead.y) - lead.y
        if dx * dx + dy * dy > 24 * 24 then p.way = (math.atan2 or math.atan)(dy, dx) end
        local way = p.way or facing(lead)
        local c, s = math.cos(way), math.sin(way)
        x, y = lead.x + p.dx * c - p.dy * s, lead.y + p.dx * s + p.dy * c
      else
        local heading = (num(lead.targetx) or lead.x) < lead.x - 5 and -1 or 1
        x, y = lead.x + p.dx * heading, lead.y + p.dy
      end
      local M = _G.QM.Maps
      y = math.max(16, math.min((M and M.size and M.size().height or 720) - 16, y))
      local left = far(who, x, y)
      if left > 45 then A.move(who, x, y, false)
      elseif left < NEAR and (num(lead.moving) or 0) == 0 then
        local o = A.order(who)
        if not (o and o.hold) then A.hold(who, 2) end
      end
    end

    local function heard(who, p)
      local best
      for _, n in ipairs(noises) do
        if n.side ~= who.faction and n.at > (p.heard or -1) and clock - n.at < 3 then
          local d = far(who, n.x, n.y)
          if d < math.min(p.hear, n.reach) and (not best or d < best.d) then best = { n = n, d = d } end
        end
      end
      return best and best.n
    end

    local function turn(who, p, dt)
      if p.mood == "falling_back" and p.fled then
        local o = A.order(who)
        if far(who, p.home.x, p.home.y) < 30 then
          if not (o and o.hold) then A.hold(who) end
        elseif not (o and o.move) then A.move(who, p.home.x, p.home.y, true) end
        return
      end
      local full = num(who.maxHealth) or 100
      if p.retreat and full > 0 and 100 * (num(who.health) or 0) / full < p.retreat
        or p.morale and num(who.morale) and who.morale < p.morale then
        A.clear(who)
        p.fled = true
        feel(who, p, "falling_back")
        return
      end
      if p.contact ~= "ignore" and fighting(who) then
        p.quiet, p.trail, p.on = 0, nil, nil
        if p.mood == "fighting" or p.mood == "falling_back" then return end
        A.clear(who)
        p.going = nil
        if p.contact == "hold" then A.hold(who)
        elseif p.contact == "fall_back" then
          A.move(who, who.x + (who.faction == "axis" and 260 or -260), who.y, true)
          feel(who, p, "falling_back")
          return
        end
        feel(who, p, "fighting")
        return
      end
      if p.mood == "fighting" or p.mood == "falling_back" then
        p.quiet = (p.quiet or 0) + dt
        if p.quiet < p.calm then return end
        A.clear(who)
        feel(who, p, "calm")
      end
      if p.hear and p.mood ~= "searching" then
        local n = heard(who, p)
        if n then
          p.heard, p.look = clock, 4
          p.spot = { x = n.x + random(80) - 40, y = n.y + random(80) - 40 }
          p.going, p.trail, p.on = nil, nil, nil
          feel(who, p, "searching")
          A.move(who, p.spot.x, p.spot.y)
          return
        end
      end
      if p.track and p.mood == "calm" and not p.lead then
        local t = trail(who, p)
        if t then
          p.trail, p.going = { who = t.who, n = t.n, x = t.x, y = t.y }, nil
          feel(who, p, "searching")
        end
      end
      if p.mood == "searching" and p.trail then
        local t = p.trail
        if far(who, t.x, t.y) < 34 then t = onward(t) end
        if t then
          if t ~= p.trail or not (A.order(who) or {}).move then A.move(who, t.x, t.y) end
          p.trail = { who = t.who, n = t.n, x = t.x, y = t.y }
          p.searched = t.n == p.on and (p.searched or 0) + dt or 0
          p.on = t.n
          -- A print he can't get to ends it as the last one does.
          if p.searched < 12 then return end
        end
        p.lost, p.trail, p.on, p.look, p.searched = num(rawget(_G, "player").qmTrackNo) or 0, nil, nil, 4, nil
        A.clear(who)
      end
      if p.mood == "searching" then
        local o = A.order(who)
        p.searched = (p.searched or 0) + dt
        if (o and o.move) and p.searched < 40 then return end
        if not (o and o.hold) then A.hold(who, p.look or 4) end
        p.look = (p.look or 4) - dt
        if p.look > 0 then return end
        p.searched, p.spot, p.heard = nil, nil, clock
        A.clear(who)
        feel(who, p, "calm")
      end
      if p.lead then
        -- One in a formation is steered with it.
        local F = p.form and _G.QM.Formations
        if F and F.member[who] then return end
        return keep_up(who, p)
      end
      run_step(who, p, dt)
    end

    local looked = setmetatable({}, { __mode = "k" })
    local function tick(dt)
      clock = clock + dt
      if #printers > 0 then sweep() end
      for _, l in ipairs({ lists() }) do
        for i = 1, #l do
          local who = l[i]
          local p = type(who) == "table" and who.qmPlan
          if (seeing or returning or #printers > 0) and type(who) == "table" and alive(who) and not A.is_vehicle(who) then
            local at = looked[who] or clock + (i % 8) / 8 / RATE
            if clock >= at then
              at = clock + 1 / RATE
              if #printers > 0 then leave_print(who) end
              local c = seeing and cone_of(who)
              if c then look_about(who, c) end
              if returning then
                local h = num(who.health) or 0
                if health_seen[who] and h < health_seen[who] then rouse(who) end
                health_seen[who] = h
              end
            end
            looked[who] = at
          end
          if type(p) == "table" then
            if not alive(who) then who.qmPlan = nil
            else
              local at = due[who]
              if not at then at = clock + (i % 8) / 8 / RATE due[who] = at end
              if clock >= at then
                due[who] = clock + 1 / RATE
                local ok, err = pcall(turn, who, p, 1 / RATE)
                if not ok then
                  warn("a plan failed and ends: " .. tostring(err))
                  who.qmPlan = nil
                end
              end
            end
          end
        end
      end
    end

    -- Shots and explosions, for those who listen.
    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(rawget(_G, name)) ~= "function" then return end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end
    function A.watch_plans()
      if watching or type(rawget(_G, "infantryUpdate")) ~= "function" then return end
      watching = true
      A.install()
      wrap("infantryUpdate", function(game) return function(dt, ...)
        local r = { game(dt, ...) }
        tick(num(dt) or 0)
        return (table.unpack or unpack)(r)
      end end)
      -- weaponFiring2: the same at a vehicle.
      for _, name in ipairs({ "weaponFiring", "weaponFiring2" }) do wrap(name, function(game) return function(i, ...)
        local s = (lists())[i]
        if type(s) == "table" and num(s.x) then
          local kind = type(s.weapon) == "table" and s.weapon.tag
          local W = _G.QM.Weapons
          local b = W and W.get and kind and W.get(kind) or {}
          A.noise(s.x, s.y, s.faction, num(b.noise) or b.suppressed and 150 or nil)
        end
        return game(i, ...)
      end end) end
      for _, name in ipairs({ "los2", "los3" }) do
        wrap(name, function(game) return function(a, b, ...)
          if seeing and hidden_from(a, b) then return false end
          return game(a, b, ...)
        end end)
      end
      wrap("mapReset", function(game) return function(...)
        local p = rawget(_G, "player")
        if type(p) == "table" then p.qmTracks = nil end
        return game(...)
      end end)
      wrap("createExplosion", function(game) return function(tag, x, y, ...)
        -- Whoever set it off, both sides look.
        A.noise(num(x), num(y), "none")
        return game(tag, x, y, ...)
      end end)
    end

    -- Where the game's soldiers decide to fire, throw or launch. What the player clicks goes
    -- another way, and so does hand to hand.
    local watching_fire = false
    function A.watch_fire(how)
      ordering = true
      if how == "return" then returning = true end
      if watching_fire or type(rawget(_G, "weaponFiring")) ~= "function" then return end
      watching_fire = true
      for _, name in ipairs({ "combatDecision", "infantryVsVehicle", "palisadeDetect" }) do
        wrap(name, function(game) return function(d, ...)
          if holds_fire(d) then
            if name ~= "palisadeDetect" then lower(d) end
            return
          end
          return game(d, ...)
        end end)
      end
      for _, name in ipairs({ "weaponFiring", "weaponFiring2" }) do
        wrap(name, function(game) return function(i, ...)
          local d = (lists())[i]
          if holds_fire(d) then return lower(d) end
          if returning and type(d) == "table" and name == "weaponFiring" then
            for _, t in ipairs((lists())) do if t.id == d.targetPointer then rouse(t) break end end
          end
          return game(i, ...)
        end end)
      end
      -- A flamethrower starts in the game's own turn.
      wrap("soldierAI", function(game) return function(d, ...)
        local was = type(d) == "table" and num(d.flaming)
        local r = { game(d, ...) }
        if was and (num(d.flaming) or 0) > was and holds_fire(d) then d.flaming = was lower(d) end
        return (table.unpack or unpack)(r)
      end end)
      for _, name in ipairs({ "soldierHit2", "soldierMissed2" }) do
        wrap(name, function(game) return function(v, t, ...)
          local d = (lists())[t]
          if returning and type(d) == "table" then rouse(d) end
          return game(v, t, ...)
        end end)
      end
      wrap("mapReset", function(game) return function(...)
        local p = rawget(_G, "player")
        if type(p) == "table" then
          p.qmFireRules = nil
          for _, d in ipairs((lists())) do d.qmFireOrder = nil end
        end
        return game(...)
      end end)
    end

    -- Those a loaded battle has go on.
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("world_moved", function(by) for _, t in ipairs(prints()) do t.x = t.x - by end end, "qm:orders")
      E.on("battle_start", function()
        noises = {}
        if seeing or #printers > 0 then A.watch_plans() end
        for _, rule in ipairs(fire_rules()) do
          A.watch_plans()
          A.watch_fire(rule.how)
        end
        for _, l in ipairs({ lists() }) do
          for _, d in ipairs(l) do
            if type(d) == "table" and type(d.qmPlan) == "table" then
              d.qmPlan.going = nil
              A.watch_plans()
            end
            local how = type(d) == "table" and (d.qmFireOrder or type(d.qmPlan) == "table" and d.qmPlan.fire)
            if how then
              A.watch_plans()
              A.watch_fire(how)
            end
            if type(d) == "table" and type(d.qmSight) == "table" then
              seeing = true
              A.watch_plans()
            end
          end
        end
      end, "qm:orders")
    end
  end
end
