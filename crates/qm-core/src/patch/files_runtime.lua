-- QuarterMaster: the mods in the game and their files (QM.Files, feature mod_files)
--   QM.Files.mods()                 { { id, name, version, needs = { ids } }, ... }, in load order
--   QM.Files.list(mod_id[, folder]) the names in a folder of that mod, folders with "/" at the
--                                   end; empty when there is none
--   QM.Files.path(mod_id[, path])   the file's full path on disk, or nil; without path the mod's
--                                   own folder (nil for a zip). io.open can't open every one:
--                                   only read can, whatever letters are in it
--   QM.Files.read(mod_id, path)     its bytes as text, or nil; up to 64 MB
--   QM.Files.image(mod_id, path), QM.Files.image_data(mod_id, path)   a picture, or nil
-- files.rs answers (qm.mods, qm.mod_list, qm.mod_file, qm.mod_read) and refuses a path that leads out of the
-- mod's folder. A mod's zip is read like its folder: a file is unpacked when it is asked for.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Files then
    local F = {}
    _G.QM.Files = F
    local ok, qm = pcall(require, "qm")
    if not ok or type(qm) ~= "table" then qm = {} end

    -- One line for each refusal, however often a mod asks.
    local told = {}
    local function refuse(call, mod_id, path, why)
      local L = _G.QM.Log
      local at = L and L.where and L.where(3) or nil
      local text = "QM.Files." .. call .. "(" .. string.format("%q, %q", tostring(mod_id), tostring(path or "")) .. ")"
        .. (at and " in " .. at or "") .. " gives nothing: " .. tostring(why)
      if told[text] then return end
      told[text] = true
      if L then L.warn("Files", text, nil, at) else print("[QM][Files] " .. text) end
    end

    local function ask(fn, call, mod_id, path)
      if type(fn) ~= "function" or mod_id == nil then return nil end
      local answer, why = fn(tostring(mod_id), tostring(path or ""))
      if answer == false then refuse(call, mod_id, path, why) return nil end
      return answer
    end

    function F.mods()
      local read = type(qm.mods) == "string" and (loadstring or load)(qm.mods, "=qm.mods")
      return read and read() or {}
    end

    function F.list(mod_id, folder)
      local out = {}
      for name in string.gmatch(ask(qm.mod_list, "list", mod_id, folder) or "", "[^\n]+") do out[#out + 1] = name end
      return out
    end

    function F.path(mod_id, path) return ask(qm.mod_file, "path", mod_id, path) end

    function F.read(mod_id, path) return ask(qm.mod_read, "read", mod_id, path) end

    local function picture(call, mod_id, path, make)
      local bytes = ask(qm.mod_read, call, mod_id, path)
      if not bytes then return nil end
      local ok, img = pcall(function()
        return make(love.filesystem.newFileData(bytes, tostring(path):match("[^/\\]+$") or "image.png"))
      end)
      if ok and img then return img end
      refuse(call, mod_id, path, img)
      return nil
    end
    function F.image(mod_id, path)
      return picture("image", mod_id, path, function(data) return love.graphics.newImage(data) end)
    end
    function F.image_data(mod_id, path)
      return picture("image_data", mod_id, path, function(data) return love.image.newImageData(data) end)
    end
  end
end
