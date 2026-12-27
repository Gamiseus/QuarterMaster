-- Runs a plugin of QM Engine. The plugin's own Lua gets the table `qm`; its LOVE callbacks work
-- as in any LOVE program. What it may open is its own mod, the open mod and the game, and it may
-- write only into the open mod. That keeps a plugin from harm by mistake; it is no wall against one
-- that means harm.
local json = require("json")
local fs = love.filesystem
local arg_of = {}
for _, a in ipairs(arg or {}) do
  local k, v = a:match("^%-%-(%w+)=(.*)$")
  if k then arg_of[k] = v:gsub("\\", "/"):gsub("/+$", "") end
end

local out = io.stdout
local function send(kind, value)
  value = value or {}
  value.type = kind
  out:write(json.encode(value), "\n")
  out:flush()
end
function print(...)
  local parts = {}
  for i = 1, select("#", ...) do parts[i] = tostring((select(i, ...))) end
  send("log", { text = table.concat(parts, "\t") })
end

local layers, open_file = require("layers"), io.open
local ffi = require("ffi")
ffi.cdef("int PHYSFS_mount(const char *, const char *, int); int PHYSFS_unmount(const char *); int PHYSFS_setWriteDir(const char *); const char *PHYSFS_getWriteDir(void);")
local physfs = ffi.load("love")

-- What a plugin finds as `qm` --------------------------------------------------------------------

qm = { api = 1, own = arg_of.own, project = arg_of.project, game = arg_of.game, json = json, on = {}, mods = {}, theme = {}, scale = 1 }

local function plain(path) return (path:gsub("\\", "/"):gsub("/+$", "")) end
local function inside(path, folder) path, folder = plain(path):lower(), folder:lower() return path == folder or path:sub(1, #folder + 1) == folder .. "/" end
local function clean(path) return not (path .. "/"):find("/%.%./") and not path:find("^%.%./") end
function qm.may_read(path) return clean(path) and (inside(path, qm.own) or inside(path, qm.project) or inside(path, qm.game) or inside(path, "C:/Windows/Fonts")) end
function qm.may_write(path) return clean(path) and inside(path, qm.project) end

-- Shows a folder (or the game's mnb.exe) in love.filesystem under a name of its own.
function qm.mount(folder, at)
  if not qm.may_read(folder) then return false end
  return physfs.PHYSFS_mount(folder, at, 1) ~= 0
end
function qm.unmount(folder) return physfs.PHYSFS_unmount(folder) ~= 0 end
-- Where love.filesystem writes: a folder of the open mod, or without one the plugin's own settings.
function qm.write_to(folder)
  if folder and not qm.may_write(folder) then return false end
  return physfs.PHYSFS_setWriteDir(folder or qm.home) ~= 0
end

-- The panels beside the view: rows are shown by QuarterMaster with its own controls. Only what
-- changed is sent.
local sent = {}
function qm.panel(name, rows)
  local text = json.encode(setmetatable(rows, json.list))
  if sent[name] == text then return end
  sent[name] = text
  out:write('{"type":"panel","name":', json.encode(name), ',"rows":', text, "}\n")
  out:flush()
end
-- title, dirty, undo and redo of what is open; hint is the line under the view.
function qm.state(state)
  local text = json.encode(state)
  if sent["\0state"] == text then return end
  sent["\0state"] = text
  send("state", { state = state })
end
-- { severity = "error" | "warning", text, path, line }
function qm.problems(list)
  local text = json.encode(setmetatable(list, json.list))
  if sent["\0problems"] == text then return end
  sent["\0problems"] = text
  send("problems", { list = list })
end
-- A folder of the open mod with those above it, as love.filesystem can't make one outside itself.
function qm.mkdir(path)
  path = plain(path)
  if not inside(path, qm.project) then path = qm.project .. "/" .. path end
  if not qm.may_write(path) then return false end
  if path:lower() == qm.project:lower() then return true end
  local was = ffi.string(physfs.PHYSFS_getWriteDir() or "")
  if not qm.write_to(qm.project) then return false end
  local ok = fs.createDirectory(path:sub(#qm.project + 2))
  physfs.PHYSFS_setWriteDir(was ~= "" and was or nil)
  return ok
end
-- Opens a file of the open mod: a picture or drawing in the program the user picked for it, a sound
-- or text in the one Windows has.
function qm.open_outside(path) send("outside", { path = path }) end
-- Lets the user pick the program that a file such as `path` opens in; without one, pictures.
-- qm.painter and qm.drawer are the names of the picked ones, for pictures and for drawings (.svg).
function qm.choose_painter(path) send("painter", { path = path }) end

-- Pictures that are kept in a paint program's own file, with its layers, beside their .png.
local MOD = "open mod/"          -- where the host itself sees the open mod
local seen, made, looked = {}, {}, {}
local function layered(folder, new)
  local list, names, found = fs.getDirectoryItems(MOD .. folder), {}, {}
  for _, name in ipairs(list) do names[name:lower()] = true end
  for _, name in ipairs(list) do
    local stem, kind = name:match("^(.+)%.(%w+)$")
    if kind and layers.KINDS[kind:lower()] and (stem == new or names[stem:lower() .. ".png"]) then found[#found + 1] = { from = folder .. "/" .. name, png = folder .. "/" .. stem .. ".png", kind = kind } end
  end
  return found
end
-- A folder of the open mod from its top, however it was given.
local function from_top(path)
  path = plain(path)
  if inside(path, qm.project) then path = path:sub(#qm.project + 2) end
  return clean(path) and not path:find(":") and path or nil
end
-- The file with the layers of a picture, or nil when it has none.
function qm.layers_of(png)
  png = from_top(png)
  for _, f in ipairs(png and layered(png:match("^(.*)/[^/]*$") or ".") or {}) do if f.png:lower() == png:lower() then return f.from end end
end
-- Makes the pictures of a folder anew whose file with layers was saved since the last call. `new`:
-- a name whose picture is made even when there is none yet. Gives { png, from, note, size, was } for
-- each, the sizes as { width, height }, or { from, wrong } for one that can't be used.
function qm.renew_pictures(folder, new)
  folder = from_top(folder)
  local out = {}
  for _, f in ipairs(folder and layered(folder, new) or {}) do
    local info, old = fs.getInfo(MOD .. f.from, "file"), fs.getInfo(MOD .. f.png, "file")
    local now = info and info.modtime .. " " .. info.size
    -- at the first look only one that is younger than its picture
    if seen[f.from] == nil and not looked[folder] and old and old.modtime >= (info and info.modtime or 0) then seen[f.from] = now end
    if now and seen[f.from] ~= now then
      local picture, note, again = layers.picture(fs.read(MOD .. f.from) or "", f.kind)
      if picture then
        seen[f.from] = now
        local before, bytes = old and fs.read(MOD .. f.png), picture:encode("png"):getString()
        if bytes ~= before then
          local function write(path, text)
            local file, why = open_file(qm.project .. "/" .. path, "wb")
            if not file then return why end
            local ok, bad = file:write(text)
            file:close()
            return not ok and bad or nil
          end
          -- one that was changed by itself is kept
          local wrong = before and before ~= made[f.png] and write(f.png .. ".bak", before) or write(f.png, bytes)
          if not wrong then made[f.png] = bytes end
          local good, was = pcall(love.image.newImageData, fs.newFileData(before or "", "was.png"))
          out[#out + 1] = wrong and { from = f.from, wrong = tostring(wrong) } or { png = f.png, from = f.from, note = note, size = { picture:getDimensions() }, was = good and { was:getDimensions() } or nil }
        end
      elseif not again then
        seen[f.from] = now
        out[#out + 1] = { from = f.from, wrong = note }
      end
    end
  end
  if folder then looked[folder] = true end
  return out
end
-- Writes into mod.json that the open mod needs another one: qm.need("other-mod", ">=1.2.0").
function qm.need(id, range) send("need", { id = id, range = range or "*" }) end
-- Turns on a part of QuarterMaster for the open mod (qm_features in mod.json).
function qm.feature(name) send("feature", { name = name }) end
function qm.say(text, tone) send("say", { text = text, tone = tone }) end
-- Shows a file of the open mod in the text editor.
function qm.show(path, line) send("show", { path = path, line = line }) end

-- The keyboard stays with QuarterMaster, which hands on what is meant for the view.
local held = {}
local down = love.keyboard.isDown
function love.keyboard.isDown(...)
  for _, k in ipairs({ ... }) do
    local mod = k:match("^[lr](%a+)$")
    if held[mod or k] then return true end
  end
  return down(...)
end

local function call(name, ...)
  local f = qm.on[name]
  if f then return f(...) end
end
local TAKES = {}
function TAKES.hello(m) qm.theme, qm.scale, qm.language, qm.painter, qm.drawer = m.theme or {}, m.scale or 1, m.language, m.painter, m.drawer call("theme") end
function TAKES.open(m) call("open", m.kind, m.id, m.path) end
function TAKES.new(m) call("new", m.kind) end
function TAKES.press(m) call("press", m.panel, m.id, m.button or 1) end
function TAKES.set(m) call("set", m.panel, m.id, m.value) end
function TAKES.step(m) call("step", m.panel, m.id, m.value) end
function TAKES.undo() call("undo") end
function TAKES.redo() call("redo") end
function TAKES.drop() call("drop") end
function TAKES.save(m)
  local ok, why = call("save")
  -- QM Engine asks right away what is still unsaved, and a plugin says so only at its next look:
  -- its state counts as saved until then
  if ok ~= false and sent["\0state"] then
    local state = json.decode(sent["\0state"])
    state.dirty, sent["\0state"] = false, nil
    send("state", { state = state })
  end
  send("saved", { ok = ok ~= false, why = why, turn = m.turn })
end
function TAKES.check(m) call("check") send("checked", { turn = m.turn }) end
function TAKES.held(m) held = m.keys or {} end
function TAKES.key(m) if m.down then if love.keypressed then love.keypressed(m.key, m.key, m.again or false) end elseif love.keyreleased then love.keyreleased(m.key, m.key) end end
function TAKES.text(m) if love.textinput then love.textinput(m.text) end end
function TAKES.ping(m) send("pong", { turn = m.turn }) end

-- Start and loop ----------------------------------------------------------------------------------

local function trouble(message)
  local trace = debug.traceback(tostring(message), 3)
  send("died", { text = tostring(message), trace = trace })
end

local folder, file = arg_of.main:match("^(.*)/([^/]+)$")
if not folder then folder, file = "", arg_of.main end

function love.load()
  qm.home = fs.getSaveDirectory()
  fs.createDirectory("")
  love.keyboard.setKeyRepeat(true)
  love.thread.newThread("listen.lua"):start()
  -- written another way than qm.own: a folder that is mounted under its name is not mounted again
  if physfs.PHYSFS_mount((qm.own:gsub("/", "\\")), "own", 1) == 0 then error("the folder of the plugin can't be opened: " .. qm.own) end
  physfs.PHYSFS_mount((qm.project:gsub("/", "\\")) .. "\\.", "open mod", 1)
  local root = "own/" .. (folder ~= "" and folder .. "/" or "")
  fs.setRequirePath(root .. "?.lua;" .. root .. "?/init.lua")

  -- Not for plugins: other programs, and files past the folders above.
  local open = io.open
  io.popen, os.execute, os.exit, os.remove, os.rename, os.tmpname, package.loadlib = nil, nil, nil, nil, nil, nil, nil
  io.output, io.input, io.stdin, io.stdout, io.lines, io.tmpfile = nil, nil, nil, nil, nil, nil
  io.open = function(path, mode)
    mode = mode or "r"
    if mode:find("[wa+]") and not qm.may_write(path) or not qm.may_read(path) then return nil, path .. ": a plugin may not open this" end
    return open(path, mode)
  end
  package.loaded.ffi, package.preload.ffi = nil, function() error("a plugin has no ffi") end
  package.loaded.socket, package.preload.socket, package.preload["socket.core"], package.preload.https = nil, nil, nil, nil

  -- a plugin's own files of these names are not this program's
  package.loaded.main, package.loaded.conf, package.loaded.json, package.loaded.layers = nil, nil, nil, nil
  love.thread = nil
  -- The window is QuarterMaster's to move and to name.
  for _, k in ipairs({ "setMode", "updateMode", "setPosition", "setFullscreen", "setTitle", "setIcon", "close", "minimize", "maximize", "restore" }) do love.window[k] = function() return true end end
  love.window.showMessageBox = function(title, text) qm.say(title .. ": " .. text, "bad") return true end

  local before = {}
  for _, k in ipairs({ "load", "keypressed", "keyreleased", "textinput", "update", "draw" }) do before[k] = love[k] end
  love.load = nil
  assert(fs.load(root .. file))()
  if love.load and love.load ~= before.load then love.load({}) end
  send("ready", {})
end

-- A plugin that is being written starts again when one of its files changes.
local own_files, next_look = nil, 0
local function own_look()
  local now = {}
  local function look(at, depth)
    for _, name in ipairs(fs.getDirectoryItems(at)) do
      local path = at .. "/" .. name
      local info = fs.getInfo(path)
      if info and info.type == "directory" and depth < 4 and name:sub(1, 1) ~= "." then look(path, depth + 1)
      elseif info and name:find("%.lua$") or name == "plugin.toml" then now[#now + 1] = path .. (info and info.modtime or "") end
    end
  end
  look("own" .. (folder ~= "" and "/" .. folder or ""), 0)
  if folder ~= "" then look("own/editor", 0) end
  now = table.concat(now, "\n")
  if own_files and own_files ~= now then send("changed") end
  own_files = now
end

local BEAT = 1 / 60
function love.run()
  local lines, stopped = love.thread.getChannel("qm lines"), false
  local ok = xpcall(function() love.load() end, trouble)
  if not ok then return function() return 1 end end
  local last, seen = love.timer.getTime(), true
  love.timer.step()
  return function()
    local good = xpcall(function()
      local line = lines:pop()
      while line ~= nil do
        if line == false then stopped = true return end
        local m = json.decode(line)
        if m.type == "quit" then stopped = true return end
        if m.type == "seen" then seen = m.value elseif TAKES[m.type] then TAKES[m.type](m) end
        line = lines:pop()
      end
      love.event.pump()
      for name, a, b, c, d, e, f in love.event.poll() do
        -- closing is QuarterMaster's to say, and the keys come from it
        if name ~= "quit" and name ~= "keypressed" and name ~= "keyreleased" and name ~= "textinput" then
          -- the keys go to the view that was clicked, no longer to a field
          if name == "mousepressed" then send("touched") end
          love.handlers[name](a, b, c, d, e, f)
        end
      end
      local dt = love.timer.step()
      if love.update then love.update(dt) end
      if arg_of.watch and love.timer.getTime() > next_look then
        next_look = love.timer.getTime() + 1
        own_look()
      end
      if seen and love.graphics.isActive() then
        love.graphics.origin()
        love.graphics.clear(love.graphics.getBackgroundColor())
        if love.draw then love.draw() end
        love.graphics.present()
      end
    end, trouble)
    if not good then return 1 end
    if stopped then return 0 end
    local now = love.timer.getTime()
    love.timer.sleep(math.max(0.001, last + BEAT - now))
    last = love.timer.getTime()
  end
end
