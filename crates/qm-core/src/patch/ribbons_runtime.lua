-- QuarterMaster: ribbons a mod gives the profile (QM.Ribbons, feature ribbons)
--   QM.Ribbons.define(id, t)   a ribbon: t.name, t.text (its line on the ribbons page), t.image
--                              (a game image's name, a file, or an image; 75 by 28 as the game's)
--   QM.Ribbons.give(id)        gives it, with the game's announcement; false if had or unknown
--   QM.Ribbons.has(id)         whether the profile has it
--   QM.Ribbons.take(id)        takes it away; false if it wasn't there
-- The game keeps ribbons as numbers in player.ribs and draws rib<n>, ribName_<n> and
-- ribDesc_<n>. A mod's ribbon gets a number for the session (5001 on), which never reaches a
-- save: each write of a profile (the game's serialize) leaves the numbers out and keeps the
-- ribbons in player.qm_ribbons by id, name and text, and they come back when the save is read.
-- So a save stays good without QuarterMaster or the mod, and a ribbon whose mod is gone shows
-- a plain placeholder under its saved name. They stay with the profile until taken away, a
-- Campaign reset too.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Ribbons then
    local R = { defs = {}, idToNum = {}, numToId = {}, nextNum = 5001, KEY = "qm_ribbons" }
    _G.QM.Ribbons = R

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Ribbons", tostring(msg)) else print("[QM][Ribbons] " .. tostring(msg)) end
    end

    local placeholder
    local function blank()
      if placeholder == nil then
        local ok, img = pcall(function()
          local d = love.image.newImageData(75, 28)
          d:mapPixel(function(x, y)
            local edge = x < 2 or y < 2 or x > 72 or y > 25
            local v = edge and 0.75 or 0.35
            return v, v, v, 1
          end)
          return love.graphics.newImage(d)
        end)
        placeholder = ok and img or false
      end
      return placeholder or nil
    end

    -- A ribbon's image. A name is looked up when the ribbon is shown, since the images in a
    -- mod's assets/sprites/ come in during love.load, after a mod's code has run: a game image by
    -- that name, or a file when it has a / or a dot. final: the images are all in by now, so a
    -- name still missing is a mistake worth a line in the log.
    local function imageOf(d, final)
      if d.image or not d.imageName then return d.image end
      local named = rawget(_G, d.imageName)
      if named ~= nil and (type(named) == "userdata" or type(named) == "table") and named.getWidth then
        d.image = named
      elseif d.imageName:find("[/%.]") then
        if not d.tried then
          d.tried = true
          local ok, loaded = pcall(function() return love.graphics.newImage(d.imageName) end)
          if ok then d.image = loaded else warn(d.id .. ": can't load " .. d.imageName .. ": " .. tostring(loaded)) end
        end
      elseif final and not d.warned then
        d.warned = true
        warn(d.id .. ": no game image named " .. d.imageName)
      end
      return d.image
    end

    -- The game's globals for a number: the mod's ribbon, or what the save says of it.
    local function show(n, id, saved, final)
      local d = R.defs[id]
      _G["rib" .. n] = (d and imageOf(d, final)) or blank()
      _G["ribName_" .. n] = (d and d.name) or (saved and saved.name) or id
      _G["ribDesc_" .. n] = (d and d.text) or (saved and saved.text) or ""
    end

    local function numberFor(id, saved)
      local n = R.idToNum[id]
      if not n then
        n = R.nextNum
        R.nextNum = n + 1
        R.idToNum[id], R.numToId[n] = n, id
      end
      show(n, id, saved)
      return n
    end

    local function ribs(p)
      if type(p.ribs) ~= "table" then p.ribs = {} end
      return p.ribs
    end

    local function holds(list, n)
      for _, v in ipairs(list) do if v == n then return true end end
      return false
    end

    -- Before a write: the mod ribbons out of player.ribs and into player.qm_ribbons, by id.
    function R.store(p)
      if type(p) ~= "table" then return end
      local kept, seen = {}, {}
      for _, e in ipairs(type(p[R.KEY]) == "table" and p[R.KEY] or {}) do
        if type(e) == "table" and type(e.id) == "string" and not seen[e.id] then
          seen[e.id] = true
          kept[#kept + 1] = e
        end
      end
      local list = ribs(p)
      for i = #list, 1, -1 do
        local id = R.numToId[list[i]]
        if id then
          table.remove(list, i)
          if not seen[id] then
            seen[id] = true
            local d = R.defs[id]
            table.insert(kept, { id = id, name = d and d.name, text = d and d.text })
          end
        end
      end
      for _, e in ipairs(kept) do
        local d = R.defs[e.id]
        if d then e.name, e.text = d.name, d.text end
      end
      p[R.KEY] = #kept > 0 and kept or nil
    end

    -- After a write, and when a save is read: each kept ribbon back in player.ribs. On a read, a
    -- number of an earlier session (saves written by QuarterMaster 3.0.0 to 3.0.2 hold them) goes.
    function R.restore(p, read)
      if type(p) ~= "table" then return end
      if read and type(p.ribs) == "table" then
        for i = #p.ribs, 1, -1 do if (tonumber(p.ribs[i]) or 0) > 5000 then table.remove(p.ribs, i) end end
      end
      if type(p[R.KEY]) ~= "table" then return end
      local list = ribs(p)
      for _, e in ipairs(p[R.KEY]) do
        if type(e) == "table" and type(e.id) == "string" then
          local n = numberFor(e.id, e)
          if not holds(list, n) then list[#list + 1] = n end
        end
      end
    end

    function R.define(id, t)
      if type(id) ~= "string" or id == "" or type(t) ~= "table" then
        warn("define needs an id and a table: QM.Ribbons.define(\"example_mod:medal\", { name = ..., image = ... })")
        return nil
      end
      local d = { id = id, name = tostring(t.name or id), text = tostring(t.text or "") }
      if type(t.image) == "string" then d.imageName = t.image else d.image = t.image end
      R.defs[id] = d
      if R.idToNum[id] then show(R.idToNum[id], id) end
      return R.defs[id]
    end

    function R.has(id)
      local p = rawget(_G, "player")
      local n = R.idToNum[id]
      return type(p) == "table" and n ~= nil and holds(ribs(p), n)
    end

    function R.give(id)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return false end
      if not R.defs[id] then
        warn("give: no ribbon " .. tostring(id) .. "; define it first")
        return false
      end
      if R.has(id) then return false end
      local n = numberFor(id)
      local list = ribs(p)
      list[#list + 1] = n
      R.store(p)
      R.restore(p)
      if type(rawget(_G, "announceRibbon")) == "function" then pcall(announceRibbon, n) end
      return true
    end

    function R.take(id)
      local p = rawget(_G, "player")
      local n = R.idToNum[id]
      if type(p) ~= "table" or not n then return false end
      local list, found = ribs(p), false
      for i = #list, 1, -1 do
        if list[i] == n then table.remove(list, i) found = true end
      end
      if type(p[R.KEY]) == "table" then
        for i = #p[R.KEY], 1, -1 do
          if type(p[R.KEY][i]) == "table" and p[R.KEY][i].id == id then table.remove(p[R.KEY], i) found = true end
        end
        if #p[R.KEY] == 0 then p[R.KEY] = nil end
      end
      return found
    end

    -- Every write of a profile goes through the game's serializer (require "includes/ser"), as a
    -- deep copy; this runs before main.lua takes its copy. The player gets the same as the copy:
    -- by then the game may have put a ribbon passed on from Classic in player.ribs by its number,
    -- which reading the save takes out, or emptied the list for a Campaign reset.
    local okSer, ser = pcall(require, "includes/ser")
    if okSer and type(ser) == "function" and package and package.loaded then
      package.loaded["includes/ser"] = function(t, ...)
        if type(t) ~= "table" or type(t.ribs) ~= "table" then return ser(t, ...) end
        R.store(t)
        local ok, out = pcall(ser, t, ...)
        R.restore(t)
        local p = rawget(_G, "player")
        if p ~= t and type(p) == "table" and type(p.ribs) == "table" then
          R.store(p)
          R.restore(p)
        end
        if not ok then error(out, 0) end
        return out
      end
    end

    local E = _G.QM.Events
    if E and E.on then
      -- Each read save (a frame after it, so the images are in): the mod's ribbons' names looked
      -- up again, then the save's ribbons.
      E.on("game_loaded", function()
        for n, id in pairs(R.numToId) do
          if R.defs[id] then show(n, id, nil, true) end
        end
        R.restore(rawget(_G, "player"), true)
      end, "qm:ribbons")
    end
  end
end
