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
--   QM.Buffs.near(soldier, name, radius, "allies" | "enemies" | "squad" | "all")  every soldier near him
--   QM.Buffs.class(class, name, side)            held by every soldier of a class
-- Two keys on a buff decide who holds it and whom it reaches:
--   held_by = { classes = {..}, units = {..}, ranks = {0..3, "recruit"}, vehicles = {..},
--               side = "allied" | "axis" }       held while he matches every list given
--   aura = { radius = n, targets = "allies" | "enemies" | "squad" | "all", self = false }
--                                                whoever holds it gives it to those in range
--   QM.Buffs.get(name), QM.Buffs.GAME, QM.Buffs.STATS
--   QM.Buffs.total(soldier, number)              his buffs' number added up (QuarterMaster's too)
--   QM.Buffs.plates(soldier) -> left, most       QM.Buffs.refill(soldier) fills them again
-- QuarterMaster's own numbers (QM.Buffs.NUMBERS), which the game's code never reads, so
-- QuarterMaster acts on them: plates stop a hit before its damage (one hook in soldierHit), and
-- fill when the buff starts, at a battle's start and when the soldier takes an item;
-- morale_resist takes a share off each morale loss (moraleHit); bleed_resist a share off the
-- chance to bleed (ribNoBleed); wall_pass_bonus is added to his grenades' wall_pass;
-- block_front stops a share of the bullets from in front of him (the plate hook); morale_damage
-- makes the morale his shots take larger or smaller (moraleHit, told who fired); ammo_bonus is
-- added to his penetration against cover on the ground (savedByCover), as the game's special
-- ammo adds 10; max_ammo_bonus makes his magazine larger or smaller, kept in step once a second.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Buffs then
    local B = { defs = {}, classes = {}, warned = {}, holders = {}, auras = {}, held = {} }
    _G.QM.Buffs = B

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Buffs", tostring(msg)) else print("[QM][Buffs] " .. tostring(msg)) end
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

    -- QuarterMaster's own buff numbers and the fields they take on a buff.
    B.NUMBERS = {
      plates = "qmPlates", morale_resist = "qmMoraleResist", bleed_resist = "qmBleedResist",
      wall_pass_bonus = "qmWallPassBonus", block_front = "qmBlockFront",
      morale_damage = "qmMoraleDamage", ammo_bonus = "qmAmmoBonus",
      max_ammo_bonus = "qmMaxAmmoBonus",
    }
    -- The numbers some buff uses: only those get their wrappers.
    B.used = {}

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
        if B.STATS[k] or B.NUMBERS[k] then
          if type(v) == "number" then d.stats[k] = v else warn(name .. ": " .. k .. " is a number") end
          if B.NUMBERS[k] then
            B.numbers = true
            B.used[k] = true
          end
        elseif k ~= "like" and k ~= "name" and k ~= "time" and k ~= "stack" and k ~= "aura" and k ~= "held_by"
          and k ~= "drain" then
          warn(name .. ": " .. tostring(k) .. " is not a buff number; left out")
        end
      end
      -- drain: { [resource] = n } taken each second while it is on (QM.Resources).
      if fields.drain ~= nil then
        local ok = type(fields.drain) == "table" and next(fields.drain) ~= nil
        for r, n in pairs(type(fields.drain) == "table" and fields.drain or {}) do
          if type(r) ~= "string" or type(n) ~= "number" or n <= 0 then ok = false end
        end
        if ok then
          d.drain = fields.drain
          B.drains = true
        else
          warn(name .. ": drain is { <resource> = amount a second }, each more than 0; left out")
        end
      end
      d.aura = B.read_aura(name, fields.aura)
      d.held_by = B.read_held_by(name, fields.held_by)
      B.auras[name] = d.aura and d or nil
      B.held[name] = d.held_by and d or nil
      B.defs[name] = d
      B.wrap()
      return d
    end

    B.TARGETS = { allies = true, enemies = true, squad = true, all = true }

    function B.read_aura(name, a)
      if a == nil then return nil end
      if type(a) ~= "table" or type(a.radius) ~= "number" or a.radius <= 0 then
        warn(name .. ": aura needs a radius more than 0; left out")
        return nil
      end
      local who = a.targets or "allies"
      if not B.TARGETS[who] then
        warn(name .. ": aura targets " .. tostring(who) .. " is not allies, enemies, squad or all; allies")
        who = "allies"
      end
      return { radius = a.radius, targets = who, self = a.self ~= false }
    end

    -- A list as a set; nil when it is not given or empty.
    local function set(list)
      if type(list) ~= "table" or next(list) == nil then return nil end
      local out = {}
      for _, v in pairs(list) do out[v] = true end
      return out
    end

    function B.read_held_by(name, h)
      if h == nil then return nil end
      if type(h) ~= "table" then warn(name .. ": held_by is a table; left out") return nil end
      local out = { classes = set(h.classes), units = set(h.units), ranks = set(h.ranks),
        vehicles = set(h.vehicles), side = h.side }
      if not (out.classes or out.units or out.ranks or out.vehicles or out.side) then
        warn(name .. ": held_by names no one; left out")
        return nil
      end
      return out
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
      for k, v in pairs(d.stats) do buff[B.STATS[k] or B.NUMBERS[k]] = v end
      return buff
    end

    -- The buff a held buff or an aura names: a mod's, or one of the game's (held with the game's
    -- own numbers, as long as it is wanted). The game puts some of its buffs on and takes them
    -- off itself by name (high ground outside its circle, bipod when he moves, ...): a held copy
    -- of one is named so the game leaves it alone.
    B.HELD_LABEL = { highGround = "High ground", bipod = "Bipod", overwatch = "Overwatch", observe = "Observe",
      flamer = "Flamer", ["head shot"] = "Head shot", stealth = "Stealth", camo = "Camo" }
    B.game_held = {}
    local function held_def(name)
      local d = B.defs[name]
      if d then return d end
      local g = B.GAME[name]
      if not g then return nil end
      d = B.game_held[name]
      if not d then
        d = { id = name, label = B.HELD_LABEL[name] or name, time = "lasting", stats = {} }
        for k, v in pairs(g) do if k ~= "time" then d.stats[k] = v end end
        B.game_held[name] = d
      end
      return d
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

    local function alive(s)
      return (tonumber(s.health) or 0) > 10 and (s.dead or 0) == 0
    end

    -- Whether a soldier is within radius of a soldier or vehicle and one it reaches: its
    -- side's ("allies"), the player's soldiers ("squad"), the other side's ("enemies") or
    -- anyone's ("all"). QM.Buffs.near and auras both ask this.
    local function reaches(src, s, radius, who)
      local same = s.faction == src.faction
      if who == "allies" then
        if not same then return false end
      elseif who == "squad" then
        if not same or s.playerControlled ~= 1 then return false end
      elseif who == "enemies" then
        if same then return false end
      end
      local dx, dy = (s.x or 0) - (src.x or 0), (s.y or 0) - (src.y or 0)
      return dx * dx + dy * dy <= radius * radius
    end

    -- Soldiers within radius of a soldier, him too when he is one it reaches.
    function B.near(dude, name, radius, who)
      who = who or "allies"
      local troops = _G.player and _G.player.deployedTroops or {}
      local n = 0
      for _, s in ipairs(troops) do
        if alive(s) and reaches(dude, s, radius, who) then
          if B.give(s, name) then n = n + 1 end
        end
      end
      return n
    end

    -- Held buffs: a class's (B.classes), and a weapon's (its QM.Weapons behaviour's buff).
    function B.class(class, name, side)
      B.classes[class] = name and { buff = name, side = side } or nil
      B.wrap()
    end

    -- Whether a soldier matches a buff's held_by: every list given, and its side.
    local function holds(h, dude)
      if h.side and dude.faction ~= h.side then return false end
      local any = false
      if h.classes then
        if not h.classes[dude.spec] then return false end
        any = true
      end
      if h.units then
        local unit = dude.tag
        if unit == nil or unit == dude.faction then unit = "base" end
        -- A mark QuarterMaster puts on soldiers the game makes as another unit (tank_crew).
        if not h.units[unit] and not (dude.qmUnit and h.units[dude.qmUnit]) then return false end
        any = true
      end
      if h.ranks then
        if not h.ranks[dude.rank == nil and "recruit" or dude.rank] then return false end
        any = true
      end
      -- side alone: every soldier of it; vehicles alone: none.
      return any or (h.side ~= nil and h.vehicles == nil)
    end

    -- The buffs a soldier holds, by their ids.
    local function wanted(dude)
      local out = {}
      local c = dude.spec and B.classes[dude.spec]
      if c and (c.side == nil or c.side == dude.faction) then out[c.buff] = true end
      local W = _G.QM and _G.QM.Weapons
      local wb = W and W.of and W.of(dude.weapon)
      if wb and wb.buff then out[wb.buff] = true end
      for name, d in pairs(B.held) do
        if name == d.id and holds(d.held_by, dude) then out[name] = true end
      end
      for _, fn in ipairs(B.holders) do
        local ok, err = pcall(fn, dude, out)
        if not ok then warn("a held buff failed: " .. tostring(err)) end
      end
      -- A buff named by its plain name is held under its id, so it stays on and is not made again.
      local ids = {}
      for name in pairs(out) do
        local d = held_def(name)
        if d then ids[d.id] = true end
      end
      return ids
    end

    -- Auras: every holder alive (soldiers, and vehicles not destroyed for held_by.vehicles)
    -- gives the buff to those it reaches; self = false takes his own off him. wants holds each
    -- soldier's buffs, as wanted gives them, by his place in the list.
    local NONE = {}

    local function spread(troops, wants)
      local vehicles = _G.player and _G.player.deployedVehicles
      for id, d in pairs(B.auras) do
        if id == d.id then
          local srcs = {}
          for i, dude in ipairs(troops) do
            local w = wants[i]
            if w and w[id] and alive(dude) then
              srcs[#srcs + 1] = dude
              if not d.aura.self then w[id] = nil end
            end
          end
          local h = d.held_by
          if h and h.vehicles and type(vehicles) == "table" then
            for _, v in ipairs(vehicles) do
              if type(v) == "table" and (v.dead or 0) == 0 and h.vehicles[v.tag]
                and (h.side == nil or h.side == v.faction) then
                srcs[#srcs + 1] = v
              end
            end
          end
          if #srcs > 0 then
            -- Those without it, in strips one radius wide across the map, so each holder
            -- looks only at the strips beside his.
            local r, who = d.aura.radius, d.aura.targets
            local strips = {}
            for i, s in ipairs(troops) do
              local w = wants[i]
              if w and not w[id] and alive(s) then
                local k = math.floor((s.x or 0) / r)
                local strip = strips[k]
                if not strip then strip = {} strips[k] = strip end
                strip[#strip + 1] = i
              end
            end
            for _, src in ipairs(srcs) do
              local k = math.floor((src.x or 0) / r)
              for j = k - 1, k + 1 do
                for _, i in ipairs(strips[j] or NONE) do
                  local w, s = wants[i], troops[i]
                  if not w[id] and s ~= src and reaches(src, s, r, who) then w[id] = true end
                end
              end
            end
          end
        end
      end
    end

    -- More held buffs: fn(soldier, out) sets out[buff name] = true for each one he holds
    -- (perks, battle conditions ...).
    function B.hold_with(fn)
      if type(fn) == "function" then B.holders[#B.holders + 1] = fn end
      B.wrap()
    end

    function B.hold(dude, want)
      if type(dude) ~= "table" or type(dude.buff) ~= "table" then return end
      want = want or wanted(dude)
      -- Buffs whose drain the soldier can't pay stay off (QM.Resources).
      if type(dude.qmResOff) == "table" then
        for id in pairs(dude.qmResOff) do want[id] = nil end
      end
      for i = #dude.buff, 1, -1 do
        local b = dude.buff[i]
        if b.qmHeld then
          if want[b.qmBuff] == true then want[b.qmBuff] = "have" else table.remove(dude.buff, i) end
        end
      end
      for name, v in pairs(want) do
        if v == true then
          local d = held_def(name)
          if d then
            local b = make(d, "lasting")
            b.qmHeld = true
            dude.buff[#dude.buff + 1] = b
          end
        end
      end
    end

    -- A soldier's buffs' number added up: one of the game's or of QuarterMaster's.
    function B.total(dude, stat)
      local field = B.NUMBERS[stat] or B.STATS[stat] or stat
      local n = 0
      if type(dude) == "table" and type(dude.buff) == "table" then
        for _, b in ipairs(dude.buff) do n = n + (tonumber(b[field]) or 0) end
      end
      return n
    end

    local function share(dude, stat)
      local r = B.total(dude, stat)
      if r <= 0 then return 0 end
      return r > 1 and 1 or r
    end

    -- Plates left and the most he can carry. A buff that raises the most comes with its plates;
    -- one that ends takes away those he can no longer carry.
    function B.plates(dude)
      if type(dude) ~= "table" then return 0, 0 end
      local most = math.floor(B.total(dude, "plates"))
      local seen = tonumber(dude.qmPlatesMost) or 0
      local left = tonumber(dude.qmPlatesLeft) or 0
      if most > seen then left = left + (most - seen) end
      if left > most then left = most end
      if left < 0 then left = 0 end
      dude.qmPlatesMost, dude.qmPlatesLeft = most, left
      return left, most
    end

    function B.refill(dude)
      local _, most = B.plates(dude)
      if type(dude) == "table" then dude.qmPlatesLeft = most end
      return most
    end

    -- Whether `from` stands in the front third of the way `dude` faces (120 degrees). The game
    -- turns a soldier to face a target at atan2(dude - target) + pi/2.
    function B.in_front(dude, from)
      if type(dude) ~= "table" or type(from) ~= "table" then return false end
      local x, y, fx, fy = tonumber(dude.x), tonumber(dude.y), tonumber(from.x), tonumber(from.y)
      if not (x and y and fx and fy) then return false end
      local to = (math.atan2 or math.atan)(y - fy, x - fx)
      local d = (to - ((tonumber(dude.rotation) or 0) - math.pi / 2) + math.pi) % (2 * math.pi) - math.pi
      return math.abs(d) <= math.pi / 3
    end

    local function play(name)
      local snd = rawget(_G, name)
      if snd and snd.clone then
        pcall(function()
          local s = snd:clone()
          s:setPitch((100 + math.random(15)) / 100)
          s:play()
        end)
      end
    end

    -- soldierHit asks this before a bullet's damage: true when a block from the front or a
    -- plate stopped it.
    _G.__qm_plate_stop = function(dude, shooter)
      local block = share(dude, "block_front")
      if block > 0 and math.random() < block and B.in_front(dude, shooter) then
        local floaty = rawget(_G, "floatyText")
        if type(floaty) == "function" then pcall(floaty, dude, "blocked") end
        play("cqcParry" .. math.random(3))
        return true
      end
      local left = B.plates(dude)
      if left < 1 then return false end
      dude.qmPlatesLeft = left - 1
      local floaty = rawget(_G, "floatyText")
      if type(floaty) == "function" then
        pcall(floaty, dude, left - 1 == 0 and "plate stopped it, none left" or ("plate stopped it, " .. (left - 1) .. " left"))
      end
      play("vetSave")
      return true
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

    -- The game functions QuarterMaster's numbers work through, wrapped once a buff uses one.
    function B.wrap_numbers()
      if B.wrapped_numbers then return end
      local morale, bleed, loot = rawget(_G, "moraleHit"), rawget(_G, "ribNoBleed"), rawget(_G, "applyLoot")
      if type(morale) ~= "function" or type(bleed) ~= "function" or type(loot) ~= "function" then return end
      B.wrapped_numbers = true
      wrap_game("moraleHit", function(morale) return function(dude, hit, ...)
        if type(hit) == "number" and hit > 0 then
          hit = hit * (1 - share(dude, "morale_resist"))
          local by = B.shooter
          if by ~= nil and by ~= dude then
            local more = B.total(by, "morale_damage")
            if more ~= 0 then hit = hit * math.max(0, 1 + more) end
          end
        end
        return morale(dude, hit, ...)
      end end)
      wrap_game("ribNoBleed", function(bleed) return function(soldier, ...)
        local r = share(soldier, "bleed_resist")
        if r > 0 and math.random() < r then return true end
        return bleed(soldier, ...)
      end end)
      wrap_game("applyLoot", function(loot) return function(dude, ...)
        local r = loot(dude, ...)
        B.refill(dude)
        return r
      end end)
      B.wrap_more()
    end

    -- The numbers that wrap more of the game, once a buff uses them (a buff defined later
    -- comes here again through B.wrap).
    local function shooter_is(prev, ...)
      B.shooter = prev
      return ...
    end
    function B.wrap_more()
      if not B.wrapped_numbers then return end
      -- morale_damage: who is firing, for moraleHit. The game's own fire: a shot as it leaves
      -- (weaponFiring), its hit or miss (soldierHit, soldierMissed), a miss's spray (smallArmMiss).
      if B.used.morale_damage and not B.wrapped_shooter then
        B.wrapped_shooter = true
        local troops = function() return _G.player and _G.player.deployedTroops or {} end
        local conv = function(id) local f = rawget(_G, "convertedId") return type(f) == "function" and f(id) or id end
        local by = {
          weaponFiring = function(idz) return troops()[idz] end,
          soldierHit = function(a) return troops()[conv(a)] end,
          soldierMissed = function(a) return troops()[conv(a)] end,
          smallArmMiss = function(shooter) return shooter end,
        }
        for name, who in pairs(by) do
          if type(rawget(_G, name)) == "function" then
            wrap_game(name, function(game) return function(a, ...)
              local prev = B.shooter
              B.shooter = who(a)
              return shooter_is(prev, game(a, ...))
            end end)
          end
        end
      end
      -- ammo_bonus: the shooter's penetration against cover on the ground, for this roll only.
      if B.used.ammo_bonus and not B.wrapped_cover and type(rawget(_G, "savedByCover")) == "function" then
        B.wrapped_cover = true
        wrap_game("savedByCover", function(game) return function(dude, shooter, ...)
          local bonus = type(shooter) == "table" and B.total(shooter, "ammo_bonus") or 0
          if bonus == 0 then return game(dude, shooter, ...) end
          local was = shooter.penetration
          shooter.penetration = (tonumber(was) or 0) + bonus
          local r = game(dude, shooter, ...)
          shooter.penetration = was
          return r
        end end)
      end
    end

    -- max_ammo_bonus: his gun's magazine from the size the game gave it. A gun the game made
    -- again (another weapon, a reload of the table) is read afresh; ammo above the new size goes.
    function B.magazine(dude)
      local w = type(dude) == "table" and dude.weapon
      if type(w) ~= "table" or type(w.maxAmmo) ~= "number" then return end
      local more = B.total(dude, "max_ammo_bonus")
      if w.qmMagTag ~= w.tag or w.maxAmmo ~= w.qmMagSet then
        if more == 0 and w.qmMagBase == nil then return end
        w.qmMagBase, w.qmMagTag = w.maxAmmo, w.tag
      end
      local size = math.max(1, math.floor(w.qmMagBase * (1 + more) + 0.5))
      w.maxAmmo, w.qmMagSet = size, size
      if type(w.ammo) == "number" and w.ammo > size then w.ammo = size end
    end

    -- Every deployed soldier's held buffs and the auras that reach him, put on and off. The
    -- game adds up buffs once a second (buffUpdate), so this runs then, just before.
    function B.hold_all()
      local troops = _G.player and _G.player.deployedTroops
      if type(troops) ~= "table" then return end
      local wants = {}
      for i, dude in ipairs(troops) do
        if type(dude) == "table" then wants[i] = wanted(dude) end
      end
      if next(B.auras) then spread(troops, wants) end
      for i, dude in ipairs(troops) do
        if wants[i] then B.hold(dude, wants[i]) end
      end
      if B.used.max_ammo_bonus then
        for _, dude in ipairs(troops) do B.magazine(dude) end
      end
    end

    -- buffer knows the mods' buffs, and buffUpdate puts held buffs on and off first.
    -- (The game's buffUpdate goes over the deployed soldiers; vehicles keep their own.)
    function B.wrap()
      if B.numbers then
        B.wrap_numbers()
        B.wrap_more()
      end
      if not B.wrapped_buffer then
        local orig = rawget(_G, "buffer")
        if type(orig) == "function" then
          B.wrapped_buffer = true
          wrap_game("buffer", function(orig)
            B.original_buffer = orig
            return function(dude, buffType, ...)
              if B.defs[buffType] then return B.give(dude, buffType) end
              return orig(dude, buffType, ...)
            end
          end)
        end
      end
      if not B.wrapped_update then
        local orig = rawget(_G, "buffUpdate")
        if type(orig) == "function" then
          B.wrapped_update = true
          wrap_game("buffUpdate", function(orig) return function(...)
            B.hold_all()
            return orig(...)
          end end)
        end
      end
    end

    -- A mod loaded before the game's buff functions: wrap them once a battle starts.
    if _G.QM.Events and type(_G.QM.Events.on) == "function" then
      _G.QM.Events.on("battle_start", function()
        if next(B.defs) or next(B.classes) then B.wrap() end
        -- Nothing holds them now: a removed mod's held and lasting buffs would stay on for good.
        if not B.wrapped_update then
          for _, dude in ipairs(_G.player and _G.player.deployedTroops or {}) do
            local list = type(dude) == "table" and dude.buff
            if type(list) == "table" then
              for i = #list, 1, -1 do
                local b = list[i]
                if type(b) == "table" and b.qmBuff ~= nil and (b.qmHeld or not B.defs[b.qmBuff]) then
                  table.remove(list, i)
                end
              end
            end
          end
        end
        -- Plates are full at a battle's start.
        if B.numbers then
          for _, dude in ipairs(_G.player and _G.player.deployedTroops or {}) do B.refill(dude) end
        end
      end, "qm:buffs")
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
