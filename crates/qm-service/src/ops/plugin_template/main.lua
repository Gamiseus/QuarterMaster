-- A small plugin that works: it makes banners, a flag in two colors. Change it into your own.
-- Save this file and QM Engine starts the plugin again with the change.
local banner, past, future = nil, {}, {}

local function text(b)
  return ("return { width = %d, height = %d, top = %q, bottom = %q }\n"):format(b.width, b.height, b.top, b.bottom)
end
local function read(path)
  local file = io.open(qm.project .. "/" .. path, "r")
  local lua = file and loadstring(file:read("*a"))
  if file then file:close() end
  local ok, b = pcall(lua or error)
  return ok and type(b) == "table" and b or nil
end

-- One change, as a step to undo.
local function change(key, value)
  past[#past + 1], future = { key = key, was = banner[key] }, {}
  banner[key] = value
end
local function step(from, to)
  local s = table.remove(from)
  if not s then return end
  to[#to + 1] = { key = s.key, was = banner[s.key] }
  banner[s.key] = s.was
end

-- What QM Engine asks for -------------------------------------------------------------------------

function qm.on.open(kind, id, path)
  banner = read(path) or { width = 160, height = 100, top = "#8c2f2f", bottom = "#e8e2d0" }
  banner.id, banner.path, past, future = id, path, {}, {}
  banner.saved = text(banner)
end

function qm.on.new()
  local n = 1
  while io.open(qm.project .. "/banners/banner" .. n .. ".lua") do n = n + 1 end
  qm.on.open("banner", "banner" .. n, "banners/banner" .. n .. ".lua")
  banner.saved = ""
end

function qm.on.save()
  qm.mkdir("banners")
  local file, why = io.open(qm.project .. "/" .. banner.path, "w")
  if not file then return false, why end
  file:write(text(banner))
  file:close()
  banner.saved = text(banner)
end

function qm.on.undo() step(past, future) end
function qm.on.redo() step(future, past) end
function qm.on.drop() qm.on.open("banner", banner.id, banner.path) end

-- A value typed in a panel; the name's label dragged or an arrow key pressed.
function qm.on.set(panel, id, value)
  if id == "top" or id == "bottom" then change(id, value)
  elseif tonumber(value) then change(id, math.max(10, math.min(400, math.floor(tonumber(value))))) end
end
function qm.on.step(panel, id, steps) qm.on.set(panel, id, banner[id] + steps) end

-- What it shows -----------------------------------------------------------------------------------

function love.update()
  if not banner then return qm.state({ hint = "Pick a banner on the left, or make one with New." }) end
  qm.panel("inspector", {
    { kind = "title", text = banner.id },
    { kind = "number", id = "width", label = "Width", value = tostring(banner.width), unit = "px" },
    { kind = "number", id = "height", label = "Height", value = tostring(banner.height), unit = "px" },
    { kind = "head", text = "Colors" },
    { kind = "color", id = "top", label = "Top", value = banner.top },
    { kind = "color", id = "bottom", label = "Bottom", value = banner.bottom },
  })
  qm.state({ title = banner.id, open = { kind = "banner", id = banner.id }, dirty = text(banner) ~= banner.saved,
    undo = #past > 0, redo = #future > 0, hint = "Change the numbers and colors on the right." })
end

local function color(hex)
  local r, g, b = hex:match("^#(%x%x)(%x%x)(%x%x)$")
  if r then love.graphics.setColor(tonumber(r, 16) / 255, tonumber(g, 16) / 255, tonumber(b, 16) / 255) end
end
function love.draw()
  if not banner then return end
  love.graphics.clear(qm.theme.canvas)
  local w, h = love.graphics.getDimensions()
  local x, y = math.floor((w - banner.width) / 2), math.floor((h - banner.height) / 2)
  color(banner.top)
  love.graphics.rectangle("fill", x, y, banner.width, banner.height / 2)
  color(banner.bottom)
  love.graphics.rectangle("fill", x, y + banner.height / 2, banner.width, banner.height / 2)
end
