-- QuarterMaster: its page in the game's menus. The game's Mods button opens it while QuarterMaster
-- runs; without QuarterMaster the game's page shows how to get it. Part of the code QuarterMaster
-- adds at the end of main.lua, so it is there with or without a mod config.
-- Tabs, each while it has something: Settings (each mod's options), Operations (mods' cards),
-- Controls (keybinds), Mod pages (pages mods add); and About (QuarterMaster, the mods running,
-- and the game's guide).
-- The game's main menu calls a page through its module's table (open, buttons, draw, activate,
-- backAction, actions), so QuarterMaster sets those on includes/modsMenu's table. It is drawn
-- with the game's menu parts (includes/trenchUI, includes/menuChrome).
--   QM.Page.open(tab[, pageDef])  opens it on a tab ("settings", "operations", "controls",
--                                 "pages", "about"), or on a mod's page (also QM.Menu.page):
--                                 on that tab, or with no tab the one on screen (an
--                                 Operations card's page stays under Operations), else Mod
--                                 pages
--   QM.Page.shown(tab)            whether that tab is on screen
do
  _G.QM = _G.QM or {}
  local menu = _G.QM.Menu     -- nil while no mod running has a config, as is input
  local input = _G.QM.Input
  local mods = package and package.loaded and package.loaded["includes/modsMenu"]
  if _G.QM.Page or type(mods) ~= "table" or type(mods.draw) ~= "function" then return end
  local okUI, UI = pcall(require, "includes/trenchUI")
  local okChrome, Chrome = pcall(require, "includes/menuChrome")
  if not okUI or not okChrome then return end

  local game = { open = mods.open, buttons = mods.buttons, draw = mods.draw, activate = mods.activate,
    backAction = mods.backAction, actions = mods.actions }
  local P = { tab = nil, guide = false, view = nil, modPage = 1, cardPage = 1, listPage = 1, kbTabPage = 1 }
  _G.QM.Page = P
  if menu then menu.page = P end
  local g = love.graphics
  local text, font = UI.text, UI.font
  local white, black = { 249, 248, 242 }, { 0, 0, 0 }
  local row = { 30, 33, 27 }
  local BACK = "menu_closeMods"   -- the game's own id for leaving the page (its sound and Escape)

  local TABS = {
    { id = "settings", title = "SETTINGS", heading = "MOD SETTINGS",
      sub = "Each mod's options. A change is saved at once." },
    { id = "operations", title = "OPERATIONS", heading = "MOD OPERATIONS",
      sub = "Game modes and operations that mods add." },
    { id = "controls", title = "CONTROLS", heading = "CONTROLS",
      sub = "The game's keys and every mod's. Click a box, press the keys, then let go of them." },
    { id = "pages", title = "MOD PAGES", heading = "MOD PAGES",
      sub = "Briefings, notes and screens that mods add." },
    { id = "about", title = "ABOUT", heading = "QUARTERMASTER",
      sub = "The mod loader running this game, and the mods it loaded." },
  }
  local TAB = {}
  for _, t in ipairs(TABS) do TAB[t.id] = t end

  -- QuarterMaster's version and the mods running, in load order: Lua source in qm.about.
  local about
  local function aboutData()
    if about then return about end
    local ok, qm = pcall(require, "qm")
    local src = ok and type(qm) == "table" and qm.about
    local fn = type(src) == "string" and (loadstring or load)(src, "=qm.about")
    local okRun, info = false, nil
    if fn then okRun, info = pcall(fn) end
    about = okRun and type(info) == "table" and info or { mods = {} }
    return about
  end

  local function modName(modId)
    for _, m in ipairs(aboutData().mods or {}) do
      if m.id == modId then return m.name or modId end
    end
    local o = menu and menu.optionsByMod[modId]
    return o and o.name or modId or ""
  end

  local function click()
    local sfx = (rawget(_G, "weaponInspect1") and _G["weaponInspect" .. math.random(5)]) or rawget(_G, "clickSound")
    if sfx and type(sfx.clone) == "function" then
      local ok, c = pcall(sfx.clone, sfx)
      if ok and c then pcall(c.play, c) end
    end
  end

  local function clamp(v, lo, hi) return math.max(lo, math.min(hi, v)) end
  local function pagesOf(n, per) return math.max(1, math.ceil(n / per)) end

  -- Text in one line of width w: smaller first, then cut with dots.
  local function fit(str, w, size, plain)
    str = tostring(str or "")
    local f = font(size, plain)
    while size > 12 and f:getWidth(str) > w do
      size = size - 2
      f = font(size, plain)
    end
    if menu and menu.fitLine and f:getWidth(str) > w then str = menu.fitLine(f, str, w) end
    return str, f
  end

  local function stopCapture()
    if not input then return end
    input.capturingAction, input.capturingSlot = nil, 1
    input.heldKeys, input.capturedCombo, input.waitingForRelease = {}, {}, false
    input.pendingConflict = nil
  end

  -- The Operations cards. Mods' game modes (QM.Mode) are in the list with config.toml's; without a
  -- config they are all there is.
  local function operations()
    return menu and menu.menuButtons or _G.QM.Mode and _G.QM.Mode.operations and _G.QM.Mode.operations() or {}
  end

  local pageList
  local function has(tab)
    if tab == "about" then return true end
    if tab == "controls" then return input ~= nil end
    if tab == "operations" then return #operations() > 0 end
    if not menu then return false end
    if tab == "settings" then return menu.modList ~= nil and #menu.modList > 0 end
    if tab == "pages" then return #pageList() > 0 end
    return false
  end

  local function defaultTab()
    for _, t in ipairs({ "settings", "operations" }) do
      if has(t) then return t end
    end
    return "about"
  end

  function P.shown(tab)
    return mods.page ~= nil and menuPage == mods.page and not P.guide and P.tab == tab and P.view == nil
  end

  local function select(tab)
    if menu and menu.stopTyping then menu.stopTyping(true) end
    stopCapture()
    P.tab, P.view = tab, nil
  end

  -- Opens the page (on a tab, or on a mod's page) from anywhere.
  function P.open(tab, pageDef)
    -- The tab on screen now: a page opened from it (an Operations card's) stays under it.
    local here = menuPage == mods.page and not P.guide and P.tab or nil
    if menuPage ~= mods.page and type(game.open) == "function" then game.open() end
    menuPage = mods.page or menuPage
    mouseOverText = ""
    P.guide = false
    select(tab or P.tab or defaultTab())
    if tab == "settings" and menu then
      menu.openSubmenu = {}
      menu.optionsPageIndex = {}
    end
    if pageDef then P.tab, P.view = tab or here or "pages", pageDef end
  end

  ---------------------------------------------------------------------------------------------
  -- What is on the page this frame: the draws in order, and each clickable thing (its id, box,
  -- what a click does and its hint), for the game's buttons, the keyboard and the draw alike.
  local ops, items
  local rowHint   -- the hint of a row under the mouse that is no button itself

  local function paint(fn) ops[#ops + 1] = fn end
  local function hit(id, x, y, w, h, run, hint, draw)
    local it = { id = id, x = x, y = y, w = w, h = h, run = run, hint = hint }
    if run then items[#items + 1] = it end
    if draw then paint(function() draw(it) end) end
    return it
  end
  local function button(id, x, y, w, h, title, run, hint, kind)
    return hit(id, x, y, w, h, run, hint, function()
      UI.button(x, y, w, h, title, kind, run == nil)
    end)
  end
  local function panel(x, y, w, h) paint(function() UI.panel(x, y, w, h) end) end
  local function say(str, x, y, w, size, color, align, plain)
    paint(function()
      local s, f = fit(str, w, size, plain)
      text(s, x, y, w, f, color, align)
    end)
  end
  local function hovered(it)
    return UI.inside(it.x, it.y, it.w, it.h)
  end

  -- "< 2 / 3 >" for a list of pages; turn(delta).
  local function pager(id, x, y, page, pages, turn)
    if pages <= 1 then return end
    button(id .. "-prev", x, y, 44, 34, "<", page > 1 and function() turn(-1) end or nil, "The page before")
    say(page .. " / " .. pages, x + 50, y + 6, 80, 20, UI.cream, "center")
    button(id .. "-next", x + 136, y, 44, 34, ">", page < pages and function() turn(1) end or nil, "The page after")
  end

  ---------------------------------------------------------------------------------------------
  -- Settings: the mods down the left, the picked one's options in two columns.
  local function valueLabel(opt, v)
    if type(opt.labels) == "table" and type(opt.options) == "table" then
      for i, o in ipairs(opt.options) do
        if o == v and opt.labels[i] then return tostring(opt.labels[i]) end
      end
    end
    if v == nil then return "" end
    return tostring(v)
  end

  local function optionRow(modId, opt, n, x, y, w, h)
    local kind = opt.type or opt.option_type or "checkbox"
    if kind == "bool" then kind = "checkbox" end
    if kind == "stepper" then kind = "cycle" end
    local locked = menu.isOptionLocked(modId, opt)
    local value = menu.getOptionValue(modId, opt)
    local hint = opt.description or opt.label
    local typing = menu.typing and menu.typing.opt == opt
    local id = "qmm-opt-" .. n
    local controlW = 212
    local labelW = w - controlW - 24

    local function base(it)
      UI.rect(x, y, w, h, row, 215)
      if it and not locked and hovered(it) then UI.fade(x, y, w, h, UI.cream, 30) end
      UI.frame(x, y, w, h, UI.edge)
      local s, f = fit(tostring(opt.label or opt.id):upper(), labelW, 18)
      text(s, x + 12, y + (h - f:getHeight()) / 2 - (locked and 6 or 0), labelW, f, locked and UI.muted or UI.cream)
      if locked then text("LOCKED", x + 12, y + h - 17, labelW, font(12, true), UI.muted) end
    end

    local function set(v)
      if menu.typing then menu.stopTyping(true) end
      menu.setOptionValue(modId, opt, v)
      click()
    end

    if kind == "checkbox" then
      local on = value == true or value == 1
      local function toggle()
        if type(value) == "boolean" then set(not value) else set(on and 0 or 1) end
      end
      hit(id, x, y, w, h, not locked and toggle or nil, hint, function(it)
        base(it)
        UI.button(x + w - 84, y + 6, 72, h - 12, on and "ON" or "OFF", on and "gold" or nil, locked)
      end)
    elseif kind == "cycle" then
      local list = type(opt.options) == "table" and opt.options or {}
      local at = 1
      for i, o in ipairs(list) do if o == value then at = i break end end
      local function step(d)
        if #list > 0 then set(list[(at - 1 + d) % #list + 1]) end
      end
      paint(function() base(nil) end)
      local cx = x + w - controlW - 6
      if not locked then
        button(id .. "-prev", cx, y + 6, 32, h - 12, "<", function() step(-1) end, hint)
        button(id .. "-next", cx + controlW - 32, y + 6, 32, h - 12, ">", function() step(1) end, hint)
      end
      paint(function()
        local s, f = fit(valueLabel(opt, value), controlW - 76, 18)
        text(s, cx + 38, y + (h - f:getHeight()) / 2, controlW - 76, f, locked and UI.muted or white, "center")
      end)
    elseif kind == "slider" then
      -- One step is `step` (1) from `min`; the arrows stop at the ends.
      local lo, hi, by = tonumber(opt.min), tonumber(opt.max), tonumber(opt.step) or 1
      if by <= 0 then by = 1 end
      local now = tonumber(value) or lo or 0
      local from = lo or 0
      local function to(d)
        local at = (now - from) / by
        at = d > 0 and math.floor(at + 1e-6) + 1 or math.ceil(at - 1e-6) - 1
        -- As written in ten digits: 0.1 three times is 0.3.
        local v = tonumber(string.format("%.10g", from + at * by))
        return clamp(v, lo or -math.huge, hi or math.huge)
      end
      paint(function() base(nil) end)
      local cx = x + w - controlW - 6
      if not locked then
        button(id .. "-prev", cx, y + 6, 32, h - 12, "<", to(-1) < now and function() set(to(-1)) end or nil, hint)
        button(id .. "-next", cx + controlW - 32, y + 6, 32, h - 12, ">", to(1) > now and function() set(to(1)) end or nil, hint)
      end
      paint(function()
        local s, f = fit(string.format("%.10g", now), controlW - 76, 18)
        text(s, cx + 38, y + (h - f:getHeight()) / 2 - (lo and hi and 3 or 0), controlW - 76, f, locked and UI.muted or white, "center")
        if lo and hi and hi > lo then
          UI.rect(cx + 38, y + h - 12, controlW - 76, 4, UI.ink)
          UI.rect(cx + 38, y + h - 12, (controlW - 76) * clamp((now - lo) / (hi - lo), 0, 1), 4, locked and UI.muted or UI.brass)
        end
      end)
    elseif kind == "separator" then
      paint(function()
        local s, f = fit(tostring(opt.label or opt.id):upper(), w - 24, 18)
        text(s, x + 12, y + h - f:getHeight() - 8, w - 24, f, UI.brass)
        UI.rect(x, y + h - 4, w, 2, UI.edge)
        if opt.description and UI.inside(x, y, w, h) then rowHint = opt.description end
      end)
    elseif kind == "button" then
      paint(function() base(nil) end)
      local title = tostring(opt.button_text or opt.buttonText or "RUN"):upper()
      button(id, x + w - 160, y + 6, 148, h - 12, title, not locked and function()
        if menu.typing then menu.stopTyping(true) end
        click()
        menu.runHandler(modId, opt.onClick or opt.on_click)
      end or nil, hint, "gold")
    elseif kind == "submenu" then
      hit(id, x, y, w, h, not locked and function()
        if menu.typing then menu.stopTyping(true) end
        click()
        menu.openSubmenuPage(modId, opt.id)
      end or nil, hint, function(it)
        base(it)
        UI.button(x + w - 56, y + 6, 44, h - 12, ">", nil, locked)
      end)
    elseif kind == "text" then
      local bx, bw = x + w - controlW - 6, controlW
      hit(id, x, y, w, h, not locked and function()
        local was = menu.typing
        if was then
          menu.stopTyping(true)
          if was.opt == opt then return end
        end
        click()
        menu.startTyping(modId, opt)
      end or nil, hint, function(it)
        base(it)
        UI.rect(bx, y + 6, bw, h - 12, UI.ink)
        UI.frame(bx, y + 6, bw, h - 12, typing and UI.brass or UI.edge)
        local f = font(16, true)
        local shown = typing and menu.typing.text or (value ~= nil and tostring(value) or "")
        local color = locked and UI.muted or white
        if shown == "" and not typing then shown, color = tostring(opt.placeholder or ""), UI.muted end
        if typing then shown = menu.fitLine(f, shown .. "_", bw - 16, true) else shown = menu.fitLine(f, shown, bw - 16) end
        text(shown, bx + 8, y + (h - f:getHeight()) / 2, bw - 16, f, color)
      end)
    else
      paint(function() base(nil) end)
    end
  end

  local function settingsTab()
    local list = menu.modList or {}
    panel(38, 196, 300, 460)
    panel(358, 196, 884, 460)
    if #list == 0 then
      say("No mod running has settings.", 380, 220, 840, 22, UI.muted)
      return
    end
    if not list[menu.activeModIndex] then menu.activeModIndex = 1 end
    -- The mods, eight to a page.
    local per = 8
    local pages = pagesOf(#list, per)
    P.modPage = clamp(P.modPage, 1, pages)
    for k = 1, per do
      local i = (P.modPage - 1) * per + k
      local id = list[i]
      if not id then break end
      local data = menu.optionsByMod[id]
      local name = data and data.name or id
      local picked = i == menu.activeModIndex
      button("qmm-mod-" .. k, 50, 208 + (k - 1) * 50, 276, 42, (fit(name:upper(), 250, 19)), function()
        if menu.typing then menu.stopTyping(true) end
        menu.activeModIndex = i
        menu.openSubmenu[id] = nil
        click()
      end, "Show " .. name .. "'s settings", picked and "gold" or nil)
    end
    pager("qmm-mods", 98, 612, P.modPage, pages, function(d) P.modPage = P.modPage + d click() end)

    -- The picked mod: where in its submenus, and its options.
    local modId = list[menu.activeModIndex]
    local data = menu.optionsByMod[modId]
    local path = {}
    local cur = menu.currentSubmenu(modId)
    while cur ~= nil and #path < 16 do
      local sub
      for _, o in ipairs(data.options or {}) do if o.id == cur then sub = o end end
      if not sub then break end
      table.insert(path, 1, tostring(sub.label or sub.id):upper())
      cur = sub.submenu
    end
    say((data.name or modId):upper(), 380, 208, 560, 24, UI.brass)
    if #path > 0 then
      say(table.concat(path, "   >   "), 380, 238, 700, 15, UI.muted, "left", true)
      button("qmm-up", 1098, 206, 130, 36, "<  UP", function()
        if menu.typing then menu.stopTyping(true) end
        menu.closeSubmenuPage(modId)
        click()
      end, "Back to the page this one sits on")
    end
    local rows, page, pages2 = menu.getPagedOptions(modId)
    if #rows == 0 then
      say("No settings shown here now.", 380, 270, 840, 20, UI.muted)
    end
    local perColumn = menu.OPTION_ROWS or 7
    for n, opt in ipairs(rows) do
      local col = math.floor((n - 1) / perColumn)
      local r = (n - 1) % perColumn
      optionRow(modId, opt, n, 372 + col * 436, 262 + r * 50, 420, 44)
    end
    pager("qmm-opts", 710, 612, page, pages2, function(d)
      if menu.typing then menu.stopTyping(true) end
      menu.turnOptionsPage(modId, d)
      click()
    end)
  end

  ---------------------------------------------------------------------------------------------
  -- Operations: the cards, four to a page, drawn as the game's mode cards.
  local function operationsTab()
    local cards = operations()
    if #cards == 0 then
      panel(38, 196, 1204, 460)
      say("No mod running adds a game mode or an operation.", 60, 220, 1160, 22, UI.muted)
      return
    end
    local per = 4
    local pages = pagesOf(#cards, per)
    P.cardPage = clamp(P.cardPage, 1, pages)
    for k = 1, per do
      local c = cards[(P.cardPage - 1) * per + k]
      if not c then break end
      local x, y, w, h = 38 + (k - 1) * 306, 196, 286, 404
      hit("qmm-card-" .. k, x, y, w, h, function()
        click()
        mouseOverText = ""
        if c.onClick then menu.call(c.modId or "global", "card " .. tostring(c.id), false, c.onClick) end
      end, c.description or c.subtitle or c.title, function(it)
        local hot = hovered(it)
        UI.panel(x, y, w, h)
        local ix, iy, iw, ih = x + 12, y + 12, w - 24, 256
        UI.rect(ix, iy, iw, ih, UI.ink)
        local img = c.iconImage
        if img then
          local sw, sh = img:getWidth(), img:getHeight()
          local s = math.max(iw / sw, ih / sh)
          g.setScissor(ix, iy, iw, ih)
          g.setColor(1, 1, 1, 1)
          g.draw(img, ix + iw / 2, iy + ih / 2, 0, s, s, sw / 2, sh / 2)
          g.setScissor()
        else
          local s, f = fit(modName(c.modId), iw - 24, 18, true)
          text(s, ix + 12, iy + ih / 2 - 10, iw - 24, f, UI.muted, "center")
        end
        UI.fade(ix, iy + ih, iw, -ih / 2, black, 120)
        UI.frame(ix, iy, iw, ih, UI.edge)
        local s, f = fit(tostring(c.title or c.id):upper(), w - 24, 28)
        text(s, x + 12, y + 282, w - 24, f, hot and UI.brass or white, "center")
        if c.subtitle then
          text(c.subtitle, x + 16, y + 326, w - 32, font(16, true), UI.cream, "center")
        end
        if hot then UI.frame(x - 1, y - 1, w + 2, h + 2, UI.brass) end
      end)
    end
    pager("qmm-cards", 550, 614, P.cardPage, pages, function(d) P.cardPage = P.cardPage + d click() end)
  end

  ---------------------------------------------------------------------------------------------
  -- Controls: the groups of keys along the top, then each action with its two keys.
  local function controlsTab()
    if not input then
      panel(38, 196, 1204, 460)
      say("Keybinds are not loaded.", 60, 220, 1160, 22, UI.muted)
      return
    end
    local tabs = input.getVisibleTabs()
    local found = false
    for _, t in ipairs(tabs) do if t == input.activeTab then found = true end end
    if not found then input.activeTab = tabs[1] or "vanilla" end
    local conflict = input.pendingConflict

    -- The groups, six to a page.
    local per = 6
    local tpages = pagesOf(#tabs, per)
    P.kbTabPage = clamp(P.kbTabPage, 1, tpages)
    for k = 1, per do
      local key = tabs[(P.kbTabPage - 1) * per + k]
      if not key then break end
      local name = input.tabNames[key] or key:upper()
      button("qmm-kbtab-" .. k, 38 + (k - 1) * 172, 196, 164, 38, (fit(name:upper(), 150, 16)), not conflict and function()
        input.activeTab, input.pageIndex = key, 1
        stopCapture()
        click()
      end or nil, "Show " .. name, input.activeTab == key and "gold" or nil)
    end
    if tpages > 1 then
      button("qmm-kbtabs-prev", 1080, 196, 44, 38, "<", (not conflict and P.kbTabPage > 1) and function() P.kbTabPage = P.kbTabPage - 1 click() end or nil)
      button("qmm-kbtabs-next", 1130, 196, 44, 38, ">", (not conflict and P.kbTabPage < tpages) and function() P.kbTabPage = P.kbTabPage + 1 click() end or nil)
    end
    button("qmm-kb-reset", 1034, 134, 208, 40, "RESET THIS GROUP", not conflict and function()
      stopCapture()
      input.resetTab(input.activeTab)
      click()
    end or nil, "Put this group's keys back to their defaults")

    panel(38, 244, 1204, 412)
    say("ACTION", 56, 254, 300, 16, UI.muted)
    say("FIRST KEY", 600, 254, 220, 16, UI.muted, "center")
    say("SECOND KEY", 830, 254, 220, 16, UI.muted, "center")

    local list = {}
    for _, act in ipairs(input.actions) do
      if act.tab == input.activeTab then list[#list + 1] = act end
    end
    local rowsPer = 9
    input.visibleRows = rowsPer
    local pages = pagesOf(#list, rowsPer)
    input.pageIndex = clamp(input.pageIndex or 1, 1, pages)
    for r = 1, rowsPer do
      local act = list[(input.pageIndex - 1) * rowsPer + r]
      if not act then break end
      local y = 280 + (r - 1) * 36
      paint(function()
        UI.rect(50, y, 1180, 32, row, 200)
        local about = act.description
        if about == "" then about = nil end
        local s, f = fit(tostring(act.name or act.id), 360, about and 15 or 17)
        text(s, 60, about and y - 1 or y + (32 - f:getHeight()) / 2, 360, f, UI.cream)
        if about then
          -- Cut to the row here, whole in the hint.
          local d, df = fit(about, 360, 12, true)
          text(d, 60, y + 17, 360, df, UI.muted)
          if UI.inside(50, y, 540, 32) then rowHint = about end
        end
        local c, cf = fit(tostring(act.category or ""):upper(), 150, 13, true)
        text(c, 430, y + (32 - cf:getHeight()) / 2, 150, cf, UI.muted)
      end)
      for slot = 1, 2 do
        local capturing = input.capturingAction == act.id and input.capturingSlot == slot
        local label
        if capturing then
          if input.waitingForRelease and #input.capturedCombo > 0 then
            label = "LET GO: " .. input.formatKey(input.buildComboString(input.capturedCombo))
          else
            label = "PRESS KEYS"
          end
        else
          label = input.formatKey(slot == 1 and act.primaryKey or act.secondaryKey)
        end
        button("qmm-bind" .. slot .. "-" .. r, slot == 1 and 600 or 830, y, 220, 32, (fit(label, 200, 16)), not conflict and function()
          click()
          if capturing then
            stopCapture()
          else
            stopCapture()
            input.capturingAction, input.capturingSlot = act.id, slot
          end
        end or nil, slot == 1 and "Set the first key (Esc clears it)" or "Set the second key (Esc clears it)", capturing and "gold" or nil)
      end
      button("qmm-kbreset-" .. r, 1060, y, 100, 32, "RESET", not conflict and function()
        input.resetAction(act.id)
        click()
      end or nil, "Put this action's keys back to their defaults")
      if act.overrideConflict then say("SHARED", 1166, y + 8, 60, 14, UI.brass) end
    end
    pager("qmm-kbrows", 550, 616, input.pageIndex, pages, function(d)
      input.pageIndex = clamp(input.pageIndex + d, 1, pages)
      click()
    end)

    if conflict then
      local act = input.actionMap[conflict.actionId]
      local other = input.actionMap[conflict.conflictingId]
      paint(function()
        UI.rect(0, 0, 1280, 720, black, 190)
        UI.panel(360, 244, 560, 230)
        text("KEY ALREADY IN USE", 384, 262, 512, font(28), UI.rust)
        text(string.format("%s is already set for %s. Use it for %s instead, keep it for both, or leave it?",
          input.formatKey(conflict.newKey), other and other.name or "another action", act and act.name or "this action"),
          384, 306, 512, font(18, true), UI.cream)
      end)
      button("qmm-conf-replace", 384, 412, 160, 40, "USE IT HERE", function()
        input.clearBindingSlot(conflict.conflictingId, conflict.conflictingSlot)
        input.setBindingSlot(conflict.actionId, conflict.slot, conflict.newKey, false)
        input.pendingConflict = nil
        click()
      end, "Take the key from the other action", "gold")
      button("qmm-conf-both", 554, 412, 160, 40, "KEEP BOTH", function()
        input.setBindingSlot(conflict.actionId, conflict.slot, conflict.newKey, true)
        input.pendingConflict = nil
        click()
      end, "Both actions answer to the key")
      button("qmm-conf-cancel", 724, 412, 172, 40, "LEAVE IT", function()
        input.pendingConflict = nil
        click()
      end, "Keep the keys as they were")
    end
  end

  ---------------------------------------------------------------------------------------------
  -- Mod pages: the pages mods register, and screens they draw themselves.
  function pageList()
    local out = {}
    for _, def in ipairs(menu.pages or {}) do out[#out + 1] = { def = def } end
    local screens = {}
    for num, cp in pairs(menu.customPages or {}) do
      if not cp.qmPage and cp.draw then screens[#screens + 1] = { screen = num, entry = cp } end
    end
    table.sort(screens, function(a, b) return a.screen < b.screen end)
    for _, s in ipairs(screens) do out[#out + 1] = s end
    return out
  end

  local function pageView(def)
    panel(38, 196, 1204, 404)
    if def.content then
      paint(function()
        g.setScissor(56, 210, 1168, 376)
        text(def.content, 60, 214, 1160, font(18, true), white)
        g.setScissor()
      end)
    end
    -- Back to where the page was opened from: the list of pages, or the tab whose card opened it.
    local from = TAB[P.tab]
    local list = P.tab == "pages" or not from
    button("qmm-page-close", 38, 614, 240, 42, list and "<  ALL PAGES" or ("<  " .. from.title), function()
      P.view = nil
      click()
    end, list and "Back to the list of pages" or ("Back to " .. from.title:sub(1, 1) .. from.title:sub(2):lower()))
    if def.action_label then
      local run = def.action_on_click
      button("qmm-page-action", 962, 614, 280, 42, tostring(def.action_label):upper(), run and menu and function()
        click()
        menu.runHandler(def.modId or "global", run)
      end or nil, def.action_label, "gold")
    end
  end

  local function pagesTab()
    local list = pageList()
    panel(38, 196, 1204, 460)
    if #list == 0 then
      say("No mod running adds a page.", 60, 220, 1160, 22, UI.muted)
      return
    end
    local per = 7
    local pages = pagesOf(#list, per)
    P.listPage = clamp(P.listPage, 1, pages)
    for k = 1, per do
      local e = list[(P.listPage - 1) * per + k]
      if not e then break end
      local y = 208 + (k - 1) * 56
      local title = e.def and (e.def.title or e.def.id) or tostring(e.entry.id or e.screen)
      local owner = modName(e.def and e.def.modId or e.entry.modId)
      hit("qmm-pg-" .. k, 50, y, 1180, 50, function()
        click()
        if e.def then
          P.view = e.def
        else
          menuPage = e.screen
          mouseOverText = ""
        end
      end, "Open " .. title, function(it)
        UI.rect(50, y, 1180, 50, row, 215)
        if hovered(it) then UI.fade(50, y, 1180, 50, UI.cream, 30) end
        UI.frame(50, y, 1180, 50, UI.edge)
        local s, f = fit(tostring(title):upper(), 760, 22)
        text(s, 64, y + (50 - f:getHeight()) / 2, 760, f, UI.cream)
        text(owner, 840, y + 16, 230, font(16, true), UI.muted, "right")
        text("OPEN  >", 1086, y + 14, 130, font(18), UI.brass, "right")
      end)
    end
    pager("qmm-pgs", 550, 614, P.listPage, pages, function(d) P.listPage = P.listPage + d click() end)
  end

  ---------------------------------------------------------------------------------------------
  -- About: QuarterMaster and the mods it loaded; the game's guide to QuarterMaster.
  local function aboutTab()
    local about = aboutData()
    panel(38, 196, 640, 460)
    say(about.version and ("QUARTERMASTER " .. about.version) or "QUARTERMASTER", 60, 210, 600, 34, UI.brass)
    say("MODS RUNNING", 60, 262, 600, 18, UI.muted)
    local list = about.mods or {}
    if #list == 0 then
      say("None: the game as it ships.", 60, 292, 600, 20, UI.cream, "left", true)
    end
    local shown = math.min(#list, 11)
    if #list > 11 then shown = 10 end
    for i = 1, shown do
      local m = list[i]
      local y = 292 + (i - 1) * 30
      say(m.name or m.id, 60, y, 440, 19, UI.cream, "left", true)
      say(m.version or "", 510, y, 150, 17, UI.muted, "right", true)
    end
    if #list > shown then
      say("and " .. (#list - shown) .. " more", 60, 292 + shown * 30, 600, 17, UI.muted, "left", true)
    end

    panel(698, 196, 544, 460)
    say("NEW TO MODDING?", 720, 210, 500, 30, white)
    paint(function()
      text("The game's guide explains everything you need to know about QuarterMaster.",
        720, 256, 500, font(18, true), UI.cream)
    end)
    button("qmm-guide", 720, 360, 300, 52, "OPEN THE GUIDE", function()
      click()
      P.guide = true
      if type(game.open) == "function" then game.open() end
    end, "The game's page about mods and QuarterMaster", "gold")
    say("Modded runs don't count toward Steam achievements or leaderboards.", 720, 600, 500, 16, UI.muted, "left", true)
  end

  ---------------------------------------------------------------------------------------------
  local function build()
    ops, items = {}, {}
    if not has(P.tab) then P.tab, P.view = defaultTab(), nil end
    local t = TAB[P.tab] or TAB.about
    -- The page's frame: the game's header, the tabs (those with something, ending at the right
    -- edge), the title, back.
    paint(function()
      Chrome.header("MODS")
      Chrome.back()
    end)
    local shownTabs = {}
    for _, tab in ipairs(TABS) do if has(tab.id) then shownTabs[#shownTabs + 1] = tab end end
    local w = 148
    local x = 1242 - #shownTabs * (w + 8) + 8
    for i, tab in ipairs(shownTabs) do
      local locked = input and input.pendingConflict ~= nil
      button("qmm-tab-" .. tab.id, x + (i - 1) * (w + 8), 18, w, 41, tab.title, not locked and function()
        select(tab.id)
        click()
      end or nil, tab.sub, P.tab == tab.id and "gold" or nil)
    end
    local heading = t.heading
    if P.view then heading = tostring(P.view.title or P.view.id):upper() end
    say(heading, 38, 96, 980, 42, white)
    say(P.view and modName(P.view.modId) or t.sub, 39, 146, 980, 18, UI.cream, "left", true)
    if P.view then
      pageView(P.view)
    elseif P.tab == "settings" then
      settingsTab()
    elseif P.tab == "operations" then
      operationsTab()
    elseif P.tab == "controls" then
      controlsTab()
    elseif P.tab == "pages" then
      pagesTab()
    else
      aboutTab()
    end
    if not (input and input.pendingConflict) then
      hit(BACK, 38, 673, 208, 39, function()
        if menu and menu.typing then menu.stopTyping(true) end
        stopCapture()
        menuPage, mouseOverText = 1, ""
      end, "Back to the main menu")
    end
    return items
  end

  -- The item as the page stands now (a click must not run what an earlier frame built).
  local function find(id)
    build()
    for _, it in ipairs(items) do
      if it.id == id then return it end
    end
  end

  ---------------------------------------------------------------------------------------------
  -- The game's page, taken over. The guide is the game's page as it is, its Back coming here.
  function mods.open()
    P.open(nil)
  end

  function mods.buttons()
    if P.guide then
      mods.actions = game.actions
      return game.buttons()
    end
    build()
    mods.actions = items
    for _, it in ipairs(items) do
      buttons[#buttons + 1] = Button.new(it.x, it.y, it.w, it.h, it.id, "active", true, "")
    end
  end

  function mods.draw(focus)
    if P.guide then return game.draw(focus) end
    build()
    local hint
    rowHint = nil
    for _, op in ipairs(ops) do op() end
    for _, it in ipairs(items) do
      if it.id == focus then UI.frame(it.x - 3, it.y - 3, it.w + 6, it.h + 6, UI.brass) end
      if not hint and it.hint and hovered(it) then hint = it.hint end
    end
    if not (input and input.pendingConflict) then
      UI.hint(hint or rowHint or "Mods are installed and turned on in QuarterMaster, outside the game.")
    end
  end

  function mods.activate(id)
    if P.guide then
      if id == BACK then
        P.guide = false
        return
      end
      return game.activate(id)
    end
    local it = find(id)
    if it and it.run then return it.run() end
    return false
  end

  function mods.backAction()
    if P.guide then return game.backAction() end
    if input and input.pendingConflict then return "qmm-conf-cancel" end
    if P.view then return "qmm-page-close" end
    if P.tab == "settings" and menu then
      local list = menu.modList or {}
      local modId = list[menu.activeModIndex]
      if modId and menu.currentSubmenu(modId) then return "qmm-up" end
    end
    return BACK
  end

  -- The mouse wheel turns the list under it a page.
  function P.wheel(y)
    if not y or y == 0 or menuPage ~= mods.page or P.guide or P.view then return false end
    local d = y > 0 and -1 or 1
    if P.tab == "settings" and menu then
      if menu.scrollOptions then menu.scrollOptions(y) end
    elseif P.tab == "controls" and input then
      input.pageIndex = (input.pageIndex or 1) + d
    elseif P.tab == "operations" then
      P.cardPage = P.cardPage + d
    elseif P.tab == "pages" then
      P.listPage = P.listPage + d
    else
      return false
    end
    return true
  end

  -- For tests: what can be clicked now, and a click on one.
  function P.ids()
    if P.guide then return {} end
    build()
    local out = {}
    for _, it in ipairs(items) do out[#out + 1] = it.id end
    return out
  end
  function P.click(id) return mods.activate(id) end

  ---------------------------------------------------------------------------------------------
  -- QuarterMaster's old screen numbers (85 cards, 86 settings, 87 keybinds) and a mod's page
  -- number open the page; a mod's own screen is drawn over the game's menu backdrop.
  local OLD = { [85] = "operations", [86] = "settings", [87] = "controls" }
  local function redirect()
    local cp = menu and menu.customPages and menu.customPages[menuPage]
    if OLD[menuPage] then
      P.open(OLD[menuPage])
    elseif cp and cp.qmPage then
      P.open("pages", cp.qmPage)
    end
    return cp
  end
  P.redirect = redirect

  -- Behind a mod's own screen: the main menu's map, dimmed as for its pages, and its header.
  local menuMap
  local function backdrop()
    local main = rawget(_G, "MainMenu")
    if type(main) == "table" and type(main.panelBackdrop) == "function" then
      -- The game's own, from 1.0a: its pages' backdrop.
      g.origin()
      g.setScissor()
      main.panelBackdrop()
      Chrome.header("MODS")
      g.setColor(1, 1, 1, 1)
      local f = rawget(_G, "bigFont")
      if f then g.setFont(f) end
      return
    end
    if menuMap == nil then
      local ok, img = pcall(g.newImage, "ui/menuMap.png")
      menuMap = ok and img or false
    end
    g.origin()
    g.setScissor()
    UI.rect(0, 0, 1280, 720, UI.ink)
    if menuMap then
      local w, h = menuMap:getWidth(), menuMap:getHeight()
      local s = math.max(1280 / w, 720 / h)
      g.setColor(1, 1, 1, 1)
      g.draw(menuMap, 640, 360, 0, s, s, w / 2, h / 2)
    end
    UI.rect(0, 0, 1280, 720, black, 91)
    UI.fade(0, 0, 520, 720, black, 174, true)
    UI.rect(0, 0, 1280, 720, black, 126)
    Chrome.header("MODS")
    g.setColor(1, 1, 1, 1)
    local f = rawget(_G, "bigFont")
    if f then g.setFont(f) end
  end
  if type(rawget(_G, "drawState1")) == "function" and type(rawget(_G, "__qm_wrap")) == "function" then
    __qm_wrap("drawState1", function(orig) return function(...)
      local cp = redirect()
      if cp and not cp.qmPage and cp.draw then
        backdrop()
        local ok, err = pcall(cp.draw)
        if not ok then print("[QM][Menu] " .. tostring(cp.modId) .. "'s page " .. tostring(cp.id) .. ": " .. tostring(err)) end
        return
      end
      return orig(...)
    end end)
  end

  -- The buttons QuarterMaster's old main-menu entries called.
  _G.menu_modOpsButton = function() click() P.open("operations") end
  _G.menu_modOptionsButton = function() click() P.open("settings") end
  _G.menu_controlsButton = function() click() P.open("controls") end
end
