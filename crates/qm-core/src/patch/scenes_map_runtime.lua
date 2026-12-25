-- QuarterMaster: scenes on a map (QM.Scenes, a scene with map or floor)
-- The game runs its battle on such a scene's map without being in one: no waves, no win or loss, no
-- TP, no bar, no experience. The map has a profile of its own, as the game's Mazocore has, and
-- the career waits in QM.Scenes.home, so nothing of it is touched or saved over.
--   QM.Scenes.you(), person(id), people()   { id, def, s = the soldier }
--   QM.Scenes.add_person(t), remove_person(id)
--   QM.Scenes.walk(who, x, y), put(place)   walks there, round the scene's walls; stands there at once
--   QM.Scenes.fight(t), calm()              the scene turns into a fight, and back
do
  local S = _G.QM and _G.QM.Scenes
  if S and not S.Map then
    local M = {}
    S.Map = M
    local warn, num, call = S.warn, S.num, S.call
    local min, max, abs, sqrt, floor = math.min, math.max, math.abs, math.sqrt, math.floor
    local WIDE, HIGH = 1280, 720
    local function G(name) return rawget(_G, name) end
    local function ai() return _G.QM.AI end
    local function far(a, x, y) return sqrt((a.x - x) ^ 2 + (a.y - y) ^ 2) end
    local function alive(s) return s.dead ~= 1 and (num(s.health) or 0) > 10 end

    -- What each thing a person does looks like: the game's poses, the first he has a picture of.
    M.DOES = { stand = { "idle" }, sit = { "pinCover", "idle" }, lie = { "dead" }, work = { "analyze", "call", "idle" },
      walk = { "idle" }, talk = { "idle" } }

    -- ---- the way round walls ----------------------------------------------------------------
    local CELL, CLEAR = 20, 10
    local function boxes(scene)
      local out = {}
      for _, b in ipairs(type(scene.def.walls) == "table" and scene.def.walls or {}) do out[#out + 1] = b end
      -- A gate is in the way until what it needs is there.
      for _, s in ipairs(S.spots(scene)) do if s.def.blocks and s.shown and s.locked then out[#out + 1] = S.bounds(s) end end
      return out
    end
    local function solid(list, x, y)
      for _, b in ipairs(list) do
        if x > b[1] - CLEAR and x < b[3] + CLEAR and y > b[2] - CLEAR and y < b[4] + CLEAR then return true end
      end
      local O = _G.QM.Obstacles
      return O ~= nil and O.at ~= nil and #O.at(x, y) > 0
    end
    local function clear_line(list, x0, y0, x1, y1)
      local n = math.ceil(sqrt((x1 - x0) ^ 2 + (y1 - y0) ^ 2) / 8)
      for i = 1, n do if solid(list, x0 + (x1 - x0) * i / n, y0 + (y1 - y0) * i / n) then return false end end
      return true
    end
    --- The corners from one spot to another, { { x, y }, ... }; the last is as near as he can get.
    function M.path(scene, x0, y0, x1, y1)
      local list, w, h = boxes(scene), M.size(scene)
      x1, y1 = max(12, min(w - 12, x1)), max(12, min(h - 12, y1))
      if clear_line(list, x0, y0, x1, y1) then return { { x1, y1 } } end
      -- The game's maps are small in cells of 20 pixels: from the start outwards, a ring at a time.
      local cols, rows = math.ceil(w / CELL), math.ceil(h / CELL)
      local function cell(x, y) return max(0, min(rows - 1, floor(y / CELL))) * cols + max(0, min(cols - 1, floor(x / CELL))) end
      local function mid(c) return (c % cols + 0.5) * CELL, (floor(c / cols) + 0.5) * CELL end
      local first, goal = cell(x0, y0), cell(x1, y1)
      local came, queue, at, blocked = { [first] = first }, { first }, 1, {}
      local best, near = first, math.huge
      local function free(c)
        if blocked[c] == nil then blocked[c] = solid(list, mid(c)) end
        return not blocked[c]
      end
      while queue[at] do
        local c = queue[at]
        at = at + 1
        local cx, cy = mid(c)
        local d = (cx - x1) ^ 2 + (cy - y1) ^ 2
        if d < near then best, near = c, d end
        if c == goal then
          best = goal
          break
        end
        local col, row = c % cols, floor(c / cols)
        for _, n in ipairs({ { 1, 0 }, { -1, 0 }, { 0, 1 }, { 0, -1 }, { 1, 1 }, { 1, -1 }, { -1, 1 }, { -1, -1 } }) do
          local nc, nr = col + n[1], row + n[2]
          local to = nr * cols + nc
          if nc >= 0 and nc < cols and nr >= 0 and nr < rows and came[to] == nil and free(to)
            and (n[1] == 0 or n[2] == 0 or free(row * cols + nc) and free(nr * cols + col)) then
            came[to] = c
            queue[#queue + 1] = to
          end
        end
      end
      local back = { best }
      while came[back[#back]] ~= back[#back] do back[#back + 1] = came[back[#back]] end
      -- Only the corners: each leg as long as nothing stands in it.
      local out, fx, fy, i = {}, x0, y0, #back
      while i > 1 do
        local k = i - 1
        while k > 1 and clear_line(list, fx, fy, mid(back[k - 1])) do k = k - 1 end
        fx, fy = mid(back[k])
        out[#out + 1] = { fx, fy }
        i = k
      end
      if best == goal and not solid(list, x1, y1) then out[#out + 1] = { x1, y1 } end
      if #out == 0 then out[1] = { x0, y0 } end
      return out
    end

    -- ---- soldiers ---------------------------------------------------------------------------
    local function copy(v, seen)
      if type(v) ~= "table" then return v end
      seen = seen or {}
      if seen[v] then return seen[v] end
      local out = {}
      seen[v] = out
      for k, x in pairs(v) do out[k] = copy(x, seen) end
      return out
    end
    --- The player's own soldiers in the career, the living ones in the squad's order.
    function M.squad()
      local out = {}
      for _, s in ipairs((S.career() or {}).deployedTroops or {}) do
        if s.faction == "allied" and s.playerControlled == 1 and alive(s) then out[#out + 1] = s end
      end
      return out
    end
    local BARE = "qm_no_weapon"
    local function put_away(s, away)
      if away and not s.qmWeapon and s.weapon then
        if G("top_" .. BARE) == nil then
          local blank = love.graphics.newImage(love.image.newImageData(1, 1))
          rawset(_G, "top_" .. BARE, blank)
          rawset(_G, "side_" .. BARE, blank)
        end
        s.qmWeapon, s.weapon.tag = s.weapon.tag, BARE
      elseif not away and s.qmWeapon then s.weapon.tag, s.qmWeapon = s.qmWeapon, nil end
    end
    -- A soldier as a scene's table describes him: one of the player's, one handed over, or a new one.
    local function soldier(scene, d, side)
      local x, y = d.at and num(d.at[1]) or 200, d.at and num(d.at[2]) or 360
      local from = d.soldier
      if type(from) == "function" then from = call(scene.owner, "a person's soldier", from, scene) end
      if d.squad then
        from = M.squad()[d.squad]
        if not from then return nil end
      end
      local list, s = player.deployedTroops, nil
      if type(from) == "table" then
        s = copy(from)
        s.qmPlan, s.selected, s.onFire, s.pinned = nil, false, 0, 0
        list[#list + 1] = s
      else
        side = d.side or side
        if side == "axis" then spawnAxisTroops(x, y, "") else createGrunt(x, y) end
        s = list[#list]
        if side ~= "axis" then s.tag = "allied" end
        if type(d.unit) == "string" then
          if G(d.unit .. "_idle") then s.tag = d.unit else warn(scene.id .. ": there is no unit " .. d.unit, scene.owner) end
        end
        if d.class then s.spec = d.class end
        if d.weapon then weaponCreator(s.weapon, d.weapon) end
        s.name = d.name or s.name
      end
      if d.look then
        local art
        for _, v in ipairs(_G.QM.Art and _G.QM.Art.units[s.tag] or {}) do if v.id == d.look then art = v.art end end
        if art then s.qmArt = art else warn(scene.id .. ": the unit " .. tostring(s.tag) .. " has no look " .. tostring(d.look) .. " (QM.Art.variant)", scene.owner) end
      end
      s.id = randNbr(9999999999)
      s.x, s.y, s.targetx, s.targety, s.playerControlled = x, y, x, y, 0
      s.health, s.maxHealth, s.dead, s.state, s.stateTimer = num(d.health) or max(s.health, 60), max(num(s.maxHealth) or 0, num(d.health) or 60), 0, "idle", 0
      s.temporaryStop, s.actionTimer, s.deadTimer, s.qmSpawned, s.npcImmunity = 0, 5, 0, 1, 0
      if num(d.face) then s.rotation = math.rad(d.face) end
      put_away(s, d.armed == false)
      return s
    end
    -- How fast he walks, in pixels a second: his own pace in a fight.
    local STROLL = 120
    local function pace(p, own)
      local s = p.s
      p.speed = p.speed or s.speed
      local at = not own and (num(p.def.speed) or p.mine and STROLL)
      s.speed = at and at + (num(s.weapon and s.weapon.bulk) or 0) or p.speed
    end

    -- To what he does, from wherever he is.
    local function settle(p)
      local A, d, s = ai(), p.def, p.s
      A.clear(s)
      A.stop(s)
      p.there = false
      if type(d.route) == "table" and (d.does == nil or d.does == "walk") then
        A.patrol(s, d.route, { loop = d.loop, pause = num(d.pause) or 2, contact = "ignore" })
        p.walks = true
      elseif far(s, p.x, p.y) > 12 then M.walk(s, p.x, p.y) end
    end
    local function make_person(scene, d, id, side)
      local s = soldier(scene, d, side or "allied")
      if not s then return nil end
      local p = { person = true, id = id, def = d, s = s, scene = scene, shown = true, x = s.x, y = s.y, words = 4 + love.math.random() * 8 }
      pace(p)
      settle(p)
      return p
    end
    local function take_off(s)
      for i = #player.deployedTroops, 1, -1 do if player.deployedTroops[i] == s then table.remove(player.deployedTroops, i) end end
      ai().clear(s)
    end
    local function dead_list(scene)
      local gone = S.store().gone
      if type(gone[scene.id]) ~= "table" then gone[scene.id] = {} end
      return gone[scene.id]
    end
    -- People and things come and go with their when.
    function M.refresh(scene)
      if M.on ~= scene then return end
      local gone = dead_list(scene)
      for i, e in ipairs(scene.cast) do
        local want = not e.out and not gone[tostring(e.id)] and S.holds(e.def.when, scene.owner)
        if want and not e.p then e.p = make_person(scene, e.def, e.id)
        elseif not want and e.p then
          take_off(e.p.s)
          if scene.talk and scene.talk.who == e.p then S.hush() end
          e.p = nil
        end
        if e.p then e.p.locked = not S.holds(e.def.needs, scene.owner) end
      end
      local Map = _G.QM.Map
      for _, s in ipairs(S.spots(scene)) do
        local o = s.def.object
        if o and s.shown and not s.entry then
          local b = S.bounds(s)
          s.entry = Map.place(o, s.def.at and s.def.at[1] or (b[1] + b[3]) / 2, s.def.at and s.def.at[2] or (b[2] + b[4]) / 2,
            { image = S.image(s.def.image, scene.owner), image_key = s.def.image and scene.owner .. ":" .. s.def.image, rotation = s.def.rotation, size = s.def.size, cover = s.def.cover, center = true, id = scene.id })
        elseif o and not s.shown and s.entry then
          Map.remove(s.entry)
          s.entry = nil
        end
      end
    end

    -- ---- the stage --------------------------------------------------------------------------
    --- The size of a scene's map.
    function M.size(scene)
      local p = scene.stage or player
      return (num(p.endLine) or 12600) + 280, _G.QM.Camera and _G.QM.Camera.height() or HIGH
    end
    -- What the game's career and a scene's profile have in common, by reference: what mods and the
    -- commander's resources keep.
    local function shared(k) return k == "qmRes" or type(k) == "string" and k:sub(1, 9) == "mod_save_" end
    local function share(from, to)
      for k in pairs(to) do if shared(k) and from[k] == nil then to[k] = nil end end
      for k, v in pairs(from) do if shared(k) then to[k] = v end end
    end
    -- Only QuarterMaster's own parts hear of a scene's map as of a battle, and of them only those that
    -- keep something for the map: mods' [map] objects and civilians are for battles.
    local DEAF = { quartermaster = true, ["qm:map"] = true, ["qm:civilians"] = true, ["qm:conditions"] = true, ["qm:debrief"] = true, ["qm:perks"] = true, ["qm:abilities"] = true }
    local function tell()
      local E = _G.QM.Events
      if not E then return end
      E.only = function(owner) return owner:sub(1, 3) == "qm:" and not DEAF[owner] end
      local ok, err = pcall(E.tick)
      E.only = nil
      if not ok then warn(tostring(err)) end
    end

    local function lay(scene)
      local d, Maps = scene.def, _G.QM.Maps
      local seed = num(scene.kept.seed) or num(d.seed) or love.math.random(2147483646)
      scene.kept.seed = seed
      local t = type(d.map) == "table" and setmetatable({ id = scene.id }, { __index = d.map }) or d.map and (Maps.find(S.resolve(d.map, scene.owner)) or Maps.find(d.map))
      if d.map and not t then warn(scene.id .. ": there is no map type " .. tostring(d.map) .. "; the scene is on bare ground", scene.owner) end
      local img = d.floor and S.image(d.floor, scene.owner)
      local k = num(d.scale) or 1
      if not t then t = { id = scene.id, length = img and max(1000, img:getWidth() * k - 280) or 2000, ground = { spots = d.floor and 0 or 20 } } end
      Maps.build(t, seed)
      if img then
        rawset(_G, "qm_floor:" .. scene.id, img)
        player.bgPatch[#player.bgPatch + 1] = { name = "qm_floor:" .. scene.id, x = img:getWidth() * k / 2, y = img:getHeight() * k / 2, rotation = 0, scale = k }
      end
    end
    local function build(scene)
      local was, builder = player, G("createMNB2Map")
      player = {}
      local ok, err = xpcall(function()
        newProfile()
        player.bloop = 0
        updateProfile(player)
        -- A new profile has drawn its battle conditions already, and what they do.
        player.bc = { { id = 0 }, { id = 0 }, { id = 0 } }
        bcReset()
        package.loaded["includes/gameSettings"].apply(player, S.home)
        share(S.home, player)
        for k, v in pairs({ gameType = 1, mnb2SubGame = 0, gainz = 8, dayz = 8, landed = 1, beachFade = -99, dragTipTimer = 0, ui_gameStarted = 1,
          missionTime = 0, immobility = -9e9, tp = 0, option_textCues = 0, rank = 9, ui_sack = 0, mnb2TotalShotsRecieved = 0 }) do player[k] = v end
        player.deployedTroops = {}
        -- Everything emptied as for a new map, with nothing of the game's put on it.
        rawset(_G, "createMNB2Map", function() end)
        mapReset()
        rawset(_G, "createMNB2Map", builder)
        lay(scene)
      end, function(e) return debug.traceback(tostring(e), 2) end)
      rawset(_G, "createMNB2Map", builder)
      local made = player
      player = was
      if ok then return made end
      warn(scene.id .. ": its map could not be made: " .. tostring(err), scene.owner)
    end

    -- The people and the player's character, once the map stands.
    local function fill(scene)
      local d = scene.def
      scene.cast = {}
      local list = d.people
      if type(list) == "function" then list = call(scene.owner, "people", list, scene) end
      for i, p in ipairs(type(list) == "table" and list or {}) do scene.cast[i] = { id = p.id or i, def = p } end
      for _, s in ipairs(S.spots(scene)) do
        s.shown, s.locked = S.holds(s.def.when, scene.owner), not S.holds(s.def.needs, scene.owner)
      end
      local you = d.you
      if type(you) == "function" then you = call(scene.owner, "you", you, scene) end
      if type(you) == "table" then
        scene.you = {}
        for i, y in ipairs(you[1] and you or { you }) do
          local at = scene.kept.at
          local p = { at = at and { at[1] - 34 * floor(i / 2), at[2] + (i % 2 == 0 and -28 or 28) * floor(i / 2) } or y.at }
          local s = soldier(scene, setmetatable(p, { __index = y }), "allied")
          if s then
            s.playerControlled = 1
            scene.you[#scene.you + 1] = { person = true, mine = true, id = i == 1 and "you" or "you" .. i, def = y, s = s, scene = scene, shown = true }
            pace(scene.you[#scene.you])
          end
        end
        if #scene.you == 0 then scene.you = nil end
      end
      M.refresh(scene)
    end

    -- The battle's picture without its start and end lines, on plain ground unless the map type has
    -- its own (scenes.rs has the game stop before the bar).
    local blank, plain
    local function ground(scene)
      local I = _G.QM.Images
      I.release("scene")
      if not scene then return end
      blank = blank or love.graphics.newImage(love.image.newImageData(1, 1))
      plain = plain or love.graphics.newImage("sprites/bg.png")
      I.hold("scene", I.LAYERS.maps + 1, "missionLine", blank)
      I.hold("scene", I.LAYERS.maps + 1, "germanLine", blank)
      I.hold("scene", scene.def.floor and not scene.def.map and I.LAYERS.maps + 1 or I.LAYERS.maps - 2, "bg", scene.def.floor and not scene.def.map and blank or plain)
    end
    --- Puts the game on a scene's map, or with nil back on the page it came from.
    function M.stage(scene)
      if M.on == scene then return end
      if M.on then
        M.note()
        local old = M.on
        old.stage = M.profile
        player = S.home
        S.home, M.on, M.profile = nil, nil, nil
        player.gameState, pause = 1, 0
        buttons = {}
        selecting, xmomentum, ymomentum = false, 0, 0
        ground(nil)
        tell()
      end
      if not scene then return end
      S.home = player
      local new = scene.stage == nil
      local stage = scene.stage or build(scene)
      if not stage then S.home = nil return end
      M.on, M.profile, scene.stage = scene, stage, stage
      share(S.home, stage)
      player = stage
      player.gameState, menuPage, pause = 0, 0, 0
      buttons, mouseOverText, contextualText, mnb2MouseOver = {}, "", "", ""
      selecting, mousePrompt, xmomentum, ymomentum, screenShake = false, 0, 0, 0, 0
      love.audio.stop()
      ground(scene)
      tell()
      if _G.QM.Map and _G.QM.Map.loaded then _G.QM.Map.loaded() end
      scene.free = false
      if new then fill(scene) end
      M.follow(scene, 99)
    end
    --- The game left the scene's profile by itself.
    function M.lost() S.home, M.on, M.profile = nil, nil, nil ground(nil) tell() end
    function M.drop(scene)
      if M.on == scene then M.stage(nil) end
      scene.stage, scene.cast, scene.you = nil, nil, nil
    end
    --- Keeps where the player stands, and hands what mods kept back to the career.
    function M.note()
      if not M.on then return end
      share(M.profile, S.home)
      local you = M.on.you and M.on.you[1].s
      if you and num(you.x) then M.on.kept.at = { floor(you.x), floor(you.y) } end
    end

    -- ---- who is there -----------------------------------------------------------------------
    --- Everybody the scene put there, without the player's own.
    function M.people(scene)
      local out = {}
      for _, e in ipairs(scene.cast or {}) do if e.p and alive(e.p.s) then out[#out + 1] = e.p end end
      return out
    end
    function M.person(id, scene)
      scene = scene or M.on
      if not scene then return nil end
      for _, p in ipairs(scene.you or {}) do if p.id == id then return p end end
      for _, e in ipairs(scene.cast or {}) do if e.p and e.id == id then return e.p end end
    end
    function M.person_at(scene, x, y)
      local best, near
      for _, p in ipairs(M.people(scene)) do
        local d = far(p.s, x, y)
        if d < 26 and (not near or d < near) then best, near = p, d end
      end
      return best
    end
    function S.you() return M.on and M.on.you and M.on.you[1] or nil end
    function S.person(id) return M.person(id) end
    function S.people() return M.on and M.people(M.on) or {} end
    --- One more, with the keys of people. He is there until the scene is left.
    function S.add_person(t)
      if not M.on or type(t) ~= "table" then return nil end
      local e = { id = t.id or #M.on.cast + 1, def = t }
      M.on.cast[#M.on.cast + 1] = e
      M.refresh(M.on)
      return e.p
    end
    function S.remove_person(id)
      for _, e in ipairs(M.on and M.on.cast or {}) do
        if e.id == id then
          e.out = true
          M.refresh(M.on)
          return true
        end
      end
      return false
    end

    -- ---- walking ----------------------------------------------------------------------------
    --- A soldier of the scene's (or who has one) to a spot, round the walls.
    function M.walk(s, x, y)
      s = s.s or s
      local way = M.path(M.on, s.x, s.y, x, y)
      local last = way[#way]
      M.way = way
      ai().move(s, last[1], last[2], true)
      M.way = nil
      return last[1], last[2]
    end
    function S.walk(who, x, y)
      local p = type(who) == "table" and who or M.person(who)
      if not (M.on and p) then return false end
      if p.def then p.x, p.y = x, y end
      if p.walks then p.walks = nil ai().stop(p.s) end
      M.walk(p, x, y)
      return true
    end
    local function go(scene, x, y)
      scene.free = false
      local lead = scene.you[1].s
      for i, p in ipairs(scene.you) do
        if alive(p.s) then
          local dx, dy = 0, 0
          if i > 1 then dx, dy = (x >= lead.x and -34 or 34) * floor(i / 2), (i % 2 == 0 and -28 or 28) * floor(i / 2) end
          M.walk(p, x + dx, y + dy)
        end
      end
    end
    --- Where a thing is used from, and from how far.
    local function place(what)
      if what.person then return what.s.x, what.s.y, num(what.def.reach) or 64 end
      local d, b = what.def, S.bounds(what)
      if d.stand then return d.stand[1], d.stand[2], 16 end
      return (b[1] + b[3]) / 2, (b[2] + b[4]) / 2, num(d.reach) or 60
    end
    local function within(scene, what)
      local you = scene.you and scene.you[1].s
      if not you then return true end
      local x, y, reach = place(what)
      if far(you, x, y) <= reach then return true end
      -- A long counter is as near as its nearest edge.
      if what.person or what.def.stand then return false end
      local b = S.bounds(what)
      return far(you, max(b[1], min(b[3], you.x)), max(b[2], min(b[4], you.y))) <= reach
    end
    function M.walk_to(scene, what)
      scene.going = nil
      if not alive(scene.you and scene.you[1].s or { health = 99 }) then return false end
      if within(scene, what) then return S.use(what) end
      local x, y = place(what)
      go(scene, x, y)
      scene.going = { what = what, still = 0 }
      return true
    end
    function M.click(scene, sx, sy, b)
      if not scene.you or b ~= 1 or not alive(scene.you[1].s) then return end
      local x, y = S.to_world(scene, sx, sy)
      scene.going = nil
      go(scene, x, y)
      scene.mark = { x = x, y = y, t = 0 }
    end
    --- The nearest thing the player could use from where he stands.
    function M.near(scene)
      if not scene.you then return nil end
      local best, near
      for _, set in ipairs({ S.spots(scene), M.people(scene) }) do
        for _, w in ipairs(set) do
          if w.shown and S.acts(w.def) and within(scene, w) then
            local x, y = place(w)
            local d = far(scene.you[1].s, x, y)
            if not near or d < near then best, near = w, d end
          end
        end
      end
      return best
    end
    function M.key(scene, k)
      if k == "e" or k == "return" and not scene.focus_at then
        local w = M.near(scene)
        if w then S.use(w) end
        return w ~= nil or k == "e"
      end
    end
    --- To a place at once: a spot's id, a room's, or { x, y }.
    function M.put(scene, where)
      if M.on ~= scene or not scene.you then return false end
      local x, y
      if type(where) == "table" then x, y = where[1], where[2] else
        local spot = S.spot(where, scene)
        if spot then x, y = place(spot) end
        for _, r in ipairs(scene.def.rooms or {}) do if r.id == where then x, y = r.at and r.at[1] or (r.box[1] + r.box[3]) / 2, r.at and r.at[2] or (r.box[2] + r.box[4]) / 2 end end
      end
      if not x then warn(scene.id .. ": move: there is no spot or room " .. tostring(where), scene.owner) return false end
      for i, p in ipairs(scene.you) do
        ai().clear(p.s)
        p.s.x, p.s.y = x - 30 * floor(i / 2), y + (i % 2 == 0 and -26 or 26) * floor(i / 2)
        p.s.targetx, p.s.targety = p.s.x, p.s.y
      end
      scene.going, scene.free = nil, false
      M.follow(scene, 99)
      scene.shade = 1
      return true
    end
    function S.put(where) return M.on ~= nil and M.put(M.on, where) end
    --- The one the player talks to turns to him, until it is over.
    function M.face_you(scene, p) p.turned = scene.you and scene.talk or nil end

    -- ---- the camera -------------------------------------------------------------------------
    local function room_of(scene, x, y)
      for _, r in ipairs(type(scene.def.rooms) == "table" and scene.def.rooms or {}) do
        local b = r.box
        if x >= b[1] and x <= b[3] and y >= b[2] and y <= b[4] then return r end
      end
    end
    function M.look(scene, x, y, seconds)
      local cx, cy = player.masterScreenx + WIDE / 2, player.masterScreeny + HIGH / 2
      scene.view = { cx, cy, num(x) or cx, num(y) or cy, 0, max(0.001, seconds) }
      scene.free = true
      return true
    end
    function M.follow(scene, dt)
      local C = _G.QM.Camera
      local v = scene.view
      if v then
        v[5] = min(1, v[5] + dt / v[6])
        local k = v[5] * v[5] * (3 - 2 * v[5])
        C.look(v[1] + (v[3] - v[1]) * k, v[2] + (v[4] - v[2]) * k)
        if v[5] >= 1 then scene.view = nil end
        return
      end
      if (num(G("xmomentum")) or 0) ~= 0 or (num(G("ymomentum")) or 0) ~= 0 then scene.free = true end
      local you = scene.you and scene.you[1].s
      if scene.free then return end
      if not you then
        local at = scene.def.camera and scene.def.camera.at
        if dt > 9 and at then C.look(at[1], at[2]) end
        return
      end
      local x, y, z = you.x, you.y, C.zoom()
      local r = room_of(scene, x, y)
      scene.room = r
      if r then
        local b, w, h = r.box, WIDE / 2 / z, HIGH / 2 / z
        x = b[3] - b[1] <= 2 * w and (b[1] + b[3]) / 2 or max(b[1] + w, min(b[3] - w, x))
        y = b[4] - b[2] <= 2 * h and (b[2] + b[4]) / 2 or max(b[2] + h, min(b[4] - h, y))
      end
      local cx, cy = player.masterScreenx + WIDE / 2, player.masterScreeny + HIGH / 2
      local k = min(1, dt * 4)
      C.look(cx + (x - cx) * k, cy + (y - cy) * k)
    end

    -- ---- a fight in it ----------------------------------------------------------------------
    local function allows(scene, what)
      for _, a in ipairs(type(scene.def.allow) == "table" and scene.def.allow or {}) do if a == what then return true end end
      return false
    end
    --- Whether soldiers shoot here now, and whether the player gives them the game's own orders.
    function M.hot() return M.on ~= nil and (M.on.fight ~= nil or allows(M.on, "shooting")) end
    function M.orders() return M.on ~= nil and allows(M.on, "orders") end
    local function tell_fight(scene, on)
      local E = _G.QM.Events
      if E then E.emit(on and "scene_fight" or "scene_calm", scene.id) end
    end
    --- Turns the scene into a fight: a name in its fights, or a table: foes (as people, with count and
    --- spread), won and lost (actions).
    function M.fight(f)
      local scene = M.on
      if type(f) == "string" then
        local d = scene and type(scene.def.fights) == "table" and scene.def.fights[f]
        if not d then warn(tostring(scene and scene.id) .. " has no fights." .. f, scene and scene.owner) return false end
        f = d
      end
      if not scene or type(f) ~= "table" or scene.fight then return false end
      S.hush()
      scene.fight, scene.going = { def = f, foes = {}, t = 0 }, nil
      for _, p in ipairs(M.people(scene)) do
        ai().stop(p.s)
        ai().clear(p.s)
        put_away(p.s, false)
        pace(p, true)
        p.s.state, p.s.actionTimer = "idle", 0.5
      end
      for _, p in ipairs(scene.you or {}) do
        put_away(p.s, false)
        pace(p, true)
        p.s.actionTimer = 0.5
      end
      local foes = f.foes
      if type(foes) == "function" then foes = call(scene.owner, "a fight's foes", foes, scene) end
      for _, d in ipairs(type(foes) == "table" and foes or {}) do
        for _ = 1, max(1, num(d.count) or 1) do
          local spread = num(d.spread) or (num(d.count) or 1) > 1 and 80 or 0
          local at = { d.at[1] + (love.math.random() - 0.5) * 2 * spread, d.at[2] + (love.math.random() - 0.5) * 2 * spread }
          local s = soldier(scene, setmetatable({ at = at, armed = true }, { __index = d }), "axis")
          if s then
            s.actionTimer = 0.5
            scene.fight.foes[#scene.fight.foes + 1] = s
          end
        end
      end
      tell_fight(scene, true)
      return true
    end
    function S.fight(f) return M.on ~= nil and M.fight(f) end
    --- The fight ends here, without won or lost: the foes go, everyone back to what he did.
    function S.calm()
      local scene = M.on
      local f = scene and scene.fight
      if not f then return false end
      scene.fight = nil
      for _, s in ipairs(f.foes) do if s.dead ~= 1 then take_off(s) end end
      local gone = dead_list(scene)
      for _, e in ipairs(scene.cast) do
        if e.p and alive(e.p.s) then
          e.p.s.pinned, e.p.s.state, e.p.s.targetPointer = 0, "idle", 0
          put_away(e.p.s, e.def.armed == false)
          pace(e.p)
          settle(e.p)
        elseif e.p then
          -- Who fell stays gone.
          gone[tostring(e.id)] = true
          take_off(e.p.s)
          e.p = nil
        end
      end
      for _, p in ipairs(scene.you or {}) do
        local s = p.s
        if s.dead ~= 1 then
          s.health, s.pinned, s.onFire, s.state, s.targetPointer = max(s.health, s.maxHealth), 0, 0, "idle", 0
          put_away(s, p.def.armed == false)
          pace(p)
        end
      end
      tell_fight(scene, false)
      return true
    end
    local function judge(scene, dt)
      local f = scene.fight
      if not f then return end
      f.t = f.t + dt
      if f.t < 1 then return end
      f.t = -1
      local foes, ours = 0, 0
      local friends = {}
      for _, p in ipairs(scene.you or {}) do if alive(p.s) then ours, friends[#friends + 1] = ours + 1, p.s end end
      for _, p in ipairs(M.people(scene)) do
        if p.s.faction == "allied" then
          friends[#friends + 1] = p.s
          if not scene.you then ours = ours + 1 end
        end
      end
      for _, s in ipairs(f.foes) do
        if alive(s) then
          foes = foes + 1
          -- One with nobody in his sights comes after the nearest: the game's own would march on
          -- to the player's end of the map.
          if (num(s.targetPointer) or 0) == 0 then
            local to
            for _, o in ipairs(friends) do if not to or far(s, o.x, o.y) < far(s, to.x, to.y) then to = o end end
            if to and far(s, to.x, to.y) > 90 then M.walk(s, to.x, to.y) else ai().hold(s, 2) end
          end
        end
      end
      if foes > 0 and ours > 0 then return end
      local won = ours > 0
      S.calm()
      if not won and scene.you then
        -- Beaten: on his feet again where he came in, unless lost takes him somewhere.
        for i, p in ipairs(scene.you) do
          take_off(p.s)
          local s = soldier(scene, p.def, "allied")
          if s then
            s.playerControlled, p.s, p.speed = 1, s, nil
            pace(p)
          end
        end
        M.follow(scene, 99)
      end
      local then_do = won and f.def.won or not won and f.def.lost
      if then_do then S.act(then_do, scene.owner) end
    end

    -- ---- each frame -------------------------------------------------------------------------
    -- The counters the game runs down once a second so that one sound or shout is not followed by the
    -- next at once. It does it in buttonUpdate, with the waves and the end of the battle.
    local SPAMS = { "houseSpam", "trenchSpam", "panicSpam", "treeSpam", "healSpam", "frenchSpam", "breakSpam", "mortarSpam", "ditchSpam",
      "hedgeSpam", "sniperSpam", "fireSpamTimer", "quietSpam", "mineSpam", "fjSpam", "ssSpam", "sbSpam", "zookSpam", "counterArtySpamTimer",
      "jagerSpam", "brandSpam", "gunnerSpam", "flamerSpam", "burnSpam", "ironCrossSpam" }
    local second = 0
    -- In place of buttonUpdate.
    function M.clock(dt)
      spamTimer, specSoundSpam = (num(spamTimer) or 0) - dt, (num(specSoundSpam) or 0) - dt
      player.tension = max(0, (num(player.tension) or 0) - dt)
      second = second + dt
      if second < 1 then return end
      second = second - 1
      player.missionTime = player.missionTime + 1
      for _, k in ipairs(SPAMS) do if num(G(k)) then _G[k] = _G[k] - 1 end end
    end
    function M.before()
      local hot = M.hot()
      for _, s in ipairs(player.deployedTroops) do
        if not hot then
          -- No turn of his own: he looks for no enemy, tells no one off and picks nothing up.
          s.actionTimer, s.flagged, s.breathTimer = 5, 5, 0
          if s.dead ~= 1 and s.health > 0 then s.pinned = 0 end
        end
      end
    end
    local function pose(p)
      local s, d = p.s, p.def
      if d.pose then return d.pose end
      for _, name in ipairs(M.DOES[d.does or "stand"] or M.DOES.stand) do if G(tostring(s.tag) .. "_" .. name) then return name end end
      return "idle"
    end
    local function look_at(s, x, y) s.rotation = math.atan2(s.y - y, s.x - x) + math.pi / 2 end
    function M.after(dt)
      local scene = M.on
      if scene.shade then scene.shade = scene.shade - dt / 0.4 if scene.shade <= 0 then scene.shade = nil end end
      if scene.mark then scene.mark.t = scene.mark.t + dt if scene.mark.t > 0.6 then scene.mark = nil end end
      if not scene.fight then
        for _, p in ipairs(M.people(scene)) do
          local s, d = p.s, p.def
          if p.turned and p.turned ~= scene.talk then p.turned = nil end
          if p.turned and scene.you then
            -- He stops for it, and goes on after.
            s.temporaryStop, s.state = 0.2, "idle"
            look_at(s, scene.you[1].s.x, scene.you[1].s.y)
          elseif not p.walks and not (ai().order(s) or {}).move then
            s.targetx, s.targety = s.x, s.y
            s.state = pose(p)
            local other = d.with and M.person(d.with, scene)
            if other then look_at(s, other.s.x, other.s.y) elseif num(d.face) then s.rotation = math.rad(d.face) end
          end
          if d.says then
            p.words = p.words - dt
            if p.words <= 0 then
              p.words = 7 + love.math.random() * 8
              if not (scene.talk or scene.panel) and S.current() == scene then S.say(p, d.says) end
            end
          end
        end
        for _, p in ipairs(scene.you or {}) do
          if not (ai().order(p.s) or {}).move then p.s.targetx, p.s.targety = p.s.x, p.s.y end
        end
      end
      local w = scene.going
      if w then
        w.still = (ai().order(scene.you[1].s) or {}).move and 0 or w.still + dt
        if within(scene, w.what) then
          scene.going = nil
          ai().clear(scene.you[1].s)
          if S.current() == scene and w.what.shown then S.use(w.what) end
        elseif w.still > 0.5 then scene.going = nil end
      end
      if M.on ~= scene then return end
      judge(scene, dt)
      if M.on == scene then M.follow(scene, dt) end
    end

    -- With orders the player has the game's own mouse on his soldiers, and nothing of the bar.
    function M.only_men()
      for i = #buttons, 1, -1 do if not tostring(buttons[i].label):find("^troop_") then table.remove(buttons, i) end end
      if #buttons == 0 then mouseOverText = "" end
    end
    --- Whether the battle's bar is left out now.
    function __qm_scene_bare() return S.home ~= nil end
    --- What the pause menu calls the game: nothing outside a scene.
    function __qm_scene_name() return S.home ~= nil and tostring(M.on and M.on.def.title or ""):upper() or nil end

    -- What the scene draws on the map, at screen positions.
    function M.draw(scene)
      if M.on ~= scene then return end
      local g = love.graphics
      local r = not scene.free and scene.room
      if r and r.dark then
        local x0, y0 = S.to_screen(scene, r.box[1], r.box[2])
        local x1, y1 = S.to_screen(scene, r.box[3], r.box[4])
        g.setColor(0, 0, 0, num(r.dark) or 0.85)
        g.rectangle("fill", 0, 0, WIDE, y0)
        g.rectangle("fill", 0, y1, WIDE, HIGH - y1)
        g.rectangle("fill", 0, y0, x0, y1 - y0)
        g.rectangle("fill", x1, y0, WIDE - x1, y1 - y0)
      end
      if scene.mark then
        local c, x, y = _G.QM.UI.colors.link, S.to_screen(scene, scene.mark.x, scene.mark.y)
        g.setColor(c[1] / 255, c[2] / 255, c[3] / 255, 1 - scene.mark.t / 0.6)
        g.setLineWidth(2)
        g.circle("line", x, y, 6 + scene.mark.t * 20)
      end
      if scene.shade then
        g.setColor(0, 0, 0, scene.shade)
        g.rectangle("fill", 0, 0, WIDE, HIGH)
      end
    end

    function M.install(wrap)
      wrap("buttonUpdate", function(game) return function(dt, ...)
        if S.home then return M.clock(num(dt) or 0) end
        return game(dt, ...)
      end end)
      local A = ai()
      A.install()
      -- First in turn: only this knows a scene's walls.
      A.on_route(function(who, x, y)
        if not M.on then return nil end
        return M.way or M.path(M.on, who.x, who.y, x, y)
      end, "qm:scenes")
      table.insert(A.routes, 1, table.remove(A.routes))
    end
  end
end
