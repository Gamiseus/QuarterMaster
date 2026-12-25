-- QuarterMaster: commander abilities (QM.Abilities)
-- The game offers the player three of its 35 abilities at a time (shuffleAbilities, each with
-- a rarity from 1 to 5), keeps the ones picked in player.skill[1..12] ({ name, id, rarity,
-- timer }), shows them with playerSkillIcon<id>, skillText_<id> and playerSkillText_<id>, and
-- runs one with performPlayerSkill<id>(slot). QM.Abilities adds abilities to the offer (each
-- with a number of its own from 100000 up, the same for the same id, so saves keep them),
-- changes or takes out the game's, weights the offer, and gives an ability what it does: an
-- ordnance called in on a clicked spot, a vehicle sent in, a buff for the whole squad, or Lua.
--   QM.Abilities.define(id, { name, text, icon = "<image>", weight = 1, cooldown = 1800,
--     ordnance = "<ordnance id>" | vehicle = "sherman", minutes = 3 | buff = "<buff>" or a table of one, time,
--     sound, announce, per_rarity = { shots, minutes, cooldown, time, reveal, heal, soldiers },
--     use = function(slot, rarity) return true end,
--     reveal = seconds, heal = { amount = "full" | n, radius = 150, at = "click" | place | "all" },
--     reinforce = { soldiers = { { unit = "base", class = "rifle", count = 4 } }, at = "start" },
--     uses = n, place = { { object = "sandBags", count = 3, line = true, at = "click" } },
--     cost = { [resource] = n })
--   reveal marks every enemy soldier and vehicle for that long and takes stealth and camo off,
--   as the spotter plane does. heal brings the player's soldiers there up to their most health
--   (or by amount): one healed above 10 gets up, one still down stops bleeding. reinforce sends
--   soldiers of a unit and class, led by the AI, from the start line or a place. at = "click"
--   waits for a spot, as an ordnance does. Several effects of one ability all happen. uses: how
--   many times it can be used in a battle (player.qmAbilityUses), a game ability's too. place
--   puts objects on the map (QM.Map): at the clicked spot unless an entry's at says otherwise.
--   cost is paid from the commander's resources (QM.Resources) when it is used; short of one,
--   it is refused.
--   volley = true | { weapons = { "<weapon tag>", ... }, stagger = seconds }: every
--   soldier of the player's with a volley weapon (one with volley_stagger, or of the weapons
--   listed) and an enemy in reach fires at the nearest one at once, the shots spread over the
--   weapons' volley_stagger (QM.Weapons.volley); refused when nobody can.
--   QM.Abilities.uses_left(id), reveal(seconds), heal(h, x, y, amount), reinforce(r, x, y)
--   QM.Abilities.change("mortars" | 5, { name, text, icon, weight, remove = true, ... })
--   QM.Abilities.number(id), QM.Abilities.GAME
do
  _G.QM = _G.QM or {}
  if not _G.QM.Abilities then
    local A = { defs = {}, byNumber = {}, game = {}, order = {} }
    _G.QM.Abilities = A

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Abilities", tostring(msg)) else print("[QM][Abilities] " .. tostring(msg)) end
    end

    A.GAME = {
      "reinforcements", "spirit_of_the_29th", "strategic_bombing", "sherman", "mortars",
      "greyhound", "supply_drop", "spotter_plane", "precision_strike", "tactical_advantage",
      "flanking", "westpointer", "informant", "smoke_screen", "wp_barrage", "lets_go",
      "anti_tank_support", "airburst", "ranger_training", "dismiss", "ambulance", "m10", "p38",
      "p47", "meat_grinder", "ht105", "french_resistance", "para_drop", "take_charge",
      "land_mattress", "howitzer", "big_red_one", "churchill", "scrounger", "priest",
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
      "vehicle", "minutes", "buff", "time", "sound", "announce", "per_rarity", "use", "mod_id",
      "reveal", "heal", "reinforce", "uses", "place", "cost", "volley" }

    local function copy_keys(src, d)
      for _, k in ipairs(KEYS) do
        if src[k] ~= nil then d[k] = src[k] end
      end
      if d.weight ~= nil then d.weight = tonumber(d.weight) end
      -- A buff written in place gets a name, as a skill's does.
      if type(src.buff) == "table" then
        local B = _G.QM and _G.QM.Buffs
        local b = B and B.define("ability:" .. tostring(d.id), src.buff)
        d.buff = b and b.id or nil
      end
      if type(src.place) == "table" then
        local M = _G.QM and _G.QM.Map
        d.place = M and M.prepare and M.prepare(src.place, d.id) or src.place
      end
    end

    local function has_effect(d)
      return d.ordnance or d.vehicle or d.buff or type(d.use) == "function" or tonumber(d.reveal)
        or type(d.heal) == "table" or type(d.reinforce) == "table" or d.volley
        or (type(d.place) == "table" and #d.place > 0)
    end
    A.ours = setmetatable({}, { __mode = "k" })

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

    -- A mod's icon file is shown at the size of the game's icon in its place (the first one's
    -- for a new number), as a replacement is: an icon drawn at twice the resolution shows at
    -- the game's size. The game's icons are kept as first seen, before any is replaced.
    local game_icon, placed = {}, setmetatable({}, { __mode = "k" })
    local function keep_game_icons(prefix, count)
      for n = 1, count do
        if game_icon[n] == nil then
          local g = rawget(_G, prefix .. n)
          if g ~= nil and not placed[g] then game_icon[n] = g end
        end
      end
    end
    local function sized(img, n, prefix)
      placed[img] = true
      local like = game_icon[n] or game_icon[1]
      if like and type(_G.__qm_sprite_inherit) == "function" then
        _G.__qm_sprite_inherit(like, img, prefix .. n, true)
      end
      return img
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

    local function random(n)
      n = math.max(1, math.floor(n))
      if _G.love and love.math and love.math.random then return love.math.random(n) end
      return math.random(n)
    end

    -- uses: how many times each ability was used this battle, by number, in the save.
    local function used(d)
      local p = _G.player
      local t = type(p) == "table" and type(p.qmAbilityUses) == "table" and p.qmAbilityUses
      return t and tonumber(t[d.number]) or 0
    end

    local function label(d)
      return d.name or rawget(_G, "skillText_" .. tostring(d.number)) or tostring(d.id)
    end

    -- How many uses an ability has left this battle, or nil when it has no limit.
    function A.uses_left(which)
      local n = A.number(which)
      local d = n and (A.byNumber[n] or A.game[n])
      if not d or not tonumber(d.uses) then return nil end
      return math.max(0, tonumber(d.uses) - used(d))
    end

    local function count_use(d)
      local p = _G.player
      if type(p) ~= "table" or not tonumber(d.uses) then return end
      p.qmAbilityUses = type(p.qmAbilityUses) == "table" and p.qmAbilityUses or {}
      p.qmAbilityUses[d.number] = used(d) + 1
      local left = math.max(0, tonumber(d.uses) - used(d))
      if type(anounceStuff) == "function" then
        anounceStuff(label(d) .. ": " .. (left == 0 and "none" or tostring(left)) .. " left this battle")
      end
    end

    local function used_up(d)
      if tonumber(d.uses) and used(d) >= tonumber(d.uses) then
        no(label(d) .. ": none left this battle")
        return true
      end
      return false
    end

    -- cost (QM.Resources): from the commander's resources. Short, the ability is refused.
    local function short_of(d)
      local R = d.cost and _G.QM.Resources
      if not R then return false end
      local ok, short = R.can(nil, d.cost)
      if ok then return false end
      local r = R.find(short)
      no(label(d) .. ": " .. (r and r.label or tostring(short)) .. " too low")
      return true
    end

    local function pay(d)
      local R = d.cost and _G.QM.Resources
      if R then R.take(nil, d.cost) end
    end

    local function done(d, slot, rarity)
      pay(d)
      local skill = _G.player and player.skill and player.skill[slot]
      if skill then
        skill.timer = math.max(0, grown(d, "cooldown", tonumber(d.cooldown) or A.COOLDOWN, rarity))
      end
      local sound = d.sound and rawget(_G, d.sound) or rawget(_G, "buffSound")
      if sound and sound.clone then sound:clone():play() end
      count_use(d)
    end

    local function alive(s)
      return (tonumber(s.dead) or 0) == 0 and s.death ~= 1 and (tonumber(s.health) or 0) > 0
    end

    -- reveal: every enemy soldier and vehicle marked for seconds, and stealth and camo taken
    -- off, as the spotter plane does (spotAllEnemies). Returns how many were marked.
    function A.reveal(seconds)
      local p = _G.player
      seconds = tonumber(seconds) or 0
      if type(p) ~= "table" or seconds <= 0 then return 0 end
      local n = 0
      local hidden = rawget(_G, "hasBuffByTag")
      local show = rawget(_G, "unstealth")
      for _, s in ipairs(p.deployedTroops or {}) do
        if s.faction == "axis" and alive(s) then
          s.flagged = math.max(tonumber(s.flagged) or 0, seconds)
          if type(hidden) == "function" and type(show) == "function" then
            local ok, h = pcall(function() return hidden("stealth", s) or hidden("camo", s) end)
            if ok and h then pcall(show, s) end
          end
          n = n + 1
        end
      end
      for _, v in ipairs(p.deployedVehicles or {}) do
        if v.faction == "axis" and (tonumber(v.dead) or 0) == 0 then
          v.flagged = math.max(tonumber(v.flagged) or 0, seconds)
          n = n + 1
        end
      end
      local text = rawget(_G, "allSpotTxt")
      if text and type(anounceStuff) == "function" then anounceStuff(text) end
      return n
    end

    -- heal: the player's soldiers within radius of x, y (all of them with at = "all") brought to
    -- their most health, or by amount. One above 10 gets up; one still down stops bleeding, as
    -- the medic's patch does. Returns how many were healed.
    function A.heal(h, x, y, amount)
      local p = _G.player
      if type(p) ~= "table" or type(h) ~= "table" then return 0 end
      local full = amount == nil or amount == "full"
      local add = tonumber(amount) or 0
      local radius = tonumber(h.radius) or 150
      local all = h.at == "all" or x == nil
      local n = 0
      for _, s in ipairs(p.deployedTroops or {}) do
        if s.faction == "allied" and alive(s) then
          local dx, dy = (tonumber(s.x) or 0) - (x or 0), (tonumber(s.y) or 0) - (y or 0)
          if all or dx * dx + dy * dy <= radius * radius then
            local most = tonumber(s.maxHealth) or 100
            local hp = tonumber(s.health) or 0
            if hp < most or (tonumber(s.frangibled) or 0) > 0 then
              s.health = full and most or math.min(most, hp + add)
              if s.frangibled then s.frangibled = 0 end
              if s.health > 10 and s.state == "dead" then s.state = "idle" end
              if s.health <= 10 then s.noBleed = 1 end
              local note = rawget(_G, "stabilized")
              if note and type(rawget(_G, "floatyText")) == "function" then pcall(floatyText, s, note) end
              n = n + 1
            end
          end
        end
      end
      local sound = rawget(_G, "healSound")
      if n > 0 and sound and sound.clone then sound:clone():play() end
      return n
    end

    -- A unit's tag: base is the side's own.
    local function unit_tag(unit)
      if unit == nil or unit == "base" then return "allied" end
      return unit
    end

    -- A soldier's class, through the game's own class pick (and a faction's class weapons and
    -- bonuses on it), with the menu it belongs to left as it was.
    local function give_class(d, class)
      if type(rawget(_G, "specClick")) ~= "function" or not d.id then d.spec = class return end
      local keep = { rawget(_G, "specID"), rawget(_G, "specDisplay"), rawget(_G, "specSoundSpam"), rawget(_G, "buttoned") }
      d.promo = (tonumber(d.promo) or 0) + 1
      rawset(_G, "specID", d.id)
      rawset(_G, "specSoundSpam", 1e9)
      local ok, err = pcall(specClick, class)
      if not ok then warn("a reinforcement's class " .. tostring(class) .. ": " .. tostring(err)) end
      rawset(_G, "specID", keep[1])
      rawset(_G, "specDisplay", keep[2])
      rawset(_G, "specSoundSpam", keep[3])
      rawset(_G, "buttoned", keep[4])
      if d.spec ~= class then d.spec = class end
    end

    -- One soldier of the player's side, led by the AI, at x, y, walking to tx.
    local function make_soldier(unit, class, x, y, tx)
      local p = _G.player
      local make = rawget(_G, "createAlliedSoldier")
      if type(p) ~= "table" or type(p.deployedTroops) ~= "table" or type(make) ~= "function" then return nil end
      local d = {}
      p.deployedTroops[#p.deployedTroops + 1] = d
      make(d)
      d.x, d.y = x, y
      d.targetx, d.targety = tx or x, y
      d.playerControlled = 0
      d.npc = 1
      d.tag = unit_tag(unit)
      if type(rawget(_G, "batiseur")) == "function" then d.name = batiseur() end
      local gun = rawget(_G, "getRandomAlliedGun")
      if type(gun) == "function" and type(d.weapon) == "table" and type(rawget(_G, "weaponCreator")) == "function" then
        weaponCreator(d.weapon, gun())
      end
      if class then give_class(d, class) end
      return d
    end
    -- One soldier of the player's side, led by the AI (an objective's escort, too).
    A.make_soldier = make_soldier

    local function place(at)
      local C = _G.QM and _G.QM.Conditions
      if C and C.place then return C.place(at, "axis") end
      return 100, 450
    end

    -- reinforce: each entry's count of soldiers, from the start line (walking to the front), a
    -- place, or around x, y. Returns how many came.
    -- more: that many more of the first entry (an ability's per_rarity.soldiers).
    function A.reinforce(r, x, y, more)
      if type(r) ~= "table" or type(r.soldiers) ~= "table" then return 0 end
      local at = r.at or "start"
      local front = type(rawget(_G, "alliedFrontLine")) == "function" and alliedFrontLine() or nil
      local n = 0
      for i, e in ipairs(r.soldiers) do
        for _ = 1, math.max(0, math.floor((tonumber(e.count) or 1) + (i == 1 and tonumber(more) or 0))) do
          local sx, sy, tx
          if at == "click" and x then
            sx, sy = x + random(120) - 60, y + random(120) - 60
          else
            sx, sy = place(at)
            if at == "start" then tx = front end
          end
          if make_soldier(e.unit, e.class, sx, sy, tx) then n = n + 1 end
        end
      end
      if n > 0 then
        local sound = rawget(_G, "playerPromo")
        if sound and sound.clone then sound:clone():play() end
      end
      return n
    end

    -- Whether it waits for a clicked spot.
    local function needs_click(d)
      if d.ordnance then return true end
      if type(d.heal) == "table" and (d.heal.at == nil or d.heal.at == "click") then return true end
      if type(d.reinforce) == "table" and d.reinforce.at == "click" then return true end
      for _, pl in ipairs(type(d.place) == "table" and d.place or {}) do
        if type(pl) == "table" and (pl.at == nil or pl.at == "click") then return true end
      end
      return false
    end

    -- Everything it does apart from an ordnance, at the clicked spot x, y when it has one. True
    -- when something happened.
    local function effects(d, rarity, x, y)
      local did = false
      if tonumber(d.reveal) then
        A.reveal(grown(d, "reveal", tonumber(d.reveal), rarity))
        did = true
      end
      if type(d.heal) == "table" then
        local hx, hy = x, y
        -- The clicked spot is the heal's only when it asks for it: another effect may want one too.
        local at = d.heal.at
        if at ~= "all" and (hx == nil or (at ~= nil and at ~= "click")) then hx, hy = place(at) end
        local amount = d.heal.amount
        if amount ~= nil and amount ~= "full" then amount = grown(d, "heal", tonumber(amount) or 0, rarity) end
        if A.heal(d.heal, hx, hy, amount) > 0 then did = true end
      end
      if type(d.reinforce) == "table" and A.reinforce(d.reinforce, x, y, grown(d, "soldiers", 0, rarity)) > 0 then did = true end
      -- A volley: the player's soldiers with a volley weapon (or the weapons listed) fire at once.
      if d.volley then
        local W = _G.QM and _G.QM.Weapons
        local v = type(d.volley) == "table" and d.volley or {}
        if W and W.volley and W.volley({ weapons = v.weapons, stagger = v.stagger }) > 0 then did = true end
      end
      if type(d.place) == "table" then
        local M = _G.QM and _G.QM.Map
        if M and M.place_list and M.place_list(d.place, { x = x, y = y, at = "click", by = "allied", side = "allied", id = "ability:" .. tostring(d.id) }) > 0 then
          did = true
        end
      end
      if d.vehicle then
        local V = _G.QM and _G.QM.Vehicles
        local v = V and V.spawn and V.spawn(d.vehicle)
        if v then
          v.operationalTimer = grown(d, "minutes", tonumber(d.minutes) or 3, rarity) * 60
          v.summoned = 1
          did = true
        else
          warn(tostring(d.id) .. ": the " .. tostring(d.vehicle) .. " did not come")
        end
      end
      if d.buff then
        local B = _G.QM and _G.QM.Buffs
        if B then
          local time = grown(d, "time", tonumber(d.time), rarity)
          for _, dude in ipairs(player.deployedTroops or {}) do
            if dude.faction == "allied" and (tonumber(dude.health) or 0) > 10 and (dude.dead or 0) == 0 then
              B.give(dude, d.buff, time and { time = time } or nil)
            end
          end
          did = true
        end
      end
      return did
    end

    --- What an ability defined by a mod does, away from the commander's cards (QM.Hud's buttons):
    --- its first tier, at the spot x, y when it takes one. True when something happened. No cost,
    --- cooldown or use is counted.
    function A._run(d, x, y)
      if type(d.use) == "function" then return d.use(0, 1) ~= false end
      if d.ordnance then
        local G = _G.QM and _G.QM.Ordnance
        local g = G and G.find and G.find(d.ordnance, d.mod_id)
        if not g then warn(tostring(d.id) .. ": there is no ordnance " .. tostring(d.ordnance)) return false end
        if not G.callIn(g, x, y, nil) then return false end
        effects(d, 1, x, y)
        return true
      end
      return effects(d, 1, x, y)
    end
    A._needs_click, A._image_of = needs_click, function(d) return image_of(d) end

    -- The prompt for a click that is not an ordnance's.
    local function click_prompt()
      if A.prompt then return A.prompt end
      local G = _G.QM and _G.QM.Ordnance
      if not (G and G.claimPrompt) then return nil end
      A.prompt = G.claimPrompt({ id = "qm:ability_spot", kind = "ability" })
      return A.prompt
    end

    -- An ability used from slot: its timer and uses, then what it does.
    function A.perform(d, slot)
      local skill = _G.player and player.skill and player.skill[slot]
      if not skill then return end
      if (tonumber(skill.timer) or 0) > 0 then no(rawget(_G, "timerTxt")) return end
      if used_up(d) or short_of(d) then return end
      local rarity = tonumber(skill.rarity) or 1
      if d.announce and type(anounceStuff) == "function" then anounceStuff(d.announce) end
      if type(d.use) == "function" then
        local ok, did = pcall(d.use, slot, rarity)
        if not ok then warn(tostring(d.id) .. ": use failed: " .. tostring(did)) return end
        if did ~= false then done(d, slot, rarity) end
        return
      end
      if needs_click(d) then
        local prompt
        if d.ordnance then
          local G = _G.QM and _G.QM.Ordnance
          local g = G and G.find and G.find(d.ordnance, d.mod_id)
          if not g then warn(tostring(d.id) .. ": there is no ordnance " .. tostring(d.ordnance)) no() return end
          prompt = g.prompt
        else
          prompt = click_prompt()
          if not prompt then warn(tostring(d.id) .. ": no click to take the spot from") no() return end
        end
        -- Armed: the next click is the spot (G.onAbilityClick).
        A.armed = { def = d, slot = slot, rarity = rarity, prompt = prompt }
        mousePrompt = prompt
        mousePromptLock = 1
        playerSkillNbr = slot
        return
      end
      if not has_effect(d) then
        warn(tostring(d.id) .. " does nothing: it has no ordnance, vehicle, buff, reveal, heal, reinforce, place, volley or use")
        return
      end
      if effects(d, rarity) then done(d, slot, rarity) else no() end
    end

    -- The click after an ability is armed: its ordnance called in there, with its rarity's
    -- shots, and its other effects at the spot.
    local function on_click(g, x, y)
      local a = A.armed
      if not a or a.prompt ~= mousePrompt then return false end
      A.armed = nil
      local d = a.def
      local wx, wy = x + player.screenx, y + player.screeny
      local ok
      if d.ordnance then
        local G = _G.QM.Ordnance
        local copy = {}
        for k, v in pairs(g) do copy[k] = v end
        copy.shots = math.max(1, math.floor(grown(d, "shots", tonumber(g.shots) or 1, a.rarity)))
        ok = G.callIn(copy, wx, wy, nil)
        if ok then effects(d, a.rarity, wx, wy) end
      else
        ok = effects(d, a.rarity, wx, wy)
        if not ok then no(type(d.heal) == "table" and "No one to heal there" or nil) end
      end
      if ok then done(d, a.slot, a.rarity) end
      buttoned = 1
      mousePrompt = 0
      playerSkillNbr = 0
      return true
    end

    -- A game ability with no effect of a mod's: the game's own runs, refused once its uses are
    -- used up. When its timer starts (some start only after their click) the use is counted and
    -- its cooldown, sound and announce are put on.
    local function watch_game_uses(n, g)
      local name = "performPlayerSkill" .. n
      local cur = rawget(_G, name)
      if type(cur) ~= "function" or A.ours[cur] then return end
      g.orig = cur
      local f = function(slot, ...)
        local skill = _G.player and player.skill and player.skill[slot]
        if skill and (tonumber(skill.timer) or 0) <= 0 and (used_up(g) or short_of(g)) then return end
        return g.orig(slot, ...)
      end
      A.ours[f] = true
      _G[name] = f
      A.watching = true
    end

    local function own_cooldown(g)
      return tonumber(g.cooldown) or (type(g.per_rarity) == "table" and tonumber(g.per_rarity.cooldown))
    end

    -- Once a frame in a battle: a game ability's timer that has just started is one use.
    function A.watch()
      local p = _G.player
      if not A.watching or type(p) ~= "table" or p.gameState ~= 0 or type(p.skill) ~= "table" then return end
      A.timers = A.timers or {}
      for slot, skill in ipairs(p.skill) do
        local t = tonumber(skill.timer) or 0
        local was = A.timers[slot]
        local g = A.game[tonumber(skill.id)]
        if was ~= nil and was <= 0 and t > 0 and g and g.orig then
          if g.announce and type(anounceStuff) == "function" then anounceStuff(g.announce) end
          local sound = g.sound and rawget(_G, g.sound)
          if sound and sound.clone then sound:clone():play() end
          if own_cooldown(g) then
            t = math.max(0, grown(g, "cooldown", tonumber(g.cooldown) or t, skill.rarity))
            skill.timer = t
          end
          if tonumber(g.uses) then count_use(g) end
          pay(g)
        end
        A.timers[slot] = t
      end
    end

    -- Puts every ability where the game looks. The game loads its icons in love.load, after
    -- mods' code first runs, so this runs again later.
    function A.apply()
      keep_game_icons("playerSkillIcon", #A.GAME)
      for n, g in pairs(A.game) do
        if g.name then _G["skillText_" .. n] = g.name end
        if g.name or g.text then
          if g.oldText == nil then g.oldText = rawget(_G, "playerSkillText_" .. n) or false end
          local oname, otext
          if type(g.oldText) == "string" then oname, otext = g.oldText:match("^(.-):%s*(.*)$") end
          _G["playerSkillText_" .. n] = shown(g.name or oname, g.text or otext or (g.oldText or nil))
        end
        if g.icon_image then sized(g.icon_image, n, "playerSkillIcon") end
        local img = image_of(g)
        if img then _G["playerSkillIcon" .. n] = img end
        if has_effect(g) then
          local d = g
          local f = function(slot) return A.perform(d, slot) end
          A.ours[f] = true
          _G["performPlayerSkill" .. n] = f
        elseif tonumber(g.uses) or g.cost or own_cooldown(g) or g.sound or g.announce then
          watch_game_uses(n, g)
        end
      end
      for _, id in ipairs(A.order) do
        local d = A.defs[id]
        _G["skillText_" .. d.number] = d.name
        _G["playerSkillText_" .. d.number] = shown(d.name, d.text)
        if d.icon_image then sized(d.icon_image, d.number, "playerSkillIcon") end
        local img = image_of(d) or rawget(_G, "noSkill") or rawget(_G, "playerSkillIcon1")
        if img then _G["playerSkillIcon" .. d.number] = img end
        if not image_of(d) and d.icon and not d.warned then
          warn(id .. ": there is no image " .. tostring(d.icon) .. "; it shows a blank one")
          d.warned = true
        end
        local f = function(slot) return A.perform(d, slot) end
        A.ours[f] = true
        _G["performPlayerSkill" .. d.number] = f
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
        -- Uses are a battle's: a new one starts with all of them, one left and gone back to goes
        -- on. The game's clock may have counted a new battle's first second by now.
        if type(_G.player) == "table" and not E._resumed() then player.qmAbilityUses = nil end
        A.timers = nil
      end, "qm:abilities")
      if type(E.tick) == "function" and not A.tickWrapped then
        A.tickWrapped = true
        local tick = E.tick
        E.tick = function(...)
          local r = tick(...)
          if A.watching then pcall(A.watch) end
          return r
        end
      end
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
          if _G.QM.Data and _G.QM.Data.icon then _G.QM.Data.icon(k) end
          -- An ordnance id without a mod's name is this mod's own [[ordnance]] first.
          k.mod_id = mod_id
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
