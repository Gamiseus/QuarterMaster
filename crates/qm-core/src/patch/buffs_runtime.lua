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
--   QM.Buffs.class(class, name, side)            held by every soldier of a class: one buff per
--                                                class and side; without side, both sides'
-- Two keys on a buff decide who holds it and whom it reaches:
--   held_by = { classes = {..}, units = {..}, ranks = {0..4, "recruit"}, vehicles = {..},
--               side = "allied" | "axis" }       held while he matches every list given
--   aura = { radius = n, targets = "allies" | "enemies" | "squad" | "all", self = false }
--                                                whoever holds it gives it to those in range
-- Objects on the map hold buffs too: held_by = { objects = { "car", "<mod>:<id>" },
-- trees = true | { types }, groups = { "<map type>:<group>" } } (each while it stands; an
-- object is of the side it was placed for, else the buff's side, else "allied"). An aura's scale adds that share of the numbers
-- for each further holder in reach, up to max holders; targets = "objects" gives a buff's object
-- numbers (cover, sight, blast_resist, burns) to the objects in reach. damage_per_second takes
-- that much health each second from whoever has the buff; morale_per_second gives that much
-- morale (below 0: takes it), up to his most.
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
    local B = { defs = {}, classes = {}, warned = {}, holders = {}, auras = {}, held = {},
      object_held = {}, reach_objects = {} }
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
      max_ammo_bonus = "qmMaxAmmoBonus", damage_per_second = "qmDps",
      morale_per_second = "qmMps",
    }
    -- Numbers for objects: cover added to an object's cover, sight (blocks sight within this
    -- radius), blast_resist (the chance in 100 a blast leaves it standing), burns (see catch_fire).
    B.OBJECT_NUMBERS = { cover = true, sight = true, blast_resist = true, burns = true }
    -- (burns: the chance in 100 each second that a fire near the object catches it.)
    -- Numbers that are switches, never multiplied by an aura's scale.
    B.FLAGS = { hawk_eye = true, head_shot = true, flamer = true, observing = true }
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
      for k in pairs(B.OBJECT_NUMBERS) do
        local v = fields[k]
        if v ~= nil then
          if type(v) == "number" then
            d.objects = d.objects or {}
            d.objects[k] = v
            B.objects_used = true
          else
            warn(name .. ": " .. k .. " is a number")
          end
        end
      end
      if fields.like ~= nil then
        local g = B.GAME[fields.like]
        if g then
          for k, v in pairs(g) do if k == "time" then d.time = v else d.stats[k] = v end end
          -- Its aim bonus is no number: the game gives it to whoever has a buff of that name.
          if fields.like == "hold fast" then d.hold_fast, B.holds_fast = true, true end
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
          and k ~= "drain" and not B.OBJECT_NUMBERS[k] then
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
      local h = d.held_by
      B.object_held[name] = (h and (h.objects or h.trees or h.groups)) and d or nil
      B.reach_objects[name] = (d.aura and d.aura.targets == "objects") and d or nil
      if B.object_held[name] or B.reach_objects[name] then B.objects_dirty = true end
      B.defs[name] = d
      B.wrap()
      return d
    end

    B.TARGETS = { allies = true, enemies = true, squad = true, all = true, objects = true }

    function B.read_aura(name, a)
      if a == nil then return nil end
      if type(a) ~= "table" or type(a.radius) ~= "number" or a.radius <= 0 then
        warn(name .. ": aura needs a radius more than 0; left out")
        return nil
      end
      local who = a.targets or "allies"
      if not B.TARGETS[who] then
        warn(name .. ": aura targets " .. tostring(who) .. " is not allies, enemies, squad, all or objects; allies")
        who = "allies"
      end
      local scale = tonumber(a.scale)
      if scale ~= nil and scale < 0 then warn(name .. ": aura scale is 0 or more; left out") scale = nil end
      local most = tonumber(a.max)
      if most ~= nil and most < 1 then warn(name .. ": aura max is 1 or more; left out") most = nil end
      return { radius = a.radius, targets = who, self = a.self ~= false, scale = scale,
        max = most and math.floor(most) or (scale and 5 or 1) }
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
        vehicles = set(h.vehicles), side = h.side, objects = set(h.objects), groups = set(h.groups),
        trees = h.trees == true or set(h.trees) }
      if not out.trees then out.trees = nil end
      if not (out.classes or out.units or out.ranks or out.vehicles or out.side or out.objects
        or out.groups or out.trees) then
        warn(name .. ": held_by names no one; left out")
        return nil
      end
      return out
    end

    function B.get(name)
      return B.defs[name] or (B.GAME[name] and { id = name, label = name, game = true }) or nil
    end

    -- The buff table the game keeps on the soldier: every field at 0, then the buff's.
    local function make(d, time, times)
      local t = time or d.time
      local buff = {
        buffType = d.label, buffTimer = (t == "lasting") and LASTING or t, qmBuff = d.id,
        pinResist = 0, holdFastBonus = 0, damageResist = 0, penetration = 0, softSkinBonus = 0,
        burstBonus = 0, coneBonus = 0, detectBonus = 0, damageBonus = 0, incineration = 0,
        bulkBonus = 0, healBonus = 0, hawkEye = 0, headShot = 0, flamer = 0, observing = 0,
        stealth = 0, reactionBonus = 0, skillBonus = 0, moveBonus = 0, extinguishBonus = 0,
        defenseBonus = 0,
      }
      times = times or 1
      for k, v in pairs(d.stats) do
        buff[B.STATS[k] or B.NUMBERS[k]] = B.FLAGS[k] and v or v * times
      end
      buff.qmTimes = times
      buff.qmHoldFast = d.hold_fast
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
          -- One an aura put on him is his own from now on.
          b.qmHeld = nil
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

    -- Held buffs: a class's (B.classes: a side's own, else any), and a weapon's (its QM.Weapons
    -- behaviour's buff).
    function B.class(class, name, side)
      if side == nil then
        B.classes[class] = name and { any = name } or nil
      else
        local c = B.classes[class] or {}
        c[side] = name or false
        B.classes[class] = c
      end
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
      -- side alone: every soldier of it; vehicles or objects alone: none.
      return any or (h.side ~= nil and h.vehicles == nil and h.objects == nil and h.trees == nil
        and h.groups == nil)
    end

    -- The buffs a soldier holds, by their ids.
    local function wanted(dude)
      local out = {}
      local c = dude.spec and B.classes[dude.spec]
      local cb = c and c[dude.faction]
      if c and cb == nil then cb = c.any end
      if cb then out[cb] = true end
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
    -- A buff he was given (QM.Buffs.give, a skill, an item), not one he holds or an aura put on him.
    local function given(dude, id)
      for _, b in ipairs(type(dude.buff) == "table" and dude.buff or NONE) do
        if b.qmBuff == id and not b.qmHeld then return true end
      end
      return false
    end

    local function spread(troops, wants)
      local vehicles = _G.player and _G.player.deployedVehicles
      for id, d in pairs(B.auras) do
        -- An aura reaching objects reaches no soldier (hold_objects gives it).
        if id == d.id and d.aura.targets ~= "objects" then
          local srcs = {}
          for i, dude in ipairs(troops) do
            local w = wants[i]
            if w and (w[id] or given(dude, id)) and alive(dude) then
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
              if w and not w[id] and alive(s) and not given(s, id) then
                local k = math.floor((s.x or 0) / r)
                local strip = strips[k]
                if not strip then strip = {} strips[k] = strip end
                strip[#strip + 1] = i
              end
            end
            local counting = d.aura.scale ~= nil
            for _, src in ipairs(srcs) do
              local k = math.floor((src.x or 0) / r)
              for j = k - 1, k + 1 do
                for _, i in ipairs(strips[j] or NONE) do
                  local w, s = wants[i], troops[i]
                  if s ~= src and reaches(src, s, r, who) then
                    if counting then
                      w[id] = (type(w[id]) == "number" and w[id] or 0) + 1
                    elseif not w[id] then
                      w[id] = true
                    end
                  end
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
          local v = want[b.qmBuff]
          if v ~= nil and v ~= "have" and B.times(b.qmBuff, v) == (b.qmTimes or 1) then
            want[b.qmBuff] = "have"
          else
            table.remove(dude.buff, i)
          end
        end
      end
      for name, v in pairs(want) do
        if v ~= "have" and v then
          local d = held_def(name)
          if d and (d.stack or not given(dude, d.id)) then
            local b = make(d, "lasting", B.times(name, v))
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

    -- An aura's multiple for n holders in reach: 1, and scale more for each further one, up to
    -- max holders. true (one holder, or a held buff) is 1.
    function B.times(name, n)
      if n == true or n == nil then return 1 end
      local d = held_def(name)
      local a = d and d.aura
      if not (a and a.scale) then return 1 end
      local k = math.min(n, a.max or 5)
      return 1 + a.scale * (k - 1)
    end

    -- Objects that hold buffs ------------------------------------------------------------------
    -- The lists objects stand in, and what each one is called for held_by.objects: its
    -- catalogue name (QM.Map's), its own id (a map group member's "<mod>:<id>"), its game name.
    B.OBJECT_LISTS = { "placeables", "deco", "buildings", "rocks", "forest" }
    local function object_names(e, list)
      local out = {}
      if e.qmObject then out[#out + 1] = e.qmObject end
      if e.qmId then out[#out + 1] = e.qmId end
      if type(e.name) == "string" then out[#out + 1] = e.name end
      local Map = _G.QM and _G.QM.Map
      if list ~= "forest" and Map and Map.object_of then
        local ok, n = pcall(Map.object_of, e)
        if ok and n then out[#out + 1] = n end
      end
      return out
    end
    local function object_holds(h, e, list)
      -- An object of no side takes the buff's; one placed for a side holds only that side's.
      if h.side and e.qmSide and e.qmSide ~= h.side then return false end
      if list == "forest" then
        if h.trees == true or (type(h.trees) == "table" and h.trees[tonumber(e.type) or -1]) then return true end
      end
      if h.groups and ((e.qmMapGroup and h.groups[e.qmMapGroup]) or (e.qmMapMember and h.groups[e.qmMapMember])) then return true end
      if h.objects then
        for _, n in ipairs(object_names(e, list)) do
          if h.objects[n] then return true end
        end
      end
      return false
    end

    -- What the lists look like now: their lengths, and a count QM.Map bumps on place and remove.
    local function signature(p)
      local s = tostring(B.objects_version or 0)
      for _, l in ipairs(B.OBJECT_LISTS) do s = s .. ":" .. (type(p[l]) == "table" and #p[l] or 0) end
      return s
    end
    function B.objects_changed() B.objects_version = (B.objects_version or 0) + 1 end

    -- A map group's buffs (its buffs key): held by every object the group put down.
    function B.held_by_group(name, group)
      local d = B.defs[name]
      if not d then
        if not B.warned[name] then warn("a map group names the buff " .. tostring(name) .. ", which there is not") B.warned[name] = true end
        return false
      end
      -- Kept with the map in the save: only building the map calls this, not loading it.
      local p = rawget(_G, "player")
      if type(p) == "table" then
        local list = type(p.qmGroupBuffs) == "table" and p.qmGroupBuffs or {}
        p.qmGroupBuffs = list
        local kept = false
        for _, e in ipairs(list) do if e.buff == name and e.group == group then kept = true break end end
        if not kept then list[#list + 1] = { buff = name, group = group } end
      end
      d.held_by = d.held_by or {}
      d.held_by.groups = d.held_by.groups or {}
      if not d.held_by.groups[group] then
        d.held_by.groups[group] = true
        B.held[d.id] = d
        B.object_held[d.id] = d
        if d.objects then B.objects_used = true end
        B.objects_dirty = true
        B.wrap()
      end
      return true
    end

    -- After a load: the buffs the map's groups gave.
    local function groups_again()
      local p = rawget(_G, "player")
      for _, e in ipairs(type(p) == "table" and type(p.qmGroupBuffs) == "table" and p.qmGroupBuffs or {}) do
        if B.defs[e.buff] then B.held_by_group(e.buff, e.group) end
      end
    end

    -- Per buff an object holds: its holders, in cells of the aura's radius. Rebuilt when the
    -- map's lists change, not each second.
    -- An object placed with an aura of its own (QM.Map.place: qmAura, with its radius, targets and
    -- side) is a holder too, one group per buff, radius and targets.
    local function put_holder(g, src)
      g.list[#g.list + 1] = src
      local k = math.floor(src.x / g.cell) * 65537 + math.floor(src.y / g.cell)
      local c = g.cells[k]
      if not c then c = {} g.cells[k] = c end
      c[#c + 1] = src
    end
    function B.placed_auras_used()
      if B.placed_auras then return end
      B.placed_auras, B.objects_dirty = true, true
      B.wrap()
    end
    function B.object_holders()
      local p = rawget(_G, "player")
      if type(p) ~= "table" or not (next(B.object_held) or B.placed_auras) then return {} end
      local sig = signature(p)
      if B.held_cache and not B.objects_dirty and B.held_sig == sig then return B.held_cache end
      local out = {}
      for name, d in pairs(B.object_held) do
        if name == d.id then
          local r = d.aura and d.aura.radius or 64
          local cell = math.max(64, r)
          local g = { def = d, cell = cell, cells = {}, list = {} }
          for _, l in ipairs(B.OBJECT_LISTS) do
            for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
              if type(e) == "table" and tonumber(e.x) and tonumber(e.y) and object_holds(d.held_by, e, l) then
                put_holder(g, { x = e.x, y = e.y, faction = e.qmSide or d.held_by.side or "allied", entry = e })
              end
            end
          end
          out[name] = g
        end
      end
      for _, l in ipairs(B.placed_auras and B.OBJECT_LISTS or {}) do
        for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
          local a = type(e) == "table" and e.qmAura
          if type(a) == "table" and tonumber(e.x) and tonumber(e.y) then
            local r, who = tonumber(a.radius) or 150, a.targets or "allies"
            local k = a.buff .. "|" .. r .. "|" .. who
            if not out[k] then out[k] = { name = a.buff, def = { aura = { radius = r, targets = who } }, cell = math.max(64, r), cells = {}, list = {} } end
            put_holder(out[k], { x = e.x, y = e.y, faction = a.side or "allied", entry = e })
          end
        end
      end
      B.held_cache, B.held_sig, B.objects_dirty = out, sig, false
      return out
    end

    -- The holders of g within reach of spot s, counted (who: the aura's targets).
    local function count_near(g, s, r, who)
      local cx, cy = math.floor((s.x or 0) / g.cell), math.floor((s.y or 0) / g.cell)
      local n = 0
      for i = cx - 1, cx + 1 do
        for j = cy - 1, cy + 1 do
          for _, src in ipairs(g.cells[i * 65537 + j] or NONE) do
            if reaches(src, s, r, who) then n = n + 1 end
          end
        end
      end
      return n
    end
    B.count_near = count_near

    -- Soldiers reached by objects' auras: the count of holders in reach (for scale).
    local function spread_objects(troops, wants)
      for name, g in pairs(B.object_holders()) do
        if g.name then name = (held_def(g.name) or NONE).id end
        local a = name and g.def.aura
        if a and a.targets ~= "objects" and #g.list > 0 then
          for i, s in ipairs(troops) do
            local w = wants[i]
            if w and alive(s) then
              local n = count_near(g, s, a.radius, a.targets)
              if n > 0 then
                local had = w[name]
                w[name] = (type(had) == "number" and math.max(had, n)) or (had == true and math.max(1, n)) or n
              end
            end
          end
        end
      end
    end

    -- Object numbers: each object's from the buffs it holds and the auras reaching objects,
    -- added up, then put on the object (and what was put before taken off).
    local function cover_of(p, e)
      local out = {}
      for _, gt in ipairs(type(p.groundType) == "table" and p.groundType or {}) do
        if type(gt) == "table" and (tonumber(gt.qmCoverBase) or tonumber(gt.cover) or 0) > 0
          and ((e.cheeseID ~= nil and gt.cheeseID == e.cheeseID) or (e.qmGroup ~= nil and gt.qmGroup == e.qmGroup)) then
          out[#out + 1] = gt
        end
      end
      return out
    end
    local function put_numbers(p, e, nums)
      local had = e.qmObjNums or {}
      -- cover: each of its ground entries from the cover it had before, clamped to 0..100.
      local add = nums.cover or 0
      if add ~= (had.cover or 0) then
        for _, gt in ipairs(cover_of(p, e)) do
          if gt.qmCoverBase == nil then gt.qmCoverBase = tonumber(gt.cover) or 0 end
          gt.cover = math.max(0, math.min(100, gt.qmCoverBase + add))
          gt.qmCoverAdd = add
        end
      end
      -- sight: a blocker of its own in player.losBlockers (hold_objects took the last pass's out),
      -- kept out of the smoke's removal.
      local r = nums.sight or 0
      if r > 0 then
        e.qmSightBlocker = { x = e.x, y = e.y, radius = r, type = "qmObject" }
        p.losBlockers = p.losBlockers or {}
        table.insert(p.losBlockers, e.qmSightBlocker)
        B.guard_smoke()
      else
        e.qmSightBlocker = nil
      end
      e.qmBlastResist = (nums.blast_resist or 0) > 0 and nums.blast_resist or nil
      e.qmBurns = (nums.burns or 0) > 0 and nums.burns or nil
      e.qmObjNums = next(nums) and nums or nil
      if e.qmBlastResist then B.guard_blasts() end
    end
    B.put_numbers = put_numbers

    function B.hold_objects(troops)
      local p = rawget(_G, "player")
      if type(p) ~= "table" or not B.objects_used then return end
      local want = {}   -- entry -> numbers
      local function add(e, d, times)
        local n = want[e]
        if not n then n = {} want[e] = n end
        for k, v in pairs(d.objects) do n[k] = (n[k] or 0) + v * (times or 1) end
      end
      for name, g in pairs(B.object_holders()) do
        if g.def.objects then
          for _, src in ipairs(g.list) do add(src.entry, g.def) end
        end
      end
      -- Auras that reach objects, from soldiers and vehicles that hold them.
      for name, d in pairs(B.reach_objects) do
        if name == d.id and d.objects then
          local srcs = {}
          for _, s in ipairs(troops or {}) do
            if type(s) == "table" and alive(s) and B.has(s, name) then srcs[#srcs + 1] = s end
          end
          local h = d.held_by
          if h and h.vehicles then
            for _, v in ipairs(type(p.deployedVehicles) == "table" and p.deployedVehicles or {}) do
              if type(v) == "table" and (v.dead or 0) == 0 and h.vehicles[v.tag]
                and (h.side == nil or h.side == v.faction) then srcs[#srcs + 1] = v end
            end
          end
          local r2 = d.aura.radius * d.aura.radius
          for _, src in ipairs(srcs) do
            for _, l in ipairs(B.OBJECT_LISTS) do
              for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
                if type(e) == "table" and tonumber(e.x) then
                  local dx, dy = e.x - (src.x or 0), e.y - (src.y or 0)
                  if dx * dx + dy * dy <= r2 then add(e, d) end
                end
              end
            end
          end
        end
      end
      -- The objects' sight blockers, taken out to be put back for those still wanted: one copy
      -- each, whatever a save or the game did to the list.
      local list = p.losBlockers
      if type(list) == "table" then
        for i = #list, 1, -1 do
          if type(list[i]) == "table" and list[i].type == "qmObject" then table.remove(list, i) end
        end
      end
      -- After a load, the objects that had numbers are found on the map.
      if B.with_numbers == nil then
        B.with_numbers = {}
        for _, l in ipairs(B.OBJECT_LISTS) do
          for _, e in ipairs(type(p[l]) == "table" and p[l] or {}) do
            if type(e) == "table" and e.qmObjNums then table.insert(B.with_numbers, e) end
          end
        end
      end
      -- Off what no longer holds any, on what does.
      for _, e in ipairs(B.with_numbers) do
        if not want[e] then put_numbers(p, e, {}) end
      end
      local now = {}
      for e, nums in pairs(want) do
        put_numbers(p, e, nums)
        now[#now + 1] = e
      end
      B.with_numbers = now
      B.catch_fire(p)
    end

    -- The game ends a smoke grenade's cloud by removing the sight blocker nearest its spot
    -- (removeSmokeLos): an object's own blocker is kept out of that search.
    function B.guard_smoke()
      local game = rawget(_G, "removeSmokeLos")
      if B.smoke_guarded or type(game) ~= "function" then return end
      B.smoke_guarded = true
      _G.removeSmokeLos = function(...)
        local list = type(player) == "table" and player.losBlockers
        if type(list) ~= "table" then return game(...) end
        local kept = {}
        for i = #list, 1, -1 do
          if type(list[i]) == "table" and list[i].type == "qmObject" then kept[#kept + 1] = table.remove(list, i) end
        end
        local r = { pcall(game, ...) }
        for i = #kept, 1, -1 do list[#list + 1] = kept[i] end
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end
    end

    -- blast_resist: before the game's blast (destruction), each object it would take that
    -- passes its roll is taken out of its list, and put back after.
    function B.guard_blasts()
      if B.blasts_guarded or type(rawget(_G, "destruction")) ~= "function" then return end
      B.blasts_guarded = true
      wrap_game("destruction", function(orig) return function(x, y, radius, ...)
        local p = rawget(_G, "player")
        local kept = {}
        if type(p) == "table" and tonumber(x) and tonumber(y) and tonumber(radius) then
          -- 100 more: the game takes some standing objects when a point 100 to a side is in reach.
          local r2 = (radius + 100) * (radius + 100)
          for _, l in ipairs(B.OBJECT_LISTS) do
            local list = p[l]
            if type(list) == "table" then
              for i = #list, 1, -1 do
                local e = list[i]
                if type(e) == "table" and e.qmBlastResist and tonumber(e.x) then
                  local dx, dy = e.x - x, e.y - y
                  if dx * dx + dy * dy <= r2 and math.random(100) <= e.qmBlastResist then
                    kept[#kept + 1] = { l, table.remove(list, i) }
                  end
                end
              end
            end
          end
        end
        local r = { pcall(orig, x, y, radius, ...) }
        for i = #kept, 1, -1 do
          local list = p[kept[i][1]]
          list[#list + 1] = kept[i][2]
        end
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end end)
    end

    -- burns: each second, a fire near an object (within the game's reach for one, size * 75)
    -- gives it that chance in 100 to catch: a fire of the game's on it, as big as the object
    -- (its width / 25, 3 to 20), none again while it burns, at most MAX_BURNING at once. When
    -- its fire is out, it has burnt down: destroyed as a blast leaves it (map groups' helper).
    B.MAX_BURNING = 20
    local function burnt_down(p, e)
      local Gr = _G.QM.Maps and _G.QM.Maps.Groups
      if not (Gr and Gr.destroy_one) then return end
      for _, l in ipairs({ "placeables", "deco", "buildings", "forest" }) do
        for _, o in ipairs(type(p[l]) == "table" and p[l] or {}) do
          if o == e then pcall(Gr.destroy_one, p, e, l) return end
        end
      end
    end
    local function catch_fire(p)
      local make = rawget(_G, "createFire")
      if type(make) ~= "function" or type(p.fire) ~= "table" then return end
      local burning_now = 0
      for _, e in ipairs(B.with_numbers or {}) do
        if e.qmFire then
          local burning = false
          -- Its fire, or one where it was (a loaded save holds a copy of it).
          for _, f in ipairs(p.fire) do
            if f == e.qmFire or (f.x == e.qmFire.x and f.y == e.qmFire.y) then burning = true break end
          end
          if burning then burning_now = burning_now + 1
          else
            e.qmFire = nil
            e.qmBurnt = true
            burnt_down(p, e)
          end
        end
      end
      if #p.fire == 0 then return end
      for _, e in ipairs(B.with_numbers or {}) do
        if e.qmBurns and not e.qmFire and not e.qmBurnt and burning_now < B.MAX_BURNING then
          for _, f in ipairs(p.fire) do
            local r = (tonumber(f.size) or 0) * 75
            local dx, dy = (f.x or 0) - e.x, (f.y or 0) - e.y
            if dx * dx + dy * dy < r * r and math.random(100) <= e.qmBurns then
              local w = e.qmBox and (e.qmBox[3] - e.qmBox[1]) or 100
              pcall(make, e.x, e.y, math.max(3, math.min(20, w / 25)))
              e.qmFire = p.fire[#p.fire]
              burning_now = burning_now + 1
              break
            end
          end
        end
      end
    end
    B.catch_fire = catch_fire

    -- damage_per_second: taken each second from those who have it, as a fragment's damage is
    -- (death at 10 health or less).
    local function burn_dps(troops)
      if not B.used.damage_per_second then return end
      for _, dude in ipairs(troops) do
        if type(dude) == "table" and alive(dude) then
          local n = B.total(dude, "damage_per_second")
          local D = _G.QM.Damage
          if n > 0 and D and D.deal then
            local first
            for _, b in ipairs(type(dude.buff) == "table" and dude.buff or {}) do
              if type(b) == "table" and (tonumber(b.qmDps) or 0) > 0 then first = b.qmBuff break end
            end
            D.deal(dude, n, { kind = "aura", buff = first })
          elseif n > 0 then
            dude.health = dude.health - n
            if dude.health <= 10 and (dude.called or 0) == 0 and dude.dead ~= 1 then
              local loot, death = rawget(_G, "dropLoot"), rawget(_G, "death")
              if type(loot) == "function" then pcall(loot, dude) end
              if type(death) == "function" then pcall(death, dude) end
            end
          end
        end
      end
    end

    -- morale_per_second: morale given or taken each second. What is taken goes as the game takes
    -- morale (moraleHit: a Ranger at the front keeps his, morale_resist holds); what is given
    -- goes up to his most. An enemy soldier has momentum in its place, as in moraleHit.
    local function steady_morale(troops)
      if not B.used.morale_per_second then return end
      local hit = rawget(_G, "moraleHit")
      for _, dude in ipairs(troops) do
        if type(dude) == "table" and alive(dude) then
          local n = B.total(dude, "morale_per_second")
          local key = dude.faction == "axis" and "momentum" or "morale"
          if n > 0 and type(dude[key]) == "number" then
            local most = tonumber(dude.maxMorale) or 100
            if dude[key] < most then dude[key] = math.min(most, dude[key] + n) end
          elseif n < 0 then
            if key == "momentum" then
              if type(dude.momentum) == "number" then dude.momentum = dude.momentum + n end
            elseif type(hit) == "function" then
              pcall(hit, dude, -n)
            end
          end
        end
      end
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
      if next(B.object_held) or B.placed_auras then spread_objects(troops, wants) end
      for i, dude in ipairs(troops) do
        if wants[i] then B.hold(dude, wants[i]) end
      end
      B.hold_objects(troops)
      burn_dps(troops)
      steady_morale(troops)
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
      if B.holds_fast and not B.wrapped_tag and type(rawget(_G, "hasBuffByTag")) == "function" then
        B.wrapped_tag = true
        wrap_game("hasBuffByTag", function(game) return function(tag, dude, ...)
          if tag == "hold fast" then
            for _, b in ipairs(dude.buff) do if b.qmHoldFast then return true end end
          end
          return game(tag, dude, ...)
        end end)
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
      _G.QM.Events.on("game_loaded", groups_again, "qm:buffs")
      _G.QM.Events.on("battle_start", function()
        groups_again()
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

    if _G.QM.Events and type(_G.QM.Events.on) == "function" then
      _G.QM.Events.on("world_moved", function() B.objects_changed() end, "qm:buffs")
    end

    -- From a mod's [buffs] in qm.toml: each named <mod id>:<name>, and its plain name too
    -- when no other buff has it.
    function B.load(mod_id, t)
      for name, fields in pairs(t or {}) do
        local id = tostring(mod_id) .. ":" .. tostring(name)
        local d = B.define(id, fields)
        if d and fields.name == nil then d.label = tostring(name) end
        if d and (not B.defs[name] or B.defs[name].id == id) then B.defs[name] = d end
      end
    end
  end
end
