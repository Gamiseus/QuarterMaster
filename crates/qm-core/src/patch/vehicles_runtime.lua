-- QuarterMaster: vehicles (QM.Vehicles)
-- Each game vehicle is a table its own spawn function fills (spawnSherman, spawnBike ...) and
-- hands to standarize() at the end. QM.Vehicles changes a vehicle's numbers there, once, as it
-- spawns; decides how often an anti-tank hit glances off it; and puts another vehicle (or none)
-- in place of one, wherever the game sends it.
--   QM.Vehicles.set(tag, { stats = { health = 220 }, scale = { speed = 1.2 }, deflect = 30,
--                          deflect_behind = 0, swap = "kubel", call_signs = { ... } })
--       tag: a vehicle's tag, or "all", "allied", "axis" (the tag's own setting wins)
--   QM.Vehicles.swap(tag, "kubel" | "none" | { kubel = 2, none = 1 } | nil)
--   QM.Vehicles.spawn(tag, x, y)    a vehicle now, the game's way; returns it
--   QM.Vehicles.get(tag), QM.Vehicles.deflect(vehicle), QM.Vehicles.STATS, QM.Vehicles.SPAWN
--   QM.Vehicles.variant(tag, id, { weight = 1, name, images = { Body = <image>, Turret = ...,
--     _husk = ... }, debris = { <image>, ... }, stats, scale, deflect, deflect_behind, call_signs })
--   QM.Vehicles.base(tag, weight)   how often it spawns as itself among its variants (0)
-- A variant is drawn with its own images (vehicle.qmArt names them: <art>Body ...), as the
-- game's drawing code is patched to ask; its wreck and debris are its own too.
-- Each new vehicle is sent as the event vehicle_spawned(vehicle) once its numbers are set.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Vehicles then
    local V = { sets = {}, swaps = {}, originals = {}, wrapped = {}, warned = {}, variants = {},
      bases = {}, byVariant = {}, exploWrapped = {} }
    _G.QM.Vehicles = V

    local function warn(msg)
      print("[QM][Vehicles] " .. msg)
    end

    local function warn_once(key, msg)
      if not V.warned[key] then V.warned[key] = true warn(msg) end
    end

    -- The numbers a mod can set, as it writes them and as the game's fields are named.
    V.STATS = {
      health = "health", max_health = "maxHealth", armor = "armor", speed = "speed",
      pivot_speed = "pivotSpeed", turret_speed = "turretSpeed", turret_fov = "turretFOV",
      vehicle_fov = "vehicleFOV", detect_range = "detectRange", skill = "skill", morale = "morale",
      max_morale = "maxMorale", reload_time = "reloadTime", at_dam = "atDam",
      cannon_ammo = "cannonAmmo", coax_damage = "coaxDamage", coax_max_burst = "coaxMaxBurst",
      coax_max_burst_timer = "coaxMaxBurstTimer", coax_current_ammo = "coaxCurrentAmmo",
      coax_max_ammo = "coaxMaxAmmo", second_turret_damage = "secondTurretDamage",
      second_turret_max_burst = "secondTurretMaxBurst", rockets = "rockets",
      max_rockets = "maxRockets", rockets_rof = "rocketsROF", operational_timer = "operationalTimer",
      no_fire_timer = "noFireTimer", max_passengers = "maxPassengers", smoke = "smoke",
      extinguisher = "extinguisher",
    }

    -- Each vehicle's spawn function; xy: it takes the spot to put it at.
    V.SPAWN = {
      sherman = { fn = "spawnSherman" }, stuart = { fn = "spawnStuart" },
      churchill = { fn = "spawnChurchill" }, m10 = { fn = "spawnM10" }, m20 = { fn = "spawnM20" },
      m5 = { fn = "spawnM5" }, greyHound = { fn = "spawnGreyHound" }, jeep = { fn = "spawnJeep" },
      deuce = { fn = "spawnDeuce" }, weasel = { fn = "spawnWeasel" },
      halfTrack = { fn = "spawnHalfTrack" }, ambulance = { fn = "spawnAmbulance" },
      howitzer = { fn = "spawnHowitzer" }, landMattress = { fn = "spawnLandMattress" },
      clownCar = { fn = "spawnClownCar" }, bofor = { fn = "createMNB2Bofor", xy = true },
      m2hb = { fn = "createMNB2Fifty", xy = true }, panzer4 = { fn = "spawnPanzer" },
      panther = { fn = "spawnPanther" }, tiger = { fn = "spawnTiger" }, stug = { fn = "spawnStug" },
      flakPanzer = { fn = "spawnFlakPanzer" }, wespe = { fn = "spawnWespe" },
      puma = { fn = "spawnPuma" }, sdkfz = { fn = "spawnSdkfz" }, sdkfz2 = { fn = "spawnSDKFZ2" },
      sdkfz222 = { fn = "spawnSdkfz222" }, opel = { fn = "spawnOpel" }, kubel = { fn = "spawnKubel" },
      benz = { fn = "spawnBenz" }, bike = { fn = "spawnBike" }, horseCart = { fn = "spawnHorseCart" },
      goliath = { fn = "spawnGoliath" }, nebel = { fn = "spawnNebel" }, flak30 = { fn = "spawnFlak30" },
      flak38 = { fn = "spawnFlak38" }, germHowitzer = { fn = "spawnGermHowitzer" },
      pak36 = { fn = "spawnPak36" }, pak38 = { fn = "spawnPak38" }, pak88 = { fn = "spawnPak88" },
      zb60 = { fn = "spawnZB60" }, r35 = { fn = "spawnR35", xy = true },
      armoredCannon = { fn = "spawnArmoredCannon", xy = true },
      brestCannon = { fn = "spawnBrestCannon", xy = true },
    }

    -- The game's own glancing blows: a direct anti-tank hit that isn't from behind glances off
    -- these half the time.
    V.GAME_DEFLECT = { tiger = 50, churchill = 50 }

    V.GROUPS = { all = true, allied = true, axis = true }

    -- 1 to n with the game's dice (randNbr) when it has them; with no n, 0 to 1.
    local function random(n)
      if n and type(rawget(_G, "randNbr")) == "function" then return randNbr(n) end
      if _G.love and love.math and love.math.random then
        if n then return love.math.random(1, n) end
        return love.math.random()
      end
      if n then return math.random(1, n) end
      return math.random()
    end

    -- A number, or { min, max }: a whole number between two whole numbers, else any between.
    local function roll(d)
      if type(d) == "number" then return d end
      if type(d) ~= "table" or type(d[1]) ~= "number" or type(d[2]) ~= "number" then return nil end
      local lo, hi = d[1], d[2]
      if hi < lo then lo, hi = hi, lo end
      if math.floor(lo) == lo and math.floor(hi) == hi then return lo + random(hi - lo + 1) - 1 end
      return lo + random() * (hi - lo)
    end
    V.roll = roll

    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      rawset(_G, name, make(rawget(_G, name)))
    end

    -- The settings that reach a vehicle, the broadest first: all, its side's, its tag's, its
    -- variant's.
    local function layers(tag, side, variant)
      local out = {}
      for _, key in ipairs({ "all", side, tag }) do
        if key and V.sets[key] then out[#out + 1] = V.sets[key] end
      end
      local vr = variant and V.byVariant[variant]
      if vr and vr.of == tag then out[#out + 1] = vr end
      return out
    end

    -- The parts of a vehicle's images a variant can have its own of.
    local PARTS = { "^Body$", "^Turret$", "^Driver$", "^Gunner$", "^Icon$", "^_husk$", "^SecondTurret%d*$",
      "^SecondTurretGunner$", "^Module%d+$", "^_debris%d+$" }
    local function is_part(s)
      for _, p in ipairs(PARTS) do if s:match(p) then return true end end
      return false
    end

    local function image(x)
      if type(x) == "string" then x = rawget(_G, x) end
      if type(x) == "userdata" or type(x) == "table" then return x end
      return nil
    end

    -- A variant's images as globals the game draws: <art><part>, its own or the vehicle's.
    function V.build_art(vr)
      local tag, art = vr.of, vr.art
      for k, v in pairs(_G) do
        if type(k) == "string" and k:sub(1, #tag) == tag then
          local part = k:sub(#tag + 1)
          if part ~= "" and is_part(part) then rawset(_G, art .. part, image(vr.images[part]) or v) end
        end
      end
      for part, img in pairs(vr.images) do
        local i = image(img)
        if i then rawset(_G, art .. part, i) end
      end
      if type(vr.debris) == "table" and #vr.debris > 0 then
        local i = 1
        while rawget(_G, tag .. "_debris" .. i) ~= nil do
          local d = image(vr.debris[((i - 1) % #vr.debris) + 1])
          if d then rawset(_G, art .. "_debris" .. i, d) end
          i = i + 1
        end
      end
      vr.built = true
    end

    function V.variant(tag, id, keys)
      if type(tag) ~= "string" or type(id) ~= "string" or id == "" then warn("variant: a vehicle tag and an id") return false end
      keys = keys or {}
      local vr = V.byVariant[id]
      if not vr then
        vr = { of = tag, id = id, art = "qmv_" .. id:gsub("[^%w_]", "_"), stats = {}, scale = {}, images = {} }
        V.byVariant[id] = vr
        V.variants[tag] = V.variants[tag] or {}
        local list = V.variants[tag]
        list[#list + 1] = vr
      end
      vr.weight = tonumber(keys.weight) or vr.weight or 1
      if keys.name ~= nil then vr.name = keys.name end
      for part, img in pairs(keys.images or {}) do vr.images[part] = img end
      if keys.debris ~= nil then vr.debris = keys.debris end
      for k, v in pairs(keys.stats or {}) do if V.STATS[k] and roll(v) ~= nil then vr.stats[k] = v end end
      for k, v in pairs(keys.scale or {}) do if V.STATS[k] and type(v) == "number" then vr.scale[k] = v end end
      if keys.deflect ~= nil then vr.deflect = tonumber(keys.deflect) end
      if keys.deflect_behind ~= nil then vr.deflect_behind = tonumber(keys.deflect_behind) end
      if keys.call_signs ~= nil then vr.call_signs = keys.call_signs end
      vr.built = false
      V.wrap()
      return true
    end

    function V.base(tag, weight)
      V.bases[tag] = tonumber(weight) or 0
    end

    -- A new vehicle's variant, by weight; nil: the vehicle as it is.
    local function pick_variant(tag)
      local list = V.variants[tag]
      if not list or #list == 0 then return nil end
      local total = V.bases[tag] or 0
      for _, vr in ipairs(list) do total = total + math.max(0, vr.weight or 1) end
      if total <= 0 then return nil end
      local r = random() * total - (V.bases[tag] or 0)
      if r < 0 then return nil end
      for _, vr in ipairs(list) do
        r = r - math.max(0, vr.weight or 1)
        if r < 0 then return vr end
      end
      return list[#list]
    end

    -- The name a vehicle is shown with: its variant's.
    function V.label(veh)
      local vr = type(veh) == "table" and veh.qmVariant and V.byVariant[veh.qmVariant]
      return vr and vr.name or nil
    end

    -- The vehicle tooltip asks __qm_vehicle_label; an active faction puts its own in place,
    -- which asks V.label too.
    if rawget(_G, "__qm_vehicle_label") == nil then
      _G.__qm_vehicle_label = function(veh)
        if type(veh) ~= "table" then return "" end
        return V.label(veh) or veh.tag
      end
    end

    -- A wreck and its debris: the variant's own images.
    function V.wrap_explo(tag)
      local name = tag .. "Explo"
      if V.exploWrapped[tag] or type(rawget(_G, name)) ~= "function" then return end
      V.exploWrapped[tag] = true
      wrap(name, function(orig) return function(veh, ...)
        local p = _G.player
        local nd = p and type(p.deco) == "table" and #p.deco or 0
        local np = p and type(p.particles) == "table" and #p.particles or 0
        local r = { orig(veh, ...) }
        local art = type(veh) == "table" and veh.qmArt
        if art and p then
          for i = nd + 1, type(p.deco) == "table" and #p.deco or 0 do
            local d = p.deco[i]
            if type(d) == "table" and d.name == tag .. "_husk" and rawget(_G, art .. "_husk") then
              d.qmBase, d.name = d.name, art .. "_husk"
            end
          end
          for i = np + 1, type(p.particles) == "table" and #p.particles or 0 do
            local q = p.particles[i]
            local s = type(q) == "table" and q.sprite
            if type(s) == "string" and s:sub(1, #tag + 7) == tag .. "_debris" and rawget(_G, art .. s:sub(#tag + 1)) then
              q.sprite = art .. s:sub(#tag + 1)
            end
          end
        end
        return (table.unpack or unpack)(r)
      end end)
    end

    function V.get(tag)
      local s = V.sets[tag]
      if not s then return nil end
      local copy = { stats = {}, scale = {}, deflect = s.deflect, deflect_behind = s.deflect_behind,
        call_signs = s.call_signs, swap = V.swaps[tag] }
      for k, v in pairs(s.stats) do copy.stats[k] = v end
      for k, v in pairs(s.scale) do copy.scale[k] = v end
      return copy
    end

    function V.set(tag, t)
      if type(tag) ~= "string" or type(t) ~= "table" then warn("set: a vehicle tag and a table") return false end
      if not V.GROUPS[tag] and not V.SPAWN[tag] then
        warn_once("tag:" .. tag, tag .. " is not a vehicle the game spawns with a function of its own; set anyway")
      end
      local s = V.sets[tag] or { stats = {}, scale = {} }
      V.sets[tag] = s
      for k, v in pairs(t.stats or {}) do
        if V.STATS[k] and roll(v) ~= nil then s.stats[k] = v else warn(tag .. ": stats." .. tostring(k) .. " left out") end
      end
      for k, v in pairs(t.scale or {}) do
        if V.STATS[k] and type(v) == "number" then s.scale[k] = v else warn(tag .. ": scale." .. tostring(k) .. " left out") end
      end
      if t.deflect ~= nil then s.deflect = tonumber(t.deflect) end
      if t.deflect_behind ~= nil then s.deflect_behind = tonumber(t.deflect_behind) end
      if t.call_signs ~= nil then
        s.call_signs = (type(t.call_signs) == "table" and #t.call_signs > 0) and t.call_signs or nil
      end
      if t.swap ~= nil then V.swap(tag, t.swap) end
      V.wrap()
      return true
    end

    -- A new vehicle's numbers: each stat the most specific layer sets (else the game's), times
    -- every layer's scale; a whole number stays whole. Health sets max health too unless that
    -- is set on its own.
    function V.apply(veh)
      if type(veh) ~= "table" then return end
      if veh.qmVariant == nil then
        local vr = pick_variant(veh.tag)
        if vr then
          if not vr.built then V.build_art(vr) end
          veh.qmVariant, veh.qmArt = vr.id, vr.art
        end
      end
      local ls = layers(veh.tag, veh.faction, veh.qmVariant)
      if #ls == 0 then return end
      local set, mult = {}, {}
      for _, l in ipairs(ls) do
        for k, v in pairs(l.stats) do set[k] = v end
        for k, f in pairs(l.scale) do mult[k] = (mult[k] or 1) * f end
      end
      local touched = {}
      for k, field in pairs(V.STATS) do
        local v = set[k]
        local value = (v ~= nil) and roll(v) or veh[field]
        if mult[k] and type(value) == "number" then
          local whole = math.floor(value) == value
          value = value * mult[k]
          if whole then value = math.floor(value + 0.5) end
        end
        if (v ~= nil or mult[k]) and type(value) == "number" then
          veh[field] = value
          touched[k] = true
        end
      end
      if touched.health and not touched.max_health then veh.maxHealth = veh.health end
      for i = #ls, 1, -1 do
        local cs = ls[i].call_signs
        if cs and #cs > 0 then veh.callSign = cs[random(#cs)] break end
      end
    end

    -- How often a direct anti-tank hit glances off, in percent: from the front and sides, and
    -- from behind.
    function V.deflect(veh)
      if type(veh) ~= "table" then return 0, 0 end
      local d, b = V.GAME_DEFLECT[veh.tag] or 0, 0
      for _, l in ipairs(layers(veh.tag, veh.faction, veh.qmVariant)) do
        if l.deflect ~= nil then d = l.deflect end
        if l.deflect_behind ~= nil then b = l.deflect_behind end
      end
      return d, b
    end

    -- The game asks this where it used to check for a Tiger or Churchill: true when the hit
    -- goes in. Front or behind is the game's own shooterBehind, asked only for a vehicle that
    -- deflects and a soldier who fired (it prints an error for an explosion with no shooter,
    -- such as a barrage's, which counts as from the front).
    _G.__qm_veh_struck = function(veh, shooter)
      local d, b = V.deflect(veh)
      if d <= 0 and b <= 0 then return true end
      local sb = rawget(_G, "shooterBehind")
      local behind = false
      if type(shooter) == "table" and type(sb) == "function" then behind = sb(veh, shooter) and true or false end
      local chance = behind and b or d
      if chance <= 0 then return true end
      if chance >= 100 then return false end
      return random(100) > chance
    end

    local function pick(w)
      local keys, total = {}, 0
      for k, n in pairs(w) do
        if type(n) == "number" and n > 0 then keys[#keys + 1] = k total = total + n end
      end
      if total <= 0 then return nil end
      table.sort(keys)
      local r = random(total)
      for _, k in ipairs(keys) do
        r = r - w[k]
        if r <= 0 then return k end
      end
      return keys[#keys]
    end

    -- A vehicle the game drops: it is taken off the field before the next cleanup, after the
    -- code that spawned it is done with it.
    function V.wrap_cleanup()
      if V.cleanup_wrapped or type(rawget(_G, "vehicleCleanup")) ~= "function" then return end
      V.cleanup_wrapped = true
      wrap("vehicleCleanup", function(orig) return function(...)
        local list = _G.player and _G.player.deployedVehicles
        if type(list) == "table" then
          for i = #list, 1, -1 do
            if type(list[i]) == "table" and list[i].qmGone then table.remove(list, i) end
          end
        end
        return orig(...)
      end end)
    end

    function V.wrap_spawn(tag)
      local sp = V.SPAWN[tag]
      if not sp or V.wrapped[tag] then return end
      if type(rawget(_G, sp.fn)) ~= "function" then return end
      V.wrapped[tag] = true
      wrap(sp.fn, function(orig)
        V.originals[tag] = orig
        return function(...)
          local w = V.swaps[tag]
          local to = w and pick(w) or tag
          if to == tag or to == nil then return orig(...) end
          if to == "none" then
            local r = orig(...)
            local list = _G.player and _G.player.deployedVehicles
            local v = type(list) == "table" and list[#list]
            if type(v) == "table" and v.tag == tag then
              v.qmGone = true
              v.hidden = 1
              V.wrap_cleanup()
            end
            return r
          end
          local other = V.SPAWN[to]
          if not other or (other.xy or false) ~= (sp.xy or false) then
            warn_once("swap:" .. tag .. ">" .. tostring(to), tag .. " can't be swapped for " .. tostring(to))
            return orig(...)
          end
          -- A swapped-to vehicle that is swapped itself spawns as it is, so swaps never loop.
          local fn = V.swaps[to] and V.originals[to] or rawget(_G, other.fn)
          if type(fn) ~= "function" then return orig(...) end
          return fn(...)
        end
      end)
    end

    function V.swap(tag, to)
      if V.GROUPS[tag] then warn("swap: one vehicle at a time, not " .. tag) return false end
      if not V.SPAWN[tag] then warn("swap: " .. tostring(tag) .. " has no spawn function") return false end
      if to == nil or to == false then V.swaps[tag] = nil return true end
      local w
      if type(to) == "string" then w = { [to] = 1 } elseif type(to) == "table" then w = to end
      if not w then warn("swap " .. tag .. ": a vehicle tag, \"none\" or a table of weights") return false end
      for k in pairs(w) do
        if k ~= "none" and not V.SPAWN[k] then warn("swap " .. tag .. ": " .. tostring(k) .. " is not a vehicle the game spawns") end
      end
      V.swaps[tag] = w
      V.wrap_spawn(tag)
      return true
    end

    -- A vehicle now, as the game spawns it (its spawn function, with every mod's settings).
    function V.spawn(tag, x, y)
      local sp = V.SPAWN[tag]
      if not sp then warn("spawn: " .. tostring(tag) .. " has no spawn function") return nil end
      local fn = rawget(_G, sp.fn)
      local list = _G.player and _G.player.deployedVehicles
      if type(fn) ~= "function" or type(list) ~= "table" then return nil end
      local before = #list
      if sp.xy then fn(x or 0, y or 0) else fn() end
      if #list <= before then return nil end
      local v = list[#list]
      if not sp.xy and x then v.x = x end
      if not sp.xy and y then v.y = y v.targety = y end
      return v
    end

    -- standarize ends every spawn: the vehicle's numbers are set there, once.
    function V.wrap()
      if not V.std_wrapped and type(rawget(_G, "standarize")) == "function" then
        V.std_wrapped = true
        wrap("standarize", function(orig) return function(veh, ...)
          local r = orig(veh, ...)
          if type(veh) == "table" and not veh.qmMade then
            veh.qmMade = true
            local ok, err = pcall(V.apply, veh)
            if not ok then warn("a " .. tostring(veh.tag) .. ": " .. tostring(err)) end
            local E = _G.QM and _G.QM.Events
            if E and E.emit then E.emit("vehicle_spawned", veh) end
          end
          return r
        end end)
      end
      for tag in pairs(V.swaps) do V.wrap_spawn(tag) end
      for tag in pairs(V.variants) do V.wrap_explo(tag) end
    end

    -- A save from when a variant's mod was loaded: its vehicles and wrecks drawn as the
    -- game's while that mod is not.
    function V.tidy()
      local p = _G.player
      if type(p) ~= "table" then return end
      for _, v in ipairs(type(p.deployedVehicles) == "table" and p.deployedVehicles or {}) do
        if type(v) == "table" and v.qmArt and rawget(_G, v.qmArt .. "Body") == nil then
          local vr = v.qmVariant and V.byVariant[v.qmVariant]
          if vr then V.build_art(vr) else v.qmArt, v.qmVariant = nil, nil end
        end
      end
      for _, d in ipairs(type(p.deco) == "table" and p.deco or {}) do
        if type(d) == "table" and d.qmBase and rawget(_G, d.name) == nil then d.name = d.qmBase end
      end
    end

    -- The game's functions may not be loaded yet when a mod sets something: wrap them once a
    -- battle starts. A mod that only listens for vehicle_spawned gets the wrap too.
    if _G.QM.Events and type(_G.QM.Events.on) == "function" then
      local E = _G.QM.Events
      local on = E.on
      E.on = function(name, fn, owner)
        local id = on(name, fn, owner)
        if name == "vehicle_spawned" then V.wrap() end
        return id
      end
      E.on("battle_start", function()
        local listening = false
        for _, h in ipairs(_G.QM.Events.handlers or {}) do
          if h.name == "vehicle_spawned" then listening = true break end
        end
        if listening or next(V.sets) or next(V.swaps) or next(V.variants) then V.wrap() end
        for _, list in pairs(V.variants) do
          for _, vr in ipairs(list) do V.build_art(vr) end
        end
        V.tidy()
      end, "qm:vehicles")
      E.on("game_loaded", function() V.tidy() end, "qm:vehicles")
    end

    -- From a mod's [vehicles] in qm.toml: tag (or all, allied, axis) -> its settings.
    function V.load(mod_id, t)
      for tag, s in pairs(t or {}) do
        if type(s) == "table" then V.set(tag, s) else warn(tostring(mod_id) .. ": [vehicles." .. tostring(tag) .. "] is a table") end
      end
    end
  end
end
