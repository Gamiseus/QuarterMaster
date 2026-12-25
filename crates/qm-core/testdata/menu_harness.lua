-- Runs QuarterMaster's menu runtimes outside the game (menu_runtime.lua, input_runtime.lua and
-- qm_page_runtime.lua, the page that takes the game's Mods page), with the game's drawing, its
-- menu parts and its Mods page stubbed. Called by qm-core's menu runtime tests:
--   lua menu_harness.lua <folder holding the runtimes>
-- Prints FAIL lines and exits non-zero when a check fails.

local dir = arg[1]
loadstring = loadstring or load

local failures = 0
local function check(cond, msg)
  if not cond then
    failures = failures + 1
    print("FAIL: " .. msg)
  end
end
local function eq(got, want, msg)
  check(got == want, msg .. " (got " .. tostring(got) .. ", want " .. tostring(want) .. ")")
end

-- Game stubs: drawing does nothing, buttons are recorded.
local noop = function() end
love = {
  graphics = setmetatable({}, { __index = function() return noop end }),
  math = { colorFromBytes = function(r, g, b, a) return r, g, b, a end },
  mouse = { getPosition = function() return 0, 0 end },
  keyboard = { isDown = function() return false end },
}
local font = { getWidth = function(_, s) return #tostring(s) * 8 end, getHeight = function() return 18 end }
Button = { new = function(x, y, w, h, label) return { label = label } end }
buttons = {}
menuPage = 1

-- The game's menu parts and its Mods page, as 1.0 has them.
local UI = { ink = {}, olive = {}, edge = {}, cream = {}, muted = {}, brass = {}, red = {}, rust = {} }
local texts = {}   -- the text drawn
for _, f in ipairs({ "line", "rect", "frame", "fade", "panel", "hint", "color", "backdrop", "rivet" }) do UI[f] = noop end
UI.text = function(s) texts[#texts + 1] = tostring(s) end
UI.font = function() return font end
UI.inside = function() return false end
UI.button = function() return false end
package.preload["includes/trenchUI"] = function() return UI end
local aboutText = "return { version = '3.0.0', mods = { { id = 'a', name = 'Mod A', version = '1.0.0' } } }"
package.preload["qm"] = function() return { about = aboutText } end
local headers = 0
package.preload["includes/menuChrome"] = function()
  return { header = function() headers = headers + 1 end, back = noop }
end
local guideOpened, guideClicks = 0, {}
local Mods = { page = 28, actions = { { id = "menu_modLink" } } }
function Mods.open() menuPage = Mods.page guideOpened = guideOpened + 1 end
function Mods.buttons() end
function Mods.draw() end
function Mods.activate(id) guideClicks[#guideClicks + 1] = id end
function Mods.backAction() return "menu_closeMods" end
package.loaded["includes/modsMenu"] = Mods
__qm_wrap = function(name, make) _G[name] = make(rawget(_G, name)) end
drawState1 = function() return "game" end

local menu = dofile(dir .. "/menu_runtime.lua")
dofile(dir .. "/input_runtime.lua")
dofile(dir .. "/qm_page_runtime.lua")
local P = menu.page
check(P ~= nil, "the page takes the game's Mods page")
menu.savedSettings = { example_mod = { advanced = true, flag = false } }

local function has(id)
  for _, i in ipairs(P.ids()) do if i == id then return true end end
  return false
end
local function back() return P.click(Mods.backAction()) end

-- The page: the game's Mods button opens it on its tabs, with Back to the main menu.
Mods.open()
eq(menuPage, 28, "the game's Mods button opens QuarterMaster's page")
eq(P.tab, "about", "with no mod settings or cards, on About")
check(has("qmm-tab-controls") and has("qmm-tab-about"), "Controls and About are always there")
for _, t in ipairs({ "settings", "operations", "pages" }) do
  check(not has("qmm-tab-" .. t), "no " .. t .. " tab while no mod has any")
end
check(has("menu_closeMods"), "Back to the main menu")
Mods.buttons()
check(#Mods.actions > 0 and #buttons > 0, "the buttons go to the game and to the keyboard's list")

menu.applyConfigs({
  example_mod = {
    name = "Example Mod",
    options = {
      { id = "speed", label = "Speed", option_type = "checkbox", default = true },
      { id = "advanced", label = "Advanced", option_type = "submenu" },
      { id = "flag", label = "Flag", option_type = "checkbox", default = false, submenu = "advanced" },
      { id = "extra", label = "Extra", option_type = "checkbox", default = true, submenu = "advanced",
        show_if = { option_id = "flag", equals = { true } } },
      { id = "inner", label = "Inner", option_type = "submenu", submenu = "advanced",
        show_if = { option_id = "speed", equals = { true } } },
      { id = "deep", label = "Deep", option_type = "cycle", options = { "a", "b" }, default = "a", submenu = "inner" },
      { id = "stray", label = "Stray", option_type = "checkbox", default = true, submenu = "nowhere" },
    },
  },
})
P.open("settings")
check(has("qmm-tab-settings") and not has("qmm-tab-operations"), "a mod's settings bring their tab")
eq(P.tab, "settings", "and it opens")

local function ids(list)
  local out = {}
  for _, o in ipairs(list) do out[#out + 1] = o.id end
  return table.concat(out, ",")
end
local function page()
  P.ids()
  return ids(menu.getVisibleOptions("example_mod"))
end
local function click(id) return P.click(id) end

-- The top page: a submenu is one row; an option naming no submenu stays on the top page.
eq(page(), "speed,advanced,stray", "top page")
eq(QM.settings.example_mod.advanced, nil, "a submenu holds no value")
eq(menu.savedSettings.example_mod.advanced, nil, "a value saved under a submenu's id is dropped")
eq(menu.getOptionValue("example_mod", { id = "advanced", option_type = "submenu" }), nil, "and none is read back")

-- Opening it shows its own options; show_if hides one until its switch is on.
click("qmm-opt-2")
eq(menu.currentSubmenu("example_mod"), "advanced", "the row opens the submenu")
eq(page(), "flag,inner", "submenu page, extra hidden while flag is off")
check(has("qmm-up"), "a submenu has Up")
eq(Mods.backAction(), "qmm-up", "and Escape goes up")
click("qmm-opt-1")
eq(QM.settings.example_mod.flag, true, "a switch in a submenu changes its option")
eq(page(), "flag,extra,inner", "extra shows once flag is on")
QM.settings.example_mod.flag = 1
eq(page(), "flag,extra,inner", "show_if = true also matches a switch saved as 1")
eq(ids(menu.getVisibleOptions("example_mod", nil)), "flag,extra,inner", "no submenu given: the open one")

-- A submenu inside a submenu; Back goes up one level at a time.
click("qmm-opt-3")
eq(page(), "deep", "a nested submenu")
back()
eq(page(), "flag,extra,inner", "Back goes up to the parent submenu")
click("qmm-opt-3")
-- The open submenu hidden by show_if: the page falls back to the one it sits in.
QM.settings.example_mod.speed = false
eq(menu.currentSubmenu("example_mod"), "advanced", "a hidden submenu closes to its parent")
eq(page(), "flag,extra", "and its row is gone")
back()
eq(menu.currentSubmenu("example_mod"), nil, "Back from a submenu reaches the top page")
eq(menuPage, 28, "without leaving the page")
eq(Mods.backAction(), "menu_closeMods", "on the top page Escape leaves")
back()
eq(menuPage, 1, "Back on the top page goes to the main menu")

-- Entering the settings again starts on the top page.
menu.openSubmenu.example_mod = "advanced"
menu_modOptionsButton()
eq(menuPage, 28, "the old Mod Settings button opens the page")
eq(P.tab, "settings", "on Settings")
eq(menu.currentSubmenu("example_mod"), nil, "the settings open on the top page")

-- Without submenus, getVisibleOptions behaves as before.
menu.registerOption("plain_mod", "Plain", { id = "a", label = "A", option_type = "checkbox", default = true })
menu.registerOption("plain_mod", "Plain", { id = "b", label = "B", option_type = "checkbox", default = true,
  show_if = { option_id = "a", equals = { false } } })
eq(ids(menu.getVisibleOptions("plain_mod")), "a", "show_if still hides on a mod with no submenus")
menu.registerOption("plain_mod", "Plain", { id = "c", label = "C", option_type = "checkbox", default = true,
  show_if = { option_id = "a", values = { false } } })
eq(ids(menu.getVisibleOptions("plain_mod")), "a", "show_if takes values as config.toml does")

-- The mods down the left: a click picks one.
check(has("qmm-mod-1") and has("qmm-mod-2"), "a button per mod with settings")
click("qmm-mod-2")
eq(menu.modList[menu.activeModIndex], "plain_mod", "a click picks the mod")

-- More options than fit on the screen are split into pages of 14.
local long = {}
for i = 1, 30 do
  long[#long + 1] = { id = "o" .. i, label = "Option " .. i, option_type = "checkbox", default = true }
end
long[#long + 1] = { id = "sub", label = "Sub", option_type = "submenu" }
for i = 1, 16 do
  long[#long + 1] = { id = "s" .. i, label = "Inner " .. i, option_type = "checkbox", default = true, submenu = "sub" }
end
menu.applyConfigs({ long_mod = { name = "Long Mod", options = long } })
for i, m in ipairs(menu.modList) do if m == "long_mod" then menu.activeModIndex = i end end
local function onScreen()
  P.ids()
  local list, pageIdx, totalPages = menu.getPagedOptions("long_mod")
  return ids(list), pageIdx, totalPages
end
local shown, pageIdx, totalPages = onScreen()
eq(totalPages, 3, "31 rows make three pages")
eq(shown, "o1,o2,o3,o4,o5,o6,o7,o8,o9,o10,o11,o12,o13,o14", "the first page holds 14 rows")
eq(pageIdx, 1, "page 1")
check(not has("qmm-opts-prev") and has("qmm-opts-next"), "page 1 can turn on, not back")
click("qmm-opts-next")
shown, pageIdx = onScreen()
eq(pageIdx, 2, "Next turns the page")
eq(shown:match("^[^,]+"), "o15", "page 2 starts at the 15th row")
click("qmm-opts-next")
shown, pageIdx = onScreen()
eq(shown, "o29,o30,sub", "the last page holds the rest")
-- The submenu opens on its own first page; Back returns to the page it was opened from.
click("qmm-opt-3")
shown, pageIdx, totalPages = onScreen()
eq(totalPages, 2, "the submenu has its own pages")
eq(pageIdx, 1, "and opens on its first")
check(P.wheel(-1), "the wheel is taken on the page")
shown, pageIdx = onScreen()
eq(pageIdx, 2, "the wheel down turns to the next page")
eq(shown, "s15,s16", "the submenu's second page")
P.wheel(-1)
shown, pageIdx = onScreen()
eq(pageIdx, 2, "the wheel stops at the last page")
P.wheel(1)
shown, pageIdx = onScreen()
eq(pageIdx, 1, "the wheel up turns back")
back()
shown, pageIdx = onScreen()
eq(pageIdx, 3, "Back returns to the page the submenu was opened from")
-- Fewer rows than the page held (options hidden): the page moves back to the last one.
for i = 1, 30 do QM.Menu.optionsByMod.long_mod.options[i].show_if = { option_id = "o1", equals = { false } } end
shown, pageIdx, totalPages = onScreen()
eq(totalPages, 1, "with rows hidden there is one page")
eq(pageIdx, 1, "and the page follows")
-- Entering the settings starts on the first page.
menu.optionsPageIndex["long_mod/"] = 3
menu_modOptionsButton()
eq(menu.optionsPageIndex["long_mod/"], nil, "the settings open on page 1")

-- Mod Operations cards and pages: on_click from config.toml or from Lua, run when clicked.
local clicked = {}
function exampleStart() clicked[#clicked + 1] = "global" end
ExampleTable = { open = function() clicked[#clicked + 1] = "dotted" end }
menu.applyConfigs({
  card_mod = {
    name = "Card Mod",
    modes = {
      { id = "a", title = "A", on_click = "exampleStart" },
      { id = "b", title = "B", on_click = "ExampleTable.open" },
      { id = "c", title = "C", on_click = "page:brief" },
      { id = "d", title = "D", on_click = "definedLater" },
    },
    pages = { { id = "brief", title = "Brief", content = "Read me.", action_label = "Go", action_on_click = "ExampleTable.open" } },
  },
})
QM.Menu.registerMenuButton({ id = "e", title = "E", modId = "card_mod", on_click = function() clicked[#clicked + 1] = "fn" end })
QM.Menu.registerMenuButton({ id = "f", title = "F", modId = "card_mod", on_click = "page:brief" })
function definedLater() clicked[#clicked + 1] = "later" end
local card = {}
for _, b in ipairs(menu.menuButtons) do card[b.id] = b end
card.a.onClick()
card.b.onClick()
card.d.onClick()
card.e.onClick()
eq(table.concat(clicked, ","), "global,dotted,later,fn", "cards call a global, a dotted name, a global defined later and a function")
local brief = menu.getPage("card_mod", "brief")
check(brief ~= nil, "the mod's page has a number")
menuPage = 1
card.c.onClick()
check(menuPage == 28 and P.view and P.view.id == "brief", "a page: card from config.toml opens the mod's page")
menuPage = 1
card.f.onClick()
check(menuPage == 28 and P.view and P.view.id == "brief", "a page: card registered from Lua opens it too")
-- A card added from Lua without its modId still finds a page only one mod has.
QM.Menu.registerMenuButton({ id = "g", title = "G", on_click = "page:brief" })
for _, b in ipairs(menu.menuButtons) do card[b.id] = b end
menuPage = 1
P.view = nil
card.g.onClick()
check(menuPage == 28 and P.view and P.view.id == "brief", "a page: card without its modId finds the one page with that id")
check(has("qmm-page-action") and has("qmm-page-close"), "the page has its button and a way back to the list")
click("qmm-page-action")
eq(clicked[#clicked], "dotted", "the page's button calls its dotted name")
eq(Mods.backAction(), "qmm-page-close", "Escape on a page goes back to the list")
back()
check(P.view == nil and P.tab == "pages", "the list of pages")
check(has("qmm-pg-1"), "the page is listed")
click("qmm-pg-1")
eq(P.view and P.view.id, "brief", "a click on it opens it")
P.view = nil
-- Its number, set as menuPage, opens it the same way.
menuPage = brief
P.redirect()
check(menuPage == 28 and P.view and P.view.id == "brief", "the page's number opens it on QuarterMaster's page")
P.view = nil
-- The cards on Operations.
P.open("operations")
check(has("qmm-tab-operations") and has("qmm-tab-pages"), "cards and pages bring their tabs")
check(has("qmm-card-1") and has("qmm-card-4") and not has("qmm-card-5"), "four cards to a page")
check(has("qmm-cards-next"), "and a page of the rest")
clicked = {}
click("qmm-card-1")
eq(clicked[1], "global", "a card's click runs it")
-- A card's page stays under Operations, and its way back goes there.
P.open("operations")
card.c.onClick()
check(P.tab == "operations" and P.view and P.view.id == "brief", "a card's page opens under Operations")
check(has("qmm-tab-operations") and has("qmm-page-close"), "with its way back")
back()
check(P.view == nil and P.tab == "operations", "back goes to the cards, not the list of pages")
P.open("operations", brief and menu.customPages[brief].qmPage)
check(P.tab == "operations" and P.view and P.view.id == "brief", "QM.Page.open with a tab and a page: on that tab")
P.view = nil

-- QuarterMaster's old screen numbers open their tabs.
for n, t in pairs({ [85] = "operations", [86] = "settings", [87] = "controls" }) do
  menuPage = n
  P.redirect()
  check(menuPage == 28 and P.tab == t, n .. " opens " .. t)
end

-- A mod's own screen: listed under Mod pages, drawn over the game's menu backdrop.
local drawn = 0
local screen = menu.allocatePage("card_mod", "stats", function() drawn = drawn + 1 end, noop)
P.open("pages")
check(has("qmm-pg-2"), "a mod's own screen is listed after its pages")
click("qmm-pg-2")
eq(menuPage, screen, "and opens its screen")
local panels = 0
MainMenu = { panelBackdrop = function() panels = panels + 1 end }
local before = headers
eq(drawState1(), nil, "the game's menu does not draw over it")
check(drawn == 1 and headers == before + 1, "the mod's screen is drawn under the game's menu header")
eq(panels, 1, "over the game's own page backdrop")
MainMenu = nil
menuPage = 1
eq(drawState1(), "game", "the game's own screens are the game's")

-- Locked rows and text rows.
local setCalls = {}
QM.Menu.registerOption("lock_mod", "Lock Mod", { id = "mode", label = "Mode", option_type = "cycle",
  options = { "Easy", "Custom" }, default = "Easy", set = function(v) setCalls[#setCalls + 1] = v end })
menu.applyConfigs({
  lock_mod = {
    name = "Lock Mod",
    options = {
      { id = "mode", label = "Mode", option_type = "cycle", options = { "Easy", "Custom" }, default = "Easy" },
      { id = "count", label = "Count", option_type = "cycle", options = { 1, 2, 3 }, default = 1,
        locked_if = { option_id = "mode", equals = { "Easy" } } },
      { id = "always", label = "Always", option_type = "checkbox", default = false, locked = true },
      { id = "name", label = "Name", option_type = "text", default = "", max_length = 5, placeholder = "Name" },
      { id = "go", label = "Go", option_type = "button", on_click = "exampleStart" },
    },
  },
})
P.open("settings")
for i, m in ipairs(menu.modList) do if m == "lock_mod" then menu.activeModIndex = i end end
menu.openSubmenu.lock_mod = nil
eq(ids(menu.getVisibleOptions("lock_mod")), "mode,count,always,name,go", "lock_mod page")
check(not has("qmm-opt-2-next") and not has("qmm-opt-2-prev"), "a row locked by locked_if takes no click")
eq(click("qmm-opt-2-next"), false, "and a click on it does nothing")
eq(QM.settings.lock_mod.count, 1, "its value stays")
check(not has("qmm-opt-3"), "a locked row takes no click")
eq(QM.settings.lock_mod.always, false, "and keeps its value")
click("qmm-opt-1-next")
eq(QM.settings.lock_mod.mode, "Custom", "the row it names still changes")
eq(setCalls[#setCalls], "Custom", "a config.toml option keeps the set its module gave it")
click("qmm-opt-2-prev")
eq(QM.settings.lock_mod.count, 3, "unlocked once locked_if no longer holds; the left arrow steps back")
menu.registerOption("lock_mod", "Lock Mod", { id = "always", label = "Always", option_type = "checkbox",
  default = false, locked = function() return QM.settings.lock_mod.mode == "Custom" end })
check(not has("qmm-opt-3"), "locked by a function")
clicked = {}
click("qmm-opt-5")
eq(clicked[1], "global", "a button row runs its on_click")

click("qmm-opt-4")
check(menu.typing ~= nil, "a text row takes the keyboard on a click")
check(menu.typeText("Ab") and menu.typeText("cdefg"), "typed text is taken")
eq(menu.typing.text, "Abcde", "held to max_length")
menu.typeKey("backspace")
eq(menu.typing.text, "Abcd", "backspace")
menu.typeKey("escape")
check(menu.typing == nil and QM.settings.lock_mod.name == "", "escape drops the typing")
click("qmm-opt-4")
menu.typeText("Zed")
menu.typeKey("return")
check(menu.typing == nil and QM.settings.lock_mod.name == "Zed", "enter keeps it")
click("qmm-opt-4")
menu.typeText("s")
click("qmm-opt-1-next")
eq(QM.settings.lock_mod.name, "Zeds", "a click elsewhere keeps the typing")
eq(QM.settings.lock_mod.mode, "Easy", "and does what it does")
love.system = { getClipboardText = function() return "XY\nZ" end }
click("qmm-opt-4")
QM.settings.lock_mod.name = ""
menu.typing.text = ""
menu.typeKey("v", true)
eq(menu.typing.text, "XYZ", "ctrl+v pastes, without control characters")
menuPage = 1
check(menu.typeText("q") == false and menu.typing == nil, "leaving the page drops the typing")
local mono = { getWidth = function(_, s) return #s * 10 end }
eq(menu.fitLine(mono, "abcdef", 60), "abcdef", "a value that fits is drawn whole")
eq(menu.fitLine(mono, "abcdefgh", 60), "abc...", "a long one is cut with dots")
eq(menu.fitLine(mono, "abcdefgh_", 60, true), "defgh_", "while typing, its end shows")

-- A slider steps from min to max by step; a separator is a heading, with nothing to click.
menu.applyConfigs({
  slide_mod = {
    name = "Slide Mod",
    options = {
      { id = "head", label = "Numbers", option_type = "separator" },
      { id = "speed", label = "Speed", option_type = "slider", min = 0, max = 0.5, step = 0.1, default = 0.2 },
      { id = "size", label = "Size", option_type = "slider", min = 10, max = 25, step = 10, default = 12 },
      { id = "bare", label = "Bare", option_type = "slider" },
    },
  },
})
P.open("settings")
for i, m in ipairs(menu.modList) do if m == "slide_mod" then menu.activeModIndex = i end end
eq(ids(menu.getVisibleOptions("slide_mod")), "head,speed,size,bare", "slide_mod page")
check(not has("qmm-opt-1") and not has("qmm-opt-1-next"), "a separator takes no click")
click("qmm-opt-2-next")
eq(QM.settings.slide_mod.speed, 0.3, "one step up, a plain 0.3")
click("qmm-opt-2-next") click("qmm-opt-2-next")
eq(QM.settings.slide_mod.speed, 0.5, "to its max")
check(not has("qmm-opt-2-next") and has("qmm-opt-2-prev"), "which is the end")
click("qmm-opt-3-prev")
eq(QM.settings.slide_mod.size, 10, "a value between two steps goes to the step below")
check(not has("qmm-opt-3-prev"), "its min")
click("qmm-opt-3-next") click("qmm-opt-3-next")
eq(QM.settings.slide_mod.size, 25, "a last step past max stops at max")
click("qmm-opt-3-prev")
eq(QM.settings.slide_mod.size, 20, "and back on the steps")
click("qmm-opt-4-prev")
eq(QM.settings.slide_mod.bare, -1, "with no min, max or step: by 1 from 0")
texts = {}
Mods.draw()
local slid = "\n" .. table.concat(texts, "\n") .. "\n"
check(slid:find("\nNUMBERS\n", 1, true) and slid:find("\n0.5\n", 1, true) and slid:find("\n20\n", 1, true), "the heading and the values are drawn")

-- An error in a mod's function goes to the log, with the mod's name and what failed.
do
  local log, wasPrint = {}, print
  print = function(s) log[#log + 1] = tostring(s) end
  local function boom() error("boom") end
  local function logged(what, words)
    local last = log[#log] or ""
    local all = last:find("boom", 1, true) and last:find("Bad Mod", 1, true) and last:find(words, 1, true)
    log = {}
    print = wasPrint
    check(all, what .. ": " .. last)
    print = function(s) log[#log + 1] = tostring(s) end
  end
  menu.applyConfigs({ bad_mod = { name = "Bad Mod" } })
  menu.registerOption("bad_mod", "Bad Mod", { id = "a", label = "A", option_type = "checkbox", default = true, set = boom })
  logged("set as the option is registered", "set of option a")
  menu.setOptionValue("bad_mod", menu.optionsByMod.bad_mod.options[1], false)
  logged("set on a change", "set of option a")
  local locked = { id = "b", label = "B", option_type = "checkbox", locked = boom, get = boom }
  menu.isOptionLocked("bad_mod", locked)
  logged("locked", "locked of option b")
  menu.isOptionLocked("bad_mod", locked)
  local again = #log
  menu.getOptionValue("bad_mod", locked)
  logged("get", "get of option b")
  menu.runHandler("bad_mod", boom)
  logged("a function on_click", "on_click")
  badClick = boom
  menu.runHandler("bad_mod", "badClick")
  logged("a named on_click", "on_click badClick")
  menu.registerMenuButton({ id = "bad", title = "Bad", modId = "bad_mod", onClick = boom, priority = 999 })
  P.open("operations")
  P.click("qmm-card-1")
  logged("a card", "card bad")
  print = wasPrint
  eq(again, 0, "what runs every frame is written once")
end

-- A card added again: its icon is loaded and it is sorted, in the old one's place.
do
  local many = #menu.menuButtons
  love.filesystem = { getInfo = function(p) return p == "new.png" end, newFileData = function(p) return p end }
  love.graphics = setmetatable({ newImage = function(d) return "image of " .. d end }, { __index = function() return noop end })
  menu.registerMenuButton({ id = "bad", title = "Better", modId = "bad_mod", icon = "new.png", priority = -5 })
  eq(#menu.menuButtons, many, "the same card, not another")
  local last = menu.menuButtons[many]
  eq(last.title, "Better", "moved to its new priority")
  eq(last.iconImage, "image of new.png", "with its icon")
end

-- Controls: a key's box captures it; a conflict asks, and nothing else takes a click meanwhile.
local input = QM.Input
input.registerAction({ id = "example_fire", name = "Fire", tab = "uncategorized", defaultPrimary = "f" })
P.open("controls")
input.activeTab = "uncategorized"
check(has("qmm-bind1-1") and has("qmm-bind2-1") and has("qmm-kbreset-1"), "an action's two boxes and its reset")
input.actionMap.example_fire.description = "Fires at once"
texts = {}
Mods.draw()
check(table.concat(texts, "\n"):find("Fires at once", 1, true), "an action's description is in its row")
click("qmm-bind1-1")
check(input.capturingAction == "example_fire" and input.capturingSlot == 1, "a box waits for keys")
click("qmm-bind1-1")
eq(input.capturingAction, nil, "a second click lets it go")
click("qmm-bind2-1")
P.open("about")
eq(input.capturingAction, nil, "another tab ends the wait")
P.open("controls")
input.pendingConflict = { actionId = "example_fire", slot = 1, newKey = "g", conflictingId = "example_fire", conflictingSlot = 2 }
local now = P.ids()
eq(table.concat(now, ","), "qmm-conf-replace,qmm-conf-both,qmm-conf-cancel", "a conflict takes only its own choices")
eq(Mods.backAction(), "qmm-conf-cancel", "Escape leaves the keys as they were")
back()
eq(input.pendingConflict, nil, "the conflict is gone")
menu_controlsButton()
eq(P.tab, "controls", "the old Keybinds button opens Controls")

-- About: QuarterMaster, the mods, and the game's own guide, whose Back comes here.
P.open("about")
texts = {}
Mods.buttons()
Mods.draw()
local all = table.concat(texts, "\n")
check(all:find("3.0.0", 1, true) and all:find("Mod A", 1, true), "About shows the version and the mods' names")
local before = guideOpened
click("qmm-guide")
check(P.guide and guideOpened == before + 1, "the guide is the game's page")
eq(#P.ids(), 0, "while it shows, QuarterMaster has no buttons")
Mods.buttons()
eq(Mods.actions[1].id, "menu_modLink", "the keyboard walks the game's own buttons")
Mods.activate("menu_modLink")
eq(guideClicks[#guideClicks], "menu_modLink", "its clicks are the game's")
Mods.activate("menu_closeMods")
check(not P.guide and P.tab == "about" and menuPage == 28, "its Back comes back to About")

-- An option a module registers before the settings load (at the top of its file) gets its
-- saved value when they load: its set function, every modSettings name, 1/0 for a switch.
QM = nil
modSettings = nil
love.filesystem = {
  getInfo = function(name) return name == "saveModSettings.lua" end,
  read = function() return "return { example_mod2 = { early = true } }" end,
  write = noop,
}
local early = dofile(dir .. "/menu_runtime.lua")
local setTo = {}
early.registerOption("example_mod2", "Example", { id = "early", label = "Early", option_type = "checkbox",
  default = false, set = function(v) setTo[#setTo + 1] = v end })
early.applyConfigs({})
eq(setTo[#setTo], true, "set gets the saved value")
eq(modSettings.early, 1, "modSettings has it as 1")
eq(modSettings.earlyEnabled, 1, "under its Enabled name too")
eq(QM.settings.example_mod2.early, true, "QM.settings has it")

-- Only what the player changed is stored, so an update's new default reaches everyone else. The file
-- is one from before 4.0.0, with every option's value in it.
do
  local file, writes = "return { m = { a = true, b = 1, c = 'x', gone = 5 }, off_mod = { z = true } }", 0
  love.filesystem = {
    getInfo = function(name) return name == "saveModSettings.lua" end,
    read = function() return file end,
    write = function(_, s) file, writes = s, writes + 1 end,
  }
  local wasSer = package.loaded["includes/ser"]
  package.loaded["includes/ser"] = function(t)
    local out = {}
    for m, opts in pairs(t) do
      local o = {}
      for k, v in pairs(opts) do o[#o + 1] = k .. "=" .. (type(v) == "string" and string.format("%q", v) or tostring(v)) end
      out[#out + 1] = m .. "={" .. table.concat(o, ",") .. "}"
    end
    return "return {" .. table.concat(out, ",") .. "}"
  end
  -- A start of the game with these defaults; b is a switch written as 1 in the file.
  local function start(a, b, c)
    QM, modSettings = nil, nil
    local m = dofile(dir .. "/menu_runtime.lua")
    m.applyConfigs({ m = { name = "M", options = {
      { id = "a", label = "A", option_type = "checkbox", default = a },
      { id = "b", label = "B", option_type = "checkbox", default = b },
      { id = "c", label = "C", option_type = "text", default = c } } } })
    return m, (loadstring or load)(file)()
  end
  local m, saved = start(true, true, "y")
  eq(writes, 1, "the old file is cleaned at the start")
  eq(saved.m.a, nil, "a value that is the default goes") eq(saved.m.b, nil, "a switch stored as 1 too")
  eq(saved.m.c, "x", "a changed one stays") eq(saved.m.gone, 5, "one nobody knows is left alone")
  eq(saved.off_mod.z, true, "and a mod that is off")
  eq(QM.settings.m.a, true, "the value in use is the same") eq(QM.settings.m.c, "x", "as the changed one")
  m, saved = start(false, true, "z")
  eq(QM.settings.m.a, false, "an update's new default is in use") eq(QM.settings.m.c, "x", "what was changed is kept")
  eq(writes, 1, "nothing to clean, nothing written")
  m.setOptionValue("m", m.optionsByMod.m.options[1], true)
  saved = (loadstring or load)(file)()
  eq(saved.m.a, true, "a change is stored") eq(saved.m.b, nil, "alone")
  m.setOptionValue("m", m.optionsByMod.m.options[1], false)
  eq((loadstring or load)(file)().m.a, nil, "set back to the default it follows it again")
  package.loaded["includes/ser"] = wasSer
end

-- With no mod that has a config, neither the menu nor the input runtime is there: the page still
-- opens, on About, from the Mods button and from everything else that opens it.
QM = nil
Mods = { page = 28, actions = {}, open = function() menuPage = 28 end, buttons = noop, draw = noop,
  activate = noop, backAction = function() return "menu_closeMods" end }
package.loaded["includes/modsMenu"] = Mods
package.loaded["qm"] = nil
aboutText = "return { version = '3.0.1', mods = { { id = 'b', name = '" .. ("Long name "):rep(12) .. "', version = '1.0.0' } } }"
drawState1 = function() return "game" end
dofile(dir .. "/qm_page_runtime.lua")
P = QM.Page
check(P ~= nil and QM.Menu == nil and QM.Input == nil, "the page is there without the menu runtime")
local function opens(what, open)
  menuPage, buttons = 1, {}
  local ok, err = pcall(function()
    open()
    Mods.buttons()
    Mods.draw()
    P.wheel(1)
  end)
  check(ok, "without the menu runtime, " .. what .. ": " .. tostring(err))
  eq(menuPage, 28, what .. " opens the page")
  eq(P.tab, "about", what .. " ends on About")
  local ids = table.concat(P.ids(), " ")
  check(ids:find("qmm%-tab%-about") and ids:find("menu_closeMods"), what .. ": About and Back are there")
  for _, t in ipairs({ "settings", "operations", "controls", "pages" }) do
    check(not ids:find("qmm-tab-" .. t, 1, true), what .. ": no " .. t .. " tab")
  end
end
opens("the Mods button", function() Mods.open() end)
texts = {}
Mods.buttons()
Mods.draw()
all = table.concat(texts, "\n")
check(all:find("3.0.1", 1, true) and all:find("Long name", 1, true), "without a mod config too: the version and the names")
for _, t in ipairs({ "settings", "operations", "controls", "pages", "about" }) do
  opens("QM.Page.open " .. t, function() P.open(t) end)
end
opens("a page", function() P.open(nil, { id = "p", title = "P", action_label = "Go", action_on_click = "x" }) end)
opens("the options button", function() menu_modOptionsButton() end)
opens("the cards button", function() menu_modOpsButton() end)
opens("the keybinds button", function() menu_controlsButton() end)
for _, old in ipairs({ 85, 86, 87 }) do
  opens("old screen " .. old, function() menuPage = old drawState1() end)
end
check(pcall(P.click, "qmm-tab-about"), "a tab can be clicked")
P.click("qmm-guide")
check(P.guide, "the guide opens")
Mods.activate("menu_closeMods")
check(not P.guide, "and closes")
P.click("menu_closeMods")
eq(menuPage, 1, "Back goes to the main menu")

if failures > 0 then
  print(failures .. " check(s) failed")
  os.exit(1)
end
print("ok")
