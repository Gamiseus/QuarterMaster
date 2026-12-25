-- QuarterMaster: battle conditions (QM.Conditions)
-- A Campaign battle has three battle conditions, drawn by setNewBc from the game's 74
-- (player.bc[1..3].id), applied by affectBc (which asks checkBc(n) for each of them, as does
-- the game's code during the battle), reset by bcReset, and shown with conditionTitle_<n>,
-- conditionText_<n> and the image cond<n>. QM.Conditions adds conditions to that draw (each
-- with a number of its own from 100000 up, the same for the same id, so saves keep them),
-- changes or takes out the game's, weights the draw, and gives a condition what it does: the
-- effects of game conditions (like), buffs for a side, vehicle swaps while it holds, loot on the
-- ground and ordnance called in as the battle starts, and the event condition_start for Lua.
--   QM.Conditions.define(id, { title, text, icon = "<image>", weight = 1, like = { 4 },
--     buffs = { allied = "<buff>", axis = "<buff>", both = ... }, vehicle_swap = { tag = to },
--     loot = { { item = "loot_panzerFaust", count = 4, at = "start" } },
--     ordnance = { { id = "<ordnance id>", count = 2, at = "enemy", every = 60 | { 50, 80 },
--       first = 10, times = 5, by = "axis" } }, on_start = function() end,
--     sprites = { cloud1 = <Image> | { image = <Image>, size = { w, h } | scale | like,
--       offset, rotate, flip, draw_size } } })
--   A condition's sprites are shown in place of the game's images while it holds, sized and
--   placed as [sprites] does (at the size of the image they stand in for unless a size is given);
--   with two on one image, the later of the three wins. bcReset puts the game's back.
--   where = { modes, not_modes, steps, sectors, not_in } (QM.Where): in a Campaign it is drawn
--   only there; a sector's weight replaces its own, and "always" draws it ahead of the rest.
--   QM.Conditions.change("rainy_day" | 4, { title, text, icon, weight, remove = true, ... })
--   QM.Conditions.get("rainy_day" | 4 | id) -> a copy of its keys as they stand, or nil
--   QM.Conditions.set({ "night_op", "<mod id>:<key>", ... }) -> true: a battle that runs in the
--   Campaign or a mod's mode has these from now on, any number. Numbers, night and weather follow
--   (C.MIDWAY); what a game condition lays out at the start of a battle neither comes nor goes. A
--   mod's new one begins as at the start of a battle; one that goes sends condition_end(id, number).
--   QM.Conditions.drawn() -> the ids now drawn, QM.Conditions.holds(id), QM.Conditions.GAME
--   Three more keys while it holds: bc_mods = { allies_speed = 10, night = 1, ... } adds to the
--   game's battle-condition numbers (player.bcMod*, C.BC_MODS); darkness = 0..1 draws the
--   battle dark (1 as the game's night); blocks = { "artillery", ... } (the Allies') or
--   { allied = {..}, axis = {..}, both = {..} } refuses those call-ins (C.CALL_INS).
--   place = { { object, count, at, ... } } puts objects on the map as the battle starts (QM.Map).
--   objective = { kind, target, ... } is what the squad has to do in its battle (QM.Objectives).
--   QM.Conditions.refuses(kind, side) says whether one is refused now.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Conditions then
    local C = { defs = {}, byNumber = {}, game = {}, order = {}, likes = {}, swapped = {},
    }
    _G.QM.Conditions = C

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Conditions", tostring(msg)) else print("[QM][Conditions] " .. tostring(msg)) end
    end

    C.GAME = {
      "violence_of_action", "uphill_battle", "highground", "rainy_day", "open_warfare", "barrage",
      "replacements", "dug_in", "pinch_maneuver", "warm_meal", "k_rations", "cold_day",
      "heavy_clouds", "surprise_attack", "stray_cat", "day_of_defeat", "hail_mary",
      "tactical_opportunity", "eastern_front_veterans", "failing_industry", "new_gear",
      "well_rested", "known_ground", "hasty_prep", "reinforced_positions", "scattered_positions",
      "air_superiority", "last_of_the_luftwaffe", "on_site_acquisition", "pin_up",
      "deadly_overwatch", "motorized_infantry", "eyes_in_the_sky", "iron_wall", "rough_times",
      "fresh_run", "industrialism", "voluntold", "standardization", "wirecutters", "good_coffee",
      "forced_march", "no_mans_land", "achtung_minen", "old_maps", "new_maps", "sickness",
      "panzer_grenadier", "gerhardts_pressure", "earned_trust", "hard_case", "master_sniper",
      "drop_zone", "compromised_lines", "night_op", "the_crucible", "h_hour", "fight_of_the_titans",
      "tank_hunters", "gravy_train", "secondary_duties", "no_brief", "butter_bar", "rat_nest",
      "partisan", "link_up", "maverick", "tiger_hunt", "tip_of_the_spear", "rear_echellon",
      "boys_club", "killzones", "a_bridge_too_far", "vultures_nest",
    }
    C.GAME_NUMBER = {}
    for i, name in ipairs(C.GAME) do C.GAME_NUMBER[name] = i end
    C.FIRST = 100000
    C.NONE = C.FIRST - 1   -- an empty card, for a draw with fewer than three to draw from
    C.PLACES = { start = true, front = true, enemy = true, anywhere = true }

    local function number_for(id)
      local h = 5381
      for i = 1, #id do h = (h * 33 + id:byte(i)) % 900000 end
      local n = C.FIRST + h
      while C.byNumber[n] and C.byNumber[n].id ~= id do n = n + 1 end
      return n
    end

    function C.number(id)
      if type(id) == "number" then return id end
      if C.GAME_NUMBER[id] then return C.GAME_NUMBER[id] end
      local d = C.defs[id]
      return d and d.number or nil
    end

    local function random(n)
      if type(rawget(_G, "randNbr")) == "function" then return randNbr(n) end
      return math.random(1, n)
    end

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      rawset(_G, name, make(rawget(_G, name)))
    end

    local KEYS = { "title", "text", "icon", "icon_image", "weight", "remove", "buffs", "vehicle_swap",
      "loot", "ordnance", "on_start", "mod_id", "sprites", "where", "bc_mods", "darkness", "blocks", "place", "objective", "not_with" }

    -- The game's battle-condition numbers a condition can add to: name -> { field, flag }.
    C.BC_MODS = {
      allies_speed = { "bcModAlliesSpeed", false },
      axis_speed = { "bcModAxisSpeed", false },
      allies_detect = { "bcModAlliesDetect", false },
      axis_detect = { "bcModAxisDetect", false },
      allies_jam = { "bcModAlliesJam", false },
      axis_jam = { "bcModAxisJam", false },
      allies_burst_length = { "bcModAlliesBurstLength", false },
      axis_burst_length = { "bcModAxisBurstLength", false },
      allies_surprised = { "bcModAlliesSurprised", false },
      axis_surprised = { "bcModAxisSurprised", false },
      allies_morale_regen = { "bcModAlliesMoraleRegen", false },
      allies_morale_buff = { "bcModAlliesMoraleBuff", false },
      allies_max_health = { "bcModAlliesMaxHealth", false },
      axis_max_health = { "bcModAxisMaxHealth", false },
      allies_hp_bonus = { "bcModAlliesHpBonus", false },
      axis_skill = { "bcModAxisSkill", false },
      axis_troop_bonus = { "bcModAxisTroopBonus", false },
      allies_no_air = { "bcModAlliesNoAir", false },
      axis_no_air = { "bcModAxisNoAir", false },
      axis_air_repeat = { "bcModAxisAirRepeat", false },
      axis_no_gear = { "bcModAxisNoGear", false },
      allies_traverse = { "bcModAlliesTraverse", false },
      axis_traverse = { "bcModAxisTraverse", false },
      arty = { "bcModArty", false },
      spawn_fj = { "bcModSpawnFJ", false },
      spawn_jagers = { "bcModSpawnJagers", false },
      spawn_haltrack_on_death = { "bcModSpawnHaltrackOnDeath", false },
      gravy = { "bcModGravy", false },
      partisan = { "bcModPartisan", false },
      replacement = { "bcModReplacement", false },
      field_increase = { "bcModfieldIncrease", false },
      team_cap = { "bcModTeamCap", false },
      time_cap = { "bcModTimeCap", false },
      xp_gift = { "bcModXpGift", false },
      extra_item = { "bcModExtraItem", false },
      voluntold = { "bcModVoluntold", false },
      master_sniper = { "bcModMasterSniper", false },
      spear_tip = { "bcModSpearTip", false },
      rear_gear = { "bcModRearGear", false },
      pak88 = { "bcMod88", false },
      pak40 = { "bcModPak40", false },
      pak36 = { "bcModPak36", false },
      jeep = { "bcModJeep", false },
      stuart = { "bcModStuart", false },
      mine = { "bcModMine", false },
      uxo = { "bcModUXO", false },
      fort = { "bcModFort", false },
      flag_all_enemies = { "bcModFlagAllEnemies", false },
      night = { "bcModNight", true },
      rain = { "bcModRain", true },
      dark_clouds = { "bcModDarkClouds", true },
      blind = { "bcModBlind", true },
      assault = { "bcModAssault", true },
      last_stand = { "bcModLastStand", true },
      brandies = { "bcModBrandies", true },
      escort = { "bcModEscort", true },
      link = { "bcModLink", true },
      supply = { "bcModSupply", true },
      titan = { "bcModTitan", true },
      tiger_fight = { "bcModTigerFight", true },
      tank_hunter = { "bcModTankHunter", true },
      maverick = { "bcModMaverick", true },
      standard = { "bcModStandard", true },
      start_boys = { "bcModStartBoys", true },
      start_gun_crate = { "bcModStartGunCrate", true },
      wire_cutter = { "bcModWireCutter", true },
    }

    -- Call-ins a condition can refuse, and the game functions that bring each in, by side.
    -- (The Allies' armour comes only from abilities, refused where the ability is used.)
    C.CALL_INS = {
      artillery = { allied = { "alliedArtyPrefire", "heavyMortars", "precisionStrike", "alliedSmokePrefire",
        "alliedWPPrefire", "preAirBurst" }, axis = { "germanArtyPrefire" } },
      airstrike = { allied = { "alliedStrafe", "alliedBomb", "b17Run", "p38Strike", "p47Strafe",
        "alliedAirborneDrop", "alliedAirSup" }, axis = { "axisStrafe", "stukaStrafe", "axisFJDrop",
        "axisPropaganda", "me262Strike" } },
      spotter = { allied = { "alliedObserve" }, axis = { "axisObserve" } },
      supply = { allied = { "alliedCargoDrop" }, axis = {} },
      armour = { allied = {}, axis = { "radioProceedures" } },
    }
    -- The game's abilities that are call-ins, by kind.
    C.ABILITY_KINDS = {
      strategic_bombing = "airstrike", p38 = "airstrike", p47 = "airstrike", para_drop = "airstrike",
      mortars = "artillery", precision_strike = "artillery", smoke_screen = "artillery",
      wp_barrage = "artillery", airburst = "artillery", land_mattress = "artillery", howitzer = "artillery",
      supply_drop = "supply", spotter_plane = "spotter",
      sherman = "armour", greyhound = "armour", anti_tank_support = "armour", m10 = "armour",
      meat_grinder = "armour", ht105 = "armour", priest = "armour", churchill = "armour",
    }
    C.REFUSED = {
      artillery = "Artillery cancelled due to battle conditions!!",
      spotter = "Spotter plane cancelled due to battle conditions!!",
      supply = "Supply drop cancelled due to battle conditions!!",
      armour = "Armour cancelled due to battle conditions!!",
    }

    -- blocks as each side's list: a list is the Allies'; both goes to each.
    local function sides_of(b, id)
      if type(b) ~= "table" then return nil end
      local out = {}
      local function add(side, list)
        if type(list) ~= "table" then return end
        out[side] = out[side] or {}
        for _, k in ipairs(list) do
          if C.CALL_INS[k] then out[side][#out[side] + 1] = k
          else warn(tostring(id) .. ": blocks " .. tostring(k) .. " is not artillery, airstrike, spotter, supply or armour") end
        end
      end
      if b[1] ~= nil then add("allied", b) end
      add("allied", b.allied)
      add("axis", b.axis)
      add("allied", b.both)
      add("axis", b.both)
      return out
    end

    local function copy_keys(src, d)
      for _, k in ipairs(KEYS) do
        if src[k] ~= nil then d[k] = src[k] end
      end
      if src.blocks ~= nil then d.blocks = sides_of(src.blocks, d.id) C.any_blocks = true end
      if type(src.place) == "table" then
        local M = _G.QM and _G.QM.Map
        d.place = M and M.prepare and M.prepare(src.place, d.id) or src.place
      end
      if src.bc_mods ~= nil then
        local m = {}
        for name, v in pairs(type(src.bc_mods) == "table" and src.bc_mods or {}) do
          if C.BC_MODS[name] and type(v) == "number" then m[name] = v
          else warn(tostring(d.id) .. ": bc_mods " .. tostring(name) .. " is not one of the game's numbers; left out") end
        end
        d.bc_mods = m
      end
      if src.darkness ~= nil then
        local v = tonumber(src.darkness)
        d.darkness = v and math.max(0, math.min(1, v)) or nil
      end
      if d.weight ~= nil then d.weight = tonumber(d.weight) end
      if src.like ~= nil then
        local list = type(src.like) == "table" and src.like or { src.like }
        d.like = {}
        for _, l in ipairs(list) do
          local n = C.number(l)
          if n and n >= 1 and n <= #C.GAME then d.like[#d.like + 1] = n else warn("like: " .. tostring(l) .. " is not one of the game's conditions") end
        end
      end
    end

    function C.define(id, keys)
      if type(id) ~= "string" or id == "" then warn("define: a condition needs an id") return nil end
      keys = keys or {}
      if C.GAME_NUMBER[id] then return C.change(id, keys) end
      local d = C.defs[id]
      if not d then
        d = { id = id, number = number_for(id) }
        C.defs[id] = d
        C.byNumber[d.number] = d
        C.order[#C.order + 1] = id
      end
      copy_keys(keys, d)
      if not d.title then warn(id .. ": a condition needs a title") d.title = id end
      C.changed()
      return d.number
    end

    function C.change(which, keys)
      local n = C.number(which)
      if not n or n < 1 or n > #C.GAME then warn("change: " .. tostring(which) .. " is not one of the game's conditions") return nil end
      local g = C.game[n] or { number = n, id = C.GAME[n] }
      C.game[n] = g
      copy_keys(keys or {}, g)
      C.changed()
      return n
    end

    -- A copy of a condition's keys as they stand now: one of the game's with what mods changed,
    -- or a mod's own. Tables are copied, so a mod can scale a value and change it back in.
    local function copied(v, seen)
      if type(v) ~= "table" then return v end
      seen = seen or {}
      if seen[v] then return seen[v] end
      local out = {}
      seen[v] = out
      for k, x in pairs(v) do
        if k ~= "__qm" then out[k] = copied(x, seen) end   -- QM.Where's compiled form
      end
      return out
    end

    function C.get(which)
      local n = C.number(which)
      if not n then return nil end
      local d = C.byNumber[n] or C.game[n]
      if d then return copied(d) end
      if n >= 1 and n <= #C.GAME then return { id = C.GAME[n], number = n } end
      return nil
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

    local function empty_card()
      if rawget(_G, "cond" .. C.NONE) then return end
      _G["conditionTitle_" .. C.NONE], _G["conditionText_" .. C.NONE] = "", ""
      local ok, img = pcall(function() return love.graphics.newImage(love.image.newImageData(100, 100)) end)
      _G["cond" .. C.NONE] = ok and img or rawget(_G, "cond1")
    end

    -- Puts every condition where the game looks. The game loads its images in love.load,
    -- after mods' code first runs, so this runs again later.
    function C.apply()
      empty_card()
      keep_game_icons("cond", #C.GAME)
      for n, g in pairs(C.game) do
        if g.title then _G["conditionTitle_" .. n] = g.title end
        if g.text then _G["conditionText_" .. n] = g.text end
        if g.icon_image then sized(g.icon_image, n, "cond") end
        local img = image_of(g)
        if img then _G["cond" .. n] = img end
      end
      for _, id in ipairs(C.order) do
        local d = C.defs[id]
        _G["conditionTitle_" .. d.number] = d.title
        _G["conditionText_" .. d.number] = d.text or ""
        if d.icon_image then sized(d.icon_image, d.number, "cond") end
        local img = image_of(d) or rawget(_G, "cond1")
        if img then _G["cond" .. d.number] = img end
        if not image_of(d) and d.icon and not d.warned then
          warn(id .. ": there is no image " .. tostring(d.icon) .. "; it shows the game's first condition's")
          d.warned = true
        end
      end
    end

    -- The conditions drawn now: their entries (a mod's, or a game one's changes) and numbers.
    function C.drawn()
      local out = {}
      local bc = _G.player and player.bc
      -- Three, or more in a mode's battle or after set. The game's code asks about the first three;
      -- its own conditions past them act through likes (refresh).
      for i = 1, type(bc) == "table" and #bc or 0 do
        local n = type(bc[i]) == "table" and tonumber(bc[i].id) or nil
        -- 0: a battle of a mod's mode with fewer than three.
        if n and n > 0 and n ~= C.NONE then
          local d = C.byNumber[n]
          out[#out + 1] = { id = d and d.id or C.GAME[n] or n, number = n, def = d or C.game[n], at = i }
        end
      end
      return out
    end

    function C.holds(id)
      local n = C.number(id)
      for _, e in ipairs(C.drawn()) do
        if e.number == n then return true end
      end
      return false
    end

    -- The game conditions whose effects the drawn ones have (like).
    function C.refresh()
      C.likes = {}
      for _, e in ipairs(C.drawn()) do
        local d = C.byNumber[e.number]
        for _, n in ipairs(d and d.like or {}) do C.likes[n] = true end
        if e.at > 3 and e.number <= #C.GAME then C.likes[e.number] = true end
      end
    end

    -- The draw: three different conditions by weight, with the game's own rules (no Violence
    -- of Action on the beach: Warm Meal; Tip of the Spear or Rear Echelon by how the Campaign
    -- stands).
    function C.draw()
      local picks, used = {}, {}
      local p = _G.player or {}
      local W = _G.QM and _G.QM.Where
      local campaign = W and W.campaign()
      -- The game's rules for a pick: no Violence of Action on the beach (Warm Meal), and Tip of
      -- the Spear or Rear Echelon by how the Campaign stands.
      local function rule(n)
        if n == 1 and tonumber(p.gainz) == 1 then n = 10 end
        if n == 69 or n == 70 then
          n = ((tonumber(p.gainz) or 0) - (tonumber(p.dayz) or 0) >= 0) and 69 or 70
        end
        return n
      end
      -- Where it may be drawn: nil (not here), true, "always", or a weight here.
      local function here(d)
        if not W or not d or d.where == nil then return true end
        return W.check(d.where, nil, true)
      end
      -- Always drawn here, ahead of the rest: game conditions a mod changed, then new ones, in
      -- the order they were made.
      local always = {}
      -- What a condition weighs here: 0 where it is not to be drawn ("always" ones were before).
      local function weighs(d)
        if d and d.remove then return 0 end
        local h = here(d)
        if h == nil then return 0 elseif type(h) == "number" then return h end
        return (d and d.weight) or 1
      end
      -- One the game's rules turn into another is out where that other is.
      local function turns_into_none(n)
        local m = rule(n)
        return m ~= n and here(C.game[m]) ~= "always" and weighs(C.game[m]) <= 0
      end
      for n = 1, #C.GAME do
        local d = C.game[n]
        if d and not d.remove and here(d) == "always" and not turns_into_none(n) then always[#always + 1] = n end
      end
      for _, id in ipairs(C.order) do
        local d = C.defs[id]
        if not d.remove and here(d) == "always" then always[#always + 1] = d.number end
      end
      for _, n in ipairs(always) do
        if #picks >= 3 then break end
        local m = rule(n)
        if not used[m] then
          used[m] = true
          picks[#picks + 1] = m
        end
      end
      -- Two conditions where either names the other in not_with are never on one card.
      local function def_of(n)
        if n >= 1 and n <= #C.GAME then return C.game[n] end
        return C.byNumber[n]
      end
      local function names(d, other)
        if type(d) ~= "table" or type(d.not_with) ~= "table" then return false end
        for _, name in ipairs(d.not_with) do
          name = tostring(name)
          local m = C.number(name)
          if not m and d.mod_id and not name:find(":", 1, true) then m = C.number(d.mod_id .. ":" .. name) end
          if m == other then return true end
        end
        return false
      end
      local function clashes(n)
        for _, m in ipairs(picks) do
          if names(def_of(n), m) or names(def_of(m), n) then return true end
        end
        return false
      end
      for i = #picks + 1, 3 do
        -- A pick the game's rules turn into one already drawn is out for this card.
        local blocked = {}
        for _ = 1, 80 do
          local pool, total = {}, 0
          local function add(n, d)
            local w = here(d) == "always" and 0 or weighs(d)
            if turns_into_none(n) then w = 0 end
            if w > 0 and not used[n] and not blocked[n] and not clashes(n) then pool[#pool + 1] = { n, w } total = total + w end
          end
          for n = 1, #C.GAME do add(n, C.game[n]) end
          for _, id in ipairs(C.order) do add(C.defs[id].number, C.defs[id]) end
          if total <= 0 then break end
          local rnd = (_G.love and love.math and love.math.random) and love.math.random() or math.random()
          local r, n = rnd * total, pool[#pool][1]
          for _, e in ipairs(pool) do
            r = r - e[2]
            if r <= 0 then n = e[1] break end
          end
          local drawn = n
          n = rule(n)
          if not used[n] then
            used[n] = true
            picks[i] = n
            break
          end
          blocked[drawn] = true
        end
      end
      return picks
    end

    -- The drawn conditions, in a Campaign battle (the only one with conditions).
    -- The Campaign: game type 0, not Mazocore (its profile has `mazocore`; it builds its terrain
    -- with the game's builders on a scratch profile, under __qm_in_mazocore).
    local function in_campaign(p)
      return type(p) == "table" and p.gameType == 0 and type(p.mazocore) ~= "table"
        and not rawget(_G, "__qm_in_mazocore")
    end

    local function held()
      local p = _G.player
      if not in_campaign(p) then return {} end
      return C.drawn()
    end

    -- bc_mods: each number the drawn conditions add, added once. What is added is kept in the
    -- save (player.qmBcAdded), so a battle started again or a save loaded adds nothing more,
    -- and bcReset clears it with the game's numbers. A flag is set, not added. A number the game
    -- uses up as the battle starts (a morale gift, guns on the map) is not given back.
    local function wanted()
      local want, flags = {}, {}
      for _, e in ipairs(held()) do
        for name, v in pairs(e.def and e.def.bc_mods or {}) do
          local m = C.BC_MODS[name]
          if m then
            if m[2] then flags[m[1]] = v else want[m[1]] = (want[m[1]] or 0) + v end
          end
        end
      end
      return want, flags
    end
    function C.hold_numbers()
      local p = _G.player
      if type(p) ~= "table" then return end
      local want, flags = wanted()
      local added = type(p.qmBcAdded) == "table" and p.qmBcAdded or {}
      for field, v in pairs(want) do
        local d = v - (tonumber(added[field]) or 0)
        if d ~= 0 then p[field] = (tonumber(p[field]) or 0) + d end
      end
      for field, v in pairs(flags) do
        if added[field] == nil then p[field] = v end
        want[field] = v
      end
      p.qmBcAdded = next(want) and want or nil
    end

    -- darkness: the darkest drawn condition's, or none.
    function C.hold_darkness()
      local dark = nil
      for _, e in ipairs(held()) do
        local v = e.def and tonumber(e.def.darkness)
        if v then dark = math.max(dark or 0, v) end
      end
      C.darkness = dark
    end

    -- The game's night drawing asks these (a patch where it draws the night sky and where fires
    -- light it): drawn when the game's night is on or a condition's darkness is above 0, at
    -- the condition's strength.
    _G.__qm_night = function(on)
      local d = C.darkness
      return on or (d ~= nil and d > 0)
    end
    _G.__qm_night_strength = function()
      return C.darkness or 1
    end

    -- The drawn condition that refuses a call-in of kind for side ("allied" unless given).
    function C.refuses(kind, side)
      side = side or "allied"
      for _, e in ipairs(held()) do
        local b = e.def and e.def.blocks
        for _, k in ipairs(b and b[side] or {}) do
          if k == kind then return e end
        end
      end
      return false
    end

    -- Tells the player a call-in was refused: once in a few seconds, unless he asked for it.
    local told = {}
    function C.refuse(kind, asked)
      local now = (_G.love and love.timer and love.timer.getTime) and love.timer.getTime() or os.clock()
      if not asked and told[kind] and now - told[kind] < 5 then return end
      told[kind] = now
      local text = kind == "airstrike" and rawget(_G, "noAirTxt") or C.REFUSED[kind]
      if text and type(rawget(_G, "anounceStuff")) == "function" then pcall(anounceStuff, text) end
      local snd = rawget(_G, "counterIntelBuff")
      if snd and snd.clone then pcall(function() snd:clone():play() end) end
    end

    -- A player ability's call-in kind: the game's by name, a mod's by its ordnance or vehicle.
    function C.ability_kind(n)
      local A = _G.QM and _G.QM.Abilities
      if not A or not n then return nil end
      if A.GAME and A.GAME[n] then return C.ABILITY_KINDS[A.GAME[n]] end
      local d = A.byNumber and A.byNumber[n]
      if not d then return nil end
      if d.vehicle then return "armour" end
      local G = _G.QM and _G.QM.Ordnance
      local g = d.ordnance and G and G.find and G.find(d.ordnance, d.mod_id)
      return g and C.ORDNANCE_KINDS[g.kind] or nil
    end
    C.ORDNANCE_KINDS = { artillery = "artillery", mortar = "artillery", airstrike = "airstrike", drop = "supply",
      loiter = "airstrike", lands = "airstrike" }

    -- The game functions behind each call-in and the player's ability buttons, wrapped once a
    -- condition blocks something.
    function C.wrap_blocks()
      if C.wrapped_blocks or not C.any_blocks then return end
      if type(rawget(_G, "playerSkillClick")) ~= "function" then return end
      C.wrapped_blocks = true
      for kind, sides in pairs(C.CALL_INS) do
        for side, names in pairs(sides) do
          for _, name in ipairs(names) do
            if type(rawget(_G, name)) == "function" then
              wrap(name, function(orig) return function(...)
                if C.refuses(kind, side) then C.refuse(kind) return nil end
                return orig(...)
              end end)
            end
          end
        end
      end
      wrap("playerSkillClick", function(orig) return function(nbr, ...)
        local p = _G.player
        local s = p and p.landed == 1 and type(p.skill) == "table" and p.skill[nbr]
        local kind = s and (tonumber(s.timer) or 0) <= 0 and C.ability_kind(tonumber(s.id))
        if kind and C.refuses(kind, "allied") then
          C.refuse(kind, true)
          buttoned = 1
          return
        end
        return orig(nbr, ...)
      end end)
    end

    -- Vehicle swaps and images while a condition holds; what was there before is put back at
    -- bcReset.
    function C.release()
      local V = _G.QM and _G.QM.Vehicles
      if V and V.swaps then
        for tag, before in pairs(C.swapped) do V.swaps[tag] = before or nil end
      end
      C.swapped = {}
      local I = _G.QM and _G.QM.Images
      if I then I.release("conditions") end
      C.gen = (C.gen or 0) + 1
      C.darkness = nil
    end

    -- The drawn conditions' images, through QM.Images (over a Campaign map's): with two on one
    -- image, the later condition's.
    local function hold_images()
      local I = _G.QM and _G.QM.Images
      if not I then return end
      I.release("conditions")
      for _, e in ipairs(held()) do
        I.hold_all("conditions", I.LAYERS.conditions, e.def and e.def.sprites)
      end
    end

    local function hold_swaps()
      local V = _G.QM and _G.QM.Vehicles
      if not V or not V.swap then return end
      for _, e in ipairs(held()) do
        local d = e.def
        for tag, to in pairs(d and d.vehicle_swap or {}) do
          if C.swapped[tag] == nil then C.swapped[tag] = V.swaps[tag] or false end
          V.swap(tag, to)
        end
      end
    end

    -- What the drawn conditions hold (swaps and images), again: the game sets its own effects
    -- in affectBc as it draws them, and keeps them in a save, which ours are not.
    function C.hold()
      hold_swaps()
      hold_images()
      C.hold_numbers()
      C.hold_darkness()
    end

    -- Held buffs: a drawn condition's buffs for each side.
    local function holder(dude, out)
      for _, e in ipairs(held()) do
        local d = C.byNumber[e.number] or C.game[e.number]
        if d and d.buffs then
          local b = d.buffs[dude.faction] or d.buffs.both
          if b then out[b] = true end
        end
      end
    end

    function C.wrap()
      C.wrap_blocks()
      if C.wrapped or type(rawget(_G, "setNewBc")) ~= "function" then return end
      C.wrapped = true
      wrap("setNewBc", function(orig) return function(...)
        local r = orig(...)
        C.apply()
        local picks = C.draw()
        if type(_G.player) == "table" and type(player.bc) == "table" then
          for i = #player.bc, 4, -1 do player.bc[i] = nil end
          for i = 1, 3 do player.bc[i] = { id = picks[i] or C.NONE } end
        end
        C.refresh()
        return r
      end end)
      if type(rawget(_G, "checkBc")) == "function" then
        wrap("checkBc", function(orig) return function(nbr, ...)
          if orig(nbr, ...) then return true end
          return C.likes[nbr] == true and in_campaign(_G.player)
        end end)
      end
      if type(rawget(_G, "checkViolence")) == "function" then
        wrap("checkViolence", function(orig) return function(...)
          if orig(...) then return true end
          return C.likes[1] == true and in_campaign(_G.player) or false
        end end)
      end
      if type(rawget(_G, "affectBc")) == "function" then
        wrap("affectBc", function(orig)
          C.game_affect = orig
          return function(...)
          C.refresh()
          local r = orig(...)
          C.hold()
          return r
        end end)
      end
      -- The game marks a German it gave axis_max_health with the Allies' number, so without one
      -- he got it again at every retry.
      if type(rawget(_G, "menu_goButton")) == "function" then
        wrap("menu_goButton", function(orig) return function(...)
          local r = orig(...)
          local p = _G.player
          local n = type(p) == "table" and tonumber(p.bcModAxisMaxHealth) or 0
          for _, d in ipairs(n ~= 0 and p.deployedTroops or {}) do
            if d.faction == "axis" and d.bcHealthMaxAffected == 0 then d.bcHealthMaxAffected = n end
          end
          return r
        end end)
      end
      if type(rawget(_G, "bcReset")) == "function" then
        wrap("bcReset", function(orig) return function(...)
          C.release()
          local r = orig(...)
          if type(_G.player) == "table" then player.qmBcAdded = nil player.qmLootLaid = nil end
          return r
        end end)
      end
    end

    function C.changed()
      C.active = true
      C.apply()
      C.wrap()
      local any_buff = false
      for _, d in pairs(C.defs) do if d.buffs and next(d.buffs) then any_buff = true end end
      for _, g in pairs(C.game) do if g.buffs and next(g.buffs) then any_buff = true end end
      local B = _G.QM and _G.QM.Buffs
      if any_buff and B and B.hold_with and not C.holding then
        C.holding = true
        B.hold_with(holder)
      end
    end

    -- Conditions are used without one being defined: what else puts the wrappers in.
    function C.use()
      C.active = true
      C.apply()
      C.wrap()
    end

    -- Where a condition's loot lies and its ordnance lands. by: whose it is ("allied", the
    -- default, or "axis"); squad is around a soldier of the other side, the one fired on.
    -- On the game's map y stays 50..700, the band it scatters its own props in; on a taller
    -- one it is near the squad, or anywhere down to 20 from the edge for squad.
    function C.place(at, by)
      local p = _G.player or {}
      local finish = tonumber(p.endLine) or 3000
      local y = 50 + random(650)
      local height = type(__qm_h) == "function" and __qm_h() or 720
      if height > 720 then y = __qm_y(720) end
      if at == "squad" then
        local side = (by == "axis") and "allied" or "axis"
        local list = {}
        for _, d in ipairs(p.deployedTroops or {}) do
          if d.faction == side and d.death ~= 1 and (tonumber(d.health) or 0) > 10 then list[#list + 1] = d end
        end
        if #list > 0 then
          local d = list[random(#list)]
          local sy = (tonumber(d.y) or 0) + random(160) - 80
          return (tonumber(d.x) or 0) + random(160) - 80, math.max(50, math.min(height - 20, sy))
        end
        at = "front"
      end
      if at == "line" then
        local front = type(rawget(_G, "alliedFrontLine")) == "function" and alliedFrontLine() or 600
        return front + random(100) - 50, y
      end
      if at == "middle" then return math.floor(finish * 0.5) + random(400) - 200, y end
      if at == "front" then
        local front = type(rawget(_G, "alliedFrontLine")) == "function" and alliedFrontLine() or 600
        return front + random(400) - 200, y
      elseif at == "enemy" then
        return math.floor(finish * 0.5) + random(math.max(1, math.floor(finish * 0.4))), y
      elseif at == "anywhere" then
        return 200 + random(math.max(1, finish - 400)), y
      end
      return 100 + random(300), y
    end

    -- Call-ins through the battle: every seconds (or a random wait from { min, max }), first
    -- seconds before the first, at most times. They stop when the conditions are reset (C.gen
    -- moves on) and when the battle ends.
    C.gen = 0
    local function wait(s)
      if type(s) == "table" then
        local a = tonumber(s[1]) or 60
        local b = tonumber(s[2]) or a
        local r = (_G.love and love.math and love.math.random) and love.math.random() or math.random()
        return a + (b - a) * r
      end
      return tonumber(s) or 60
    end
    function C.repeating(g, o)
      local G = _G.QM and _G.QM.Ordnance
      if not G or not G.after then return end
      if not G.queueInstalled and G.install then G.install() end
      local gen, left = C.gen, tonumber(o.times)
      local function fire()
        if gen ~= C.gen then return end
        for _ = 1, math.max(1, tonumber(o.count) or 1) do
          local x, y = C.place(o.at or "enemy", o.by)
          G.callIn(g, x, y, nil, o.by)
        end
        if left then
          left = left - 1
          if left <= 0 then return end
        end
        G.after(wait(o.every), fire)
      end
      G.after(o.first ~= nil and (tonumber(o.first) or 0) or wait(o.every), fire)
    end

    -- What one condition does as it begins. lay: its loot too. again: it has begun before in this
    -- battle, so only the call-ins that come round again are started anew.
    local function begin(e, lay, again)
      local G = _G.QM and _G.QM.Ordnance
      local E = _G.QM and _G.QM.Events
      local d = e.def
      if d then
        for _, l in ipairs(lay and d.loot or {}) do
          for _ = 1, math.max(1, tonumber(l.count) or 1) do
            local x, y = C.place(l.at)
            if type(rawget(_G, "createLootByName")) == "function" then
              createLootByName(l.item, x, y)
              local list = _G.player.lootables
              if type(list) == "table" and list[#list] then list[#list].life = 999 end
            end
          end
        end
        for _, o in ipairs(d.ordnance or {}) do
          local g = G and G.find and G.find(o.id, d.mod_id)
          if g and o.every ~= nil then
            C.repeating(g, o)
          elseif g and not again then
            for _ = 1, math.max(1, tonumber(o.count) or 1) do
              local x, y = C.place(o.at or "enemy", o.by)
              G.callIn(g, x, y, nil, o.by)
            end
          elseif not g then
            warn(tostring(d.id) .. ": there is no ordnance " .. tostring(o.id))
          end
        end
        if again then return end
        local M = _G.QM and _G.QM.Map
        if type(d.place) == "table" and M and M.place_list then
          local id = "condition:" .. tostring(e.id)
          if #M.objects({ placed = id }) == 0 then M.place_list(d.place, { id = id, by = "allied", side = "allied" }) end
        end
        local O = _G.QM and _G.QM.Objectives
        if type(d.objective) == "table" and O and O.begin then
          local def = {}
          for k, v in pairs(d.objective) do def[k] = v end
          def.title = def.title or d.title
          O.begin(def, tostring(e.id))
        end
        if type(d.on_start) == "function" then
          local ok, err = pcall(d.on_start)
          if not ok then warn(tostring(d.id) .. ": on_start failed: " .. tostring(err)) end
        end
      end
      if not again and E and E.emit then E.emit("condition_start", e.id, e.number) end
    end

    -- The battle has started: each drawn condition's loot and call-ins, and condition_start.
    -- Loot is laid once for a draw, as the game's start gun crate is: a mission retried after a
    -- retreat keeps its conditions and the loot still on the map. The mark is in the save, and
    -- bcReset clears it.
    function C.start()
      local p = _G.player
      if not in_campaign(p) or type(p.bc) ~= "table" then return end
      C.refresh()
      local lay = not p.qmLootLaid
      p.qmLootLaid = true
      for _, e in ipairs(C.drawn()) do begin(e, lay) end
    end

    -- The numbers that act all through a battle, so conditions can bring and take them while one
    -- runs; true: a switch. The rest the game reads as a battle starts or ends.
    C.MIDWAY = { bcModNight = true, bcModRain = true, bcModDarkClouds = true, bcModTankHunter = true }
    for _, name in ipairs({ "allies_speed", "axis_speed", "allies_detect", "axis_detect", "allies_jam", "axis_jam",
      "allies_burst_length", "axis_burst_length", "allies_surprised", "axis_surprised", "allies_morale_regen",
      "axis_troop_bonus", "allies_no_air", "axis_no_air", "axis_air_repeat", "axis_no_gear", "allies_traverse",
      "axis_traverse", "arty", "spawn_fj", "spawn_jagers", "spawn_haltrack_on_death", "gravy", "partisan", "replacement" }) do
      C.MIDWAY[C.BC_MODS[name][1]] = false
    end
    -- What the conditions of now make of them, worked out by the game on a profile of nothing.
    local function midway_numbers()
      local p, own = _G.player, {}
      local scratch = setmetatable(own, { __index = function(_, k)
        if type(k) == "string" and k:match("^bc%a") then return 0 end
        return p[k]
      end })
      rawset(_G, "player", scratch)
      local ok, err = pcall(C.game_affect or function() end)
      rawset(_G, "player", p)
      if not ok then warn("set: " .. tostring(err)) end
      local want, flags = wanted()
      local out = {}
      for field, switch in pairs(C.MIDWAY) do
        local v = tonumber(rawget(own, field)) or 0
        out[field] = switch and math.max(v, flags[field] or 0) or v + (want[field] or 0)
      end
      return out
    end

    -- What the game sets up for night and weather as a battle starts (preGameAdmin, menu_goButton).
    local function sound(name, on)
      local s = rawget(_G, name)
      if not s then return end
      if on and not s:isPlaying() then s:play() elseif not on then s:stop() end
    end
    local function follow_sky(p, before)
      local function turned(field) return (before[field] or 0) ~= (p[field] or 0) end
      local much = tonumber(p.option_maxParticles) or 1
      if turned("bcModNight") then
        local night, step = p.bcModNight > 0, tonumber(p.gainz) or 0
        sound("nightBgSound", night)
        sound(step > 231 and step < 268 and "cologneBGSound" or "bgSound", not night)
        -- By night the game holds counter-attacks back with this; Mazocore's dawn frees them so.
        if not night and (tonumber(p.immobility) or 0) < -9000 then p.immobility = -180 end
      end
      if turned("bcModRain") then
        sound("rainSound", p.bcModRain > 0)
        p.rainParticles = {}
        for i = 1, p.bcModRain > 0 and 10 + much * 50 or 0 do
          p.rainParticles[i] = { frame = random(11), x = (p.screenx or 0) + random(3600) - 1800, y = random(720), alpha = 200, timer = random(5) / 100 }
        end
      end
      if turned("bcModDarkClouds") then
        p.clouds = {}
        for i = 1, p.bcModDarkClouds > 0 and 15 + much * 5 or 0 do
          p.clouds[i] = { type = random(4), speed = random(10), x = (p.screenx or 0) + random(1500) - 750, y = random(1020) - 300 }
        end
      end
    end

    -- Other conditions from now on, in a battle that runs.
    function C.set(ids)
      local p = _G.player
      if type(ids) ~= "table" then warn("set takes a list of conditions") return false end
      if not in_campaign(p) or p.gameState ~= 0 or type(p.bc) ~= "table" then
        warn("set: conditions change in a battle of the Campaign or of a mod's mode")
        return false
      end
      local list, seen = {}, {}
      for _, id in ipairs(ids) do
        local n = C.number(id)
        if not n or not C.byNumber[n] and not C.GAME[n] then warn("set: there is no condition " .. tostring(id)) return false end
        if not seen[n] then list[#list + 1], seen[n] = n, true end
      end
      C.use()
      C.refresh()
      local was, had, sky = C.drawn(), {}, {}
      for _, e in ipairs(was) do had[e.number] = true end
      for field in pairs(C.MIDWAY) do sky[field] = p[field] end
      local before = midway_numbers()
      p.bc = {}
      for i = 1, math.max(3, #list) do p.bc[i] = { id = list[i] or C.NONE } end
      C.refresh()
      local after = midway_numbers()
      for field, switch in pairs(C.MIDWAY) do
        if switch and after[field] ~= before[field] then p[field] = after[field] > 0 and 1 or 0
        elseif not switch then p[field] = (tonumber(p[field]) or 0) + after[field] - before[field] end
      end
      -- All of theirs counts as added: what only a battle's start uses isn't laid on it later.
      local want, flags = wanted()
      for field, v in pairs(flags) do want[field] = v end
      p.qmBcAdded = next(want) and want or nil
      C.release()
      C.hold()
      follow_sky(p, sky)
      local E, O = _G.QM.Events, _G.QM.Objectives
      for _, e in ipairs(was) do
        if not seen[e.number] then
          if O and O.drop then O.drop(tostring(e.id)) end
          if E and E.emit then E.emit("condition_end", e.id, e.number) end
        end
      end
      p.qmLootLaid = true
      for _, e in ipairs(C.drawn()) do begin(e, not had[e.number], had[e.number]) end
      return true
    end

    -- A save from when a mod's condition was loaded, or an empty card's from when a mod took the
    -- game's out: drawn again while that mod is not.
    function C.tidy()
      local p = _G.player
      if type(p) ~= "table" or type(p.bc) ~= "table" then return end
      local used = {}
      for i = 1, #p.bc do
        if type(p.bc[i]) == "table" then used[tonumber(p.bc[i].id) or 0] = true end
      end
      for i = 1, #p.bc do
        local b = p.bc[i]
        local n = type(b) == "table" and tonumber(b.id)
        if n and (n >= C.FIRST and not C.byNumber[n] or n == C.NONE and not C.active) then
          for _ = 1, 50 do
            local m = random(#C.GAME)
            local g = C.game[m]
            if not used[m] and not (g and (g.remove or (g.weight or 1) <= 0)) then
              b.id = m
              used[m] = true
              break
            end
          end
          if b.id == n then b.id = C.NONE end
        end
      end
      C.refresh()
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        local bc = type(_G.player) == "table" and player.bc
        if C.active or type(bc) == "table" and #bc > 3 then C.use() end
        C.tidy()
        if C.active then C.hold() C.start() return end
        -- No mod changes a condition: a mod that listens still hears of the game's.
        for _, e in ipairs(held()) do E.emit("condition_start", e.id, e.number) end
      end, "qm:conditions")
      E.on("battle_end", function() C.gen = (C.gen or 0) + 1 end, "qm:conditions")
      E.on("game_loaded", function()
        if C.active then C.apply() end
        C.tidy()
        -- A save's conditions: what another save's held goes back first.
        if C.active then C.release() C.hold() end
      end, "qm:conditions")
    end

    -- From a mod's [conditions] in qm.toml: a game condition's name changes it; any other key
    -- is a new condition, <mod id>:<key>. Buffs written in place are
    -- <mod id>:condition_<key>_<side>.
    function C.load(mod_id, t)
      local order = {}
      for key in pairs(t or {}) do order[#order + 1] = key end
      table.sort(order, function(a, b) return tostring(a) < tostring(b) end)
      for _, key in ipairs(order) do
        local keys = t[key]
        if type(keys) == "table" then
          local k = {}
          for a, b in pairs(keys) do k[a] = b end
          if _G.QM.Data and _G.QM.Data.icon then _G.QM.Data.icon(k) end
          -- Images while it holds: the loader gave each file its full path.
          if type(k.sprites) == "table" then
            local sprites = {}
            local D = _G.QM.Data
            for name, s in pairs(k.sprites) do
              local file = type(s) == "string" and s or (type(s) == "table" and s.file)
              local img = type(file) == "string" and D and D.image and D.image(file)
              if img then
                local t = { image = img }
                if type(s) == "table" then for a, b in pairs(s) do if a ~= "file" then t[a] = b end end end
                sprites[name] = t
              end
            end
            k.sprites = sprites
          end
          -- An ordnance id without a mod's name is this mod's own [[ordnance]] first.
          k.mod_id = mod_id
          if type(k.buffs) == "table" then
            local B = _G.QM and _G.QM.Buffs
            local buffs = {}
            for side, b in pairs(k.buffs) do
              if type(b) == "table" then
                local name = tostring(mod_id) .. ":condition_" .. tostring(key) .. "_" .. tostring(side)
                if B and B.define then B.define(name, b) end
                buffs[side] = name
              else
                buffs[side] = b
              end
            end
            k.buffs = buffs
          end
          if C.GAME_NUMBER[key] then C.change(key, k) else C.define(tostring(mod_id) .. ":" .. tostring(key), k) end
        end
      end
    end
  end
end
