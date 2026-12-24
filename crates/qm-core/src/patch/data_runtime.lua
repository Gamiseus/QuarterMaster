-- QuarterMaster: tables from qm.toml (QM.Data)
-- A mod's qm.toml can hold tables the game reads while it runs: [pools], [[ordnance]] (with
-- its [[explosions]], compiled by the loader into one table), and more as QuarterMaster
-- grows. An icon that names a file reaches the game as icon_file, its full path (QM.Data.icon
-- loads it). The loader hands each mod's tables to QM.Data.apply once the game has
-- loaded (just before setOptionVolume, where the asset and sprite patches run), and each table
-- goes to the part of QuarterMaster that reads it (its load(mod_id, table) function).
--   QM.Data.mods[mod_id]   the tables a mod gave, as written
do
  _G.QM = _G.QM or {}
  if not _G.QM.Data then
    local D = { mods = {}, readers = {} }
    _G.QM.Data = D

    local function warn(msg, mod_id)
      local L = _G.QM.Log
      if L then L.warn("Data", msg, mod_id) else print("[QM][Data] " .. msg) end
    end

    -- Which QM table reads each qm.toml table.
    D.readers = { pools = "Pools", strings = "Strings", buffs = "Buffs", vehicles = "Vehicles", perks = "Perks",
      abilities = "Abilities", conditions = "Conditions", ordnance = "Ordnance", campaign = "Campaign",
      map = "Map", waves = "Waves", civilians = "Civilians", map_types = "Maps", spawn_zones = "Spawns",
      resources = "Resources", structures = "Structures", sound_lines = "Sounds", bodies = "Bodies" }

    -- An image from a file, by its full path: a qm.toml icon that names a file (the loader
    -- gives its path as icon_file). nil, with a log line, when it can't be read.
    function D.image(path)
      local f = io.open(tostring(path), "rb")
      if not f then
        print("[QM][Data] missing file " .. tostring(path))
        return nil
      end
      local bytes = f:read("*a")
      f:close()
      local ok, img = pcall(function()
        return love.graphics.newImage(love.filesystem.newFileData(bytes, tostring(path):match("[^/]+$") or "icon.png"))
      end)
      if ok and img then return img end
      print("[QM][Data] can't load image " .. tostring(path) .. ": " .. tostring(img))
      return nil
    end

    -- A mod's picture as pixels (love.image ImageData), to make another picture from.
    function D.image_data(path)
      local f = io.open(tostring(path), "rb")
      if not f then
        print("[QM][Data] missing file " .. tostring(path))
        return nil
      end
      local bytes = f:read("*a")
      f:close()
      local ok, data = pcall(function()
        return love.image.newImageData(love.filesystem.newFileData(bytes, tostring(path):match("[^/]+$") or "ground.png"))
      end)
      if ok and data then return data end
      print("[QM][Data] can't read image " .. tostring(path) .. ": " .. tostring(data))
      return nil
    end

    -- An entry's icon_file (see D.image) made its icon_image.
    function D.icon(k)
      if k.icon_file then
        k.icon_image = D.image(k.icon_file)
        k.icon_file = nil
      end
      return k
    end

    function D.apply(mod_id, tables)
      D.mods[mod_id] = tables
      for name, t in pairs(tables or {}) do
        local api = D.readers[name] and _G.QM[D.readers[name]]
        if type(api) == "table" and type(api.load) == "function" then
          local ok, err = pcall(api.load, mod_id, t)
          if not ok then warn(mod_id .. ": [" .. name .. "] failed: " .. tostring(err), mod_id) end
        else
          warn(mod_id .. ": nothing in this QuarterMaster reads [" .. tostring(name) .. "]", mod_id)
        end
      end
    end
  end
end
