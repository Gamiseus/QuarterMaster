-- QuarterMaster: every wound asked about before it lands (QM.Damage, feature damage_hook)
--   QM.Damage.on(fn[, owner])    fn(soldier, amount, source) for each wound the game or a mod is
--                                about to give a soldier; returns the amount he takes instead
--                                (0: none), or nothing to leave it. Handlers run in the order
--                                they were added, each with what the last one left
--   QM.Damage.off(owner)         takes an owner's away
--   QM.Damage.deal(soldier, amount[, source])  wounds him through the same handlers, dead or down
--                                as the game has it at 10 health or less; returns what he took
--   QM.Damage.kill(soldier[, source])  kills him whatever his health: the handlers are asked as
--                                about any lethal wound. True when he dies of it; false when they
--                                let less through, which he loses, or when he is dead already
--                                (source.by and source.weapon, or its kind, are the killer and
--                                weapon soldier_killed names)
--   source: kind ("shot", "vehicle_gun", "melee", "blast", "mine", "fire", "bleed", "wire", "gas",
--     "fall", "backblast", or a mod's own), by (the soldier or vehicle that did it, when the game
--     knows; the combat events' hooks tell whose a blast was), weapon (its weapon's tag, or the explosion's), explosion (the game's entry, with
--     its x and y), lethal (true: he dies of it whatever his health; anything less and he lives
--     with what is left)
-- The hooks are in damage.rs, one for each place the game takes health from a soldier on the
-- field. A crew killed inside its vehicle has no soldier on the field and is not asked about.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Damage then
    local M = { handlers = {} }
    _G.QM.Damage = M
    local in_vehicle_gun, in_gas = false, false

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Damage", tostring(msg)) else print("[QM][Damage] " .. tostring(msg)) end end
    local function num(v) return type(v) == "number" and v == v and math.abs(v) < math.huge and v or nil end

    function M.on(fn, owner)
      if type(fn) ~= "function" then warn("on needs a function") return nil end
      M.handlers[#M.handlers + 1] = { fn = fn, owner = owner }
      M.install()
      return fn
    end
    function M.off(owner)
      local n = 0
      for i = #M.handlers, 1, -1 do
        if M.handlers[i].owner == owner or M.handlers[i].fn == owner then table.remove(M.handlers, i) n = n + 1 end
      end
      return n
    end

    -- What is left of a wound after every handler.
    local function ask(soldier, amount, source)
      local i = 1
      while i <= #M.handlers do
        local h = M.handlers[i]
        local ok, left = pcall(h.fn, soldier, amount, source)
        if not ok then
          warn("a handler failed and is taken away (" .. tostring(h.owner or "?") .. "): " .. tostring(left))
          table.remove(M.handlers, i)
        else
          if left == false then left = 0 end
          if num(left) then amount = math.max(0, left) end
          i = i + 1
        end
      end
      return amount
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

    function M.deal(soldier, amount, source)
      if type(soldier) ~= "table" or soldier.dead == 1 or not num(amount) or amount <= 0 then return 0 end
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
      local health = num(soldier.health) or 0
      local left = ask(soldier, math.max(200, health * 2), source)
      source.lethal = lethal
      local dies = left >= health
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
        if #M.handlers > 0 then M.install() end
      end, "qm:damage")
    end
  end
end
