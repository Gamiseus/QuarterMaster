-- Example Mod: what was bought and who was hired in the camp comes along to the next battle.
-- Wiki: https://gamiseus.github.io/wiki/scenes/#from-lua-qmscenes
local function flag(name, ...) return QM.Scenes.flag("example_mod", name, ...) end

QM.Events.on("battle_start", function()
  if QM.Mode.name() ~= "campaign" then return end
  for _, soldier in ipairs(player.deployedTroops) do
    if soldier.playerControlled == 1 then
      if flag("grenades") then soldier.lootFrag = soldier.lootFrag + 2 end
      if flag("meal") then soldier.morale = soldier.maxMorale end
    end
  end
  flag("grenades", nil)
  flag("meal", nil)
  if flag("doyle_hired") and not flag("doyle_out") then
    flag("doyle_out", true)
    createGrunt(300, 640)
    local doyle = player.deployedTroops[#player.deployedTroops]
    doyle.name, doyle.tag = "Sgt. Doyle", "sarge"
  end
end, "example_mod")

-- Twenty supplies for a battle won.
QM.Events.on("scene_opened", function(id, how)
  if how.kind == "battle" and how.result.outcome == "won" then QM.Resources.give(nil, "supplies", 20) end
end, "example_mod")
