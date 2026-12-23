-- LÖVE as far as sharp_window.lua uses it: a window that can be full screen on a 2560 by 1440
-- monitor, one canvas at a time, and LÖVE's own refusals while a canvas is active. SCRIPT is the
-- script under test, conf.lua's values are the flags `start` gets.
local DESK = { 2560, 1440 }
function eq(got, want, what) if got ~= want then error((what or "") .. ": got " .. tostring(got) .. ", want " .. tostring(want), 2) end end

-- Userdata, as LÖVE's are.
local function canvas_of(w, h, dpi)
  local c = newproxy(true)
  getmetatable(c).__index = { w = w, h = h, dpi = dpi, release = function() end,
    getPixelDimensions = function() return math.floor(w * dpi + 0.5), math.floor(h * dpi + 0.5) end }
  return c
end
local function no_canvas(what) if W.active then error(what .. " cannot be called while a Canvas is active in love.graphics.", 3) end end

-- Starts the script in a window of w by h, with these flags.
function start(w, h, flags)
  W = { w = w, h = h, picked = { w, h }, active = nil, shown = {}, mouse = { 0, 0 },
    flags = { fullscreen = false, fullscreentype = "desktop", borderless = true, resizable = false, vsync = 1, display = 1, minwidth = 320, minheight = 200 } }
  for k, v in pairs(flags or {}) do W.flags[k] = v end
  if W.flags.fullscreen then W.w, W.h = DESK[1], DESK[2] end
  local resizable, vsync, display = W.flags.resizable, W.flags.vsync, W.flags.display
  local g, m, win = {}, {}, {}
  love = { graphics = g, mouse = m, window = win, event = {}, handlers = {} }
  love.conf = function(t) t.window.width, t.window.height, t.modules.audio = W.picked[1], W.picked[2], true t.window.resizable, t.window.vsync, t.window.display = resizable, vsync, display end
  local function set(c) W.active = type(c) == "table" and c[1] or c end
  g.setCanvas = set
  g.getCanvas = function() return W.active end
  g.newCanvas = function(cw, ch, s) if not cw then cw, ch = W.w, W.h end return canvas_of(cw, ch, s and s.dpiscale or 1) end
  g.clear = function() end
  g.reset = function() W.active = nil end
  g.push, g.pop, g.setBlendMode, g.setFont = function() end, function() end, function() end, function() end
  g.draw = function(what, x, y, _, sx, sy) W.shown[#W.shown + 1] = { what = what, on = W.active, x = x, y = y, sx = sx, sy = sy } end
  g.present = function() no_canvas("present") end
  g.newFont = function(a, b, c, d)
    if type(a) == "string" and a:find("%.fnt$") and type(b) == "number" then error("TrueType Font loading error") end
    return { from = a, size = type(a) == "number" and a or b, dpi = type(a) == "number" and c or d }
  end
  g.setNewFont = g.newFont
  g.getDimensions = function() return W.w, W.h end
  g.getWidth, g.getHeight = function() return W.w end, function() return W.h end
  g.getPixelDimensions = g.getDimensions
  g.getPixelWidth, g.getPixelHeight = g.getWidth, g.getHeight
  g.getDPIScale = function() return 1 end
  win.getDesktopDimensions = function() return DESK[1], DESK[2] end
  win.getMode = function() local f = {} for k, v in pairs(W.flags) do f[k] = v end f.resizable = f.resizable and not f.borderless return W.w, W.h, f end
  win.setMode = function(nw, nh, f)
    no_canvas("love.window.setMode")
    W.w, W.h, W.flags = nw, nh, { fullscreen = false, borderless = false, resizable = false, vsync = 1, display = 1, minwidth = 1, minheight = 1 }
    for k, v in pairs(f or {}) do W.flags[k] = v end
    if W.flags.fullscreen then W.w, W.h = DESK[1], DESK[2] end
    return true
  end
  win.updateMode = win.setMode
  win.getFullscreen = function() return W.flags.fullscreen, W.flags.fullscreentype end
  win.setFullscreen = function(on, kind)
    no_canvas("love.window.setFullscreen")
    if on and not W.flags.fullscreen then W.back = { W.w, W.h } W.w, W.h = DESK[1], DESK[2]
    elseif not on and W.back then W.w, W.h = W.back[1], W.back[2] end
    W.flags.fullscreen, W.flags.fullscreentype = on, kind
    return true
  end
  m.getPosition = function() return W.mouse[1], W.mouse[2] end
  m.getX, m.getY = function() return W.mouse[1] end, function() return W.mouse[2] end
  m.setPosition = function(x, y) W.mouse = { x, y } end
  m.setX, m.setY = function(x) W.mouse[1] = x end, function(y) W.mouse[2] = y end
  love.event.pump = function() no_canvas("love.event.pump") end
  local h = love.handlers
  for _, name in ipairs({ "mousepressed", "mousereleased", "mousemoved", "resize" }) do h[name] = function(...) got = { name, ... } end end
  assert(loadstring(SCRIPT, "@sharp_window.lua"))()
end

-- A frame as love.run draws it.
function frame(draw)
  love.event.pump()
  love.graphics.clear()
  if draw then draw() end
  love.graphics.present()
end
