-- QuarterMaster: a mod's own data in the game's save (QM.Save, feature mod_save)
--   QM.Save.get(mod_id, key)          -> the value (a copy of a table), or nil
--   QM.Save.set(mod_id, key, value)   stores it; nil removes the key
--   QM.Save.all(mod_id)               -> a copy of all the mod's keys and values
--   QM.Save.clear(mod_id)             removes all of them
-- Values are numbers, strings, booleans and tables of them (keys strings or numbers), as the
-- game's save writer keeps them. Each mod's data is the save's root key mod_save_<mod_id>, so
-- it goes and comes with the save the player loads, a new profile starts without it, as does a
-- career the player resets, and the game ignores it when the mod is off. The save stamp lists it under the mod, so the launcher
-- shows what a removed mod left and can take it out.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Save then
    local S = { PREFIX = "mod_save_", MAX_DEPTH = 16 }
    _G.QM.Save = S

    local function fail(mod_id, what)
      -- No position: the line would be QuarterMaster's in main.lua, not the mod's call.
      error("QM.Save (" .. tostring(mod_id) .. "): " .. what, 0)
    end

    local function checkId(mod_id)
      if type(mod_id) ~= "string" or not mod_id:match("^[a-z0-9_%-]+$") then
        fail(mod_id, "the first value is the mod's id (lowercase letters, digits, _ and -), not " .. tostring(mod_id))
      end
    end

    local function checkKey(mod_id, key, where)
      local t = type(key)
      if t == "string" then return end
      if t == "number" and key == key and key ~= math.huge and key ~= -math.huge then return end
      fail(mod_id, where .. " has a key that is a " .. t .. " (" .. tostring(key) .. "); a save keeps string and number keys")
    end

    -- A copy that the save writer can keep; an error names the first value it cannot.
    local function copy(mod_id, v, where, depth, seen)
      local t = type(v)
      if t == "number" or t == "string" or t == "boolean" or t == "nil" then return v end
      if t ~= "table" then
        fail(mod_id, where .. " is a " .. t .. "; a save keeps numbers, strings, booleans and tables of them")
      end
      if seen[v] then fail(mod_id, where .. " holds itself; a save keeps no loops") end
      if depth > S.MAX_DEPTH then fail(mod_id, where .. " is nested more than " .. S.MAX_DEPTH .. " tables deep") end
      seen[v] = true
      local out = {}
      for k, x in pairs(v) do
        checkKey(mod_id, k, where)
        out[k] = copy(mod_id, x, where .. "." .. tostring(k), depth + 1, seen)
      end
      seen[v] = nil
      return out
    end

    -- A plain copy of what is stored, so a mod changes it only through set.
    local function clone(v)
      if type(v) ~= "table" then return v end
      local out = {}
      for k, x in pairs(v) do out[k] = clone(x) end
      return out
    end

    local function store(mod_id, make)
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return nil end
      local key = S.PREFIX .. mod_id
      local t = rawget(p, key)
      if type(t) ~= "table" then
        if not make then return nil end
        t = {}
        p[key] = t
      end
      return t, p, key
    end

    function S.get(mod_id, key)
      checkId(mod_id)
      checkKey(mod_id, key, "the key")
      local t = store(mod_id, false)
      if not t then return nil end
      return clone(t[key])
    end

    function S.set(mod_id, key, value)
      checkId(mod_id)
      checkKey(mod_id, key, "the key")
      local v = copy(mod_id, value, tostring(key), 1, {})
      local t, p, k = store(mod_id, v ~= nil)
      if not t then
        if v ~= nil then print("[QM][Save] " .. mod_id .. ": no game to save into yet; " .. tostring(key) .. " was not kept") end
        return false
      end
      t[key] = v
      if v == nil and next(t) == nil then p[k] = nil end
      return true
    end

    function S.all(mod_id)
      checkId(mod_id)
      return clone(store(mod_id, false) or {})
    end

    function S.clear(mod_id)
      checkId(mod_id)
      local p = rawget(_G, "player")
      if type(p) == "table" then p[S.PREFIX .. mod_id] = nil end
    end

    -- For the save stamp: mod id -> its root key, for each mod with data in the save.
    function S.keys(p)
      local out = {}
      if type(p) ~= "table" then return out end
      for k, v in pairs(p) do
        if type(k) == "string" and type(v) == "table" and k:sub(1, #S.PREFIX) == S.PREFIX then
          out[k:sub(#S.PREFIX + 1)] = k
        end
      end
      return out
    end

    -- The player's own resets (Reset Campaign, Reset both, the campaign menu's R) make the career
    -- anew in the same table, which keeps what mods put there: it goes first. Resetting Classic
    -- deletes its save.
    S.RESETS = { "op_resetCampaingButton", "op_resetBothButton", "debugReset" }
    function S.install()
      if S.installed or type(rawget(_G, "op_resetBothButton")) ~= "function" then return end
      S.installed = true
      for _, name in ipairs(S.RESETS) do
        local make = function(orig) return function(...)
          local p = rawget(_G, "player")
          for _, key in pairs(S.keys(p)) do p[key] = nil end
          return orig(...)
        end end
        local w = rawget(_G, "__qm_wrap")
        if type(rawget(_G, name)) ~= "function" then -- not in this game
        elseif type(w) == "function" then w(name, make)
        else rawset(_G, name, make(rawget(_G, name))) end
      end
    end
    local E = _G.QM.Events
    if E and type(E.tick) == "function" then
      local tick = E.tick
      E.tick = function(...)
        S.install()
        return tick(...)
      end
    end
  end
end
