-- Example Mod: code recipes for the battle. Loaded by qm.toml.
-- A message on a timer, a box drawn on the battle screen, a button on that box, the click on
-- the map after it (sandbags where you click), and reinforcements as the waves go on.
local ExampleMod = _G.ExampleMod or {}   -- the mod's table, shared by all its files
_G.ExampleMod = ExampleMod

-- On a timer: a message every 30 seconds of battle (the clock stops while the game is paused).
local function every_30_seconds()
  anounceStuff("EXAMPLE MOD: 30 MORE SECONDS")
  QM.Events.after(30, every_30_seconds, "example_mod")
end

QM.Events.on("battle_start", function()
  QM.Events.after(30, every_30_seconds, "example_mod")
end, "example_mod")

-- Drawing on the battle screen, over everything the game draws there.
local draw_battle = drawState0
function drawState0(...)
  local r = { draw_battle(...) }
  -- The battle is drawn moved by the camera: add player.screenx and screeny to stay put.
  local x, y = 1180 + player.screenx, 560 + player.screeny
  love.graphics.setColor(0, 0, 0, 0.6)
  love.graphics.rectangle("fill", x, y, 80, 30)
  love.graphics.setColor(1, 1, 1, 1)
  love.graphics.printf("SANDBAGS", x, y + 8, 80, "center")
  return unpack(r)
end

-- A button on the box. The game makes its list of buttons again every 0.05 seconds, so the
-- button goes back in each time it does.
local build_buttons = buttonEngine
function buttonEngine(...)
  local r = { build_buttons(...) }
  if butCpt == 0 then                     -- the list was made again just now
    buttons[#buttons + 1] = Button.new(1180 + player.screenx, 560 + player.screeny, 80, 30,
      "example_mod_sandbags", "active", true, "Sandbags: click a spot")
  end
  return unpack(r)
end

-- Paying for it: tactical points in Classic and its modes. The Campaign has none, so it is free
-- there. noTp() is the game's own "not enough TP" line and sound.
function ExampleMod.pay(tp)
  if player.gameType ~= 1 then return true end
  if player.tp < tp then noTp() return false end
  player.tp = player.tp - tp
  return true
end

-- The next click goes to the mod. The game's prompts are 1 to 109 and QuarterMaster's from
-- 9001: take a number of your own between them.
ExampleMod.SANDBAGS_PROMPT = 5101

-- A click on the button calls <label>Button.
function example_mod_sandbagsButton()
  buttoned = 1                            -- this click is the button's: no move order
  mousePrompt = ExampleMod.SANDBAGS_PROMPT
  mousePromptLock = 1                     -- the prompt waits for the next click
end

-- The click on the map after the button: sandbags where it lands. qm.toml calls this first
-- thing in love.mousereleased (main.lua makes that function after this file loads).
function ExampleMod.released(x, y, button)
  if mousePrompt ~= ExampleMod.SANDBAGS_PROMPT or mousePromptLock ~= 0 then return end
  if button == 2 or player.gameState ~= 0 then
    mousePrompt = 0                       -- a right click, or one in the menus, puts the button away
  elseif button == 1 and distanceCheck(x, y, selectionX, selectionY) < 25 then  -- a click, not a drag
    mousePrompt = 0
    mousePromptLock = 1                   -- the game's own click code leaves this click alone
    if ExampleMod.pay(2) then
      QM.Map.place("sandBags", x + player.screenx, y + player.screeny)
      buildSound:clone():play()           -- the game's sound for building
    end
  end
end

-- Spawning: a Sherman of your own at wave 5, and four SS men at wave 10 (Classic's waves).
QM.Events.on("wave_start", function(wave)
  if wave == 5 then
    QM.Vehicles.spawn("sherman")
  elseif wave == 10 then
    QM.Waves.spawn({ units = { { unit = "ss", count = 4 } } })
  end
end, "example_mod")

-- Going through the soldiers: at each wave, the player's wounded soldiers get 10 health back,
-- with a line over each one. A soldier at 10 or less is out of action and is left alone.
QM.Events.on("wave_start", function(wave)
  for _, s in ipairs(player.deployedTroops) do
    if s.playerControlled == 1 and s.health > 10 and s.health < s.maxHealth then
      s.health = math.min(s.maxHealth, s.health + 10)
      floatyText(s, "+10")
    end
  end
end, "example_mod")

return ExampleMod
