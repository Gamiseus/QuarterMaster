-- ============================================================================
-- menu_runtime.lua: QuarterMaster's mod settings, cards and pages (QM.Menu). They are shown on
-- QuarterMaster's page in the game's menus (qm_page_runtime.lua); a mod's own screens get
-- numbers from 100 up.
-- ============================================================================

_G.QM = _G.QM or {}
local menu = {}
_G.QM.Menu = menu
_G.QM.settings = _G.QM.settings or {}
_G.modSettings = _G.modSettings or {}

-- QuarterMaster's old screen numbers: setting menuPage to one opens its tab on the page.
menu.PAGE_MOD_MODES = 85
menu.PAGE_MOD_OPTIONS = 86

-- Dynamic Page Allocator & Registry (Assigns collision-free IDs 100+)
menu.nextDynamicPage = 100
menu.customPages = {}      -- pageNumber -> { number, id, modId, draw, registerButtons }
menu.pageLookup = {}       -- "modId:pageId" -> pageNumber

-- Storage tables
menu.menuButtons = {}     -- Array of custom game mode cards
menu.optionsByMod = {}    -- modId -> { id, name, options }
menu.modList = {}         -- Ordered list of modIds
menu.activeModIndex = 1   -- The mod picked under Settings
menu.openSubmenu = {}     -- modId -> id of the submenu open under Settings (nil: the mod's top page)
menu.optionsPageIndex = {} -- "modId/submenuId" -> page of option rows shown under Settings
menu.OPTION_ROWS = 7       -- rows per column under Settings
menu.OPTION_COLUMNS = 2
menu.OPTIONS_PER_PAGE = menu.OPTION_ROWS * menu.OPTION_COLUMNS
menu.savedSettings = {}   -- Persistent table saved to saveModSettings.lua

-- Sound helper
local function playClickSound()
  local sfx = (weaponInspect1 and _G["weaponInspect" .. randNbr(5)]) or clickSound
  if sfx and type(sfx.clone) == "function" then
    local ok, c = pcall(sfx.clone, sfx)
    if ok and c and type(c.play) == "function" then
      pcall(c.play, c)
    end
  end
end

-- Runs a mod's function. An error goes to the log with the mod's name and what failed; `once`, for
-- what runs every frame, writes the same one only once.
menu.modNames = {}         -- modId -> the name its config gives
local told = {}
function menu.call(modId, what, once, fn, ...)
  local ok, value = pcall(fn, ...)
  if ok then return true, value end
  local msg = "[QM.Menu] Error in " .. tostring(menu.modNames[modId] or modId) .. ", " .. what .. ": " .. tostring(value)
  if not (once and told[msg]) then
    told[msg] = true
    print(msg)
  end
  return false
end

-- A checkbox may hold true/false or 1/0, so a rule written with one matches the other.
local function sameValue(a, b)
  if a == b then return true end
  if type(a) == "boolean" and type(b) == "number" then return (a and 1 or 0) == b end
  if type(b) == "boolean" and type(a) == "number" then return (b and 1 or 0) == a end
  return false
end

-- ============================================================================
-- PERSISTENCE: saveModSettings.lua
-- ============================================================================

function menu.loadSavedSettings()
  if love and love.filesystem and love.filesystem.getInfo and love.filesystem.getInfo("saveModSettings.lua") then
    local ok_read, raw = pcall(love.filesystem.read, "saveModSettings.lua")
    if ok_read and type(raw) == "string" then
      if raw:sub(1, 14) == "return local _" then
        raw = raw:sub(8)
      end
      local loader = loadstring or load
      local ok, chunk = pcall(loader, raw, "saveModSettings.lua")
      if ok and type(chunk) == "function" then
        local ok2, data = pcall(chunk)
        if ok2 and type(data) == "table" then
          menu.savedSettings = data
        end
      end
    end
  end

  -- Mirror saved settings into live QM.settings and modSettings
  for modId, modTbl in pairs(menu.savedSettings) do
    if type(modTbl) == "table" then
      _G.QM.settings[modId] = _G.QM.settings[modId] or {}
      for optId, val in pairs(modTbl) do
        _G.QM.settings[modId][optId] = val
        _G.modSettings[optId] = val
      end
    end
  end
  if player and _G.QM and _G.QM.syncToPlayer then
    _G.QM.syncToPlayer(player)
  end
end

-- Only what the player changed is kept: a value that is the option's default goes, so an update that
-- changes the default reaches everyone who left the option alone. Files from before 4.0.0 hold every
-- option's value. True when something went.
local function dropDefaults()
  local dropped = false
  for modId, modData in pairs(menu.optionsByMod) do
    local saved = menu.savedSettings[modId]
    if type(saved) == "table" then
      for _, opt in ipairs(modData.options) do
        if saved[opt.id] ~= nil and opt.default ~= nil and sameValue(saved[opt.id], opt.default) then
          saved[opt.id] = nil
          dropped = true
        end
      end
    end
  end
  return dropped
end

function menu.saveCurrentSettings()
  dropDefaults()
  if love and love.filesystem then
    local ser = require "includes/ser"
    if ser then
      local ok, str = pcall(ser, menu.savedSettings)
      if ok and str then
        if not str:match("^local _=") and not str:match("^return ") then
          str = "return " .. str
        end
        love.filesystem.write("saveModSettings.lua", str)
      end
    end
  end
end

-- Global delegation bridges for legacy call sites
_G.loadModSettings = function()
  if menu and menu.loadSavedSettings then
    menu.loadSavedSettings()
  end
  if player and _G.QM and _G.QM.syncToPlayer then
    _G.QM.syncToPlayer(player)
  end
end

_G.saveModSettings = function()
  if menu and menu.saveCurrentSettings then
    menu.saveCurrentSettings()
  end
end

-- ============================================================================
-- DYNAMIC PAGE ALLOCATION
-- ============================================================================

function menu.allocatePage(modId, pageId, drawFn, registerButtonsFn)
  local key = (modId or "global") .. ":" .. (pageId or tostring(menu.nextDynamicPage))
  if menu.pageLookup[key] then
    local existingNum = menu.pageLookup[key]
    if drawFn then menu.customPages[existingNum].draw = drawFn end
    if registerButtonsFn then menu.customPages[existingNum].registerButtons = registerButtonsFn end
    return existingNum
  end

  local pageNum = menu.nextDynamicPage
  menu.nextDynamicPage = menu.nextDynamicPage + 1

  local entry = {
    number = pageNum,
    id = pageId,
    modId = modId,
    draw = drawFn,
    registerButtons = registerButtonsFn
  }
  menu.customPages[pageNum] = entry
  menu.pageLookup[key] = pageNum
  return pageNum
end

function menu.getPage(modId, pageId)
  local key = (modId or "global") .. ":" .. (pageId or "")
  return menu.pageLookup[key]
end

-- Runs a click handler from a mod's menu definitions: a function, "page:<page id>" (one of the
-- mod's pages), "scene:<key>" (one of its scenes), the name of a global function, or "Table.function" one level into a global
-- table. A name is looked up when the click happens, so a function defined later still works.
function menu.runHandler(modId, ref)
  if type(ref) == "function" then
    menu.call(modId, "on_click", false, ref)
    return
  end
  if type(ref) ~= "string" then return end
  local pageId = ref:match("^page:(.+)$")
  if pageId then
    local num = menu.getPage(modId or "global", pageId)
    if not num then
      -- A card added from Lua without its modId: the page with that id, when one mod has one.
      local suffix, found, count = ":" .. pageId, nil, 0
      for key, n in pairs(menu.pageLookup) do
        if key:sub(-#suffix) == suffix then
          found, count = n, count + 1
        end
      end
      if count == 1 then num = found end
    end
    if num then
      local entry = menu.customPages[num]
      if entry and entry.qmPage and menu.page then
        menu.page.open(nil, entry.qmPage)
      else
        menuPage = num
      end
    end
    return
  end
  local scene = ref:match("^scene:(.+)$")
  if scene then
    local S = _G.QM.Scenes
    if S then S.start(S.resolve(scene, modId)) end
    return
  end
  local fn = _G[ref]
  if fn == nil then
    local tableName, fnName = ref:match("^([^%.]+)%.([^%.]+)$")
    if tableName and type(_G[tableName]) == "table" then
      fn = _G[tableName][fnName]
    end
  end
  if type(fn) == "function" then menu.call(modId, "on_click " .. ref, false, fn) end
end

-- ============================================================================
-- OPTION & MODE REGISTRATION & AUTOMATIC SETTINGS DISPATCH
-- ============================================================================

local function snakeToCamel(s)
  if type(s) ~= "string" then return s end
  return (s:gsub("_(%a)", function(c) return c:upper() end))
end

local function optionTypeOf(opt)
  return opt.option_type or opt.type
end

local function isSubmenu(opt)
  return optionTypeOf(opt) == "submenu"
end

local function findOption(modId, id)
  local modData = menu.optionsByMod[modId]
  if not modData or not modData.options or id == nil then return nil end
  for _, opt in ipairs(modData.options) do
    if opt.id == id then return opt end
  end
  return nil
end

-- The submenu an option is shown under, or nil for the mod's top page. A `submenu` that names
-- no submenu option of the same mod counts as the top page.
local function submenuOf(modId, opt)
  local parentId = opt.submenu
  if parentId == nil or parentId == opt.id then return nil end
  local parent = findOption(modId, parentId)
  if parent and isSubmenu(parent) then return parentId end
  return nil
end

local function getOptionAliases(opt)
  local names = {}
  local seen = {}
  local function add(n)
    if n and type(n) == "string" and #n > 0 and not seen[n] then
      seen[n] = true
      table.insert(names, n)
    end
  end

  add(opt.id)
  local camel = snakeToCamel(opt.id)
  add(camel)
  add(camel .. "Enabled")
  add(opt.id .. "Enabled")

  if opt.aliases and type(opt.aliases) == "table" then
    for _, a in ipairs(opt.aliases) do
      add(a)
    end
  end

  return names
end

local function applyOptionToTable(tbl, prefix, opt, val)
  if not tbl or val == nil then return end
  prefix = prefix or ""
  local aliases = getOptionAliases(opt)
  for _, name in ipairs(aliases) do
    local key = prefix .. name
    tbl[key] = val

    if type(val) == "boolean" then
      tbl[key] = val and 1 or 0
    elseif val == "OFF" or val == "off" then
      if name:find("Enabled$") then
        tbl[key] = 0
      elseif name:find("Threshold$") or name:find("Limit$") then
        tbl[key] = 0
      end
    elseif type(val) == "number" then
      if name:find("Enabled$") then
        tbl[key] = 1
      elseif name:find("Threshold$") or name:find("Limit$") then
        tbl[key] = val
      end
    end
  end
end

function _G.QM.syncToPlayer(p)
  if not p or type(p) ~= "table" then return end
  for modId, modData in pairs(menu.optionsByMod) do
    if modData and modData.options then
      for _, opt in ipairs(modData.options) do
        local val = menu.getOptionValue(modId, opt)
        if val ~= nil then
          applyOptionToTable(p, "option_", opt, val)
        end
      end
    end
  end
end

function _G.QM.syncBattleGlobals()
  for modId, modData in pairs(menu.optionsByMod) do
    if modData and modData.options then
      for _, opt in ipairs(modData.options) do
        local val = menu.getOptionValue(modId, opt)
        if val ~= nil then
          applyOptionToTable(_G, "mnb3Tomnb2_", opt, val)
        end
      end
    end
  end
end

local function registerOptionButtonHandlers(modId, opt)
  local function trigger()
    local cur = menu.getOptionValue(modId, opt)
    local optType = opt.option_type or opt.type
    if optType == "checkbox" or (not optType and (type(opt.default) == "boolean" or opt.default == 0 or opt.default == 1)) then
      local nVal
      if type(cur) == "boolean" then
        nVal = not cur
      elseif cur == 1 then
        nVal = 0
      else
        nVal = 1
      end
      menu.setOptionValue(modId, opt, nVal)
    elseif optType == "cycle" and opt.options and #opt.options > 0 then
      local curIdx = 1
      for i, choice in ipairs(opt.options) do
        if choice == cur then curIdx = i; break end
      end
      local nextIdx = (curIdx % #opt.options) + 1
      menu.setOptionValue(modId, opt, opt.options[nextIdx])
    elseif optType == "button" and opt.on_click then
      menu.runHandler(modId, opt.on_click)
    end
  end

  for _, name in ipairs(getOptionAliases(opt)) do
    local fnName = "op_" .. name .. "Button"
    if not rawget(_G, fnName) then
      _G[fnName] = trigger
    end
  end
end

function menu.registerOption(modId, modName, def)
  if not modId or not def or not def.id or not def.label then return end

  if not menu.optionsByMod[modId] then
    menu.optionsByMod[modId] = {
      id = modId,
      name = modName or modId,
      options = {}
    }
    menu.modNames[modId] = menu.modNames[modId] or modName
    table.insert(menu.modList, modId)
  end

  local modEntry = menu.optionsByMod[modId]
  local found = false
  for i, opt in ipairs(modEntry.options) do
    if opt.id == def.id then
      -- config.toml's copy of an option a module registered with functions keeps them.
      for _, k in ipairs({ "set", "get", "locked" }) do
        if def[k] == nil and type(opt[k]) == "function" then def[k] = opt[k] end
      end
      modEntry.options[i] = def
      found = true
      break
    end
  end
  if not found then
    table.insert(modEntry.options, def)
  end

  _G.QM.settings[modId] = _G.QM.settings[modId] or {}
  menu.savedSettings[modId] = menu.savedSettings[modId] or {}

  -- A submenu is only a row that opens a page: it holds no value.
  if isSubmenu(def) then
    _G.QM.settings[modId][def.id] = nil
    menu.savedSettings[modId][def.id] = nil
    return
  end

  -- Determine active setting value: saved > default
  local initialVal = def.default
  if menu.savedSettings[modId][def.id] ~= nil then
    initialVal = menu.savedSettings[modId][def.id]
  end

  _G.QM.settings[modId][def.id] = initialVal
  applyOptionToTable(_G.modSettings, "", def, initialVal)

  -- Auto-generate button callbacks in _G
  registerOptionButtonHandlers(modId, def)

  if player and initialVal ~= nil then
    applyOptionToTable(player, "option_", def, initialVal)
  end

  if def.set and initialVal ~= nil then
    menu.call(modId, "set of option " .. tostring(def.id), false, def.set, initialVal)
  end
end

function menu.getOptionValue(modId, opt)
  if isSubmenu(opt) then return nil end
  if _G.QM.settings[modId] and _G.QM.settings[modId][opt.id] ~= nil then
    return _G.QM.settings[modId][opt.id]
  end
  if opt.get then
    local ok, val = menu.call(modId, "get of option " .. tostring(opt.id), true, opt.get)
    if ok and val ~= nil then return val end
  end
  return opt.default
end

function menu.setOptionValue(modId, opt, newVal)
  _G.QM.settings[modId] = _G.QM.settings[modId] or {}
  _G.QM.settings[modId][opt.id] = newVal
  applyOptionToTable(_G.modSettings, "", opt, newVal)

  if player then
    applyOptionToTable(player, "option_", opt, newVal)
  end

  menu.savedSettings[modId] = menu.savedSettings[modId] or {}
  menu.savedSettings[modId][opt.id] = newVal
  menu.saveCurrentSettings()

  if opt.set then
    menu.call(modId, "set of option " .. tostring(opt.id), false, opt.set, newVal)
  end
end

-- Which page of rows is shown for the open page of a mod's options, kept apart for the top page
-- and each submenu so Back returns to the page you left.
local function optionsPageKey(modId, submenuId)
  return tostring(modId) .. "/" .. tostring(submenuId or "")
end

-- Whether an option's `show_if` lets it show, from the current value of the option it names.
-- Whether a `show_if` or `locked_if` rule holds: the option it names has one of its values.
local function ruleHolds(modId, rule)
  local targetId = rule.option_id or rule.id
  if not targetId then return true end
  local target = findOption(modId, targetId)
  local depVal
  if target then
    depVal = menu.getOptionValue(modId, target)
  else
    depVal = _G.QM.settings[modId] and _G.QM.settings[modId][targetId]
  end
  -- As the config parser reads it: `equals` (or `values`) and `value` together list the matches.
  local allowed = rule.equals or rule.values
  if type(allowed) ~= "table" then allowed = {} end
  if rule.value ~= nil then
    if sameValue(depVal, rule.value) then return true end
  elseif #allowed == 0 then
    return true
  end
  for _, v in ipairs(allowed) do
    if sameValue(depVal, v) then return true end
  end
  return false
end

function menu.isOptionShown(modId, opt)
  local rule = opt.show_if
  if type(rule) ~= "table" then return true end
  return ruleHolds(modId, rule)
end

-- A locked row shows its value and ignores clicks: `locked` true (or a function returning
-- true), or a `locked_if` rule, shaped as `show_if`, that holds.
function menu.isOptionLocked(modId, opt)
  local l = opt.locked
  if type(l) == "function" then
    local ok, v = menu.call(modId, "locked of option " .. tostring(opt.id), true, l)
    if ok and v then return true end
  elseif l == true or l == 1 then
    return true
  end
  local rule = opt.locked_if
  return type(rule) == "table" and ruleHolds(modId, rule) or false
end

-- Typing into a `text` option: { modId, opt, text } while a row takes the keyboard.
local okUtf8, utf8lib = pcall(require, "utf8")
if not okUtf8 then utf8lib = nil end
local function textLength(s)
  local n = utf8lib and utf8lib.len(s)
  return n or #s
end
local function dropLastChar(s)
  local off = utf8lib and utf8lib.offset(s, -1)
  if off then return s:sub(1, off - 1) end
  return s:sub(1, -2)
end
-- Text cut to one line of width w in font f: its end while typing (where the cursor is), else
-- its start with "...".
local function fitLine(f, s, w, tail)
  if not (f and type(f.getWidth) == "function") or f:getWidth(s) <= w then return s end
  if tail then
    while s ~= "" and f:getWidth(s) > w do s = s:sub((utf8lib and utf8lib.offset(s, 2)) or 2) end
    return s
  end
  while s ~= "" and f:getWidth(s .. "...") > w do s = dropLastChar(s) end
  return s .. "..."
end
menu.fitLine = fitLine

local function maxLength(opt)
  return math.max(1, math.floor(tonumber(opt.max_length or opt.maxLength) or 32))
end

function menu.startTyping(modId, opt)
  local cur = menu.getOptionValue(modId, opt)
  menu.typing = { modId = modId, opt = opt, text = cur ~= nil and tostring(cur) or "" }
  if love and love.keyboard and love.keyboard.setTextInput then pcall(love.keyboard.setTextInput, true) end
end

-- Ends typing: keep saves the text as the option's value.
function menu.stopTyping(keep)
  local t = menu.typing
  if not t then return end
  menu.typing = nil
  if keep then menu.setOptionValue(t.modId, t.opt, t.text) end
end

-- Text from love.textinput. True when a row took it.
function menu.typeText(s)
  local t = menu.typing
  if not t or type(s) ~= "string" then return false end
  if not (menu.page and menu.page.shown("settings")) then menu.stopTyping(false) return false end
  s = s:gsub("[%c]", "")
  local room = maxLength(t.opt) - textLength(t.text)
  while room > 0 and s ~= "" and textLength(s) > room do s = dropLastChar(s) end
  if room > 0 then t.text = t.text .. s end
  return true
end

-- A key while typing: Backspace, Enter keeps, Escape drops, Ctrl+V pastes. True when taken.
function menu.typeKey(key, ctrl)
  local t = menu.typing
  if not t then return false end
  if not (menu.page and menu.page.shown("settings")) then menu.stopTyping(false) return false end
  if key == "backspace" then
    t.text = dropLastChar(t.text)
  elseif key == "return" or key == "kpenter" then
    menu.stopTyping(true)
  elseif key == "escape" then
    menu.stopTyping(false)
  elseif key == "v" and ctrl and love and love.system and love.system.getClipboardText then
    local ok, clip = pcall(love.system.getClipboardText)
    if ok and type(clip) == "string" then menu.typeText(clip) end
  end
  return true
end

-- The submenu open for a mod, or nil for its top page. When the open submenu, or one it sits
-- in, is hidden by `show_if` or gone, the deepest one still shown is used.
function menu.currentSubmenu(modId)
  local chain = {}
  local cur = menu.openSubmenu[modId]
  while cur ~= nil and #chain < 64 do
    table.insert(chain, 1, cur)
    local opt = findOption(modId, cur)
    cur = opt and submenuOf(modId, opt) or nil
  end
  local valid = nil
  for _, id in ipairs(chain) do
    local opt = findOption(modId, id)
    if opt and isSubmenu(opt) and menu.isOptionShown(modId, opt) then
      valid = id
    else
      break
    end
  end
  menu.openSubmenu[modId] = valid
  return valid
end

function menu.openSubmenuPage(modId, submenuId)
  menu.openSubmenu[modId] = submenuId
  menu.optionsPageIndex[optionsPageKey(modId, submenuId)] = 1
end

-- Up one level: from a submenu to the page it sits on. False when already on the top page.
function menu.closeSubmenuPage(modId)
  local cur = menu.currentSubmenu(modId)
  if cur == nil then return false end
  local opt = findOption(modId, cur)
  menu.openSubmenu[modId] = opt and submenuOf(modId, opt) or nil
  return true
end

-- The rows on screen for a mod: its visible options cut to the current page. Also returns the
-- page and the number of pages, with the page kept inside 1..pages.
function menu.getPagedOptions(modId)
  local all = menu.getVisibleOptions(modId)
  local key = optionsPageKey(modId, menu.currentSubmenu(modId))
  local perPage = menu.OPTIONS_PER_PAGE
  local totalPages = math.max(1, math.ceil(#all / perPage))
  local pageIdx = math.min(math.max(menu.optionsPageIndex[key] or 1, 1), totalPages)
  menu.optionsPageIndex[key] = pageIdx
  local list = {}
  for i = (pageIdx - 1) * perPage + 1, math.min(#all, pageIdx * perPage) do
    list[#list + 1] = all[i]
  end
  return list, pageIdx, totalPages
end

-- Moves the open options page of a mod by delta pages (-1 back, 1 on), within its pages.
function menu.turnOptionsPage(modId, delta)
  local _, pageIdx, totalPages = menu.getPagedOptions(modId)
  local nextIdx = math.min(math.max(pageIdx + delta, 1), totalPages)
  menu.optionsPageIndex[optionsPageKey(modId, menu.currentSubmenu(modId))] = nextIdx
  return nextIdx ~= pageIdx
end

-- The mouse wheel under Settings: up is the page before, down the page after.
function menu.scrollOptions(y)
  local modList = menu.modList or {}
  local modId = modList[menu.activeModIndex] or modList[1]
  if not modId or not y or y == 0 then return end
  if menu.turnOptionsPage(modId, y > 0 and -1 or 1) then
    playClickSound()
  end
end

-- The options shown on one page of a mod: its top page (submenuId nil) or a submenu. With no
-- submenuId given, the page open under Settings.
function menu.getVisibleOptions(modId, submenuId)
  local modData = menu.optionsByMod[modId]
  if not modData or not modData.options then return {} end
  if submenuId == nil then submenuId = menu.currentSubmenu(modId) end
  local list = {}
  for _, opt in ipairs(modData.options) do
    if submenuOf(modId, opt) == submenuId and menu.isOptionShown(modId, opt) then
      table.insert(list, opt)
    end
  end
  return list
end

function menu.registerMenuButton(def)
  if not def or not def.id or not def.title then return end

  -- on_click, from config.toml or Lua, becomes the function a click on the card calls.
  if def.onClick == nil and def.on_click ~= nil then
    local ref, modId = def.on_click, def.modId or "global"
    def.onClick = function() menu.runHandler(modId, ref) end
  end

  def.priority = def.priority or 50

  -- Load image if provided
  if type(def.icon) == "string" then
    local candidates = {
      def.icon,
      (def.modDir and (def.modDir .. "/" .. def.icon)),
      ("Mods/" .. (def.modId or "") .. "/" .. def.icon)
    }
    local img = nil
    for _, p in ipairs(candidates) do
      if p and not img then
        if love.filesystem and love.filesystem.getInfo and love.filesystem.getInfo(p) then
          local ok, data = pcall(love.filesystem.newFileData, p)
          if ok and data then
            local imgOk, loaded = pcall(love.graphics.newImage, data)
            if imgOk then img = loaded; break end
          end
        end
        local f = io.open(p, "rb")
        if f then
          local bytes = f:read("*a")
          f:close()
          if bytes and #bytes > 0 then
            local ok, data = pcall(love.filesystem.newFileData, bytes, def.id .. "_icon.png")
            if ok and data then
              local imgOk, loaded = pcall(love.graphics.newImage, data)
              if imgOk then img = loaded; break end
            end
          end
        end
      end
    end
    def.iconImage = img
  elseif type(def.icon) == "userdata" then
    def.iconImage = def.icon
  end

  -- A card added again takes the old one's place.
  local at = #menu.menuButtons + 1
  for i, btn in ipairs(menu.menuButtons) do
    if btn.id == def.id then at = i break end
  end
  menu.menuButtons[at] = def
  table.sort(menu.menuButtons, function(a, b) return (a.priority or 50) > (b.priority or 50) end)
end

-- A page: a title, text and one action button, shown under Mod pages on QuarterMaster's page.
-- Its number (from allocatePage) still opens it, as `page:<id>` does.
menu.pages = {}
function menu.registerPage(def)
  if not def or not def.id or not def.title then return end
  def.modId = def.modId or "global"
  local replaced = false
  for i, p in ipairs(menu.pages) do
    if p.modId == def.modId and p.id == def.id then
      menu.pages[i] = def
      replaced = true
    end
  end
  if not replaced then table.insert(menu.pages, def) end
  local pageNum = menu.allocatePage(def.modId, def.id, nil, nil)
  menu.customPages[pageNum].qmPage = def
  return pageNum
end

-- ============================================================================
-- COMPILED CONFIG APPLICATION
-- ============================================================================

function menu.applyConfigs(compiledData)
  if not compiledData then return end

  -- Load persisted settings first
  menu.loadSavedSettings()

  -- Options a module registered before the load: their saved value, names and `set` now.
  for modId, modData in pairs(menu.optionsByMod) do
    for _, opt in ipairs(modData.options) do
      menu.registerOption(modId, modData.name, opt)
    end
  end

  -- Register mod configs
  for modId, cfg in pairs(compiledData) do
    local modName = cfg.name or modId
    menu.modNames[modId] = modName

    -- Options
    if cfg.options then
      for _, opt in ipairs(cfg.options) do
        menu.registerOption(modId, modName, opt)
      end
    end

    -- Modes
    if cfg.modes then
      for _, mode in ipairs(cfg.modes) do
        mode.modId = modId
        menu.registerMenuButton(mode)
      end
    end

    -- Pages
    if cfg.pages then
      for _, page in ipairs(cfg.pages) do
        page.modId = modId
        menu.registerPage(page)
      end
    end
  end

  -- Written at once: with the next version's defaults it could no longer be told what was changed.
  if dropDefaults() then menu.saveCurrentSettings() end

  if player and _G.QM and _G.QM.syncToPlayer then
    _G.QM.syncToPlayer(player)
  end
end

return menu
