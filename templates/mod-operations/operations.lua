-- Example Mod: the briefing page's button, and a screen the mod draws. See config.toml.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

function exampleStartOperation()        -- a plain global function
  print("[Example Mod] operation started")
end

-- A screen of its own: one function draws it, the other makes its buttons.
local battles = 0                        -- battles fought since the game started
QM.Events.on("battle_end", function() battles = battles + 1 end, "example_mod")

local function draw()
  love.graphics.printf("Example Mod statistics", 50, 200, 800, "left")
  love.graphics.printf("Battles fought: " .. battles, 50, 240, 800, "left")
  love.graphics.printf("Back", 35, 690, 100, "left")     -- the labels of the buttons below
  love.graphics.printf("Reset", 135, 690, 100, "left")
end

local function registerButtons()
  -- Button.new(x, y, width, height, label, status, hoverable, tooltip)
  buttons[#buttons + 1] = Button.new(32, 686, 60, 30, "example_mod_back", "active", true, "Back")
  buttons[#buttons + 1] = Button.new(132, 686, 70, 30, "example_mod_reset", "active", true, "Start the count again")
end

function example_mod_backButton()  -- clicking a button calls the global <label>Button
  QM.Page.open("pages")            -- back to Mod pages; menuPage = 1 is the main menu
end

function example_mod_resetButton()
  battles = 0
end

local pageNumber = QM.Menu.allocatePage("example_mod", "stats", draw, registerButtons)
-- Open it from any menu with: menuPage = pageNumber

-- The second card in config.toml calls this.
function ExampleMod.openStats()
  menuPage = pageNumber
end

return ExampleMod
