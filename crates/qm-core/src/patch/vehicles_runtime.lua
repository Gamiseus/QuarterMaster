-- QuarterMaster: vehicles (QM.Vehicles)
-- Each game vehicle is a table its own spawn function fills (spawnSherman, spawnBike ...) and
-- hands to standarize() at the end. QM.Vehicles changes a vehicle's numbers there, once, as it
-- spawns; decides how often an anti-tank hit glances off it; and puts another vehicle (or none)
-- in place of one, wherever the game sends it.
--   QM.Vehicles.set(tag, { stats = { health = 220 }, scale = { speed = 1.2 }, deflect = 30,
--                          deflect_behind = 0, swap = "kubel", call_signs = { ... } })
--       tag: a vehicle's tag, or "all", "allied", "axis" (the tag's own setting wins)
--   QM.Vehicles.swap(tag, "kubel" | "none" | { kubel = 2, none = 1 } | nil)
--   QM.Vehicles.spawn(tag, x, y[, { variant = id, side = "axis" }])   a vehicle now, the game's
--       way; returns it. variant: this one of its variants, whatever its weight (false: none);
--       side: it fights for that side
--   QM.Vehicles.set(tag, { damage_from = { front = 0.5, side = 1, rear = 2 } })   how much of a
--       hit's damage it takes from each side (feature vehicle_hits; damage_runtime.lua asks); a
--       variant takes it too
--   QM.Vehicles.get(tag), QM.Vehicles.deflect(vehicle), QM.Vehicles.STATS, QM.Vehicles.SPAWN
--   QM.Vehicles.variant(tag, id, { weight = 1, name, images = { Body = <image>, Turret = ...,
--     _husk = ... }, debris = { <image>, ... }, stats, scale, deflect, deflect_behind, call_signs })
--   QM.Vehicles.base(tag, weight)   how often it spawns as itself among its variants (0)
--   QM.Vehicles.set(tag, { wreck = <image> | "<image global>" })   the wreck it leaves, its
--     own even where the game draws another vehicle's (an m20 leaves the greyHound's)
--   QM.Vehicles.set(tag, { debris = { <image> | "<image global>", ... } })   its own pieces, in
--     turn in place of each piece of another vehicle's its wreck throws (a landMattress throws
--     the m5's); each is sized like the game's piece it first stands in for
--   QM.Vehicles.set_debris(tag, list, sized)   the same; the first `sized` images already stand
--     in for the vehicle's own pieces and keep the size they have there
-- A variant is drawn with its own images (vehicle.qmArt names them: <art>Body ...), as the
-- game's drawing code is patched to ask; its wreck and debris are its own too.
--   QM.Vehicles.set(tag, { overlays = { { image = <image> | "<image global>", size = { w, h },
--     offset = { x, y }, pivot = { x, y }, spin, follows = "body" | "turret" | "target",
--     layer = "above_body" | "above_turret" | "top", when = "always" | "moving" | "stopped" |
--     "firing" | "manned" | "unmanned", gun = "any" | "main" | "coax", flash, range,
--     turn_rate }, ... } })   manned: while the vehicle's gunner is in
--       images drawn on the vehicle (a variant takes overlays too); the drawing code asks
--       __qm_veh_parts at each layer, and each main-gun shot asks __qm_veh_fired (one the game
--       queues, __qm_veh_queued), which sends the event vehicle_fired(vehicle, target).
--   QM.Vehicles.set(tag, { fires = "<ordnance id>", muzzle = { x, y } })   the main gun's shots
--       leave as that ordnance (QM.Ordnance) from the muzzle, at the gun's target; "" is the
--       game's gun again (a variant takes fires too). QM.Vehicles.fires(vehicle) gives it.
--   QM.Vehicles.set(tag, { turrets = { { id = "cupola", parent = "body" | "turret" | <id>,
--     image = <image> | "<image global>", size, offset, pivot, facing, aims = "parent" | "target",
--     arc = { from, to }, turn_rate, range, targets = "any" | "soldiers" | "vehicles", layer,
--     when = "always" | "manned" | "unmanned" (its image), gun = { fires = "<ordnance id>", damage, burst = { min, max }, interval, reload, ammo,
--     muzzle = { x, y }, cone, sound = "<sound global>", crew = "gunner" | "driver" | "any" | "none",
--     flame = true | { range, cone, width, chance, friendly } } }, ... } })
--       turrets that travel with what they sit on, turn to targets and fire (a variant takes
--       turrets too); each round is sent as the event turret_fired(vehicle, turret_id, target).
--   QM.Vehicles.turrets(vehicle)   { id, parent, x, y, angle, target, ammo } for each
--       crew: whose place has to be manned for the gun to fire (the gunner's). flame: a
--       flamethrower (QM.Fire.spray); ammo is its fuel, one for each puff.
--   QM.Vehicles.aim(vehicle, turret_id, target | nil)
--   QM.Vehicles.set(tag, { fixed_gun = true })   a vehicle with a turret fights with its main gun
--       fixed in the hull: it turns all of itself to its target, as the game's StuG does
--       (vehicle.turret = 0, bodyGun = 1). Its turret's image is drawn pointing as the hull does.
--   QM.Vehicles.set(tag, { dismounts = { unit = "grunt", count = 6 | { 4, 8 } } })   soldiers
--       who ride in it and get out at the front, one at a time as it meets the enemy, as the
--       game's trucks drop theirs (a variant takes dismounts too). unit: base, grunt, para or
--       french for an Allied vehicle (the soldiers the game makes for its AI), any Axis unit for
--       an Axis one (QM.Waves.soldier). count: how many ride in it as it comes; unset, as many
--       as the game puts in. The game's own call-ins that fill a truck after it spawns (the
--       deuce, the FFI car) keep their count. A vehicle that stops for infantry instead (the
--       game's tanks) never drops them. The game's code asks __qm_dismount as one gets out.
--       Those still in it when it is destroyed die with it: gibs = n of them in 100 are blown
--       apart, the rest leave a body (25, as in the game's trucks).
--   QM.Vehicles.set(tag, { machine_gun = { beam, tracer, casing, muzzle }, main_gun = { beam,
--       muzzle } })   what the shots of its own guns look like (looks_runtime.lua; feature
--       weapon_looks), and beam, tracer and casing on a turret's gun
-- Each new vehicle is sent as the event vehicle_spawned(vehicle) once its numbers are set.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Vehicles then
    local V = { sets = {}, swaps = {}, originals = {}, wrapped = {}, warned = {}, variants = {},
      bases = {}, byVariant = {}, exploWrapped = {}, wrecks = {}, debris = {} }
    _G.QM.Vehicles = V

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Vehicles", tostring(msg)) else print("[QM][Vehicles] " .. tostring(msg)) end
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
      extinguisher = "extinguisher", small_arms_kill = "qmSmallArmsKill", crew_hit = "qmCrewHit",
    }

    -- The chances in 100 the game rolls for a rifle or machine-gun hit, which it keeps in its
    -- code rather than on the vehicle: QuarterMaster keeps them on the vehicle.
    function V.game_chance(veh, field)
      if field == "qmSmallArmsKill" then return veh.tag == "goliath" and 25 or 0 end
      if field == "qmCrewHit" then return 25 end
      return nil
    end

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
      priest = { fn = "spawnPriest" },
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

    -- The vehicles with a main gun in a turret, which fixed_gun can fix in the hull. (Others have
    -- a turret and rounds the game never fires, as the M20.)
    V.TURRET_GUNS = { sherman = true, stuart = true, churchill = true, m10 = true, greyHound = true,
      panzer4 = true, panther = true, tiger = true, puma = true }

    -- The wreck the game leaves for a vehicle whose wreck is not <tag>_husk: another
    -- vehicle's image.
    V.HUSKS = { m20 = "greyHound_husk", churchill = "sherman_husk", howitzer = "m5_husk",
      germHowitzer = "m5_husk", landMattress = "m5_husk" }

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

    -- The tag a vehicle came with, for one the game gives another as it goes: a Weasel or a
    -- Kettenkrad with its crate still on it, a Pak 36 as it fires. It keeps its settings.
    V.CAME_AS = { weaselBoxed = "weasel", sdkfz2Boxed = "sdkfz2", pak36b = "pak36" }

    -- The settings that reach a vehicle, the broadest first: all, its side's, its tag's, its
    -- variant's.
    local function layers(tag, side, variant)
      local out = {}
      for _, key in ipairs({ "all", side or false, V.CAME_AS[tag] or false, tag }) do
        if key and V.sets[key] then out[#out + 1] = V.sets[key] end
      end
      local vr = variant and V.byVariant[variant]
      if vr and (vr.of == tag or vr.of == V.CAME_AS[tag]) then out[#out + 1] = vr end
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

    -- A variant's own image is shown as the vehicle's own image of that part is: at its size
    -- and in its place (a [sprites] rule's offset, draw_size, rotate, flip), so art drawn at
    -- twice the size works for a variant as for a reskin. One that has a size or place of its
    -- own already keeps it.
    local fitted = setmetatable({}, { __mode = "k" })
    local function fit(img, like)
      if img == nil or like == nil or img == like or fitted[img] then return end
      fitted[img] = true
      local S = _G.QM and _G.QM.Sprites
      if not (S and S.matchSize and S.scaleOf and S.transformOf) then return end
      pcall(function()
        local sx, sy = S.scaleOf(img)
        if sx ~= 1 or sy ~= 1 or S.transformOf(img) ~= nil then return end
        S.matchSize(img, like)
        local t = S.transformOf(like)
        if t ~= nil then S.setTransform(img, t) end
      end)
    end

    -- A variant's images as globals the game draws: <art><part>, its own or the vehicle's.
    function V.build_art(vr)
      local tag, art = vr.of, vr.art
      -- The vehicle's parts first, then the globals: a new global set while pairs(_G) walks
      -- the table makes the walk undefined (a part can be skipped).
      local found = {}
      for k, v in pairs(_G) do
        if type(k) == "string" and k:sub(1, #tag) == tag then
          local part = k:sub(#tag + 1)
          if part ~= "" and is_part(part) then found[part] = v end
        end
      end
      for part, v in pairs(found) do rawset(_G, art .. part, image(vr.images[part]) or v) end
      for part, img in pairs(vr.images) do
        local i = image(img)
        if i then
          fit(i, found[part])
          rawset(_G, art .. part, i)
        end
      end
      if type(vr.debris) == "table" and #vr.debris > 0 then
        local i = 1
        while rawget(_G, tag .. "_debris" .. i) ~= nil do
          local d = image(vr.debris[((i - 1) % #vr.debris) + 1])
          if d then
            fit(d, rawget(_G, tag .. "_debris" .. i))   -- the first piece it stands in for
            rawset(_G, art .. "_debris" .. i, d)
          end
          i = i + 1
        end
        -- Its pieces also stand in for other vehicles' its wreck throws, as a reskin's do.
        vr.debris_names = {}
        for k, x in ipairs(vr.debris) do
          local name = type(x) == "string" and x or "qmdebris:" .. art .. ":" .. k
          if type(x) ~= "string" then rawset(_G, name, x) end
          vr.debris_names[k] = name
        end
      else
        vr.debris_names = nil
      end
      vr.built = true
    end

    -- damage_from as a mod writes it, checked: { front, side, rear } of the ones given.
    local function shares_of(t, who)
      local out = {}
      for k, v in pairs(type(t) == "table" and t or { [""] = t }) do
        if (k == "front" or k == "side" or k == "rear") and type(v) == "number" and v >= 0 and v < math.huge then out[k] = v
        else warn(tostring(who) .. ": damage_from is { front, side, rear }, each 0 or more; " .. tostring(k) .. " left out") end
      end
      local M = _G.QM.Damage
      if M and next(out) then M.shares = true M.install() end
      return out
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
      if keys.damage_from ~= nil then vr.damage_from = shares_of(keys.damage_from, id) end
      if keys.call_signs ~= nil then vr.call_signs = keys.call_signs end
      if keys.overlays ~= nil then vr.overlays = V.overlays_of(keys.overlays, id) end
      if keys.fires ~= nil then vr.fires = V.fires_of(keys, id) end
      if keys.turrets ~= nil then vr.turrets = V.turrets_of(keys.turrets, id) end
      if keys.dismounts ~= nil then vr.dismounts = V.dismounts_of(keys.dismounts, id) end
      if keys.fixed_gun ~= nil then vr.fixed_gun = keys.fixed_gun == true end
      V.read_guns(vr, keys, id)
      vr.built = false
      V.wrap()
      -- One that comes while a battle is on may be what a save's wrecks and pieces are drawn as.
      if V.begun then V.tidy() end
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

    -- A vehicle's own wreck: an image (kept as the global qmwreck:<tag>, shown in the box of
    -- the game's wreck for it) or the name of an image global. nil: the game's again.
    function V.set_wreck(tag, x)
      if x == nil or x == false then V.wrecks[tag] = nil return true end
      if type(x) == "string" then
        V.wrecks[tag] = { name = x }
      elseif type(x) == "userdata" or type(x) == "table" then
        local name = "qmwreck:" .. tag
        rawset(_G, name, x)
        V.wrecks[tag] = { name = name, image = x }
      else
        warn(tag .. ": wreck is an image or an image's name") return false
      end
      return true
    end

    -- The global a vehicle's own wreck is drawn as; an image of its own is sized like the
    -- game's wreck for it, once.
    function V.wreck_name(tag)
      local w = V.wrecks[tag]
      if not w then return nil end
      if w.image and not w.sized then
        local S = _G.QM and _G.QM.Sprites
        local box = rawget(_G, tag .. "_husk") or rawget(_G, V.HUSKS[tag] or "")
        if S and S.matchSize and box ~= nil and box ~= w.image then
          w.sized = S.matchSize(w.image, box) ~= false
        end
      end
      return w.name
    end

    -- A vehicle's own debris: images (kept as the globals qmdebris:<tag>:<n>) or the names of
    -- image globals. nil or an empty list: the game's pieces again.
    function V.set_debris(tag, list, sized)
      if list == nil or list == false or (type(list) == "table" and #list == 0) then
        V.debris[tag] = nil
        return true
      end
      if type(list) ~= "table" then warn(tag .. ": debris is a list of images or images' names") return false end
      local names = {}
      for i, x in ipairs(list) do
        if type(x) == "string" then
          names[#names + 1] = x
        else
          local name = "qmdebris:" .. tag .. ":" .. i
          rawset(_G, name, x)
          if i <= (tonumber(sized) or 0) then fitted[x] = true end
          names[#names + 1] = name
        end
      end
      V.debris[tag] = names
      return true
    end

    -- A wreck and its debris: the variant's own images, else the vehicle's own wreck.
    function V.wrap_explo(tag)
      local name = tag .. "Explo"
      if V.exploWrapped[tag] or type(rawget(_G, name)) ~= "function" then return end
      V.exploWrapped[tag] = true
      wrap(name, function(orig) return function(veh, ...)
        local p = _G.player
        local nd = p and type(p.deco) == "table" and #p.deco or 0
        local np = p and type(p.particles) == "table" and #p.particles or 0
        local riders = V.take_riders(veh)
        local r = { orig(veh, ...) }
        if riders > 0 then V.kill_riders(veh, riders, (...)) end
        local art = type(veh) == "table" and veh.qmArt
        if p then
          -- The wreck: whichever husk the game left (its own or another vehicle's).
          local vr = type(veh) == "table" and veh.qmVariant and V.byVariant[veh.qmVariant]
          local to
          if art and vr and vr.of == tag and vr.images._husk ~= nil then to = art .. "_husk" end
          if (not to or rawget(_G, to) == nil) and V.wrecks[tag] then to = V.wreck_name(tag) end
          for i = nd + 1, to and type(p.deco) == "table" and #p.deco or 0 do
            local d = p.deco[i]
            if type(d) == "table" and type(d.name) == "string" and d.name:sub(-5) == "_husk"
              and d.name ~= to and rawget(_G, to) ~= nil then
              d.qmBase, d.name, d.qmOwn = d.qmBase or d.name, to, nil
            end
          end
        end
        -- Its debris: a variant's own pieces; else, with pieces of its own (a variant's, else
        -- V.debris), each piece of another vehicle's the game throws for it is one of its own,
        -- in turn.
        local vr = type(veh) == "table" and veh.qmVariant and V.byVariant[veh.qmVariant]
        local own, n = vr and vr.of == tag and vr.debris_names or V.debris[tag], 0
        if (art or own) and p then
          for i = np + 1, type(p.particles) == "table" and #p.particles or 0 do
            local q = p.particles[i]
            local s = type(q) == "table" and q.sprite
            if type(s) == "string" and s:find("_debris_?%d+$") then
              local mine = s:sub(1, #tag + 7) == tag .. "_debris"
              if art and mine and rawget(_G, art .. s:sub(#tag + 1)) then
                q.qmBase, q.sprite = s, art .. s:sub(#tag + 1)
              elseif own and not mine then
                n = n + 1
                local to = own[((n - 1) % #own) + 1]
                local img = rawget(_G, to)
                if img ~= nil then
                  fit(img, rawget(_G, s))
                  q.qmBase, q.sprite = s, to
                end
              end
            end
          end
        end
        return (table.unpack or unpack)(r)
      end end)
    end

    function V.get(tag)
      local s = V.sets[tag]
      if not s then
        if not (V.swaps[tag] or V.wrecks[tag] or V.debris[tag]) then return nil end
        s = { stats = {}, scale = {} }
      end
      local copy = { stats = {}, scale = {}, deflect = s.deflect, deflect_behind = s.deflect_behind,
        damage_from = s.damage_from, call_signs = s.call_signs, swap = V.swaps[tag], wreck = V.wrecks[tag] and V.wrecks[tag].name,
        debris = V.debris[tag], overlays = s.overlays, fires = s.fires, turrets = s.turrets,
        dismounts = s.dismounts, fixed_gun = s.fixed_gun, machine_gun = s.machine_gun, main_gun = s.main_gun }
      for k, v in pairs(s.stats) do copy.stats[k] = v end
      for k, v in pairs(s.scale) do copy.scale[k] = v end
      return copy
    end

    function V.set(tag, t, mod_id)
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
      if t.weight ~= nil then
        if V.GROUPS[tag] then warn("weight: one vehicle at a time, not " .. tag) else V.base(tag, t.weight) end
      end
      if t.deflect ~= nil then s.deflect = tonumber(t.deflect) end
      if t.deflect_behind ~= nil then s.deflect_behind = tonumber(t.deflect_behind) end
      if t.damage_from ~= nil then s.damage_from = shares_of(t.damage_from, tag) end
      if t.call_signs ~= nil then
        s.call_signs = (type(t.call_signs) == "table" and #t.call_signs > 0) and t.call_signs or nil
      end
      if t.swap ~= nil then V.swap(tag, t.swap) end
      local wreck = t.wreck
      if t.wreck_file ~= nil then
        local D = _G.QM and _G.QM.Data
        wreck = D and D.image and D.image(t.wreck_file) or nil
        if not wreck then warn(tag .. ": wreck file not loaded; the game's wreck stays") end
      end
      if wreck ~= nil then
        if V.GROUPS[tag] then warn("wreck: one vehicle at a time, not " .. tag) else V.set_wreck(tag, wreck) end
      end
      if t.debris ~= nil then
        if V.GROUPS[tag] then warn("debris: one vehicle at a time, not " .. tag) else V.set_debris(tag, t.debris) end
      end
      if t.overlays ~= nil then s.overlays = V.overlays_of(t.overlays, tag) end
      if t.turrets ~= nil then s.turrets = V.turrets_of(t.turrets, tag, mod_id) end
      if t.dismounts ~= nil then s.dismounts = V.dismounts_of(t.dismounts, tag) end
      if t.fixed_gun ~= nil then s.fixed_gun = t.fixed_gun == true end
      V.read_guns(s, t, tag)
      if t.fires ~= nil then
        s.fires = V.fires_of(t, tag, mod_id)
      elseif t.muzzle ~= nil then
        warn(tag .. ": muzzle goes with fires; left out")
      end
      V.wrap()
      return true
    end

    -- A new vehicle's numbers: each stat the most specific layer sets (else the game's), times
    -- every layer's scale; a whole number stays whole. Health sets max health too unless that
    -- is set on its own.
    function V.apply(veh)
      if type(veh) ~= "table" then return end
      if veh.qmVariant == nil and V.wanted ~= false then
        local vr = V.wanted or pick_variant(veh.tag)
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
        if value == nil and mult[k] then value = V.game_chance(veh, field) end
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
      -- Its main gun fixed in the hull, as the game's StuG has it.
      local fixed
      for _, l in ipairs(ls) do if l.fixed_gun ~= nil then fixed = l.fixed_gun end end
      if fixed and V.TURRET_GUNS[veh.tag] and (tonumber(veh.turret) or 0) > 0 and (tonumber(veh.cannonAmmo) or 0) > 0 then
        veh.turret, veh.bodyGun, veh.turretSpeed, veh.qmFixedGun = 0, 1, 0, true
        if (tonumber(veh.pivotSpeed) or 0) <= 0 then veh.pivotSpeed = 0.2 end
        veh.turretCurrentAngle = veh.rotation
      end
      -- The soldiers riding in it: the most specific layer's. Each seat the game fills with an
      -- unnamed soldier (1) is one of them as he gets out; a soldier of the player's keeps his.
      for i = #ls, 1, -1 do
        local d = ls[i].dismounts
        if d then
          veh.qmDismount, veh.qmDismountGibs = d.unit, d.gibs
          if d.count then
            local lo, hi = d.count[1], d.count[2]
            local n = hi > lo and (lo + random(hi - lo + 1) - 1) or lo
            local pax = {}
            for _, id in ipairs(type(veh.passengers) == "table" and veh.passengers or {}) do
              if id ~= 1 then pax[#pax + 1] = id end
            end
            for _ = 1, n do pax[#pax + 1] = 1 end
            veh.passengers = pax
            if (tonumber(veh.maxPassengers) or 0) < #pax then veh.maxPassengers = #pax end
          end
          break
        end
      end
    end

    -- dismounts as a mod writes them, checked: { unit, count = { min, max } | nil }.
    V.DISMOUNT_MAKERS = { base = "createGI", grunt = "createGrunt", para = "createPara", french = "createFrenchy" }
    function V.dismounts_of(d, who)
      if type(d) ~= "table" or type(d.unit) ~= "string" then
        warn(who .. ": dismounts is { unit = \"grunt\", count = 6 }; left out")
        return nil
      end
      local c = d.count
      local count
      if type(c) == "number" then
        count = { math.floor(c), math.floor(c) }
      elseif type(c) == "table" and tonumber(c[1]) and tonumber(c[2]) then
        count = { math.floor(tonumber(c[1])), math.floor(tonumber(c[2])) }
      elseif c ~= nil then
        warn(who .. ": dismounts.count is a number or { min, max }; the game's count stays")
      end
      if count and (count[1] < 0 or count[2] < count[1] or count[2] < 1) then
        warn(who .. ": dismounts.count is 1 or more, or { min, max } with 0 <= min <= max; the game's count stays")
        count = nil
      end
      local gibs = tonumber(d.gibs)
      if d.gibs ~= nil and not (gibs and gibs >= 0 and gibs <= 100) then
        warn(who .. ": dismounts.gibs is a percent from 0 to 100; the game's 25 stays")
        gibs = nil
      end
      return { unit = d.unit, count = count, gibs = gibs }
    end

    -- Riders still in a vehicle as it is destroyed. The game leaves bodies only from its trucks
    -- and light cars, as its own soldiers; a vehicle's dismounts die as what they are, from any
    -- vehicle. Taken out before the game's code runs, so it leaves none for them itself.
    function V.take_riders(veh)
      if type(veh) ~= "table" or type(veh.qmDismount) ~= "string" or type(veh.passengers) ~= "table" then return 0 end
      local n, rest = 0, {}
      for _, id in ipairs(veh.passengers) do
        if id == 1 then n = n + 1 else rest[#rest + 1] = id end
      end
      if n > 0 then veh.passengers = rest end
      return n
    end

    function V.kill_riders(veh, n, at)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or type(p.deco) ~= "table" or type(at) ~= "table" or type(at.x) ~= "number" then return end
      local unit = veh.qmDismount
      local tag = unit ~= "base" and unit or (veh.faction == "axis" and "axis" or "allied")
      if rawget(_G, tag .. "_dead") == nil then tag = veh.faction == "axis" and "axis" or "allied" end
      local gib = rawget(_G, "fakeGib")
      for _ = 1, n do
        local x, y = at.x + 100 - random(200), at.y + 100 - random(200)
        if type(gib) == "function" and random(100) <= (tonumber(veh.qmDismountGibs) or 25) then
          gib(x, y, veh.faction)
        else
          local d = { name = tag .. "_dead", x = x, y = y, size = 5.1, rotation = math.rad(random(360)) }
          p.deco[#p.deco + 1] = d
          if type(rawget(_G, "__qm_art_deco")) == "function" then
            pcall(__qm_art_deco, d, { tag = tag, faction = veh.faction }, "_dead")
          end
        end
      end
    end

    -- The drawing code asks this where it checks for a turret: a gun fixed in the hull keeps its
    -- turret's image, pointing as the hull does.
    _G.__qm_fixed_turret = function(veh)
      if type(veh) ~= "table" or not veh.qmFixedGun then return false end
      veh.turretCurrentAngle = veh.rotation
      return true
    end

    -- The game's code asks this as a vehicle drops one of its unnamed soldiers: true when the
    -- vehicle's dismounts made him (beside it, as the game's deuce drops a grunt); false leaves
    -- him to the game (the Axis's soldier, the FFI car's, the deuce's, or no one).
    _G.__qm_dismount = function(veh)
      if type(veh) ~= "table" or type(veh.qmDismount) ~= "string" then return false end
      local unit = veh.qmDismount
      local x, y = tonumber(veh.x) or 0, tonumber(veh.y) or 0
      if veh.faction == "axis" then
        local W = _G.QM and _G.QM.Waves
        if not (W and W.UNITS and W.UNITS[unit] and W.soldier) then
          warn_once("dismount:" .. unit, "dismounts: \"" .. unit .. "\" is not an Axis unit; the game's soldier gets out")
          return false
        end
        local d = W.soldier(unit, x + 130, y + 30 - random(60))
        if not d then return false end
        -- As the game's: in Trench Warfare he makes for the nearest trench.
        local p = rawget(_G, "player")
        local home = rawget(_G, "getAxisDismountHomeTrench")
        if type(p) == "table" and p.mnb2SubGame == 8 and type(home) == "function" then
          d.trenchHome = home(d)
          d.targetx = d.trenchHome
        end
        return true
      end
      local fn = rawget(_G, V.DISMOUNT_MAKERS[unit] or "")
      if type(fn) ~= "function" then
        warn_once("dismount:" .. unit, "dismounts: \"" .. unit .. "\" is not an Allied unit that gets out (base, grunt, para, french); the game's own")
        return false
      end
      fn(x + 30 - random(60), y + 30 - random(60), "")
      return true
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

    -- How much of a hit's damage a vehicle takes from a side: the most specific layer that says.
    function V.damage_from(veh, side)
      local share = 1
      for _, l in ipairs(side and layers(veh.tag, veh.faction, veh.qmVariant) or {}) do
        share = l.damage_from and l.damage_from[side] or share
      end
      return share
    end

    -- The game asks this where it used to check for a Tiger or Churchill: true when the hit
    -- goes in. Front or behind is the game's own shooterBehind, asked only for a vehicle that
    -- deflects and with a shooter or the direction of the shot (it prints an error for an
    -- explosion with neither, which counts as from the front). A top-attack round's explosion
    -- always goes in: it hits the top.
    _G.__qm_veh_struck = function(veh, shooter)
      local d, b = V.deflect(veh)
      if d <= 0 and b <= 0 then return true end
      local G = _G.QM and _G.QM.Ordnance
      if G and type(G.topAttackNow) == "function" and G.topAttackNow() then return true end
      local sb = rawget(_G, "shooterBehind")
      local behind = false
      if (type(shooter) == "table" or type(shooter) == "number") and type(sb) == "function" then behind = sb(veh, shooter) and true or false end
      local chance = behind and b or d
      if chance <= 0 then return true end
      if chance >= 100 then return false end
      return random(100) > chance
    end

    -- The game's rolls for a rifle or machine-gun hit ask this: true when the chance in 100 the
    -- vehicle carries (or the game's) comes up, rolled as the game rolls (randNbr(100) < chance).
    -- plus: the shooter's soft-skin bonus, for a crew hit. 100 or more always comes up.
    _G.__qm_veh_chance = function(veh, field, default, plus)
      local chance = (type(veh) == "table" and tonumber(veh[field])) or default
      chance = chance + (tonumber(plus) or 0)
      if chance >= 100 then return true end
      if chance <= 0 then return false end
      local rn = rawget(_G, "randNbr")
      if type(rn) == "function" then return rn(100) < chance end
      return random(100) < chance
    end

    -- Asked first when a rifle or machine-gun round hits a vehicle: a vehicle with a
    -- small_arms_kill is destroyed when it comes up (the Goliath rolls its own in the game's
    -- code, so it is left to that).
    _G.__qm_small_arms_kill = function(veh, shooter)
      if type(veh) ~= "table" or veh.tag == nil or veh.tag == "goliath" then return false end
      if (tonumber(veh.qmSmallArmsKill) or 0) <= 0 then return false end
      if _G.__qm_veh_chance(veh, "qmSmallArmsKill", 0) then
        if not __qm_veh_kill or __qm_veh_kill(veh, "shot", shooter) then veh.health = 0 end
        return true
      end
      return false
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

    -- One of the game's own (`only`: of this tag) that nothing comes in place of: it is there for
    -- the game's next lines, which change the last vehicle in the list, and gone after.
    local function gone(orig, only, ...)
      local list = _G.player and _G.player.deployedVehicles
      local before = type(list) == "table" and #list or 0
      local r = orig(...)
      local v = type(list) == "table" and #list > before and list[#list]
      if type(v) == "table" and (not only or v.tag == only) then
        v.qmGone = true
        v.hidden = 1
        V.wrap_cleanup()
      end
      return r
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
          -- V.swapping: a Tiger sent for a bike sends a bike of its own early in the Campaign.
          local to = w and V.swapping ~= tag and pick(w) or tag
          if to == tag or to == nil then return orig(...) end
          if to == "none" then return gone(orig, tag, ...) end
          local other = V.SPAWN[to]
          if not other or (other.xy or false) ~= (sp.xy or false) then
            warn_once("swap:" .. tag .. ">" .. tostring(to), tag .. " can't be swapped for " .. tostring(to))
            return orig(...)
          end
          -- A swapped-to vehicle that is swapped itself spawns as it is, so swaps never loop.
          local fn = V.swaps[to] and V.originals[to] or rawget(_G, other.fn)
          if type(fn) ~= "function" then return orig(...) end
          local list = _G.player and _G.player.deployedVehicles
          local before, outer = type(list) == "table" and #list, V.swapping
          V.swapping = tag
          local r = fn(...)
          V.swapping = outer
          -- The game holds some vehicles back early in the Campaign: then nothing comes.
          if before and #list == before then return gone(orig, nil, ...) end
          return r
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

    -- Room a vehicle takes as it comes onto the map: along the map, across it.
    V.ROOM = { 240, 110 }

    -- A gun the game spawns at a spot it gives (V.SPAWN's xy: the naval gun in its bunker, the
    -- R35 turret on its Tobruk, the armoured train's cannon, the Bofors and .50 the player puts
    -- down) can't move and stands where it was put, on its structure.
    function V.fixed(veh)
      local sp = type(veh) == "table" and V.SPAWN[veh.tag]
      return sp and sp.xy or false
    end

    -- A vehicle that comes onto the map on top of another, or in a building, is moved to the
    -- nearest clear spot: back the way it came first, a road along the map before open ground
    -- where a map type has one there. Wrecks count as vehicles.
    function V.settle(veh)
      local p = rawget(_G, "player")
      if type(veh) ~= "table" or type(p) ~= "table" or type(veh.x) ~= "number" or type(veh.y) ~= "number" then return false end
      local list = type(p.deployedVehicles) == "table" and p.deployedVehicles or {}
      local Map = _G.QM and _G.QM.Map
      local occ = {}
      if Map and Map.occupied then
        for _, o in ipairs(Map.occupied()) do
          if o[2] == "building" then occ[#occ + 1] = o end
        end
      end
      local W, H = V.ROOM[1], V.ROOM[2]
      local lowest = (type(__qm_h) == "function" and __qm_h() or 720) - 60
      local function free(x, y)
        if y < 60 or y > lowest then return false end
        for _, o in ipairs(list) do
          if o ~= veh and type(o) == "table" and type(o.x) == "number" and type(o.y) == "number"
              and math.abs(o.x - x) < W and math.abs(o.y - y) < H then
            return false
          end
        end
        return #occ == 0 or Map.fits_in(occ, { x - W / 2, y - H / 2, x + W / 2, y + H / 2 }, { pad = 10 })
      end
      local lanes = {}
      local Mt = _G.QM and _G.QM.Maps
      local plan = Mt and type(p.qmMapType) == "string" and p.qmRoadsAlong
      for _, r in ipairs(type(plan) == "table" and plan or {}) do lanes[#lanes + 1] = r end
      local function lane(x)
        -- The stretch that holds x first (a bending road comes in stretches), then one near it.
        for _, r in ipairs(lanes) do
          if x >= math.min(r[1], r[2]) and x <= math.max(r[1], r[2]) then return r[3] end
        end
        for _, r in ipairs(lanes) do
          if x >= r[1] - 400 and x <= r[2] + 400 then return r[3] end
        end
        return nil
      end
      local on = lane(veh.x)
      if free(veh.x, veh.y) and (not on or math.abs(veh.y - on) <= 40) then return false end
      local dir = veh.faction == "axis" and 1 or -1
      local xs = {}
      for step = 0, 10 do
        local x = veh.x + dir * step * (W + 20)
        if x >= 40 then xs[#xs + 1] = x end
      end
      for step = 1, 10 - #xs + 1 do xs[#xs + 1] = veh.x - dir * step * (W + 20) end
      local function put(x, y)
        veh.x, veh.y = x, y
        if veh.targety ~= nil then veh.targety = y end
        return true
      end
      -- The road first: here, then a few lengths back along it.
      for i, x in ipairs(xs) do
        if i > 4 then break end
        local ly = lane(x)
        if ly and free(x, ly) then return put(x, ly) end
      end
      if free(veh.x, veh.y) then return false end
      for _, x in ipairs(xs) do
        for d = 0, 600, 30 do
          if free(x, veh.y + d) then return put(x, veh.y + d) end
          if free(x, veh.y - d) then return put(x, veh.y - d) end
        end
      end
      return false
    end

    -- A vehicle now, as the game spawns it (its spawn function, with every mod's settings).
    function V.spawn(tag, x, y, opts)
      opts = type(opts) == "table" and opts or {}
      local sp = V.SPAWN[tag]
      local wanted = opts.variant
      if wanted then
        wanted = V.byVariant[wanted]
        if not wanted or wanted.of ~= tag then
          local ids = {}
          for _, vr in ipairs(V.variants[tag] or {}) do ids[#ids + 1] = vr.id end
          warn("spawn: " .. tostring(opts.variant) .. " is not a variant of " .. tostring(tag) .. "; it has " .. (#ids > 0 and table.concat(ids, ", ") or "none"))
          return nil
        end
      end
      if opts.side ~= nil and opts.side ~= "allied" and opts.side ~= "axis" then warn("spawn: side is allied or axis, not " .. tostring(opts.side)) return nil end
      if not sp then warn("spawn: " .. tostring(tag) .. " has no spawn function") return nil end
      local fn = rawget(_G, sp.fn)
      local list = _G.player and _G.player.deployedVehicles
      if type(fn) ~= "function" or type(list) ~= "table" then return nil end
      local before = #list
      if wanted ~= nil or opts.side then V.wrap() end
      V.wanted, V.side = wanted, opts.side
      local ok, err = pcall(fn, x or sp.xy and 0 or nil, y or sp.xy and 0 or nil)
      V.wanted, V.side = nil, nil
      if not ok then error(err, 0) end
      if #list <= before then return nil end
      local v = list[#list]
      if v.qmGone then return nil end
      if not sp.xy and x then v.x = x end
      if not sp.xy and y then v.y = y v.targety = y end
      if (x or y) and not V.fixed(v) then pcall(V.settle, v) end
      return v
    end

    -- A new vehicle on the other side: it looks and drives that way, and is as visible as that
    -- side's are (the player sees his own; the enemy's show once spotted).
    function V.join(veh, side)
      local turned = math.rad(side == "allied" and 270 or 90)
      veh.faction, veh.rotation, veh.intendedRotation = side, turned, turned
      veh.turretCurrentAngle, veh.turretTargetAngle = turned, turned
      veh.flagged = side == "allied" and 100 or 0
      if tonumber(veh.x) then veh.targetx = veh.x end
    end

    -- standarize ends every spawn: the vehicle's numbers are set there, once.
    function V.wrap()
      if not V.std_wrapped and type(rawget(_G, "standarize")) == "function" then
        V.std_wrapped = true
        wrap("standarize", function(orig) return function(veh, ...)
          local r = orig(veh, ...)
          if type(veh) == "table" and not veh.qmMade then
            veh.qmMade = true
            if V.side and V.side ~= veh.faction then V.join(veh, V.side) end
            local ok, err = pcall(V.apply, veh)
            if not ok then warn("a " .. tostring(veh.tag) .. ": " .. tostring(err)) end
            if not V.fixed(veh) then
              ok, err = pcall(V.settle, veh)
              if not ok then warn("a " .. tostring(veh.tag) .. ": " .. tostring(err)) end
            end
            local E = _G.QM and _G.QM.Events
            if E and E.emit then E.emit("vehicle_spawned", veh) end
          end
          return r
        end end)
      end
      if V.looks then V.wrap_shells() end
      for tag in pairs(V.swaps) do V.wrap_spawn(tag) end
      for tag in pairs(V.variants) do V.wrap_explo(tag) end
      for tag in pairs(V.wrecks) do V.wrap_explo(tag) end
      for tag in pairs(V.debris) do V.wrap_explo(tag) end
      for _, vr in pairs(V.byVariant) do if vr.dismounts then V.wrap_explo(vr.of) end end
      for tag, s in pairs(V.sets) do
        if s.dismounts and not V.GROUPS[tag] then V.wrap_explo(tag) end
        if s.dismounts and V.GROUPS[tag] then for t in pairs(V.SPAWN) do V.wrap_explo(t) end end
      end
      for after, before in pairs(V.CAME_AS) do if V.exploWrapped[before] then V.wrap_explo(after) end end
      if V.wrap_tick then V.wrap_tick() end
    end

    -- Overlay parts: images drawn on a vehicle over the game's own (hatches, a remote weapon
    -- station, a rotor). The most specific layer that sets overlays gives a vehicle's: a
    -- variant's over its tag's, over its side's, over all's; {} takes them away.
    local OVERLAY_KEYS = {
      follows = { body = true, turret = true, target = true },
      layer = { above_body = true, above_turret = true, top = true },
      when = { always = true, moving = true, stopped = true, firing = true, manned = true, unmanned = true },
      gun = { any = true, main = true, coax = true },
    }
    local OVERLAY_DEFAULTS = { follows = "body", layer = "above_body", when = "always", gun = "any" }

    local function pair(x, what, label)
      if x == nil then return nil end
      if type(x) == "table" and type(x[1]) == "number" and type(x[2]) == "number" then return { x[1], x[2] } end
      warn(label .. ": " .. what .. " is { x, y }; left out")
      return nil
    end

    -- A list of overlays as a mod writes them, checked: each with its image loaded.
    function V.overlays_of(list, who)
      if type(list) ~= "table" then warn(who .. ": overlays is a list of tables") return nil end
      local out = {}
      for i, o in ipairs(list) do
        local label = who .. ": overlays[" .. i .. "]"
        if type(o) ~= "table" then
          warn(label .. " is a table; left out")
        else
          local img = image(o.image)
          if not img and o.image_file then
            local D = _G.QM and _G.QM.Data
            img = D and D.image and D.image(o.image_file) or nil
          end
          if not img then
            warn(label .. ": its image is not loaded; left out")
          else
            local c = { image = img, spin = tonumber(o.spin) or 0, flash = tonumber(o.flash) or 0.15,
              range = tonumber(o.range) or 600, turn_rate = tonumber(o.turn_rate) or 180 }
            for key, allowed in pairs(OVERLAY_KEYS) do
              local v = o[key]
              if v ~= nil and not allowed[v] then
                warn(label .. ": " .. key .. " \"" .. tostring(v) .. "\" is not known; " .. OVERLAY_DEFAULTS[key])
                v = nil
              end
              c[key] = v or OVERLAY_DEFAULTS[key]
            end
            c.size = pair(o.size, "size", label)
            c.offset = pair(o.offset, "offset", label) or { 0, 0 }
            c.pivot = pair(o.pivot, "pivot", label) or { 0, 0 }
            out[#out + 1] = c
          end
        end
      end
      return out
    end

    -- A vehicle's overlays: the most specific layer's.
    function V.overlays(veh)
      if type(veh) ~= "table" then return nil end
      local ls = layers(veh.tag, veh.faction, veh.qmVariant)
      for i = #ls, 1, -1 do
        if ls[i].overlays then return ls[i].overlays end
      end
      return nil
    end

    -- What the overlays keep for a vehicle between frames: kept here, out of the save.
    local seen = setmetatable({}, { __mode = "k" })
    V.seen = seen

    local function clock()
      local t = _G.love and _G.love.timer and _G.love.timer.getTime
      return t and t() or os.clock()
    end
    V.clock = clock

    local function wrap_pi(a) return (a + math.pi) % (2 * math.pi) - math.pi end

    local function body_angle(veh) return tonumber(veh.rotation) or 0 end
    local function turret_angle(veh)
      if (tonumber(veh.secondTurret) or 0) > 0 and veh.secondTurretCurrentRotation then return veh.secondTurretCurrentRotation end
      if (tonumber(veh.turret) or 0) > 0 and veh.turretCurrentAngle then return veh.turretCurrentAngle end
      return body_angle(veh)
    end

    local function alive(u)
      return type(u) == "table" and type(u.x) == "number" and type(u.y) == "number"
        and (u.health == nil or u.health > 0) and (u.dead == nil or u.dead == 0)
    end
    local function enemy(veh, u)
      return u ~= veh and alive(u) and u.faction ~= nil and u.faction ~= veh.faction
    end
    local function within(veh, u, range)
      local dx, dy = u.x - veh.x, u.y - veh.y
      return dx * dx + dy * dy <= range * range
    end

    -- What an overlay that follows the target aims at: the target a mod's Lua ordered
    -- (QM.AI.target), the gun's last target, the machine gun's, else the nearest enemy within
    -- range (looked for twice a second).
    local function aim_at(veh, st, i, range, t)
      local p = _G.player or {}
      local AI = _G.QM and _G.QM.AI
      local ordered = AI and AI.orders and AI.orders[veh]
      if ordered and ordered.target and enemy(veh, ordered.target) and within(veh, ordered.target, range) then
        return ordered.target
      end
      if st.target and t - (st.targetAt or -1e9) < 5 and enemy(veh, st.target) and within(veh, st.target, range) then
        return st.target
      end
      local id = tonumber(veh.coaxTgt)
      if id and id > 0 then
        local list = (tonumber(veh.vehicleTarget) or 0) == 0 and p.deployedTroops or p.deployedVehicles
        local u = type(list) == "table" and list[id] or nil
        if u and enemy(veh, u) and within(veh, u, range) then return u end
      end
      st.found = st.found or {}
      st.scan = st.scan or {}
      local f = st.found[i]
      if f and t - (st.scan[i] or -1e9) < 0.5 and enemy(veh, f) and within(veh, f, range) then return f end
      st.scan[i] = t
      local best, bd = nil, range * range
      for _, list in ipairs({ p.deployedTroops or {}, p.deployedVehicles or {} }) do
        for _, u in ipairs(list) do
          if enemy(veh, u) then
            local dx, dy = u.x - veh.x, u.y - veh.y
            local d = dx * dx + dy * dy
            if d <= bd then best, bd = u, d end
          end
        end
      end
      st.found[i] = best
      return best
    end

    -- Where an overlay sits and how it turns: (x, y, the angle it is drawn at).
    local function place(veh, o, st, i)
      local mount = o.follows == "turret" and turret_angle(veh) or body_angle(veh)
      local c, s = math.cos(mount), math.sin(mount)
      local x = veh.x + o.offset[1] * c - o.offset[2] * s
      local y = veh.y + o.offset[1] * s + o.offset[2] * c
      local a = (o.follows == "target" and st.aim[i]) or mount
      return x, y, a + math.rad(st.spun[i] or 0)
    end

    -- Once a frame, before the vehicle's overlays are drawn: moving or not, the guns, spin and
    -- aim.
    function V.step_overlays(veh, list)
      local t = clock()
      local st = seen[veh]
      if not st then
        st = { t = t, x = veh.x, y = veh.y, movedAt = -1e9, main = -1e9, coax = -1e9, aim = {}, spun = {} }
        seen[veh] = st
      end
      local dt = math.max(0, math.min(0.25, t - st.t))
      st.t = t
      if veh.x ~= st.x or veh.y ~= st.y then st.movedAt = t end
      st.x, st.y = veh.x, veh.y
      local ammo = tonumber(veh.coaxCurrentAmmo)
      if ammo and st.ammo and ammo < st.ammo then st.coax = t end
      st.ammo = ammo
      for i, o in ipairs(list) do
        if o.spin ~= 0 then st.spun[i] = ((st.spun[i] or 0) + o.spin * dt) % 360 end
        if o.follows == "target" then
          local mount = body_angle(veh)
          local x, y = place(veh, { follows = "body", offset = o.offset }, st, i)
          local u = aim_at(veh, st, i, o.range, t)
          local want = u and (math.atan2 and math.atan2(y - u.y, x - u.x) or math.atan(y - u.y, x - u.x)) + math.pi / 2 or mount
          local cur = st.aim[i] or mount
          local d = wrap_pi(want - cur)
          local step = math.rad(o.turn_rate) * dt
          if math.abs(d) <= step then cur = want else cur = cur + (d > 0 and step or -step) end
          st.aim[i] = wrap_pi(cur)
        end
      end
      return st
    end

    -- Whether the vehicle's gunner is in, as the game draws its gunner (a vehicle without one
    -- counts as manned).
    local function manned(veh)
      local g = type(veh) == "table" and veh.gunner
      return not (type(g) == "number" and g <= 0)
    end
    V.manned = manned

    local function shown(o, st, t, veh)
      if o.when == "always" then return true end
      if o.when == "manned" then return manned(veh) end
      if o.when == "unmanned" then return not manned(veh) end
      local moving = t - st.movedAt < 0.25
      if o.when == "moving" then return moving end
      if o.when == "stopped" then return not moving end
      local at = (o.gun == "main" and st.main) or (o.gun == "coax" and st.coax) or math.max(st.main, st.coax)
      return t - at <= o.flash
    end

    -- The drawing code asks this at each layer of a vehicle it draws.
    function V.draw_overlays(veh, layer)
      local list = V.overlays(veh)
      if not list or #list == 0 then return end
      local st = seen[veh]
      if layer == "above_body" or not st then st = V.step_overlays(veh, list) end
      local g = _G.love and _G.love.graphics
      if not g then return end
      for i, o in ipairs(list) do
        if o.layer == layer and shown(o, st, st.t, veh) then
          local img = o.image
          local w, h = img:getWidth(), img:getHeight()
          local sx, sy = 1, 1
          if o.size and w > 0 and h > 0 then sx, sy = o.size[1] / w, o.size[2] / h end
          local x, y, a = place(veh, o, st, i)
          g.draw(img, x, y, a, sx, sy, w / 2 + o.pivot[1] / sx, h / 2 + o.pivot[2] / sy)
        end
      end
    end

    _G.__qm_veh_parts = function(veh, layer)
      local ok, err = pcall(V.draw_overlays, veh, layer)
      if not ok then warn_once("draw:" .. tostring(err), "overlays: " .. tostring(err)) end
      if V.draw_turrets then
        ok, err = pcall(V.draw_turrets, veh, layer)
        if not ok then warn_once("tdraw:" .. tostring(err), "turrets: " .. tostring(err)) end
      end
    end

    -- The top layer: over every vehicle, after the last is drawn. With the vehicles' layer taken
    -- (QM.Draw), over those it drew; QM.Draw.run gives a list of its own after that.
    _G.__qm_veh_parts_top = function(list)
      local p = _G.player
      local drawn = _G.QM.Draw and _G.QM.Draw.drawn
      if not list then
        list = drawn and drawn.vehicles or (type(p) == "table" and p.deployedVehicles)
        if drawn then drawn.tops = true end
      end
      if type(list) ~= "table" then return end
      for _, veh in ipairs(list) do
        if (tonumber(veh.flagged) or 0) > 0 or veh.faction == "allied" then _G.__qm_veh_parts(veh, "top") end
      end
    end

    -- fires: { id, mod, muzzle } from a mod's keys; id "" is the game's own gun again.
    function V.fires_of(t, who, mod_id)
      local id = t.fires
      if type(id) ~= "string" then warn(who .. ": fires is an ordnance id; left out") return nil end
      local m = pair(t.muzzle, "muzzle", who) or { 0, 0 }
      return { id = id, mod = mod_id, muzzle = m }
    end

    -- A vehicle's fires: the most specific layer's (nil for the game's gun).
    function V.fires(veh)
      if type(veh) ~= "table" then return nil end
      local ls = layers(veh.tag, veh.faction, veh.qmVariant)
      for i = #ls, 1, -1 do
        local f = ls[i].fires
        if f then
          if f.id == "" then return nil end
          return f
        end
      end
      return nil
    end

    -- What its own guns' shots look like, as a mod writes it (machine_gun, main_gun), checked.
    function V.read_guns(s, t, who)
      local L = _G.QM.Looks
      for _, k in ipairs({ "machine_gun", "main_gun" }) do
        if t[k] ~= nil and L then
          s[k] = L.gun(t[k], who .. ": " .. k)
          L.use()
          V.looks = true
        end
      end
    end
    local function gun_look(veh, k)
      if not V.looks or type(veh) ~= "table" then return nil end
      local ls = layers(veh.tag, veh.faction, veh.qmVariant)
      for i = #ls, 1, -1 do if ls[i][k] then return ls[i][k] end end
    end
    -- The tracer of the vehicle whose round just missed: the turret's whose round lands, else its
    -- machine gun's.
    function V.tracer(veh)
      local L = _G.QM.Looks
      return L.read_tracer(V.landing_gun or gun_look(veh, "machine_gun"))
    end
    -- One of the game's machine guns on a vehicle fired: its casing (true: dropped here), and its
    -- beam once the game rolled the hit. index: the target's place in the list the vehicle's
    -- vehicleTarget says.
    _G.__qm_veh_casing = function(veh)
      local m = gun_look(veh, "machine_gun")
      if not (m and m.casing) then return false end
      _G.QM.Looks.draw_casing(m.casing, veh.x, veh.y, math.rad(random(360)))
      return true
    end
    _G.__qm_veh_mg = function(veh, index, hit)
      local m = gun_look(veh, "machine_gun")
      if not (m and m.beam) then return end
      local target = (veh.vehicleTarget == 0 and player.deployedTroops or player.deployedVehicles)[index]
      if type(target) ~= "table" then return end
      local L = _G.QM.Looks
      local x, y = L.muzzle(veh.x, veh.y, target, 45, m.muzzle)
      L.draw_shot(m.beam, x, y, target, hit)
    end
    -- The main gun's: to the spot the shell is on its way to, or to its target.
    local function main_beam(veh, spot, hit)
      local m = gun_look(veh, "main_gun")
      if not (m and m.beam) or type(spot) ~= "table" or not tonumber(spot.x) then return end
      local L = _G.QM.Looks
      local x, y = L.muzzle(veh.x, veh.y, spot, 80, m.muzzle)
      L.draw_shot(m.beam, x, y, spot, hit)
    end
    function V.wrap_shells()
      if V.shells_wrapped or type(rawget(_G, "vehicleMainGunExplo")) ~= "function" then return end
      V.shells_wrapped = true
      wrap("vehicleMainGunExplo", function(orig) return function(veh, ...)
        local list = player.delayedAction
        local n = #list
        local r = { orig(veh, ...) }
        local a = list[n + 1]
        if a and a.action ~= "crediting" and tonumber(a.arg1) and tonumber(a.arg2) then main_beam(veh, { x = a.arg1, y = a.arg2 }, true) end
        return (table.unpack or unpack)(r)
      end end)
      wrap("vehicleTracer", function(orig) return function(veh, tgt, ...)
        local n = #player.topParticles
        local r = { orig(veh, tgt, ...) }
        local t = player.topParticles[n + 1]
        if t and t.typez == "tankTracer" and gun_look(veh, "main_gun") then
          main_beam(veh, t, false)
          t.alpha, t.lifeSpan = 0, 0
        end
        return (table.unpack or unpack)(r)
      end end)
    end

    local atan2 = math.atan2 or math.atan

    -- The shot as the ordnance, from the muzzle (which turns with the gun) at tgt, which a
    -- guided round locks on. Returns the round, or nil to leave the shot to the game.
    function V.fire(veh, tgt, f)
      local G = _G.QM and _G.QM.Ordnance
      local g = G and G.find and G.find(f.id, f.mod)
      if not g then
        warn_once("fires:" .. tostring(f.mod) .. ":" .. f.id, tostring(veh.tag) .. ": fires " .. f.id
          .. " is not a registered ordnance; the game's shot")
        return nil
      end
      local a = turret_angle(veh)
      local c, s = math.cos(a), math.sin(a)
      local x = veh.x + f.muzzle[1] * c - f.muzzle[2] * s
      local y = veh.y + f.muzzle[1] * s + f.muzzle[2] * c
      local from = { x = x, y = y, faction = veh.faction, xp = tonumber(veh.skill) or 100, health = 100,
        dead = 0, qmFiredIn = true, qmVehicle = veh, rotation = atan2(y - tgt.y, x - tgt.x) + math.pi / 2 }
      local launch = (G.flat and G.flat(g)) and G.launchFlat or G.launch
      return launch(from, g, tgt.x, tgt.y, tgt)
    end

    -- Vehicles whose near miss fires took over: the far explosion the game queues after it is
    -- not heard.
    local quiet = setmetatable({}, { __mode = "k" })

    -- A vehicle's gun fired: the game's main-gun shot (a hit or a miss, with dist) and its
    -- near-miss tracer (without) ask this first, and a shot the game queues asks through
    -- __qm_veh_queued. The overlays that show while firing show; the shot is sent as the event
    -- vehicle_fired(vehicle, target); then, with fires, the round goes instead and this is
    -- true: the game's shot is skipped.
    function V.fired(veh, tgt, dist)
      if type(veh) ~= "table" then return false end
      local st = seen[veh]
      local t = clock()
      if not st then
        local list = V.overlays(veh)
        if list then st = V.step_overlays(veh, list) end
      end
      if st then
        st.main = t
        if type(tgt) == "table" then st.target, st.targetAt = tgt, t end
      end
      local E = _G.QM and _G.QM.Events
      if E and E.emit then E.emit("vehicle_fired", veh, tgt) end
      quiet[veh] = nil
      local f = V.fires(veh)
      if not f or type(tgt) ~= "table" or type(tgt.x) ~= "number" or type(tgt.y) ~= "number" then return false end
      if not V.fire(veh, tgt, f) then return false end
      local p = _G.player
      if type(dist) == "number" then
        -- The game's caller may write to the action it expects this to have queued: a stand-in
        -- that does nothing (the game's own empty function, so a save keeps loading without
        -- QuarterMaster).
        if type(p) == "table" and type(p.delayedAction) == "table" then
          p.delayedAction[#p.delayedAction + 1] = { action = "crediting", timer = 0 }
        end
      else
        quiet[veh] = true
      end
      return true
    end

    _G.__qm_veh_fired = function(veh, tgt, dist)
      local ok, r = pcall(V.fired, veh, tgt, dist)
      if not ok then warn_once("fired:" .. tostring(r), "a shot: " .. tostring(r)) return false end
      return r == true
    end

    -- A shot the game queued (a direct hit on a vehicle, the pak36's hit and miss: its target
    -- is arg2), or the far explosion it queues after a near miss: the game's own empty
    -- crediting in its place when fires took the shot.
    _G.__qm_veh_queued = function(veh, a)
      if type(a) ~= "table" then return end
      if a.action == "distantHitEffects" then
        if type(veh) == "table" and quiet[veh] then
          quiet[veh] = nil
          a.action = "crediting"
        end
        return
      end
      local ok, r = pcall(V.fired, veh, a.arg2)
      if not ok then warn_once("fired:" .. tostring(r), "a shot: " .. tostring(r)) return end
      if r == true then
        if type(veh) == "table" then quiet[veh] = nil end
        a.action = "crediting"
      else main_beam(veh, a.arg2, a.action ~= "pak36Miss") end
    end

    -- Turrets: a tree on a vehicle. Each sits on the body, on the game's turret or on another
    -- turret, travels with it, and may turn to its own target and fire a gun (a machine gun
    -- rolled as the game rolls its coax, or an ordnance). The most specific layer that sets
    -- turrets gives a vehicle all of its own; {} takes them away.
    local TURRET_AIMS = { parent = true, target = true }
    local TURRET_TARGETS = { any = true, soldiers = true, vehicles = true }
    local TURRET_WHEN = { always = true, manned = true, unmanned = true }
    local GUN_CREW = { gunner = true, driver = true, any = true, none = true }

    -- A flamethrower's reach, as QM.Fire.spray takes it.
    local function flame_of(f, label)
      if f == nil or f == false then return nil end
      if f ~= true and type(f) ~= "table" then warn(label .. ": gun.flame is true or a table; left out") return nil end
      f = f == true and {} or f
      return { range = tonumber(f.range) or 300, cone = tonumber(f.cone) or 20, width = tonumber(f.width) or 15,
        chance = tonumber(f.chance) or 35, friendly = f.friendly ~= false, flash = false }
    end

    -- A turret's gun as a mod writes it, checked.
    local function gun_of(g, label, mod_id)
      local fires = type(g.fires) == "string" and g.fires ~= "" and g.fires or nil
      local b = g.burst
      local burst = (type(b) == "table" and tonumber(b[1]) and tonumber(b[2]) and b[1] >= 1 and b[1] <= b[2])
        and { b[1], b[2] } or (fires and { 1, 1 } or { 3, 6 })
      local ammo = tonumber(g.ammo)
      local flame = flame_of(g.flame, label)
      if flame then
        fires = nil
        if type(b) ~= "table" then burst = { 8, 16 } end
      end
      local crew = g.crew
      if crew ~= nil and not GUN_CREW[crew] then
        warn(label .. ": gun.crew \"" .. tostring(crew) .. "\" is not gunner, driver, any or none; gunner")
        crew = nil
      end
      local L, look = _G.QM.Looks, nil
      if L and (g.beam or g.tracer or g.casing) then
        look = L.gun({ beam = g.beam, tracer = g.tracer, casing = g.casing }, label .. ".gun")
        L.use()
      end
      return { look = look, fires = fires, flame = flame, crew = crew or "gunner", mod = mod_id, damage = tonumber(g.damage) or 100, burst = burst,
        interval = tonumber(g.interval) or 0.12, reload = tonumber(g.reload) or (fires and 4 or 1.5),
        ammo = ammo and ammo >= 1 and ammo or nil, muzzle = pair(g.muzzle, "muzzle", label) or { 0, 0 },
        cone = math.rad(tonumber(g.cone) or 10), sound = type(g.sound) == "string" and g.sound or nil }
    end

    -- A list of turrets as a mod writes them, checked: parents first, each image loaded. A
    -- turret whose parent is not there (or that sits on itself through others) is left out.
    function V.turrets_of(list, who, mod_id)
      if type(list) ~= "table" then warn(who .. ": turrets is a list of tables") return nil end
      local ids, pending = {}, {}
      for i, t in ipairs(list) do
        local label = who .. ": turrets[" .. i .. "]"
        local id = type(t) == "table" and t.id or nil
        if type(t) ~= "table" then
          warn(label .. " is a table; left out")
        elseif type(id) ~= "string" or id == "" or id == "body" or id == "turret" or ids[id] then
          warn(label .. ": id " .. tostring(id) .. " is missing, body, turret or another turret's; left out")
        else
          ids[id] = true
          local img = image(t.image)
          if not img and t.image_file then
            local D = _G.QM and _G.QM.Data
            img = D and D.image and D.image(t.image_file) or nil
          end
          if (t.image ~= nil or t.image_file ~= nil) and not img then
            warn(label .. ": its image is not loaded; drawn without it")
          end
          local function key(name, allowed, default)
            local v = t[name]
            if v ~= nil and not allowed[v] then
              warn(label .. ": " .. name .. " \"" .. tostring(v) .. "\" is not known; " .. tostring(default))
              v = nil
            end
            return v or default
          end
          local arc = pair(t.arc, "arc", label)
          local c = { id = id, parent = type(t.parent) == "string" and t.parent or "body", image = img,
            size = pair(t.size, "size", label), offset = pair(t.offset, "offset", label) or { 0, 0 },
            pivot = pair(t.pivot, "pivot", label) or { 0, 0 }, facing = math.rad(tonumber(t.facing) or 0),
            aims = key("aims", TURRET_AIMS, "parent"), targets = key("targets", TURRET_TARGETS, nil),
            layer = key("layer", OVERLAY_KEYS.layer, nil), when = key("when", TURRET_WHEN, "always"),
            arc = arc and { math.rad(math.min(arc[1], arc[2])), math.rad(math.max(arc[1], arc[2])) } or nil,
            turn_rate = math.rad(tonumber(t.turn_rate) or 120), range = tonumber(t.range) }
          if type(t.gun) == "table" then c.gun = gun_of(t.gun, label, mod_id) end
          pending[#pending + 1] = c
        end
      end
      -- Layer, range and what it takes: its parent turret's unless set.
      local out, placed = {}, { body = { layer = "above_body", range = 600, targets = "any" },
        turret = { layer = "above_turret", range = 600, targets = "any" } }
      repeat
        local moved = false
        for i = 1, #pending do
          local c = pending[i]
          if c and placed[c.parent] then
            local p = placed[c.parent]
            c.layer = c.layer or p.layer
            c.range = c.range or p.range
            c.targets = c.targets or p.targets
            placed[c.id] = c
            out[#out + 1] = c
            pending[i] = false
            moved = true
          end
        end
      until not moved
      for _, c in ipairs(pending) do
        if c then warn(who .. ": turret " .. c.id .. ": its parent " .. c.parent .. " is not body, turret or one of its turrets; left out") end
      end
      return out
    end

    -- A vehicle's turrets: the most specific layer's.
    function V.turret_list(veh)
      if type(veh) ~= "table" then return nil end
      local ls = layers(veh.tag, veh.faction, veh.qmVariant)
      for i = #ls, 1, -1 do
        if ls[i].turrets then return ls[i].turrets end
      end
      return nil
    end

    -- What the turrets keep for a vehicle between frames (out of the save): per turret its
    -- place and angle, its turn from where it rests, target and gun.
    local tstate = setmetatable({}, { __mode = "k" })
    V.tstate = tstate
    -- Rounds on their way to a soldier (and misses on their way to a vehicle): they land after
    -- their flight, as the game's own do.
    V.landing = {}
    V.ttime = 0

    local function state_of(veh)
      local st = tstate[veh]
      if not st then st = { by = {}, ordered = {}, seen = setmetatable({}, { __mode = "k" }) } tstate[veh] = st end
      return st
    end

    -- Each turret's place and angle, parents first, from where the vehicle and its game turret
    -- are now.
    function V.pose_turrets(veh, list, st)
      for _, c in ipairs(list) do
        local ts = st.by[c.id]
        if not ts then ts = { rel = 0, ammo = c.gun and c.gun.ammo } st.by[c.id] = ts end
        local px, py, pa
        if c.parent == "body" then
          px, py, pa = veh.x, veh.y, body_angle(veh)
        elseif c.parent == "turret" then
          px, py, pa = veh.x, veh.y, turret_angle(veh)
        else
          local p = st.by[c.parent]
          px, py, pa = p.x, p.y, p.a
        end
        local co, si = math.cos(pa), math.sin(pa)
        ts.x = px + c.offset[1] * co - c.offset[2] * si
        ts.y = py + c.offset[1] * si + c.offset[2] * co
        ts.rest = pa + c.facing
        ts.a = ts.rest + (c.aims == "target" and ts.rel or 0)
      end
    end

    local function is_vehicle(u)
      local list = _G.player and _G.player.deployedVehicles
      if type(list) ~= "table" then return false end
      for _, v in ipairs(list) do if v == u then return true end end
      return false
    end

    local function bearing(x, y, u) return atan2(y - u.y, x - u.x) + math.pi / 2 end

    -- Whether a turret can take u as its target: an enemy of the kind it takes, within range,
    -- and where it can point (inside its arc; a fixed one, inside its gun's cone).
    local function can_take(veh, c, ts, u)
      if not enemy(veh, u) then return false end
      local dx, dy = u.x - ts.x, u.y - ts.y
      if dx * dx + dy * dy > c.range * c.range then return false end
      if c.targets ~= "any" and (c.targets == "vehicles") ~= is_vehicle(u) then return false end
      local rel = wrap_pi(bearing(ts.x, ts.y, u) - ts.rest)
      if c.aims == "target" then
        if c.arc and (rel < c.arc[1] or rel > c.arc[2]) then return false end
      elseif c.gun and c.gun.flame then
        return V.bears(ts, c.gun, u)
      elseif math.abs(rel) > (c.gun and c.gun.cone or 0) then
        return false
      end
      return true
    end

    -- Whether the vehicle's crew can see u, by the game's own lines of sight for a vehicle: past
    -- one building's wall, but not through a house, a rock or a wood. Asked twice a second for each.
    local function sees(veh, st, u, t)
      local s = st.seen[u]
      if not s or t - s.at >= 0.5 then
        local f = rawget(_G, is_vehicle(u) and "los3" or "los2")
        local ok, clear = true, true
        if type(f) == "function" then ok, clear = pcall(f, veh, u) end
        if not ok then warn_once("sight:" .. tostring(clear), "a turret's line of sight: " .. tostring(clear)) clear = true end
        s = { at = t, clear = clear and true or false }
        st.seen[u] = s
      end
      return s.clear
    end
    -- A thrown ordnance goes over what stands between.
    local function lobs(g)
      local G = g.fires and _G.QM.Ordnance
      local o = G and G.find and G.find(g.fires, g.mod)
      return o ~= nil and G.flat ~= nil and not G.flat(o)
    end

    -- A turret's target: one a mod's Lua gave it (QM.Vehicles.aim), its parent turret's (for
    -- one that points as its parent does), one QM.AI ordered the vehicle to fire at, the vehicle's own machine gun's, else the nearest it can take (looked
    -- for twice a second).
    local function pick_target(veh, c, ts, st, t)
      local o = st.ordered[c.id]
      if o and can_take(veh, c, ts, o) then return o end
      -- A gun that points as its turret does fires at what that turret turned to.
      local pt = c.aims == "parent" and st.by[c.parent] and st.by[c.parent].target
      if pt and can_take(veh, c, ts, pt) then return pt end
      local over = c.gun and lobs(c.gun)
      local function takes(u) return can_take(veh, c, ts, u) and (over or sees(veh, st, u, t)) end
      local AI = _G.QM and _G.QM.AI
      local ai = AI and AI.orders and AI.orders[veh]
      if ai and type(ai.target) == "table" and can_take(veh, c, ts, ai.target) then return ai.target end
      local p = _G.player or {}
      local id = tonumber(veh.coaxTgt)
      if id and id > 0 then
        local list = (tonumber(veh.vehicleTarget) or 0) == 0 and p.deployedTroops or p.deployedVehicles
        local u = type(list) == "table" and list[id] or nil
        if u and takes(u) then return u end
      end
      if ts.target and t - (ts.scanAt or -1e9) < 0.5 and takes(ts.target) then return ts.target end
      ts.scanAt = t
      local best, bd = nil, math.huge
      for _, list in ipairs({ c.targets ~= "vehicles" and p.deployedTroops or {}, c.targets ~= "soldiers" and p.deployedVehicles or {} }) do
        for _, u in ipairs(list) do
          if type(u) == "table" and type(u.x) == "number" and type(u.y) == "number" then
            local dx, dy = u.x - ts.x, u.y - ts.y
            local d = dx * dx + dy * dy
            if d < bd and takes(u) then best, bd = u, d end
          end
        end
      end
      return best
    end

    -- Whether a gun can fire: the vehicle whole, on the field and not held back, and the one who
    -- fires it in (crew: gunner, driver, any of them, or none).
    local function can_fire(veh, crew)
      if not alive(veh) or veh.qmGone then return false end
      if (tonumber(veh.noFireTimer) or 0) > 0 then return false end
      local gunner = type(veh.gunner) ~= "number" or veh.gunner > 0
      local driver = type(veh.driver) ~= "number" or veh.driver > 0
      if crew == "none" then return true end
      if crew == "driver" then return driver end
      if crew == "any" then return gunner or driver end
      return gunner
    end
    V.can_fire = can_fire

    local function play_sound(veh, name)
      local s = name and rawget(_G, name)
      if not (s and s.clone) then s = rawget(_G, "coax" .. random(8)) end
      if not (s and s.clone) then return end
      local c = s:clone()
      pcall(c.setPitch, c, (80 + random(40)) / 100)
      local gs = rawget(_G, "gunScale")
      if type(gs) == "function" then
        local ok, v = pcall(gs, veh)
        if ok and type(v) == "number" then pcall(c.setVolume, c, v) end
      end
      pcall(c.play, c)
    end

    -- The flash at the muzzle and a spent case, as the game shows its machine guns'.
    local function muzzle_effects(x, y, a, shell)
      local p = _G.player
      local add = rawget(_G, "addParticle")
      if type(p) ~= "table" or type(add) ~= "function" then return end
      if shell and type(p.particles) == "table" then
        local s = {}
        if type(shell) == "string" or type(shell) == "table" then _G.QM.Looks.draw_casing(shell, x, y, math.rad(random(360)))
        elseif pcall(add, s, "shell", x, y, math.rad(random(360))) then
          s.velocity = (tonumber(s.velocity) or 0) + 50
          table.insert(p.particles, s)
        end
      end
      if type(p.topParticles) == "table" then
        local f = {}
        if pcall(add, f, "muzzleFlash", x, y, a) then
          local img = rawget(_G, f.sprite or "")
          if img and img.getWidth then f.xoffset, f.yoffset = img:getWidth() / 2, 0 end
          table.insert(p.topParticles, f)
        end
      end
    end

    -- A machine-gun round at u: heard and seen, the vehicle shown on the map, then the game's
    -- roll for a hit (randNbr(200), less near the target, under the vehicle's skill).
    local function mg_round(veh, c, ts, u, x, y)
      local p = _G.player or {}
      play_sound(veh, c.gun.sound)
      local look = c.gun.look
      muzzle_effects(x, y, ts.a, look and look.casing or true)
      veh.flagged = (tonumber(p.bcModNight) == 1) and 5 or 15
      p.gunTension, p.tension = 30, 30
      if p.gameType ~= 1 then
        if veh.faction == "axis" then
          p.fireTotalEnemy = (tonumber(p.fireTotalEnemy) or 0) + 1
        else
          p.fireTotalFriendly = (tonumber(p.fireTotalFriendly) or 0) + 1
        end
      end
      local vehicle = is_vehicle(u)
      local dx, dy = u.x - x, u.y - y
      local dist = math.sqrt(dx * dx + dy * dy)
      local dice = random(200)
      if vehicle then
        if dist < 600 then dice = dice - 20 elseif dist < 1200 then dice = dice - 10 end
      else
        if dist < 400 then dice = dice - 15 elseif dist < 1200 then dice = dice - 1 end
      end
      local hit = dice < (tonumber(veh.skill) or 50)
      if look and look.beam then _G.QM.Looks.draw_shot(look.beam, x, y, u, hit) end
      if vehicle and hit then
        local f = rawget(_G, "vehicleHitBySmallArms")
        if type(f) == "function" then pcall(f, veh, u) end
        return
      end
      V.landing[#V.landing + 1] = { veh = veh, u = u, hit = hit, vehicle = vehicle, angle = ts.a,
        damage = c.gun.damage, look = look, at = V.ttime + dist / 1000 }
    end

    local function index_of(list, x)
      if type(list) ~= "table" then return nil end
      for i, v in ipairs(list) do if v == x then return i end end
      return nil
    end

    -- A round lands: the game's own hit (its damage scaled by the gun's, through the shooter's
    -- damageBonus for that one call) or miss, by the shooter's and target's places now.
    local function land(r)
      local p = _G.player
      if type(p) ~= "table" then return end
      local vi = index_of(p.deployedVehicles, r.veh)
      local ti = index_of(r.vehicle and p.deployedVehicles or p.deployedTroops, r.u)
      if not vi or not ti then return end
      if r.vehicle then
        local f = rawget(_G, "vehicleMissed2")
        if type(f) == "function" then pcall(f, vi, ti, r.angle, 0, 0) end
      elseif r.hit then
        local f = rawget(_G, "soldierHit2")
        if type(f) ~= "function" then return end
        local b = r.veh.damageBonus
        if r.damage ~= 100 then r.veh.damageBonus = ((1 + (tonumber(b) or 0) / 100) * r.damage / 100 - 1) * 100 end
        local ok, err = pcall(f, vi, ti, 0, 0, 0)
        r.veh.damageBonus = b
        if not ok then warn_once("land:" .. tostring(err), "a turret's hit: " .. tostring(err)) end
      else
        local f = rawget(_G, "soldierMissed2")
        if type(f) == "function" then pcall(f, vi, ti, r.angle, 0, 0) end
      end
    end

    -- Where a turret's rounds leave its gun.
    function V.muzzle_of(ts, g)
      local co, si = math.cos(ts.a), math.sin(ts.a)
      return ts.x + g.muzzle[1] * co - g.muzzle[2] * si, ts.y + g.muzzle[1] * si + g.muzzle[2] * co
    end

    -- Whether the gun points at u closely enough to fire; a flame has to reach him.
    function V.bears(ts, g, u)
      if g.flame then
        local F = _G.QM and _G.QM.Fire
        local x, y = V.muzzle_of(ts, g)
        return F ~= nil and F.reaches(x, y, ts.a, u, g.flame)
      end
      return math.abs(wrap_pi(bearing(ts.x, ts.y, u) - ts.a)) <= g.cone
    end

    -- A shot from a turret's gun at u. Returns true when it went.
    function V.turret_shot(veh, c, ts, u)
      local g = c.gun
      local x, y = V.muzzle_of(ts, g)
      if g.flame then
        local F = _G.QM and _G.QM.Fire
        if not F then return false end
        F.spray({ x = x, y = y, rotation = ts.a, faction = veh.faction, by = veh }, g.flame)
        ts.flameUntil = V.ttime + g.interval
        veh.flagged = 15
        if V.ttime >= (ts.flameSound or 0) then
          ts.flameSound = V.ttime + 0.8
          play_sound(veh, g.sound or ("flamerSound" .. random(3)))
        end
      elseif g.fires then
        local G = _G.QM and _G.QM.Ordnance
        local o = G and G.find and G.find(g.fires, g.mod)
        if not o then
          warn_once("tfires:" .. tostring(g.mod) .. ":" .. g.fires, tostring(veh.tag) .. ": turret " .. c.id
            .. " fires " .. g.fires .. ", which is not a registered ordnance; it holds its fire")
          return false
        end
        local from = { x = x, y = y, faction = veh.faction, xp = tonumber(veh.skill) or 100, health = 100,
          dead = 0, qmFiredIn = true, qmVehicle = veh, rotation = bearing(x, y, u) }
        local launch = (G.flat and G.flat(o)) and G.launchFlat or G.launch
        if not launch(from, o, u.x, u.y, u) then return false end
        muzzle_effects(x, y, ts.a, false)
      else
        mg_round(veh, c, ts, u, x, y)
      end
      local E = _G.QM and _G.QM.Events
      if E and E.emit then E.emit("turret_fired", veh, c.id, u) end
      return true
    end

    -- Once a frame for each vehicle with turrets: where they are, what they aim at, turning,
    -- and their guns.
    function V.step_turrets(veh, list, dt)
      local st = state_of(veh)
      V.pose_turrets(veh, list, st)
      local t = V.ttime
      for _, c in ipairs(list) do
        local ts = st.by[c.id]
        -- Its place again: the parent may have turned this frame.
        if c.parent ~= "body" and c.parent ~= "turret" then
          local p = st.by[c.parent]
          local co, si = math.cos(p.a), math.sin(p.a)
          ts.x = p.x + c.offset[1] * co - c.offset[2] * si
          ts.y = p.y + c.offset[1] * si + c.offset[2] * co
          ts.rest = p.a + c.facing
        end
        if c.aims == "target" or c.gun then
          ts.target = pick_target(veh, c, ts, st, t)
        end
        if c.aims == "target" then
          local want = 0
          if ts.target then want = wrap_pi(bearing(ts.x, ts.y, ts.target) - ts.rest) end
          if c.arc then want = math.max(c.arc[1], math.min(c.arc[2], want)) end
          local d = c.arc and (want - ts.rel) or wrap_pi(want - ts.rel)
          local step = c.turn_rate * dt
          if math.abs(d) <= step then ts.rel = want else ts.rel = ts.rel + (d > 0 and step or -step) end
          if not c.arc then ts.rel = wrap_pi(ts.rel) end
        end
        ts.a = ts.rest + (c.aims == "target" and ts.rel or 0)
        local g = c.gun
        if g and ts.target and can_fire(veh, g.crew) and t >= (ts.next or 0) and (ts.ammo == nil or ts.ammo > 0)
          and V.bears(ts, g, ts.target) and (lobs(g) or sees(veh, st, ts.target, t)) then
          if (ts.left or 0) <= 0 then ts.left = roll(g.burst) or 1 end
          if V.turret_shot(veh, c, ts, ts.target) then
            ts.left = ts.left - 1
            if ts.ammo then ts.ammo = ts.ammo - 1 end
            ts.next = t + (ts.left > 0 and g.interval or g.reload)
          else
            ts.next = t + g.reload
          end
        elseif g and not ts.target then
          ts.left = 0
        end
        -- The flame moves with its nozzle, so it is shown anew each frame while a puff lasts.
        if g and g.flame and t < (ts.flameUntil or 0) and _G.QM.Fire then
          local x, y = V.muzzle_of(ts, g)
          _G.QM.Fire.flash(x, y, ts.a, dt + 0.01)
        end
      end
    end

    -- The game's per-frame queue (delayUpdate) runs this first while a battle is on.
    function V.tick(dt)
      dt = math.max(0, math.min(0.25, tonumber(dt) or 0))
      V.ttime = V.ttime + dt
      local p = _G.player
      if type(p) ~= "table" or type(p.deployedVehicles) ~= "table" then return end
      for _, veh in ipairs(p.deployedVehicles) do
        local list = type(veh) == "table" and type(veh.x) == "number" and V.turret_list(veh)
        if list and #list > 0 then
          local ok, err = pcall(V.step_turrets, veh, list, dt)
          if not ok then warn_once("turrets:" .. tostring(err), "turrets: " .. tostring(err)) end
        end
      end
      if #V.landing > 0 then
        local due, keep = {}, {}
        for _, r in ipairs(V.landing) do
          if V.ttime >= r.at then due[#due + 1] = r else keep[#keep + 1] = r end
        end
        V.landing = keep
        for _, r in ipairs(due) do
          V.landing_gun = r.look
          land(r)
          V.landing_gun = nil
        end
      end
    end

    function V.wrap_tick()
      if V.tick_wrapped or type(rawget(_G, "delayUpdate")) ~= "function" then return end
      V.tick_wrapped = true
      wrap("delayUpdate", function(orig) return function(dt, ...)
        local ok, err = pcall(V.tick, dt)
        if not ok then warn_once("tick:" .. tostring(err), "turrets: " .. tostring(err)) end
        return orig(dt, ...)
      end end)
    end

    -- The drawing code asks this at each layer: each turret there, parents first.
    function V.draw_turrets(veh, layer)
      local list = V.turret_list(veh)
      if not list or #list == 0 then return end
      local g = _G.love and _G.love.graphics
      if not g then return end
      local st = state_of(veh)
      V.pose_turrets(veh, list, st)
      local in_ = V.manned(veh)
      for _, c in ipairs(list) do
        if c.layer == layer and c.image and (c.when == "always" or (c.when == "manned") == in_) then
          local ts = st.by[c.id]
          local img = c.image
          local w, h = img:getWidth(), img:getHeight()
          local sx, sy = 1, 1
          if c.size and w > 0 and h > 0 then sx, sy = c.size[1] / w, c.size[2] / h end
          g.draw(img, ts.x, ts.y, ts.a, sx, sy, w / 2 + c.pivot[1] / sx, h / 2 + c.pivot[2] / sy)
        end
      end
    end

    -- A vehicle's turrets as they are now: { id, parent, x, y, angle, target, ammo } each.
    function V.turrets(veh)
      local list = V.turret_list(veh)
      if not list then return {} end
      local st = state_of(veh)
      V.pose_turrets(veh, list, st)
      local out = {}
      for _, c in ipairs(list) do
        local ts = st.by[c.id]
        out[#out + 1] = { id = c.id, parent = c.parent, x = ts.x, y = ts.y, angle = ts.a,
          target = ts.target, ammo = ts.ammo }
      end
      return out
    end

    -- Gives a vehicle's turret a target (a soldier's or vehicle's table), or nil to let it
    -- choose again. True when the vehicle has that turret.
    function V.aim(veh, id, target)
      local list = V.turret_list(veh)
      if not list then return false end
      for _, c in ipairs(list) do
        if c.id == id then
          state_of(veh).ordered[id] = type(target) == "table" and target or nil
          return true
        end
      end
      return false
    end

    -- A save names a variant's images, which this start of the game may not have built: those of
    -- every variant are, also of one with no vehicle left but a wreck or pieces in the air. What
    -- is of a mod not loaded is drawn as the game's, and its own again once the mod adds it.
    local function own_or_games(list, field)
      for _, d in ipairs(type(list) == "table" and list or {}) do
        if type(d) == "table" and d.qmBase then
          local own = d.qmOwn or d[field]
          if rawget(_G, own) ~= nil then d[field], d.qmOwn = own, nil
          else d[field], d.qmOwn = d.qmBase, own end
        end
      end
    end
    function V.tidy()
      local p = _G.player
      if type(p) ~= "table" then return end
      for _, vr in pairs(V.byVariant) do if not vr.built then V.build_art(vr) end end
      for _, v in ipairs(type(p.deployedVehicles) == "table" and p.deployedVehicles or {}) do
        local vr = type(v) == "table" and v.qmVariant and V.byVariant[v.qmVariant]
        if vr then v.qmArt = v.qmArt or vr.art
        elseif type(v) == "table" and v.qmArt and rawget(_G, v.qmArt .. "Body") == nil then v.qmArt = nil end
      end
      own_or_games(p.deco, "name")
      own_or_games(p.particles, "sprite")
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
        if listening or next(V.sets) or next(V.swaps) or next(V.variants) or next(V.wrecks) or next(V.debris) then V.wrap() end
        for _, list in pairs(V.variants) do
          for _, vr in ipairs(list) do V.build_art(vr) end
        end
        V.landing = {}
        V.swapping = nil
        V.begun = true
        V.tidy()
      end, "qm:vehicles")
      E.on("game_loaded", function() V.tidy() end, "qm:vehicles")
    end

    -- A mod's [[vehicle_variants]] in qm.toml, checked by the loader: { root, list }, its files
    -- under root.
    function V.load_variants(mod_id, t)
      local D = _G.QM.Data
      local function path(rel) return t.root .. "/" .. rel end
      local function look(g)
        if type(g) ~= "table" then return g end
        local out = {}
        for k, v in pairs(g) do
          if (k == "tracer" or k == "casing") and type(v) == "table" and v.image then v = { image_file = path(v.image), scale = v.scale, colour = v.colour } end
          out[k] = v
        end
        return out
      end
      local function files(list)
        if not list then return nil end
        local out = {}
        for i, o in ipairs(list) do
          local c = {}
          for k, v in pairs(o) do c[k] = v end
          c.file, c.image_file, c.gun = nil, o.file and path(o.file), look(o.gun)
          out[i] = c
        end
        return out
      end
      for _, vr in ipairs(t.list or {}) do
        local keys = {}
        for k, v in pairs(vr) do keys[k] = v end
        keys.images, keys.debris = {}, nil
        for part, rel in pairs(vr.parts or {}) do keys.images[part] = D.image(path(rel)) end
        for _, rel in ipairs(vr.debris or {}) do
          keys.debris = keys.debris or {}
          keys.debris[#keys.debris + 1] = D.image(path(rel))
        end
        keys.overlays, keys.turrets, keys.machine_gun = files(vr.overlays), files(vr.turrets), look(vr.machine_gun)
        -- As in the game's own: the vehicle still comes as itself unless [vehicles] says how often.
        if V.bases[vr.of] == nil then V.bases[vr.of] = 1 end
        V.variant(vr.of, vr.id, keys)
      end
    end

    -- From a mod's [vehicles] in qm.toml: tag (or all, allied, axis) -> its settings.
    function V.load(mod_id, t)
      for tag, s in pairs(t or {}) do
        if type(s) == "table" then V.set(tag, s, mod_id) else warn(tostring(mod_id) .. ": [vehicles." .. tostring(tag) .. "] is a table") end
      end
    end
  end
end
