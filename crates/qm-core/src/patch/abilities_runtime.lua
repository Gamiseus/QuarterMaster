-- QuarterMaster: commander abilities (QM.Abilities)
-- The game offers the player three of its 34 abilities at a time (shuffleAbilities, each with
-- a rarity from 1 to 5), keeps the ones picked in player.skill[1..12] ({ name, id, rarity,
-- timer }), shows them with playerSkillIcon<id>, skillText_<id> and playerSkillText_<id>, and
-- runs one with performPlayerSkill<id>(slot). QM.Abilities adds abilities to the offer (each
-- with a number of its own from 100000 up, the same for the same id, so saves keep them),
-- changes or takes out the game's, weights the offer, and gives an ability what it does: an
-- ordnance called in on a clicked spot, a vehicle sent in, a buff for the whole squad, or Lua.
--   QM.Abilities.define(id, { name, text, icon = "<image>", weight = 1, cooldown = 1800,
--     ordnance = "<ordnance id>" | vehicle = "sherman", minutes = 3 | buff = "<buff>", time,
--     sound, announce, per_rarity = { shots, minutes, cooldown, time },
--     use = function(slot, rarity) return true end })
--   QM.Abilities.change("mortars" | 5, { name, text, icon, weight, remove = true, ... })
--   QM.Abilities.number(id), QM.Abilities.GAME
do
  _G.QM = _G.QM or {}
  if not _G.QM.Abilities then
    local A = { defs = {}, byNumber = {}, game = {}, order = {} }
    _G.QM.Abilities = A

    local function warn(msg)
      print("[QM][Abilities] " .. msg)
    end

    A.GAME = {
      "reinforcements", "spirit_of_the_29th", "strategic_bombing", "sherman", "mortars",
      "greyhound", "supply_drop", "spotter_plane", "precision_strike", "tactical_advantage",
      "flanking", "westpointer", "informant", "smoke_screen", "wp_barrage", "lets_go",
      "anti_tank_support", "airburst", "ranger_training", "dismiss", "ambulance", "m10", "p38",
      "p47", "meat_grinder", "ht105", "french_resistance", "para_drop", "take_charge",
      "land_mattress", "howitzer", "big_red_one", "churchill", "scrounger",
    }
    A.GAME_NUMBER = {}
    for i, name in ipairs(A.GAME) do A.GAME_NUMBER[name] = i end
    A.FIRST = 100000
    A.COOLDOWN = 1800

    local function number_for(id)
      local h = 5381
      for i = 1, #id do h = (h * 33 + id:byte(i)) % 900000 end
      local n = A.FIRST + h
      while A.byNumber[n] and A.byNumber[n].id ~= id do n = n + 1 end
      return n
    end

    function A.number(id)
      if type(id) == "number" then return id end
      if A.GAME_NUMBER[id] then return A.GAME_NUMBER[id] end
      local d = A.defs[id]
      return d and d.number or nil
    end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      rawset(_G, name, make(rawget(_G, name)))
    end

    local KEYS = { "name", "text", "icon", "icon_image", "weight", "remove", "cooldown", "ordnance",
      "vehicle", "minutes", "buff", "time", "sound", "announce", "per_rarity", "use" }

    local function copy_keys(src, d)
      for _, k in ipairs(KEYS) do
        if src[k] ~= nil then d[k] = src[k] end
      end
      if d.weight ~= nil then d.weight = tonumber(d.weight) end
    end

    local function has_effect(d)
      return d.ordnance or d.vehicle or d.buff or type(d.use) == "function"
    end

    function A.define(id, keys)
      if type(id) ~= "string" or id == "" then warn("define: an ability needs an id") return nil end
      keys = keys or {}
      if A.GAME_NUMBER[id] then return A.change(id, keys) end
      local d = A.defs[id]
      if not d then
        d = { id = id, number = number_for(id) }
        A.defs[id] = d
        A.byNumber[d.number] = d
        A.order[#A.order + 1] = id
      end
      copy_keys(keys, d)
      if not d.name then warn(id .. ": an ability needs a name") d.name = id end
      A.changed()
      return d.number
    end

    function A.change(which, keys)
      local n = A.number(which)
      if not n or n < 1 or n > #A.GAME then warn("change: " .. tostring(which) .. " is not one of the game's abilities") return nil end
      local g = A.game[n] or { number = n, id = A.GAME[n] }
      A.game[n] = g
      copy_keys(keys or {}, g)
      A.changed()
      return n
    end

    local function image_of(d)
      if d.icon_image then return d.icon_image end
      local img = d.icon and rawget(_G, d.icon)
      if type(img) == "userdata" or type(img) == "table" then return img end
      return nil
    end

    local function shown(name, text)
      if name and name ~= "" and text and text ~= "" then return name .. ": " .. text end
      return name or text or ""
    end

    -- The numbers for a use at this rarity: base + per_rarity * (rarity - 1).
    local function grown(d, key, base, rarity)
      local per = type(d.per_rarity) == "table" and tonumber(d.per_rarity[key]) or 0
      if base == nil and per == 0 then return nil end
      return (base or 0) + per * math.max(0, (tonumber(rarity) or 1) - 1)
    end

    local function no(msg)
      if type(anounceStuff) == "function" and msg then anounceStuff(msg) end
      local s = rawget(_G, "poop")
      if s and s.clone then s:clone():play() end
    end

    local function done(d, slot, rarity)
      local skill = _G.player and player.skill and player.skill[slot]
      if skill then
        skill.timer = math.max(0, grown(d, "cooldown", tonumber(d.cooldown) or A.COOLDOWN, rarity))
      end
      local sound = d.sound and rawget(_G, d.sound) or rawget(_G, "buffSound")
      if sound and sound.clone then sound:clone():play() end
    end

    -- An ability used from slot: its timer, then what it does.
    function A.perform(d, slot)
      local skill = _G.player and player.skill and player.skill[slot]
      if not skill then return end
      if (tonumber(skill.timer) or 0) > 0 then no(rawget(_G, "timerTxt")) return end
      local rarity = tonumber(skill.rarity) or 1
      if d.announce and type(anounceStuff) == "function" then anounceStuff(d.announce) end
      if type(d.use) == "function" then
        local ok, used = pcall(d.use, slot, rarity)
        if not ok then warn(tostring(d.id) .. ": use failed: " .. tostring(used)) return end
        if used ~= false then done(d, slot, rarity) end
        return
      end
      if d.ordnance then
        local G = _G.QM and _G.QM.Ordnance
        local g = G and G.byId and G.byId[d.ordnance]
        if not g then warn(tostring(d.id) .. ": there is no ordnance " .. tostring(d.ordnance)) no() return end
        -- Armed: the next click calls it in (G.onAbilityClick).
        A.armed = { def = d, slot = slot, rarity = rarity, prompt = g.prompt }
        mousePrompt = g.prompt
        mousePromptLock = 1
        playerSkillNbr = slot
        return
      end
      if d.vehicle then
        local V = _G.QM and _G.QM.Vehicles
        local v = V and V.spawn and V.spawn(d.vehicle)
        if not v then warn(tostring(d.id) .. ": the " .. tostring(d.vehicle) .. " did not come") no() return end
        local minutes = grown(d, "minutes", tonumber(d.minutes) or 3, rarity)
        v.operationalTimer = minutes * 60
        v.summoned = 1
        done(d, slot, rarity)
        return
      end
      if d.buff then
        local B = _G.QM and _G.QM.Buffs
        if not B then no() return end
        local time = grown(d, "time", tonumber(d.time), rarity)
        for _, dude in ipairs(player.deployedTroops or {}) do
          if dude.faction == "allied" and (tonumber(dude.health) or 0) > 10 and (dude.dead or 0) == 0 then
            B.give(dude, d.buff, time and { time = time } or nil)
          end
        end
        done(d, slot, rarity)
        return
      end
      warn(tostring(d.id) .. " does nothing: it has no ordnance, vehicle, buff or use")
    end

    -- The click after an ordnance ability is armed: called in there, with its rarity's shots.
    local function on_click(g, x, y)
      local a = A.armed
      if not a or a.prompt ~= mousePrompt then return false end
      A.armed = nil
      local G = _G.QM.Ordnance
      local copy = {}
      for k, v in pairs(g) do copy[k] = v end
      copy.shots = math.max(1, math.floor(grown(a.def, "shots", tonumber(g.shots) or 1, a.rarity)))
      local wx, wy = x + player.screenx, y + player.screeny
      if G.callIn(copy, wx, wy, nil) then done(a.def, a.slot, a.rarity) end
      buttoned = 1
      mousePrompt = 0
      playerSkillNbr = 0
      return true
    end

    -- Puts every ability where the game looks. The game loads its icons in love.load, after
    -- mods' code first runs, so this runs again later.
    function A.apply()
      for n, g in pairs(A.game) do
        if g.name then _G["skillText_" .. n] = g.name end
        if g.name or g.text then
          if g.oldText == nil then g.oldText = rawget(_G, "playerSkillText_" .. n) or false end
          local oname, otext
          if type(g.oldText) == "string" then oname, otext = g.oldText:match("^(.-):%s*(.*)$") end
          _G["playerSkillText_" .. n] = shown(g.name or oname, g.text or otext or (g.oldText or nil))
        end
        local img = image_of(g)
        if img then _G["playerSkillIcon" .. n] = img end
        if has_effect(g) then
          local d = g
          _G["performPlayerSkill" .. n] = function(slot) return A.perform(d, slot) end
        end
      end
      for _, id in ipairs(A.order) do
        local d = A.defs[id]
        _G["skillText_" .. d.number] = d.name
        _G["playerSkillText_" .. d.number] = shown(d.name, d.text)
        local img = image_of(d) or rawget(_G, "noSkill") or rawget(_G, "playerSkillIcon1")
        if img then _G["playerSkillIcon" .. d.number] = img end
        if not image_of(d) and d.icon and not d.warned then
          warn(id .. ": there is no image " .. tostring(d.icon) .. "; it shows a blank one")
          d.warned = true
        end
        _G["performPlayerSkill" .. d.number] = function(slot) return A.perform(d, slot) end
      end
    end

    -- The offer: the game rolls each card's rarity, then its ability is drawn by weight.
    function A.draw()
      local pool, total = {}, 0
      local function add(n, d)
        local w = 1
        if d and d.weight then w = d.weight end
        if d and d.remove then w = 0 end
        if w > 0 then pool[#pool + 1] = { n, w } total = total + w end
      end
      for n = 1, #A.GAME do add(n, A.game[n]) end
      for _, id in ipairs(A.order) do add(A.defs[id].number, A.defs[id]) end
      if total <= 0 then return nil end
      local rnd = (_G.love and love.math and love.math.random) and love.math.random() or math.random()
      local r = rnd * total
      for _, e in ipairs(pool) do
        r = r - e[2]
        if r <= 0 then return e[1] end
      end
      return pool[#pool][1]
    end

    function A.wrap()
      if not A.wrapped and type(rawget(_G, "shuffleAbilities")) == "function" then
        A.wrapped = true
        wrap("shuffleAbilities", function(orig) return function(...)
          local r = orig(...)
          A.apply()
          local picks = _G.player and player.skillPick
          if type(picks) == "table" then
            for i = 1, 3 do
              local n = A.draw()
              if picks[i] and n then picks[i].id = n end
            end
          end
          return r
        end end)
      end
      local G = _G.QM and _G.QM.Ordnance
      if G then G.onAbilityClick = on_click end
    end

    function A.changed()
      A.active = true
      A.apply()
      A.wrap()
    end

    -- A save from when a mod's ability was loaded: its slot is emptied while that mod is not,
    -- and an offer of it drawn again.
    function A.tidy()
      local p = _G.player
      if type(p) ~= "table" then return end
      for _, skill in ipairs(type(p.skill) == "table" and p.skill or {}) do
        local n = tonumber(skill.id)
        if n and n >= A.FIRST and not A.byNumber[n] then
          skill.name, skill.id, skill.rarity, skill.timer = "", 0, 0, 0
        end
      end
      for _, pick in ipairs(type(p.skillPick) == "table" and p.skillPick or {}) do
        local n = tonumber(pick.id)
        if n and n >= A.FIRST and not A.byNumber[n] then pick.id = A.draw() or 1 end
      end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        if A.active then A.apply() A.wrap() end
        A.tidy()
      end, "qm:abilities")
      E.on("game_loaded", function()
        if A.active then A.apply() end
        A.tidy()
      end, "qm:abilities")
    end

    -- From a mod's [abilities] in qm.toml: a game ability's name changes it; any other key is
    -- a new ability, <mod id>:<key>. A buff written in place is <mod id>:ability_<key>.
    function A.load(mod_id, t)
      for key, keys in pairs(t or {}) do
        if type(keys) == "table" then
          local k = {}
          for a, b in pairs(keys) do k[a] = b end
          if type(k.buff) == "table" then
            local B = _G.QM and _G.QM.Buffs
            local name = tostring(mod_id) .. ":ability_" .. tostring(key)
            if B and B.define then B.define(name, k.buff) end
            k.buff = name
          end
          if A.GAME_NUMBER[key] then A.change(key, k) else A.define(tostring(mod_id) .. ":" .. tostring(key), k) end
        end
      end
    end
  end
end
