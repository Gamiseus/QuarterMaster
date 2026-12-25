-- QuarterMaster: the game's menus, shared by mods (QM.UI)
-- The game draws a menu page in one place and makes its buttons in another. Several mods that each
-- wrap those lose each other's clicks. QM.UI is one stack per page: the mod loaded last draws it,
-- and clicks, keys and the wheel go only to whoever is on the screen.
--   QM.UI.replace(mod, page, draw[, { press, release, wheel, key }])
--       draw(below, ...) draws the page (a name, or a list of them). below(...) draws what would be
--       there without this mod. Returning false leaves the page to it. One that fails is dropped
--       for that page, with a line in the log.
--   QM.UI.over(mod, page, draw)       draws on top of a page, whoever draws it; "*" is every page
--   QM.UI.part(mod, name, draw), QM.UI.draw_part(name, ...)
--       a piece of a page: a mod draws it, and every page that has one asks for it. "letter" is the
--       paper of a letter home: draw(soldier, x, y, w, h)
--   QM.UI.theme(mod, { colors, panel, button, link, frame, tip, dress, pages })
--       the look of what the helpers below draw, for every mod's pages; the game's own unless set
--   QM.UI.screen()                    the page on the screen, by name; nil in a battle
--   Helpers: colors, font, text, paragraph, panel, button, link, row, bar, picture, frame, tip, ask,
--       behind, cover, hit, inside, at, place, shown
-- Nothing of the game is wrapped until a mod registers something.
do
  _G.QM = _G.QM or {}
  if not _G.QM.UI then
    local U = { L = 40, R = 1240, TOP = 92, BOTTOM = 640 }
    _G.QM.UI = U

    -- Looked up at each call: QuarterMaster and mods wrap some of these.
    local g = setmetatable({}, { __index = function(_, k) return love.graphics[k] end })
    local function G(name) return rawget(_G, name) end
    local function module(name) return package.loaded["includes/" .. name] end
    local function warn(msg, mod)
      if _G.QM.Log then _G.QM.Log.warn("UI", msg, nil, mod) else print("[QM][UI] " .. msg) end
    end

    -- ---- which page is on the screen --------------------------------------------------------
    local NAMES = { "main", "career", "squad", "won", "lost", "briefing", "ability", "options", "demo",
      "classic_debrief", "first_visit", "credits", "classic", "war_won", "war_lost", "options", "reset",
      "memorial", "difficulty", "trench_debrief", "records", "mazocore", [24] = "trench", [25] = "trench",
      [26] = "trench", [27] = "trench", [28] = "mods", [88] = "mode" }
    U.PAGES = { "main", "first_visit", "career", "squad", "options", "difficulty", "reset", "credits", "mods",
      "briefing", "ability", "won", "lost", "war_won", "war_lost", "demo", "memorial", "letter", "classic",
      "classic_debrief", "records", "mazocore", "trench", "trench_deck", "trench_book", "trench_supply",
      "trench_debrief", "pause", "pause_options", "keyboard", "mode" }
    local known = { ["*"] = true }
    for _, n in ipairs(U.PAGES) do known[n] = true end

    function U.screen()
      local p, page = G("player"), G("menuPage")
      if type(p) ~= "table" then return nil end
      if p.gameState == 0 then
        local pause, scenes = module("pauseMenu"), _G.QM.Scenes
        if not (pause and pause.active()) then return scenes and scenes.page() end
        -- The game draws its keyboard map with the battle: it is a page once a mod draws it.
        if G("keyBoardShow") == 1 then return (U.registered.replace.keyboard or U.registered.over.keyboard) and "keyboard" or nil end
        return pause.inOptions() and "pause_options" or "pause"
      end
      local view = G("MemorialView")
      if view and view.reading() then return "letter" end
      local trench = module("trenchMenu")
      if trench then
        for key, name in pairs({ page = "trench", deckPage = "trench_deck", bookPage = "trench_book", supplyPage = "trench_supply" }) do
          if trench[key] == page then return name end
        end
      end
      local own = _G.QM.Menu and _G.QM.Menu.customPages and _G.QM.Menu.customPages[page]
      if own then return tostring(own.modId) .. ":" .. tostring(own.id) end
      if _G.QM.Scenes and page == _G.QM.Scenes.PAGE then return _G.QM.Scenes.page() end
      if page == 20 and not TrenchFeatures.active(p) then return nil end
      return NAMES[page]
    end
    -- The game acts on these where the mouse is pressed, not through its list of buttons.
    local PRESSED = { records = true, trench = true, trench_deck = true, trench_book = true, trench_supply = true, trench_debrief = true }

    -- ---- what mods registered ---------------------------------------------------------------
    local claims, overs, parts, themes, told = {}, {}, {}, {}, {}
    local install
    U.registered = { replace = claims, over = overs, part = parts }

    local function check(what, mod, page, draw)
      if type(mod) ~= "string" or type(draw) ~= "function" then
        error("QM.UI." .. what .. "(mod id, name, function) expected", 3)
      end
      for _, name in ipairs(type(page) == "table" and page or { page }) do
        if what ~= "part" and not known[name] and not tostring(name):find(":", 1, true) then
          warn(what .. ": there is no page '" .. tostring(name) .. "'", mod)
        end
      end
    end
    -- The mods' places in the load order. One that isn't in it (a test's) comes after the rest.
    local places
    local function place_in_order(mod)
      if mod == "quartermaster" then return 0 end
      if not places then
        places = {}
        local ok, qm = pcall(require, "qm")
        local source = ok and type(qm) == "table" and qm.about
        local read = type(source) == "string" and (loadstring or load)(source, "=qm.about")
        local ran, about = pcall(read or function() end)
        for i, m in ipairs(ran and type(about) == "table" and about.mods or {}) do places[m.id] = i end
      end
      return places[mod] or math.huge
    end
    local function insert(list, entry)
      local at, place = #list + 1, place_in_order(entry.mod)
      while at > 1 and place_in_order(list[at - 1].mod) > place do at = at - 1 end
      table.insert(list, at, entry)
    end
    local function add(list, page, entry)
      for _, name in ipairs(type(page) == "table" and page or { page }) do
        list[name] = list[name] or {}
        -- Registering again takes the place of the mod's earlier one.
        for i = #list[name], 1, -1 do if list[name][i].mod == entry.mod then table.remove(list[name], i) end end
        insert(list[name], setmetatable({ page = name }, { __index = entry }))
      end
      if U.ready then install() end
    end
    function U.replace(mod, page, draw, input)
      check("replace", mod, page, draw)
      input = input or {}
      add(claims, page, { mod = mod, draw = draw, press = input.press, release = input.release, wheel = input.wheel, key = input.key })
    end
    --- The page of mods' game modes (modes_runtime.lua): drawn as if the game had it, under mods'.
    function U._mode_page(draw, key)
      claims.mode = claims.mode or {}
      table.insert(claims.mode, 1, { mod = "quartermaster", page = "mode", draw = draw, key = key })
      if U.ready then install() end
    end
    function U.over(mod, page, draw)
      check("over", mod, page, draw)
      add(overs, page, { mod = mod, draw = draw })
    end
    function U.part(mod, name, draw)
      check("part", mod, name, draw)
      add(parts, name, { mod = mod, draw = draw })
    end
    --- The mod whose drawing of a page would be asked first, or nil for the game's.
    function U.drawn_by(page)
      local list = claims[page] or {}
      for i = #list, 1, -1 do if not list[i].broken then return list[i].mod end end
    end

    -- ---- what can be clicked ----------------------------------------------------------------
    -- A page names its buttons while it is drawn, so a click finds what the player sees. `shown` is
    -- the page last drawn: its name, the mods that drew it, whether the game did, and its buttons.
    local shown, hits, drawing, blocked, under, tip = nil, {}, false, false, nil, nil
    local moved, grabbed = {}, {}

    --- Whether the mouse is on a box.
    function U.inside(x, y, w, h)
      if blocked then return false end
      local mx, my = love.mouse.getPosition()
      local on = mx >= x and mx < x + w and my >= y and my < y + h
      if on then under = { x, y, w, h } end
      return on
    end
    --- One button; whether the mouse is on it. more: `run`, what a click does; `id`, the game's label
    --- for it (a click then calls the game's own <id>Button); `at`, the place { x, y } the game's page
    --- has it at; `inert`, a button that only lights up.
    function U.hit(x, y, w, h, more)
      if not blocked then hits[#hits + 1] = { x = x, y = y, w = w, h = h, more = more or {} } end
      return U.inside(x, y, w, h)
    end
    --- The button at a place, the last drawn first: what `more` was, or nil.
    local function found(x, y)
      for i = #hits, 1, -1 do
        local b = hits[i]
        if x >= b.x and x < b.x + b.w and y >= b.y and y < b.y + b.h then return b end
      end
    end
    function U.at(x, y) local b = found(x, y) return b and b.more end
    --- Moves one of the game's own button places ({ x, y, w, h }) while this page is shown.
    function U.place(b, x, y, w, h)
      if not moved[b] then moved[b] = { b.x, b.y, b.w, b.h } end
      b.x, b.y, b.w, b.h = x, y, w, h
    end
    local function put_back()
      for b, was in pairs(moved) do b.x, b.y, b.w, b.h, moved[b] = was[1], was[2], was[3], was[4], nil end
    end

    local function nothing() end
    --- The page's buttons as the game's Button objects.
    local function register(from)
      for i = from or 1, #hits do
        local h = hits[i]
        local id = h.more.id or h.more.run and "qm_ui_" .. i
        if id then
          local b = Button.new(h.x, h.y, h.w, h.h, id, "active", true, "")
          if h.more.inert or h.more.run then b.click = nothing end
          buttons[#buttons + 1] = b
        end
      end
    end
    local function live(page)
      return U.drawn_by(page) ~= nil
    end
    --- Whether the page last drawn is this one and has the game's own drawing in it.
    function U._game_drew(page) return shown ~= nil and shown.page == page and shown.game end
    --- Whether a mod's page, with buttons of its own, stands in for the game's.
    local function owns(page) return shown and shown.page == page and not shown.game and shown.own > 0 end
    --- The game's making of a page's buttons, or the page's own.
    local function buttons_of(page, game, ...)
      if owns(page) then return register() end
      -- Not drawn yet: the game's places would answer for a page nobody has seen.
      if live(page) and not (shown and shown.page == page) then return end
      game(...)
      if shown and shown.page == page then register() end
    end

    -- ---- drawing a page ---------------------------------------------------------------------
    local function trace(e) return debug and debug.traceback and debug.traceback(tostring(e), 2) or tostring(e) end
    --- Runs `f` and puts the graphics back as they were, whatever happens.
    local function guarded(f, ...)
      local depth = g.getStackDepth()
      g.push("all")
      local ok, r = xpcall(f, trace, ...)
      while g.getStackDepth() > depth do g.pop() end
      return ok, r
    end
    local function plain_state()
      g.origin()
      g.setScissor()
      g.setLineStyle("smooth")
      g.setLineWidth(1)
    end
    local function run(entry, ...)
      local n, was = #hits, blocked
      local args = { n = select("#", ...), ... }
      local ok, r = guarded(function() plain_state() return entry.draw(unpack(args, 1, args.n)) end)
      blocked = was
      if ok and r ~= false then return true end
      for i = #hits, n + 1, -1 do hits[i] = nil end
      if not ok then
        entry.broken = true
        warn(entry.mod .. "'s " .. entry.page .. " failed, so it is left out: " .. tostring(r), entry.mod)
      end
      return false
    end

    local function active_theme() return themes[#themes] end
    local function dressed(page, game, ...)
      local t = active_theme()
      if t and t.dress and not t.broken then
        for _, name in ipairs(t.pages or {}) do
          if name == page or name == "*" or name == "screens" and page:find(":", 1, true) then
            local args = { n = select("#", ...), ... }
            local ok, err = guarded(function() t.dress(function() game(unpack(args, 1, args.n)) end, page) end)
            if ok then return end
            t.broken = true
            warn(t.mod .. "'s look for " .. page .. " failed: " .. tostring(err), t.mod)
          end
        end
      end
      return game(...)
    end

    --- The page `name`, by the top mod that draws it, down to the game's own.
    local function level(name, i, game, ...)
      local list = claims[name] or {}
      while i > 0 do
        local c, args = list[i], { n = select("#", ...), ... }
        local next_i = i - 1
        if not c.broken then
          local function below(...)
            if select("#", ...) > 0 then return level(name, next_i, game, ...) end
            return level(name, next_i, game, unpack(args, 1, args.n))
          end
          local at = #shown.by + 1
          table.insert(shown.by, at, c)
          if run(c, below, ...) then return end
          for k = #shown.by, at, -1 do shown.by[k] = nil end
          shown.game = false
        end
        i = next_i
      end
      shown.game = true
      dressed(name, game, ...)
    end
    local popup
    local function paint(name, game, ...)
      put_back()
      hits, blocked, under, tip = {}, false, nil, nil
      shown = { page = name, by = {}, game = false }
      local list = claims[name]
      if list and #list > 1 and not told[name] then
        told[name] = true
        local who = {}
        for k, c in ipairs(list) do who[k] = c.mod end
        print("[QM][UI] the page '" .. name .. "' is replaced by " .. table.concat(who, ", ") .. ": the last one shows")
      end
      drawing = true
      level(name, list and #list or 0, game, ...)
      shown.own = #hits
      for _, key in ipairs({ name, "*" }) do
        for _, o in ipairs(overs[key] or {}) do if not o.broken then run(o, name) end end
      end
      if tip then guarded(popup, tip) end
      drawing = false
    end
    local function wanted(name)
      if not name then return false end
      if live(name) or overs[name] or overs["*"] then return true end
      local t = active_theme()
      return t ~= nil and t.dress ~= nil
    end
    --- Stands in for one of the game's page drawings.
    local function host(name, game, ...)
      if drawing or not wanted(name) then
        if not drawing then shown = nil put_back() end
        return game(...)
      end
      return paint(name, game, ...)
    end

    --- Draws the page `name` where the game has none (QM.Scenes over a battle), as U.screen names it then.
    U.stand_in = host

    --- A piece of a page. True if a mod drew it.
    function U.draw_part(name, ...)
      local list = parts[name] or {}
      for i = #list, 1, -1 do
        if not list[i].broken and run(list[i], ...) then return true end
      end
      return false
    end
    local function has_part(name)
      for _, p in ipairs(parts[name] or {}) do if not p.broken then return true end end
      return false
    end

    -- ---- the letter home --------------------------------------------------------------------
    local reader
    --- The soldier whose letter home is open.
    function U.letter() local v = G("MemorialView") return v and v.reading() and reader or nil end
    --- The game's letter page, with a mod's paper in place of its letter.
    local function letter_page(game, ...)
      local v, s = G("MemorialView"), U.letter()
      if not (s and has_part("letter")) then return game(...) end
      local reading, args = v.reading, { n = select("#", ...), ... }
      v.reading = function() return false end
      local ok, err = pcall(game, unpack(args, 1, args.n))
      v.reading = reading
      if not ok then error(err, 0) end
      g.push("all")
      plain_state()
      g.setColor(.035, .031, .02, .75)
      g.rectangle("fill", 0, 0, 1280, 720)
      g.pop()
      if not U.draw_part("letter", s, 277, 23, 726, 636) then return game(unpack(args, 1, args.n)) end
      g.push("all")
      if G("cardFont") then g.setFont(cardFont) end
      g.setColor(1, .96, .84)
      local browse = G("menuPage") == 18 or CampaignMemorial.missionCount() > 1
      g.printf((browse and "Left and Right to browse letters        " or "") .. "Click or Esc to close", 0, 676, 1280, "center")
      g.pop()
    end

    -- ---- the mouse and the keys -------------------------------------------------------------
    local NOWHERE = -1000
    local function ask(what, ...)
      for _, c in ipairs(shown.by) do
        if c[what] and not c.broken then
          local ok, a, b = pcall(c[what], ...)
          if not ok then
            c.broken = true
            warn(c.mod .. "'s " .. c.page .. " failed on a " .. what .. ", so it is left out: " .. tostring(a), c.mod)
          elseif a then return a, b end
        end
      end
    end
    --- Where the game is to see a press or a release, or nothing when it is dealt with.
    local function mouse(what, x, y, button)
      local a, b = ask(what, x, y, button)
      if a == true then return end
      if type(a) == "number" then return a, b end
      local h = found(x, y)
      if h and h.more.at then return h.more.at[1], h.more.at[2] end
      if PRESSED[shown.page] and owns(shown.page) then return NOWHERE, NOWHERE end
      return x, y
    end
    local function pressed(x, y, button)
      grabbed[button] = nil
      if not shown or shown.page ~= U.screen() then return x, y end
      local h = button == 1 and found(x, y)
      if h and h.more.run then grabbed[button] = h return end
      local nx, ny = mouse("press", x, y, button)
      if not nx then grabbed[button] = true end
      return nx, ny
    end
    local function released(x, y, button)
      local held = grabbed[button]
      grabbed[button] = nil
      if held then
        if rawget(_G, "selecting") ~= nil then selecting = false end
        if held == true then
          if shown and shown.page == U.screen() then ask("release", x, y, button) end
          return
        end
        local h = shown and shown.page == U.screen() and found(x, y)
        -- The same button: the page was drawn anew since the press.
        if h and h.more.run and h.x == held.x and h.y == held.y then
          local ok, err = pcall(h.more.run)
          if not ok then warn("a button of the page " .. shown.page .. " failed: " .. tostring(err), shown.by[1] and shown.by[1].mod) end
        end
        return
      end
      if not shown or shown.page ~= U.screen() then return x, y end
      return mouse("release", x, y, button)
    end

    -- ---- in the game's place ----------------------------------------------------------------
    -- Once, when main.lua has run or a mod registers later.
    install = function()
      if U.installed or not (next(claims) or next(overs) or next(parts) or #themes > 0) then return end
      local wrap = G("__qm_wrap") or function(name, make) _G[name] = make(_G[name]) end
      if type(G("drawState1")) ~= "function" or type(G("MainMenu")) ~= "table" then
        U.installed = true
        return warn("this version of the game has other menus: mods' pages are not shown")
      end
      U.installed = true
      local trench, pause, mazocore, records = module("trenchMenu"), module("pauseMenu"), module("mazocoreBriefing"), module("recordsUI")

      -- Most pages. Trench's four, Mazocore's and the pause menu's come from their own modules.
      local function in_trench(name) return name ~= nil and name ~= "trench_debrief" and name:find("^trench") ~= nil end
      wrap("drawState1", function(game) return function(...)
        local own = _G.QM.Page
        if own and own.redirect then own.redirect() end
        local name = U.screen()
        if not name or name == "mazocore" or in_trench(name) then
          if not name then shown = nil end
          return game(...)
        end
        if name == "letter" then return host(name, function(...) return letter_page(game, ...) end, ...) end
        return host(name, game, ...)
      end end)
      if trench then
        local game = trench.draw
        trench.draw = function(...)
          local name = U.screen()
          if not in_trench(name) then return game(...) end
          host(name, game, ...)
          -- The coins that fly to the counter belong to no page.
          local pay = module("trenchPayout")
          if pay and shown and shown.page == name and not shown.game then pay.draw(player) end
        end
      end
      if mazocore then
        local draw, at = mazocore.draw, mazocore.actionAt
        mazocore.draw = function(...) return host("mazocore", draw, ...) end
        mazocore.actionAt = function(x, y, ...)
          if not owns("mazocore") then return at(x, y, ...) end
          local b = U.at(x, y)
          return b and b.id and b.id:match("^mazocore_(.+)$")
        end
      end
      if records then
        local game = records.drawDebriefButton
        records.drawDebriefButton = function(...)
          if not (shown and shown.page == "classic_debrief" and not shown.game) then return game(...) end
        end
      end
      if pause then
        local game = pause.draw
        pause.draw = function(...)
          local name = U.screen()
          if not name then return game(...) end
          host(name, game, ...)
          -- The game made this page's buttons before it was drawn; its own list is filled anew.
          if owns(name) then
            for i = #buttons, 1, -1 do buttons[i] = nil end
            register()
          end
        end
      end

      -- The buttons.
      for _, name in ipairs({ "careerMenu", "squadMenu", "campaignBriefing", "optionsMenu", "classicMenu", "recordsUI", "modsMenu", "mazocoreBriefing" }) do
        local m = module(name)
        if m and type(m.buttons) == "function" then
          local game = m.buttons
          m.buttons = function(...)
            local page = U.screen()
            if not page then return game(...) end
            return buttons_of(page, game, ...)
          end
        end
      end
      local main = MainMenu.buttons
      MainMenu.buttons = function(...)
        main(...)
        local page = U.screen()
        if page ~= "main" and page ~= "first_visit" then return end
        if owns(page) then for i = #buttons, 1, -1 do buttons[i] = nil end end
        if shown and shown.page == page then register() end
      end
      wrap("buttonUpdateMenu", function(game) return function(...)
        local page = U.screen()
        if not page or page == "letter" or page:find("^trench") or MainMenu.active() then return game(...) end
        if not owns(page) then return buttons_of(page, game, ...) end
        buttons, butCpt = {}, 0
        register()
        mouseOverText, mnb2MouseOver, contextualText = "", "", ""
        mouseOverId, mouseOverId2, memorialId, trenchMouseOver, iconOn, conditionSelection, activeButton = -99, -99, -99, 0, 0, 0, 0
        local mx, my = love.mouse.getPosition()
        for _, b in ipairs(buttons) do
          if mx > b.X and mx < b.X + b.width and my > b.Y and my < b.Y + b.height then
            activeButton = 1
            memorialId = tonumber(tostring(b.label):match("^headStone_(%d+)$")) or -99
            break
          end
        end
      end end)

      -- The mouse, the wheel and the keys.
      local press, release, wheel, key = love.mousepressed, love.mousereleased, love.wheelmoved, love.keypressed
      love.mousepressed = function(x, y, button, ...)
        local nx, ny = pressed(x, y, button)
        if nx and press then return press(nx, ny, button, ...) end
      end
      love.mousereleased = function(x, y, button, ...)
        local nx, ny = released(x, y, button)
        if nx and release then return release(nx, ny, button, ...) end
      end
      love.wheelmoved = function(...)
        if shown and shown.page == U.screen() and ask("wheel", ...) then return end
        if wheel then return wheel(...) end
      end
      love.keypressed = function(...)
        if shown and shown.page == U.screen() and ask("key", ...) then return end
        if key then return key(...) end
      end
      local view = G("MemorialView")
      if view then
        local open = view.open
        view.open = function(id, ...)
          open(id, ...)
          if view.reading() then reader = player.cimetery[id] end
        end
      end
    end
    --- main.lua has run: the game's functions are all there.
    function U.start() U.ready = true install() end

    -- ---- the look ---------------------------------------------------------------------------
    -- Without a theme the helpers draw as the game's own menus do (includes/trenchUI).
    local function kit() return module("trenchUI") or require("includes/trenchUI") end
    local GAME = { colors = { back = { 14, 16, 14 }, panel = { 30, 33, 27 }, line = { 104, 99, 74 }, text = { 245, 234, 205 },
      label = { 188, 187, 161 }, dim = { 145, 146, 129 }, accent = { 146, 43, 32 }, link = { 234, 191, 107 }, bad = { 237, 135, 106 } } }
    local function set(c, a) g.setColor(c[1] / 255, c[2] / 255, c[3] / 255, a or 1) end
    local function print_at(s, x, y, w, f, c, align)
      g.setFont(f)
      set(c)
      g.printf(tostring(s), math.floor(x), math.floor(y), w, align or "left")
    end
    local function fit(s, w, size, plain)
      while size > 11 and kit().font(size, plain):getWidth(tostring(s)) > w do size = size - 1 end
      return kit().font(size, plain)
    end
    function GAME.panel(x, y, w, h, hot) kit().panel(x, y, w, h, nil, hot and kit().brass or nil) end
    function GAME.button(label, x, y, w, h, hot, state) kit().button(x, y, w, h, label, state == "main" and "gold" or state == "danger" and "red" or nil, state == "off") end
    function GAME.link(label, x, y, w, h, hot, state, size)
      local c = GAME.colors
      print_at(label, x, y + 5, w, kit().font(size), state == "off" and c.dim or (hot or state == "on") and c.text or c.link, "center")
      if hot or state == "on" then set(c.link) g.rectangle("fill", x + 8, y + h - 3, w - 16, 2) end
    end
    function GAME.frame(title, note)
      if MainMenu.panelBackdrop then MainMenu.panelBackdrop() else set(GAME.colors.back) g.rectangle("fill", 0, 0, 1280, 720) end
      module("menuChrome").header(title)
      if note then print_at(note, U.R - 400, 30, 400, kit().font(17), GAME.colors.label, "right") end
    end
    function GAME.tip(x, y, w, h) kit().panel(x, y, w, h, { 20, 22, 19, 250 }) end

    U.colors = setmetatable({}, { __index = function(_, k)
      local t = active_theme()
      return t and t.colors and t.colors[k] or GAME.colors[k]
    end })
    --- The theme's way to draw something; the game's when the theme has none or it fails.
    local function look(what, ...)
      local t = active_theme()
      if t and t[what] and not t.broken then
        local ok, err = guarded(t[what], ...)
        if ok then return end
        t.broken = true
        warn(t.mod .. "'s theme failed on a " .. what .. ": " .. tostring(err), t.mod)
      end
      guarded(GAME[what], ...)
    end
    function U.theme(mod, def)
      if type(mod) ~= "string" or type(def) ~= "table" then error("QM.UI.theme(mod id, table) expected", 2) end
      for i = #themes, 1, -1 do if themes[i].mod == mod then table.remove(themes, i) end end
      insert(themes, setmetatable({ mod = mod }, { __index = def }))
      if U.ready then install() end
    end

    function U.font(size, plain) return kit().font(size, plain) end
    --- One line, smaller where it would not fit in w. Returns the font it took.
    function U.text(s, x, y, w, size, color, align)
      local f = fit(s, w, size or 20)
      print_at(s, x, y, w, f, color or U.colors.text, align)
      return f
    end
    --- Text of several lines; returns where the next thing goes.
    function U.paragraph(s, x, y, w, size, color, align)
      local f = kit().font(size or 18)
      local _, lines = f:getWrap(tostring(s), w)
      print_at(s, x, y, w, f, color or U.colors.text, align)
      return y + #lines * f:getHeight()
    end
    function U.panel(x, y, w, h, hot) look("panel", x, y, w, h, hot) end
    --- A button in a box. more as for hit, and state: "main", "danger" or "off".
    function U.button(label, x, y, w, h, more)
      local state = more and more.state
      local hot = state ~= "off" and U.hit(x, y, w, h, more)
      look("button", label, x, y, w, h, hot, state)
      return hot
    end
    --- A word that is a button. x is its start, its end (align "right") or its middle ("center").
    --- more as for hit, and state: "on" for the one that is chosen, "off".
    function U.link(label, x, y, align, more, size)
      size = size or 25
      local f = kit().font(size)
      local w = f:getWidth(label)
      if align == "right" then x = x - w elseif align == "center" then x = x - w / 2 end
      local state = more and more.state
      local bx, by, bw, bh = x - 14, y - 5, w + 28, f:getHeight() + 10
      local hot = state ~= "off" and U.hit(bx, by, bw, bh, more)
      look("link", label, bx, by, bw, bh, hot, state, size)
      return hot, bx, bw
    end
    --- A name and its value on one line.
    function U.row(name, value, x, y, w, size)
      size = size or 20
      local vw = math.min(w * .7, kit().font(size):getWidth(tostring(value)) + 4)
      U.text(value, x + w - vw, y, vw, size, U.colors.text, "right")
      U.text(name, x, y, w - vw - 8, size, U.colors.label)
    end
    function U.bar(x, y, w, h, part)
      set({ 0, 0, 0 })
      g.rectangle("fill", x, y, w, h)
      set(U.colors.accent)
      g.rectangle("fill", x + 1, y + 1, (w - 2) * math.max(0, math.min(1, part == part and part or 0)), h - 2)
    end
    --- An image that fills a box, cut at its edges.
    function U.picture(image, x, y, w, h)
      local iw, ih = image:getDimensions()
      local k = math.max(w / iw, h / ih)
      g.push("all")
      g.setScissor(x, y, w, h)
      g.setColor(1, 1, 1)
      g.draw(image, x - (iw * k - w) / 2, y - (ih * k - h) / 2, 0, k, k)
      g.pop()
    end
    --- A page's background, its name, and the way back: what hit takes, or nothing for none.
    function U.frame(title, back, note)
      look("frame", title or "", note)
      if back then U.link("BACK", U.L, 673, "left", back) end
    end
    --- Words beside what the mouse is on: a title, a text, and { name, value } rows.
    function U.tip(title, body, rows, at)
      if not blocked then tip = { title or "", (tostring(body or ""):gsub("%s+", " ")), rows or {}, at or under } end
    end
    popup = function(words)
      local title, body, rows, at = words[1], words[2], words[3], words[4]
      if not at then return end
      plain_state()
      local w, f = 320, kit().font(17)
      local _, lines = f:getWrap(body, w - 28)
      local h = 52 + (body == "" and 0 or #lines * f:getHeight() + 4) + #rows * 24
      -- Beside the thing, on the side with more room; under a wide one, or over it. Never on it.
      local x, y = at[1] + at[3] + 10, at[2] + at[4] / 2 - h / 2
      if at[3] > 420 then
        x, y = love.mouse.getX() - w / 2, at[2] + at[4] + 8
        if y + h > 716 then y = at[2] - h - 8 end
      else
        if at[1] + at[3] / 2 > 640 then x = at[1] - w - 10 end
        y = math.max(U.TOP, math.min(U.BOTTOM - h, y))
      end
      x, y = math.floor(math.max(10, math.min(1270 - w, x))), math.floor(y)
      look("tip", x, y, w, h)
      local c = U.colors
      U.text(title, x + 14, y + 9, w - 28, 20, c.tip_text or c.text)
      if body ~= "" then print_at(body, x + 14, y + 38, w - 28, f, c.tip_body or c.label) end
      for i, r in ipairs(rows) do
        local ry = y + h - 10 - (#rows - i + 1) * 24
        U.text(r[1], x + 14, ry, 180, 17, c.dim)
        U.text(r[2], x + 100, ry, w - 114, 17, c.tip_text or c.text, "right")
      end
    end
    --- Draws f(...) with a list of buttons of its own, away from any page (QM.Hud's panels).
    --- Returns the buttons ({ x, y, w, h, more }), the tip it asked for, and an error or nil.
    function U._apart(f, ...)
      local was_hits, was_blocked, was_under, was_tip = hits, blocked, under, tip
      hits, blocked, under, tip = {}, false, nil, nil
      local ok, err = guarded(f, ...)
      local mine, words = hits, tip
      hits, blocked, under, tip = was_hits, was_blocked, was_under, was_tip
      return mine, words, not ok and tostring(err) or nil
    end
    --- Draws a tip: { title, text, { { name, value } ... }, { x, y, w, h } }, beside that box.
    function U._draw_tip(words) guarded(popup, words) end
    --- Draws `f` with nothing in it under the mouse: the page behind a question.
    function U.behind(f, ...)
      local was = blocked
      blocked = true
      f(...)
      blocked = was
    end
    --- Darkens what is drawn and takes its buttons away.
    function U.cover(alpha)
      blocked, hits = false, {}
      set({ 0, 0, 0 }, alpha or .72)
      g.rectangle("fill", 0, 0, 1280, 720)
    end
    --- A question over the page: its two answers are { label, what hit takes }, the safe one first.
    function U.ask(title, body, no, yes)
      U.cover()
      local w = 560
      local f, c = kit().font(20), U.colors
      local _, lines = f:getWrap(body, w - 80)
      local h = 150 + #lines * f:getHeight()
      local x, y = (1280 - w) / 2, math.floor((720 - h) / 2)
      look("tip", x, y, w, h)
      U.text(title, x + 15, y + 24, w - 30, 30, c.tip_text or c.text, "center")
      print_at(body, x + 40, y + 72, w - 80, f, c.tip_body or c.label, "center")
      U.link(no[1], x + 40, y + h - 52, "left", no[2])
      U.link(yes[1], x + w - 40, y + h - 52, "right", yes[2])
    end
    --- A text as it will be shown: with mods' replacements, in the player's language. For text that is
    --- cut up or measured before it is drawn.
    function U.shown(s)
      local strings, language = _G.QM.Strings, _G.QM.Language
      if strings and strings.apply then s = strings.apply(s) end
      return language and language.translate and language.translate(s) or s
    end
  end
end
