-- QuarterMaster: every wound asked about before it lands (QM.Damage, feature damage_hook)
--   QM.Damage.on(fn[, owner])    fn(soldier, amount, source) for each wound the game or a mod is
--                                about to give a soldier; returns the amount he takes instead
--                                (0: none), or nothing to leave it. Handlers run in the order
--                                they were added, each with what the last one left
--   QM.Damage.off(owner)         takes an owner's away
--   QM.Damage.deal(soldier, amount[, source])  wounds him through the same handlers, dead or down
--                                as the game has it at 10 health or less; returns what he took
--   source: kind ("shot", "vehicle_gun", "melee", "blast", "mine", "fire", "bleed", "wire", "gas",
--     "fall", "backblast", or a mod's own), by (the soldier or vehicle that did it, when the game
--     knows), weapon (its weapon's tag, or the explosion's), explosion (the game's entry, with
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
        local C = _G.QM.Events and _G.QM.Events.combat
        source.by = C and C.cause and C.cause.killer or nil
      elseif kind == "bleed" and in_gas then source.kind = "gas"
      else source.by, source.weapon = by, weapon_of(by) end
      return ask(soldier, amount, source)
    end

    -- An outright kill (an explosion's middle, an anti-tank rifle): true when it goes ahead. A
    -- handler that lets less through leaves him alive with it taken, down at the worst.
    function __qm_kill(soldier, kind, by)
      if #M.handlers == 0 or type(soldier) ~= "table" or soldier.dead == 1 then return true end
      local health = num(soldier.health) or 0
      local source = { kind = kind, lethal = true, by = kind ~= "blast" and by or nil,
        explosion = kind == "blast" and by or nil, weapon = kind == "blast" and type(by) == "table" and by.tag or weapon_of(by) }
      local left = ask(soldier, math.max(200, health * 2), source)
      if left >= health then return true end
      soldier.health = health - left
      return false
    end

    function M.deal(soldier, amount, source)
      if type(soldier) ~= "table" or soldier.dead == 1 or not num(amount) or amount <= 0 then return 0 end
      source = type(source) == "table" and source or {}
      source.kind = source.kind or "other"
      amount = ask(soldier, amount, source)
      if amount <= 0 then return 0 end
      soldier.health = (num(soldier.health) or 0) - amount
      if soldier.health <= 10 and (soldier.called or 0) == 0 and soldier.dead ~= 1 then
        local loot, death = rawget(_G, "dropLoot"), rawget(_G, "death")
        if type(loot) == "function" then pcall(loot, soldier) end
        if type(death) == "function" then pcall(death, soldier) end
      end
      return amount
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
