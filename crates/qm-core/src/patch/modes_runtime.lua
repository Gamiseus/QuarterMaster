-- QuarterMaster: game modes of a mod's own (QM.Mode, feature game_modes)
-- A mode has a card on the main menu, a page, a save of its own, battles started from a table on
-- the Campaign's machinery, and gets each battle's result back.
--   QM.Mode.define("<mod>:<key>", keys)   [[game_modes]] in qm.toml, or this; the two are merged,
--                              key by key, Lua's over qm.toml's; false takes Lua's back
--     name, text, about, image, card = "main" | "mods" | "campaign" | "classic" | "mazocore" |
--     "trench" (in place of the game's), length, days, settings = true | "<submenu>"
--     battle = { keys } | function(run) return { keys } end      what START begins
--     place(battle)            the field is laid: the mod's own soldiers and things
--     finished(result, run)    a battle ended; opened(run) the player came in; both may say what
--                              comes next: "menu", { battle = {...} }, { page = "<name>" }, or nil
--     new_run(kept)            a new run began; kept is what QM.Save held for the mod before
--     draw(page, run), key(key, page)    the mode's page, with QM.UI's helpers
--   QM.Mode.remove(id), list(), cards()
--   QM.Mode.open(id), leave(), restart(), save(), page(name), word(text)
--   QM.Mode.start(battle), resume(), give_up(), finish("won" | "lost" | "left" | "ended"[, data])
--   QM.Mode.battle(), run([changes]), soldier(keys)
-- battle: map, seed, step, length, height, conditions, enemies, counter_attacks, far_edge, retreat,
--   squad_lost, squad = "game" | "none" | { "medic", { class, name, weapon, x, y }, <a soldier> },
--   experience, data
-- result: { outcome, why, battle, lived, down, died, time, kills, data }
-- From open to leave `player` is the mode's profile, marked by player.qmMode = { id, run, battle,
-- last, word }, so QM.Save keeps the mode's progress and the game's saves are not touched. It is
-- the file saveMode_<mod>.<key>.lua, written by the game's own ProfileStore (modes.rs lets it).
-- What follows a battle is done between two frames (E.tick), so a battle can follow a battle.
do
  local M = _G.QM.Mode
  if not M.define then
    M.PAGE = 88
    local defs, order = {}, {}          -- id -> { id, mod, key, toml, lua }, in the order they came
    local home                          -- the menu's profile while a mode is open
    local pending                       -- a battle that ended this frame
    local visiting = false              -- a page of the game's or a mod's, to come back from
    local view = { name = "main" }      -- the mode's page on the screen, and a question on it
    local words = {}                    -- id -> the card's word, read from the save once
    local BUSY = "BATTLE IN PROGRESS"
    local granting = false              -- experience a soldier is made with, not fought for
    local E = _G.QM.Events

    local function G(name) return rawget(_G, name) end
    local function warn(msg, mod)
      if _G.QM.Log then _G.QM.Log.warn("Mode", msg, nil, mod) else print("[QM][Mode] " .. msg) end
    end
    local function state(p)
      p = p or G("player")
      return type(p) == "table" and type(p.qmMode) == "table" and p.qmMode or nil
    end
    local function clone(v)
      if type(v) ~= "table" then return v end
      local out = {}
      for k, x in pairs(v) do out[k] = clone(x) end
      return out
    end

    -- ---- definitions ------------------------------------------------------------------------
    local KEYS = { name = "string", text = "string", about = "string", image = "any", image_file = "string",
      card = "string", length = "number", days = "number", settings = "any", battle = "any", place = "function",
      finished = "function", opened = "function", new_run = "function", draw = "function", key = "function" }
    local BATTLE = { map = "string", seed = "number", step = "number", length = "number", height = "number",
      conditions = "any", enemies = "boolean", counter_attacks = "boolean", far_edge = "boolean", retreat = "boolean",
      squad_lost = "boolean", squad = "any", experience = "boolean", data = "table" }
    local CARDS = { main = true, mods = true, campaign = true, classic = true, mazocore = true, trench = true }
    local OUTCOMES = { won = true, lost = true, left = true, ended = true }

    --- What is wrong with a table's keys, or nil.
    local function wrong_key(t, known)
      for k, v in pairs(t) do
        local want = known[k]
        if not want then
          local names = {}
          for n in pairs(known) do if n ~= "image_file" then names[#names + 1] = n end end
          table.sort(names)
          return "there is no key " .. tostring(k) .. " (" .. table.concat(names, ", ") .. ")"
        elseif want ~= "any" and type(v) ~= want then
          return tostring(k) .. " is a " .. want .. ", not a " .. type(v)
        end
      end
    end

    --- A mode's key: Lua's before qm.toml's.
    local function key_of(def, name)
      local v = def.lua[name]
      if v == nil then v = def.toml[name] end
      return v
    end
    M.key_of = function(id, name) return defs[id] and key_of(defs[id], name) end

    local install
    local function put(id, keys, where)
      -- Without its hooks (modes.rs) the game's save store stops the game at a mode's file.
      local C = _G.QM.Camera
      if not (C and C._feature and C._feature("game_modes")) then
        warn(tostring(id) .. ": QM.Mode needs \"game_modes\" in the mod's qm_features")
        return false
      end
      local mod, key = tostring(id):match("^([a-z0-9_%-]+):([a-z0-9_%-]+)$")
      if not mod then
        warn("a mode's id is \"<mod id>:<key>\" in lowercase letters, digits, _ and -, not " .. tostring(id))
        return false
      end
      -- false takes a key of Lua's back; qm.toml's stands again.
      local given = {}
      for k, v in pairs(type(keys) == "table" and keys or {}) do if v ~= false or not KEYS[k] then given[k] = v end end
      local bad = type(keys) ~= "table" and "a table of keys expected" or wrong_key(given, KEYS)
      if not bad and given.card ~= nil and not CARDS[given.card] then
        bad = "card is main, mods, campaign, classic, mazocore or trench, not " .. tostring(keys.card)
      end
      if not bad and type(given.battle) == "table" then
        bad = wrong_key(given.battle, BATTLE)
        if bad then bad = "battle: " .. bad end
      end
      if bad then warn(id .. ": " .. bad, mod) return false end
      local def = defs[id]
      if not def then
        def = { id = id, mod = mod, key = key, toml = {}, lua = {} }
        defs[id] = def
        order[#order + 1] = id
      end
      if where == "toml" then def.toml = keys else for k in pairs(keys) do def.lua[k] = given[k] end end
      def.image, def.failed = nil, nil
      M.dealt, M.listed = nil, nil
      install()
      return true
    end
    function M.define(id, keys) return put(id, keys, "lua") end
    --- qm.toml's [[game_modes]] (through QM.Data).
    function M.load(mod_id, list)
      for _, t in ipairs(type(list) == "table" and list or {}) do
        local keys = {}
        for k, v in pairs(t) do if k ~= "id" then keys[k] = v end end
        put(tostring(mod_id) .. ":" .. tostring(t.id), keys, "toml")
      end
    end
    function M.remove(id)
      if not defs[id] then return false end
      if state() and state().id == id and not M.leave() then return false end
      defs[id], M.dealt, M.listed = nil, nil, nil
      for i = #order, 1, -1 do if order[i] == id then table.remove(order, i) end end
      return true
    end
    function M.list()
      local out = {}
      for i, id in ipairs(order) do out[i] = id end
      return out
    end
    local function current()
      local st = state()
      return st and defs[st.id], st
    end
    --- A function of the mode's, run so that its failing never stops the game.
    local function call(def, name, ...)
      local fn = key_of(def, name)
      if type(fn) ~= "function" then return nil end
      local ok, r = pcall(fn, ...)
      if ok then return r end
      warn(def.id .. "'s " .. name .. " failed: " .. tostring(r), def.mod)
    end
    local function title(def) return tostring(key_of(def, "name") or def.key) end
    local function image(def)
      if def.image == nil then
        local v = key_of(def, "image")
        if type(v) == "string" then v = G(v) end
        local file = key_of(def, "image_file")
        if v == nil and file and _G.QM.Data then v = _G.QM.Data.image(file) end
        def.image = v or false
      end
      return def.image or nil
    end

    -- ---- the save ---------------------------------------------------------------------------
    local function file_of(def) return "saveMode_" .. def.mod .. "." .. def.key .. ".lua" end
    M.file = function(id) return defs[id] and file_of(defs[id]) end
    --- ProfileStore asks these (modes.rs): whether a name is a mode's save, and where a profile goes.
    _G.__qm_mode_slot = function(name)
      return type(name) == "string" and name:match("^saveMode_[a-z0-9_%-]+%.[a-z0-9_%-]+%.lua$") ~= nil or nil
    end
    _G.__qm_mode_slot_of = function(profile, slot)
      local st = state(profile)
      if not st then return slot end
      local mod, key = tostring(st.id):match("^([^:]+):(.+)$")
      return "saveMode_" .. tostring(mod) .. "." .. tostring(key) .. ".lua"
    end
    --- The menu's profile, which owns the game's settings while a mode is played.
    _G.__qm_mode_home = function(p) return state(p) and home or p end

    local function settings(to, from)
      local S = package.loaded["includes/gameSettings"]
      if S and S.apply and to and from then S.apply(to, from) end
    end
    --- QM's other parts take up a profile that comes into play, read from its file or not.
    local function in_play(p, file)
      if E then E.loading(file, p) end
    end

    -- What the map of a battle is made of, and what is on it.
    local FIELD = { "bgPatch", "forest", "buildings", "deco", "leaves", "rocks", "particles", "topParticles", "road",
      "placeables", "lootables", "mineField", "groundType", "losBlockers", "waterCircles", "mineCircles", "xmasLights",
      "neutrals", "deployedVehicles", "fire", "explosions", "planes", "delayedAction", "textCue", "uiCue", "iconCue",
      "bubbleCue", "publicMessages", "tipCue", "rainParticles", "clouds", "fluffBalls" }
    -- What the game puts back after a battle of its own (postMissionAdmin).
    local AFTER = { counterred = 0, starGiven = 0, deathMessage = 0, badKarma = 0, ui_squadLostFade = 0, alliedFlarex = -99,
      alliedFlarey = -99, supplyGuyVoiceLine = 0, highGroundX = -999, highGroundY = -999, loneGuy = 0, engagedTotal = 0,
      squadCountTotal = 1, movingTotal = 0, squadCountTotal2 = 1, fireTotal = 1, fireWon = 0, tacticWon = 0, tacticTotal = 1,
      bcBridge = 0, bridge = 0, manor = 0, noHurt = 0, flanking = 0, jagers = 0, sargeDeployed = 0, ui_gameStarted = 0,
      ui_mapReset = 1, ui_tries = 0, ui_sack = 0 }
    local function mine(s) return s.faction == "allied" and s.playerControlled == 1 end
    local function clear_field(p)
      for _, k in ipairs(FIELD) do p[k] = {} end
      for k, v in pairs(AFTER) do p[k] = v end
      for i = #p.deployedTroops, 1, -1 do
        if not mine(p.deployedTroops[i]) then table.remove(p.deployedTroops, i) end
      end
    end

    --- A profile of the mode's, new.
    local function fresh(def)
      local was, build = player, G("BuildConfig")
      local preset = build and build.preset
      player = {}
      if build then build.preset = nil end
      local ok, err = pcall(function()
        newProfile()
        updateProfile(player)
      end)
      if build then build.preset = preset end
      local p = player
      player = was
      if not ok then warn(def.id .. ": a new profile could not be made: " .. tostring(err), def.mod) return nil end
      p.gameState, p.gameType, p.mnb2SubGame, p.bloop, p.brutalityWarn = 1, 0, 0, 0, 1
      -- Ashore: none of the landing's boats, cards and choices.
      p.landed, p.beaching, p.beachFade, p.boatSpeed, p.keyboardBypass, p.bgx = 1, 0, -10, 0, 0, 0
      p.shuffleMaps, p.hardcoreDDay, p.learning = 0, 0, 0
      clear_field(p)
      p.qmMode = { id = def.id, run = { battle = 1, day = 1 } }
      return p
    end

    --- Writes the mode's profile now. A battle being played is written as the game writes its own.
    function M.save()
      local def, st = current()
      if not def then return false end
      words[def.id] = st.battle and BUSY or st.word or false
      return ProfileStore.save(file_of(def), player) and true or false
    end

    -- ---- in and out ---------------------------------------------------------------------------
    local function menu_ready(page)
      menuPage, buttons, pause, changeName, mouseOverText, contextualText = page, {}, 0, 0, "", ""
      mousePrompt, mousePromptLock, playerSkillNbr, specDisplay, skillDisplay, abilityDisplay = 0, 0, 0, 0, 0, 0
      keyBoardShow, quitConfirm, selecting = 0, 0, false
      logoFadeLoaded, bgFade, uiFade, dateFade = 1, 101, 255, 120
    end
    --- The mode's page, by a name of the mod's ("main" unless given), or a page of QM.Menu's.
    function M.page(name)
      if not state() or player.gameState == 0 then return false end
      visiting, view = false, { name = name or "main" }
      local Menu = _G.QM.Menu
      local number = type(name) == "string" and Menu and Menu.pageLookup and Menu.pageLookup[name]
      if number then visiting = true menu_ready(number) else menu_ready(M.PAGE) end
      return true
    end
    --- What a mod's function said comes next. Nothing: the mode's page, or what the function opened itself (a scene).
    local function go(def, what)
      if what == "menu" then return M.leave() end
      if type(what) == "table" and what.battle then
        if M.start(what.battle) then return end
        return M.page()
      end
      if type(what) == "table" then what = what.page end
      if type(what) == "string" then M.page(what) end
    end

    function M.open(id)
      local def = defs[id]
      if not def then warn("there is no mode " .. tostring(id)) return false end
      install()
      local st = state()
      if st and st.id == id then return M.page() end
      if player.gameState == 0 then warn(id .. ": a battle is being played", def.mod) return false end
      if st and not M.leave() then return false end
      if player.gameType ~= 0 or player.mazocore then
        warn(id .. ": a mode opens from the main menu", def.mod)
        return false
      end
      local p = ProfileStore.load(file_of(def)) or fresh(def)
      if not p then return false end
      home, player = player, p
      p.gameState = 1
      p.qmMode = type(p.qmMode) == "table" and p.qmMode or { run = { battle = 1, day = 1 } }
      p.qmMode.id = id
      settings(p, home)
      in_play(p, file_of(def))
      view = { name = "main" }
      menu_ready(M.PAGE)
      if E then E.emit("mode_opened", id) end
      go(def, call(def, "opened", M.run()))
      return true
    end
    --- Saves, and back to the main menu with the player's own profile.
    function M.leave()
      local st = state()
      if not st then return false end
      if player.gameState == 0 then warn(st.id .. ": a battle is being played; QM.Mode.finish ends it") return false end
      if defs[st.id] and not M.save() then
        view.note = "The game could not be saved. Try again."
        if menuPage == 1 then M.page() end
        return false
      end
      local mode = player
      player = home or ProfileStore.load("saveMNB3.lua") or mode
      if player == mode then return false end
      home, visiting = nil, false
      settings(player, mode)
      in_play(player, "saveMNB3.lua")
      player.gameState = 1
      menu_ready(1)
      if E then E.emit("mode_closed", st.id) end
      return true
    end
    --- A new run: a new profile. new_run gets what the mod had in QM.Save.
    function M.restart()
      local def, st = current()
      if not def or player.gameState == 0 then return false end
      local kept = _G.QM.Save and _G.QM.Save.all(def.mod) or {}
      local p = fresh(def)
      if not p then return false end
      settings(p, player)
      player = p
      in_play(p, file_of(def))
      call(def, "new_run", kept)
      M.save()
      return M.page()
    end

    --- The run: { battle, day, length, days, over = "won" | "lost", last }. Given a table, it
    --- changes battle, day and over first.
    function M.run(change)
      local def, st = current()
      if not def then return nil end
      if type(change) == "table" then
        for _, k in ipairs({ "battle", "day" }) do st.run[k] = math.max(1, math.floor(tonumber(change[k]) or st.run[k])) end
        if change.over ~= nil then st.run.over = (change.over == "won" or change.over == "lost") and change.over or nil end
      end
      return { battle = st.run.battle, day = st.run.day, over = st.run.over, length = key_of(def, "length"),
        days = key_of(def, "days"), last = clone(st.last) }
    end
    --- A word for the mode's card, kept in its save; nil: none of the mod's.
    function M.word(text)
      local st = state()
      if not st then return false end
      st.word = text ~= nil and tostring(text) or nil
      words[st.id] = nil
      return true
    end
    --- What the battle being played (or left) was started with.
    function M.battle()
      local st = state()
      local b = st and clone(st.battle)
      if b then b.roster = nil end
      return b or nil
    end
    --- Whether this battle leaves out a thing of the game's: "enemies", "far_edge" ... (false in its table).
    local function off(name)
      local st = state()
      return st ~= nil and st.battle ~= nil and st.battle[name] == false
    end
    M.off = off
    _G.__qm_mode_off = off

    -- ---- a battle -----------------------------------------------------------------------------
    local function condition_number(id, mod)
      local C = _G.QM.Conditions
      if not C then return nil end
      return C.GAME_NUMBER[id] or C.number(id) or C.number(mod .. ":" .. tostring(id))
    end
    --- A battle's table with the mode's own keys under it, checked: it, or nil and why not.
    local function checked(def, t)
      local base = key_of(def, "battle")
      if type(base) ~= "table" then base = def.toml.battle end
      local b = {}
      for k, v in pairs(type(base) == "table" and base or {}) do b[k] = v end
      for k, v in pairs(t) do b[k] = v end
      local bad = wrong_key(b, BATTLE)
      if bad then return nil, bad end
      if b.map then
        local C, Mt = _G.QM.Campaign, _G.QM.Maps
        if not (C.BUILDERS[b.map] or Mt.find(b.map, def.mod)) then
          return nil, "there is no map type or map builder " .. b.map
        end
        if b.height and C.BUILDERS[b.map] then return nil, "height is for a map type; the game's " .. b.map .. " is 720 high" end
      elseif b.height then
        return nil, "height needs a map: a map type's"
      end
      if b.length and (b.length < 2000 or b.length > 60000) then return nil, "length is from 2000 to 60000" end
      if b.height and (b.height < 720 or b.height > 4320) then return nil, "height is from 720 to 4320" end
      if b.step and (b.step < 2 or b.step > 333) then return nil, "step is from 2 to 333, a battle of the Campaign's" end
      if b.conditions ~= nil and b.conditions ~= "draw" then
        if type(b.conditions) ~= "table" then
          return nil, "conditions is a list, or \"draw\" for the game's draw"
        end
        for _, id in ipairs(b.conditions) do
          if not condition_number(id, def.mod) then return nil, "there is no condition " .. tostring(id) end
        end
      end
      local squad = b.squad
      if squad ~= nil and squad ~= "game" and squad ~= "none" and type(squad) ~= "table" then
        return nil, "squad is \"game\", \"none\" or a list of soldiers"
      end
      if b.data ~= nil and _G.QM.Save then
        local ok, copy = pcall(_G.QM.Save.plain, def.mod, b.data, "data")
        if not ok then return nil, tostring(copy) end
        b.data = copy
      end
      return b
    end

    --- The place in the game's Campaign that battle n of a run stands for: spread over it by the
    --- mode's length, one for one without.
    local function step_of(def, n)
      local L = key_of(def, "length")
      if not L or L < 2 then return math.min(332, n + 1) end
      return math.max(2, math.min(333, 1 + math.floor((n - 1) * 332 / (L - 1) + .5)))
    end

    --- A soldier of the player's, on the field at x, y: class, name, weapon, xp. A soldier's own
    --- table (one of a result's) comes back as he was.
    function M.soldier(k)
      local p = G("player")
      k = type(k) == "string" and { class = k } or k or {}
      local A = _G.QM.Abilities
      local s
      if k.health and type(k.weapon) == "table" then
        s = k
        for i = #p.deployedTroops, 1, -1 do if p.deployedTroops[i] == s then table.remove(p.deployedTroops, i) end end
        p.deployedTroops[#p.deployedTroops + 1] = s
      else
        s = A and A.make_soldier(nil, k.class, k.x or 300, k.y or 360)
        if not s then return nil end
        if k.name then s.name = tostring(k.name) end
        if type(k.weapon) == "string" then weaponCreator(s.weapon, k.weapon) end
        s.perks = { randNbr(21) }
        assignNextPerk(s)
        if tonumber(k.xp) then
          granting = true
          pcall(giveXp, s, tonumber(k.xp))
          granting = false
        end
      end
      s.playerControlled, s.npc, s.dead = 1, 0, 0
      if tonumber(s.health) <= 0 then s.health = s.maxHealth end
      if k ~= s then s.targetx, s.targety = s.x, s.y end
      return s
    end

    local function set_squad(p, squad)
      if squad == nil or squad == "game" then
        local n = 0
        for _, s in ipairs(p.deployedTroops) do if mine(s) then n = n + 1 end end
        for _ = n + 1, 6 do
          local s = {}
          p.deployedTroops[#p.deployedTroops + 1] = s
          createAlliedSoldier(s)
          s.perks = { randNbr(21) }
          assignNextPerk(s)
        end
        return
      end
      p.deployedTroops = {}
      if type(squad) == "table" then for _, k in ipairs(squad) do M.soldier(k) end end
    end

    --- Where the squad stands as the battle starts, once the game has lined it up: a list's own
    --- places, and more than nine in ranks (the game puts each 50 lower, off the map).
    local function line_up(p, squad)
      local n = 0
      for _, s in ipairs(p.deployedTroops) do
        if mine(s) then
          n = n + 1
          local k = type(squad) == "table" and squad[n] or nil
          if type(k) == "table" and not k.health and (k.x or k.y) then
            s.x, s.y = tonumber(k.x) or s.x, tonumber(k.y) or s.y
          elseif n > 9 then
            s.x, s.y = 300 - math.floor((n - 1) / 9) * 60, 250 + (n - 1) % 9 * 50
          end
          -- The game's retreat line is at 300: one who starts behind it has not run.
          if not off("retreat") then s.x = math.max(300, s.x) end
          s.targetx, s.targety = s.x, s.y
        end
      end
    end

    --- Starts a battle of the open mode. battle: its keys over the mode's own; nil: what the mode's
    --- START begins. False, and nothing changed, when a key is wrong or a battle is being played.
    function M.start(battle)
      local def, st = current()
      if not def then warn("start: open a mode first (QM.Mode.open)") return false end
      if player.gameState == 0 then warn(def.id .. ": a battle is being played; QM.Mode.finish ends it", def.mod) return false end
      if battle == nil then
        local own = key_of(def, "battle")
        battle = type(own) == "function" and call(def, "battle", M.run()) or {}
      end
      if type(battle) ~= "table" then warn(def.id .. ": start takes a battle's table", def.mod) return false end
      local b, why = checked(def, battle)
      if not b then warn(def.id .. ": the battle was not started: " .. why, def.mod) return false end
      local p, squad = player, b.squad
      b.squad = type(squad) == "table" and "list" or squad
      b.step = math.floor(b.step or step_of(def, st.run.battle))
      b.number = st.run.battle
      clear_field(p)
      p.gainz, p.dayz, p.gainStart = b.step, b.step, b.step
      st.battle, st.last, st.run.over = b, nil, nil
      bcReset()
      p.bc = {}
      if b.conditions == "draw" then
        setNewBc()
      else
        local list = b.conditions or {}
        for i = 1, math.max(3, #list) do p.bc[i] = { id = list[i] and condition_number(list[i], def.mod) or 0 } end
        if #list > 3 then _G.QM.Conditions.use() end
      end
      p.endLine = b.length or 12600
      set_squad(p, squad)
      menu_ready(0)
      menu_goButton()
      line_up(p, squad)
      -- The game spreads its enemy over a map of its own length, whatever this one's is.
      for _, s in ipairs(p.deployedTroops) do
        if s.faction == "axis" and s.x > p.endLine then
          s.x = math.floor(p.endLine / 4) + randNbr(math.floor(p.endLine * 3 / 4))
          s.targetx = s.x
        end
      end
      call(def, "place", M.battle())
      b.roster = {}
      for _, s in ipairs(p.deployedTroops) do
        if mine(s) then b.roster[#b.roster + 1] = { id = s.id, name = s.name } end
      end
      visiting = false
      M.save()
      return true
    end
    --- The battle that was left, gone on with.
    function M.resume()
      local def, st = current()
      if not def or not st.battle or player.gameState == 0 then return false end
      settings(player, home)
      visiting = false
      menu_ready(0)
      menu_goButton()
      return true
    end

    -- ---- the end of one -------------------------------------------------------------------------
    local function result_of(p, st, outcome, why, data)
      local r = { outcome = outcome, why = why, battle = M.battle(), lived = {}, down = {}, died = {}, data = data,
        time = tonumber(p.missionTime) or 0, kills = (tonumber(p.kills) or 0) - (tonumber(p.killStart) or 0) }
      local seen = {}
      for _, s in ipairs(p.deployedTroops) do
        if mine(s) then
          seen[s.id or s] = true
          local to = (s.dead == 1 or s.health <= 0) and r.died or s.health <= 10 and r.down or r.lived
          to[#to + 1] = s
        end
      end
      -- One whose body is gone from the field: his name is left.
      for _, was in ipairs(st.battle.roster or {}) do
        if not seen[was.id] then r.died[#r.died + 1] = { id = was.id, name = was.name } end
      end
      return r
    end
    local function names(list)
      local out = {}
      for i, s in ipairs(list) do out[i] = tostring(s.name or "?") end
      return out
    end

    --- The commander's experience for a battle won, as the Campaign counts it.
    local function commander(p, r)
      local men = #r.lived
      local xp = 2000 + (r.time < 1200 and 1000 or 0) + r.kills * 30 + men * (men >= 6 and 400 or 200)
      if type(G("__qm_objective_xp")) == "function" then xp = __qm_objective_xp(xp) end
      p.experience = p.experience + xp
      if p.experience > nextLevel(p.rank) and p.rank < 13 then
        p.rank, p.skillCredit, p.ui_promoted = p.rank + 1, p.skillCredit + 1, 1
      end
    end

    --- After the frame a battle ended in: the result to the mod, and what comes next.
    local function conclude(r)
      local def, st = current()
      if not def then return end
      local p, run = player, st.run
      for _, s in ipairs(p.deployedTroops) do if mine(s) and s.health > 0 then pcall(soldierBcReset, s) end end
      clear_field(p)
      st.battle = nil
      run.day = run.day + 1
      if r.outcome == "won" then run.battle = run.battle + 1 end
      local L, D = key_of(def, "length"), key_of(def, "days")
      if L and run.battle > L then run.over, run.battle = "won", L
      elseif D and run.day > D then run.over = "lost" end
      st.last = { outcome = r.outcome, why = r.why, lived = names(r.lived), down = names(r.down), died = names(r.died),
        time = r.time, kills = r.kills }
      local Debrief = _G.QM.Debrief
      if Debrief and #Debrief.handlers > 0 then
        st.last.lines = Debrief.lines({ won = r.outcome == "won", how = r.why, screen = "mode", mode = def.id })
      end
      if E then E.emit("mode_result", r) end
      -- The game's own ends have played their tune by now.
      if r.why == "mod" or r.why == "given_up" then
        love.audio.stop()
        local tune = r.outcome == "won" and G("mudAndBloodVictory") or r.outcome == "lost" and G("squadLost")
        if tune and p.option_music == 1 then tune:clone():play() end
      end
      visiting, view = false, { name = "main" }
      menu_ready(M.PAGE)
      go(def, call(def, "finished", r, M.run()))
      -- A battle that follows and the way to the menu have saved already.
      if state() and player.gameState ~= 0 then M.save() end
    end

    local function over(outcome, why, data)
      local _, st = current()
      if pending or not st or not st.battle then return false end
      local r = result_of(player, st, outcome, why, data)
      if outcome == "won" and not off("experience") then commander(player, r) end
      pending = r
      return true
    end
    --- Ends the battle being played: "won", "lost", "left" or "ended" (neither). data goes to the
    --- result as it is.
    function M.finish(outcome, data)
      local def, st = current()
      if not OUTCOMES[outcome or ""] then warn("finish takes \"won\", \"lost\", \"left\" or \"ended\", not " .. tostring(outcome)) return false end
      if not def or not st.battle or player.gameState ~= 0 then warn("finish: no battle of a mode is being played") return false end
      return over(outcome, "mod", data)
    end
    --- Ends the battle that was left, from the mode's page.
    function M.give_up()
      local _, st = current()
      if not st or not st.battle or player.gameState == 0 or not over("left", "given_up") then return false end
      local r = pending
      pending = nil
      conclude(r)
      return true
    end

    -- ---- the card ---------------------------------------------------------------------------------
    --- The word on a mode's card: a battle that was left, else the mod's own, else nil.
    local function word_of(def)
      if words[def.id] == nil then
        local st = state()
        local p = st and st.id == def.id and player or nil
        if not p and ProfileStore.exists(file_of(def)) then p = ProfileStore.load(file_of(def)) end
        st = p and state(p)
        words[def.id] = st and (st.battle and BUSY or st.word) or false
      end
      return words[def.id] or nil
    end
    --- Every mode, for a mod that draws a main menu of its own.
    function M.cards()
      local out = {}
      for _, id in ipairs(order) do
        local def = defs[id]
        out[#out + 1] = { id = id, name = title(def), text = key_of(def, "text"), image = image(def), word = word_of(def),
          open = function() return M.open(id) end }
      end
      return out
    end

    local GAME = { campaign = "menu_campaign", classic = "menu_classic", mazocore = "menu_mazocore", trench = "menu_trench" }
    local MOST = 6
    local cards, game_cards            -- mainMenu's list, and the four the game has in it
    _G.__qm_mode_cards = function(list) cards = list end
    --- The game's cards that a mode stands in for: they are on the Mods page.
    local replaced = {}

    local function deal()
      if not cards or type(G("MainMenu")) ~= "table" or not cards[1] or not cards[1].image then return end
      -- A mod's own main menu keeps its places; the modes are on its Mods page.
      local Ui = _G.QM.UI
      if Ui.drawn_by("main") and not Ui._game_drew("main") then return end
      local UI = package.loaded["includes/trenchUI"]
      if not game_cards then
        game_cards = {}
        for i, c in ipairs(cards) do game_cards[i] = c end
      end
      M.dealt, M.listed, replaced = true, nil, {}
      local stand, beside, out = {}, {}, {}
      for _, id in ipairs(order) do
        local where = key_of(defs[id], "card") or "main"
        if GAME[where] then
          if stand[GAME[where]] then beside[#beside + 1] = stand[GAME[where]] end
          stand[GAME[where]] = id
        elseif where == "main" then
          beside[#beside + 1] = id
        end
      end
      local function card(id)
        local def = defs[id]
        def.card_id = "menu_qmmode_" .. id:gsub("[^%w]", "_")
        _G[def.card_id .. "Button"] = function() return M.open(id) end
        return { id = def.card_id, title = title(def):upper(), sub = tostring(key_of(def, "text") or ""),
          image = image(def) or game_cards[1].image, fx = .5, fy = .5, zoom = 1, glow = 0, qmMode = id }
      end
      for _, c in ipairs(game_cards) do
        if stand[c.id] then
          replaced[#replaced + 1] = c
          out[#out + 1] = card(stand[c.id])
        else
          out[#out + 1] = c
        end
      end
      for _, id in ipairs(beside) do if #out < MOST then out[#out + 1] = card(id) end end
      local n = #out
      local gap = n > 4 and 14 or 20
      local w = math.floor((1204 - gap * (n - 1)) / n)
      for i = #cards, 1, -1 do cards[i] = nil end
      for i, c in ipairs(out) do
        c.x, c.y, c.w, c.h = 38 + (i - 1) * (w + gap), 244, w, 318
        c.qmSize, c.qmSub = nil, n > 4 and 14 or nil
        if UI and (n > 4 or c.qmMode) then
          c.qmSize = 38
          while c.qmSize > 16 and UI.font(c.qmSize):getWidth(c.title) > w - 58 do c.qmSize = c.qmSize - 1 end
          -- Two lines have room under it.
          c.qmSub = c.qmSub or 16
          while c.qmSub > 10 and #select(2, UI.font(c.qmSub, true):getWrap(c.sub or "", w - 24)) > 2 do c.qmSub = c.qmSub - 1 end
        end
        cards[i] = c
      end
    end
    --- mainMenu's card, drawn: the mode's word over its picture.
    _G.__qm_mode_word = function(c)
      local def = c.qmMode and defs[c.qmMode]
      local word = def and word_of(def)
      if not word then return end
      local UI = require("includes/trenchUI")
      local size = 16
      while size > 11 and UI.font(size):getWidth(word) > c.w - 56 do size = size - 1 end
      UI.rect(c.x + 13, c.y + 13, math.min(c.w - 26, UI.font(size):getWidth(word) + 26), 30, { 100, 21, 21 }, 244)
      UI.text(word, c.x + 26, c.y + 18 + (16 - size) / 2, c.w - 40, UI.font(size), { 249, 248, 242 })
    end
    --- The Operations tab of the Mods page: every mode, and the game's cards that one stands in for.
    function M.operations()
      local out = {}
      for _, id in ipairs(order) do
        local def = defs[id]
        out[#out + 1] = setmetatable({ id = id, modId = def.mod, title = title(def), description = key_of(def, "text"),
          iconImage = image(def), onClick = function() M.open(id) end },
          { __index = function(_, k) if k == "subtitle" then return word_of(def) or key_of(def, "text") end end })
      end
      for _, c in ipairs(replaced) do
        out[#out + 1] = { id = c.id, title = c.title, subtitle = c.sub, iconImage = c.image,
          onClick = function() menuPage = 1 return _G[c.id .. "Button"]() end }
      end
      return out
    end
    --- ... in QM.Menu's list, where a mod that draws the Mods page finds them too.
    local function list_operations()
      M.listed = true
      local Menu = _G.QM.Menu
      if not Menu then return end
      for i = #Menu.menuButtons, 1, -1 do if Menu.menuButtons[i].qmMode then table.remove(Menu.menuButtons, i) end end
      for i, c in ipairs(M.operations()) do
        c.qmMode, c.priority = true, 60 - i / 100
        Menu.registerMenuButton(c)
      end
    end

    -- ---- the mode's page ----------------------------------------------------------------------------
    local function clock(s) return string.format("%d:%02d", math.floor(s / 60), math.floor(s) % 60) end
    local RESULT = { won = "BATTLE WON", lost = "BATTLE LOST", left = "THE SQUAD LEFT THE FIELD", ended = "THE BATTLE IS OVER" }
    local function default_page(def, st)
      local U, run, last = _G.QM.UI, st.run, st.last
      local L, D = key_of(def, "length"), key_of(def, "days")
      local note
      if L then note = "BATTLE " .. run.battle .. " OF " .. L else note = "BATTLE " .. run.battle end
      if D then note = note .. "     DAY " .. math.min(run.day, D) .. " OF " .. D end
      U.frame(title(def):upper(), { run = M.leave }, note)
      -- What the mode is, on the left.
      U.panel(40, 100, 580, 540)
      local y = 118
      local img = image(def)
      if img then
        U.picture(img, 54, 114, 552, 290)
        y = 422
      end
      U.paragraph(key_of(def, "about") or key_of(def, "text") or "", 60, y, 540, 18)
      -- Where the run stands, on the right.
      U.panel(640, 100, 600, 540)
      y = 118
      if run.over then
        U.text(run.over == "won" and "THE RUN IS WON" or "THE RUN IS LOST", 660, y, 560, 32, U.colors.link)
        y = y + 48
      end
      if st.battle then
        U.text(BUSY, 660, y, 560, 28, U.colors.link)
        y = U.paragraph("The battle you left waits as it was.", 660, y + 40, 560, 18) + 12
      elseif last then
        U.text(RESULT[last.outcome] or RESULT.ended, 660, y, 560, 28)
        y = y + 44
        U.row("Time", clock(last.time), 660, y, 560)
        U.row("Enemies killed", last.kills, 660, y + 30, 560)
        y = y + 60
        for _, part in ipairs({ { "Fit", last.lived }, { "Wounded", last.down }, { "Killed", last.died } }) do
          U.row(part[1], #part[2] > 6 and #part[2] or #part[2] > 0 and table.concat(part[2], ", ") or "none", 660, y, 560)
          y = y + 30
        end
        for i, line in ipairs(last.lines or {}) do
          if i <= 3 then y = U.paragraph(line, 660, y + 4, 560, 18, U.colors.label) end
        end
      elseif L then
        U.row("Battles to win", L, 660, y, 560)
        if D then U.row("Days for them", D, 660, y + 30, 560) end
      end
      y = 392
      if view.note then U.text(view.note, 660, y - 26, 560, 18, U.colors.bad) end
      if st.battle then
        U.button("GO ON WITH THE BATTLE", 660, y, 560, 54, { run = M.resume, state = "main" })
        U.button("GIVE THE BATTLE UP", 660, y + 66, 560, 44, { run = function() view.ask = "give_up" end, state = "danger" })
      elseif run.over then
        U.button("NEW RUN", 660, y, 560, 54, { run = M.restart, state = "main" })
      else
        U.button(run.battle == 1 and run.day == 1 and "START" or last and last.outcome ~= "won" and "TRY AGAIN" or "NEXT BATTLE", 660, y, 560, 54,
          { run = function() if not M.start() then view.note = "The battle could not be started. The log says why." end end, state = "main" })
        if run.day > 1 then U.button("START OVER", 660, y + 66, 560, 44, { run = function() view.ask = "restart" end }) end
      end
      -- The game's pages that serve a mode as they are.
      local list = {}
      local function visit(label, open) list[#list + 1] = { label, function() visiting = true open() end } end
      local men = 0
      for _, s in ipairs(player.deployedTroops) do if mine(s) then men = men + 1 end end
      if men >= 6 then visit("SQUAD", menu_squadButton) end
      local pick = G("availableSkillSlot") and availableSkillSlot()
      if pick and package.loaded["includes/campaignBriefing"] then
        visit("NEW ABILITY", function() package.loaded["includes/campaignBriefing"].choose(pick) end)
      end
      local Menu, Page = _G.QM.Menu, _G.QM.Page
      local want = key_of(def, "settings")
      if want and Menu and Page and Menu.optionsByMod[def.mod] then
        visit("SETTINGS", function()
          Page.open("settings")
          for i, id in ipairs(Menu.modList) do if id == def.mod then Menu.activeModIndex = i end end
          if type(want) == "string" then Menu.openSubmenuPage(def.mod, want) end
        end)
      end
      local w = #list > 0 and (560 - 12 * (#list - 1)) / #list
      for i, b in ipairs(list) do U.button(b[1], 660 + (i - 1) * (w + 12), 584, w, 44, { run = b[2] }) end
    end
    local ASK = {
      give_up = { "GIVE THE BATTLE UP?", "The squad leaves the field. The battle can't be gone on with after that.", function() M.give_up() end },
      restart = { "START OVER?", "The run begins again from its first battle, with a new squad.", function() M.restart() end },
    }
    local function draw_page()
      local def, st = current()
      if not def then return end
      if key_of(def, "draw") and not def.failed then
        local ok, err = pcall(key_of(def, "draw"), view.name, M.run())
        if ok then return end
        def.failed = true
        warn(def.id .. "'s draw failed, so QuarterMaster's page shows: " .. tostring(err), def.mod)
        _G.QM.UI.cover(0)
      end
      local ask = ASK[view.ask]
      if not ask then return default_page(def, st) end
      _G.QM.UI.behind(default_page, def, st)
      _G.QM.UI.ask(ask[1], ask[2], { "NO", { run = function() view.ask = nil end } }, { "YES", { run = function() view.ask = nil ask[3]() end } })
    end
    local function page_key(k)
      local def = current()
      if not def then return false end
      if call(def, "key", k, view.name) then return true end
      if k ~= "escape" then return false end
      if view.ask then view.ask = nil elseif view.name ~= "main" then M.page() else M.leave() end
      return true
    end

    -- ---- in the game's place -------------------------------------------------------------------------
    --- The pause menu's name for the mode and its way out (modes.rs).
    _G.__qm_mode_pause = function()
      local def = current()
      return def and title(def):upper() or "MODE", "SAVE & LEAVE THE BATTLE"
    end

    --- Before the frame: a battle that ended goes to its page, and QM.Events tells of it.
    local function before()
      if pending then
        if E and pending.outcome ~= "ended" then E.emit(pending.outcome == "won" and "battle_won" or "battle_lost", pending.why) end
        player.ui_squadLostFade, player.ui_gameStarted, player.gameState = 0, 0, 1
        menuPage = M.PAGE
        pending.told = true
      end
    end
    local function after()
      -- One ended by an event's handler this very frame waits for the next: QM.Events has yet to see it end.
      if pending and pending.told then
        local r = pending
        pending, r.told = nil, nil
        conclude(r)
      end
      if state() and player.gameState ~= 0 and menuPage == 1 then
        -- The game's pages go back to the main menu: a mode's go back to its own page.
        if visiting then M.page() else M.leave() end
      end
      if not M.dealt then deal() end
      if not M.listed then list_operations() end
    end

    local function wraps()
      if M.wrapped or type(G("postMissionAdmin")) ~= "function" or type(G("MainMenu")) ~= "table" then return end
      M.wrapped = true
      local wrap = G("__qm_wrap") or function(name, make) _G[name] = make(_G[name]) end
      _G.QM.Campaign.install()
      _G.QM.Maps.install()
      _G.QM.Waves.install()
      -- The far edge, the retreat and the lost squad end the game's battle here.
      wrap("postMissionAdmin", function(game) return function(...)
        if not state() then return game(...) end
        if player.ui_sack == 1 then over("left", "retreated")
        elseif player.ui_mapReset == 1 and not ((player.ui_squadLostFade or 0) > 0) then over("won", "advanced")
        else over("lost", "squad_lost") end
        player.ui_squadLostFade = 0
      end end)
      -- ... and the game then turns to its own page, for the rest of that frame.
      wrap("buttonUpdate", function(game) return function(...)
        game(...)
        if pending then menuPage = 0 end
      end end)
      wrap("pause_optionButton", function(game) return function(...)
        if not state() then return game(...) end
        player.gameState = 1
        if not M.save() then player.gameState = 0 return false end
        love.audio.stop()
        M.page()
        return true
      end end)
      wrap("checkRibCondition", function(game) return function(...)
        if state() then return end
        return game(...)
      end end)
      wrap("mobilityCheck", function(game) return function(...)
        if off("counter_attacks") then return end
        return game(...)
      end end)
      wrap("giveXp", function(game) return function(...)
        if off("experience") and not granting then return end
        return game(...)
      end end)
      -- The guns the game rolls for once a map is built, and those its builders put on it: a map
      -- type's are the mod's and stay.
      wrap("mapReset", function(game) return function(...)
        local before_map = #(player.deployedTroops or {})
        _G.QM.Campaign.built = nil
        local r = game(...)
        if off("enemies") then
          local own = _G.QM.Campaign.built or { before_map, 0 }
          for k, list in ipairs({ player.deployedTroops, player.deployedVehicles }) do
            for i = #list, own[k] + 1, -1 do if list[i].faction ~= "allied" then table.remove(list, i) end end
          end
        end
        return r
      end end)
      -- The top bar.
      wrap("sectorTell2", function(game) return function(...)
        local def = current()
        return def and title(def):upper() or game(...)
      end end)
      wrap("progressTell", function(game) return function(...)
        local def, st = current()
        if not def then return game(...) end
        return st.run.battle .. (key_of(def, "length") and "/" .. key_of(def, "length") or "")
      end end)
    end

    install = function()
      if not M.ticking and E then
        M.ticking = true
        local tick = E.tick
        E.tick = function(...)
          wraps()
          local ok, err = pcall(before)
          if not ok then warn("the end of a battle failed: " .. tostring(err)) end
          tick(...)
          ok, err = pcall(after)
          if not ok then warn("what follows a battle failed: " .. tostring(err)) end
        end
        _G.QM.UI._mode_page(draw_page, page_key)
      end
      wraps()
    end
  end
end
