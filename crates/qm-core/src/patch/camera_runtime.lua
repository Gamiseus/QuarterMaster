-- QuarterMaster: the battle's camera (QM.Camera, feature camera) and battles on maps taller than
-- the screen (feature tall_maps)
-- Nothing here changes a game until a mod lists one of the two: without them a map type's height
-- is for the generator only, and the camera is the game's. The hooks in the game's code are in
-- camera.rs. On a map 720 high, at zoom 1, every one of them gives the game's own value.
--   QM.Camera.configure(t)       scroll: false leaves W, S and the up and down keys to the mod;
--                                zoom: { min, max, step, start, wheel, beyond } lets the player zoom, false
--                                takes it away. No zoom unless a mod asks for it
--   QM.Camera.zoom()             the zoom now (1: the game's; 2: twice as close)
--   QM.Camera.set_zoom(z[, x, y])  to a zoom, the map under that spot of the screen staying put
--   QM.Camera.look(x, y)         the camera to a spot of the map
--   QM.Camera.at(), view(), height()  the top left corner; what is on the screen, x0, y0, x1, y1;
--                                the battle's map height
--   QM.Camera.to_map(x, y), to_screen(x, y), mouse()  between the screen and the map
-- For a mod's interface, whatever the camera does:
--   QM.Camera.on_screen(fn, owner)  fn(1280, 720) draws at screen positions, over the battle's bar
--   QM.Camera.on_map(fn, owner)     fn(x0, y0, x1, y1) draws at map positions, under the bar
--   QM.Camera.draw("screen" | "map", fn, ...)  the same at once, from inside any battle drawing
--   QM.Camera.button(t), remove_button(id)  a button at a spot of the screen (or of the map)
--   QM.Camera.off(owner)         takes an owner's drawing and buttons away
do
  _G.QM = _G.QM or {}
  if not _G.QM.Camera then
    local M = { cfg = { scroll = true, zoom = nil }, drawers = { screen = {}, map = {} }, buttons = {} }
    _G.QM.Camera = M
    local WIDE, GAME = 1280, 720
    local min, max, floor, abs = math.min, math.max, math.floor, math.abs

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Camera", tostring(msg)) else print("[QM][Camera] " .. tostring(msg)) end end
    local function num(v) return type(v) == "number" and v == v and abs(v) < math.huge and v or nil end
    local function game() local p = rawget(_G, "player") return type(p) == "table" and p or nil end

    -- What the loaded mods list (table.rs), looked up once.
    local listed
    local function feature(name)
      if not listed then
        local ok, qm = pcall(require, "qm")
        listed = ok and type(qm) == "table" and type(qm.features) == "string" and qm.features or nil
        if not listed then return false end
      end
      return listed:find("," .. name .. ",", 1, true) ~= nil
    end
    M._feature = feature
    -- Whether the hooks in the game's code are there (camera.rs): these features bring them.
    local function hooked() return feature("camera") or feature("tall_maps") or feature("hud") end

    -- Laid out for the game's own screen: the landing and Mazocore's moving world. The camera there
    -- stays the game's.
    local function own_view(p) return p.landed == 0 or p.mazocore ~= nil and p.mazocore ~= false end
    -- Trench mode: no squad of the player's, and the fighting all along the lines.
    local function trenches(p) return p.gameType == 1 and p.mnb2SubGame == 8 end
    local function in_battle(p) return p ~= nil and p.gameState == 0 and rawget(_G, "menuPage") ~= 18 end

    -- Asked many times a frame: the battle's own height, 720 with no taller map.
    function __qm_h()
      local p = rawget(_G, "player")
      local h = type(p) == "table" and p.qmMapHeight
      if type(h) ~= "number" or h <= GAME or own_view(p) or not feature("tall_maps") then return GAME end
      return h
    end
    M.height = __qm_h

    -- Zoom ---------------------------------------------------------------------------------------
    local z, target, anchor = 1, 1, nil
    local function zooms() local p = game() return M.cfg.zoom ~= nil and in_battle(p) and not own_view(p) end
    function M.zoom() return z end

    -- The camera's reach at a zoom: the view stays on the map, or in its middle when it is wider.
    local function clamp(x, y, at)
      at = at or z
      local p = game()
      local function hold(v, screen, length)
        local half = screen / 2 / at
        if 2 * half >= length then return length / 2 - screen / 2 end
        return max(half, min(length - half, v + screen / 2)) - screen / 2
      end
      return hold(x, WIDE, (num(p and p.endLine) or 12600) - 1000 + WIDE), hold(y, GAME, __qm_h())
    end
    local function limits()
      local c, p = M.cfg.zoom, game()
      if not c then return 1, 1 end
      local least = c.min
      if not c.beyond then
        least = max(least, min(1, max(GAME / __qm_h(), WIDE / ((num(p and p.endLine) or 12600) - 1000 + WIDE))))
      end
      return least, max(least, c.max)
    end
    local function place(x, y)
      local p = game()
      p.masterScreenx, p.masterScreeny = clamp(x, y)
      p.screenx, p.screeny = p.masterScreenx, p.masterScreeny
    end
    -- To a zoom at once, the map point under a spot of the screen kept there.
    local function zoom_to(to, sx, sy)
      local p = game()
      sx, sy = sx or WIDE / 2, sy or GAME / 2
      local x = (num(p.masterScreenx) or 0) + WIDE / 2 + (sx - WIDE / 2) / z
      local y = (num(p.masterScreeny) or 0) + GAME / 2 + (sy - GAME / 2) / z
      z = to
      place(x - WIDE / 2 - (sx - WIDE / 2) / z, y - GAME / 2 - (sy - GAME / 2) / z)
    end
    function M.set_zoom(to, sx, sy)
      if not zooms() or not num(to) then return false end
      local least, most = limits()
      to = max(least, min(most, to))
      target, anchor = to, nil
      if to ~= z then zoom_to(to, num(sx), num(sy)) end
      return true
    end

    -- Positions ----------------------------------------------------------------------------------
    local held                        -- the camera's y while the bar is drawn as if it were 0
    local function camera()
      local p = game() or {}
      return num(p.screenx) or 0, held or num(p.screeny) or 0
    end
    function M.at()
      local x, y = camera()
      return x + WIDE / 2 - WIDE / 2 / z, y + GAME / 2 - GAME / 2 / z
    end
    function M.to_map(sx, sy)
      local x, y = camera()
      return x + WIDE / 2 + (sx - WIDE / 2) / z, y + GAME / 2 + (sy - GAME / 2) / z
    end
    function M.to_screen(mx, my)
      local x, y = camera()
      return WIDE / 2 + (mx - x - WIDE / 2) * z, GAME / 2 + (my - y - GAME / 2) * z
    end
    function M.view()
      local x0, y0 = M.to_map(0, 0)
      local x1, y1 = M.to_map(WIDE, GAME)
      return x0, y0, x1, y1
    end
    function M.look(x, y)
      local p = game()
      if not p then return end
      place(num(x) and x - WIDE / 2 or num(p.masterScreenx) or 0, num(y) and y - GAME / 2 or num(p.masterScreeny) or 0)
    end
    -- How far from the middle something still shows, for the game's own checks.
    function __qm_far(d) return z < 1 and d / z or d end

    -- The pointer --------------------------------------------------------------------------------
    -- The game adds the camera to the pointer to find its spot on the map. While it does things on
    -- the map (phase "map") a zoomed battle gives it the pointer that sum is right for; on the
    -- screen, and in every mod's own code, the pointer is the real one.
    local real, phase = nil, nil
    local function pointer()
      if real then return real.getPosition() end
      if love and love.mouse then return love.mouse.getPosition() end
      return 0, 0
    end
    local function seen_as(x, y) return WIDE / 2 + (x - WIDE / 2) / z, GAME / 2 + (y - GAME / 2) / z end
    local function turned() return z ~= 1 and phase == "map" and rawget(_G, "pause") ~= 1 and in_battle(game()) end
    function M.mouse()
      local x, y = pointer()
      return x, y, M.to_map(x, y)
    end

    -- Buttons that stand on the map; the rest are the bar's and its menus'. A mod's own on the map
    -- carries qmMap.
    local ON_MAP = { buildingz = true, gunCratez = true, supplyCratez = true, cargoCratez = true, lootClick = true, lootCratez = true }
    local function on_map(b)
      if b.qmMap ~= nil then return b.qmMap end
      local l = type(b.label) == "string" and b.label or ""
      return l:find("^troop_") ~= nil or l:find("^veh_") ~= nil or l:find("^tipCuez") ~= nil or ON_MAP[l] == true
    end
    -- Buttons of the bar the game makes at a bare height, while hovering and clicking count the
    -- camera in.
    local BARE = { miniMap = true, directiveMenu = true, broomer = true, noSkillTrench = true, trenchForward = true, trenchRetreat = true, trenchBreakThrough = true }
    local function level(b)
      local l = b.label
      if b.qmLevel or type(l) ~= "string" or not num(b.Y) then return end
      if BARE[l] or l:find("^directiveOffer_") or l:find("^myDirectives_") or l:find("^trenchAbility_") then
        b.Y, b.qmLevel = b.Y + (num(game().screeny) or 0), true
      end
    end
    -- The pointer for a button the game looks at in a battle, as a map position.
    function __qm_point(b)
      local p = game()
      local x, y = pointer()
      if z ~= 1 and on_map(b) then x, y = seen_as(x, y) end
      level(b)
      return x + p.screenx, y + p.screeny
    end
    --- Whether the pointer is on one of the bar's buttons (not one on the map).
    function M._over_bar()
      for _, b in ipairs(type(rawget(_G, "buttons")) == "table" and buttons or {}) do
        if not on_map(b) then
          local x, y = __qm_point(b)
          if x > b.X and x < b.X + b.width and y > b.Y and y < b.Y + b.height then return true end
        end
      end
      return false
    end

    -- Drawing ------------------------------------------------------------------------------------
    -- How the battle's drawing stands: "map" (moved by the camera and zoomed), "flat" (moved,
    -- not zoomed), "bar" (the bar: as if the camera were at the top of the map), nil outside.
    local stage
    local function middle() local x, y = camera() return x + WIDE / 2, y + GAME / 2 end
    local function scale(by)
      local x, y = middle()
      love.graphics.translate(x, y)
      love.graphics.scale(by, by)
      love.graphics.translate(-x, -y)
    end
    -- Before anything of the map is drawn, the selection box included.
    function __qm_draw_map()
      stage, phase = "map", "map"
      if z ~= 1 then
        love.graphics.translate(WIDE / 2, GAME / 2)
        love.graphics.scale(z, z)
        love.graphics.translate(-WIDE / 2, -GAME / 2)
      end
    end
    -- Round what the game draws on the screen in the middle of drawing the map: weather, the
    -- night, lines of text.
    function __qm_flat(on)
      if stage ~= "map" and stage ~= "flat" then return end
      if z ~= 1 and on ~= (stage == "flat") then scale(on and 1 / z or z) end
      stage = on and "flat" or "map"
    end
    -- Where a spot of the map shows, for a line of text drawn flat.
    function __qm_seen(x, y)
      if z == 1 then return x, y end
      local cx, cy = middle()
      return cx + (x - cx) * z, cy + (y - cy) * z
    end

    -- Trench mode's orders stand beside their trench along the map, at one height of the screen.
    function __qm_sx(x)
      if z == 1 then return x end
      local cx = middle()
      return cx + (x - cx) * z
    end

    -- Runs fn with the drawing set for the screen or for the map, whatever it was set for.
    function M.draw(where, fn, ...)
      local g, p = love.graphics, game()
      if not p or type(fn) ~= "function" then return end
      local x, y = camera()
      local was, y_was, held_was = phase, p.screeny, held
      g.push("all")
      g.setColor(1, 1, 1, 1)
      if stage == "map" and z ~= 1 then scale(1 / z) end
      if stage == "bar" then g.translate(x, 0) elseif stage then g.translate(x, y) end
      local depth, stood = g.getStackDepth and g.getStackDepth(), stage
      if where == "map" then
        if z ~= 1 then
          g.translate(WIDE / 2, GAME / 2)
          g.scale(z, z)
          g.translate(-WIDE / 2, -GAME / 2)
        end
        g.translate(-x, -y)
        stage, phase, p.screeny, held = "map", "map", y, nil
      else
        stage, phase = nil, "screen"
      end
      local r = { pcall(fn, ...) }
      stage, phase, p.screeny, held = stood, was, y_was, held_was
      while depth and g.getStackDepth() > depth do g.pop() end
      g.pop()
      return (table.unpack or unpack)(r)
    end
    local function run(where)
      local list = M.drawers[where]
      local i = 1
      while i <= #list do
        local d = list[i]
        local ok, err
        if where == "map" then ok, err = M.draw("map", d.fn, M.view()) else ok, err = M.draw("screen", d.fn, WIDE, GAME) end
        if ok == false then
          warn(tostring(d.owner or "?") .. "'s drawing failed and is dropped: " .. tostring(err))
          table.remove(list, i)
        else i = i + 1 end
      end
    end

    -- The bar and everything after it. The game draws much of it at bare heights, as its camera
    -- is always at the top: so it is, until drawState0 ends.
    function __qm_hud()
      local p = game()
      if not p or stage == nil then return end
      __qm_flat(false)
      if #M.drawers.map > 0 then run("map") end
      __qm_flat(true)
      stage, phase = "bar", "screen"
      if (num(p.screeny) or 0) ~= 0 then
        held = p.screeny
        love.graphics.translate(0, held)
        p.screeny = 0
      end
    end
    local function end_bar()
      if held then
        game().screeny = held
        love.graphics.translate(0, -held)
        held = nil
      end
      if stage == "map" then __qm_flat(true) end
      stage, phase = stage and "flat" or nil, nil
      -- A battle's interface has no place on a scene's map.
      if #M.drawers.screen > 0 and not (_G.QM.Scenes and _G.QM.Scenes.on_map()) then run("screen") end
      stage = nil
    end
    -- The start and end lines' pictures stop part way down a taller map: laid on below.
    function __qm_line(img, x)
      local h = __qm_h()
      if h == GAME or not img then return end
      local ih = img:getHeight()
      for y = ih, h, ih do love.graphics.draw(img, x, y) end
    end

    -- Heights ------------------------------------------------------------------------------------
    -- Where the squad is, up and down; looked at twice a second.
    local mid, looked = nil, -1
    local function squad_y()
      local p = game()
      local t = num(p.missionTime) or 0
      if mid and looked >= 0 and t >= looked and t - looked < 0.5 then return mid end
      local n, sum = 0, 0
      if trenches(p) then
        -- Where one or another of the player's side stands.
        local men = {}
        for _, d in ipairs(type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
          if d.faction == "allied" and d.dead ~= 1 and (num(d.health) or 0) > 10 and num(d.y) then men[#men + 1] = d.y end
        end
        if #men > 0 then
          mid, looked = men[randNbr(#men)], t
          return mid
        end
      end
      for _, d in ipairs(type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
        if d.faction == "allied" and d.playerControlled == 1 and d.dead ~= 1 and (num(d.health) or 0) > 0 and num(d.y) then
          n, sum = n + 1, sum + d.y
        end
      end
      mid, looked = n > 0 and sum / n or (num(p.screeny) or 0) + GAME / 2, t
      return mid
    end
    local function top_for(y) return max(0, min(__qm_h() - GAME, floor(y - GAME / 2))) end

    local strip -- the top of the 720 pixels an air strike being worked out falls in
    -- In place of the game's randNbr(720), 600, 520 or 500 for where someone comes in or a shell
    -- goes: on a taller map within a screen above or below the squad.
    function __qm_y(range)
      local h = __qm_h()
      if h == GAME then return randNbr(range) end
      if strip then return strip + randNbr(range) end
      if trenches(game()) then return randNbr(h - 40) + 10 end
      -- The band moves with the map's edges, so nobody is piled up on one.
      local wide = min(h - 21, range * 2)
      local top = max(0, min(h - 20 - wide, floor(squad_y() - wide / 2)))
      return top + randNbr(wide)
    end
    -- In place of randNbr(720) for where a soldier wanders to: near where he is.
    function __qm_near(y)
      local h = __qm_h()
      if h == GAME then return randNbr(GAME) end
      return max(10, min(h - 10, (num(y) or squad_y()) - GAME / 2 + randNbr(GAME)))
    end
    -- A shell the game aims again when it falls off the map.
    function __qm_shell(y)
      if __qm_h() == GAME then return randNbr(GAME) end
      return max(0, min(__qm_h(), y))
    end
    -- The middle of the fighting, where the game has the middle of its screen.
    function __qm_mid() return __qm_h() == GAME and GAME / 2 or squad_y() end
    -- Where Trench mode's commander looks for room for a gun: the game's three heights, on a taller
    -- map in each 720 of it, from any one on.
    function __qm_rows()
      local h = __qm_h()
      if h == GAME then return { 360, 135, 585 } end
      local bands, rows = floor(h / GAME), {}
      local first = randNbr(bands)
      for i = 0, bands - 1 do
        local top = (first + i) % bands * GAME
        for _, y in ipairs({ 360, 135, 585 }) do rows[#rows + 1] = top + y end
      end
      return rows
    end
    -- One of Trench mode's lines: the game digs 720 of it, and the same again below, all the way down.
    local DUG = { "deco", "groundType", "placeables", "xmasLights", "particles", "leaves" }
    local function dig(orig) return function(x, ...)
      local p, h = game(), __qm_h()
      local before = #p.deco
      orig(x, ...)
      if h == GAME then return end
      -- The first piece's kind for the whole line: the game picks a kind each time.
      local first = p.deco[before + 1]
      local again = _G[first and first.name == "superTrench" and "createSuperTrench2" or "createAntiTankDitch2"] or orig
      for top = GAME, h - 1, GAME do
        local from = {}
        for _, l in ipairs(DUG) do from[l] = type(p[l]) == "table" and #p[l] or nil end
        again(x)
        for l, n in pairs(from) do
          for i = n + 1, #p[l] do if num(p[l][i].y) then p[l][i].y = p[l][i].y + top end end
        end
      end
    end end
    -- An officer's high ground: near him.
    function __qm_ground(d)
      if __qm_h() == GAME or type(d) ~= "table" or not num(d.y) then return 220 + randNbr(300) end
      return d.y - 150 + randNbr(300)
    end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(rawget(_G, name)) ~= "function" then return end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    -- Aircraft: a strike falls in one strip of 720, the squad's or where it was called, and its
    -- plane flies over that strip. The plane's entry carries the strip in arg5, which the game
    -- leaves 0 there.
    local STRIKES = { "axisStrafe", "stukaStrafe", "axisFJDrop", "axisPropaganda", "alliedStrafe", "alliedBomb",
      "alliedCargoDrop", "alliedAirborneDrop", "b17Run", "bridgeDrop", "alliedObserve", "p38Strike", "me262Strike", "p47Strafing" }
    local CALLED = { p38Strike = true, me262Strike = true, p47Strafing = true }
    local PLANES = { "spawnAxisPlane", "spawnStukaPlane", "spawnME262Plane", "junkerPlane", "spawnAlliedPlane",
      "spawnAlliedP47", "spawnP38Plane", "spawnAlliedPlane2", "spawnAlliedCargo" }
    local carries = { createParachute = true }
    for _, name in ipairs(PLANES) do carries[name] = true end
    local function strike(name) return function(orig) return function(x, y, ...)
      local p = game()
      if __qm_h() == GAME or strip then return orig(x, y, ...) end
      local at
      if CALLED[name] and num(y) then at = y
      elseif name == "alliedBomb" and p.alliedFlarex and p.alliedFlarex ~= -99 then at = num(p.alliedFlarey)
      elseif name == "bridgeDrop" and type(rawget(_G, "getBridgeCoords")) == "function" then at = select(2, getBridgeCoords())
      elseif (name == "alliedCargoDrop" or name == "alliedAirborneDrop") and p.gameType == 1
        and type(rawget(_G, "numberOfDropZone")) == "function" and numberOfDropZone() > 0 then at = select(2, getDZCoords()) end
      strip = top_for(num(at) or squad_y() - 200 + randNbr(400))
      local from = #p.delayedAction
      orig(x, y, ...)
      for i = from + 1, #p.delayedAction do
        local e = p.delayedAction[i]
        if carries[e.action] and (num(e.arg5) or 0) == 0 then e.arg5 = strip end
      end
      strip = nil
    end end end
    local function plane(orig) return function(a, b, c, d, top, ...)
      local p = game()
      local from = #p.planes
      orig(a, b, c, d, top, ...)
      if (num(top) or 0) > 0 and __qm_h() ~= GAME then
        for i = from + 1, #p.planes do p.planes[i].y = p.planes[i].y + top end
      end
    end end
    -- For QuarterMaster's own planes: the top of the strip round a spot.
    function __qm_strip(y) return __qm_h() ~= GAME and num(y) and top_for(y) or 0 end

    -- Clouds and specks the camera has left above or below come in on the other side.
    local function weather(p)
      local y = num(p.screeny) or 0
      if y == 0 and __qm_h() == GAME then return end
      if p.bcModDarkClouds == 1 then
        for _, c in ipairs(type(p.clouds) == "table" and p.clouds or {}) do
          -- Round and round, so a jump of the camera leaves them as spread as they were.
          if c.y < y - 500 or c.y > y + GAME then c.y = y - 500 + (c.y - y + 500) % (GAME + 500) end
        end
      end
      if p.fluff == 1 then
        for _, f in ipairs(type(p.fluffBalls) == "table" and p.fluffBalls or {}) do
          if f.y < y or f.y > y + GAME then f.y = y + (f.y - y) % GAME end
        end
      end
    end

    -- The camera's moves, with the game's own acceleration.
    local function scroll(orig) return function(dt, ...)
      local p = game()
      local free = in_battle(p) and not own_view(p) and (__qm_h() ~= GAME or z ~= 1 or target ~= 1)
      if not free then
        if z ~= 1 and in_battle(p) then z, target = 1, 1 place(p.masterScreenx, p.masterScreeny) end
        return orig(dt, ...)
      end
      if M.cfg.scroll and (num(rawget(_G, "changeName")) or 0) == 0 then
        if love.keyboard.isDown("down", "s") then ymomentum = min(7, ymomentum + 0.3) end
        if love.keyboard.isDown("up", "w") then ymomentum = max(-7, ymomentum - 0.3) end
      end
      local x, y = p.masterScreenx, p.masterScreeny
      orig(dt, ...)
      -- The same speed on the screen at any zoom. What moved the camera besides (a click on the
      -- minimap) comes between frames, so x and y already have it.
      local speed = dt * (num(p.scrollSpeed) or 60) / z
      local to = y + ymomentum * speed
      place(x + xmomentum * speed, to)
      if abs(p.masterScreeny - to) > 0.001 then ymomentum = 0 end
      if z ~= target then
        local next_z = z + (target - z) * min(1, dt * 14)
        if abs(next_z - target) < 0.002 then next_z = target end
        zoom_to(next_z, anchor and anchor[1], anchor and anchor[2])
      end
      weather(p)
    end end

    -- A mod's own buttons, put in each time the game makes the battle's again.
    local function add_buttons()
      local list = rawget(_G, "buttons")
      if #M.buttons == 0 or type(list) ~= "table" or type(rawget(_G, "Button")) ~= "table" then return end
      local p = game()
      for _, t in ipairs(M.buttons) do
        local there = false
        for _, b in ipairs(list) do if b.label == t.id then there = true break end end
        local show = true
        if t.when then
          local ok, v = pcall(t.when)
          show = ok and v
        end
        if show and not there then
          local x, y = t.x, t.y
          if not t.map then x, y = x + p.screenx, y + p.screeny end
          local b = Button.new(x, y, t.w, t.h, t.id, "active", true, t.tip or "")
          b.qmMap = t.map == true
          list[#list + 1] = b
          local px, py = __qm_point(b)
          if px > b.X and px < b.X + b.width and py > b.Y and py < b.Y + b.height then mouseOverText = t.tip or "" end
        end
      end
    end

    function M.install()
      if M.installed or type(rawget(_G, "screenControl")) ~= "function" then return end
      M.installed = true
      wrap("screenControl", scroll)
      wrap("drawState0", function(orig) return function(...)
        -- A frame that failed half way left the bar's state.
        if held then game().screeny, held = held, nil end
        stage, phase = nil, nil
        orig(...)
        end_bar()
      end end)
      wrap("buttonEngine", function(orig) return function(...)
        phase = "map"
        orig(...)
        phase = nil
        if in_battle(game()) and rawget(_G, "pause") ~= 1 then
          for _, b in ipairs(type(rawget(_G, "buttons")) == "table" and buttons or {}) do if type(b) == "table" then level(b) end end
          add_buttons()
        end
      end end)
      wrap("iconClick", function(orig) return function(idz, ...)
        local p = game()
        local was = p.masterScreenx
        orig(idz, ...)
        if in_battle(p) and p.masterScreenx ~= was and (__qm_h() ~= GAME or z ~= 1) then
          local i = type(rawget(_G, "convertedId")) == "function" and convertedId(idz)
          local d = i and p.deployedTroops[i]
          if d and num(d.y) then M.look(d.x, d.y) end
        end
      end end)
      if feature("tall_maps") then
        for _, name in ipairs(STRIKES) do wrap(name, strike(name)) end
        for _, name in ipairs(PLANES) do wrap(name, plane) end
        wrap("createRandomBigTrench", dig)
        wrap("createParachute", function(orig) return function(a, b, c, d, top, ...)
          strip = (num(top) or 0) > 0 and __qm_h() ~= GAME and top or nil
          orig(a, b, c, d, top, ...)
          strip = nil
        end end)
      end
    end

    -- The pointer and the wheel, only once a mod asks for zoom, and from its first battle on:
    -- main.lua makes love's functions after the mods' Lua has loaded.
    local function install_zoom()
      M.install()
      if real or not (love and love.mouse) then return end
      real = { getX = love.mouse.getX, getY = love.mouse.getY, getPosition = love.mouse.getPosition }
      love.mouse.getPosition = function()
        local x, y = real.getPosition()
        if turned() then return seen_as(x, y) end
        return x, y
      end
      love.mouse.getX = function() return (love.mouse.getPosition()) end
      love.mouse.getY = function() return (select(2, love.mouse.getPosition())) end
      local function on_the_map(name)
        local orig = love[name]
        if type(orig) ~= "function" then return end
        love[name] = function(...)
          local was = phase
          phase = "map"
          local a = orig(...)
          phase = was
          return a
        end
      end
      on_the_map("update")
      on_the_map("keypressed")
      for _, name in ipairs({ "mousepressed", "mousereleased" }) do
        local orig = love[name]
        if type(orig) == "function" then
          love[name] = function(x, y, ...)
            phase = "map"
            if turned() then x, y = seen_as(x, y) end
            local a = orig(x, y, ...)
            phase = nil
            return a
          end
        end
      end
      -- The game's cards, summaries and menus over a battle: clicked where they are drawn.
      local over = package.loaded["includes/sessionServices"]
      for _, name in ipairs({ "mousepressed", "mousereleased" }) do
        local orig = type(over) == "table" and over[name]
        if type(orig) == "function" then
          over[name] = function(x, y, ...)
            local was = phase
            if turned() then x, y = real.getPosition() end
            phase = "screen"
            local a = orig(x, y, ...)
            phase = was
            return a
          end
        end
      end
      local wheel = love.wheelmoved
      love.wheelmoved = function(dx, dy, ...)
        if zooms() and M.cfg.zoom.wheel and rawget(_G, "pause") ~= 1 and (num(dy) or 0) ~= 0 then
          local least, most = limits()
          target = max(least, min(most, target * M.cfg.zoom.step ^ dy))
          if abs(target - 1) < 0.04 then target = max(least, min(most, 1)) end
          anchor = { real.getPosition() }
          return
        end
        if wheel then return wheel(dx, dy, ...) end
      end
      -- A click tests its button against the pointer: the real one for the bar's.
      if type(rawget(_G, "Button")) == "table" and type(Button.new) == "function" then
        local new = Button.new
        Button.new = function(...)
          local b = new(...)
          local click = b.click
          b.click = function(label)
            if z == 1 then return click(label) end
            local was = phase
            phase = on_map(b) and "map" or "screen"
            click(label)
            phase = was
          end
          return b
        end
      end
    end

    function M.configure(t)
      if type(t) ~= "table" then return false end
      if t.scroll ~= nil then M.cfg.scroll = t.scroll ~= false end
      if t.zoom == false then M.cfg.zoom, target = nil, 1
      elseif t.zoom ~= nil then
        local c = t.zoom == true and {} or t.zoom
        if type(c) ~= "table" then warn("configure: zoom is a table with min, max, step, start, wheel and beyond, or false") return false end
        local least, most, step, start = num(c.min) or 0.5, num(c.max) or 2, num(c.step) or 1.2, num(c.start) or 1
        if least < 0.1 or most > 8 or least > most or step <= 1 or start < least or start > most then
          warn("configure: zoom needs min (0.1 or more), max (up to 8, no less than min), step (over 1) and start (between them)")
          return false
        end
        if not feature("camera") then warn("configure: zoom needs \"camera\" in the mod's qm_features") return false end
        M.cfg.zoom = { min = least, max = most, step = step, start = start, wheel = c.wheel ~= false, beyond = c.beyond == true }
        if M.installed or in_battle(game()) then install_zoom() end
      end
      return true
    end

    -- A mod's interface --------------------------------------------------------------------------
    local function take(where, fn, owner)
      if type(fn) ~= "function" then warn("on_" .. where .. " needs a function") return nil end
      if not hooked() then warn("on_" .. where .. " needs \"camera\" in the mod's qm_features") return nil end
      if in_battle(game()) then M.install() end
      local list = M.drawers[where]
      list[#list + 1] = { fn = fn, owner = owner }
      return fn
    end
    function M.on_screen(fn, owner) return take("screen", fn, owner) end
    function M.on_map(fn, owner) return take("map", fn, owner) end
    function M.button(t, owner)
      if type(t) ~= "table" or type(t.id) ~= "string" or not (num(t.x) and num(t.y) and num(t.w) and num(t.h)) then
        warn("button needs id, x, y, w and h")
        return false
      end
      if in_battle(game()) then M.install() end
      M.remove_button(t.id)
      M.buttons[#M.buttons + 1] = { id = t.id, x = t.x, y = t.y, w = t.w, h = t.h, tip = t.tip, map = t.map == true, when = t.when, owner = owner }
      if type(t.on_click) == "function" then
        local click = t.on_click
        rawset(_G, t.id .. "Button", function() buttoned = 1 return click() end)
      end
      return true
    end
    function M.remove_button(id)
      for i = #M.buttons, 1, -1 do if M.buttons[i].id == id then table.remove(M.buttons, i) return true end end
      return false
    end
    function M.off(owner)
      local n = 0
      for _, list in ipairs({ M.drawers.screen, M.drawers.map, M.buttons }) do
        for i = #list, 1, -1 do if list[i].owner == owner or list[i].fn == owner then table.remove(list, i) n = n + 1 end end
      end
      return n
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("map_type_built", function()
        local p = game()
        if p then p.qmSpread = nil end
        -- Trench mode digs its lines right after, before the battle starts.
        if feature("tall_maps") then M.install() end
      end, "qm:camera")
      E.on("battle_start", function()
        if not hooked() then return end
        M.install()
        if M.cfg.zoom then install_zoom() end
        local p = game()
        mid, looked, held, strip = nil, -1, nil, nil
        z, target, anchor = 1, 1, nil
        if not p then return end
        -- The game's enemies of a new battle, put down before the map was: over all of it.
        if __qm_h() ~= GAME and not p.qmSpread then
          p.qmSpread = true
          for _, d in ipairs(type(p.deployedTroops) == "table" and p.deployedTroops or {}) do
            local placed = d.qmSpawnZone or d.qmHold or d.qmPlan or (type(d.qmWave) == "string" and d.qmWave:find("^garrison:"))
            if d.faction == "axis" and d.dead ~= 1 and not placed and (num(d.y) or 0) <= GAME then
              d.y = 10 + randNbr(__qm_h() - 30)
              d.targety = d.y
            end
          end
        end
        ymomentum = 0
        if not own_view(p) then
          place(num(p.masterScreenx) or 0, num(p.masterScreeny) or 0)
          if M.cfg.zoom and M.cfg.zoom.start ~= 1 then M.set_zoom(M.cfg.zoom.start) end
        elseif (num(p.masterScreeny) or 0) ~= 0 then p.masterScreeny, p.screeny = 0, 0 end
      end, "qm:camera")
    end
  end
end
