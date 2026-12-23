-- QuarterMaster: the VSync and monitor picked in Settings, Game window, without Sharp picture (which
-- does the same itself).
--
-- conf.lua alone does not hold them: the game sets its window again as it loads, and when its frame
-- is shown or hidden, with VSync on and on the first monitor.
do
  local picked = { window = {}, modules = {} }
  pcall(love.conf, picked)
  picked = picked.window
  local setMode = love.window.setMode
  love.window.setMode = function(w, h, flags, ...)
    local f = {}
    for key, v in pairs(flags or {}) do f[key] = v end
    f.vsync, f.display = picked.vsync, f.display or picked.display
    return setMode(w, h, f, ...)
  end
end
