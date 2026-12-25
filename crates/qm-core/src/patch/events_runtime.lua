-- QuarterMaster: game events (QM.Events)
-- A mod reacts to what happens in the game without patching the game's code:
--   QM.Events.on(name, handler[, owner]) -> id     runs handler(...) when the event happens
--   QM.Events.off(id)                              stops it
--   QM.Events.emit(name, ...)                      sends an event (a mod's own: "<mod_id>:<name>")
--   QM.Events.after(seconds, fn[, owner]) -> id    runs fn() once, seconds of battle from now
--                               (set between battles: from the next battle's start)
-- Built-in events, found by watching the game once a frame:
--   battle_start, battle_end    a battle (or mission) begins, and ends back in the menus
--   wave_start(wave)            a new wave in a wave mode (classic and the like)
--   world_moved(amount)         Mazocore moved its world back: every x is amount less than a frame
--                               ago (the game moves its own lists; a mod's own positions are its)
--   game_saved(file)            the game wrote a save file (saveMNB3.lua, saveMNB2.lua, ...)
--   game_loaded(file)           the game read a save file into play
--   soldier_spawned(soldier, kind)  a soldier of either side is new in player.deployedTroops, once
--                               the code that made him has finished: kind "soldier", "crew" (bailed
--                               out of a vehicle, or a gun's crew) or "corpse". Marked qmSpawned,
--                               which the save keeps; soldiers in a save read in are marked silently.
-- Every handler runs protected. An error is logged with the handler's owner; a handler that
-- fails three times in a row is removed, so one broken mod never floods the log.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Events then
    local E = { handlers = {}, timers = {}, nextId = 0, MAX_FAILURES = 3 }
    _G.QM.Events = E

    -- A failed handler, logged with where it was written (QM.Log keeps it for the launcher).
    local function failed(text, owner)
      local L = _G.QM.Log
      if L then L.warn("Events", text, nil, owner) else print("[QM][Events] " .. text) end
    end

    -- Who a handler belongs to, for the log: the owner given, else where it was written.
    local function ownerOf(fn)
      if debug and debug.getinfo then
        local ok, info = pcall(debug.getinfo, fn, "S")
        if ok and info then
          return tostring(info.short_src) .. ":" .. tostring(info.linedefined)
        end
      end
      return "a handler"
    end

    -- Soldiers: every one in player.deployedTroops not yet marked is new. Only watched while a
    -- handler listens; soldiers there when the first one starts listening are old.
    local function mark_all()
      local p = rawget(_G, "player")
      local troops = type(p) == "table" and p.deployedTroops
      if type(troops) ~= "table" then return end
      for _, d in ipairs(troops) do
        if type(d) == "table" then d.qmSpawned = 1 end
      end
    end

    -- The game's bail-out makes an Allied tank's crew as plain soldiers (createGrunt): mark them.
    local function wrap_crews()
      local abandon = rawget(_G, "abandonDecision")
      if E.crewsWrapped or type(abandon) ~= "function" then return end
      E.crewsWrapped = true
      local function troops()
        local p = rawget(_G, "player")
        return type(p) == "table" and type(p.deployedTroops) == "table" and p.deployedTroops or {}
      end
      local function after(before, ...)
        local t = troops()
        for i = before + 1, #t do
          if type(t[i]) == "table" and t[i].qmSpawned == nil then t[i].qmCrew = 1 end
        end
        return ...
      end
      _G.abandonDecision = function(...)
        local before = #troops()
        return after(before, abandon(...))
      end
    end

    local function kind_of(d)
      if d.state == "dead" then return "corpse" end
      if d.qmCrew or d.tag == "crew" or d.spec == "crew" then return "crew" end
      return "soldier"
    end

    local function new_soldiers()
      local p = rawget(_G, "player")
      local troops = type(p) == "table" and p.deployedTroops
      if type(troops) ~= "table" then return end
      wrap_crews()
      local fresh
      for _, d in ipairs(troops) do
        if type(d) == "table" and d.qmSpawned == nil then
          d.qmSpawned = 1
          fresh = fresh or {}
          fresh[#fresh + 1] = d
        end
      end
      -- After the scan: a handler may add or remove soldiers.
      for _, d in ipairs(fresh or {}) do E.emit("soldier_spawned", d, kind_of(d)) end
    end

    function E.on(name, fn, owner)
      if type(name) ~= "string" or type(fn) ~= "function" then
        print("[QM][Events] on() needs an event name and a function")
        return nil
      end
      if name == "soldier_spawned" and not E.watchSoldiers then
        E.watchSoldiers = true
        mark_all()
        wrap_crews()
      end
      E.nextId = E.nextId + 1
      E.handlers[#E.handlers + 1] = {
        id = E.nextId,
        name = name,
        fn = fn,
        owner = type(owner) == "string" and owner or ownerOf(fn),
        failures = 0,
      }
      return E.nextId
    end

    function E.off(id)
      for i = #E.handlers, 1, -1 do
        if E.handlers[i].id == id then
          table.remove(E.handlers, i)
          return true
        end
      end
      for i = #E.timers, 1, -1 do
        if E.timers[i].id == id then
          table.remove(E.timers, i)
          return true
        end
      end
      return false
    end

    -- The battle's clock: the game's mission time, a second at a time, stopped while paused.
    local function clock()
      local p = rawget(_G, "player")
      return type(p) == "table" and tonumber(p.missionTime) or 0
    end

    local function in_battle()
      local p = rawget(_G, "player")
      return type(p) == "table" and p.gameState == 0
    end

    -- Whether the battle that starts goes on from a save: the game sets a new one's clock to 0.
    function E._resumed() return clock() > 1 end

    -- fn once the battle has gone on `seconds` more; dropped when the battle ends. Set outside a
    -- battle, the seconds count from the next battle's start (the clock is the last battle's
    -- until the game resets it).
    function E.after(seconds, fn, owner)
      if type(fn) ~= "function" then
        print("[QM][Events] after() needs a number of seconds and a function")
        return nil
      end
      local wait = math.max(0, tonumber(seconds) or 0)
      E.nextId = E.nextId + 1
      E.timers[#E.timers + 1] = { id = E.nextId, due = in_battle() and clock() + wait or nil, wait = wait, fn = fn,
        owner = type(owner) == "string" and owner or ownerOf(fn) }
      return E.nextId
    end

    local function run_timers()
      if #E.timers == 0 then return end
      local now, due = clock(), {}
      for i = #E.timers, 1, -1 do
        if E.timers[i].due == nil then E.timers[i].due = now + E.timers[i].wait end
        if E.timers[i].due <= now then
          due[#due + 1] = E.timers[i]
          table.remove(E.timers, i)
        end
      end
      for i = #due, 1, -1 do
        local ok, err = pcall(due[i].fn)
        if not ok then failed("after: " .. due[i].owner .. " failed: " .. tostring(err), due[i].owner) end
      end
    end

    -- E.only(owner), while set: whether a handler hears. A scene's map (scenes_map_runtime.lua) begins and
    -- ends as a battle for QuarterMaster's own parts only.
    function E.emit(name, ...)
      -- A copy: a handler may add or remove handlers while it runs.
      local list = {}
      for _, h in ipairs(E.handlers) do
        if h.name == name and (E.only == nil or E.only(h.owner)) then list[#list + 1] = h end
      end
      for _, h in ipairs(list) do
        local ok, err = pcall(h.fn, ...)
        if ok then
          h.failures = 0
        else
          h.failures = h.failures + 1
          failed(name .. ": " .. h.owner .. " failed: " .. tostring(err), h.owner)
          if h.failures >= E.MAX_FAILURES then
            E.off(h.id)
            failed(name .. ": " .. h.owner .. " failed " .. E.MAX_FAILURES
              .. " times in a row and was removed", h.owner)
          end
        end
      end
    end

    -- The battle is over: its end is told, once.
    local function battle_over(state)
      E.lastState, E.lastWave, E.timers = state, nil, {}
      E.emit("battle_end")
    end

    -- Classic's end saves its profile and goes back to the Campaign's before the frame is over
    -- (postMNB2Mission), so the battle's result and end are told just before that save: `player`
    -- is still the battle's, and what a mod keeps in it is written. Trench mode, which goes on
    -- with its own profile, is told as the other modes are.
    local function wrap_classic_end()
      if E.classicWrapped or type(rawget(_G, "postMNB2Mission")) ~= "function" then return end
      E.classicWrapped = true
      local make = function(orig) return function(...)
        local p, store = rawget(_G, "player"), rawget(_G, "ProfileStore")
        if E.lastState ~= 0 or type(p) ~= "table" or p.mnb2SubGame == 8 or type(store) ~= "table" then return orig(...) end
        local save = store.save
        store.save = function(...)
          store.save = save
          if E.result then E.result() end
          battle_over(p.gameState)
          local D = _G.QM.Debrief
          if D and D.prepare then D.prepare() end
          return save(...)
        end
        local r = { pcall(orig, ...) }
        store.save = save
        -- The Campaign's profile goes on in the menus: no battle starts with it.
        local now = rawget(_G, "player")
        if now ~= p and type(now) == "table" then E.lastState = now.gameState end
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end end
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then w("postMNB2Mission", make) else rawset(_G, "postMNB2Mission", make(postMNB2Mission)) end
    end

    -- Called by the save guard.
    function E.saved(file)
      E.emit("game_saved", file)
    end

    -- A save was read; the game puts it in play after the read, so the event waits a frame.
    -- With the profile read (the game's own save store, ProfileStore.load), it counts once it
    -- is in play, whenever that is: some reads only look (the records, the Trench menu).
    E.loadedProfiles = setmetatable({}, { __mode = "k" })
    function E.loading(file, profile)
      if type(profile) == "table" then
        E.loadedProfiles[profile] = file
      else
        E.pendingLoad = file
      end
    end

    -- Once a frame (QuarterMaster wraps love.update after love.load).
    function E.tick()
      wrap_classic_end()
      if E.pendingLoad then
        local file = E.pendingLoad
        E.pendingLoad = nil
        if E.watchSoldiers then mark_all() end
        E.emit("game_loaded", file)
      end
      local now = rawget(_G, "player")
      if now ~= E.lastPlayer then
        E.lastPlayer = now
        local read = type(now) == "table" and E.loadedProfiles[now]
        if read then
          E.loadedProfiles[now] = nil
          if E.watchSoldiers then mark_all() end
          E.emit("game_loaded", read)
        end
      end
      if E.watchSoldiers then new_soldiers() end
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      local state = p.gameState
      if state ~= E.lastState then
        local was = E.lastState
        E.lastState = state
        if state == 0 then
          E.lastWave = tonumber(p.currentWave)
          E.emit("battle_start")
        elseif was == 0 then
          battle_over(state)
        end
      end
      if state == 0 then
        -- Mazocore's world (includes/worldOrigin.lua): its offset grows by what each x lost.
        local offset = type(p.mazocore) == "table" and tonumber(p.mazocore.offset) or nil
        local was = E.world
        E.world = offset and { p, offset } or nil
        if was and offset and was[1] == p and offset > was[2] then E.emit("world_moved", offset - was[2]) end
        run_timers()
        local wave = tonumber(p.currentWave)
        if wave and E.lastWave and wave > E.lastWave then
          E.lastWave = wave
          E.emit("wave_start", wave)
        elseif wave then
          E.lastWave = wave
        end
      end
    end
  end
end
