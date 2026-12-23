-- QuarterMaster: the game drawn at the window's own resolution (Settings, Game window, Sharp picture).
--
-- The game and its mods draw for 1280 by 720, every place a number. Here "the screen" is a canvas of
-- 1280 by 720 units that holds as many pixels as the window has room for (LÖVE's dpiscale), shown
-- over the window with bars where the shape differs. No number changes: text gets the pixels, an
-- image drawn smaller than its file keeps its detail, and the mouse is turned back into the game's
-- units. It runs at the top of main.lua, before the game makes its fonts and effects.
do
  local W, H = 1280, 720
  local g, m, win = love.graphics, love.mouse, love.window
  local newCanvas, setCanvas, getCanvas = g.newCanvas, g.setCanvas, g.getCanvas
  local clear, present, reset, newFont = g.clear, g.present, g.reset, g.newFont
  local real_size, real_scale = g.getDimensions, g.getDPIScale
  local real_pixels = g.getPixelDimensions
  local getMode, setMode, updateMode = win.getMode, win.setMode, win.updateMode
  local getFullscreen, setFullscreen = win.getFullscreen, win.setFullscreen

  local on, frame = true, false
  local k, left, top = 1, 0, 0  -- the window's pixels per unit, and the bars
  local sharp = 1               -- the canvas's pixels per unit: k or a little over, never under 1
  local canvas, target
  -- What was picked, from conf.lua: getMode gives the monitor's size in full screen, and calls no
  -- window without a frame resizable.
  local _, _, start = getMode()
  local picked = { window = {}, modules = {} }
  pcall(love.conf, picked)
  picked = picked.window
  local ww, wh = picked.width or W, picked.height or H -- the window's size out of full screen

  -- Fonts are made once, so for the largest the picture gets: the whole monitor.
  local dw, dh = win.getDesktopDimensions(start.display or 1)
  local text = math.max(1, math.min(dw / W, dh / H), math.min(ww / W, wh / H))

  local function layout()
    local w, h = real_size()
    if w < 1 or h < 1 then return end
    k = math.min(w / W, h / H)
    left, top = math.floor((w - W * k) / 2), math.floor((h - H * k) / 2)
    -- In steps of 1/32: Mazocore's ground is drawn in strips 32 wide, each cut to whole pixels, and
    -- between them black lines would show.
    local s = math.max(1, math.ceil(k * 32 - 0.01) / 32)
    if canvas and s == sharp then return end
    if canvas then
      if frame then setCanvas() end
      canvas:release()
    end
    sharp = s
    canvas = newCanvas(W, H, { dpiscale = s })
    target = { canvas, stencil = true }
    if frame then setCanvas(target) end
    -- The game's own full-screen effects (moonshine) keep canvases of the screen's size.
    for _, name in ipairs({ "effect", "effect2" }) do
      local e = rawget(_G, name)
      if type(e) == "table" and type(rawget(e, "resize")) == "function" then pcall(e.resize, W, H) end
    end
  end

  -- LÖVE reads no input while a canvas is active, so ours is only from the clear that starts a
  -- frame (love.run) until the frame is shown.
  g.clear = function(...)
    if on and not getCanvas() then
      frame = true
      setCanvas(target)
    end
    return clear(...)
  end
  g.setCanvas = function(c, ...)
    if c == nil then
      if on and frame then return setCanvas(target) end
      return setCanvas()
    end
    return setCanvas(c, ...)
  end
  g.getCanvas = function()
    local c = getCanvas()
    if on and frame then
      local first = c
      while type(first) == "table" do first = first[1] end
      if first == canvas then return nil end
    end
    return c
  end
  g.reset = function()
    reset()
    if on and frame then setCanvas(target) end
  end
  -- A clear in love.load starts a frame nobody shows, and LÖVE stops the game when it reads input
  -- with a canvas active.
  local pump = love.event.pump
  love.event.pump = function()
    if frame then
      frame = false
      setCanvas()
    end
    return pump()
  end
  g.present = function()
    if frame then
      frame = false
      setCanvas()
      g.push("all")
      reset()
      clear(0, 0, 0, 1)
      g.setBlendMode("alpha", "premultiplied")
      g.draw(canvas, left, top, 0, k, k)
      g.pop()
    end
    return present()
  end

  -- What the game draws for, not the window.
  -- None of these goes through another by its name in love: a mod may have made one from the other.
  local function size() if on then return W, H end return real_size() end
  local function pixels() if on then return canvas:getPixelDimensions() end return real_pixels() end
  g.getDimensions = size
  g.getWidth = function() return (size()) end
  g.getHeight = function() return (select(2, size())) end
  g.getDPIScale = function() return on and sharp or real_scale() end
  g.getPixelDimensions = pixels
  g.getPixelWidth = function() return (pixels()) end
  g.getPixelHeight = function() return (select(2, pixels())) end

  -- A canvas for the whole screen gets the screen's pixels. Any other stays as it was asked for:
  -- its pixels may be read back.
  g.newCanvas = function(w, h, set, ...)
    if not on then return newCanvas(w, h, set, ...) end
    if type(w) ~= "number" then w, h, set = W, H, w end
    if w == W and h == H and not (type(set) == "table" and set.dpiscale) and type(set) ~= "number" then
      local s = { dpiscale = sharp }
      for key, v in pairs(set or {}) do s[key] = v end
      set = s
    end
    return newCanvas(w, h, set, ...)
  end

  -- The same size on the page, with more pixels. A font of images (.fnt) has no size and is left
  -- alone.
  local function sharpFont(a, b, c, d, ...)
    if a == nil then a = 12 end
    if type(a) == "number" then return newFont(a, b or "normal", c or text) end
    if type(b) == "number" then return newFont(a, b, c or "normal", d or text, ...) end
    if b == nil then
      local ok, font = pcall(newFont, a, 12, "normal", text)
      if ok then return font end
      return newFont(a)
    end
    return newFont(a, b, c, d, ...)
  end
  g.newFont = sharpFont
  g.setNewFont = function(...)
    local font = sharpFont(...)
    g.setFont(font)
    return font
  end

  -- The window. The game only ever asks for 1280 by 720 (at its start, and to show or hide the
  -- frame) and gets the size picked in the launcher; its full screen is the monitor's own mode.
  win.getMode = function()
    local w, h, flags = getMode()
    if on then return W, H, flags end
    return w, h, flags
  end
  win.setMode = function(w, h, flags, ...)
    if w == W and h == H and on then
      local f = {}
      for key, v in pairs(flags or {}) do f[key] = v end
      f.resizable, f.vsync, f.display = picked.resizable, start.vsync, f.display or start.display
      f.minwidth, f.minheight = start.minwidth, start.minheight
      if f.fullscreen then f.fullscreentype = "desktop" end
      if frame then setCanvas() end
      local ok = setMode(ww, wh, f, ...)
      layout()
      if frame then setCanvas(target) end
      return ok
    end
    -- Another size: a mod that scales the game itself.
    if frame then setCanvas() end
    on, frame = false, false
    return setMode(w, h, flags, ...)
  end
  win.updateMode = function(w, h, flags, ...)
    if on and w == W and h == H then
      -- What it isn't told, it leaves as it is.
      local _, _, f = getMode()
      for key, v in pairs(flags or {}) do f[key] = v end
      return win.setMode(w, h, f, ...)
    end
    if on then
      if frame then setCanvas() end
      on, frame = false, false
    end
    return updateMode(w, h, flags, ...)
  end
  win.setFullscreen = function(full, kind)
    if not on then return setFullscreen(full, kind) end
    if frame then setCanvas() end
    local ok = setFullscreen(full, "desktop")
    layout()
    if frame then setCanvas(target) end
    return ok
  end

  -- The mouse, in the game's units.
  local getPosition, setPosition = m.getPosition, m.setPosition
  local function to_game(x, y)
    if not on then return x, y end
    return (x - left) / k, (y - top) / k
  end
  local function pointer() return to_game(getPosition()) end
  local function point(x, y)
    if on then x, y = x * k + left, y * k + top end
    return setPosition(x, y)
  end
  m.getPosition = pointer
  m.getX = function() return (pointer()) end
  m.getY = function() return (select(2, pointer())) end
  m.setPosition = point
  m.setX = function(x) return point(x, (select(2, pointer()))) end
  m.setY = function(y) return point((pointer()), y) end
  local events = love.handlers
  for _, name in ipairs({ "mousepressed", "mousereleased" }) do
    local handler = events[name]
    events[name] = function(x, y, ...)
      x, y = to_game(x, y)
      return handler(x, y, ...)
    end
  end
  local moved, resized = events.mousemoved, events.resize
  events.mousemoved = function(x, y, dx, dy, ...)
    x, y = to_game(x, y)
    if on then dx, dy = dx / k, dy / k end
    return moved(x, y, dx, dy, ...)
  end
  events.resize = function(w, h, ...)
    if on then
      if not getFullscreen() then ww, wh = w, h end
      layout()
      return
    end
    return resized(w, h, ...)
  end

  layout()
end
