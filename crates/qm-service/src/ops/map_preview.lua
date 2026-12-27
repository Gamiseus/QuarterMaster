-- QM Engine's map preview: a battle map built by the game's own code (a sector of the
-- Campaign, a battle or event of the Classic mode, or a mod's map type through QM.Maps), with the mod's data
-- tables applied as the game applies them, then drawn by the game's own drawState0 with every
-- draw recorded. The service puts RUN at the top (data only: the game's Lua files, its images
-- and sizes, the sizes of the mod's images, what to build, the mod's data payload and QuarterMaster's runtimes) and reads the
-- lines this returns:
--   I <id> <global or -> <path or ->     an image the draws use
--   D <id> <a b c d e f> <r g b a> <add> [<qx qy qw qh>]   a draw: the image's box under that
--                                         matrix (x' = a x + c y + e, y' = b x + d y + f)
--   S <kind> <fill> <a b c d e f> <r g b a> <numbers...>    a shape: rectangle, circle, line, polygon
--   B <id>                                the backdrop the game draws under each screen (bg)
--   O <id> <alpha>                        the night the game lays over each screen (nightSky)
--   L <endLine>   H <height>   N <list> <count>   T <the map type that built it>   W <warning>   E <error>
local RUN = assert(rawget(_G, "RUN"), "run by the service")
local unpack = unpack or table.unpack
local out = {}
local function emit(s) out[#out + 1] = s end
local function warn(s) emit("W\t" .. tostring(s):gsub("[\r\n\t]", " ")) end

-- Images ---------------------------------------------------------------------------------------
local function be32(s, i)
  local a, b, c, d = s:byte(i, i + 3)
  return ((a * 256 + b) * 256 + c) * 256 + d
end
local function png_size(bytes)
  if type(bytes) ~= "string" or #bytes < 24 or bytes:sub(2, 4) ~= "PNG" then return 1, 1 end
  return be32(bytes, 17), be32(bytes, 21)
end

local Img = {}
Img.__index = Img
function Img:getWidth() return self.w end
function Img:getHeight() return self.h end
function Img:getDimensions() return self.w, self.h end
function Img:type() return "Image" end
function Img:typeOf(t) return t == "Image" or t == "Texture" or t == "Drawable" or t == "Object" end
function Img:setFilter() end
function Img:setWrap() end
function Img:getFilter() return "linear", "linear" end
function Img:setMipmapFilter() end
function Img:getMipmapFilter() return nil end
function Img:release() end
local function is_image(v) return getmetatable(v) == Img end
local function image(name, path, w, h)
  return setmetatable({ name = name, path = path, w = w or 1, h = h or 1, rw = w or 1, rh = h or 1 }, Img)
end
-- A game file by its path in the game ("sprites/tree1.png"), at its size from the game's list.
local function game_file(path)
  local s = RUN.paths[tostring(path):gsub("\\", "/"):lower()]
  if s then return image(nil, s[3], s[1], s[2]) end
  return nil
end

-- A mod's image by its full path, at its size from the Rust side: io.open takes paths in the
-- Windows code page, so it finds none in a folder with a letter outside it.
local function mod_file(path)
  local full = tostring(path):gsub("\\", "/")
  local lower = full:lower()
  local s = lower:sub(1, #RUN.mod_dir + 1) == RUN.mod_dir .. "/" and RUN.mod_images[lower:sub(#RUN.mod_dir + 2)]
  if s then return image(nil, full, s[1], s[2]) end
  return nil
end

-- love -----------------------------------------------------------------------------------------
-- Anything not stubbed below is a no-op that returns another no-op.
local nop
nop = setmetatable({}, {
  __index = function() return nop end,
  __call = function() return nil end,
})
local function lenient(t)
  return setmetatable(t, { __index = function() return nop end })
end

-- Random numbers: a seedable generator of our own (the same seed builds the same map every
-- time; the game's own battles draw from LOVE's).
local rs = 1
local function rnd()
  rs = (rs * 48271) % 2147483647
  return rs / 2147483647
end
local function seed(s) rs = math.floor(tonumber(s) or 1) % 2147483646 + 1 end
math.random = function(a, b)
  local r = rnd()
  if a == nil then return r end
  if b == nil then a, b = 1, a end
  return math.floor(a + r * (b - a + 1))
end
math.randomseed = seed
love = lenient({})
love.math = lenient({
  random = math.random,
  setRandomSeed = seed,
  getRandomState = function() return tostring(rs) end,
  setRandomState = function(s) rs = tonumber(s) or rs end,
  colorFromBytes = function(r, g, b, a)
    if type(r) == "table" then r, g, b, a = r[1], r[2], r[3], r[4] end
    return (r or 0) / 255, (g or 0) / 255, (b or 0) / 255, (a or 255) / 255
  end,
  noise = function() return 0.5 end,
  newRandomGenerator = function() return lenient({ random = function(_, a, b) return math.random(a, b) end }) end,
})
local G = lenient({})
love.graphics = G
G.newImage = function(src)
  if type(src) == "table" and src.qmData then return image(nil, nil, src.w, src.h) end
  if type(src) == "table" and src.bytes then
    local w, h = png_size(src.bytes)
    return image(nil, nil, w, h)
  end
  if type(src) == "string" then
    if src:match("^%a:[/\\]") or src:match("^/") then
      return mod_file(src) or image(nil, src, 1, 1)
    end
    return game_file(src) or image(nil, nil, 1, 1)
  end
  return image(nil, nil, 1, 1)
end
G.getWidth = function() return 1280 end
G.getHeight = function() return 720 end
G.getDimensions = function() return 1280, 720 end
G.newFont = function() return lenient({ getWidth = function() return 10 end, getHeight = function() return 10 end, getWrap = function() return 10, {} end }) end
G.newCanvas = function() return lenient({ qmCanvas = true }) end
G.newShader = function() return lenient({}) end
G.newQuad = function(x, y, w, h) return { qmQuad = { x or 0, y or 0, w or 0, h or 0 } } end
G.newParticleSystem = function() return lenient({}) end
G.newSpriteBatch = function() return lenient({}) end
-- Image data, new or read from a game file (its size from the game's list); the game recolours
-- some as it loads (mapPixel), which changes nothing here.
local Data = {}
Data.__index = function(_, k) return Data[k] or nop end
function Data:getWidth() return self.w end
function Data:getHeight() return self.h end
function Data:getDimensions() return self.w, self.h end
function Data:mapPixel() end
function Data:getPixel() return 0, 0, 0, 0 end
function Data:setPixel() end
love.image = lenient({ newImageData = function(w, h)
  if type(w) == "string" then
    local f = game_file(w)
    w, h = f and f.w or 1, f and f.h or 1
  end
  return setmetatable({ qmData = true, w = w, h = h }, Data)
end })
love.filesystem = lenient({
  newFileData = function(bytes, name) return { bytes = bytes, name = name } end,
  getInfo = function() return nil end,
  read = function() return nil end,
  getSaveDirectory = function() return "." end,
})
love.timer = lenient({ getTime = os.clock, getDelta = function() return 1 / 60 end })
love.audio = lenient({ newSource = function() return lenient({}) end })
love.sound = lenient({})
love.window = lenient({ getMode = function() return 1280, 720, {} end, getFullscreen = function() return false end })
love.mouse = lenient({ getX = function() return 0 end, getY = function() return 0 end, getPosition = function() return 0, 0 end })
love.keyboard = lenient({ isDown = function() return false end })
love.system = lenient({ getOS = function() return "Windows" end })

-- The game's image globals, made as the game's love.load makes them, at the sizes the mod
-- shows them at; one the game makes later is made when first read.
for name, s in pairs(RUN.images) do
  rawset(_G, name, image(name, s[3], s[1], s[2]))
end
setmetatable(_G, {
  __index = function(t, k)
    local s = type(k) == "string" and RUN.images[k]
    if s then
      local img = image(k, s[3], s[1], s[2])
      rawset(t, k, img)
      return img
    end
    return nil
  end,
})

-- QM.Sprites: shown sizes, as the loader's prelude keeps them.
QM = { Sprites = {
  setSize = function(img, w, h) if not is_image(img) then return false end img.w, img.h = w, h return true end,
  setScale = function(img, k) if not is_image(img) then return false end img.w, img.h = img.rw * k, img.rh * k return true end,
  matchSize = function(img, other)
    if not (is_image(img) and is_image(other)) then return false end
    img.w, img.h = other.w, other.h
    return true
  end,
  setTransform = function() return true end,
  transformOf = function() return nil end,
  reset = function(img) if is_image(img) then img.w, img.h = img.rw, img.rh end end,
  rawSize = function(img) return img.rw, img.rh end,
  scaleOf = function(img) return img.w / img.rw, img.h / img.rh end,
} }
__qm_wrap = function(name, make) _G[name] = make(rawget(_G, name)) end

-- The game ---------------------------------------------------------------------------------------
local function game_lua(file) return RUN.files[file:lower()] end
table.insert(package.loaders, 2, function(name)
  local file = name:gsub("%.", "/") .. ".lua"
  local text = game_lua(file)
  if not text then return "\n\tthe game has no " .. file end
  return assert(loadstring(text, "@" .. file))
end)
package.preload["luasteam"] = function() return lenient({}) end
-- The shader effects library: anything called or read gives another of its kind.
local function effects()
  return setmetatable({}, { __index = function() return effects() end, __call = function() return effects() end,
    __newindex = function() end })
end
package.preload["moonshine"] = function() return effects() end
package.preload["utf8"] = function() return lenient({ char = string.char, charpattern = "[%z\1-\127\194-\244][\128-\191]*" }) end
local game_print = print
print = function() end
-- The masks a mod's groups paint their density with, read by the Rust side (no love.image here).
if type(RUN.masks) == "table" then
  QM_MASKS = {}
  for file, m in pairs(RUN.masks) do
    QM_MASKS[file] = { w = m.w, h = m.h, data = (tostring(m.hex):gsub("..", function(x) return string.char(tonumber(x, 16)) end)) }
  end
end

-- The game's drawing with QuarterMaster's map hooks (the Rust side applied them).
if type(RUN.draw_files) == "string" then
  package.preload["includes/drawFiles"] = function()
    local chunk, err = loadstring(RUN.draw_files, "=includes/drawFiles.lua")
    if not chunk then error(err) end
    return chunk()
  end
end
-- main.lua first: it loads the game's modules into globals (SoldierStats, Weapons ...) before
-- the files that read them as they load. Then any file it did not get to, on its own.
do
  local chunk, err = loadstring(game_lua("main.lua") or "", "@main.lua")
  if not chunk then warn("the game's main.lua: " .. tostring(err)) else
    local ok, e = pcall(chunk)
    if not ok then warn("the game's main.lua: " .. tostring(e)) end
  end
end
for _, f in ipairs({ "ai", "urb_engine", "localisation", "drawFiles", "particlesSystem", "mapBuild", "bcChecks", "mnb2",
  "external", "mapGeneration", "vehicleEngine", "trench", "directives" }) do
  local ok, err = pcall(require, "includes/" .. f)
  if not ok then warn("the game's includes/" .. f .. ".lua: " .. tostring(err)) end
end

-- The game's love.load: its fonts, timers and the rest its drawing reads. Then each image
-- global again at the size the mod shows it at (love.load made the game's own).
do
  local ok, e = pcall(function() if type(love.load) == "function" then love.load() end end)
  if not ok then warn("the game's love.load: " .. tostring(e)) end
  for name, s in pairs(RUN.images) do
    rawset(_G, name, image(name, s[3], s[1], s[2]))
  end
end

-- QuarterMaster's runtimes, in the loader's order, then the mod's data tables.
for _, r in ipairs(RUN.runtimes) do
  local chunk, err = loadstring(r[2], "=" .. r[1] .. "_runtime.lua")
  if not chunk then warn(r[1] .. ": " .. tostring(err)) else
    local ok, e = pcall(chunk)
    if not ok then warn(r[1] .. ": " .. tostring(e)) end
  end
end
-- A mod's image file keeps its full path, for the preview to show it.
if QM.Data then
  QM.Data.image = mod_file
  QM.Data.image_data = function(path)
    local img = mod_file(path)
    return img and love.image.newImageData(img.w, img.h)
  end
end
QM.Log = QM.Log or {}
QM.Log.warn = function(_, text) warn(text) end
-- Only what draws a map runs here: the mod's tables for the rest of the game have no reader.
for name, reader in pairs(QM.Data and QM.Data.readers or {}) do
  if type(reader) == "string" and type(QM[reader]) ~= "table" then QM.Data.readers[name] = function() end end
end
if RUN.data then
  local chunk, err = loadstring(RUN.data, "=the mod's data tables")
  if not chunk then warn(err) else
    local ok, e = pcall(chunk)
    if not ok then warn("the mod's data tables: " .. tostring(e)) end
  end
end

-- The battle: a new profile, the lists mapReset empties, then the map ------------------------------
player = player or {}
pcall(newProfile)
pcall(updateProfile, player)
for _, l in ipairs({ "bgPatch", "forest", "buildings", "deco", "leaves", "rocks", "particles", "road", "topParticles",
  "xmasLights", "placeables", "lootables", "mineField", "deployedVehicles", "delayedAction", "explosions", "groundType",
  "losBlockers", "planes", "textCue", "uiCue", "fire", "dudes", "deployedTroops", "waterCircles", "mineCircles" }) do
  player[l] = {}
end
player.snowDay, player.mnb2Hardcore = 0, 0
player.gameState = 0
player.gameType = (RUN.gen.kind == "classic" or RUN.gen.kind == "event") and 1 or 0
player.gainz = RUN.gainz
player.shuffleMaps, player.shuffledMap, player.mnb2SubGame = 0, 0, 0
player.screenx, player.screeny, player.masterScreenx, player.bgx = 0, 0, 0, 0
-- The game's love.load picks the event by today's date, and builders read it (Christmas puts
-- gifts in the Ardennes): outside an event's own map, none, so a seed builds the same map on
-- any day.
specialEvent = nil
seed(RUN.seed)

-- The Campaign's ground for the step, by the game's own lines: menu_goButton picks it as the
-- battle starts, after the map is built (a map type's own ground is held over it).
do
  local s = game_lua("includes/bcChecks.lua") or ""
  local at = s:find('bg = love.graphics.newImage("sprites/mudBg.png")', 1, true)
  local from, to
  for i in s:sub(1, at or 1):gmatch("()\n  if%(") do from = i end
  if from then _, to = s:find("\n  end", at, true) end
  local chunk = to and loadstring(s:sub(from, to), "=the battle's ground")
  if not (chunk and pcall(chunk)) then warn("the battle's ground could not be read from the game") end
end

local built, berr
if RUN.gen.kind == "type" then
  local t = QM.Maps and QM.Maps.find(RUN.gen.name)
  if not t then
    berr = "the mod has no map type " .. RUN.gen.name
  else
    built, berr = pcall(QM.Maps.build, t, RUN.seed)
    if built then berr = nil end
  end
elseif RUN.gen.kind == "classic" or RUN.gen.kind == "event" then
  -- As a Classic battle starts: preMNB2Admin builds the map (mapReset, through its mode,
  -- mnb2SubGame, or the special event) and sets its ground.
  player.mnb2SubGame = RUN.gen.kind == "event" and 99 or (RUN.gen.name == "trench" and 8 or 0)
  specialEvent = RUN.gen.kind == "event" and RUN.gen.name or nil
  player.ui_gameStarted = 0
  built, berr = xpcall(preMNB2Admin, debug.traceback)
elseif RUN.gen.kind == "sector" then
  -- As a Campaign battle starts: mapReset builds the sector's map (generateBiome), then puts
  -- down the anti-tank guns it rolls for.
  built, berr = xpcall(mapReset, debug.traceback)
else
  local f = rawget(_G, RUN.gen.name)
  if type(f) ~= "function" then
    berr = "the game has no map builder " .. RUN.gen.name
  else
    built, berr = xpcall(f, debug.traceback)
  end
end
if berr then emit("E\tThe map stopped building: " .. tostring(berr):gsub("[\r\n\t]", " ")) end
-- What a battle keeps hidden until it is spotted: enemy soldiers and vehicles, mines, and crates
-- not found yet. Counted; with RUN.reveal, marked spotted, so the game draws them.
local hidden = 0
for _, l in ipairs({ "deployedVehicles", "deployedTroops", "mineField", "lootables" }) do
  for _, e in ipairs(player[l] or {}) do
    if type(e) == "table" and e.faction ~= "allied" and not ((tonumber(e.flagged) or 0) > 0) then
      hidden = hidden + 1
      if RUN.reveal then e.flagged = 10 end
    end
  end
end
if RUN.reveal then showEnemy = 1 end
emit("N\thidden\t" .. hidden)
for _, l in ipairs({ "bgPatch", "road", "buildings", "deco", "placeables", "rocks", "forest", "lootables", "deployedVehicles",
  "deployedTroops", "mineField" }) do
  emit("N\t" .. l .. "\t" .. #(player[l] or {}))
end
emit("L\t" .. tostring(player.endLine or 12600))
emit("H\t" .. tostring(QM and QM.Maps and QM.Maps.size and QM.Maps.size().height or 720))
if type(player.qmMapType) == "string" then emit("T\t" .. player.qmMapType) end
-- Lights at night: the fires and the lamps; and how far each aura held by an object reaches.
do
  local n = 0
  for _, f in ipairs(type(player.fire) == "table" and player.fire or {}) do
    if n < 1000 and tonumber(f.x) and tonumber(f.y) then n = n + 1 emit("L\t" .. f.x .. "\t" .. f.y .. "\t" .. (tonumber(f.size) or 0.4)) end
  end
  for _, l in ipairs({ "placeables", "deco", "buildings", "forest" }) do
    for _, e in ipairs(type(player[l]) == "table" and player[l] or {}) do
      if n < 1000 and type(e) == "table" and tonumber(e.qmLight) then n = n + 1 emit("L\t" .. e.x .. "\t" .. e.y .. "\t" .. e.qmLight / 10) end
    end
  end
  local B = QM and QM.Buffs
  local held = B and B.object_holders and B.object_holders() or {}
  local r = 0
  for _, g in pairs(held) do
    local radius = g.def and g.def.aura and tonumber(g.def.aura.radius)
    if radius then
      for _, src in ipairs(g.list or {}) do
        if r < 1500 then r = r + 1 emit("R\t" .. src.x .. "\t" .. src.y .. "\t" .. radius) end
      end
    end
  end
end

-- A map type's groups: what each wanted and put down; and the areas they marked.
if type(player.qmMapType) == "string" and QM and QM.Maps and QM.Maps.Groups then
  for _, r in ipairs(QM.Maps.Groups.report()) do
    emit("G\t" .. tostring(r.group) .. "\t" .. (tonumber(r.wanted) or 0) .. "\t" .. (tonumber(r.placed) or 0)
      .. "\t" .. (tonumber(r.short) or 0) .. "\t" .. (tonumber(r.ms) or 0) .. "\t" .. tostring(r.why or "-"))
  end
  -- Where roads meet (and rivers are crossed), and their shape.
  for i, c in ipairs(type(player.qmCrossings) == "table" and player.qmCrossings or {}) do
    if i <= 500 and tonumber(c.x) and tonumber(c.y) then emit("C\t" .. c.x .. "\t" .. c.y .. "\t" .. tostring(c.shape or "cross")) end
  end
  for _, pc in ipairs(QM.Maps.Groups.pieces and QM.Maps.Groups.pieces() or {}) do
    local bx = pc.box
    emit("P\t" .. tostring(pc.group) .. "\t" .. tostring(pc.member) .. "\t" .. bx[1] .. "\t" .. bx[2] .. "\t" .. bx[3] .. "\t" .. bx[4]
      .. "\t" .. (pc.fixed and tostring(pc.fixed) or "-"))
  end
  -- Areas: whether soldiers are taken round them and how far, and a drawn one's place in areas.
  local function word(s) return (tostring(s or "-"):gsub("[\r\n\t]", " ")) end
  for _, a in ipairs(QM.Maps.areas and QM.Maps.areas() or {}) do
    local nums = a.r and { a.x, a.y, a.r } or a.box
    if nums then
      emit("A\t" .. word(a.kind) .. "\t" .. (a.r and "c" or "b") .. "\t" .. (a.obstacle and 1 or 0) .. "\t" .. (tonumber(a.margin) or 0)
        .. "\t" .. (a.index and tostring(a.index - 1) or "-") .. "\t" .. table.concat(nums, "\t"))
    end
  end
  -- The type's own roads, buildings and objects, by entry.
  for i, q in ipairs(QM.Maps.last_entries or {}) do
    if i <= 3000 then emit("Y\t" .. q[1] .. "\t" .. (q[2] - 1) .. "\t" .. table.concat(q[3], "\t")) end
  end
  -- Pieces with something that starts with the battle.
  for _, key in ipairs(QM.Maps.Groups.KEPT) do
    for i, w in ipairs(QM.Maps.with(key)) do
      if i <= 500 then emit("K\t" .. key .. "\t" .. w.entry.x .. "\t" .. w.entry.y) end
    end
  end
end

-- Drawing: the game's drawState0, every draw recorded under its matrix. The view is moved far
-- right (screenx), so what the game draws at the screen (the interface, its overlays) lands
-- there, and the map's own draws keep their places.
local S = 1000000
player.screenx = S
local ids, nimg = {}, 0
local function id_of(img)
  local k = img.name or img.path
  if not k then return nil end
  local i = ids[k]
  if not i then
    nimg = nimg + 1
    i = nimg
    ids[k] = i
    -- Its size as shown: a mod's image matched to a game image's size keeps that size.
    emit("I\t" .. i .. "\t" .. (img.name or "-") .. "\t" .. (img.path or "-") .. "\t" .. (tonumber(img.w) or 0) .. "\t" .. (tonumber(img.h) or 0))
  end
  return i
end
local col = { 1, 1, 1, 1 }
local m = { 1, 0, 0, 1, 0, 0 }
local stack = {}
local add = false
local canvas = nil
local function clamp(v) v = tonumber(v) or 1 if v < 0 then return 0 end if v > 1 then return 1 end return v end
local function mul(p, q)
  return { p[1] * q[1] + p[3] * q[2], p[2] * q[1] + p[4] * q[2], p[1] * q[3] + p[3] * q[4], p[2] * q[3] + p[4] * q[4],
    p[1] * q[5] + p[3] * q[6] + p[5], p[2] * q[5] + p[4] * q[6] + p[6] }
end
local function n(v) return string.format("%.4f", v) end
-- A matrix of the map's, in its own place (the view's move taken off); nil for one at the screen.
local function world(mm)
  local wx = mm[5] + S
  if wx > S / 2 or wx < -S / 2 then return nil end
  return { mm[1], mm[2], mm[3], mm[4], wx, mm[6] }
end
G.setColor = function(r, g, b, a)
  if type(r) == "table" then r, g, b, a = r[1], r[2], r[3], r[4] end
  col = { clamp(r), clamp(g), clamp(b), a == nil and 1 or clamp(a) }
end
G.getColor = function() return unpack(col) end
G.setBlendMode = function(mode) add = mode == "add" end
G.setCanvas = function(c) canvas = c end
G.push = function() stack[#stack + 1] = m end
G.pop = function() m = table.remove(stack) or { 1, 0, 0, 1, 0, 0 } end
G.origin = function() m = { 1, 0, 0, 1, 0, 0 } end
G.translate = function(x, y) m = mul(m, { 1, 0, 0, 1, tonumber(x) or 0, tonumber(y) or 0 }) end
G.scale = function(a, b) a = tonumber(a) or 1 m = mul(m, { a, 0, 0, tonumber(b) or a, 0, 0 }) end
G.rotate = function(r) local c, s = math.cos(r or 0), math.sin(r or 0) m = mul(m, { c, s, -s, c, 0, 0 }) end
local first_bg = true
local night_done = false
G.draw = function(img, ...)
  if canvas or not is_image(img) then return end
  local a = { ... }
  local quad
  if type(a[1]) == "table" and a[1].qmQuad then quad = table.remove(a, 1).qmQuad end
  local x, y, r = tonumber(a[1]) or 0, tonumber(a[2]) or 0, tonumber(a[3]) or 0
  local kx = tonumber(a[4]) or 1
  local ky = tonumber(a[5]) or kx
  local ox, oy = tonumber(a[6]) or 0, tonumber(a[7]) or 0
  local c, s = math.cos(r), math.sin(r)
  -- LOVE: translate(x, y) rotate(r) scale(kx, ky) translate(-ox, -oy).
  local local_m = { c * kx, s * kx, -s * ky, c * ky, x - (c * kx * ox - s * ky * oy), y - (s * kx * ox + c * ky * oy) }
  local mm = mul(m, local_m)
  local id = id_of(img)
  if not id then return end
  -- The backdrop: the game's bg, drawn at the screen before the view moves.
  if first_bg and img == rawget(_G, "bg") then
    first_bg = false
    emit("B\t" .. id)
    return
  end
  local w = world(mm)
  if not w then
    -- The night the game lays over the screen (a night battle, Moongrave): kept, to lay over
    -- each screen of the map.
    if not night_done and img == rawget(_G, "nightSky") then
      night_done = true
      emit("O\t" .. id .. "\t" .. n(col[4]))
    end
    return
  end
  local line = "D\t" .. id .. "\t" .. n(w[1]) .. "\t" .. n(w[2]) .. "\t" .. n(w[3]) .. "\t" .. n(w[4]) .. "\t" .. n(w[5]) .. "\t" .. n(w[6])
    .. "\t" .. n(col[1]) .. "\t" .. n(col[2]) .. "\t" .. n(col[3]) .. "\t" .. n(col[4]) .. "\t" .. (add and 1 or 0)
  if quad then line = line .. "\t" .. n(quad[1]) .. "\t" .. n(quad[2]) .. "\t" .. n(quad[3]) .. "\t" .. n(quad[4]) end
  emit(line)
end
local function shape(kind, fill, nums)
  if canvas then return end
  -- Where its first point lands decides: the interface draws its lines at the screen.
  local x, y = tonumber(nums[1]) or 0, tonumber(nums[2]) or 0
  local at = m[1] * x + m[3] * y + m[5] + S
  if at > S / 2 or at < -S / 2 then return end
  local w = world(m)
  if not w then return end
  local parts = { "S", kind, fill and 1 or 0 }
  for _, v in ipairs(w) do parts[#parts + 1] = n(v) end
  for _, v in ipairs(col) do parts[#parts + 1] = n(v) end
  for _, v in ipairs(nums) do parts[#parts + 1] = n(tonumber(v) or 0) end
  emit(table.concat(parts, "\t"))
end
G.rectangle = function(mode, x, y, w, h) shape("rectangle", mode == "fill", { x, y, w, h }) end
G.circle = function(mode, x, y, r) shape("circle", mode == "fill", { x, y, r }) end
G.ellipse = function(mode, x, y, rx, ry) shape("ellipse", mode == "fill", { x, y, rx, ry or rx }) end
G.polygon = function(mode, ...)
  local p = { ... }
  if type(p[1]) == "table" then p = p[1] end
  shape("polygon", mode == "fill", p)
end
G.line = function(...)
  local p = { ... }
  if type(p[1]) == "table" then p = p[1] end
  shape("line", false, p)
end
G.print, G.printf = function() end, function() end

-- Timers of the game's interface that a battle has running by now.
for _, k in ipairs({ "majorTimer", "dragTimerz", "specSoundSpam", "gameClock" }) do
  if rawget(_G, k) == nil then rawset(_G, k, 0) end
end
local ok, derr = xpcall(drawState0, debug.traceback)
if not ok then emit("E\tThe game's drawing stopped: " .. tostring(derr):gsub("[\r\n\t]", " ")) end
print = game_print
return table.concat(out, "\n")
