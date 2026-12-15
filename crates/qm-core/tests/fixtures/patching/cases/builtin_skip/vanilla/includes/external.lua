-- Synthetic excerpt for the QuarterMaster golden tests. Invented code, not the game's.
local scoreQueue = {}

function uploadScoresHelper(handle, scorez)
  table.insert(scoreQueue, scorez)
end

function flushScores()
  scoreQueue = {}
end
