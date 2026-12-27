-- QuarterMaster: weapon behaviour (QM.Weapons)
-- The game decides parts of a weapon's behaviour by its class ("atRifle", "smg", "lmg") or by
-- one weapon's tag (the Boys rifle, the PzB 39, the Sten Mk VI, the shotgun, the IR StG 44).
-- Short hooks in its code (weapons.rs; added when a mod lists "weapon_kinds" in qm_features, or
-- a faction sets weapon behaviour) ask the __qm_wk_* functions below instead. Behaviour is kept
-- per weapon tag and read at each check, so a weapon whose tag has none gets the game's answer,
-- and a weapon table that changes guns, or comes from a save, is always read as its tag.
--   QM.Weapons.kind(name, props)  a named set of behaviour; props.like starts from a game weapon
--   QM.Weapons.set(tag, props)    the behaviour of a weapon tag; props.kind and props.like work too.
--                                 A kind or tag another mod set is replaced, with a warning
--   QM.Weapons.get(tag)           a copy of a tag's behaviour, or nil
--   QM.Weapons.clear(tag)         back to the game's
--   QM.Weapons.game(tag)          a game weapon's own behaviour, every key set
--   QM.Weapons.rounds(weapon)     the ordnance rounds a weapon table has left (fires_ammo), or nil
--   QM.Weapons.volley({ who, x, y, radius, weapons, stagger, side })   fires one now
--   QM.Weapons.define(tag, keys)  a weapon of the mod's own ([[weapons]]), or a game one changed
do
  _G.QM = _G.QM or {}
  if not _G.QM.Weapons then
    local W = { kinds = {}, byTag = {}, warned = {} }
    _G.QM.Weapons = W

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Weapons", tostring(msg)) else print("[QM][Weapons] " .. tostring(msg)) end
    end

    local function set_of(list)
      local t = {}
      for _, v in ipairs(list) do t[v] = true end
      return t
    end
    W.AT = set_of({ "boysRifle", "pz39" })
    W.SMG = set_of({ "tommy", "stenMKVI", "sten", "m3", "m38", "mp40", "mp41", "ppsh41" })
    W.LMG = set_of({ "bren", "chauchat", "zb26", "m1919", "vicker", "mg42", "mg15", "mg34", "bar", "johnson" })

    -- Every key, with what it takes: a list of words, "boolean", "number" or "string".
    W.KEYS = {
      ammo = set_of({ "magazine", "charges" }),
      when_empty = set_of({ "reload", "switch_back" }),
      casing = "look", tracer = "look", beam = "look",
      counts_as = set_of({ "smg", "lmg", "rifle" }),
      pellets = "boolean", miss_morale = "boolean", breaks_trees = "boolean", heavy_hits = "boolean",
      gibs = "boolean", armor_hit = "boolean", close_range = "boolean", suppressed = "boolean",
      night_sight = "boolean",
      reveal_chance = "number", vehicle_burst = "string", fires = "string", fires_chance = "number",
      fires_ammo = "number", prone = "boolean", melee_damage = "dice", melee_skill = "number",
      melee_defense = "number", vehicle_damage = "dice table", buff = "buff", cost = "cost",
      ranged = "boolean", charge = "boolean", reload_time = "number", muzzle_smoke = "number",
      volley_stagger = "number", noise = "number", pose = "pose",
      obstruction = "number",
    }

    -- pose: how a soldier with the weapon is drawn. name: his unit's frames of that pose
    -- (<name>_attack1 ...) in place of its own where it has them; and by the game's state, how the
    -- weapon is held: view (top, side: its two images; none), angle (degrees from straight
    -- ahead), forward and side (pixels ahead of him and to his right), scale. A state left out is
    -- the game's. QM.Art draws them.
    W.VIEWS = set_of({ "top", "side", "none" })
    local function pose_of(v, where)
      if type(v) ~= "table" then warn(where .. ": pose is a table; left out") return nil end
      local out = {}
      for k, s in pairs(v) do
        if k == "name" then
          if type(s) == "string" and s:match("^%w+$") then out.name = s
          else warn(where .. ": pose.name is one word of letters and digits; left out") end
        elseif type(k) == "string" and type(s) == "table" then
          if s.view ~= nil and not W.VIEWS[s.view] then
            warn(where .. ": pose." .. k .. ".view is top, side or none; the game's")
          end
          out[k] = { view = W.VIEWS[s.view] and s.view or nil, angle = tonumber(s.angle) or 0,
            forward = tonumber(s.forward) or 0, side = tonumber(s.side) or 0, scale = tonumber(s.scale) or 1 }
        else
          warn(where .. ": pose." .. tostring(k) .. " is a table for one of the game's states; left out")
        end
      end
      if next(out) == nil then return nil end
      if _G.QM.Art then _G.QM.Art.weapon_poses = true end
      return out
    end

    -- A number, or { min, max }.
    local function is_dice(v)
      if type(v) == "number" then return true end
      return type(v) == "table" and type(v[1]) == "number" and type(v[2]) == "number" and v[1] <= v[2]
    end

    -- A whole number between min and max, or the number.
    local function roll(v)
      if type(v) == "number" then return v end
      local lo, hi = math.floor(v[1]), math.floor(v[2])
      return lo + randNbr(hi - lo + 1) - 1
    end
    W.roll = roll

    -- A game weapon's own behaviour, every key set but fires (what like copies).
    function W.game(tag)
      local at, smg, shotgun = W.AT[tag] == true, W.SMG[tag] == true, tag == "shotgun"
      local casing = "shell"
      if shotgun then casing = "shotgun_shell" elseif at then casing = "big_shell" elseif smg then casing = "small_shell" end
      local burst = "none"
      if tag == "boysRifle" then burst = "flakExplosion" elseif tag == "pz39" then burst = "pzExplosion" end
      local role = "rifle"
      if smg then role = "smg" elseif W.LMG[tag] then role = "lmg" end
      return {
        ammo = at and "charges" or "magazine", when_empty = at and "switch_back" or "reload",
        casing = casing, pellets = shotgun, tracer = at and "heavy" or "normal",
        miss_morale = at, breaks_trees = at, heavy_hits = tag == "boysRifle", vehicle_burst = burst,
        gibs = at, armor_hit = at, close_range = shotgun, suppressed = tag == "stenMKVI",
        reveal_chance = tag == "stenMKVI" and 5 or nil, counts_as = role, night_sight = tag == "irstg44",
      }
    end

    -- The keys of props that are behaviour, checked; a wrong one is reported and left out.
    local function clean(props, where)
      local out = {}
      for k, v in pairs(props) do
        local want = W.KEYS[k]
        if k == "kind" or k == "like" then
          -- handled by the caller
        elseif want == nil then
          warn(where .. ": " .. tostring(k) .. " is not a weapon behaviour key; left out")
        elseif type(want) == "table" then
          if want[v] then out[k] = v else warn(where .. ": " .. k .. " = " .. tostring(v) .. " is not one of its values; left out") end
        elseif want == "dice" then
          if is_dice(v) then out[k] = v else warn(where .. ": " .. k .. " takes a number or { min, max }; left out") end
        elseif want == "buff" then
          -- A held buff: a QM.Buffs name, or a table defined as one.
          if type(v) == "string" then
            out[k] = v
          elseif type(v) == "table" and _G.QM.Buffs then
            local d = _G.QM.Buffs.define("held:" .. where, v)
            if d then out[k] = d.id end
          else
            warn(where .. ": buff is a buff's name or a table of one; left out")
          end
        elseif want == "cost" then
          -- Paid for each shot from the soldier's resources (QM.Resources).
          local t, bad = {}, type(v) ~= "table"
          for r, n in pairs(type(v) == "table" and v or {}) do
            if type(r) == "string" and type(n) == "number" and n > 0 then t[r] = n else bad = true end
          end
          if bad then warn(where .. ": cost is { <resource> = amount }, each more than 0; wrong entries left out") end
          if next(t) ~= nil then
            out[k] = t
            local R = _G.QM.Resources
            if R and R.install then R.install() end
          end
        elseif want == "look" then
          -- beam, tracer, casing: a game one by name, or a look of the mod's own (looks_runtime.lua).
          local L = _G.QM.Looks
          if L then
            if k == "beam" then out[k] = L.beam(v, where .. ": beam")
            else out[k] = L.look(v, where .. ": " .. k, k == "tracer" and L.TRACERS or L.CASINGS) end
            if k ~= "casing" and out[k] ~= nil then L.use() end
          end
        elseif want == "pose" then
          out[k] = pose_of(v, where)
        elseif want == "dice table" then
          local t, bad = {}, false
          if type(v) == "table" then
            for key, d in pairs(v) do
              if type(key) == "string" and is_dice(d) then t[key] = d else bad = true end
            end
          else
            bad = true
          end
          if bad then warn(where .. ": " .. k .. " takes { armor_1 = { min, max }, <vehicle tag> = ... }; wrong entries left out") end
          if next(t) ~= nil then out[k] = t end
        elseif type(v) ~= want then
          warn(where .. ": " .. k .. " takes a " .. want .. "; left out")
        elseif k == "obstruction" and v < 0 then
          warn(where .. ": obstruction is 0 or more; left out")
        else
          out[k] = v
          if k == "obstruction" then W.watch_obstruction() end
        end
      end
      -- ammo alone brings its own when_empty: a magazine reloads, charges switch back.
      if out.ammo and out.when_empty == nil then
        out.when_empty = out.ammo == "charges" and "switch_back" or "reload"
      end
      return out
    end

    local function copy(t)
      local c = {}
      for k, v in pairs(t or {}) do c[k] = v end
      return c
    end

    local function build(props, where)
      local b = {}
      if props.kind ~= nil then
        local k = W.kinds[props.kind]
        if k then b = copy(k) else warn(where .. ": there is no kind " .. tostring(props.kind)) end
      end
      if props.like ~= nil then
        if type(props.like) == "string" then
          for k, v in pairs(W.game(props.like)) do b[k] = v end
        else
          warn(where .. ": like names a game weapon tag")
        end
      end
      for k, v in pairs(clean(props, where)) do b[k] = v end
      return b
    end

    -- Which mod set each kind and tag: a second mod setting the same one is warned about
    -- once, as only the last one's behaviour is kept. `owner`: the mod, when the caller knows
    -- it (a faction); else the mod whose code called.
    W.owners = { kind = {}, weapon = {} }
    local function claim(what, name, owner)
      local L = _G.QM.Log
      owner = owner or (L and L.mod_at and L.mod_at(L.where())) or nil
      if not owner then return end
      local before = W.owners[what][name]
      W.owners[what][name] = owner
      if before and before ~= owner and not W.warned[what .. ":" .. name] then
        W.warned[what .. ":" .. name] = true
        local text = what .. " " .. name .. ": " .. before .. " and " .. owner
          .. " both set it; only " .. owner .. "'s behaviour is kept"
        if L and L.warn then L.warn("Weapons", text, owner) else print("[QM][Weapons] " .. text) end
      end
    end

    function W.kind(name, props, owner)
      if type(name) ~= "string" then warn("kind: a kind needs a name") return nil end
      claim("kind", name, owner)
      W.kinds[name] = build(props or {}, "kind " .. name)
      return copy(W.kinds[name])
    end

    function W.set(tag, props, owner)
      if type(tag) ~= "string" then warn("set: a weapon tag is a string") return nil end
      local b = build(props or {}, "weapon " .. tag)
      claim("weapon", tag, owner)
      if next(b) == nil then W.byTag[tag] = nil else W.byTag[tag] = b end
      return copy(b)
    end

    function W.get(tag)
      local b = W.byTag[tag]
      return b and copy(b) or nil
    end

    function W.clear(tag)
      W.byTag[tag] = nil
      W.owners.weapon[tag] = nil
    end

    function W.of(w)
      return type(w) == "table" and W.byTag[w.tag] or nil
    end
    local of = W.of

    -- Ammo: where shots come from (the soldier's atRifleShot for charges), and empty.
    function _G.__qm_wk_charges(w)
      local b = of(w)
      local a = b and b.ammo
      if a == nil then return w.class == "atRifle" end
      return a == "charges"
    end

    function _G.__qm_wk_can_fire(d)
      local b = of(d.weapon)
      if b and b.ranged == false then
        -- Aiming at a vehicle already (a save from before, or a gun just swapped): he lets it go.
        if d.vehicleTarget == 1 then __qm_wk_leaves_vehicle(d) end
        return false
      end
      if __qm_wk_charges(d.weapon) then return d.atRifleShot > 0 end
      return d.weapon.ammo > 0
    end

    -- A hand-to-hand weapon (ranged = false): where the game would aim and fire at an enemy
    -- (combatDecision, after its grenades and launchers), the soldier doesn't; with charge he
    -- runs at him, as the game's zombies do. The game's hand-to-hand takes over within reach.
    function _G.__qm_wk_melee_only(d, target)
      local b = type(d) == "table" and of(d.weapon)
      if not (b and b.ranged == false) then return false end
      -- The game stops an Axis soldier for 3 seconds as he takes aim (infantryVsInfantry);
      -- one who never fires keeps going.
      d.temporaryStop = 0
      if b.charge and type(target) == "table" and tonumber(target.x) and tonumber(target.y) then
        d.targetx, d.targety = target.x, target.y
        d.aim = 0
      end
      return true
    end

    -- The same where the game would aim at a vehicle (infantryVsVehicle, after its grenades and
    -- launchers): he drops it as his target and goes on.
    function _G.__qm_wk_leaves_vehicle(d)
      local b = type(d) == "table" and of(d.weapon)
      if not (b and b.ranged == false) then return false end
      d.targetPointer, d.vehicleTarget, d.targetDistance = 0, 0, 99999
      d.aim, d.currentROF, d.temporaryStop = 0, 0, 0
      if d.state == "aim" or d.state == "proneAim" then d.state = "idle" end
      return true
    end

    -- A reload's steps (reload1 to reload10): the game's take 5.7 seconds for every gun;
    -- reload_time scales them.
    W.GAME_RELOAD = 5.7
    function _G.__qm_wk_reload(d)
      local b = type(d) == "table" and of(d.weapon)
      local t = b and tonumber(b.reload_time)
      if not t or t <= 0 then return 1 end
      return t / W.GAME_RELOAD
    end

    -- Muzzle smoke (muzzle_smoke = seconds): a small sight-blocker in front of the muzzle per
    -- shot, as the game's smoke grenades put down (player.losBlockers, type "qmMuzzle"). A
    -- shot near smoke already hanging there thickens it (its time starts again) instead of
    -- adding another, and there are never more than W.MAX_MUZZLE_SMOKE: the game walks every
    -- blocker for each line of sight it checks.
    W.MUZZLE_RADIUS, W.MAX_MUZZLE_SMOKE = 18, 48
    W.muzzle = {}
    local function now()
      local t = rawget(_G, "love") and love.timer
      if t and t.getTime then return t.getTime() end
      return os.clock()
    end
    local function drop_blocker(s)
      local list = type(player) == "table" and player.losBlockers
      if type(list) ~= "table" then return end
      for i = #list, 1, -1 do
        if list[i] == s.blocker then table.remove(list, i) return end
      end
    end
    function W.tick_smoke()
      local t = now()
      for i = #W.muzzle, 1, -1 do
        local s = W.muzzle[i]
        if t >= s.until_ then
          drop_blocker(s)
          table.remove(W.muzzle, i)
        end
      end
    end
    -- The game ends a smoke grenade's cloud by removing the sight-blocker nearest its spot
    -- (removeSmokeLos, from player.delayedAction by name): muzzle smoke is kept out of that
    -- search, so it never takes the grenade's place and leaves the grenade's cloud for good.
    local function guard_smoke_removal()
      local game = rawget(_G, "removeSmokeLos")
      if W.smokeGuarded or type(game) ~= "function" then return end
      W.smokeGuarded = true
      _G.removeSmokeLos = function(...)
        local list = type(player) == "table" and player.losBlockers
        if type(list) ~= "table" then return game(...) end
        local kept = {}
        for i = #list, 1, -1 do
          if type(list[i]) == "table" and list[i].type == "qmMuzzle" then kept[#kept + 1] = table.remove(list, i) end
        end
        local r = { pcall(game, ...) }
        for i = #kept, 1, -1 do list[#list + 1] = kept[i] end
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end
    end
    W.guard_smoke_removal = guard_smoke_removal

    function W.smoke(d, seconds)
      if type(player) ~= "table" or type(player.losBlockers) ~= "table" then return end
      guard_smoke_removal()
      -- The game turns a soldier to face rotation - 90 degrees from his target's bearing.
      local rot = (tonumber(d.rotation) or 0) + math.pi / 2
      local x, y = d.x + math.cos(rot) * 24, d.y + math.sin(rot) * 24
      local t = now()
      W.tick_smoke()
      for _, s in ipairs(W.muzzle) do
        local b = s.blocker
        if (b.x - x) ^ 2 + (b.y - y) ^ 2 < (W.MUZZLE_RADIUS * 1.5) ^ 2 then
          s.until_ = math.max(s.until_, t + seconds)
          return s
        end
      end
      if #W.muzzle >= W.MAX_MUZZLE_SMOKE then
        local old = table.remove(W.muzzle, 1)
        drop_blocker(old)
      end
      local b = { x = x, y = y, radius = W.MUZZLE_RADIUS, type = "qmMuzzle" }
      table.insert(player.losBlockers, b)
      local s = { blocker = b, until_ = t + seconds }
      W.muzzle[#W.muzzle + 1] = s
      if type(rawget(_G, "addParticle")) == "function" and type(player.particles) == "table" then
        local part = {}
        local ok = pcall(addParticle, part, "smoke" .. randNbr(3), x, y, math.rad(randNbr(360)))
        if ok and type(player.topParticles) == "table" then table.insert(player.topParticles, part) end
      end
      return s
    end

    -- A soldier fired a small arm (each of the game's shots at a soldier or a vehicle, the
    -- weapon's own ordnance included): the soldier_fired event (shooter, target, hit, x, y),
    -- hit nil where the game decides it later or the shot left as ordnance; then its smoke.
    function _G.__qm_wk_fired(d, target, hit)
      if type(d) ~= "table" then return end
      local b = of(d.weapon)
      -- With fires, a shot that left as the ordnance has no hit of its own yet, nor a beam.
      local launched = W.launched == d
      W.launched = nil
      if b and b.beam and hit ~= nil and not launched then __qm_wk_beam(d, target, hit) end
      if b and b.fires then hit = nil end
      local events = _G.QM.Events
      if events and events.emit then
        local x, y
        if type(target) == "table" then x, y = target.x, target.y end
        events.emit("soldier_fired", d, target, hit, x, y)
      end
      local s = b and tonumber(b.muzzle_smoke)
      if s and s > 0 then W.smoke(d, s) end
    end

    -- A shot with a beam (the game's own roll said whether it hit).
    function _G.__qm_wk_beam(d, target, hit)
      local b = of(d.weapon)
      if not (b and b.beam) or type(target) ~= "table" then return end
      local L = _G.QM.Looks
      local x, y = L.muzzle(d.x, d.y, target, 24)
      L.draw_shot(b.beam, x, y, target, hit)
    end

    W.pending = {}
    -- Whether d can see e (the game's los2); yes where the game has none (tests).
    local function sees(d, e)
      local los2 = rawget(_G, "los2")
      if type(los2) ~= "function" then return true end
      local ok, r = pcall(los2, d, e)
      return not ok or r ~= false
    end
    -- Whether a soldier is one `who` means: one, a list, a function(soldier), or
    -- { side, unit, class }. Nil: nothing that means anybody.
    local function picked_of(who)
      if type(who) == "function" then return who end
      if type(who) ~= "table" then return nil end
      if type(who.weapon) == "table" then who = { who } end
      if who[1] ~= nil or next(who) == nil then
        local set = {}
        for _, d in ipairs(who) do set[d] = true end
        return function(d) return set[d] == true end
      end
      return _G.QM.AI and _G.QM.AI.filter(who)
    end

    -- The nearest enemy d can see within four times his weapon's range, as the game's aim reaches.
    local function enemy_of(d, troops)
      local best, bd
      local reach = (tonumber(d.weapon.range) or 600) * 4
      for _, e in ipairs(troops) do
        if type(e) == "table" and e.faction ~= d.faction and e.state ~= "dead" and (tonumber(e.health) or 0) > 10 then
          local dist = math.sqrt((e.x - d.x) ^ 2 + (e.y - d.y) ^ 2)
          if dist < reach and (not bd or dist < bd) and sees(d, e) then best, bd = e, dist end
        end
      end
      return best
    end

    -- A volley: every soldier picked, able to fire and with an enemy in reach, fires at the nearest
    -- one, the shots spread over the longest volley_stagger among them. Picked: those of `who` and
    -- of the spot (x, y, radius) with any gun, or with one of `weapons`; with neither, the player's
    -- side (or `side`) with a volley weapon. at: the enemy to fire at, by those who see him. The game's own shot (weaponFiring) is fired for each,
    -- so it hits, misses and costs a round as any other. Returns how many fire.
    function W.volley(opts)
      opts = type(opts) == "table" and opts or {}
      if type(player) ~= "table" or type(player.deployedTroops) ~= "table" then return 0 end
      local troops = player.deployedTroops
      local only
      if type(opts.weapons) == "table" and #opts.weapons > 0 then
        only = {}
        for _, t in ipairs(opts.weapons) do only[t] = true end
      end
      local picks
      if opts.who ~= nil then
        picks = picked_of(opts.who)
        if not picks then warn("volley: who is a soldier, a list of them, a function or { side, unit, class }") return 0 end
      end
      local x, y, radius = tonumber(opts.x), tonumber(opts.y), tonumber(opts.radius)
      local near = x and y and radius
      if not near and (opts.x or opts.y or opts.radius) then warn("volley: a spot is x, y and radius") return 0 end
      local side = opts.side or not picks and "allied" or nil
      local shooters, stagger = {}, 0
      for _, d in ipairs(troops) do
        local w = type(d) == "table" and d.weapon or nil
        local b = w and of(w) or nil
        local picked = type(w) == "table" and (side == nil or d.faction == side) and d.state ~= "dead" and (tonumber(d.health) or 0) > 10
        if picked then
          if only then picked = only[w.tag] == true
          elseif not picks and not near then picked = b ~= nil and b.volley_stagger ~= nil end
        end
        if picked and near then picked = (d.x - x) ^ 2 + (d.y - y) ^ 2 <= radius * radius end
        if picked and picks then
          local ok, r = pcall(picks, d)
          if not ok then warn("volley: who failed: " .. tostring(r)) return 0 end
          picked = r
        end
        if picked and __qm_wk_can_fire(d) then
          local e
          if opts.at then e = sees(d, opts.at) and opts.at else e = enemy_of(d, troops) end
          if e then
            shooters[#shooters + 1] = { d = d, e = e }
            stagger = math.max(stagger, tonumber(b and b.volley_stagger) or tonumber(opts.stagger) or 0)
          end
        end
      end
      local t = now()
      for n, s in ipairs(shooters) do
        local at = #shooters > 1 and stagger * (n - 1) / (#shooters - 1) or 0
        W.pending[#W.pending + 1] = { d = s.d, e = s.e, at = t + at }
      end
      W.fire_pending()
      return #shooters
    end

    -- The volley's shots whose moment has come: each soldier turns to his enemy and the game
    -- fires his gun.
    function W.fire_pending()
      local t = now()
      for i = #W.pending, 1, -1 do
        local p = W.pending[i]
        if t >= p.at then
          table.remove(W.pending, i)
          local d, e = p.d, p.e
          local troops = type(player) == "table" and player.deployedTroops or {}
          local idz
          for j, x in ipairs(troops) do if x == d then idz = j break end end
          if idz and d.state ~= "dead" and e.state ~= "dead" and __qm_wk_can_fire(d) then
            d.targetPointer, d.vehicleTarget = e.id, 0
            d.rotation = (math.atan2 or math.atan)(d.y - e.y, d.x - e.x) + math.pi / 2
            d.aim = 1
            local fire = rawget(_G, "weaponFiring")
            if type(fire) == "function" then
              -- A gunner's shot goes at one of his own list, whatever he aims at: this one.
              local list = d.targetOpportunities
              if d.spec == "gunner" then d.targetOpportunities = { e.id } end
              -- An order to fire: one who holds his fire (QM.AI.fire) does.
              W.ordered = d
              local ok, err = pcall(fire, idz)
              d.targetOpportunities = list
              W.ordered = nil
              if not ok then warn("volley: " .. tostring(err)) end
            end
          end
        end
      end
    end

    -- Smoke clears and a volley's later shots go off once a frame, while there are any.
    function W.frame()
      if #W.muzzle > 0 then W.tick_smoke() end
      if #W.pending > 0 then W.fire_pending() end
    end
    local E = _G.QM.Events
    if E and type(E.tick) == "function" then
      local tick = E.tick
      E.tick = function(...)
        local r = { pcall(tick, ...) }
        pcall(W.frame)
        if not r[1] then error(r[2], 0) end
        return (table.unpack or unpack)(r, 2)
      end
      E.on("battle_end", function() W.muzzle, W.pending = {}, {} end, "qm:weapons")
      -- A saved battle keeps the smoke's sight-blockers, not when each clears: they go.
      E.on("game_loaded", function()
        W.muzzle, W.pending = {}, {}
        local list = type(player) == "table" and player.losBlockers
        for i = type(list) == "table" and #list or 0, 1, -1 do
          if type(list[i]) == "table" and list[i].type == "qmMuzzle" then table.remove(list, i) end
        end
        if type(player) == "table" and player.qmBattle then W.watch_battles() end
      end, "qm:weapons")
    end

    function _G.__qm_wk_empty(d)
      if __qm_wk_charges(d.weapon) then return d.atRifleShot <= 0 end
      return d.weapon.ammo <= 0
    end

    -- Switch back to the gun he had before, or reload? A magazine weapon set to switch back
    -- reloads when there is no gun to go back to.
    function _G.__qm_wk_switch_back(d)
      local w = d.weapon
      local b = of(w)
      local e = b and b.when_empty
      if e == nil then return w.class == "atRifle" end
      if e ~= "switch_back" then return false end
      if not __qm_wk_charges(w) and (d.primarySwap == nil or d.primarySwap == "") then return false end
      return true
    end

    -- The casing: true when it dropped it (and showed the shots left of charges) itself.
    function _G.__qm_wk_casing(d)
      local b = of(d.weapon)
      if not (b and b.casing) then return false end
      _G.QM.Looks.draw_casing(b.casing, d.x, d.y, d.rotation)
      if __qm_wk_charges(d.weapon) then floatyText(d, d.atRifleShot .. " shots left") end
      return true
    end

    local function flag(w, key, game)
      local b = of(w)
      if b and b[key] ~= nil then return b[key] end
      return game
    end

    function _G.__qm_wk_pellets(w) return flag(w, "pellets", w.tag == "shotgun") end
    function _G.__qm_wk_close_range(w) return flag(w, "close_range", w.tag == "shotgun") end
    function _G.__qm_wk_miss_morale(w) return flag(w, "miss_morale", w.class == "atRifle") end
    function _G.__qm_wk_breaks_trees(w) return flag(w, "breaks_trees", w.class == "atRifle") end
    function _G.__qm_wk_gibs(w) return flag(w, "gibs", w.class == "atRifle") end
    function _G.__qm_wk_armor_hit(w) return flag(w, "armor_hit", w.class == "atRifle") end
    function _G.__qm_wk_heavy_hits(w) return flag(w, "heavy_hits", w.tag == "boysRifle") end
    function _G.__qm_wk_suppressed(w) return flag(w, "suppressed", w.tag == "stenMKVI") end
    function _G.__qm_wk_night_sight(w) return flag(w, "night_sight", w.tag == "irstg44") end

    function _G.__qm_wk_tracer(w)
      local b = of(w)
      if b and (b.tracer or b.beam) then return _G.QM.Looks.TRACERS[b.tracer] or "tracer" end
      return w.class == "atRifle" and "tracerAA" or "tracer"
    end

    function _G.__qm_wk_reveal_chance(w)
      local b = of(w)
      return (b and tonumber(b.reveal_chance)) or 5
    end

    -- The explosion one miss in four sets off by the target, or nil.
    function _G.__qm_wk_burst(w)
      local b = of(w)
      if b and b.vehicle_burst then
        if b.vehicle_burst == "none" then return nil end
        return _G.QM.Explosions and _G.QM.Explosions.tag(b.vehicle_burst) or b.vehicle_burst
      end
      if b and b.heavy_hits == true then return "flakExplosion" end
      if w.tag == "boysRifle" then return "flakExplosion" end
      if w.tag == "pz39" then return "pzExplosion" end
      return nil
    end

    -- The class the game's SMG and LMG checks see.
    function _G.__qm_wk_counts_as(w)
      local b = of(w)
      if b and b.counts_as then return b.counts_as end
      return w.class
    end

    -- Prone: the game lays a soldier down to fire with a bipod set up, or with an AT rifle he
    -- picked up; prone = true does it for the weapon, false keeps a picked-up one standing.
    function _G.__qm_wk_prone(d)
      if d.bipod == 1 then return true end
      return flag(d.weapon, "prone", d.primarySwap ~= "")
    end

    -- Whether he lies down with an AT rifle he readied, asked each frame he stands still: a
    -- magazine on its way in is left to its reload, as the game's bipod guns.
    function _G.__qm_wk_prone_ready(d)
      if d.primarySwap == "" or not flag(d.weapon, "prone", true) then return false end
      return __qm_wk_charges(d.weapon) or (tonumber(d.weapon.ammo) or 0) > 0
    end

    -- The firing frame: the game keeps a soldier with a bipod set up on his prone frames.
    function _G.__qm_wk_prone_fire(d)
      if d.bipod ~= 0 then return true end
      local b = of(d.weapon)
      return b ~= nil and b.prone == true
    end

    -- Hand to hand: added to the attacker's damage roll, his skill roll, and the defender's.
    local function melee(d, key)
      local b = type(d) == "table" and of(d.weapon)
      local v = b and b[key]
      if v == nil then return 0 end
      if key == "melee_damage" then return roll(v) end
      return tonumber(v) or 0
    end
    function _G.__qm_wk_melee_damage(d) return melee(d, "melee_damage") end
    function _G.__qm_wk_melee_skill(d) return melee(d, "melee_skill") end
    function _G.__qm_wk_melee_defense(d) return melee(d, "melee_defense") end

    -- A hit on a vehicle: the weapon's vehicle_damage for the vehicle's tag, then for its
    -- armour level (armor_1 ...), or nil.
    local function vehicle_dice(w, v)
      local b = of(w)
      local t = b and b.vehicle_damage
      if type(t) ~= "table" or type(v) ~= "table" then return nil end
      local d = t[v.qmVariant or ""] or t[v.tag or ""] or t["armor_" .. tostring(v.armor)]
      return d
    end
    W.vehicle_dice = vehicle_dice

    -- The damage an AT rifle's hit does (the game: 1 to 50 against armour 1, else 1 to 10).
    function _G.__qm_wk_vehicle_damage(w, v)
      local d = vehicle_dice(w, v)
      if d ~= nil then return roll(d) end
      if v.armor == 1 then return randNbr(50) end
      return randNbr(10)
    end

    -- Another weapon's hit on a vehicle: only with vehicle_damage set (the AT rifles' own hit
    -- rolls it above), with the metal chunks of the game's AT rifle hit.
    function _G.__qm_wk_vehicle_hit(shooter, v)
      if type(shooter) ~= "table" or shooter.armor ~= 0 or type(shooter.weapon) ~= "table" then return end
      if __qm_wk_armor_hit(shooter.weapon) then return end
      local d = vehicle_dice(shooter.weapon, v)
      if d == nil then return end
      local damage = roll(d)
      if damage <= 0 then return end
      if __qm_veh_rifle then damage = __qm_veh_rifle(v, damage, shooter) end
      v.health = v.health - damage
      for _ = 1, math.floor(damage / 2) do
        local part = {}
        addParticle(part, "metalChunk", v.x, v.y, (shooter.rotation or 0) + math.rad(randNbr(180) - 90))
        table.insert(player.topParticles, part)
      end
    end

    -- Battles, counted: a weapon's own ordnance rounds (fires_ammo) are full again in each one.
    -- mapReset starts a battle; it is wrapped the first time a weapon with rounds fires, or as
    -- a save loads. The count is in the save (player.qmBattle), so a battle taken up again
    -- goes on with the rounds it had; a career that never fires such a weapon has none.
    local function battle()
      return type(player) == "table" and tonumber(player.qmBattle) or 0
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

    -- Soldiers in each other's way: the game takes 25 points off the chance to hit (5 of its
    -- "obstruction" times 5, though its text says 5%) for each man of the shooter's side within 20
    -- pixels, and its AI steps aside. obstruction multiplies that, on a weapon, a unit ([bodies])
    -- or a formation; 0: neither, and no text. A mortar man's own check, whether his mortar may
    -- fire at all, stays the game's.
    function W.read_obstruction(d)
      local b = of(d.weapon)
      local k = b and b.obstruction or 1
      local B, F = _G.QM.Bodies, _G.QM.Formations
      if B then k = k * B.get(d).obstruction end
      if F then k = k * F.obstruction(d) end
      return math.max(0, k)
    end
    function W.watch_obstruction()
      W.obstruction_wanted = true
      if W.obstruction_on or type(rawget(_G, "checkObstruction")) ~= "function" then return end
      W.obstruction_on = true
      wrap_game("checkObstruction", function(game) return function(d, ...)
        if type(d) ~= "table" or d.spec == "mortarMan" then return game(d, ...) end
        local k = W.read_obstruction(d)
        if k == 0 then return 0 end
        return game(d, ...) * k
      end end)
    end
    if E and type(E.on) == "function" then
      E.on("battle_start", function() if W.obstruction_wanted then W.watch_obstruction() end end, "qm:weapons_crowd")
    end

    -- Weapons of a mod's own ([[weapons]], QM.Weapons.define) ------------------------------------
    -- A new tag is a copy of a game weapon with its own numbers, pictures, sound and behaviour; a
    -- game weapon's own tag changes that one. weaponCreator makes them, wherever the game hands a
    -- weapon out.
    --   based_on (a new one's game weapon), name, description, top, side (images, or globals'
    --   names), sound (a game sound's name, a Source, or a list of them), sound_most (how many of its
    --   shots are heard at once, the near ones first), mag (a sprite's name or an
    --   image), stats { ammo, maxAmmo, damage ... }, pools { "allied" ... }, and every key of set
    W.defs = {}
    W.STATS = { "action", "class", "ammo", "maxAmmo", "range", "damage", "recoil", "bulk", "rof", "rofTime", "jam", "rgCapable" }
    local MAGS = set_of({ "genericMag", "m3Mag", "g43Mag", "mg15Mag", "ammoBox", "ammoPan", "barMag", "brenMag",
      "tommyMag", "m1CarbineMag", "mp40Mag", "stgMag", "ppshMag" })
    local OWN = set_of({ "based_on", "name", "description", "top", "side", "sound", "sound_most", "mag", "stats", "pools",
      "top_file", "side_file", "sound_files", "mag_file" })
    local GAME = set_of({ "m1", "g98", "k98", "springfield", "boysRifle", "pz39", "g33", "mas36", "m1Carbine", "matchGarand",
      "m1941", "t20", "t22", "scopedK98", "1917", "scopedGarand", "scopedSpringfield", "scopedEnfield", "g43", "scopedG43",
      "svt40", "vg15", "irstg44", "m1CarbinePara", "m2Carbine", "m2CarbineA1", "bren", "chauchat", "zb26", "m1919", "vicker",
      "mg42", "mg15", "mg34", "tommy", "stenMKVI", "sten", "bar", "johnson", "m3", "m38", "mp40", "mp41", "ppsh41", "stg44",
      "fg42", "shotgun", "slamShotgun" })

    local function picture(v, file)
      if file then
        local D = _G.QM.Data
        return D and D.image and D.image(file) or nil
      end
      if type(v) == "string" then return rawget(_G, v) end
      return v
    end
    local function source(file)
      local f = io.open(file, "rb")
      if not f then return nil end
      local bytes = f:read("*a")
      f:close()
      local ok, src = pcall(function() return love.audio.newSource(love.filesystem.newFileData(bytes, file:match("[^/]+$")), "static") end)
      return ok and src or nil
    end

    function W.wrap_creator()
      if W.creator_wrapped or type(rawget(_G, "weaponCreator")) ~= "function" then return end
      W.creator_wrapped = true
      wrap_game("weaponCreator", function(game) return function(weapon, tag, ...)
        local def = type(weapon) == "table" and W.defs[tag]
        if not def then return game(weapon, tag, ...) end
        local r = game(weapon, def.based_on or tag, ...)
        weapon.tag = tag
        for k, v in pairs(def.stats) do weapon[k] = v end
        if def.stats.maxAmmo and not def.stats.ammo then weapon.ammo = def.stats.maxAmmo end
        weapon.sound, weapon.magSprite = def.sound or weapon.sound, def.mag or weapon.magSprite
        return r
      end end)
    end

    function W.define(tag, keys, owner)
      if type(tag) ~= "string" or not tag:match("^[%w_]+$") or type(keys) ~= "table" then
        warn("define: a tag of letters, digits and underscores, and a table")
        return nil
      end
      local where, base = "weapon " .. tag, keys.based_on
      if GAME[tag] then
        if base ~= nil then warn(where .. ": it is one of the game's, so based_on is left out") base = nil end
      elseif not GAME[base] then
        warn(where .. ": a new weapon needs based_on, a game weapon's tag")
        return nil
      end
      local def, behaviour = { based_on = base, stats = {} }, {}
      for k, v in pairs(keys) do if not OWN[k] then behaviour[k] = v end end
      local known = set_of(W.STATS)
      for k, v in pairs(type(keys.stats) == "table" and keys.stats or {}) do
        if known[k] then def.stats[k] = v else warn(where .. ": stats." .. tostring(k) .. " is not one of " .. table.concat(W.STATS, ", ") .. "; left out") end
      end
      for _, view in ipairs({ "top", "side" }) do
        local img = picture(keys[view], keys[view .. "_file"])
        if img == nil and (keys[view] or keys[view .. "_file"]) then warn(where .. ": its " .. view .. " picture is not loaded; the game weapon's is drawn") end
        if img == nil and base then img = rawget(_G, view .. "_" .. base) end
        if img ~= nil then rawset(_G, view .. "_" .. tag, img) end
      end
      local text = keys.description or keys.name or base and rawget(_G, "weaponText_" .. tag) == nil and tag
      if text then rawset(_G, "weaponText_" .. tag, text) end
      -- Its sound under a name of its own, which the weapon table (and a save) holds.
      local sounds = {}
      for _, f in ipairs(keys.sound_files or {}) do
        local s = source(f)
        if s then sounds[#sounds + 1] = s else warn(where .. ": can't read sound " .. tostring(f)) end
      end
      -- A name's sound, or nil with a warning.
      local function named(name)
        local s = _G[name]
        if s == nil then warn(where .. ": sound " .. name .. " is not loaded; without another, the game weapon's is kept") end
        return s
      end
      if type(keys.sound) == "string" then
        def.sound = named(keys.sound) and keys.sound
        -- A copy of its own to count: other weapons with this sound keep theirs.
        if def.sound and keys.sound_most then sounds[1] = _G[keys.sound]:clone() end
      elseif type(keys.sound) == "table" and keys.sound[1] ~= nil then
        for _, s in ipairs(keys.sound) do
          if type(s) == "string" then s = named(s) end
          sounds[#sounds + 1] = s
        end
      elseif keys.sound ~= nil then sounds = { keys.sound } end
      if keys.sound_most then
        if #sounds > 0 and _G.QM.Sounds then _G.QM.Sounds.limit(sounds, keys.sound_most)
        else warn(where .. ": sound_most needs a sound") end
      end
      if #sounds > 0 then
        def.sound = "qmweapon:" .. tag .. ":fire"
        if #sounds > 1 and type(rawget(_G, "__qm_register_pool")) == "function" then __qm_register_pool(def.sound, sounds)
        else rawset(_G, def.sound, sounds[1]) end
      end
      if def.sound and GAME[tag] then
        _G.__qm_sound_by_tag = _G.__qm_sound_by_tag or {}
        _G.__qm_sound_by_tag[tag] = true
      end
      if type(keys.mag) == "string" and not keys.mag_file then def.mag = keys.mag
      elseif keys.mag or keys.mag_file then
        local img = picture(keys.mag, keys.mag_file)
        if img then
          def.mag = "qmweapon:" .. tag .. ":mag"
          rawset(_G, def.mag, img)
        end
      end
      if def.mag and not MAGS[def.mag] then
        if rawget(_G, def.mag) == nil then
          warn(where .. ": magazine sprite " .. def.mag .. " is not loaded; the game weapon's is kept")
          def.mag = nil
        else
          _G.__qm_mag_sprites = _G.__qm_mag_sprites or {}
          _G.__qm_mag_sprites[def.mag] = true
        end
      end
      W.defs[tag] = def
      W.wrap_creator()
      if next(behaviour) ~= nil then W.set(tag, behaviour, owner) end
      for _, pool in ipairs(type(keys.pools) == "table" and keys.pools or {}) do
        local P = _G.QM.Pools
        if P and P.WEAPON[pool] then P.edit(pool, { add = { tag } }) else warn(where .. ": there is no weapon pool " .. tostring(pool)) end
      end
      return true
    end
    -- [[weapons]] in qm.toml, as the loader hands it on: a list, each with its tag.
    function W.load(mod_id, list)
      for _, w in ipairs(list or {}) do
        local keys = {}
        for k, v in pairs(w) do if k ~= "tag" and k ~= "behaviour" then keys[k] = v end end
        for k, v in pairs(w.behaviour or {}) do keys[k] = v end
        W.define(w.tag, keys, mod_id)
      end
    end
    if E and type(E.on) == "function" then
      E.on("battle_start", function() if next(W.defs) then W.wrap_creator() end end, "qm:weapons_own")
    end

    function W.watch_battles()
      if W.watching then return end
      local reset = rawget(_G, "mapReset")
      if type(reset) ~= "function" then return end
      W.watching = true
      wrap_game("mapReset", function(reset) return function(...)
        if type(player) == "table" and player.qmBattle then player.qmBattle = battle() + 1 end
        return reset(...)
      end end)
    end

    -- The rounds left for a weapon's ordnance, or nil when it has no count of its own. Kept on
    -- the weapon table, full again in a new battle, or when it becomes another gun.
    local function rounds(w, b)
      local full = tonumber(b.fires_ammo)
      if not full then return nil end
      if w.qmRoundsTag ~= w.tag or w.qmRoundsBattle ~= battle() or type(w.qmRounds) ~= "number" then
        w.qmRoundsTag, w.qmRoundsBattle, w.qmRounds = w.tag, battle(), full
      end
      return w.qmRounds
    end
    W.rounds = function(w)
      local b = of(w)
      return b and rounds(w, b) or nil
    end

    -- A weapon that fires ordnance: the shot leaves as the ordnance, towards the target and
    -- spread by the shooter's skill, in place of the game's hit or miss. Only fires_chance
    -- percent of shots do, and with fires_ammo only while its own rounds last (an ordnance shot
    -- then costs a round, not a bullet from the magazine). False: fire as a gun.
    function _G.__qm_wk_fires(d, target)
      W.launched = nil
      local b = of(d.weapon)
      local id = b and b.fires
      if not id or type(target) ~= "table" then return false end
      local G = _G.QM.Ordnance
      local g = G and G.byId and (G.byId[id] or G.byId[tostring(W.owners.weapon[d.weapon.tag]) .. ":" .. id])
      if not (g and G.launch) then
        if not W.warned[id] then
          warn("weapon " .. tostring(d.weapon.tag) .. ": there is no ordnance " .. id .. "; it fires bullets")
          W.warned[id] = true
        end
        return false
      end
      local chance = tonumber(b.fires_chance)
      if chance and randNbr(100) > chance then return false end
      local left = rounds(d.weapon, b)
      if left then
        W.watch_battles()
        if type(player) == "table" then player.qmBattle = battle() end
        if left <= 0 then return false end
      end
      local spread = math.max(5, 100 - (tonumber(d.skill) or 50))
      local tx = target.x + randNbr(spread * 2) - spread
      local ty = target.y + randNbr(spread * 2) - spread
      local range = tonumber(g.range)
      if range and range > 0 then
        local dx, dy = tx - d.x, ty - d.y
        local dist = math.sqrt(dx * dx + dy * dy)
        if dist > range then tx, ty = d.x + dx * range / dist, d.y + dy * range / dist end
      end
      if (g.kind == "rifle" or g.kind == "launcher") and G.launchFlat then G.launchFlat(d, g, tx, ty, target) else G.launch(d, g, tx, ty, target) end
      if left then
        d.weapon.qmRounds = left - 1
        -- The shot took a bullet from the magazine on its way here; the round paid for it.
        if not __qm_wk_charges(d.weapon) and type(d.weapon.ammo) == "number" then
          d.weapon.ammo = d.weapon.ammo + 1
        end
        if type(floatyText) == "function" then floatyText(d, (left - 1) .. " rounds left") end
      end
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_fired", g.id, d) end
      W.launched = d
      return true
    end
  end
end
