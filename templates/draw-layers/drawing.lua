-- Example Mod: the game's drawing layers. Loaded by qm.toml.
-- Change first: which soldiers come last, and what the arrow looks like.
-- Wiki: https://gamiseus.github.io/wiki/particles-and-decals/#drawing-the-games-layers-qmdraw

-- The player's side last, so it is on top.
QM.Draw.take("soldiers", function(list, draw, layer, pass)
  local ordered = {}
  for _, soldier in ipairs(list) do
    if soldier.faction ~= "allied" then ordered[#ordered + 1] = soldier end
  end
  for _, soldier in ipairs(list) do
    if soldier.faction == "allied" then ordered[#ordered + 1] = soldier end
  end
  pass(ordered)
end, "example_mod")

-- A small arrow over each selected soldier, above the roofs and trees.
QM.Draw.at("sky", function()
  for _, soldier in ipairs(player.deployedTroops) do
    if soldier.selected and soldier.dead == 0 then
      local x, y = soldier.x, soldier.y - 30
      love.graphics.polygon("fill", x - 6, y - 8, x + 6, y - 8, x, y)
    end
  end
end, "example_mod")

-- Sparks thrown off a hit, fading as they slow.
QM.Particles.register("example_mod_spark", {
  setup = function(p, x, y, rotation)
    p.sprite = "muzzleSpark"       -- any global image
    p.velocity = 220
    p.drag = 6
    p.fade = 8
    p.lifeSpan = 0.6
  end,
})

QM.Events.on("soldier_killed", function(soldier)
  QM.Particles.spawn("example_mod_spark", soldier.x, soldier.y, math.rad(90))
end, "example_mod")
