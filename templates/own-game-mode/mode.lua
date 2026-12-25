-- Example Mod: Holdout's battles. The enemy attacks again and again, and whoever still holds the
-- start line after four minutes has won. Won with the whole squad fit, the next battle follows at
-- once, by night.
-- Change first: HOLD and EVERY, then what `finished` answers.
-- Wiki: https://gamiseus.github.io/wiki/making-a-game-mode/#a-mode-in-lua-qmmode
local MODE = "example_mod:holdout"
local HOLD, EVERY = 240, 40             -- seconds to hold, and between two attacks

-- The game's own assault on the front line, bigger from battle to battle.
local function attack()
  frontalAssault(alliedFrontLine(), 3 + QM.Mode.run().battle)
  QM.Events.after(EVERY, attack, "example_mod")
end

-- Also when a battle that was left goes on: missionTime is where it stood.
QM.Events.on("battle_start", function()
  if QM.Mode.name() ~= MODE then return end
  QM.Events.after(EVERY, attack, "example_mod")
  QM.Events.after(HOLD - player.missionTime, function() QM.Mode.finish("won") end, "example_mod")
end, "example_mod")

QM.Mode.define(MODE, {
  -- A battle has ended. What this gives back comes next; nothing: the mode's page.
  finished = function(result, run)
    local kills = (QM.Save.get("example_mod", "kills") or 0) + result.kills
    QM.Save.set("example_mod", "kills", kills)     -- in the mode's save, not the Campaign's
    QM.Mode.word(kills .. " KILLS")                -- on its card
    if result.outcome == "won" and #result.lived == 6 and not run.over then
      return { battle = { conditions = { "night_op" } } }
    end
  end,
})
