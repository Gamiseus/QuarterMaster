-- QuarterMaster: sound lines (QM.Sounds)
-- A mod's own sound, one file or a set picked from by weight, played in place of one or more of
-- the game's sounds: a single sound (rainSound), a numbered set (contact: every one of contact1
-- to contact35) or one number of a set (contact7). Whatever the shapes, every game sound a line
-- replaces reads from the line, so the game's own count of a set no longer matters. A line with
-- no files plays nothing. From qm.toml, sounds.toml, a faction's [sound_lines] and [voices]
-- (each of its sets a line), or Lua; applied once the game has loaded its sounds (after
-- love.load); a faction's while it is active.
--   QM.Sounds.line(id, { files = { { path = <full path>, weight = 1 }, ... },
--     replaces = { "<game sound>", ... }, except = { "<number of a set>", ... }, most = 6 }, owner)
--     most: how many of the line may play at once. A nearer (louder) one takes the place of the
--     one farthest off; one that isn't nearer than any of them isn't started
--   QM.Sounds.replace(name, id)   the game's sound `name` plays line `id` too
--   QM.Sounds.play(what, volume)  plays a line (one of its files, by weight) or a game sound
--                                 (a set: one of its numbers); returns the source playing, or
--                                 nil when `most` left it out
--   QM.Sounds.limit(sources, most)  the same limit for sources of a mod's own, and their clones
--   QM.Sounds.find(name)          the game's sound: { set, count, slot }, or nil
--   QM.Sounds.catalogue()         every sound the game has loaded: { name, set, count, slot }
--   QM.Sounds.load(mod_id, table) a mod's [sound_lines], as the loader hands it (QM.Data)
--   QM.Sounds.lines               id -> the line as given
-- The game's sound loader does the replacing (__qm_sound_replace): each line's files are loaded
-- for each sound it replaces, at that sound's volume, looping and streaming. A sound the game
-- starts and stops (a loop) takes the line's first file, as a set can't be stopped.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Sounds then
    local S = { lines = {}, order = {}, owners = {}, applied = false, sources = {} }
    _G.QM.Sounds = S

    local function warn(msg, mod_id)
      local L = _G.QM.Log
      if L and L.warn then L.warn("Sounds", msg, mod_id) else print("[QM][Sounds] " .. msg) end
    end

    -- The game plays a clone of a sound, with a volume for how near it is, so the limit sits in
    -- LOVE's own clone and play, wrapped once a sound has one.
    local limited, wrapped = setmetatable({}, { __mode = "k" }), {}
    local function has_room(group, src)
      local quiet, low
      for i = #group, 1, -1 do
        local s = group[i]
        if s == src or not s:isPlaying() then table.remove(group, i) end
      end
      for i, s in ipairs(group) do
        local v = s:getVolume()
        if not low or v < low then quiet, low = i, v end
      end
      if #group >= group.most then
        if low >= src:getVolume() then return false end
        table.remove(group, quiet):stop()
      end
      group[#group + 1] = src
      return true
    end
    local function wrap_source(src)
      local meta = getmetatable(src)
      local api = type(meta) == "table" and meta.__index
      if type(api) ~= "table" or wrapped[api] then return end
      wrapped[api] = true
      local clone, play = api.clone, api.play
      api.clone = function(self, ...)
        local new = clone(self, ...)
        limited[new] = limited[self]
        return new
      end
      api.play = function(self, ...)
        local group = limited[self]
        if group and not has_room(group, self) then return false end
        return play(self, ...)
      end
    end
    local function join(group, sources)
      for _, src in ipairs(sources) do
        wrap_source(src)
        limited[src] = group
      end
    end
    function S.limit(sources, most)
      most = tonumber(most)
      if type(sources) ~= "table" or not most or most < 1 then warn("limit: a list of sources, and a number from 1") return false end
      join({ most = math.floor(most) }, sources)
      return true
    end
    -- One count for all of a line's sources, whichever sound of the game's they stand in for.
    local function limit_line(line, sources)
      if not line.most or not sources then return end
      line.group = line.group or { most = math.max(1, math.floor(line.most)) }
      join(line.group, sources)
    end

    local function apply_name(id, line, name)
      local replace = rawget(_G, "__qm_sound_replace")
      if type(replace) ~= "function" then return end
      local before = S.owners[name]
      if before and before ~= line.owner then
        warn("the game's " .. name .. " is replaced by " .. tostring(before) .. " and by " .. tostring(line.owner)
          .. "; " .. tostring(line.owner) .. "'s holds", line.mod)
      end
      local n, why, sources = replace(name, line.files or {}, line.owner, line.except)
      if n and n > 0 then
        limit_line(line, sources)
        S.owners[name] = line.owner
      else
        warn(id .. ": " .. (why or ("the game has no sound " .. name .. "; left out")), line.mod)
      end
    end

    local function apply_line(id)
      local line = S.lines[id]
      if not line then return end
      for _, name in ipairs(line.replaces or {}) do apply_name(id, line, name) end
    end

    -- A line by its id; applied now when the game's sounds are loaded, else once they are.
    function S.line(id, def, owner, mod_id)
      if type(id) ~= "string" or type(def) ~= "table" then warn("line: an id and a table") return false end
      local files = {}
      for _, f in ipairs(def.files or {}) do
        if type(f) == "table" and type(f.path) == "string" then
          local w = tonumber(f.weight) or 1
          if w > 0 then files[#files + 1] = { path = f.path, weight = w } end
        end
      end
      local replaces = {}
      for _, name in ipairs(def.replaces or {}) do replaces[#replaces + 1] = tostring(name) end
      local except = nil
      for _, name in ipairs(def.except or {}) do
        except = except or {}
        except[tostring(name)] = true
      end
      if not S.lines[id] then S.order[#S.order + 1] = id end
      S.lines[id] = { files = files, replaces = replaces, except = except, owner = owner or id, mod = mod_id, most = tonumber(def.most) }
      S.sources[id] = nil
      if S.applied then apply_line(id) end
      return true
    end

    -- The game's sound `name` plays line `id` too.
    function S.replace(name, id)
      local line = S.lines[id]
      if type(name) ~= "string" or not line then warn("replace: a game sound and a line's id") return false end
      line.replaces[#line.replaces + 1] = name
      if S.applied then apply_name(id, line, name) end
      return true
    end

    function S.find(name)
      local info = rawget(_G, "__qm_sound_info")
      return type(info) == "function" and info(name) or nil
    end

    function S.catalogue()
      local list = rawget(_G, "__qm_sound_list")
      return type(list) == "function" and list() or {}
    end

    local function pick(list)
      local r = math.random() * (list.qm_total or #list)
      for i = 1, #list do
        if r <= (list.qm_cum and list.qm_cum[i] or i) then return list[i] end
      end
      return list[#list]
    end

    -- Plays a line, or a game sound by its name; a copy, so it can sound over itself.
    function S.play(what, volume)
      local src
      local line = S.lines[what]
      if line then
        if not S.sources[what] then
          local load = rawget(_G, "__qm_sound_sources")
          S.sources[what] = type(load) == "function" and load(line.files, "static", 1, false) or false
          limit_line(line, S.sources[what])
        end
        src = S.sources[what] and pick(S.sources[what])
      else
        local info = S.find(what)
        if info then src = info.set and _G[what .. math.random(1, info.count)] or _G[what] end
      end
      if not src then warn("play: no line or game sound " .. tostring(what)) return nil end
      local ok, copy = pcall(src.clone, src)
      if not ok or not copy then return nil end
      if volume then pcall(copy.setVolume, copy, tonumber(volume) or 1) end
      local ran, started = pcall(copy.play, copy)
      if line and line.most and ran and started == false then return nil end
      return copy
    end

    function S.load(mod_id, t)
      local keys = {}
      for key in pairs(t or {}) do keys[#keys + 1] = tostring(key) end
      table.sort(keys)
      for _, key in ipairs(keys) do
        S.line(tostring(mod_id) .. ":" .. key, t[key], tostring(mod_id), mod_id)
      end
    end

    -- Called once the game has loaded (QuarterMaster's love.load wrapper).
    function S.apply()
      if S.applied then return end
      S.applied = true
      for _, id in ipairs(S.order) do apply_line(id) end
    end
  end
end
