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
--     ordnance = { { id = "<ordnance id>", count = 2, at = "enemy" } }, on_start = function() end })
--   QM.Conditions.change("rainy_day" | 4, { title, text, icon, weight, remove = true, ... })
--   QM.Conditions.drawn() -> the ids now drawn, QM.Conditions.holds(id), QM.Conditions.GAME
do
  _G.QM = _G.QM or {}
  if not _G.QM.Conditions then
    local C = { defs = {}, byNumber = {}, game = {}, order = {}, likes = {}, swapped = {} }
    _G.QM.Conditions = C

    local function warn(msg)
      print("[QM][Conditions] " .. msg)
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
      "loot", "ordnance", "on_start" }

    local function copy_keys(src, d)
      for _, k in ipairs(KEYS) do
        if src[k] ~= nil then d[k] = src[k] end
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

    local function image_of(d)
      if d.icon_image then return d.icon_image end
      local img = d.icon and rawget(_G, d.icon)
      if type(img) == "userdata" or type(img) == "table" then return img end
      return nil
    end

    -- Puts every condition where the game looks. The game loads its images in love.load,
    -- after mods' code first runs, so this runs again later.
    function C.apply()
      for n, g in pairs(C.game) do
        if g.title then _G["conditionTitle_" .. n] = g.title end
        if g.text then _G["conditionText_" .. n] = g.text end
        local img = image_of(g)
        if img then _G["cond" .. n] = img end
      end
      for _, id in ipairs(C.order) do
        local d = C.defs[id]
        _G["conditionTitle_" .. d.number] = d.title
        _G["conditionText_" .. d.number] = d.text or ""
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
      for i = 1, 3 do
        local n = type(bc) == "table" and type(bc[i]) == "table" and tonumber(bc[i].id) or nil
        if n then
          local d = C.byNumber[n]
          out[#out + 1] = { id = d and d.id or C.GAME[n] or n, number = n, def = d or C.game[n] }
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
      end
    end

    -- The draw: three different conditions by weight, with the game's own rules (no Violence
    -- of Action on the beach: Warm Meal; Tip of the Spear or Rear Echelon by how the Campaign
    -- stands).
    function C.draw()
      local picks, used = {}, {}
      local p = _G.player or {}
      for i = 1, 3 do
        -- A pick the game's rules turn into one already drawn is out for this card.
        local blocked = {}
        for _ = 1, 80 do
          local pool, total = {}, 0
          local function add(n, d)
            local w = (d and d.weight) or 1
            if d and d.remove then w = 0 end
            if w > 0 and not used[n] and not blocked[n] then pool[#pool + 1] = { n, w } total = total + w end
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
          if n == 1 and tonumber(p.gainz) == 1 then n = 10 end
          if n == 69 or n == 70 then
            n = ((tonumber(p.gainz) or 0) - (tonumber(p.dayz) or 0) >= 0) and 69 or 70
          end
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

    -- Vehicle swaps while a condition holds; the ones before are put back at bcReset.
    function C.release()
      local V = _G.QM and _G.QM.Vehicles
      if V and V.swaps then
        for tag, before in pairs(C.swapped) do V.swaps[tag] = before or nil end
      end
      C.swapped = {}
    end

    local function hold_swaps()
      local V = _G.QM and _G.QM.Vehicles
      if not V or not V.swap then return end
      for _, e in ipairs(C.drawn()) do
        local d = C.byNumber[e.number]
        for tag, to in pairs(d and d.vehicle_swap or {}) do
          if C.swapped[tag] == nil then C.swapped[tag] = V.swaps[tag] or false end
          V.swap(tag, to)
        end
      end
    end

    -- Held buffs: a drawn condition's buffs for each side.
    local function holder(dude, out)
      for _, e in ipairs(C.drawn()) do
        local d = C.byNumber[e.number] or C.game[e.number]
        if d and d.buffs then
          local b = d.buffs[dude.faction] or d.buffs.both
          if b then out[b] = true end
        end
      end
    end

    function C.wrap()
      if C.wrapped or type(rawget(_G, "setNewBc")) ~= "function" then return end
      C.wrapped = true
      wrap("setNewBc", function(orig) return function(...)
        local r = orig(...)
        C.apply()
        local picks = C.draw()
        if type(_G.player) == "table" and type(player.bc) == "table" and #picks == 3 then
          for i = 1, 3 do player.bc[i] = { id = picks[i] } end
        end
        C.refresh()
        return r
      end end)
      if type(rawget(_G, "checkBc")) == "function" then
        wrap("checkBc", function(orig) return function(nbr, ...)
          if orig(nbr, ...) then return true end
          return C.likes[nbr] == true
        end end)
      end
      if type(rawget(_G, "checkViolence")) == "function" then
        wrap("checkViolence", function(orig) return function(...)
          if orig(...) then return true end
          return C.likes[1] == true and _G.player and player.gameType == 0 or false
        end end)
      end
      if type(rawget(_G, "affectBc")) == "function" then
        wrap("affectBc", function(orig) return function(...)
          C.refresh()
          local r = orig(...)
          hold_swaps()
          return r
        end end)
      end
      if type(rawget(_G, "bcReset")) == "function" then
        wrap("bcReset", function(orig) return function(...)
          C.release()
          return orig(...)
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

    -- Where a condition's loot lies and its ordnance lands, as the battle starts.
    function C.place(at)
      local p = _G.player or {}
      local finish = tonumber(p.endLine) or 3000
      local y = 120 + random(780)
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

    -- The battle has started: each drawn condition's loot and call-ins, and condition_start.
    function C.start()
      local p = _G.player
      if type(p) ~= "table" or p.gameType ~= 0 or type(p.bc) ~= "table" then return end
      C.refresh()
      local G = _G.QM and _G.QM.Ordnance
      local E = _G.QM and _G.QM.Events
      for _, e in ipairs(C.drawn()) do
        local d = C.byNumber[e.number]
        if d then
          for _, l in ipairs(d.loot or {}) do
            for _ = 1, math.max(1, tonumber(l.count) or 1) do
              local x, y = C.place(l.at)
              if type(rawget(_G, "createLootByName")) == "function" then
                createLootByName(l.item, x, y)
                local list = p.lootables
                if type(list) == "table" and list[#list] then list[#list].life = 999 end
              end
            end
          end
          for _, o in ipairs(d.ordnance or {}) do
            local g = G and G.byId and G.byId[o.id]
            if g then
              for _ = 1, math.max(1, tonumber(o.count) or 1) do
                local x, y = C.place(o.at or "enemy")
                G.callIn(g, x, y, nil)
              end
            else
              warn(tostring(d.id) .. ": there is no ordnance " .. tostring(o.id))
            end
          end
          if type(d.on_start) == "function" then
            local ok, err = pcall(d.on_start)
            if not ok then warn(tostring(d.id) .. ": on_start failed: " .. tostring(err)) end
          end
        end
        if E and E.emit then E.emit("condition_start", e.id, e.number) end
      end
    end

    -- A save from when a mod's condition was loaded: drawn again while that mod is not.
    function C.tidy()
      local p = _G.player
      if type(p) ~= "table" or type(p.bc) ~= "table" then return end
      local used = {}
      for i = 1, 3 do
        if type(p.bc[i]) == "table" then used[tonumber(p.bc[i].id) or 0] = true end
      end
      for i = 1, 3 do
        local b = p.bc[i]
        local n = type(b) == "table" and tonumber(b.id)
        if n and n >= C.FIRST and not C.byNumber[n] then
          for _ = 1, 50 do
            local m = random(#C.GAME)
            if not used[m] then b.id = m used[m] = true break end
          end
        end
      end
      C.refresh()
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        if C.active then C.apply() C.wrap() end
        C.tidy()
        if C.active then C.start() end
      end, "qm:conditions")
      E.on("game_loaded", function()
        if C.active then C.apply() end
        C.tidy()
      end, "qm:conditions")
    end

    -- From a mod's [conditions] in qm.toml: a game condition's name changes it; any other key
    -- is a new condition, <mod id>:<key>. Buffs written in place are
    -- <mod id>:condition_<key>_<side>.
    function C.load(mod_id, t)
      for key, keys in pairs(t or {}) do
        if type(keys) == "table" then
          local k = {}
          for a, b in pairs(keys) do k[a] = b end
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
