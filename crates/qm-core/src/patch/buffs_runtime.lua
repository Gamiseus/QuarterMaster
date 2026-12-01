-- QuarterMaster: buffs (QM.Buffs)
-- The game keeps a soldier's combat modifiers on timed buffs: buffer(dude, type) adds one, and
-- buffUpdate() adds up every live buff's numbers into the soldier's fields each second
-- (penetration, damageResist, pinResist ...), which its code reads everywhere. QM.Buffs gives
-- those numbers names a mod chooses: a buff defined here is one buffer() knows, and a buff can
-- be held, on a soldier while he holds a weapon or is of a class.
--   QM.Buffs.define(name, { like = "<game buff>", name = "<shown>", time = 30 | "lasting",
--                           stack = false, <stat> = n, ... })
--   QM.Buffs.give(soldier, name, { time = n })   a buff now (the game's own names work too)
--   QM.Buffs.remove(soldier, name), QM.Buffs.has(soldier, name)
--   QM.Buffs.near(soldier, name, radius, "allies" | "enemies" | "all")  every soldier near him
--   QM.Buffs.class(class, name, side)            held by every soldier of a class
--   QM.Buffs.get(name), QM.Buffs.GAME, QM.Buffs.STATS
do
  _G.QM = _G.QM or {}
  if not _G.QM.Buffs then
    local B = { defs = {}, classes = {}, warned = {}, holders = {} }
    _G.QM.Buffs = B

    local function warn(msg)
      print("[QM][Buffs] " .. msg)
    end

    -- The buff numbers, as a mod writes them and as the game's fields are named.
    B.STATS = {
      pin_resist = "pinResist", damage_resist = "damageResist", penetration = "penetration",
      soft_skin_bonus = "softSkinBonus", burst_bonus = "burstBonus", detect_bonus = "detectBonus",
      damage_bonus = "damageBonus", incineration = "incineration", bulk_bonus = "bulkBonus",
      heal_bonus = "healBonus", hawk_eye = "hawkEye", head_shot = "headShot", flamer = "flamer",
      observing = "observing", stealth = "stealth", reaction_bonus = "reactionBonus",
      skill_bonus = "skillBonus", move_bonus = "moveBonus", extinguish_bonus = "extinguishBonus",
    }

    -- The game's buffs (urb_engine.lua buffer), what like copies: time, then numbers.
    B.GAME = {
      ["charge"] = { time = 10, pin_resist = 100, damage_resist = 20 },
      ["AP rounds"] = { time = 60, penetration = 10, soft_skin_bonus = 20 },
      ["hold fast"] = { time = 30 },
      ["bipod"] = { time = "lasting", bulk_bonus = 50, burst_bonus = 20 },
      ["overwatch"] = { time = 120, pin_resist = 25, detect_bonus = 100 },
      ["incendiary"] = { time = 60, damage_bonus = 20, incineration = 10 },
      ["care"] = { time = 60, heal_bonus = 500 },
      ["hawk eye"] = { time = 30, hawk_eye = 1 },
      ["head shot"] = { time = "lasting", head_shot = 1 },
      ["flamer"] = { time = 60, flamer = 1 },
      ["observe"] = { time = "lasting", observing = 1 },
      ["highGround"] = { time = "lasting", damage_resist = 10, detect_bonus = 10, damage_bonus = 10 },
      ["stealth"] = { time = 30, stealth = 100 },
      ["camo"] = { time = 30, stealth = 100 },
      ["rally"] = { time = 10, pin_resist = 100 },
      ["tactical"] = { time = 60, skill_bonus = 20, reaction_bonus = 50 },
      ["lone wolf"] = { time = "lasting", damage_bonus = 10 },
      ["valor"] = { time = "lasting", pin_resist = 25 },
      ["courage"] = { time = "lasting", damage_resist = 10 },
      ["bacon"] = { time = "lasting", extinguish_bonus = 50 },
      ["iron cross"] = { time = 60, damage_resist = 15, damage_bonus = 10, skill_bonus = 5 },
    }

    local LASTING = 999   -- the game's timer for a buff that never runs out

    -- A buff's numbers, checked: like first, then its own keys on top.
    function B.define(name, fields)
      if type(name) ~= "string" or name == "" then warn("define: a buff needs a name") return nil end
      fields = fields or {}
      local d = { id = name, label = fields.name or name, time = 30, stack = fields.stack ~= false, stats = {} }
      if fields.like ~= nil then
        local g = B.GAME[fields.like]
        if g then
          for k, v in pairs(g) do if k == "time" then d.time = v else d.stats[k] = v end end
        else
          warn(name .. ": like = " .. tostring(fields.like) .. " is not one of the game's buffs")
        end
      end
      if fields.time ~= nil then
        if fields.time == "lasting" or (type(fields.time) == "number" and fields.time > 0) then
          d.time = fields.time
        else
          warn(name .. ": time is a number of seconds or \"lasting\"")
        end
      end
      for k, v in pairs(fields) do
        if B.STATS[k] then
          if type(v) == "number" then d.stats[k] = v else warn(name .. ": " .. k .. " is a number") end
        elseif k ~= "like" and k ~= "name" and k ~= "time" and k ~= "stack" then
          warn(name .. ": " .. tostring(k) .. " is not a buff number; left out")
        end
      end
      B.defs[name] = d
      B.wrap()
      return d
    end

    function B.get(name)
      return B.defs[name] or (B.GAME[name] and { id = name, label = name, game = true }) or nil
    end

    -- The buff table the game keeps on the soldier: every field at 0, then the buff's.
    local function make(d, time)
      local t = time or d.time
      local buff = {
        buffType = d.label, buffTimer = (t == "lasting") and LASTING or t, qmBuff = d.id,
        pinResist = 0, holdFastBonus = 0, damageResist = 0, penetration = 0, softSkinBonus = 0,
        burstBonus = 0, coneBonus = 0, detectBonus = 0, damageBonus = 0, incineration = 0,
        bulkBonus = 0, healBonus = 0, hawkEye = 0, headShot = 0, flamer = 0, observing = 0,
        stealth = 0, reactionBonus = 0, skillBonus = 0, moveBonus = 0, extinguishBonus = 0,
        defenseBonus = 0,
      }
      for k, v in pairs(d.stats) do buff[B.STATS[k]] = v end
      return buff
    end

    local function find(dude, name)
      local d = B.defs[name]
      local id = d and d.id or name
      for i, b in ipairs(dude.buff or {}) do
        if b.qmBuff == id or (b.qmBuff == nil and b.buffType == name) then return i, b end
      end
      return nil
    end

    function B.has(dude, name)
      return type(dude) == "table" and find(dude, name) ~= nil
    end

    function B.give(dude, name, opts)
      if type(dude) ~= "table" then return false end
      dude.buff = dude.buff or {}
      local d = B.defs[name]
      local time = type(opts) == "table" and opts.time or nil
      if not d then
        local buffer = B.original_buffer or rawget(_G, "buffer")
        if B.GAME[name] and type(buffer) == "function" then
          buffer(dude, name)
          if time then dude.buff[#dude.buff].buffTimer = time end
          return true
        end
        if not B.warned[name] then warn("give: there is no buff " .. tostring(name)) B.warned[name] = true end
        return false
      end
      if not d.stack then
        local _, b = find(dude, name)
        if b then
          local t = time or d.time
          b.buffTimer = (t == "lasting") and LASTING or t
          return true
        end
      end
      dude.buff[#dude.buff + 1] = make(d, time)
      return true
    end

    function B.remove(dude, name)
      local i = type(dude) == "table" and find(dude, name)
      while i do
        table.remove(dude.buff, i)
        i = find(dude, name)
      end
    end

    -- Soldiers within radius of a soldier: his side's ("allies", him too), the other side's
    -- ("enemies"), or everyone ("all").
    function B.near(dude, name, radius, who)
      who = who or "allies"
      local troops = _G.player and _G.player.deployedTroops or {}
      local n = 0
      for _, s in ipairs(troops) do
        local alive = (tonumber(s.health) or 0) > 10 and (s.dead or 0) == 0
        local same = s.faction == dude.faction
        if alive and ((who == "all") or (who == "allies" and same) or (who == "enemies" and not same)) then
          local dx, dy = (s.x or 0) - (dude.x or 0), (s.y or 0) - (dude.y or 0)
          if dx * dx + dy * dy <= radius * radius then
            if B.give(s, name) then n = n + 1 end
          end
        end
      end
      return n
    end

    -- Held buffs: a class's (B.classes), and a weapon's (its QM.Weapons behaviour's buff).
    function B.class(class, name, side)
      B.classes[class] = name and { buff = name, side = side } or nil
      B.wrap()
    end

    local function wanted(dude)
      local out = {}
      local c = dude.spec and B.classes[dude.spec]
      if c and (c.side == nil or c.side == dude.faction) then out[c.buff] = true end
      local W = _G.QM and _G.QM.Weapons
      local wb = W and W.of and W.of(dude.weapon)
      if wb and wb.buff then out[wb.buff] = true end
      for _, fn in ipairs(B.holders) do
        local ok, err = pcall(fn, dude, out)
        if not ok then warn("a held buff failed: " .. tostring(err)) end
      end
      return out
    end

    -- More held buffs: fn(soldier, out) sets out[buff name] = true for each one he holds
    -- (perks, battle conditions ...).
    function B.hold_with(fn)
      if type(fn) == "function" then B.holders[#B.holders + 1] = fn end
      B.wrap()
    end

    function B.hold(dude)
      if type(dude) ~= "table" or type(dude.buff) ~= "table" then return end
      local want = wanted(dude)
      for i = #dude.buff, 1, -1 do
        local b = dude.buff[i]
        if b.qmHeld then
          if want[b.qmBuff] == true then want[b.qmBuff] = "have" else table.remove(dude.buff, i) end
        end
      end
      for name, v in pairs(want) do
        if v == true then
          local d = B.defs[name]
          if d then
            local b = make(d, "lasting")
            b.qmHeld = true
            dude.buff[#dude.buff + 1] = b
          end
        end
      end
    end

    -- buffer knows the mods' buffs, and buffUpdate puts held buffs on and off first.
    -- (The game's buffUpdate goes over the deployed soldiers; vehicles keep their own.)
    function B.wrap()
      if not B.wrapped_buffer then
        local orig = rawget(_G, "buffer")
        if type(orig) == "function" then
          B.wrapped_buffer = true
          B.original_buffer = orig
          _G.buffer = function(dude, buffType, ...)
            if B.defs[buffType] then return B.give(dude, buffType) end
            return orig(dude, buffType, ...)
          end
        end
      end
      if not B.wrapped_update then
        local orig = rawget(_G, "buffUpdate")
        if type(orig) == "function" then
          B.wrapped_update = true
          _G.buffUpdate = function(...)
            local troops = _G.player and _G.player.deployedTroops
            if type(troops) == "table" then
              for _, dude in ipairs(troops) do B.hold(dude) end
            end
            return orig(...)
          end
        end
      end
    end

    -- A mod loaded before the game's buff functions: wrap them once a battle starts.
    if _G.QM.Events and type(_G.QM.Events.on) == "function" then
      _G.QM.Events.on("battle_start", function() if next(B.defs) or next(B.classes) then B.wrap() end end, "qm:buffs")
    end

    -- From a mod's [buffs] in qm.toml: each named <mod id>:<name>, and its plain name too
    -- when no other buff has it.
    function B.load(mod_id, t)
      for name, fields in pairs(t or {}) do
        local id = tostring(mod_id) .. ":" .. tostring(name)
        local d = B.define(id, fields)
        if d and fields.name == nil then d.label = tostring(name) end
        if d and not B.defs[name] then B.defs[name] = d end
      end
    end
  end
end
