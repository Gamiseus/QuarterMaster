-- Runs QuarterMaster's menu runtime outside the game, with the game's drawing and buttons
-- stubbed. Called by qm-core's menu runtime tests:
--   lua menu_harness.lua <path to menu_runtime.lua>
-- Prints FAIL lines and exits non-zero when a check fails.

local runtime_path = arg[1]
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
}
local font = { getWidth = function() return 10 end }
bigFont, cardFont, nonoFont = font, font, font
Button = { new = function(x, y, w, h, label) return { label = label } end }
buttons = {}
menuPage = 86

local menu = dofile(runtime_path)
menu.savedSettings = { example_mod = { advanced = true, flag = false } }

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

local function ids(list)
  local out = {}
  for _, o in ipairs(list) do out[#out + 1] = o.id end
  return table.concat(out, ",")
end
local function page()
  buttons = {}
  menu.registerModOptionsButtons()
  menu.drawModOptions()
  return ids(menu.getVisibleOptions("example_mod"))
end
local function click(n) _G["qm_opt_" .. n .. "Button"]() end

-- The top page: a submenu is one row; an option naming no submenu stays on the top page.
eq(page(), "speed,advanced,stray", "top page")
eq(QM.settings.example_mod.advanced, nil, "a submenu holds no value")
eq(menu.savedSettings.example_mod.advanced, nil, "a value saved under a submenu's id is dropped")
eq(menu.getOptionValue("example_mod", { id = "advanced", option_type = "submenu" }), nil, "and none is read back")

-- Opening it shows its own options; show_if hides one until its switch is on.
click(2)
eq(menu.currentSubmenu("example_mod"), "advanced", "the row opens the submenu")
eq(page(), "flag,inner", "submenu page, extra hidden while flag is off")
click(1)
eq(QM.settings.example_mod.flag, true, "a switch in a submenu changes its option")
eq(page(), "flag,extra,inner", "extra shows once flag is on")
QM.settings.example_mod.flag = 1
eq(page(), "flag,extra,inner", "show_if = true also matches a switch saved as 1")
eq(ids(menu.getVisibleOptions("example_mod", nil)), "flag,extra,inner", "no submenu given: the open one")

-- A submenu inside a submenu; Back goes up one level at a time.
click(3)
eq(page(), "deep", "a nested submenu")
_G.qm_opt_backButton()
eq(page(), "flag,extra,inner", "Back goes up to the parent submenu")
click(3)
-- The open submenu hidden by show_if: the page falls back to the one it sits in.
QM.settings.example_mod.speed = false
eq(menu.currentSubmenu("example_mod"), "advanced", "a hidden submenu closes to its parent")
eq(page(), "flag,extra", "and its row is gone")
_G.qm_opt_backButton()
eq(menu.currentSubmenu("example_mod"), nil, "Back from a submenu reaches the top page")
eq(menuPage, 86, "without leaving the options screen")
_G.qm_opt_backButton()
eq(menuPage, 1, "Back on the top page leaves the screen")

-- Entering the screen again starts on the top page.
menu.openSubmenu.example_mod = "advanced"
menu_modOptionsButton()
eq(menu.currentSubmenu("example_mod"), nil, "the options screen opens on the top page")

-- Without submenus, getVisibleOptions behaves as before.
menu.registerOption("plain_mod", "Plain", { id = "a", label = "A", option_type = "checkbox", default = true })
menu.registerOption("plain_mod", "Plain", { id = "b", label = "B", option_type = "checkbox", default = true,
  show_if = { option_id = "a", equals = { false } } })
eq(ids(menu.getVisibleOptions("plain_mod")), "a", "show_if still hides on a mod with no submenus")
menu.registerOption("plain_mod", "Plain", { id = "c", label = "C", option_type = "checkbox", default = true,
  show_if = { option_id = "a", values = { false } } })
eq(ids(menu.getVisibleOptions("plain_mod")), "a", "show_if takes values as config.toml does")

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
  buttons = {}
  menu.registerModOptionsButtons()
  menu.drawModOptions()
  local list, pageIdx, totalPages = menu.getPagedOptions("long_mod")
  return ids(list), pageIdx, totalPages
end
local shown, pageIdx, totalPages = onScreen()
eq(totalPages, 3, "31 rows make three pages")
eq(shown, "o1,o2,o3,o4,o5,o6,o7,o8,o9,o10,o11,o12,o13,o14", "the first page holds 14 rows")
eq(pageIdx, 1, "page 1")
local hasPrev, hasNext = false, false
for _, b in ipairs(buttons) do
  if b.label == "qm_opt_page_prev" then hasPrev = true end
  if b.label == "qm_opt_page_next" then hasNext = true end
end
check(not hasPrev and hasNext, "page 1 has a Next button and no Previous")
qm_opt_page_nextButton()
shown, pageIdx = onScreen()
eq(pageIdx, 2, "Next turns the page")
eq(shown:match("^[^,]+"), "o15", "page 2 starts at the 15th row")
qm_opt_page_nextButton()
shown, pageIdx = onScreen()
eq(shown, "o29,o30,sub", "the last page holds the rest")
-- The submenu opens on its own first page; Back returns to the page it was opened from.
click(3)
shown, pageIdx, totalPages = onScreen()
eq(totalPages, 2, "the submenu has its own pages")
eq(pageIdx, 1, "and opens on its first")
menu.scrollOptions(-1)
shown, pageIdx = onScreen()
eq(pageIdx, 2, "the wheel down turns to the next page")
eq(shown, "s15,s16", "the submenu's second page")
menu.scrollOptions(-1)
shown, pageIdx = onScreen()
eq(pageIdx, 2, "the wheel stops at the last page")
menu.scrollOptions(1)
shown, pageIdx = onScreen()
eq(pageIdx, 1, "the wheel up turns back")
_G.qm_opt_backButton()
shown, pageIdx = onScreen()
eq(pageIdx, 3, "Back returns to the page the submenu was opened from")
-- Fewer rows than the page held (options hidden): the page moves back to the last one.
for i = 1, 30 do QM.Menu.optionsByMod.long_mod.options[i].show_if = { option_id = "o1", equals = { false } } end
shown, pageIdx, totalPages = onScreen()
eq(totalPages, 1, "with rows hidden there is one page")
eq(pageIdx, 1, "and the page follows")
-- Entering the screen starts on the first page.
menu.optionsPageIndex["long_mod/"] = 3
menu_modOptionsButton()
eq(menu.optionsPageIndex["long_mod/"], nil, "the options screen opens on page 1")

-- Mod Operations cards and pages: on_click from config.toml or from Lua, run when clicked.
playClickSound = noop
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
    pages = { { id = "brief", title = "Brief", action_label = "Go", action_on_click = "ExampleTable.open" } },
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
eq(menuPage, brief, "a page: card from config.toml opens the mod's page")
menuPage = 1
card.f.onClick()
eq(menuPage, brief, "a page: card registered from Lua opens it too")
-- A card added from Lua without its modId still finds a page only one mod has.
QM.Menu.registerMenuButton({ id = "g", title = "G", on_click = "page:brief" })
for _, b in ipairs(menu.menuButtons) do card[b.id] = b end
menuPage = 1
card.g.onClick()
eq(menuPage, brief, "a page: card without its modId finds the one page with that id")
buttons = {}
menu.customPages[brief].registerButtons()
_G.menu_custom_actionButton()
eq(clicked[#clicked], "dotted", "the page's button calls its dotted name")

-- Locked rows and text rows.
menuPage = 86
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
    },
  },
})
for i, m in ipairs(menu.modList) do if m == "lock_mod" then menu.activeModIndex = i end end
menu.openSubmenu.lock_mod = nil
page()
eq(ids(menu.getVisibleOptions("lock_mod")), "mode,count,always,name", "lock_mod page")
click(2)
eq(QM.settings.lock_mod.count, 1, "a row locked by locked_if ignores a click")
click(3)
eq(QM.settings.lock_mod.always, false, "a locked row ignores a click")
click(1)
eq(QM.settings.lock_mod.mode, "Custom", "the row it names still changes")
eq(setCalls[#setCalls], "Custom", "a config.toml option keeps the set its module gave it")
page()
click(2)
eq(QM.settings.lock_mod.count, 3, "unlocked once locked_if no longer holds (a click at the left steps back)")
menu.registerOption("lock_mod", "Lock Mod", { id = "always", label = "Always", option_type = "checkbox",
  default = false, locked = function() return QM.settings.lock_mod.mode == "Custom" end })
page()
click(3)
eq(QM.settings.lock_mod.always, false, "locked by a function")

click(4)
check(menu.typing ~= nil, "a text row takes the keyboard on a click")
check(menu.typeText("Ab") and menu.typeText("cdefg"), "typed text is taken")
eq(menu.typing.text, "Abcde", "held to max_length")
menu.typeKey("backspace")
eq(menu.typing.text, "Abcd", "backspace")
menu.typeKey("escape")
check(menu.typing == nil and QM.settings.lock_mod.name == "", "escape drops the typing")
click(4)
menu.typeText("Zed")
menu.typeKey("return")
check(menu.typing == nil and QM.settings.lock_mod.name == "Zed", "enter keeps it")
click(4)
menu.typeText("s")
click(1)
eq(QM.settings.lock_mod.name, "Zeds", "a click elsewhere keeps the typing")
eq(QM.settings.lock_mod.mode, "Easy", "and does what it does")
love.system = { getClipboardText = function() return "XY\nZ" end }
page()
click(4)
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
menuPage = 86

-- An option a module registers before the settings load (at the top of its file) gets its
-- saved value when they load: its set function, every modSettings name, 1/0 for a switch.
QM = nil
modSettings = nil
love.filesystem = {
  getInfo = function(name) return name == "saveModSettings.lua" end,
  read = function() return "return { example_mod2 = { early = true } }" end,
  write = noop,
}
local early = dofile(runtime_path)
local setTo = {}
early.registerOption("example_mod2", "Example", { id = "early", label = "Early", option_type = "checkbox",
  default = false, set = function(v) setTo[#setTo + 1] = v end })
early.applyConfigs({})
eq(setTo[#setTo], true, "set gets the saved value")
eq(modSettings.early, 1, "modSettings has it as 1")
eq(modSettings.earlyEnabled, 1, "under its Enabled name too")
eq(QM.settings.example_mod2.early, true, "QM.settings has it")

if failures > 0 then
  print(failures .. " check(s) failed")
  os.exit(1)
end
print("ok")
