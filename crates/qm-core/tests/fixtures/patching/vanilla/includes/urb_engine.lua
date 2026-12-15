-- Synthetic excerpt for the QuarterMaster golden tests. Invented code, not the game's.
function newProfile()
  player.rank = 1
  player.borderLess = 0
  player.trenchModeRank = 0
end

function updateProfile()
  if(player.version < 3) then
    print("patching for 0.5.1")
    player.borderLess = 0
  end
end

function resetProfile()
  player.borderLess = 0
end

function reconReveal(x, y)
  for i=1, #player.hazards, 1 do
    if(distance(x, y, player.hazards[i].x, player.hazards[i].y) < 80) then
      player.hazards[i].hidden = 0
    end
  end
  -- check for hidden loot
  for ii=1, #player.lootables, 1 do
    player.lootables[ii].hidden = 0
  end
end

function scoutReveal(x, y)
  for i=1, #player.mines, 1 do
    player.mines[i].hidden = 0
  end
  -- check for hidden loot
  for ii=1, #player.lootables, 1 do
    player.lootables[ii].seen = 1
  end
end

function op_soundButton()
  player.sound = 1 - player.sound
end

function op_musicButton()
  player.music = 1 - player.music
end

function setDamage(unit)
  unit.damage = 10 * unit.level
  unit.armor = 4 * unit.level
end
