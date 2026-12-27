-- QuarterMaster: the Campaign's maps (QM.Campaign)
-- Which of the game's map builders makes the battle at a Campaign step, whether it snows there,
-- and images shown while a map holds: [campaign] in qm.toml and in an Allied faction.
--   campaign = { snow = false, maps = { { where = { steps = { 1, 1 } }, builder = "ruined",
--     weight = 1, snow = false, sprites = { name = image | { image = img, scale = 2 } } } } }
--   QM.Campaign.load(mod_id, t)   qm.toml's [campaign] (through QM.Data); QM.Campaign.add(owner,
--                                 t, first) for a faction's (first: ahead of the mods')
--   QM.Campaign.BUILDERS          name -> { the game's function, the step its maps start at }
--   QM.Campaign.builder()         the builder (or map type id) of the battle now, or nil (the game chose)
--   QM.Campaign.beach()           whether the battle now starts with the landing at Omaha
--   QM.Campaign.length(), days()  the step that wins the war and the day it is lost on
--                                 ([campaign] length and days; 333 and 333 in the game)
--   QM.Campaign.setLength(mod_id, length[, days])  the same from Lua (a mod's option, say);
--                                 nil takes the mod's back. Needs "campaign_length".
--   QM.Campaign.vanillaStep([s])  the step of the game's Campaign that step s (the step now)
--                                 stands for; QM.Campaign.stepOf(v) the first step for v
-- With "campaign_length", the game's checks of the step against a number read
-- QM.Campaign.vanillaStep (__qm_vstep), so a Campaign of another length passes through every
-- sector and gates the game's weapons, vehicles, events, ribbons and snow at the same points.
-- The entries whose where block holds at the step are the map's candidates: one with "always"
-- there is taken (the last one, if several), else one is drawn by its weight (a sector's
-- weight, else weight, else 1). With Shuffle Maps on, the game shuffles every step after the
-- first, and a builder is left to it. Step 1 on another map than the beach starts as any other
-- battle (no landing): the game's checks for the beach ask QM.Campaign.beach (__qm_beach). A
-- field the game built before the entries loaded (a new profile's first) is built again as its
-- battle starts. A faction's [intro] date and unit open such a first battle in place of the
-- landing's card (QM.Campaign.opening, __qm_opening). Outside a Campaign nothing changes.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Campaign then
    local M = { sources = {}, installed = false }
    _G.QM.Campaign = M

    M.BUILDERS = {
      beach = { "createBeach", 1 }, swamp = { "createSwamp", 2 }, hedgerow = { "createHedgerow", 5 },
      town = { "createTown", 25 }, ruined = { "createRuined", 48 }, mortain = { "createMortain", 62 },
      rural_brest = { "createRuralBrest", 68 }, new_brest = { "createNewBrest", 85 },
      aachen = { "createAachen", 108 }, forest = { "createForest", 137 }, rhine = { "createRhine", 163 },
      ardenne = { "createArdenne", 185 }, roer = { "createRoer", 216 }, cologne = { "createCologne", 232 },
      heart_of_germany = { "createHeartOfGermany", 268 }, magdeburg = { "createMagdeburg", 300 },
    }

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Campaign", tostring(msg)) else print("[QM][Campaign] " .. tostring(msg)) end end

    local function random(n)
      if type(rawget(_G, "randNbr")) == "function" then return randNbr(n) end
      return math.random(1, n)
    end

    -- The Campaign: game type 0, not Mazocore (its profile has `mazocore`; it builds its terrain
    -- with the game's builders on a scratch profile, under __qm_in_mazocore).
    local function in_campaign(p)
      return type(p) == "table" and p.gameType == 0 and type(p.mazocore) ~= "table"
        and not rawget(_G, "__qm_in_mazocore")
    end

    local function campaign()
      return in_campaign(rawget(_G, "player"))
    end

    -- The battle of a mod's mode (modes_runtime.lua): its table says the map, and its step is
    -- always one of the game's war.
    local function mode_battle(p) return type(p.qmMode) == "table" and p.qmMode.battle or nil end
    local function war(p) return in_campaign(p) and p.qmMode == nil end

    function M.builder()
      local p = rawget(_G, "player")
      if not in_campaign(p) then return nil end
      return p.qmMap
    end

    function M.beach()
      local p = rawget(_G, "player")
      if type(p) ~= "table" or tonumber(p.gainz) ~= 1 then return false end
      local b = in_campaign(p) and p.qmMap or nil
      return b == nil or b == "beach"
    end
    _G.__qm_beach = M.beach

    -- The game's check for a Roer map (the river across the middle): the builder's, once chosen.
    -- A map type named as a builder (QM.Maps), by the entry's owner.
    local function map_type(e)
      local Mt = _G.QM.Maps
      if not (e and e.builder and Mt and Mt.find) or M.BUILDERS[e.builder] then return nil end
      return Mt.find(e.builder, e.owner)
    end

    function M.roer(game)
      local b = M.builder()
      if b then
        local Mt = _G.QM.Maps
        local d = Mt and Mt.types[b]
        if d then return d.start == "roer" end
        return b == "roer"
      end
      return game
    end
    _G.__qm_roer = M.roer

    -- Every entry, the faction's first, then the mods' in the order they loaded.
    local function entries()
      local out = {}
      for _, s in ipairs(M.sources) do
        for _, e in ipairs(s.maps) do out[#out + 1] = e end
      end
      return out
    end

    -- The entries that hold at a step, and the one whose builder makes the map.
    function M.pick(step)
      local W = _G.QM.Where
      local held, pool, total, always = {}, {}, 0, nil
      for _, e in ipairs(entries()) do
        local h = true
        if e.where ~= nil and W then h = W.check(e.where, step) end
        if h then
          held[#held + 1] = e
          -- A builder that is neither the game's nor a loaded map type: the entry holds without
          -- one (every map type is defined by the time a battle starts).
          if e.builder and not M.BUILDERS[e.builder] and not map_type(e) then
            warn(tostring(e.owner) .. ": there is no map builder or map type " .. tostring(e.builder) .. "; left out")
            e.builder = nil
          end
          if e.builder then
            if h == "always" then
              always = e
            else
              local w = type(h) == "number" and h or (tonumber(e.weight) or 1)
              if w > 0 then
                pool[#pool + 1] = { e = e, w = w }
                total = total + w
              end
            end
          end
        end
      end
      local pick = always
      if not pick and total > 0 then
        local r = (random(1000000) - 1) / 1000000 * total
        for _, c in ipairs(pool) do
          r = r - c.w
          if r < 0 then pick = c.e break end
        end
        pick = pick or pool[#pool].e
      end
      return pick, held
    end

    local function find(id)
      for _, e in ipairs(entries()) do
        if e.id == id then return e end
      end
    end

    -- The images of the map now: every entry that holds without a builder of its own, then the
    -- one whose builder made it.
    local function hold(ids)
      local I = _G.QM.Images
      if not I then return end
      I.release("maps")
      for _, id in ipairs(ids or {}) do
        local e = find(id)
        if e then I.hold_all("maps", I.LAYERS.maps, e.sprites) end
      end
    end

    -- The map of the battle at a step, chosen once: the game's start of a fresh field
    -- (menu_goButton) spawns both sides before it builds the map, and the beach's checks there
    -- go by the map chosen here. With Shuffle Maps on, every step after the first is the game's.
    function M.decide(step)
      local p = rawget(_G, "player")
      local own = mode_battle(p)
      local pick, held
      if own then
        pick, held = own.map and { id = "mode", owner = p.qmMode.id:match("^[^:]+"), builder = own.map, sprites = {} } or nil, {}
      else
        pick, held = M.pick(step)
      end
      if tonumber(p.shuffleMaps) == 1 and step ~= 1 then pick = nil end
      local mt = map_type(pick)
      if pick and not M.BUILDERS[pick.builder] and not mt then
        warn("there is no map builder or map type " .. tostring(pick.builder) .. "; the game's map instead")
        pick = nil
      end
      p.qmMap = pick and (mt and mt.id or pick.builder) or nil
      if step == 1 and p.qmMap and p.qmMap ~= "beach" then p.landed = 1 end
      M.next = { step = step, pick = pick, held = held }
      return M.next
    end

    function M.build(game, ...)
      local p = rawget(_G, "player")
      if not campaign() then
        if type(p) == "table" then p.qmMap, p.qmMapHeld = nil, nil end
        M.next = nil
        hold(nil)
        return game(...)
      end
      local step = tonumber(p.gainz) or 1
      local d = M.next
      if not d or d.step ~= step then d = M.decide(step) end
      M.next = nil
      local pick, held = d.pick, d.held
      local b = pick and M.BUILDERS[pick.builder]
      local mt = map_type(pick)
      -- Snow: the builder's entry, else a map type's own, else the last entry that holds and says,
      -- else [campaign].
      local function snow_now()
        local snow = pick and pick.snow
        if snow == nil and pick and mt and mt.snow ~= nil then snow = mt.snow end
        if snow == nil then
          for _, e in ipairs(held) do
            if e.builder == nil and e.snow ~= nil then snow = e.snow end
          end
        end
        if snow == nil then
          for _, src in ipairs(M.sources) do
            if src.snow ~= nil then snow = src.snow end
          end
        end
        return snow
      end
      local r
      -- A mode's seed: the same map each time. A map type has one of its own to give it.
      local own = mode_battle(p)
      local dice = own and own.seed and not mt and love.math.getRandomState()
      if dice then love.math.setRandomSeed(own.seed) end
      if own and mt and (own.length or own.height) then
        mt = setmetatable({ length = own.length, height = own.height }, { __index = mt })
      end
      if mt then
        -- A map type: built from the game's pieces; the game's map sounds go by its start.
        local s = mt.start and M.BUILDERS[mt.start]
        p.shuffledMap = s and s[2] or 48
        local ok, err = pcall(_G.QM.Maps.build, mt, own and own.seed, snow_now())
        if ok and err then
          r = {}
          p.qmMap = mt.id
          M.built = { #p.deployedTroops, #p.deployedVehicles }
        else
          warn(mt.id .. ": " .. tostring(err) .. "; the game's map instead")
          r = { game(...) }
          p.qmMap = nil
          pick = nil
        end
      elseif b and type(rawget(_G, b[1])) == "function" then
        -- The game's map sounds go by the map it shuffled to; this is the builder's.
        p.shuffledMap = b[2]
        r = { _G[b[1]]() }
        p.qmMap = pick.builder
      else
        r = { game(...) }
        p.qmMap = nil
        pick = nil
      end
      if dice then love.math.setRandomState(dice) end
      if step == 1 and p.qmMap and p.qmMap ~= "beach" then p.landed = 1 end
      -- With no mod's entries yet (a listener alone put this in), the field may be built again.
      if #M.sources > 0 then p.qmMapStep = step end
      local snow = snow_now()
      local Mp = _G.QM.Maps
      if Mp and Mp.snow then Mp.snow(p, snow) elseif snow ~= nil then p.snowDay = snow and 1 or 0 end
      local ids = {}
      for _, e in ipairs(held) do
        if e.builder == nil then ids[#ids + 1] = e.id end
      end
      if pick then ids[#ids + 1] = pick.id end
      p.qmMapHeld = ids
      hold(ids)
      local E = _G.QM.Events
      if E and E.emit then E.emit("map_built", p.qmMap, step) end
      return (table.unpack or unpack)(r)
    end

    -- A fresh field at the start of a battle: the map is chosen before the squads spawn.
    -- The game keeps the field of a battle not yet won. One it built before any entry loaded (a
    -- new profile's first field is built as the game starts, before the factions and mods) is
    -- built again here when an entry now gives its step a map.
    function M.go(game, ...)
      local p = rawget(_G, "player")
      if campaign() and p.ui_gameStarted == 0 then
        local step = tonumber(p.gainz) or 1
        if p.ui_mapReset == 1 or (tonumber(p.flanking) or 0) > 0 then
          M.decide(step)
        elseif p.qmMap == nil and p.qmMapStep ~= step and type(rawget(_G, "mapReset")) == "function" then
          if M.decide(step).pick then
            _G.mapReset()
            if type(rawget(_G, "affectMap")) == "function" then _G.affectMap() end
          end
          p.qmMapStep = step
        end
        M.card = nil
        local date, unit = rawget(_G, "__qm_intro_date"), rawget(_G, "__qm_intro_unit")
        if step == 1 and p.qmMap and p.qmMap ~= "beach" and (date or unit) then
          M.card = { date = date or "", unit = unit or "" }
        end
      end
      return game(...)
    end

    -- Step 1 on another map than the beach: a faction's [intro] date and unit, the landing's
    -- card, open the battle on black and fade into the field.
    M.CARD_HOLD, M.CARD_FADE = 3, 1.5
    function M.opening()
      local c = M.card
      local g = love and love.graphics
      if not (c and g) then return end
      local now = love.timer and love.timer.getTime() or os.clock()
      c.start = c.start or now
      local t = now - c.start
      if t >= M.CARD_HOLD + M.CARD_FADE then
        M.card = nil
        return
      end
      local a = t < M.CARD_HOLD and 1 or 1 - (t - M.CARD_HOLD) / M.CARD_FADE
      local r, gr, b, al = g.getColor()
      local font = g.getFont()
      g.setColor(0, 0, 0, a)
      g.rectangle("fill", 0, 0, 1280, 720)
      g.setColor(1, 1, 1, a)
      if rawget(_G, "hugeFont") then g.setFont(hugeFont) end
      g.printf(c.date, 0, 250, 1280, "center")
      if rawget(_G, "largeFont") then g.setFont(largeFont) end
      g.printf(c.unit, 0, 400, 1280, "center")
      if font then g.setFont(font) end
      g.setColor(r, gr, b, al)
    end
    _G.__qm_opening = M.opening

    -- The war's length: [campaign] length (the step that wins) and days (the day it is lost
    -- on), the last source that sets each; days unset is the length.
    M.VANILLA_LENGTH = 333
    -- Kept until the sources change: the step map asks at every check of the step.
    M.settings = {}
    local function setting(key)
      local v = M.settings[key]
      if v == nil then
        v = false
        for _, src in ipairs(M.sources) do
          if tonumber(src[key]) then v = math.floor(tonumber(src[key])) end
        end
        M.settings[key] = v
      end
      return v or nil
    end

    function M.length()
      return setting("length") or M.VANILLA_LENGTH
    end

    function M.days()
      return setting("days") or setting("length") or M.VANILLA_LENGTH
    end
    _G.__qm_campaign_length = M.length
    _G.__qm_campaign_days = M.days

    -- The step of the game's Campaign that a step of this one stands for: step 1 is 1, the
    -- winning step is 333, the ones between spread evenly. The step itself outside the Campaign
    -- or at the game's length. Past the winning step, one for one.
    function M.vanillaStep(step)
      local p = rawget(_G, "player")
      if step == nil then step = type(p) == "table" and p.gainz end
      step = tonumber(step) or 1
      if not war(p) then return step end
      local L, V = M.length(), M.VANILLA_LENGTH
      if L == V or step <= 1 then return step end
      if step >= L then return V + (step - L) end
      -- A longer Campaign: its later steps never read as the beach.
      return math.max(2, 1 + math.floor((step - 1) * (V - 1) / (L - 1) + 0.5))
    end
    _G.__qm_vstep = M.vanillaStep

    -- The first step of this Campaign that stands for the game's step v (or a later one).
    -- The number itself outside the Campaign or at the game's length.
    function M.stepOf(v)
      v = tonumber(v) or 1
      local p = rawget(_G, "player")
      if not war(p) then return v end
      local L, V = M.length(), M.VANILLA_LENGTH
      if L == V or v <= 1 then return v end
      if v >= V then return L + (v - V) end
      -- From a step that stands for less than v (or 2), up to the first that reaches it.
      local s = math.max(2, math.floor((v - 2) * (L - 1) / (V - 1)) + 1)
      while M.vanillaStep(s) < v do s = s + 1 end
      return s
    end

    -- The game's checks of the step against a number, on this Campaign's scale (the step map).
    function M.check(step, op, n)
      step = tonumber(step) or 1
      if op == "==" then return step == M.stepOf(n) end
      if op == "~=" then return step ~= M.stepOf(n) end
      local v = M.vanillaStep(step)
      if op == "<" then return v < n elseif op == ">" then return v > n
      elseif op == "<=" then return v <= n else return v >= n end
    end
    _G.__qm_step_check = M.check

    -- A sector's ribbon (the game gives it in steps a to b - 1 of its own Campaign): at the
    -- game's length as the game does; on another, once the step has reached a, so a sector
    -- stepped over still gives its ribbon at the next battle won (each is given once).
    function M.ribbonStep(a, b)
      local p = rawget(_G, "player")
      local g = type(p) == "table" and tonumber(p.gainz) or 1
      if not war(p) or M.length() == M.VANILLA_LENGTH then
        return g >= a and g < b
      end
      return M.vanillaStep(g) >= a
    end
    _G.__qm_ribbon_step = M.ribbonStep

    -- The top bar's "n/m" through the sector, counted in this Campaign's steps.
    function M.progress(game, ...)
      local p = rawget(_G, "player")
      if not war(p) or M.length() == M.VANILLA_LENGTH then return game(...) end
      local W = _G.QM.Where
      if not W then return game(...) end
      local step = tonumber(p.gainz) or 1
      local n = W.sector(step)
      local s = W.SECTORS[n]
      if not s or s[3] == nil then return game(...) end
      local first, after = M.stepOf(s[2]), M.stepOf(s[3] + 1)
      if n == 1 then return "1/1" end
      return (step - first) .. "/" .. math.max(1, after - first)
    end

    local function wrap(name, fn)
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(...) return fn(game, ...) end end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end

    function M.install()
      if M.installed or type(rawget(_G, "generateBiome")) ~= "function" then return end
      M.installed = true
      wrap("generateBiome", M.build)
      if type(rawget(_G, "menu_goButton")) == "function" then wrap("menu_goButton", M.go) end
      if type(rawget(_G, "progressTell")) == "function" then wrap("progressTell", M.progress) end
    end

    local function convert(owner, t, image)
      local maps = {}
      for i, e in ipairs(type(t.maps) == "table" and t.maps or {}) do
        local m = { id = tostring(owner) .. "#" .. i, owner = owner, where = e.where, builder = e.builder,
          weight = tonumber(e.weight), snow = e.snow, sprites = {} }
        if m.builder ~= nil and type(m.builder) ~= "string" then m.builder = nil end
        for name, s in pairs(type(e.sprites) == "table" and e.sprites or {}) do
          local file = type(s) == "string" and s or (type(s) == "table" and s.file)
          local img = type(file) == "string" and image(file) or nil
          if img then
            local h = { image = img }
            if type(s) == "table" then for a, b in pairs(s) do if a ~= "file" then h[a] = b end end end
            m.sprites[name] = h
          end
        end
        maps[#maps + 1] = m
      end
      return maps
    end

    -- t: { maps, snow } with each sprite a file's full path (image(file) loads it). first: a
    -- faction's, ahead of the mods'.
    function M.add(owner, t, first, image)
      if type(t) ~= "table" then return end
      image = image or function(file)
        local D = _G.QM.Data
        return D and D.image and D.image(file)
      end
      local s = { owner = owner, maps = convert(owner, t, image) }
      if t.snow ~= nil then s.snow = t.snow == "patchy" and "patchy" or t.snow and true or false end
      local length, days = tonumber(t.length), tonumber(t.days)
      if length and length >= 2 then s.length = math.floor(length) end
      if days and days >= 1 then s.days = math.floor(days) end
      for i = #M.sources, 1, -1 do
        if M.sources[i].owner == owner then table.remove(M.sources, i) end
      end
      if first then table.insert(M.sources, 1, s) else M.sources[#M.sources + 1] = s end
      M.settings = {}
      M.install()
    end

    function M.load(mod_id, t) M.add(mod_id, t, false) end

    -- A mod's length and days from Lua, kept apart from its [campaign] maps; the last one set
    -- (by any mod or table) wins, as with the tables.
    function M.setLength(mod_id, length, days)
      if type(mod_id) ~= "string" or mod_id == "" then
        warn("setLength takes the mod's id first")
        return false
      end
      local owner = mod_id .. ":length"
      if length == nil and days == nil then
        for i = #M.sources, 1, -1 do
          if M.sources[i].owner == owner then table.remove(M.sources, i) end
        end
        M.settings = {}
        return true
      end
      local l, d = tonumber(length), tonumber(days)
      if (length ~= nil and not (l and l >= 2)) or (days ~= nil and not (d and d >= 1)) then
        warn(mod_id .. ": setLength takes a length of 2 or more and days of 1 or more")
        return false
      end
      M.add(owner, { length = l, days = d }, false)
      return true
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      -- map_built comes from the wrapper, so a mod that only listens puts it in.
      local on = E.on
      E.on = function(name, fn, owner)
        local id = on(name, fn, owner)
        if name == "map_built" then M.install() end
        return id
      end
      -- A save's map: its images again.
      E.on("game_loaded", function()
        local p = rawget(_G, "player")
        if in_campaign(p) then hold(p.qmMapHeld) else hold(nil) end
      end, "qm:campaign")
    end
  end
end
