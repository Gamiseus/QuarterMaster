-- Example Mod: what qm.toml's [hud] can't hold: a button with a target, portraits, a crate to click,
-- a panel, and orders drawn on the ground.
-- Wiki: https://gamiseus.github.io/wiki/battle-screen/#the-battles-screen-from-lua-qmhud

-- The radio menu's button (its event is set in qm.toml).
QM.Events.on("example_mod:supplies_asked", function()
  QM.Resources.give(nil, "supplies", 3)
end, "example_mod")

-- A button that waits for a click on an enemy in sight, and keeps him in sight for a minute.
QM.Hud.button("example_mod:mark", {
  icon = "sniper_skill_1", name = "Mark", text = "Keeps an enemy in sight for a minute.",
  order = 1, cooldown = 45,
  target = { kind = "soldier", side = "axis", reach = 900 },
  enabled_if = function() return player.bcModNight ~= 1, "Too dark" end,
  on_click = function(target) target.soldier.flagged = 60 end,
})

-- Teams of two in place of the faces, in the order the player drags them into.
local teams = {}

local function alive(s) return s.dead == 0 and s.health > 0 end

QM.Events.on("battle_start", function()
  teams = {}
  for _, s in ipairs(player.deployedTroops) do
    if s.playerControlled == 1 then
      local last = teams[#teams]
      if last and #last.men < 2 then last.men[2] = s
      else teams[#teams + 1] = { name = "Team " .. #teams + 1, men = { s } } end
    end
  end
end, "example_mod")

local function select_team(team)
  for _, s in ipairs(player.deployedTroops) do s.selected = false end
  for _, s in ipairs(team.men) do s.selected = alive(s) end
end

QM.Hud.portraits("example_mod:teams", {
  keys = true,                                    -- 1 to 9 click them
  items = function()
    for _, team in ipairs(teams) do
      local health, up = 0, 0
      for _, s in ipairs(team.men) do
        if alive(s) then health, up = health + s.health / s.maxHealth, up + 1 end
      end
      team.soldier = team.men[1]                  -- whose face it shows
      team.health, team.number = health / #team.men, up
      team.warning = up > 0 and team.health < 0.4
      team.selected = team.men[1].selected or team.men[#team.men].selected
    end
    return teams
  end,
  on_click = select_team,
  on_double_click = function(team) QM.Camera.look(team.men[1].x, team.men[1].y) end,
  on_reorder = function(team, from, to) table.insert(teams, to, table.remove(teams, from)) end,
})

-- The crate of [[map.place]]: a click on it opens the panel below.
QM.Hud.clickable("example_mod:crate", {
  at = function()
    local found = {}
    for _, o in ipairs(QM.Map.objects({ object = "crate", placed = true })) do found[#found + 1] = o.entry end
    return found
  end,
  text = "Field radio", radius = 30,
  on_click = function(crate) QM.Hud.open("example_mod:radio", crate) end,
})

-- A window over the battle, which stands still while it is open. draw gets the room inside it.
QM.Hud.panel("example_mod:radio", {
  title = "Field radio", w = 380, h = 210, pause = true,
  draw = function(x, y, w, h, crate)
    local U = QM.UI
    local y2 = U.paragraph("Headquarters trades supplies for a look at the enemy.", x, y, w, 17)
    U.row("Supplies", QM.Resources.get(nil, "supplies"), x, y2 + 8, w)
    U.button("SPOT THE ENEMY (2)", x, y + h - 44, 200, 40, {
      state = QM.Resources.can(nil, { supplies = 2 }) and "main" or "off",
      run = function()
        QM.Resources.spend(nil, { supplies = 2 })
        QM.Abilities.reveal(20)
        QM.Hud.close("example_mod:radio")
      end,
    })
  end,
})

-- Drag with the right button: the selected soldiers take up the line.
QM.Hud.ground("example_mod", {
  dragging = function(g)
    if g.button ~= 2 then return end
    love.graphics.setColor(0.9, 0.8, 0.4)
    love.graphics.line(g.x0, g.y0, g.x, g.y)
    return true                                   -- no selection box
  end,
  on_drag = function(g)
    if g.button ~= 2 then return end
    local men = {}
    for _, s in ipairs(player.deployedTroops) do if s.selected and alive(s) then men[#men + 1] = s end end
    for i, s in ipairs(men) do
      local part = #men > 1 and (i - 1) / (#men - 1) or 0.5
      s.targetx, s.targety = g.x0 + (g.x - g.x0) * part, g.y0 + (g.y - g.y0) * part
    end
    return true                                   -- not the game's any more
  end,
})
