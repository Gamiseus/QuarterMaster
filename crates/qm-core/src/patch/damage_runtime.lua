-- QuarterMaster: every wound asked about before it lands (QM.Damage, feature damage_hook)
--   QM.Damage.on(fn[, owner])    fn(soldier, amount, source) for each wound the game or a mod is
--                                about to give a soldier; returns the amount he takes instead
--                                (0: none), or nothing to leave it. Handlers run in the order
--                                they were added, each with what the last one left
--   QM.Damage.on_vehicle(fn[, owner])  the same for vehicles (feature vehicle_hits): fn(vehicle,
--                                amount, source) once for each hit that reaches one. amount is 0
--                                for a bullet the game takes no health for, and for a blast that
--                                reaches the hull but not its middle, from which the game measures;
--                                false, or 0 where there was some, refuses the hit: no health, crew
--                                or part lost
--   QM.Damage.off(owner)         takes an owner's away, of both kinds
--   QM.Damage.deal(who, amount[, source])  wounds a soldier through the same handlers, dead or
--                                down as the game has it at 10 health or less, or damages a
--                                vehicle, wrecked at 0; returns what was taken
--   QM.Damage.kill(who[, source])  kills him or wrecks it whatever the health: the handlers are
--                                asked as about any lethal wound. True when he dies of it; false
--                                when they let less through, which he loses, or when he is dead
--                                already (source.by and source.weapon, or its kind, are the killer
--                                and weapon soldier_killed and vehicle_destroyed name)
--   source: kind ("shot", "vehicle_gun", "melee", "blast", "mine", "fire", "bleed", "wire", "gas",
--     "fall", "backblast", or a mod's own), by (the soldier or vehicle that did it, when the game
--     knows; the combat events' hooks tell whose a blast was), weapon (its weapon's tag, or the explosion's), explosion (the game's entry, with
--     its x and y), lethal (true: he dies of it whatever his health; anything less and he lives
--     with what is left)
--   and for a vehicle: side (the one hit: "front", "side" or "rear"; nil from right above or
--     below), x and y (where the hit came from), direct (an anti-tank round or the middle of a
--     blast struck it), crew (the bullet hits one of its crew, not the hull)
-- A vehicle's damage_from (vehicles_runtime.lua) goes first, then the handlers.
-- The hooks are in damage.rs, one for each place the game takes health from a soldier or a
-- vehicle on the field. A crew killed inside its vehicle has no soldier on the field: only the
-- vehicle's handlers are asked.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Damage then
    local M = { handlers = {}, vehicle_handlers = {} }
    _G.QM.Damage = M
    local in_vehicle_gun, in_gas = false, false

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Damage", tostring(msg)) else print("[QM][Damage] " .. tostring(msg)) end end
    local function num(v) return type(v) == "number" and v == v and math.abs(v) < math.huge and v or nil end

    local function add(list, name, fn, owner)
      if type(fn) ~= "function" then warn(name .. " needs a function") return nil end
      list[#list + 1] = { fn = fn, owner = owner }
      M.install()
      return fn
    end
    function M.on(fn, owner) return add(M.handlers, "on", fn, owner) end
    function M.on_vehicle(fn, owner) return add(M.vehicle_handlers, "on_vehicle", fn, owner) end
    function M.off(owner)
      local n = 0
      for _, list in ipairs({ M.handlers, M.vehicle_handlers }) do
        for i = #list, 1, -1 do
          if list[i].owner == owner or list[i].fn == owner then table.remove(list, i) n = n + 1 end
        end
      end
      return n
    end

    -- What is left of a wound after every handler, and whether one said false.
    local function ask(who, amount, source, list)
      list = list or M.handlers
      local i, refused = 1, false
      while i <= #list do
        local h = list[i]
        local ok, left = pcall(h.fn, who, amount, source)
        if not ok then
          warn("a handler failed and is taken away (" .. tostring(h.owner or "?") .. "): " .. tostring(left))
          table.remove(list, i)
        else
          if left == false then left, refused = 0, true
          elseif num(left) and left > 0 then refused = false end
          if num(left) then amount = math.max(0, left) end
          i = i + 1
        end
      end
      return amount, refused
    end

    local function weapon_of(by) return type(by) == "table" and (type(by.weapon) == "table" and by.weapon.tag or by.tag) or nil end

    -- Whose explosion is going off.
    local function blast_by()
      local C = _G.QM.Events and _G.QM.Events.combat
      return C and C.cause and C.cause.killer or nil
    end

    -- The game's hooks: what the soldier takes instead of amount. by: who or what did it.
    function __qm_hurt(soldier, amount, kind, by)
      if #M.handlers == 0 or type(soldier) ~= "table" or not num(amount) or amount <= 0 then return amount end
      local source = { kind = kind }
      if kind == "shot" then
        local p = rawget(_G, "player")
        if in_vehicle_gun then source.kind, by = "vehicle_gun", p.deployedVehicles[by] else by = p.deployedTroops[by] end
        source.by, source.weapon = by, weapon_of(by)
      elseif kind == "blast" then
        source.explosion, source.weapon = by, type(by) == "table" and by.tag or nil
        source.by = blast_by()
      elseif kind == "bleed" and in_gas then source.kind = "gas"
      else source.by, source.weapon = by, weapon_of(by) end
      return ask(soldier, amount, source)
    end

    -- An outright kill (an explosion's middle, an anti-tank rifle): true when it goes ahead. A
    -- handler that lets less through leaves him alive with it taken, down at the worst.
    function __qm_kill(soldier, kind, by)
      if #M.handlers == 0 or type(soldier) ~= "table" or soldier.dead == 1 then return true end
      local health = num(soldier.health) or 0
      local source = { kind = kind, lethal = true, by = kind ~= "blast" and by or kind == "blast" and blast_by() or nil,
        explosion = kind == "blast" and by or nil, weapon = kind == "blast" and type(by) == "table" and by.tag or weapon_of(by) }
      local left = ask(soldier, math.max(200, health * 2), source)
      if left >= health then return true end
      soldier.health = health - left
      return false
    end

    -- Takes amount from him, dead or down as the game has it at 10 health or less. While a mod
    -- listens for the combat events, the source is the cause they name. dies: a kill, which one
    -- already down (called) dies of too.
    local function take(soldier, amount, source, dies)
      local by = source.by
      local function wound()
        soldier.health = (num(soldier.health) or 0) - amount
        local up = (soldier.called or 0) == 0
        if soldier.health <= 10 and (up or dies) and soldier.dead ~= 1 then
          local loot, death = rawget(_G, "dropLoot"), rawget(_G, "death")
          if up and type(loot) == "function" then pcall(loot, soldier) end
          -- The game's second argument is the soldier who killed him.
          if type(death) == "function" then pcall(death, soldier, type(by) == "table" and type(by.weapon) == "table" and by.id or nil) end
        end
      end
      local C = _G.QM.Events and _G.QM.Events.combat
      if not (C and C.installed) then return wound() end
      local weapon = source.weapon or (source.kind ~= "other" and source.kind or nil)
      C.watch(C.newCause(by, weapon), { soldier }, wound)
    end

    -- Vehicles --------------------------------------------------------------------------------
    local function is_vehicle(u) return type(u.weapon) ~= "table" and type(u.tag) == "string" and u.maxHealth ~= nil end
    local function on_field(u) return type(u) == "table" and num(u.x) and num(u.y) and u.x < 9999 end

    -- Which side of a vehicle faces a spot: a quarter turn each for the front and the rear.
    function M.side(vehicle, x, y)
      local dx, dy = x - vehicle.x, y - vehicle.y
      local d = math.sqrt(dx * dx + dy * dy)
      if d < 25 then return nil end
      local r = num(vehicle.rotation) or 0
      local ahead = (dy * math.cos(r) - dx * math.sin(r)) / d
      return ahead > 0.7071 and "front" or ahead < -0.7071 and "rear" or "side"
    end

    -- Where a hit came from: whoever fired it, but the blast's own spot for what flies off it.
    local function place(vehicle, source)
      local ex, by = source.explosion, source.by
      local from = (source.kind ~= "blast" or source.direct) and on_field(by) and by or ex
      if not num(source.x) or not num(source.y) then
        source.x, source.y = nil, nil
        if on_field(from) then source.x, source.y = from.x, from.y end
      end
      source.side = source.x and M.side(vehicle, source.x, source.y) or nil
    end

    local function share_of(vehicle, side)
      local V = _G.QM.Vehicles
      return V and V.damage_from and V.damage_from(vehicle, side) or 1
    end

    local function ask_vehicle(vehicle, amount, source)
      local x, y, side = source.x, source.y, source.side
      place(vehicle, source)
      local share = share_of(vehicle, source.side)
      local left, refused = ask(vehicle, amount * share, source, M.vehicle_handlers)
      -- A mod may give the same table for its next hit, from somewhere else.
      source.x, source.y, source.side = x, y, side
      return left, refused or left <= 0 and (amount > 0 or share <= 0)
    end
    local function anyone() return #M.vehicle_handlers > 0 or M.shares end
    -- One with no health left is the game's to blow up, with a mine's blast that isn't a hit.
    local function lives(v) return type(v) == "table" and v.dead ~= 1 and (num(v.health) or 0) > 0 end

    -- A bullet on a vehicle goes through several of the game's functions and is asked about once:
    -- the one that asked leaves its answer for bulletDirectHit, which every one ends in.
    local bullet

    local function gun_kind(by) return type(by) == "table" and type(by.weapon) == "table" and "shot" or "vehicle_gun" end

    -- The game's hooks: what the vehicle loses instead of amount, and whether nothing else of the
    -- hit lands. kind "hit" is an anti-tank round or a blast's middle, by the round or the blast.
    function __qm_veh_hurt(vehicle, amount, kind, by)
      if not anyone() or not lives(vehicle) or not num(amount) then return amount, false end
      local source = { by = by, weapon = weapon_of(by), direct = kind == "hit" or nil }
      if type(by) == "table" and by.fragRadius ~= nil then source.kind, source.explosion, source.by = "blast", by, blast_by()
      else source.kind = gun_kind(by) end
      return ask_vehicle(vehicle, amount, source)
    end

    -- A bullet on the hull, after the game's rolls: was is the health before them. True: refused.
    function __qm_veh_shot(vehicle, was, by)
      local asked = bullet
      bullet = nil
      if not anyone() or not num(was) or was <= 0 or vehicle.dead == 1 then return false end
      local amount = was - (num(vehicle.health) or 0)
      if asked and asked.v == vehicle and (asked.refused or amount <= 0) then
        vehicle.health = was
        return asked.refused
      end
      vehicle.health = was
      local left, refused = __qm_veh_hurt(vehicle, amount, "shot", by)
      vehicle.health = was - left
      return refused
    end
    -- An anti-tank rifle's bullet, whose damage the game rolls before that.
    function __qm_veh_rifle(vehicle, amount, by)
      if not anyone() or not lives(vehicle) then return amount end
      if bullet and bullet.v == vehicle and bullet.refused then return 0 end
      local left, refused = __qm_veh_hurt(vehicle, amount, "shot", by)
      bullet = { v = vehicle, refused = refused }
      return left
    end
    -- A bullet about to hit the driver, the gunner or a passenger: false goes on as one on the hull.
    function __qm_veh_crew(vehicle, by)
      if not anyone() or not lives(vehicle) then return true end
      local source = { kind = gun_kind(by), by = by, weapon = weapon_of(by), crew = true }
      local left, refused = ask_vehicle(vehicle, 0, source)
      if refused then bullet = { v = vehicle, refused = true } return false end
      vehicle.health = vehicle.health - left
      return true
    end
    -- What wrecks it whatever its health: true when it goes ahead.
    function __qm_veh_kill(vehicle, kind, by)
      if not anyone() or not lives(vehicle) then return true end
      local blast = kind == "blast"
      local source = { kind = blast and kind or gun_kind(by), lethal = true, direct = blast or nil,
        explosion = blast and by or nil, weapon = weapon_of(by), by = by }
      if blast then source.by = blast_by() end
      local left = ask_vehicle(vehicle, math.max(200, vehicle.health * 2), source)
      if left >= vehicle.health then return true end
      vehicle.health = vehicle.health - left
      return false
    end

    -- Takes amount from it, and wrecks it at 0 as the game's own hits do.
    local function take_vehicle(vehicle, amount, source)
      local function hit()
        vehicle.health = (num(vehicle.health) or 0) - amount
        if vehicle.health > 0 or vehicle.dead == 1 then return end
        local wreck = rawget(_G, vehicle.tag .. "Explo")
        if type(wreck) == "function" then wreck(vehicle, { x = vehicle.x, y = vehicle.y }) end
      end
      local C = _G.QM.Events and _G.QM.Events.combat
      if not (C and C.installed) then return hit() end
      C.watch(C.newCause(source.by, source.weapon or (source.kind ~= "other" and source.kind or nil)), nil, hit)
    end

    -- The game measures a blast from the middle of a vehicle. One that reaches only the ends of a
    -- long hull is asked about here, with an amount of 0: the game takes nothing for it.
    function __qm_veh_blast(vehicle, blast)
      if #M.vehicle_handlers == 0 or not lives(vehicle) or not on_field(vehicle) or type(blast) ~= "table" then return end
      local at, far = num(blast.atRadius) or 0, num(blast.fragRadius) or 0
      local reach, dx, dy = math.max(at, far), blast.x - vehicle.x, blast.y - vehicle.y
      if dx * dx + dy * dy < reach * reach then return end
      local hull = vehicle.qmArt and rawget(_G, vehicle.qmArt .. "Body") or rawget(_G, vehicle.tag .. "Body")
      if not hull then return end
      -- The front of a vehicle's picture is its lower edge.
      local r = num(vehicle.rotation) or 0
      local along = math.max(0, math.abs(dy * math.cos(r) - dx * math.sin(r)) - hull:getHeight() / 2)
      local across = math.max(0, math.abs(dx * math.cos(r) + dy * math.sin(r)) - hull:getWidth() / 2)
      local off = math.sqrt(along * along + across * across)
      if off >= reach then return end
      local source = { kind = "blast", explosion = blast, weapon = blast.tag, by = blast_by(), direct = off < at or nil }
      local left = ask_vehicle(vehicle, 0, source)
      if left > 0 then take_vehicle(vehicle, left, source) end
    end

    function M.deal(soldier, amount, source)
      if type(soldier) ~= "table" or soldier.dead == 1 or not num(amount) or amount <= 0 then return 0 end
      if is_vehicle(soldier) then
        source = type(source) == "table" and source or {}
        source.kind = source.kind or "other"
        amount = ask_vehicle(soldier, amount, source)
        if amount > 0 then take_vehicle(soldier, amount, source) end
        return amount
      end
      source = type(source) == "table" and source or {}
      source.kind = source.kind or "other"
      amount = ask(soldier, amount, source)
      if amount <= 0 then return 0 end
      take(soldier, amount, source)
      return amount
    end

    function M.kill(soldier, source)
      if type(soldier) ~= "table" or soldier.dead == 1 then return false end
      source = type(source) == "table" and source or {}
      -- The handlers get the caller's own table, which he may use again for a wound that isn't one.
      local lethal = source.lethal
      source.kind, source.lethal = source.kind or "other", true
      local health, vehicle = num(soldier.health) or 0, is_vehicle(soldier)
      local left = (vehicle and ask_vehicle or ask)(soldier, math.max(200, health * 2), source)
      source.lethal = lethal
      local dies = left >= health
      if vehicle then
        if dies or left > 0 then take_vehicle(soldier, math.min(left, health), source) end
        return dies
      end
      if dies or left > 0 then take(soldier, math.min(left, health), source, dies) end
      return dies
    end

    -- Two of the game's functions share their lines with others: which one runs is noted.
    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(rawget(_G, name)) ~= "function" then return end
      if type(w) == "function" then w(name, make) else _G[name] = make(_G[name]) end
    end
    function M.install()
      if M.installed or type(rawget(_G, "soldierHit2")) ~= "function" then return end
      M.installed = true
      local C = _G.QM.Events and _G.QM.Events.combat
      if C then
        C.wanted = true
        C.install()
      end
      wrap("soldierHit2", function(game) return function(...)
        in_vehicle_gun = true
        game(...)
        in_vehicle_gun = false
      end end)
      wrap("blendkorperEffect", function(game) return function(...)
        in_gas = true
        game(...)
        in_gas = false
      end end)
    end
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function()
        in_vehicle_gun, in_gas = false, false
        if #M.handlers > 0 or anyone() then M.install() end
      end, "qm:damage")
    end
  end
end
