-- QuarterMaster: pools (QM.Pools)
-- The game draws random weapons and loot from lists. Weapon pools are its getRandom* functions
-- (allied, grunt, axis, ...); item pools are three lists: what a dead enemy drops (lootTable),
-- the special ammo a loot_ammo drop becomes (ammoLoot), and what a supply crate holds
-- (supplyLoot). Short hooks (pools.rs; added when a mod lists "item_pools" in qm_features, or a
-- faction edits an item pool) hand the item lists to __qm_pool, which gives back the list with
-- every mod's edits; a weapon pool's function is wrapped when it is first edited.
--   QM.Pools.edit(name, { add = {...}, remove = {...}, weights = { entry = n }, only = {...} })
--   QM.Pools.get(name)     the pool now: its entries, each as often as it comes up
--   QM.Pools.clear(name)   back to the game's
--   QM.Pools.draw(name)    one entry, drawn as the game would
do
  _G.QM = _G.QM or {}
  if not _G.QM.Pools then
    local P = { edits = {}, base = {}, wrapped = {} }
    _G.QM.Pools = P

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Pools", tostring(msg)) else print("[QM][Pools] " .. tostring(msg)) end
    end

    -- Item pools, and the global list each one is (the supply crates' list is local to the
    -- functions that open a crate, so it is read each time).
    P.ITEM = { loot = "lootTable", ammo_loot = "ammoLoot", supply = false }

    -- Weapon pools: the game's function and its weapons (urb_engine.lua); crate is the weapon
    -- it adds for a supply depot's gun crate (it is called with "gunCrate").
    P.WEAPON = {
      allied = { fn = "getRandomAlliedGun", list = {"shotgun", "m3", "bar", "sten", "chauchat", "mas36", "stenMKVI", "tommy", "vicker", "m1919", "bren", "m2Carbine", "m2CarbineA1", "m1CarbinePara", "scopedEnfield", "scopedGarand", "scopedSpringfield", "1917", "t22", "t20", "m1941", "matchGarand", "m1Carbine", "m1", "springfield"} },
      allied_sniper = { fn = "getRandomAlliedSniper", list = {"scopedEnfield", "scopedGarand", "scopedSpringfield", "1917"} },
      grunt = { fn = "getRandomGruntGun", list = {"shotgun", "m3", "bar", "tommy", "m1919", "m1CarbinePara", "matchGarand", "m1Carbine", "m1", "springfield"} },
      para = { fn = "getRandomParaGun", list = {"shotgun", "m3", "sten", "stenMKVI", "tommy", "bar", "m1CarbinePara", "scopedGarand", "m1Carbine", "m1"} },
      resistance = { fn = "getRandomResistanceGun", list = {"shotgun", "sten", "bren", "1917", "mas36", "chauchat", "m1Carbine", "scopedEnfield", "mp40", "k98", "g98"} },
      smg = { fn = "getRandomSMG", list = {"m3", "sten", "stenMKVI", "tommy"} },
      axis = { fn = "getRandomGermGun", list = {"k98", "scopedK98", "g43", "mg42", "mg34", "mp40", "stg44", "fg42", "ppsh41", "m38", "g33", "svt40", "vg15", "irstg44", "zb26", "g98"}, crate = "scopedG43" },
      axis_crew = { fn = "getRandomGermCrewGun", list = {"k98", "mp40", "stg44", "ppsh41", "m38", "vg15"} },
    }

    local function rand(n)
      if type(randNbr) == "function" then return randNbr(n) end
      return math.random(n)
    end

    -- A pool's list after its edits: the game's entries (or only's), minus the removed ones,
    -- plus the added ones, with weights setting how many times an entry is in it.
    function P.apply(name, list)
      local e = P.edits[name]
      if not e then return list end
      local order, count = {}, {}
      local function put(t, n)
        if count[t] == nil then order[#order + 1] = t count[t] = 0 end
        count[t] = count[t] + n
      end
      if e.only then
        for _, t in ipairs(e.only) do put(t, 1) end
      else
        for _, t in ipairs(list or {}) do
          if not e.remove[t] then put(t, 1) end
        end
      end
      for _, t in ipairs(e.add) do put(t, 1) end
      for t, n in pairs(e.weights) do
        if count[t] == nil then order[#order + 1] = t end
        count[t] = n
      end
      -- An entry QM.Check found missing is left out while it is still missing: the game would
      -- fail on it. An image made later (after love.load) is used from then on.
      local check = _G.QM.Check
      local bad = type(check) == "table" and check.bad or {}
      local image = type(check) == "table" and check.KINDS and check.KINDS.image
      local out = {}
      for _, t in ipairs(order) do
        if not bad[t] or (image and image.test(rawget(_G, t))) then
          for _ = 1, count[t] do out[#out + 1] = t end
        end
      end
      -- An empty pool would leave the game nothing to draw: keep the game's.
      if #out == 0 then return list end
      return out
    end

    -- A game function wrapped through the startup code's __qm_wrap, which puts QuarterMaster's
    -- part back around a mod's function when a mod replaces it later; a plain wrap when the
    -- startup code is not there.
    local function wrap_game(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      local f = make(rawget(_G, name))
      rawset(_G, name, f)
      return f
    end

    -- A weapon pool's function, wrapped once: with only or weights the pool is its list; with
    -- add and remove, an added weapon comes up as often as any other, and the function that
    -- was there (the game's, or another mod's) draws the rest, a removed weapon drawn again.
    local function wrap_weapon(name)
      if P.wrapped[name] then return end
      local w = P.WEAPON[name]
      local orig = rawget(_G, w.fn)
      if type(orig) ~= "function" then
        warn(name .. ": the game's " .. w.fn .. " is not loaded yet; edit weapon pools once the game's files are")
        return
      end
      P.wrapped[name] = true
      wrap_game(w.fn, function(orig) return function(...)
        local e = P.edits[name]
        if not e then return orig(...) end
        local base = w.list
        if w.crate and (...) == "gunCrate" then
          base = { w.crate }
          for _, t in ipairs(w.list) do base[#base + 1] = t end
        end
        if e.only or next(e.weights) ~= nil then
          local list = P.apply(name, base)
          return list[rand(#list)]
        end
        local kept = 0
        for _, t in ipairs(base) do if not e.remove[t] then kept = kept + 1 end end
        local added = #e.add
        if added > 0 and rand(added + kept) <= added then return e.add[rand(added)] end
        for _ = 1, 8 do
          local ok, tag = pcall(orig, ...)
          if not ok then break end
          if tag ~= nil and not e.remove[tag] then return tag end
        end
        local list = P.apply(name, base)
        return list[rand(#list)]
      end end)
    end

    local function refresh(name)
      local global = P.ITEM[name]
      if global and P.base[name] then _G[global] = P.apply(name, P.base[name]) end
    end

    function P.edit(name, e)
      if type(name) ~= "string" or (P.ITEM[name] == nil and P.WEAPON[name] == nil) then
        warn("edit: " .. tostring(name) .. " is not a pool (loot, ammo_loot, supply, allied, grunt, axis, ...)")
        return false
      end
      if type(e) ~= "table" then warn("edit " .. name .. ": the edit is a table") return false end
      local cur = P.edits[name] or { add = {}, remove = {}, weights = {} }
      for _, t in ipairs(e.add or {}) do cur.add[#cur.add + 1] = t end
      for _, t in ipairs(e.remove or {}) do cur.remove[t] = true end
      for t, n in pairs(e.weights or {}) do
        if type(n) == "number" and n >= 0 then cur.weights[t] = math.floor(n) end
      end
      if type(e.only) == "table" then cur.only = e.only end
      P.edits[name] = cur
      if P.WEAPON[name] then
        wrap_weapon(name)
      else
        -- Every entry of an item pool is drawn as the image of that name.
        local check = _G.QM.Check
        if type(check) == "table" and type(check.ref) == "function" then
          local where = "[pools." .. name .. "]"
          for _, t in ipairs(e.add or {}) do check.ref("image", t, P.loading, where .. ".add") end
          if type(e.only) == "table" then for _, t in ipairs(e.only) do check.ref("image", t, P.loading, where .. ".only") end end
          for t in pairs(e.weights or {}) do check.ref("image", t, P.loading, where .. ".weights") end
        end
        refresh(name)
      end
      return true
    end

    -- After QM.Check found missing entries: the item lists the game keeps, made again.
    function P.refresh_items()
      for name in pairs(P.ITEM) do refresh(name) end
    end

    function P.clear(name)
      P.edits[name] = nil
      refresh(name)
    end

    function P.get(name)
      if P.WEAPON[name] then return P.apply(name, P.WEAPON[name].list) end
      return P.apply(name, P.base[name] or {})
    end

    function P.draw(name)
      if P.WEAPON[name] then
        local fn = rawget(_G, P.WEAPON[name].fn)
        if type(fn) == "function" then return fn() end
      end
      local list = P.get(name)
      return list[rand(#list)]
    end

    -- From a mod's [pools] in qm.toml.
    function P.load(mod_id, pools)
      P.loading = mod_id
      for name, e in pairs(pools or {}) do
        if not P.edit(name, e) then warn(mod_id .. ": [pools." .. tostring(name) .. "] left out") end
      end
      P.loading = nil
    end

    -- The item lists, as the game makes them (the hooks call this).
    function _G.__qm_pool(name, list)
      P.base[name] = list
      return P.apply(name, list)
    end
  end
end
