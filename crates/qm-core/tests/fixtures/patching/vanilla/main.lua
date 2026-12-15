-- Synthetic excerpt for the QuarterMaster golden tests. Invented code, not the game's.
local utf8 = require("utf8")
require "includes/settings"
require "includes/drawFiles"
require "includes/directives"
require "includes/urb_engine"

function love.load()
  repairSound = love.audio.newSource("sounds/repair.wav", "static")
  setOptionVolume()
  tensionLoop:setLooping(true)
end

function love.update(dt)
  if(pause == 0) then
    runTime0(dt)
  end
end

function love.keypressed(key)
  if(key == "h") then
    for i=1, #player.deployedTroops, 1 do
      if(player.deployedTroops[i].selected == 1) then
        player.deployedTroops[i].targetx = player.deployedTroops[i].x
        player.deployedTroops[i].targety = player.deployedTroops[i].y
        if(spamTimer <= 0) then
          spamTimer = 0.5
        end
      end
    end
  end
end

function classicSync()
  mnb3Tomnb2_maxWave = player.maxWave
end
