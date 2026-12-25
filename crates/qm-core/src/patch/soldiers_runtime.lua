-- QuarterMaster: what a unit's soldiers are made with (QM.Soldiers, [soldiers], feature soldiers)
--   QM.Soldiers.set(filter, numbers[, owner])   filter: { side, unit, class }; numbers: { stats =
--                                { health = 150 }, scale = { speed = 1.1 }, add = { skill = 5 },
--                                weapon = "mp40" }. For soldiers made from now on, once each as he
--                                arrives; the same filter again takes the place of its numbers
--   QM.Soldiers.clear(filter)    stops it; soldiers already there keep theirs
-- For each number: stats is the number itself, then scale times it, then add on top. The rules
-- hold in the order they were set. A class he takes later adds its own bonus to what he has.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Soldiers then
    local S = { rules = {} }
    _G.QM.Soldiers = S

    S.FIELDS = {
      health = "maxHealth", skill = "skill", speed = "speed", morale = "morale", detect_range = "detectRange",
      mine_detect_range = "mineDetectRange", hth_damage = "hthDamage",
    }

    local function warn(msg, mod_id) if _G.QM.Log then _G.QM.Log.warn("Soldiers", tostring(msg), mod_id) else print("[QM][Soldiers] " .. tostring(msg)) end end

    local function name_of(filter)
      local out = {}
      for _, k in ipairs({ "side", "unit", "class" }) do
        local v, names = filter[k], {}
        for _, x in ipairs(type(v) == "table" and v or { v }) do names[#names + 1] = tostring(x) end
        table.sort(names)
        out[#out + 1] = v ~= nil and k .. " " .. table.concat(names, "/") or nil
      end
      return #out > 0 and table.concat(out, ", ") or "everyone"
    end

    -- The numbers that can be used; a wrong one is left out with a line in the log.
    local function checked(n, at, mod_id)
      if type(n) ~= "table" then warn(at .. ": the numbers are a table", mod_id) return nil end
      local out, any = { stats = {}, scale = {}, add = {} }, false
      for part, t in pairs(n) do
        if part == "weapon" and type(t) == "string" then out.weapon, any = t, true
        elseif part == "weapon" or not out[part] or type(t) ~= "table" then
          warn(at .. ": " .. tostring(part) .. " is not one of stats, scale, add (tables) or weapon (a tag); left out", mod_id)
        else
          for k, v in pairs(t) do
            if S.FIELDS[k] and type(v) == "number" and v == v then out[part][k], any = v, true
            else warn(at .. ": " .. part .. "." .. tostring(k) .. " is not a number of a soldier's; left out", mod_id) end
          end
        end
      end
      return any and out or nil
    end

    local function give(d, r)
      for key, field in pairs(S.FIELDS) do
        local exact, times, more = r.stats[key], r.scale[key], r.add[key]
        local old = tonumber(d[field]) or key == "health" and tonumber(d.health)
        if old and (exact or times or more) then
          local new = (exact or old) * (times or 1) + (more or 0)
          if key == "health" then
            new = math.max(1, new)
            -- Hurt as he arrives (a crew out of a burning tank): as hurt as before. Above his most
            -- (the game's SS): that much above it, unless the number itself is set.
            local now = tonumber(d.health) or old
            if now < old then now = new * now / old
            elseif exact then now = new
            else now = now + new - old end
            d.health = math.max(1, now)
          else
            new = math.max(0, new)
            if key == "morale" and tonumber(d.maxMorale) and d.maxMorale < new then d.maxMorale = new end
          end
          d[field] = new
        end
      end
      if r.weapon and type(d.weapon) == "table" and type(rawget(_G, "weaponCreator")) == "function" then weaponCreator(d.weapon, r.weapon) end
    end

    local function listen()
      if S.listening then return end
      S.listening = true
      _G.QM.Events.on("soldier_spawned", function(d, kind)
        if kind == "corpse" then return end
        for _, r in ipairs(S.rules) do if r.picks(d) then give(d, r.numbers) end end
      end, "qm:soldiers")
    end

    function S.clear(filter)
      if type(filter) ~= "table" then return end
      local name = name_of(filter)
      for i, r in ipairs(S.rules) do if r.name == name then return table.remove(S.rules, i) ~= nil end end
    end

    function S.set(filter, numbers, mod_id)
      local picks = type(filter) == "table" and _G.QM.AI.filter(filter)
      if not picks then warn("set: who is { side, unit, class }", mod_id) return nil end
      local name = name_of(filter)
      local n = checked(numbers, name, mod_id)
      if not n then return nil end
      S.clear(filter)
      S.rules[#S.rules + 1] = { name = name, picks = picks, numbers = n }
      listen()
      return true
    end

    -- [soldiers.<unit>] in qm.toml, or a faction's (side: its own). Each mod's own rules: one mod's
    -- never take the place of another's.
    function S.load(owner, t, side)
      local units = {}
      for unit in pairs(t) do units[#units + 1] = tostring(unit) end
      table.sort(units)
      for _, unit in ipairs(units) do
        local d = t[unit]
        local filter = { unit = unit, side = d.side or side }
        local n = checked({ stats = d.stats, scale = d.scale, add = d.add, weapon = d.weapon }, "soldiers." .. unit, owner)
        local name = tostring(owner) .. ": " .. name_of(filter)
        for i, r in ipairs(S.rules) do if r.name == name then table.remove(S.rules, i) break end end
        if n then
          S.rules[#S.rules + 1] = { name = name, picks = _G.QM.AI.filter(filter), numbers = n }
          listen()
        end
      end
    end
  end
end
