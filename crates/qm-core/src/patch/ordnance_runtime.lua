-- QuarterMaster: ordnance and explosions (QM.Ordnance, QM.Explosions): grenades, rifle
-- grenades, mortars, artillery, air strikes, supply drops, drones and aircraft that land
-- A mod registers an explosion and its ordnance from Lua; QuarterMaster hands out the game's
-- numbers for them (grenadeType, mousePrompt) so two mods never pick the same one, and short
-- hooks in the game's code (added when a mod lists "ordnance" in qm_features) call in:
--   main.lua           the click after a skill is armed     -> QM.Ordnance.click(x, y)
--   ai.lua             a soldier's throw (state fragThrow3) -> QM.Ordnance.throwFor(i)
--   particlesSystem    the grenade's blast                  -> QM.Ordnance.blast(particle, x, y)
--   particlesSystem    a rifle grenade's impact (two places) -> QM.Ordnance.blast(particle, x, y)
--   ai.lua             a mortar round fired (state mortar3) -> QM.Ordnance.mortarRound(soldier, action)
--   urb_engine         createExplosion(tag)                 -> QM.Explosions.make(tag, x, y, dad)
--   particlesSystem    a guided round or a drone in flight ("guided_ordnance", "loiter_ordnance")
--                                                          -> QM.Ordnance.steer(particle, dt)
-- A guided round (guided = { turn_rate, seek, targets, top_attack }) goes for the nearest enemy
-- near where it was aimed; QM.Ordnance.seek(x, y, radius, targets, side) finds one and
-- QM.Ordnance.home(particle, x, y, rate, dt) turns a flying particle towards a spot.
-- A drone (kind = "loiter") is called in: it circles the spot, then dives or drops grenades;
-- QM.Ordnance.drones() lists those in the air and QM.Ordnance.down(particle) shoots one down.
-- An aircraft that lands (kind = "lands") is called in too, and flies as QM.Air's (air_runtime.lua).
-- A class skill that uses ordnance is a QM.Skills skill (skills_runtime.lua). After
-- love.load, rifling
-- (the game's one function for firing a rifle grenade, the player's and the AI's) for rifle
-- grenades, and for what is called in (artillery, air strikes, supply drops, aircraft) delayUpdate
-- (QuarterMaster's own queue keeps time with the game's delayed actions), mapReset (a new
-- battle drops it), and for a side's swap the game's alliedArtyIncoming and germanArtyIncoming
-- (barrages), alliedBomb and stukaStrafe (bombing runs), alliedStrafe, p47Strafing and
-- axisStrafe (strafing runs), and cargoCratezButton and cargoCrateOpening (a crate's
-- contents). A thrown grenade flies as the game's frag does (particle type fragGrenade), a
-- rifle grenade as the game's rifle grenade (rifleGrenade), each with its own sprite; a
-- mortar round, a shell or a bomb, as the game's, is only its explosion; a supply drop falls
-- as the game's parachute (parachute) and lands as its supply crate (cargoCrate).
do
  _G.QM = _G.QM or {}
  if not _G.QM.Ordnance then
    local X = { defs = {} }
    local G = { byId = {}, byType = {}, byPrompt = {}, skills = {}, swaps = {}, throwSwaps = {}, rifleSwaps = {},
      mortarSwaps = {}, artySwaps = {}, bombSwaps = {}, strafeSwaps = {}, dropSwaps = {}, queue = {}, landing = {},
      nextNumber = 9000 }
    _G.QM.Explosions = X
    _G.QM.Ordnance = G

    local function warn(msg)
      if _G.QM.Log then _G.QM.Log.warn("Ordnance", tostring(msg)) else print("[QM][Ordnance] " .. tostring(msg)) end
    end
    local KINDS
    -- The game's ordnance a registered one can stand in for, by name: the kinds that fit, and
    -- the list (side -> ordnance) it goes in. Every grenade the game throws goes through one of
    -- its throw functions (the AI's and the player's from loot): those are named here, and one
    -- wrapper serves them all. A test checks the names against the game's code.
    G.THROWS = {
      loot_frag = "throwLootFrag", contact_frag = "throwContactGrenade", at_grenade = "throwAtGrenade",
      molotov = "throwMolotov", blendkorper = "throwBlendkorper", smoke = "throwSmoke",
      red_smoke = "throwRedSmoke", pink_smoke = "throwPinkSmoke", grey_smoke = "throwGreySmoke",
      purple_smoke = "throwPurpleSmoke", yellow_smoke = "throwYellowSmoke", blue_smoke = "throwBlueSmoke",
      flare = "throwFlare", kitchen_sink = "throwKitchenSink",
    }
    local REPLACES = {
      frag = { kinds = { thrown = true }, list = "swaps" },
      rifle_grenade = { kinds = { rifle = true }, list = "rifleSwaps" },
      mortar = { kinds = { mortar = true }, list = "mortarSwaps" },
      artillery = { kinds = { artillery = true }, list = "artySwaps" },
      bombing = { kinds = { airstrike = true }, list = "bombSwaps" },
      strafing = { kinds = { airstrike = true }, list = "strafeSwaps" },
      supply_drop = { kinds = { drop = true }, list = "dropSwaps" },
    }
    for name in pairs(G.THROWS) do
      REPLACES[name] = { kinds = { thrown = true, rifle = true }, list = "throwSwaps", throw = true }
    end
    G.REPLACES = REPLACES
    -- The register keys from before `replaces` (2.2.0), each one of the names.
    local OLD_KEYS = {
      replaces_frag = "frag", replaces_rifle_grenade = "rifle_grenade", replaces_mortar = "mortar",
      replaces_artillery = "artillery", replaces_bombing = "bombing", replaces_strafing = "strafing",
      replaces_drop = "supply_drop",
    }

    -- The game's own grenade effects an ordnance can go off as (`explosion`), each the game's
    -- function for it: smoke, fire, the Blendkorper's.
    X.effects = {
      smoke = "smokeBlast", red_smoke = "redSmokeBlast", pink_smoke = "pinkSmokeBlast",
      grey_smoke = "greySmokeBlast", purple_smoke = "purpleSmokeBlast", yellow_smoke = "yellowSmokeBlast",
      blue_smoke = "blueSmokeBlast", molotov = "molotovBlast", blendkorper = "blendkorperBlast",
    }

    -- The game's own explosions (Mud and Blood 1.0a, createExplosion): ten by a short name or the
    -- game's tag, the others by the tag.
    X.presets = {
      frag = { tag = "mineExplosion", indoors = true, size = 1, atRadius = 25, atDamage = 100, blastRadius = 75, blastDamage = 50,
        demoRadius = 10, fragRadius = 100, fragDamage = 50, moraleHit = 15, stunRange = 100, stunTime = 5,
        crater = 5, sound = "fragSound", sounds = 3 },
      contact = { tag = "contactExplosion", size = 3, atRadius = 50, atDamage = 50, blastRadius = 0, blastDamage = 0,
        demoRadius = 25, fragRadius = 50, fragDamage = 35, moraleHit = 20, stunRange = 50, stunTime = 5,
        crater = 3, sound = "contactFragSound" },
      at_grenade = { tag = "atGrenadeExplosion", size = 4, atRadius = 100, atDamage = 150, blastRadius = 25, blastDamage = 25,
        demoRadius = 50, fragRadius = 50, fragDamage = 10, moraleHit = 15, stunRange = 100, stunTime = 5,
        crater = 6, sound = "atGrenadeSound" },
      rifle_grenade = { tag = "rifleGrenadeExplosion", indoors = true, size = 0.4, atRadius = 8, atDamage = 200, blastRadius = 25, blastDamage = 100,
        demoRadius = 1, fragRadius = 100, fragDamage = 50, moraleHit = 10, stunRange = 50, stunTime = 4,
        crater = 4, sound = "fragSound", sounds = 3 },
      mortar = { tag = "mortarExplosion", size = 1, atRadius = 25, atDamage = 100, blastRadius = 25, blastDamage = 100,
        demoRadius = 25, fragRadius = 50, fragDamage = 25, moraleHit = 10, stunRange = 25, stunTime = 3,
        crater = 4, sound = "fragSound", sounds = 3 },
      faust = { tag = "faustExplosion", size = 1, atRadius = 50, atDamage = 350, blastRadius = 50, blastDamage = 20,
        demoRadius = 25, fragRadius = 50, fragDamage = 25, moraleHit = 10, stunRange = 50, stunTime = 5,
        crater = 4, sound = "fragSound", sounds = 3 },
      artillery = { tag = "artyExplosion", size = 2, atRadius = 30, atDamage = 200, blastRadius = 75, blastDamage = 50,
        demoRadius = 100, fragRadius = 100, fragDamage = 100, moraleHit = 25, stunRange = 100, stunTime = 8,
        crater = 10, sound = "artySound", sounds = 4 },
      heavy_mortar = { tag = "hvyExplosion", size = 0.6, atRadius = 75, atDamage = 100, blastRadius = 25, blastDamage = 15,
        demoRadius = 25, fragRadius = 100, fragDamage = 50, moraleHit = 10, stunRange = 200, stunTime = 10,
        crater = 5, sound = "b17Explo", sounds = 3 },
      bomb = { tag = "bombExplosion", size = 4, atRadius = 100, atDamage = 100, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 100, fragDamage = 100, moraleHit = 30, stunRange = 100, stunTime = 8,
        crater = 15, sound = "bombSound" },
      strafe = { tag = "flakExplosion", size = 0.3, atRadius = 1, atDamage = 10, blastRadius = 10, blastDamage = 25,
        demoRadius = 1, fragRadius = 50, fragDamage = 25, moraleHit = 5, stunRange = 25, stunTime = 3,
        crater = 2, sound = "flak", sounds = 5 },
      atMineExplosion = { tag = "atMineExplosion", size = 4, atRadius = 150, atDamage = 500, blastRadius = 25, blastDamage = 25,
        demoRadius = 50, fragRadius = 50, fragDamage = 10, moraleHit = 15, stunRange = 100, stunTime = 5,
        crater = 6, sound = "atMineExploSound" },
      b17Explosion = { tag = "b17Explosion", size = 5, atRadius = 100, atDamage = 300, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 150, fragDamage = 50, moraleHit = 25, stunRange = 100, stunTime = 5,
        crater = 12, sound = "b17Explo", sounds = 3 },
      bangaloreExplosion = { tag = "bangaloreExplosion", size = 4, atRadius = 10, atDamage = 10, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 50, fragDamage = 50, moraleHit = 10, stunRange = 200, stunTime = 10,
        crater = 10, sound = "tntExplosionSound" },
      boatExplosion = { tag = "boatExplosion", size = 0.6, atRadius = 0, atDamage = 0, blastRadius = 0, blastDamage = 0,
        demoRadius = 0, fragRadius = 5, fragDamage = 5, moraleHit = 5, stunRange = 25, stunTime = 3,
        crater = 0, sound = "fragSound", sounds = 3 },
      boforExplosion = { tag = "boforExplosion", size = 0.5, atRadius = 1, atDamage = 25, blastRadius = 50, blastDamage = 25,
        demoRadius = 5, fragRadius = 40, fragDamage = 40, moraleHit = 5, stunRange = 50, stunTime = 3,
        crater = 3, sound = "boforExplo", sounds = 8 },
      brestExplosion = { tag = "brestExplosion", size = 5, atRadius = 50, atDamage = 100, blastRadius = 50, blastDamage = 20,
        demoRadius = 75, fragRadius = 50, fragDamage = 15, moraleHit = 20, stunRange = 150, stunTime = 9,
        crater = 12, sound = "brestExploSound" },
      fakeExplosion = { tag = "fakeExplosion", size = 1, atRadius = 10, atDamage = 10, blastRadius = 2, blastDamage = 10,
        demoRadius = 2, fragRadius = 25, fragDamage = 5, moraleHit = 0, stunRange = 75, stunTime = 8,
        crater = 5, sound = "fragSound", sounds = 3 },
      faustExplosion2 = { tag = "faustExplosion2", size = 1, atRadius = 50, atDamage = 450, blastRadius = 25, blastDamage = 20,
        demoRadius = 25, fragRadius = 25, fragDamage = 25, moraleHit = 15, stunRange = 50, stunTime = 6,
        crater = 4, sound = "contactFragSound" },
      fleigExplosion = { tag = "fleigExplosion", size = 0.5, atRadius = 1, atDamage = 25, blastRadius = 5, blastDamage = 25,
        demoRadius = 5, fragRadius = 40, fragDamage = 40, moraleHit = 5, stunRange = 50, stunTime = 3,
        crater = 3, sound = "boforExplo", sounds = 8 },
      goliathExplosion = { tag = "goliathExplosion", size = 4, atRadius = 50, atDamage = 100, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 100, fragDamage = 100, moraleHit = 30, stunRange = 75, stunTime = 4,
        crater = 15, sound = "goliathExploSound" },
      greyExplosion = { tag = "greyExplosion", size = 0.8, atRadius = 5, atDamage = 50, blastRadius = 5, blastDamage = 5,
        demoRadius = 5, fragRadius = 100, fragDamage = 25, moraleHit = 10, stunRange = 25, stunTime = 5,
        crater = 3, sound = "greyExploSound" },
      howitzerExplosion = { tag = "howitzerExplosion", size = 5, atRadius = 100, atDamage = 100, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 100, fragDamage = 100, moraleHit = 15, stunRange = 100, stunTime = 10,
        crater = 15, sound = "howitzerExplosionSound" },
      leuchtGrenadeExplosion = { tag = "leuchtGrenadeExplosion", size = 0.4, atRadius = 10, atDamage = 100, blastRadius = 25, blastDamage = 50,
        demoRadius = 1, fragRadius = 100, fragDamage = 35, moraleHit = 20, stunRange = 50, stunTime = 5,
        crater = 4, sound = "contactFragSound" },
      medAPExplosion = { tag = "medAPExplosion", size = 0.8, atRadius = 10, atDamage = 50, blastRadius = 5, blastDamage = 5,
        demoRadius = 5, fragRadius = 15, fragDamage = 25, moraleHit = 5, stunRange = 25, stunTime = 5,
        crater = 3, sound = "greyExploSound" },
      pakExplosion = { tag = "pakExplosion", size = 4, atRadius = 100, atDamage = 300, blastRadius = 25, blastDamage = 25,
        demoRadius = 50, fragRadius = 25, fragDamage = 20, moraleHit = 15, stunRange = 50, stunTime = 3,
        crater = 6, sound = "pakExploSound" },
      pantherExplosion = { tag = "pantherExplosion", size = 4, atRadius = 25, atDamage = 200, blastRadius = 50, blastDamage = 20,
        demoRadius = 50, fragRadius = 75, fragDamage = 30, moraleHit = 20, stunRange = 100, stunTime = 8,
        crater = 12, sound = "pantherHitSound" },
      pantherWPExplosion = { tag = "pantherWPExplosion", size = 4, atRadius = 2, atDamage = 20, blastRadius = 5, blastDamage = 25,
        demoRadius = 5, fragRadius = 25, fragDamage = 25, moraleHit = 15, stunRange = 100, stunTime = 8,
        crater = 5, sound = "pantherWPExplosionSound" },
      precisionExplosion = { tag = "precisionExplosion", size = 4, atRadius = 100, atDamage = 2000, blastRadius = 50, blastDamage = 100,
        demoRadius = 50, fragRadius = 50, fragDamage = 50, moraleHit = 30, stunRange = 50, stunTime = 5,
        crater = 12, sound = "precisionExplo" },
      pumaExplosion = { tag = "pumaExplosion", size = 1, atRadius = 30, atDamage = 125, blastRadius = 25, blastDamage = 25,
        demoRadius = 5, fragRadius = 50, fragDamage = 25, moraleHit = 15, stunRange = 45, stunTime = 5,
        crater = 4, sound = "pumaExploSound" },
      pzExplosion = { tag = "pzExplosion", size = 0.1, atRadius = 1, atDamage = 25, blastRadius = 10, blastDamage = 20,
        demoRadius = 1, fragRadius = 25, fragDamage = 25, moraleHit = 3, stunRange = 25, stunTime = 3,
        crater = 1, sound = "pzExplosionSound", sounds = 3 },
      rocketExplosion = { tag = "rocketExplosion", size = 2, atRadius = 75, atDamage = 100, blastRadius = 50, blastDamage = 50,
        demoRadius = 25, fragRadius = 50, fragDamage = 25, moraleHit = 10, stunRange = 100, stunTime = 10,
        crater = 7, sound = "boforExplo", sounds = 8 },
      shrekExplosion = { tag = "shrekExplosion", size = 5, atRadius = 100, atDamage = 500, blastRadius = 30, blastDamage = 30,
        demoRadius = 50, fragRadius = 100, fragDamage = 15, moraleHit = 15, stunRange = 100, stunTime = 8,
        crater = 6, sound = "shrekExploSound" },
      snapExplosion = { tag = "snapExplosion", size = 0.8, atRadius = 0, atDamage = 0, blastRadius = 10, blastDamage = 10,
        demoRadius = 25, fragRadius = 10, fragDamage = 10, moraleHit = 5, stunRange = 50, stunTime = 3,
        crater = 3, sound = "fragSound", sounds = 3 },
      stuartExplosion = { tag = "stuartExplosion", size = 1, atRadius = 10, atDamage = 100, blastRadius = 25, blastDamage = 50,
        demoRadius = 5, fragRadius = 50, fragDamage = 50, moraleHit = 10, stunRange = 25, stunTime = 5,
        crater = 3, sound = "stuartExploSound" },
      stugExplosion = { tag = "stugExplosion", size = 5, atRadius = 75, atDamage = 100, blastRadius = 75, blastDamage = 10,
        demoRadius = 75, fragRadius = 50, fragDamage = 20, moraleHit = 15, stunRange = 150, stunTime = 5,
        crater = 12, sound = "stugExploSound" },
      stukaExplosion = { tag = "stukaExplosion", size = 5, atRadius = 75, atDamage = 100, blastRadius = 75, blastDamage = 25,
        demoRadius = 75, fragRadius = 50, fragDamage = 25, moraleHit = 10, stunRange = 150, stunTime = 10,
        crater = 10, sound = "stukaExploSound" },
      tigerExplosion = { tag = "tigerExplosion", size = 5, atRadius = 50, atDamage = 200, blastRadius = 50, blastDamage = 20,
        demoRadius = 50, fragRadius = 50, fragDamage = 50, moraleHit = 20, stunRange = 100, stunTime = 8,
        crater = 15, sound = "tigerHitSound" },
      tntExplosion = { tag = "tntExplosion", size = 4, atRadius = 100, atDamage = 800, blastRadius = 100, blastDamage = 200,
        demoRadius = 100, fragRadius = 100, fragDamage = 100, moraleHit = 30, stunRange = 200, stunTime = 10,
        crater = 10, sound = "tntExplosionSound" },
      v1Explosion = { tag = "v1Explosion", size = 5, atRadius = 100, atDamage = 500, blastRadius = 100, blastDamage = 100,
        demoRadius = 100, fragRadius = 150, fragDamage = 50, moraleHit = 30, stunRange = 100, stunTime = 10,
        crater = 12, sound = "v1ExplosionSound" },
    }
    local FIELDS = { "size", "atRadius", "atDamage", "blastRadius", "blastDamage", "demoRadius",
      "fragRadius", "fragDamage", "moraleHit", "stunRange", "stunTime" }

    local function preset(name)
      if X.presets[name] then return X.presets[name] end
      for _, p in pairs(X.presets) do
        if p.tag == name then return p end
      end
      return nil
    end

    -- The tag createExplosion knows an explosion by: a short name's, any other as it is.
    function X.tag(name)
      local p = not X.defs[name] and X.presets[name]
      return p and p.tag or name
    end

    -- An explosion: a preset's numbers (based_on, frag when left out), then the ones given.
    function X.register(def)
      if type(def) ~= "table" or type(def.id) ~= "string" or def.id == "" then
        warn("an explosion needs an id")
        return nil
      end
      local base = preset(def.based_on or "frag")
      if not base then
        warn("explosion " .. def.id .. ": there is no preset " .. tostring(def.based_on) .. "; it is based on frag")
        base = X.presets.frag
      end
      local e = {}
      for k, v in pairs(base) do e[k] = v end
      -- An impact explosion keeps only its preset's fragDamage: a small reach of its own, no
      -- morale hit and no sound unless given.
      if def.impact then e.fragRadius, e.moraleHit, e.sound, e.sounds = 8, 0, nil, nil end
      for k, v in pairs(def) do e[k] = v end
      -- A sound of its own with no count is one sound; the preset's count is only for a name
      -- that has no sound without a number.
      e.oneSound = def.sound ~= nil and def.sounds == nil or nil
      e.tag = def.id
      X.defs[def.id] = e
      return e
    end

    -- One of the game's own explosions with other numbers, wherever the game makes it. name: a
    -- preset's or the game's tag. Two mods can change one: each its own numbers, the later one
    -- the ones both have. What is based on it starts from the game's numbers as before.
    X.changes = {}
    function X.change(name, numbers)
      local p = preset(name)
      local tag = p and p.tag or name
      if type(tag) ~= "string" or type(numbers) ~= "table" then warn("change: the game's explosion and a table of numbers") return false end
      local c = X.changes[tag] or {}
      X.changes[tag] = c
      for _, f in ipairs(FIELDS) do if tonumber(numbers[f]) then c[f] = tonumber(numbers[f]) end end
      if tonumber(numbers.crater) then c.crater = tonumber(numbers.crater) end
      return true
    end

    -- Inside createExplosion, once the game has made one and before it hurts anybody.
    function X.changed(ex)
      local c = type(ex) == "table" and X.changes[ex.tag]
      if not c then return end
      for _, f in ipairs(FIELDS) do if c[f] then ex[f] = c[f] end end
      local deco = c.crater and type(player.deco) == "table" and player.deco
      local last = deco and deco[#deco]
      if last and last.name == "crater" and last.x == ex.x and last.y == ex.y then
        if c.crater > 0 then last.size = c.crater else deco[#deco] = nil end
      end
    end

    -- The game's own explosions of frag and rifle_grenade hurt a man under the same roof as them,
    -- which it tells by their tags: one based on either does too (a hook where it asks).
    _G.__qm_blast_indoors = function(e)
      local d = type(e) == "table" and X.defs[e.tag]
      return d ~= nil and d ~= false and d.indoors == true
    end

    -- An [[explosions]] entry, compiled by the loader: a new one, or one of the game's changed.
    function X.load(e)
      if e.replaces then return X.change(e.replaces, e.numbers or {}) end
      local def = { id = e.id, based_on = e.based_on, impact = e.impact, solid_shot = e.solid_shot }
      for k, v in pairs(e.numbers or {}) do def[k] = v end
      return X.register(def)
    end

    -- Inside the game's createExplosion, for a registered tag: the explosion as the game's own
    -- branches make it, and the sound it plays.
    function X.make(tag, x, y, dad)
      local e = X.defs[tag]
      local list = player.explosions
      local ex = { tag = tag, x = x, y = y, currentFrame = 1, dad = dad }
      for _, f in ipairs(FIELDS) do ex[f] = e[f] end
      list[#list + 1] = ex
      if (tonumber(e.crater) or 0) > 0 and type(createCrater) == "function" then
        createCrater(ex, e.crater)
      end
      local name = e.sound
      local one = e.oneSound and type(name) == "string" and _G[name] or nil
      if type(name) == "string" and (tonumber(e.sounds) or 1) > 1 and not (one and one.clone) then
        name = name .. randNbr(e.sounds)
      end
      local sound = type(name) == "string" and _G[name] or nil
      if not (sound and sound.clone) then sound = _G["fragSound" .. randNbr(3)] end
      local events = _G.QM.Events
      if events and events.emit then events.emit("explosion", tag, x, y) end
      return sound:clone()
    end

    -- An impact explosion (impact = true): none of the game's blast, smoke, sparks, fire,
    -- crater or destruction. The soldier nearest where it lands, within fragRadius (8 unless
    -- set), takes fragDamage as an explosion's fragment would hit him (his damageResist, the
    -- Brest ribbon, blood, death at 10 health); with solid_shot, every soldier within fragRadius
    -- of the line from the one who fired it (dad) to where it lands does. moraleHit shakes the
    -- ones hit. Called first thing in createExplosion; true when it handled the tag.
    -- ex: the explosion as QM.Damage's handlers get it.
    local function hurt(e, dude, ex)
      local dmg = randNbr(math.max(1, math.floor(tonumber(e.fragDamage) or 25)))
      dmg = dmg * ((100 - (tonumber(dude.damageResist) or 0)) / 100)
      if type(rawget(_G, "brestRibDamage")) == "function" then dmg = brestRibDamage(dude, dmg) end
      -- As the game's fragments: a tenth on the player's soldiers in Classic's training.
      local p = rawget(_G, "player")
      if dude.faction == "allied" and type(p) == "table" and p.gameType == 1 and p.learning == 1 then
        dmg = math.floor(dmg / 10)
      end
      if __qm_hurt then dmg = __qm_hurt(dude, dmg, "blast", ex) end
      dude.health = dude.health - dmg
      dude.stateTimer = 3
      dude.noBleed = 0
      if type(rawget(_G, "spawnBlood")) == "function" then spawnBlood(dude) end
      local m = tonumber(e.moraleHit) or 0
      if m > 0 and type(rawget(_G, "moraleHit")) == "function" then moraleHit(dude, m) end
      if dude.health <= 10 and (dude.called or 0) == 0 and dude.dead ~= 1 then
        if type(rawget(_G, "dropLoot")) == "function" then dropLoot(dude) end
        if type(rawget(_G, "death")) == "function" then death(dude) end
      end
    end

    -- Distance from (px, py) to the segment (ax, ay)-(bx, by).
    local function to_segment(px, py, ax, ay, bx, by)
      local dx, dy = bx - ax, by - ay
      local len = dx * dx + dy * dy
      local t = len > 0 and math.max(0, math.min(1, ((px - ax) * dx + (py - ay) * dy) / len)) or 0
      local cx, cy = ax + t * dx, ay + t * dy
      return math.sqrt((px - cx) ^ 2 + (py - cy) ^ 2)
    end

    -- Whether (ax, ay) sees (bx, by) past walls and buildings, as the game's fragments ask
    -- (los; a soldier on a rock is always in reach); yes where the game has none (tests).
    local function clear(ax, ay, bx, by, dude)
      if dude and dude.onRock == 1 then return true end
      local los = rawget(_G, "los")
      if type(los) ~= "function" then return true end
      local ok, r = pcall(los, ax, bx, ay, by)
      return not ok or r ~= false
    end

    -- A solid shot leaves the muzzle this far from the soldier who fired it: the men beside
    -- the gun are not on its line.
    X.MUZZLE_CLEAR = 30

    function X.impact(tag, x, y, dad)
      local e = X.defs[tag]
      if not (e and e.impact) then return false end
      local troops = type(player) == "table" and player.deployedTroops or {}
      local r = tonumber(e.fragRadius) or 8
      local hit = {}
      if e.solid_shot and type(dad) == "table" and tonumber(dad.x) and tonumber(dad.y) then
        -- Every soldier on the ball's line that the gun can see: a wall between stops it.
        for _, d in ipairs(troops) do
          if type(d) == "table" and d ~= dad and d.state ~= "dead" and (tonumber(d.health) or 0) > 10
            and to_segment(d.x, d.y, dad.x, dad.y, x, y) < r
            and math.sqrt((d.x - dad.x) ^ 2 + (d.y - dad.y) ^ 2) > X.MUZZLE_CLEAR
            and clear(dad.x, dad.y, d.x, d.y, d) then
            hit[#hit + 1] = d
          end
        end
      else
        local best, bd
        for _, d in ipairs(troops) do
          if type(d) == "table" and d ~= dad and d.state ~= "dead" and (tonumber(d.health) or 0) > 10 then
            local dist = math.sqrt((d.x - x) ^ 2 + (d.y - y) ^ 2)
            if dist < r and (not bd or dist < bd) and clear(x, y, d.x, d.y, d) then best, bd = d, dist end
          end
        end
        hit[1] = best
      end
      local ex = { tag = tag, x = x, y = y, dad = dad }
      for _, d in ipairs(hit) do hurt(e, d, ex) end
      local name = e.sound
      if type(name) == "string" and (tonumber(e.sounds) or 1) > 1 then name = name .. randNbr(e.sounds) end
      local sound = type(name) == "string" and rawget(_G, name) or nil
      if sound and sound.clone then
        local s = sound:clone()
        if type(rawget(_G, "stepScale")) == "function" then pcall(function() s:setVolume(stepScale({ x = x, y = y })) end) end
        s:play()
      end
      local events = _G.QM.Events
      if events and events.emit then events.emit("explosion", tag, x, y) end
      return true
    end
    _G.__qm_impact = X.impact

    local function number()
      G.nextNumber = G.nextNumber + 1
      return G.nextNumber
    end

    -- A mousePrompt number of its own for a click that is not an ordnance's (a commander
    -- ability's heal or reinforcements on a clicked spot): the click goes to G.onAbilityClick.
    function G.claimPrompt(stub)
      local n = number()
      stub.prompt = n
      G.byPrompt[n] = stub
      return n
    end

    -- Each kind's defaults: the game's own for that weapon.
    KINDS = {
      thrown = { sprite = true, range = 1000, cooldown = 120, tension = 40, sound = "tossFrag",
        explosion = "mineExplosion" },
      rifle = { sprite = true, range = 1000, cooldown = 180, sound = "rifleGrenadeEquip",
        explosion = "rifleGrenadeExplosion" },
      -- A launcher's round (a bazooka's, a rocket launcher's): a class skill fires it as the
      -- game's bazooka; it flies flat, as a rifle grenade.
      launcher = { sprite = true, range = 1000, cooldown = 300, sound = "rifleGrenadeEquip",
        explosion = "faustExplosion" },
      mortar = { cooldown = 180, sound = "deployMortar", explosion = "mortarExplosion", shots = 6, spread = 150 },
      artillery = { cooldown = 300, sound = "barrage", sounds = 5, explosion = "artyExplosion", shots = 5,
        spread = 250, called = true },
      airstrike = { cooldown = 240, sound = "airStrike", sounds = 5, explosion = "bombExplosion", shots = 1,
        spread = 100, plane = "alliedPlaneSprite", called = true },
      drop = { cooldown = 300, sound = "callAccepted", shots = 3, plane = "alliedCargoSprite", called = true,
        noExplosion = true },
      loiter = { sprite = true, cooldown = 240, sound = "callAccepted", explosion = "mineExplosion", shots = 1,
        called = true },
      -- An aircraft that lands: its shots are each crate's items, its explosion its crash.
      lands = { sprite = true, cooldown = 300, sound = "callAccepted", explosion = "bombExplosion", shots = 3,
        called = true },
    }

    -- vehicle_damage as given: vehicle variant, tag, armor_<n> or default -> a multiplier of 0
    -- or more. Anything else is left out, with a warning.
    local function vehicle_table(def)
      local t = def.vehicle_damage
      if t == nil then return nil end
      if type(t) ~= "table" then
        warn("ordnance " .. def.id .. ": vehicle_damage takes { <vehicle tag or armor_1 ...> = multiplier, default = 1 }")
        return nil
      end
      local out, any = {}, false
      for k, v in pairs(t) do
        local m = tonumber(v)
        if type(k) == "string" and m and m >= 0 and m == m and m < math.huge then
          out[k] = m
          any = true
        else
          warn("ordnance " .. def.id .. ": vehicle_damage." .. tostring(k) .. " is not a multiplier of 0 or more; left out")
        end
      end
      return any and out or nil
    end

    -- Guided rounds: guided = { turn_rate, seek, targets, top_attack } on a thrown or rifle
    -- grenade (and so on a weapon's fires round). It locks on the nearest target within seek of
    -- where it was aimed (the soldier or vehicle a weapon fired at, when it is one), turns
    -- towards it no faster than turn_rate degrees a second, and goes off where it meets it.
    G.GUIDED_TARGETS = { vehicles = true, soldiers = true, both = true }
    -- The game's Lua has math.atan2; a newer Lua's math.atan takes two arguments.
    local atan2 = math.atan2 or math.atan
    G.guidedDefaults = { turn_rate = 120, seek = 250, targets = "vehicles" }

    -- def.guided as the runtime keeps it, or nil.
    function G.guidedOf(def, kind)
      local d = def.guided
      if d == nil or d == false then return nil end
      if kind ~= "thrown" and kind ~= "rifle" and kind ~= "launcher" and kind ~= "loiter" then
        warn("ordnance " .. tostring(def.id) .. ": guided is for a thrown or rifle grenade, a launcher's round or a drone; a " .. tostring(kind) .. " flies as the game's own")
        return nil
      end
      if d == true then d = {} end
      if type(d) ~= "table" then
        warn("ordnance " .. tostring(def.id) .. ": guided takes { turn_rate, seek, targets, top_attack }")
        return nil
      end
      local t = d.targets or G.guidedDefaults.targets
      if not G.GUIDED_TARGETS[t] then
        warn("ordnance " .. tostring(def.id) .. ": guided.targets is vehicles, soldiers or both; it is vehicles")
        t = "vehicles"
      end
      return {
        turn_rate = math.max(0, tonumber(d.turn_rate) or G.guidedDefaults.turn_rate),
        seek = math.max(0, tonumber(d.seek) or G.guidedDefaults.seek),
        targets = t,
        top_attack = d.top_attack == true,
      }
    end

    local function alive(d)
      return type(d) == "table" and (tonumber(d.health) or 0) > 0 and d.dead ~= 1 and d.death ~= 1
    end

    local function enemyOf(side)
      if side == "allied" then return "axis" end
      if side == "axis" then return "allied" end
      return nil
    end

    -- Whether e is something a round with these targets, fired by side, goes for.
    function G.isTarget(e, targets, side)
      if not alive(e) then return false end
      local foe = enemyOf(side)
      if foe and e.faction ~= foe then return false end
      local isVehicle = false
      for _, v in ipairs(player.deployedVehicles or {}) do
        if v == e then isVehicle = true break end
      end
      if isVehicle then return targets ~= "soldiers" end
      return targets ~= "vehicles"
    end

    -- The nearest of the enemy's soldiers or vehicles (targets) within radius of x, y.
    function G.seek(x, y, radius, targets, side)
      local foe = enemyOf(side)
      local best, bd = nil, radius * radius
      local function look(list)
        for _, e in ipairs(list or {}) do
          if alive(e) and (not foe or e.faction == foe) then
            local dx, dy = (tonumber(e.x) or 0) - x, (tonumber(e.y) or 0) - y
            local d = dx * dx + dy * dy
            if d <= bd then best, bd = e, d end
          end
        end
      end
      if targets ~= "vehicles" then look(player.deployedTroops) end
      if targets ~= "soldiers" then look(player.deployedVehicles) end
      return best
    end

    -- Steering shared by everything QuarterMaster guides: turns part's flight towards tx, ty by
    -- at most rate degrees a second. The game flies a grenade straight at its target point, so
    -- the point goes ahead on the new heading, as far off as tx, ty is. Returns that distance.
    function G.home(part, tx, ty, rate, dt)
      local dx, dy = tx - part.x, ty - part.y
      local d = math.sqrt(dx * dx + dy * dy)
      local want = atan2(dy, dx)
      local h = part.qmHeading or want
      local diff = (want - h + math.pi) % (2 * math.pi) - math.pi
      local step = math.rad(tonumber(rate) or 0) * (tonumber(dt) or 0)
      if diff > step then diff = step elseif diff < -step then diff = -step end
      h = h + diff
      part.qmHeading = h
      part.targetx, part.targety = part.x + math.cos(h) * d, part.y + math.sin(h) * d
      return d
    end

    -- A guided round, each frame it flies (the game's particle update asks): find or keep its
    -- target and turn towards it; a top-attack round climbs, then dives on the last stretch.
    function G.steer(part, dt)
      local g = G.byId[part.qmOrdnance]
      if part.qmLoiter and g then return G.loiterStep(part, g, dt) end
      local gd = g and g.guided
      if not gd or part.bounce == 1 then return end
      -- The end of its fuse: a thrown one goes off as any grenade; the game only takes a rifle
      -- grenade away, so it goes off here.
      if part.typez == "rifleGrenade" and (tonumber(part.lifeSpan) or 0) < 0 then
        G.blast(part, part.x, part.y)
        part.typez, part.targetx, part.walled = "qmSpent", nil, 1
        return
      end
      local side = type(part.qmBy) == "table" and part.qmBy.faction or nil
      local lock = part.qmLock
      if lock and not alive(lock) then
        part.qmMarkX, part.qmMarkY = lock.x, lock.y
        lock = nil
      end
      if not lock then
        lock = G.seek(part.qmMarkX or part.targetx, part.qmMarkY or part.targety, gd.seek, gd.targets, side)
        part.qmLock = lock
      end
      local tx, ty = part.qmMarkX or part.targetx, part.qmMarkY or part.targety
      if lock then tx, ty = lock.x, lock.y end
      local d = G.home(part, tx, ty, gd.turn_rate, dt)
      if gd.top_attack then
        -- Up while far off, down over the last 200 (the game draws a round bigger the higher
        -- it is, 2 at most).
        part.lob = 0
        local scale = tonumber(part.scale) or 1
        if d > 200 then
          part.expand, part.shrink = 0.6, 0
        elseif scale > 1 then
          local v = math.max(1, tonumber(part.velocity) or 500)
          part.expand, part.shrink = 0, (scale - 1) * v / math.max(d, 1)
        else
          part.expand, part.shrink = 0, 0
        end
      end
    end

    -- Whether an explosion going off now is a top-attack round's: it hits the top, so a
    -- vehicle's glancing blows (front and back) are skipped.
    function G.topAttackNow()
      local g = G.now and G.now.g
      return type(g) == "table" and type(g.guided) == "table" and g.guided.top_attack == true
    end

    -- Drones: kind = "loiter". It flies in from its side's edge, circles the spot for loiter
    -- seconds at radius, then dives on what guided picks near the spot (or on the spot), or,
    -- with drops = { id, count, every }, drops that grenade below it and flies home. The
    -- enemy's soldiers in their weapon's range shoot at it: shot_chance in 100 each a second,
    -- health hits to bring it down.
    G.loiterDefaults = { loiter = 20, radius = 150, speed = 150, health = 1, shot_chance = 2 }
    G.CRUISE = 1.6   -- how big it is drawn up there (the game draws what is higher bigger, 2 at most)

    -- def's loiter keys as the runtime keeps them, on g (kind loiter only).
    function G.loiterOf(def, g)
      local D = G.loiterDefaults
      local function num(k, lo, hi)
        local v = tonumber(def[k])
        if v == nil then return D[k] end
        if v < lo or v > hi then
          warn("ordnance " .. tostring(def.id) .. ": " .. k .. " is " .. lo .. " to " .. hi .. "; it is " .. tostring(D[k]))
          return D[k]
        end
        return v
      end
      g.loiter = num("loiter", 0, 600)
      g.radius = num("radius", 20, 1000)
      g.speed = g.speed or D.speed
      g.health = math.floor(num("health", 1, 100))
      g.shot_chance = num("shot_chance", 0, 100)
      local d = def.drops
      if d ~= nil then
        if type(d) ~= "table" or type(d.id) ~= "string" then
          warn("ordnance " .. tostring(def.id) .. ": drops takes { id, count, every }; left out")
        else
          g.drops = { id = d.id, count = math.max(1, math.floor(tonumber(d.count) or 1)),
            every = math.max(0.1, tonumber(d.every) or 2) }
        end
      end
      -- A diver steers as a guided round (its turn rate, seek and targets) and always comes
      -- down on top. A dropper has no warhead of its own.
      if not g.drops then
        g.guided = g.guided or G.guidedOf({ id = def.id, guided = true }, "thrown")
        g.guided.top_attack = true
      else
        g.guided = nil
      end
    end

    local function addPart(typez, x, y, rot)
      local p = {}
      addParticle(p, typez, x, y, rot or 0)
      table.insert(player.particles, p)
      return p
    end

    -- Drones in the air now: their particles.
    function G.drones()
      local out = {}
      for _, p in ipairs(player.particles or {}) do
        if p.qmLoiter and p.qmLoiter.state ~= "gone" then out[#out + 1] = p end
      end
      return out
    end

    -- g's drones sent at x, y for side, one a little behind the other. Returns them.
    function G.loiterIn(g, x, y, side)
      side = side or "allied"
      local dir = side == "axis" and 1 or -1
      local parts = {}
      for i = 1, math.max(1, math.floor(tonumber(g.shots) or 1)) do
        local sx, sy = x + dir * (900 + (i - 1) * 120), y + (i - 1) * 50 - 25 * (g.shots - 1)
        local by = { x = sx, y = sy, faction = side, xp = 100, health = 100, rotation = 0, qmFiredIn = true }
        local part = addPart("fragGrenade", sx, sy, 0)
        part.sprite = g.sprite
        local img = _G[g.sprite]
        if img and img.getWidth then
          part.xoffset, part.yoffset = img:getWidth() / 2, img:getHeight() / 2
        end
        part.qmOrdnance, part.qmBy, part.qmGuided = g.id, by, true
        part.velocity, part.drag, part.spin, part.lob = g.speed, 0, 0, 0
        part.scale, part.expand, part.shrink = G.CRUISE, 0, 0
        part.lifeSpan, part.wallImmune = 10, 10
        part.qmMarkX, part.qmMarkY = x, y
        part.qmHeading = atan2(y - sy, x - sx)
        part.targetx, part.targety = x, y
        part.qmLoiter = { state = "in", t = 0, shotAt = 0, hits = 0, dropAt = 0, dropped = 0, side = side, dir = dir }
        parts[#parts + 1] = part
      end
      return parts
    end

    -- Shot down: it falls where it is; a diver goes off there, a dropper only crashes.
    function G.down(part)
      local L = part.qmLoiter
      if not L or L.state == "down" or L.state == "gone" then return false end
      L.state = "down"
      part.qmLock = nil
      part.targetx, part.targety = part.x, part.y + 25
      part.velocity, part.qmImpact = 60, true
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_downed", part.qmOrdnance, part.x, part.y, L.side) end
      return true
    end

    -- The enemy's soldiers in range take their shots at it, once a second.
    local function shotAt(part, g, L)
      if g.shot_chance <= 0 then return end
      local foe = L.side == "allied" and "axis" or "allied"
      for _, d in ipairs(player.deployedTroops or {}) do
        if d.faction == foe and (tonumber(d.health) or 0) > 10 and d.dead ~= 1 and d.death ~= 1 then
          local range = tonumber(d.weapon and d.weapon.range) or 500
          local dx, dy = d.x - part.x, d.y - part.y
          if dx * dx + dy * dy <= range * range and randNbr(100) <= g.shot_chance then
            L.hits = L.hits + 1
            for _ = 1, 3 do addPart("muzzleSpark", part.x, part.y, randNbr(360)) end
            if L.hits >= g.health then return G.down(part) end
          end
        end
      end
    end

    -- Each frame a drone flies (the steering hook asks).
    function G.loiterStep(part, g, dt)
      local L = part.qmLoiter
      part.lifeSpan, part.wallImmune, part.spin = 10, 10, 0
      part.expand, part.shrink = 0, 0
      local mx, my = part.qmMarkX, part.qmMarkY
      local dx, dy = part.x - mx, part.y - my
      local away = math.sqrt(dx * dx + dy * dy)
      if L.state == "down" then
        L.t = L.t + dt
        part.scale = math.max(1, G.CRUISE - L.t * 1.5)
        part.lifeSpan = 10
        return
      end
      L.shotAt = L.shotAt + dt
      if L.shotAt >= 1 then
        L.shotAt = L.shotAt - 1
        shotAt(part, g, L)
        if L.state == "down" then return end
      end
      local rate = 180
      if L.state == "in" then
        G.home(part, mx, my, rate, dt)
        if away <= g.radius + 20 then L.state, L.t = "circle", 0 end
      elseif L.state == "circle" then
        L.t = L.t + dt
        -- Round the spot: towards a point on the circle a little ahead.
        local a = atan2(dy, dx) - L.dir * 0.6
        G.home(part, mx + math.cos(a) * g.radius, my + math.sin(a) * g.radius, rate, dt)
        if g.drops then
          L.dropAt = L.dropAt + dt
          if L.dropAt >= g.drops.every and L.dropped < g.drops.count then
            L.dropAt = 0
            L.dropped = L.dropped + 1
            G.dropFrom(part, g)
          end
          if L.dropped >= g.drops.count and L.dropAt >= 1 then L.state = "leave" end
        elseif L.t >= g.loiter then
          L.state = "dive"
          part.qmLock = G.seek(mx, my, g.guided.seek, g.guided.targets, L.side)
          part.qmImpact = true
        end
      elseif L.state == "dive" then
        local lock = part.qmLock
        if lock and not alive(lock) then
          -- Its target is gone: the nearest other one near where it was.
          lock = G.seek(lock.x, lock.y, g.guided.seek, g.guided.targets, L.side)
          part.qmLock = lock
        end
        local tx, ty = mx, my
        if lock then tx, ty = lock.x, lock.y end
        -- It comes down on it from above, so it never circles it: it turns at least as fast as
        -- it needs to reach it (twice its speed over the distance), and turn_rate is how
        -- quickly it follows a target that moves.
        local ex, ey = tx - part.x, ty - part.y
        local near = math.max(1, math.sqrt(ex * ex + ey * ey))
        local v = math.max(1, tonumber(part.velocity) or g.speed or 150)
        local rate = math.max(g.guided.turn_rate, math.deg(2 * v / near))
        local d = G.home(part, tx, ty, rate, dt)
        part.scale = 1 + (G.CRUISE - 1) * math.min(1, d / 200)
        part.innerRotation = part.qmHeading + math.pi * 1.5
        return
      elseif L.state == "leave" then
        G.home(part, mx + L.dir * 2000, my, rate, dt)
        if away > 1300 then
          L.state = "gone"
          part.lifeSpan = -1
          return
        end
      end
      -- Up there: never within 10 of where it goes (so the game never lands it), its nose ahead.
      local h = part.qmHeading
      part.targetx, part.targety = part.x + math.cos(h) * 60, part.y + math.sin(h) * 60
      part.scale = G.CRUISE
      part.innerRotation = h + math.pi * 1.5
    end

    -- A dropper lets its grenade go, from up there to the ground below.
    function G.dropFrom(part, g)
      local d = G.byId[g.drops.id] or G.find(g.drops.id, g.id:match("^(.-):"))
      if not d then
        warn("ordnance " .. g.id .. ": drops " .. g.drops.id .. " is not registered")
        return nil
      end
      local by = { x = part.x, y = part.y, faction = part.qmLoiter.side, xp = 100, health = 100,
        rotation = 0, qmFiredIn = true }
      local p = G.launch(by, d, part.x, part.y + 20)
      -- It falls 10 (a quarter of a second), getting smaller as it goes.
      p.lob, p.drag, p.velocity = 0, 0, 40
      p.scale, p.expand, p.shrink = G.CRUISE, 0, (G.CRUISE - 1) * 4
      return p
    end

    -- A grenade. Returns its table: id, type (its grenadeType), prompt (its mousePrompt).
    function G.register(def)
      if type(def) ~= "table" or type(def.id) ~= "string" or def.id == "" then
        warn("ordnance needs an id")
        return nil
      end
      if G.byId[def.id] then
        warn("ordnance " .. def.id .. " is registered twice; the second one is ignored")
        return G.byId[def.id]
      end
      -- kind: "thrown" (a hand grenade, as the frag), "rifle" (fired from a rifle that can take
      -- rifle grenades, as the game's rifle grenade), "launcher" (a launcher's round, fired
      -- as the game's bazooka), "mortar" (a soldier's mortar rounds, as the game's mortar) or
      -- "artillery" (a barrage called on a spot).
      -- "airstrike" (a plane's bombs or strafing on a spot), "drop" (a supply crate by
      -- parachute), "loiter" (a drone) and "lands" (an aircraft that lands, QM.Air) are called
      -- in too.
      local kind = def.kind or "thrown"
      local base = KINDS[kind]
      if not base then
        warn("ordnance " .. def.id .. ": kind must be \"thrown\", \"rifle\", \"launcher\", \"mortar\", \"artillery\", \"airstrike\", \"drop\", \"loiter\" or \"lands\"; it is thrown")
        kind, base = "thrown", KINDS.thrown
      end
      if base.sprite and type(def.sprite) ~= "string" then
        warn("ordnance " .. def.id .. " needs a sprite (the name of an image)")
        return nil
      end
      local g = {
        id = def.id,
        kind = kind,
        sprite = def.sprite,
        explosion = X.tag(def.explosion),
        on_blast = base.sprite and def.on_blast or nil,
        range = tonumber(def.range) or base.range,
        cooldown = tonumber(def.cooldown) or base.cooldown,
        tension = tonumber(def.tension) or base.tension,
        -- A thrown grenade's turn rate in the air (the frag's own, 0.1 to 1 at random, unless
        -- set); 0 flies pointing the way it was thrown.
        spin = kind == "thrown" and tonumber(def.spin) and math.max(0, tonumber(def.spin)) or nil,
        -- A thrown grenade that goes off where it lands, as an impact fuse, instead of bouncing.
        impact = kind == "thrown" and def.impact == true or nil,
        -- How fast a thrown or rifle grenade flies (the game's 500 unless set).
        speed = (kind == "thrown" or kind == "rifle" or kind == "launcher" or kind == "loiter" or kind == "lands") and tonumber(def.speed) and math.max(1, tonumber(def.speed)) or nil,
        sound = def.sound or base.sound,
        sounds = tonumber(def.sounds) or (def.sound and 1 or base.sounds),
        -- What a throw uses up (frags unless set). The game's own code counts a rifle
        -- grenade or a mortar round.
        uses = kind == "thrown" and (def.uses == nil and "frags" or def.uses) or nil,
        -- Who made it: "faction" for a faction's own, which a qm.toml replacement leaves alone.
        source = def.source,
        shots = math.max(1, math.floor(tonumber(def.shots) or base.shots or 1)),
        spread = math.max(0, tonumber(def.spread) or base.spread or 0),
        delay = tonumber(def.delay),
        interval = tonumber(def.interval),
        -- The plane that flies over (an image's name), for an air strike or a drop.
        plane = def.plane or base.plane,
        -- A drop: the game's loot names its crate holds (the game's own mix unless set), and
        -- function(x, y, soldier) when it is opened.
        contents = type(def.contents) == "table" and #def.contents > 0 and def.contents or nil,
        on_open = type(def.on_open) == "function" and def.on_open or nil,
        name = def.name,
        description = def.description,
        icon = def.icon,
        -- A thrown or rifle grenade and walls: seconds it flies through them after the throw;
        -- percent chance to go through one into a building (bouncing back in off the walls
        -- once inside), full up to wall_pass_range[1] from the thrower, none from [2].
        wall_immune = base.sprite and tonumber(def.wall_immune) or nil,
        wall_pass = base.sprite and tonumber(def.wall_pass) or nil,
        wall_pass_range = base.sprite and type(def.wall_pass_range) == "table"
          and tonumber(def.wall_pass_range[1]) and tonumber(def.wall_pass_range[2]) and def.wall_pass_range or nil,
        -- How far off a throw lands, as a share of its distance, or { with no experience,
        -- with 100 }; unset, as the game: 1/8 for a skill's throw, none for the AI's.
        scatter = base.sprite and (tonumber(def.scatter) or (type(def.scatter) == "table"
          and tonumber(def.scatter[1]) and tonumber(def.scatter[2]) and def.scatter)) or nil,
        -- What its explosion does to a vehicle: a multiplier by the vehicle's variant, tag or
        -- armour level (armor_1 ...), or default; 1 is the explosion's own damage.
        vehicle_damage = not base.noExplosion and vehicle_table(def) or nil,
        -- A thrown or rifle grenade that steers itself: { turn_rate, seek, targets, top_attack }.
        guided = G.guidedOf(def, kind),
        -- A launcher's pose: the soldier's frames while he aims and fires it are
        -- <pose>_bazooka and <pose>_bazookaFired where he has them (QM.Art).
        pose = kind == "launcher" and type(def.pose) == "string" and def.pose:match("^%w+$") or nil,
      }
      if def.pose ~= nil and not g.pose then
        warn("ordnance " .. def.id .. ": pose is a launcher's, one word of letters and digits; left out")
      end
      if base.noExplosion and def.vehicle_damage ~= nil then
        warn("ordnance " .. def.id .. ": vehicle_damage is for what explodes; a " .. kind .. " has no explosion")
      end
      if not base.sprite and (def.wall_immune or def.wall_pass or def.wall_pass_range or def.scatter) then
        warn("ordnance " .. def.id .. ": wall_immune, wall_pass and scatter are for thrown and rifle grenades; a " .. kind .. " has none")
      end
      if def.on_blast and not base.sprite then
        warn("ordnance " .. def.id .. ": on_blast is for thrown and rifle grenades; a " .. kind .. " goes off with its explosion")
      end
      if def.impact and kind ~= "thrown" then
        warn("ordnance " .. def.id .. ": impact is for a thrown grenade; a " .. kind .. " goes off as the game's own")
      end
      if def.spin ~= nil and kind ~= "thrown" then
        warn("ordnance " .. def.id .. ": spin is for a thrown grenade; a " .. kind .. " flies as the game's own")
      end
      if not g.explosion and type(g.on_blast) ~= "function" then
        g.explosion = base.explosion
      end
      if base.noExplosion then g.explosion = nil end
      if kind == "loiter" then G.loiterOf(def, g) end
      if kind == "lands" then
        if _G.QM.Air and _G.QM.Air.of then
          _G.QM.Air.of(def, g)
        else
          warn("ordnance " .. def.id .. ": aircraft need QM.Air; it is left out")
          return nil
        end
      end
      g.type = number()
      g.prompt = number()
      G.byId[g.id] = g
      G.byType[g.type] = g
      G.byPrompt[g.prompt] = g
      _G["__qm_ord_boom " .. g.id] = function(tag, x, y, dad, ...) return G.explode(g, nil, tag, x, y, dad, ...) end
      if type(def.skill) == "table" then G.giveSkill(def.skill.class, def.skill.slot, g, def.skill) end
      -- What of the game's it stands in for: replaces = a name, a list of names, or a table of
      -- name = side; sides = "allied", "axis" or "both" (both unless set).
      local r = def.replaces
      if type(r) == "string" then r = { r } end
      if type(r) == "table" then
        for k, v in pairs(r) do
          if type(k) == "number" then
            G.replace(v, def.sides or "both", g)
          else
            G.replace(k, v, g)
          end
        end
      end
      for key, name in pairs(OLD_KEYS) do
        if def[key] then G.replace(name, def[key] == true and "both" or def[key], g) end
      end
      if G.ready then G.install() end
      return g
    end

    -- A file of a mod as an image: root is the mod's folder, rel the path inside it.
    function G.image(root, rel)
      local f = io.open(tostring(root) .. "/" .. tostring(rel), "rb")
      if not f then
        warn("missing file " .. tostring(root) .. "/" .. tostring(rel))
        return nil
      end
      local bytes = f:read("*a")
      f:close()
      local ok, img = pcall(function()
        return love.graphics.newImage(love.filesystem.newFileData(bytes, rel:match("[^/]+$") or rel))
      end)
      if ok and img then return img end
      warn("can't load image " .. tostring(rel) .. ": " .. tostring(img))
      return nil
    end

    -- One compiled [[ordnance]] entry (a faction's or a qm.toml's, checked by QuarterMaster) as
    -- G.register's def. Its images load from root with image(root, rel) and become globals
    -- named qmf_<id>; replaces is the name = side table to use; source marks whose it is.
    function G.compiledDef(g, root, image, replaces, source)
      local name = "qmf_" .. g.id:gsub("[^%w_]", "_")
      -- A mortar round or an artillery shell may have no sprite: only its explosion shows.
      local img = g.sprite and image(root, g.sprite) or nil
      if img then _G[name] = img end
      -- An air strike's or a drop's own plane.
      local plane = nil
      local planeImg = g.plane and image(root, g.plane) or nil
      if planeImg then
        plane = name .. "_plane"
        _G[plane] = planeImg
      end
      -- An aircraft's wreck and overlays.
      local wreck = nil
      local wreckImg = g.wreck and image(root, g.wreck) or nil
      if wreckImg then
        wreck = name .. "_wreck"
        _G[wreck] = wreckImg
      end
      local overlays = nil
      if type(g.overlays) == "table" then
        overlays = {}
        for i, o in ipairs(g.overlays) do
          local img = o.file and image(root, o.file) or nil
          if img then
            local n = name .. "_overlay" .. i
            _G[n] = img
            overlays[#overlays + 1] = { image = n, size = o.size, offset = o.offset, pivot = o.pivot, spin = o.spin }
          end
        end
      end
      local skill = nil
      if g.skill_class and g.skill_slot then
        skill = { class = g.skill_class, slot = g.skill_slot, unlock = g.skill_unlock,
          sprite_icon = g.skill_sprite_icon or nil, backdrop = g.skill_backdrop or nil }
        if g.skill_icon then
          local icon = image(root, g.skill_icon)
          if icon then
            _G[name .. "_icon"] = icon
            skill.icon, skill.icon_file = name .. "_icon", true
          end
        end
      end
      return {
        id = g.id,
        name = g.name,
        description = g.description,
        sprite = g.sprite and name or nil,
        -- A drop has no explosion.
        explosion = g.explosion ~= "" and g.explosion or nil,
        plane = plane,
        contents = g.contents,
        range = g.range,
        cooldown = g.cooldown,
        tension = g.tension,
        spin = g.spin,
        speed = g.speed,
        replaces = replaces,
        impact = g.impact or nil,
        skill = skill,
        kind = g.kind,
        shots = g.shots,
        spread = g.spread,
        delay = g.delay,
        interval = g.interval,
        wall_immune = g.wall_immune,
        wall_pass = g.wall_pass,
        wall_pass_range = g.wall_pass_range,
        scatter = g.scatter,
        vehicle_damage = g.vehicle_damage,
        guided = g.guided,
        pose = g.pose,
        loiter = g.loiter,
        radius = g.radius,
        drops = g.drops,
        health = g.health,
        shot_chance = g.shot_chance,
        hover = g.hover,
        land = g.land,
        size = g.size,
        soldiers = g.soldiers,
        cargo = g.cargo,
        heal = g.heal,
        wreck = wreck,
        overlays = overlays,
        source = source,
      }
    end

    -- An ordnance by its id: as given, or else as mod_id's own ("<mod id>:<id>"), so a
    -- qm.toml table names the mod's own [[ordnance]] by its short id.
    function G.find(id, mod_id)
      if type(id) ~= "string" then return nil end
      return G.byId[id] or (mod_id and G.byId[tostring(mod_id) .. ":" .. id]) or nil
    end

    -- What stands in for one of the game's ordnance on a side now, if anything.
    function G.holder(name, side)
      local spec = REPLACES[name]
      if not spec then return nil end
      local list = G[spec.list]
      if spec.throw then list = list[name] or {} end
      return list[side]
    end

    -- qm.toml's [[explosions]] and [[ordnance]], compiled by the loader: { root, explosions,
    -- list }. A replacement leaves a side alone where a faction's own ordnance stands in for
    -- the same name; between mods, the later one in the load order wins.
    function G.load(mod_id, t)
      if type(t) ~= "table" then return end
      for _, e in ipairs(t.explosions or {}) do
        X.load(e)
      end
      for _, g in ipairs(t.list or {}) do
        local replaces = nil
        for gameName, word in pairs(g.replaces or {}) do
          local sides = word == "both" and { "allied", "axis" } or { word }
          local keep = {}
          for _, side in ipairs(sides) do
            local holder = G.holder(gameName, side)
            if holder and holder.source == "faction" then
              warn(tostring(mod_id) .. ": " .. g.id .. " leaves " .. gameName .. " on the " .. side .. " side to the faction's own " .. holder.id)
            else
              keep[#keep + 1] = side
            end
          end
          if #keep > 0 then
            replaces = replaces or {}
            replaces[gameName] = #keep == 2 and "both" or keep[1]
          end
        end
        G.register(G.compiledDef(g, t.root, G.image, replaces, "mod"))
      end
    end

    -- A class skill uses the ordnance: class is the soldier's spec ("light", "rifle", ...),
    -- slot its skill (1 to 3, the game's; 4 or more, new ones). opts: unlock (the skill level
    -- it comes with), icon (an image's name), name and description (its mouse-over text).
    function G.giveSkill(class, slot, g, opts)
      if type(g) == "string" then g = G.byId[g] end
      local S = _G.QM.Skills
      if type(class) ~= "string" or not tonumber(slot) or not g or not S then
        warn("giveSkill needs a class, a skill slot and an ordnance entry")
        return
      end
      opts = type(opts) == "table" and opts or {}
      G.skills[class .. ":" .. tonumber(slot)] = g
      S.set({ class = class, slot = tonumber(slot), ordnance = g, unlock = opts.unlock, icon = opts.icon,
        icon_file = opts.icon_file, backdrop = opts.backdrop, sprite_icon = opts.sprite_icon,
        name = opts.name, description = opts.description, cooldown = g.cooldown })
    end

    -- Soldiers of a side ("allied", "axis" or "both") use g wherever they would use the game's
    -- ordnance called name (a key of QM.Ordnance.REPLACES: "frag", "contact_frag", "molotov",
    -- "smoke", "rifle_grenade", "mortar", "bombing", "supply_drop", ...). False when it can't.
    function G.replace(name, side, g)
      if type(g) == "string" then g = G.byId[g] end
      local spec = REPLACES[name]
      if not spec then
        local names = {}
        for k in pairs(REPLACES) do names[#names + 1] = k end
        table.sort(names)
        warn("replace: the game has no ordnance called " .. tostring(name) .. " (" .. table.concat(names, ", ") .. ")")
        return false
      end
      if type(g) ~= "table" then
        warn("replace " .. name .. ": no such ordnance")
        return false
      end
      if not spec.kinds[g.kind] then
        local kinds = {}
        for k in pairs(spec.kinds) do kinds[#kinds + 1] = k end
        warn("ordnance " .. g.id .. " is " .. g.kind .. "; " .. name .. " takes kind " .. table.concat(kinds, " or "))
        return false
      end
      if side ~= "allied" and side ~= "axis" and side ~= "both" then
        warn("replace " .. name .. ": the side is \"allied\", \"axis\" or \"both\"")
        return false
      end
      local list = G[spec.list]
      if spec.throw then
        list[name] = list[name] or {}
        list = list[name]
      end
      if side == "both" then
        list.allied, list.axis = g, g
      else
        list[side] = g
      end
      if G.ready then G.install() end
      return true
    end

    -- The calls from before replace (2.2.0); each is replace with its name.
    function G.swapWith(key, side, g) return G.replace(OLD_KEYS[key] or key, side, g) end
    function G.swapFrag(side, g) return G.replace("frag", side, g) end
    function G.swapRifle(side, g) return G.replace("rifle_grenade", side, g) end
    function G.swapMortar(side, g) return G.replace("mortar", side, g) end
    function G.swapArtillery(side, g) return G.replace("artillery", side, g) end
    function G.swapBombing(side, g) return G.replace("bombing", side, g) end
    function G.swapStrafing(side, g) return G.replace("strafing", side, g) end
    function G.swapDrop(side, g) return G.replace("supply_drop", side, g) end

    local function sound(name, dude, scale)
      local s = _G[name]
      if not (s and s.clone) then return end
      local c = s:clone()
      if type(stepScale) == "function" and dude then c:setVolume(stepScale(dude) / (scale or 1)) end
      c:setPitch((90 + randNbr(10)) / 100)
      c:play()
    end

    local function no(dude)
      sound("neg" .. randNbr(15), dude, 3)
    end

    -- A grenade's own sound, one of its variants (name1, name2, ...) when it has several.
    local function own(g, dude)
      local n = tonumber(g.sounds) or 1
      sound(n > 1 and (g.sound .. randNbr(n)) or g.sound, dude)
    end

    -- A class skill that uses ordnance (QM.Skills calls it): armed, the next click on the map
    -- throws, fires or calls it in.
    function G.arm(dude, g, skill)
      if dude.health > 10 then
        if (dude["skill" .. skill .. "Timer"] or 0) <= 0 then
          mousePrompt = g.prompt
          mousePrompter = specID
          mousePromptLock = 1
          G.armedSlot = skill
          if g.kind == "rifle" then
            -- As the game's rifle grenade skill: the soldier raises his rifle.
            dude.state, dude.aim = "aim", 1
            own(g, dude)
          elseif g.kind == "launcher" then
            -- As the game's bazooka skill: the soldier shoulders the launcher, in its own pose
            -- where it has one (QM.Art draws <pose>_bazooka, then <pose>_bazookaFired), and
            -- holding it (QM.Art draws the launcher's own image where a frame has a hold point).
            dude.state, dude.aim = "bazooka", 1
            dude.qmPose = g.pose
            dude.qmHeld = g.id
            own(g, dude)
          end
        else
          no(dude)
        end
      end
      return true
    end

    local function hasKind(kind)
      for _, g in pairs(G.byId) do
        if g.kind == kind then return true end
      end
      return false
    end
    local function hasRifle() return hasKind("rifle") end

    -- Flies flat, as the game's rifle grenade: a rifle grenade and a launcher's round.
    function G.flat(g)
      return g ~= nil and (g.kind == "rifle" or g.kind == "launcher")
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

    -- After love.load (and again when something is registered later): the wraps the
    -- registered ordnance and skills need, each once.
    function G.install()
      G.ready = true
      if not G.scalesInstalled and next(G.byId) ~= nil then
        G.scalesInstalled = true
        -- The game's grenade effects (molotovBlast, smokeBlast) and a grenade on a wall set their
        -- loudness by the last decal on the map, and with none on it they stop the game. Then the
        -- sound is as loud as in the middle of the screen.
        for _, name in ipairs({ "exploScale", "stepScale" }) do
          if type(rawget(_G, name)) == "function" then
            wrap_game(name, function(game) return function(at, ...)
              return game(at or { x = player.screenx + 640, y = player.screeny + 360 }, ...)
            end end)
          end
        end
      end
      if not G.queueInstalled and (hasKind("artillery") or hasKind("airstrike") or hasKind("drop") or hasKind("lands")
        or hasKind("mortar")) then
        G.queueInstalled = true
        if type(delayUpdate) == "function" then
          wrap_game("delayUpdate", function(game) return function(dt, ...)
            pcall(G.tick, dt)
            local mine = G.queuedNow(dt)
            local r = { game(dt, ...) }
            for _, a in ipairs(mine) do a.action = "createExplosion" end
            return (table.unpack or unpack)(r)
          end end)
        else
          warn("the game has no delayUpdate; what is called in never comes")
        end
        if type(mapReset) == "function" then
          wrap_game("mapReset", function(game) return function(...)
            G.queue, G.landing = {}, {}
            if _G.QM.Air and _G.QM.Air.reset then _G.QM.Air.reset() end
            return game(...)
          end end)
        end
      end
      if not G.airInstalled and hasKind("airstrike") then
        G.airInstalled = true
        -- The side's bombing runs (the Allies' bomber, the Axis Stukas) and strafing runs (the
        -- Allies' fighters and P-47s, the Axis fighters): every hit, queued or set off at once,
        -- is the swap's explosion.
        local runs = {
          alliedBomb = { "allied", "bombSwaps" }, stukaStrafe = { "axis", "bombSwaps" },
          alliedStrafe = { "allied", "strafeSwaps" }, p47Strafing = { "allied", "strafeSwaps" },
          axisStrafe = { "axis", "strafeSwaps" },
        }
        for name, run in pairs(runs) do
          if type(rawget(_G, name)) == "function" then
            wrap_game(name, function(game) return function(...)
              local g = G[run[2]][run[1]]
              if not g or type(createExplosion) ~= "function" then return game(...) end
              local list = player.delayedAction
              local n = #list
              local real = createExplosion
              createExplosion = function(tag, x, y, dad) return G.explode(g, real, g.explosion, x, y, dad) end
              local r = { pcall(game, ...) }
              createExplosion = real
              for i = n + 1, #list do
                local a = list[i]
                if a and a.action == "createExplosion" then
                  a.arg1 = g.explosion
                  G.markQueued(a, g)
                end
              end
              if not r[1] then error(r[2], 0) end
              return (table.unpack or unpack)(r, 2)
            end end)
          end
        end
      end
      if not G.dropInstalled and hasKind("drop") then
        G.dropInstalled = true
        for _, name in ipairs({ "cargoCratezButton", "cargoCrateOpening" }) do
          if type(rawget(_G, name)) == "function" then
            wrap_game(name, function(game) return function(...)
              return G.openWith(game, ...)
            end end)
          end
        end
      end
      if not G.artyInstalled and hasKind("artillery") then
        G.artyInstalled = true
        -- The game's barrages queue their shells' createExplosion("artyExplosion") in these;
        -- a side's swap changes the explosion.
        for name, side in pairs({ alliedArtyIncoming = "allied", germanArtyIncoming = "axis" }) do
          if type(rawget(_G, name)) == "function" then
            wrap_game(name, function(game) return function(...)
              local list = player.delayedAction
              local n = #list
              local r = { game(...) }
              local g = G.artySwaps[side]
              local a = list[#list]
              if g and #list > n and a and a.action == "createExplosion" and a.arg1 == "artyExplosion" then
                a.arg1 = g.explosion
                G.markQueued(a, g)
              end
              return (table.unpack or unpack)(r)
            end end)
          end
        end
      end
      -- The game's throw functions (loot, and the AI): the game still counts the grenade, gives
      -- the loot and plays the throw; a side's stand-in flies in place of what it threw.
      G.throwInstalled = G.throwInstalled or {}
      for name, per in pairs(G.throwSwaps) do
        local fn = G.THROWS[name]
        if fn and next(per) and not G.throwInstalled[fn] and type(rawget(_G, fn)) == "function" then
          G.throwInstalled[fn] = true
          wrap_game(fn, function(game) return function(i, gear, x, y, ...)
            local dude = player.deployedTroops[i]
            local g = type(dude) == "table" and per[dude.faction] or nil
            if not g then return game(i, gear, x, y, ...) end
            local list = player.particles
            local n = #list
            local r = { game(i, gear, x, y, ...) }
            while #list > n do table.remove(list) end
            if G.flat(g) then G.launchFlat(dude, g, x, y) else G.launch(dude, g, x, y) end
            local events = _G.QM.Events
            if events and events.emit then events.emit("ordnance_fired", g.id, dude) end
            return (table.unpack or unpack)(r)
          end end)
        end
      end
      if not G.rifleInstalled and hasRifle() and type(rifling) == "function" then
        -- The game's delayed actions call _G["rifling"], the player's click rifling(...): both
        -- come here. A side's swap tags the rifle grenade the game just fired.
        wrap_game("rifling", function(game)
          G.gameRifling = game
          return function(dude, x, y, ...)
            local g = type(dude) == "table" and G.rifleSwaps[dude.faction] or nil
            return G.fireWith(game, g, dude, x, y, ...)
          end
        end)
        G.rifleInstalled = true
      end
      local S = _G.QM.Skills
      if S and S.install then S.install() end
    end

    -- The game's rifling fires a rifle grenade (when the soldier still aims); g, when given,
    -- is the one it becomes: its sprite, and its explosion where it lands.
    function G.fireWith(game, g, dude, x, y, ...)
      local ax, ay = x, y
      local share = g and type(dude) == "table" and G.scatterOf(g, dude)
      if share then x, y = G.scattered(dude, share, x, y) end
      local list = player.particles
      local n = #list
      local r = { game(dude, x, y, ...) }
      local part = list[#list]
      if g and #list > n and part and part.typez == "rifleGrenade" then
        local img = _G[g.sprite]
        if img and img.getWidth then
          part.sprite = g.sprite
          part.xoffset, part.yoffset = img:getWidth() / 2, img:getHeight() / 2
        elseif not g.warned then
          warn("ordnance " .. g.id .. ": there is no image " .. g.sprite .. "; it flies as the game's rifle grenade")
          g.warned = true
        end
        part.qmOrdnance = g.id
        if g.speed then part.velocity = g.speed end
        G.walls(part, g, dude)
        if g.guided then
          part.qmBy = dude
          G.guide(part, g, dude, ax, ay)
        end
        local events = _G.QM.Events
        if events and events.emit then events.emit("ordnance_fired", g.id, dude) end
      end
      return (table.unpack or unpack)(r)
    end

    -- A class skill's rifle grenade, at the spot clicked: as the game's rifle grenade skill
    -- does it, through the game's rifling (which also starts skill 2's cooldown: put back).
    function G.fire(dude, g, x, y)
      local game = G.gameRifling or rifling
      if type(game) ~= "function" then
        warn("ordnance " .. g.id .. ": the game has no rifling; the rifle grenade is not fired")
        return false
      end
      local keep = dude.skill2Timer
      dude.state, dude.aim = "aim", 1
      G.fireWith(game, g, dude, x, y)
      dude.skill2Timer = keep
      return true
    end

    -- The click after a rifle grenade skill is armed, as the game's (mousePrompt 3) does it.
    local function clickRifle(g, dude, x, y)
      local shot = distanceCheck(dude.x, dude.y, x + player.screenx, y + player.screeny)
      local capable = dude.weapon and (tonumber(dude.weapon.rgCapable) or 0) > 0
      if dude.death ~= 1 and dude.health > 10 and shot < g.range and capable then
        local fudge = math.max(1, 100 - (tonumber(dude.xp) or 0))
        local fx, fy = randNbr(fudge * 2) - fudge, randNbr(fudge * 2) - fudge
        -- Its own scatter instead, when it has one (G.fireWith).
        if G.scatterOf(g, dude) then fx, fy = 0, 0 end
        if G.fire(dude, g, x + player.screenx + fx, y + player.screeny + fy) then
          dude["skill" .. (G.armedSlot or 2) .. "Timer"] = g.cooldown
          dude.actionTimer = 3
        end
      else
        dude.state, dude.aim = "idle", 0
        no(dude)
        if shot >= g.range and player.textCue then
          player.textCue[#player.textCue + 1] = { name = tooFarTxt, x = x + player.screenx, y = y + player.screeny, alpha = 255 }
        end
      end
    end

    -- The click after a launcher skill is armed, as the game's bazooka (mousePrompt 11) does
    -- it: the game's shot (its sound, flash, back-blast, the soldier's pose) without its
    -- rocket, and the ordnance's round in the air in its place. Without its own scatter it
    -- strays as the game's rocket does, more the farther it goes.
    local function clickLauncher(g, dude, x, y)
      local wx, wy = x + player.screenx, y + player.screeny
      local shot = distanceCheck(dude.x, dude.y, wx, wy)
      if dude.death == 1 or dude.health <= 10 or shot >= g.range then
        dude.state, dude.aim = "idle", 0
        no(dude)
        if shot >= g.range and player.textCue then
          player.textCue[#player.textCue + 1] = { name = tooFarTxt, x = wx, y = wy, alpha = 255 }
        end
        return
      end
      local tx, ty = wx, wy
      if not G.scatterOf(g, dude) then
        local d = math.floor(shot / 10)
        if d > 1 then
          tx = tx + (d / 2 - randNbr(d)) * 2
          ty = ty + (d / 2 - randNbr(d)) * 2
        end
      end
      local keep = dude.skill1Timer
      if type(zooking) == "function" then
        local acts = player.delayedAction
        local n = #acts
        zooking(dude, wx, wy)
        for i = #acts, n + 1, -1 do
          if type(acts[i]) == "table" and acts[i].action == "bazookaHit" then table.remove(acts, i) end
        end
        dude.skill1Timer = keep
      else
        dude.rotation = atan2(dude.y - wy, dude.x - wx) + 1.5
        dude.state, dude.aim = "bazookaFired", 0
      end
      G.launchFlat(dude, g, tx, ty)
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_fired", g.id, dude) end
      dude["skill" .. (G.armedSlot or 1) .. "Timer"] = g.cooldown
    end

    local function blocked(fn, dude)
      return type(_G[fn]) == "function" and _G[fn](dude) == true
    end

    -- The click after a mortar skill is armed, as the game's (mousePrompt 4) does it: not
    -- indoors, under a camouflage net or under a tree; then the soldier sets up and fires.
    local function clickMortar(g, dude, x, y)
      local wx, wy = x + player.screenx, y + player.screeny
      local why = blocked("insideBuilding", dude) and "noIndoorTxt" or blocked("underCamNet", dude) and "noCamTxt"
        or blocked("underTree", dude) and "noUnderTreeTxt" or nil
      local far = g.range and distanceCheck(dude.x, dude.y, wx, wy) >= g.range
      if why or far or dude.death == 1 or dude.health <= 10 then
        no(dude)
        if why and type(floatyText) == "function" then floatyText(dude, _G[why]) end
        if far and player.textCue then
          player.textCue[#player.textCue + 1] = { name = tooFarTxt, x = wx, y = wy, alpha = 255 }
        end
        return
      end
      local temp = distanceCheck(dude.x, dude.y, wx, wy) / 8
      local fudge = temp - randNbr(math.max(1, temp * 2))
      dude.targetx, dude.targety = dude.x, dude.y
      dude.state = "mortar1"
      dude.fragx, dude.fragy = wx + fudge, wy + fudge
      dude.stateTimer = randNbr(200) / 100
      own(g, dude)
      sound("mortarTalk" .. randNbr(5), dude)
      dude["skill" .. (G.armedSlot or 3) .. "Timer"] = g.cooldown
      dude.mortar = g.shots
      dude.actionTimer = 3
      dude.qmMortar = g.id
    end

    -- A mortar round leaves (a hook in the game's mortar state machine, after it queued the
    -- round's createExplosion): the soldier's own mortar, or his side's swap, changes it.
    function G.mortarRound(dude, action)
      if type(dude) ~= "table" or type(action) ~= "table" then return false end
      local g = dude.qmMortar and G.byId[dude.qmMortar] or G.mortarSwaps[dude.faction]
      if not g then return false end
      action.arg1 = g.explosion
      G.markQueued(action, g)
      if g.spread ~= 150 and dude.fragx and dude.fragy then
        local s = math.floor(g.spread)
        action.arg2 = dude.fragx + (s > 0 and (randNbr(s * 2) - s) or 0)
        action.arg3 = dude.fragy + (s > 0 and (randNbr(s * 2) - s) or 0)
      end
      -- The game counts the round down after this: the last one ends the soldier's own.
      if dude.qmMortar and (tonumber(dude.mortar) or 0) <= 1 then dude.qmMortar = nil end
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_fired", g.id, dude) end
      return true
    end

    -- An ordnance's explosion: createExplosion (fn, or the game's) with the explosion marked
    -- (qmOrdnance) as the ordnance's. While the game's code runs, G.now says which explosion is
    -- the ordnance's (an explosion it sets off in turn, as a vehicle blowing up, is not), so
    -- vehicle_damage scales what it does to the vehicles. Returns the explosion. One of the
    -- game's grenade effects is the game's function for it, and no explosion.
    function G.explode(g, fn, tag, x, y, dad, ...)
      local effect = X.effects[tag] and not X.defs[tag] and rawget(_G, X.effects[tag])
      if type(effect) == "function" then
        effect(x, y)
        return nil
      end
      fn = fn or createExplosion
      local list = player.explosions
      local n = type(list) == "table" and #list or 0
      local prev = G.now
      G.now = { g = g, at = n + 1 }
      local ok, err = pcall(fn, tag, x, y, dad, ...)
      G.now = prev
      list = player.explosions
      local e = type(list) == "table" and list[n + 1] or nil
      if type(e) == "table" and e.qmOrdnance == nil then e.qmOrdnance = g.id end
      if not ok then error(err, 0) end
      return type(e) == "table" and e or nil
    end

    -- A queued createExplosion of the game's (player.delayedAction) that is now g's: it is
    -- marked, and run through G.explode when it goes off. It keeps the game's action until then,
    -- so a save made meanwhile loads without the mod too.
    function G.markQueued(a, g)
      if type(a) ~= "table" or not g or a.action ~= "createExplosion" then return end
      a.qmOrdnance = g.id
    end

    -- The marked actions due in this step, each under the name that runs it (the game passes an
    -- action only its five arguments); delayUpdate's wrap puts back those the game skips.
    function G.queuedNow(dt)
      local mine = {}
      for _, a in ipairs(player.delayedAction or {}) do
        if type(a) == "table" and a.qmOrdnance and a.action == "createExplosion" and G.byId[a.qmOrdnance]
          and (tonumber(a.timer) or 0) - (tonumber(dt) or 0) <= 0 then
          a.action = "__qm_ord_boom " .. a.qmOrdnance
          mine[#mine + 1] = a
        end
      end
      return mine
    end

    -- The multiplier g's vehicle_damage gives a vehicle: its variant, its tag, its armour
    -- level, then default; nil for none.
    function G.vehicleMultiplier(g, veh)
      local t = type(g) == "table" and g.vehicle_damage
      if type(t) ~= "table" or type(veh) ~= "table" then return nil end
      local m = t[veh.qmVariant or ""] or t[veh.tag or ""] or t["armor_" .. tostring(veh.armor)]
      if m == nil then m = t.default end
      return tonumber(m)
    end

    -- The game rolled what an explosion (e) does to a vehicle: scaled by the vehicle_damage of
    -- the ordnance the explosion is, rounded; as rolled for any other.
    _G.__qm_ord_vehicle_scale = function(e, veh, dam)
      local g
      if type(e) == "table" then
        if e.qmOrdnance then
          g = G.byId[e.qmOrdnance]
        elseif G.now and type(player.explosions) == "table" and player.explosions[G.now.at] == e then
          g = G.now.g
        end
      end
      local m = G.vehicleMultiplier(g, veh)
      if not m then return dam end
      return math.max(0, math.floor((tonumber(dam) or 0) * m + 0.5))
    end

    -- QuarterMaster's own delayed actions, run with the game's (delayUpdate).
    function G.after(seconds, fn)
      G.queue[#G.queue + 1] = { t = seconds, fn = fn }
    end

    function G.tick(dt)
      local due = {}
      for i = #G.queue, 1, -1 do
        local q = G.queue[i]
        q.t = q.t - (tonumber(dt) or 0)
        if q.t <= 0 then
          table.remove(G.queue, i)
          due[#due + 1] = q
        end
      end
      for i = #due, 1, -1 do
        local ok, err = pcall(due[i].fn)
        if not ok then warn("something called in failed: " .. tostring(err)) end
      end
      G.land()
      if _G.QM.Air and _G.QM.Air.update then _G.QM.Air.update(dt) end
    end

    -- A plane flies over, as the game's: kind is the game's plane it starts as; g.plane, when
    -- the game has that image, is what it looks like. The Axis's come from the other side.
    local function flyOver(g, x, kind, y)
      if type(addPlane) ~= "function" or not player.planes then return end
      local part = {}
      local axis = kind == "stukaSprite" or kind == "junkerSprite"
      addPlane(part, kind, axis and x + 1800 or x - 1800, type(__qm_strip) == "function" and __qm_strip(y) or 0, 0)
      -- The game's Allied planes are the default; the Axis's fly their own unless a plane is set.
      local stock = g.plane == "alliedPlaneSprite" or g.plane == "alliedCargoSprite"
      if g.plane and g.plane ~= kind and not (axis and stock) then
        local img = _G[g.plane]
        if img and img.getWidth then
          part.sprite = g.plane
        elseif not g.warnedPlane then
          warn("ordnance " .. g.id .. ": there is no image " .. g.plane .. "; the game's plane flies over")
          g.warnedPlane = true
        end
      end
      table.insert(player.planes, part)
    end

    -- A called-in shot going off: the game's explosion, marked with the ordnance and whose it
    -- is (side: "allied" or "axis"), so code that reads the blast knows.
    local function boom(g, x, y, side)
      local e = G.explode(g, nil, g.explosion, x, y, nil)
      if e then e.qmSide = side or "allied" end
    end

    -- An air strike on (x, y): the plane's sound, the plane, then its shots, each up to
    -- spread from the spot, interval seconds apart (one bomb, as the game's bomber, unless
    -- set otherwise). The Axis's flies as the game's Stuka.
    local function airstrike(g, x, y, side)
      local delay = g.delay or (randNbr(20) + 5)
      local s = math.floor(g.spread)
      local interval = g.interval or (1 / 15)
      if side == "axis" then
        G.after(delay, function()
          sound("stukaSound")
          -- As the game's Stuka: a soldier's warning (the French have their own).
          local first = type(firstGuy) == "function" and player.deployedTroops[firstGuy()]
          if first and first.tag == "french" then sound("frenchPlaneWarn" .. randNbr(2))
          else sound("planeWarn" .. randNbr(8)) end
        end)
        G.after(delay + 1, function() flyOver(g, x, "stukaSprite", y) end)
      else
        G.after(delay, function() sound("alliedPlane" .. randNbr(2)) end)
        G.after(delay + 1, function() flyOver(g, x, "alliedPlaneSprite", y) end)
      end
      for i = 1, g.shots do
        local hx = x + (s > 0 and (randNbr(s * 2) - s) or 0)
        local hy = y + (s > 0 and (randNbr(s * 2) - s) or 0)
        if type(__qm_h) == "function" and __qm_h() > 720 then hy = __qm_shell(hy) elseif hy > 720 or hy < 0 then hy = randNbr(720) end
        G.after(delay + 2 + (i - 1) * interval, function() boom(g, hx, hy, side) end)
      end
    end

    -- A supply drop on (x, y): the cargo plane, then a parachute that lands as the game's
    -- supply crate; the crate is the drop's from then on.
    local function drop(g, x, y, side)
      local delay = g.delay or (randNbr(10) + 5)
      G.after(delay, function() flyOver(g, x, side == "axis" and "junkerSprite" or "alliedCargoSprite", y) end)
      G.after(delay + 2, function()
        local part = {}
        addParticle(part, "parachute", x, y, 0)
        table.insert(player.topParticles, part)
        -- The game's crate takes the parachute's faction as its item count.
        part.faction = g.shots
        part.qmDrop = g.id
        local img = g.sprite and _G[g.sprite]
        if img and img.getWidth then
          part.sprite = g.sprite
          part.xoffset, part.yoffset = img:getWidth() / 2, img:getHeight() / 2
        end
        G.landing[#G.landing + 1] = part
        sound("paraDrop")
      end)
    end

    -- A parachute that landed: the game put its crate where it was.
    function G.land()
      if #G.landing == 0 then return end
      local falling = {}
      for _, p in ipairs(player.topParticles or {}) do falling[p] = true end
      for i = #G.landing, 1, -1 do
        local part = G.landing[i]
        if not falling[part] then
          table.remove(G.landing, i)
          for _, l in ipairs(player.lootables or {}) do
            if l.name == "cargoCrate" and not l.qmDrop and l.x == part.x and l.y == part.y then
              l.qmDrop = part.qmDrop
              break
            end
          end
        end
      end
    end

    -- A supply crate is opened (the player's button, or a soldier's own): a drop's crate, or
    -- the Allies' own when a drop stands in for them, holds what the drop says.
    function G.openWith(game, ...)
      -- One opening at a time: a crate function calling the other is the same opening.
      if G.opening then return game(...) end
      local held = {}
      for _, l in ipairs(player.lootables or {}) do
        if l.name == "cargoCrate" then
          local g = (l.qmDrop and G.byId[l.qmDrop]) or G.dropSwaps.allied
          if g and (g.contents or g.on_open) then
            held[l] = { g = g, argument = l.argument }
            if g.contents then l.argument = 0 end
          end
        end
      end
      if next(held) == nil then return game(...) end
      G.opening = true
      local r = { pcall(game, ...) }
      G.opening = false
      local still = {}
      for _, l in ipairs(player.lootables or {}) do still[l] = true end
      local soldier = (...)
      for l, h in pairs(held) do
        if still[l] then
          l.argument = h.argument
        else
          local ok, err = pcall(G.opened, h.g, l, h.argument, soldier)
          if not ok then warn("ordnance " .. h.g.id .. ": its crate failed: " .. tostring(err)) end
        end
      end
      if not r[1] then error(r[2], 0) end
      return (table.unpack or unpack)(r, 2)
    end

    -- What a crate holds, laid out around it as the game lays out its own.
    function G.opened(g, crate, amount, soldier)
      if g.contents then
        local n = crate.qmDrop and g.shots or (tonumber(amount) or g.shots)
        for _ = 1, n do
          local name = g.contents[randNbr(#g.contents)]
          -- As the game does: "loot_ammo" is one of its special ammo kinds.
          if name == "loot_ammo" and type(ammoLoot) == "table" and #ammoLoot > 0 then
            name = ammoLoot[randNbr(#ammoLoot)]
          end
          local item = { name = name, x = crate.x + (randNbr(100) - 50), y = crate.y + (randNbr(100) - 50),
            flagged = 1, faction = "allied", argument = "", size = 10, life = 60,
            rotation = math.rad(randNbr(360)) }
          if name == "loot_boysRifle" then item.argument = 10 end
          player.lootables[#player.lootables + 1] = item
          if type(screenSanity) == "function" then screenSanity(item) end
        end
      end
      if g.on_open then
        local ok, err = pcall(g.on_open, crate.x, crate.y, soldier)
        if not ok then warn("ordnance " .. g.id .. ": on_open failed: " .. tostring(err)) end
      end
    end

    -- Something called in on (x, y): an artillery barrage, an air strike or a supply drop.
    -- dude, when given, is who called it; side, whose it is ("allied", the default, or "axis").
    function G.callIn(g, x, y, dude, side)
      if type(g) == "string" then g = G.byId[g] end
      local guidedIn = g and g.guided and (g.kind == "thrown" or G.flat(g))
      if not g or not (guidedIn or (KINDS[g.kind] or {}).called) then
        warn("callIn needs artillery, an air strike, a drop, a drone, an aircraft or a guided round")
        return false
      end
      -- A battle condition may refuse this kind of call-in for this side.
      local C = _G.QM.Conditions
      local kind = C and C.ORDNANCE_KINDS and C.ORDNANCE_KINDS[g.kind]
      local refused = kind and C.refuses and C.refuses(kind, side or "allied")
      if refused then
        C.refuse(kind)
        return false
      end
      if not G.queueInstalled then G.install() end
      if guidedIn then
        G.fireIn(g, x, y, side)
      elseif g.kind == "loiter" then
        G.loiterIn(g, x, y, side)
      elseif g.kind == "lands" then
        _G.QM.Air.call(g, x, y, side)
      elseif g.kind == "artillery" then
        G.barrage(g, x, y, side)
      elseif g.kind == "airstrike" then
        airstrike(g, x, y, side)
      else
        drop(g, x, y, side)
      end
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_fired", g.id, dude, side or "allied") end
      return true
    end

    -- A guided round fired in at x, y from the side's own edge of the screen, as from a drone or
    -- a helicopter out of sight: its shots, one above the other. Returns the rounds.
    function G.fireIn(g, x, y, side)
      side = side or "allied"
      local reach = math.min(900, (tonumber(g.range) or 1000) * 0.9)
      local dir = side == "axis" and 1 or -1
      local launch = G.flat(g) and G.launchFlat or G.launch
      local parts = {}
      for i = 1, math.max(1, math.floor(tonumber(g.shots) or 1)) do
        local from = { x = x + dir * reach * 0.8, y = y - reach * 0.6 + (i - 1) * 40, faction = side,
          xp = 100, health = 100, rotation = 0, qmFiredIn = true }
        from.rotation = atan2(from.y - y, from.x - x) + math.pi / 2
        parts[#parts + 1] = launch(from, g, x, y)
      end
      return parts
    end

    -- An artillery barrage on (x, y), as the game's: the shells walk from the spot by up to
    -- spread each, each one a far shot, its whistle 3 seconds later and its explosion 2
    -- seconds after that.
    function G.barrage(g, x, y, side)
      local delay = g.delay or (randNbr(10) + 5)
      local s = math.floor(g.spread)
      local bx, by = x, y
      for i = 1, g.shots do
        if s > 0 then
          bx = bx + randNbr(s * 2) - s
          by = by + randNbr(s * 2) - s
        end
        if type(__qm_h) == "function" and __qm_h() > 720 then by = __qm_shell(by) elseif by > 720 or by < 0 then by = randNbr(720) end
        local t = delay + i * (g.interval or randNbr(10))
        local sx, sy = bx, by
        G.after(t, function() sound("farShot" .. randNbr(3)) end)
        G.after(t + 3, function() sound("incoming" .. randNbr(8)) end)
        G.after(t + 5, function() boom(g, sx, sy, side) end)
      end
    end

    -- The click after a called-in skill is armed: the radio call, and what it calls in.
    local function clickCalled(g, dude, x, y)
      local wx, wy = x + player.screenx, y + player.screeny
      if dude.death == 1 or dude.health <= 10 or (g.range and distanceCheck(dude.x, dude.y, wx, wy) >= g.range) then
        no(dude)
        return
      end
      own(g, dude)
      if G.callIn(g, wx, wy, dude) then
        dude["skill" .. (G.armedSlot or 3) .. "Timer"] = g.cooldown
      end
    end

    -- The click after the skill is armed: the toss, as the game's frag toss does it.
    function G.click(x, y)
      local g = G.byPrompt[mousePrompt]
      if not g then return false end
      -- A commander ability's call-in (QM.Abilities), armed without a soldier.
      if type(G.onAbilityClick) == "function" and G.onAbilityClick(g, x, y) then return true end
      local idx = convertedId(mousePrompter)
      local dude = idx ~= -1 and player.deployedTroops[idx] or nil
      if dude and g.kind == "rifle" then
        clickRifle(g, dude, x, y)
      elseif dude and g.kind == "launcher" then
        clickLauncher(g, dude, x, y)
      elseif dude and g.kind == "mortar" then
        clickMortar(g, dude, x, y)
      elseif dude and (KINDS[g.kind] or {}).called then
        clickCalled(g, dude, x, y)
      elseif dude then
        sound("fragReady" .. randNbr(14), dude, 2.3)
        dude.targetx, dude.targety = dude.x, dude.y
        dude.actionTimer, dude.stateTimer, dude.state = 3, 3, "idle"
        if dude.death ~= 1 and dude.health > 10 then
          local shot = distanceCheck(dude.x, dude.y, x + player.screenx, y + player.screeny)
          local range = G.reach(g, dude)
          if shot < range and dude.pinned ~= 1 then
            shot = shot / 8
            dude.state = "fragThrow1"
            if G.scatterOf(g, dude) then
              -- Its own scatter, at the throw (G.launch).
              dude.fragx, dude.fragy = x + player.screenx, y + player.screeny
            else
              dude.fragx = x + player.screenx + (randNbr(shot * 2) - shot)
              dude.fragy = y + player.screeny + (randNbr(shot * 2) - shot)
            end
            dude.grenadeType = g.type
            dude.stateTimer, dude.actionTimer, dude.targetPointer = 0.1, 5, 0
            dude["skill" .. (G.armedSlot or 2) .. "Timer"] = g.cooldown
          else
            no(dude)
            if shot >= range and player.textCue then
              player.textCue[#player.textCue + 1] = { name = tooFarTxt, x = x, y = y, alpha = 255 }
            end
          end
        end
      end
      buttoned = 1
      abilityDisplay = 0
      mousePrompter = 0
      specID = -99
      mousePrompt = 0
      G.armedSlot = nil
      return true
    end

    -- How far this soldier throws g: 1.15 times as far with the Slugger perk, as the game's frag.
    function G.reach(g, dude)
      local range = tonumber(g.range)
      if range and g.kind == "thrown" and dude.perks and type(hasPerk) == "function" and hasPerk(dude, 1) then
        range = range * 1.15
      end
      return range
    end

    -- A soldier's throw: one of ours by grenadeType, or a frag a swap stands in for.
    function G.throwFor(i)
      local dude = player.deployedTroops[i]
      if not dude then return false end
      local g = G.byType[dude.grenadeType]
      if not g and dude.grenadeType == 1 then
        g = G.swaps[dude.faction]
        if g then dude.grenadeType = g.type end
      end
      if not g then return false end
      G.throw(i, g, dude.fragx, dude.fragy)
      return true
    end

    -- The throw itself, as the game's throwFrag does it, with the grenade's sprite.
    function G.throw(i, g, x, y)
      local dude = player.deployedTroops[i]
      dude.rotation = math.atan2(dude.y - y, dude.x - x) + 1.5
      G.launch(dude, g, x, y)
      dude.state, dude.aim, dude.stateTimer, dude.actionTimer = "idle", 0, 0.5, 1
      dude.targetPointer, dude.temporaryStop = 0, 1
      if g.uses then dude[g.uses] = (tonumber(dude[g.uses]) or 0) - 1 end
      own(g, dude)
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_fired", g.id, dude) end
    end

    -- How far off a throw of g by this soldier lands, as a share of its distance; nil when g
    -- has no scatter of its own.
    function G.scatterOf(g, dude)
      local s = g and g.scatter
      if type(s) == "number" then return s end
      if type(s) == "table" then
        local xp = math.max(0, math.min(100, tonumber(dude and dude.xp) or 0))
        return s[1] + (s[2] - s[1]) * xp / 100
      end
      return nil
    end

    -- x, y moved off by up to share of the distance on each axis, as the game's skill throw.
    function G.scattered(dude, share, x, y)
      local shot = distanceCheck(dude.x, dude.y, x, y) * share
      if shot < 1 then return x, y end
      local n = math.max(1, math.floor(shot * 2))
      return x + (randNbr(n) - shot), y + (randNbr(n) - shot)
    end

    -- A grenade's walls: how long it flies through them, and where it was thrown from.
    function G.walls(part, g, dude)
      if g.wall_immune then part.wallImmune = math.max(tonumber(part.wallImmune) or 0, g.wall_immune) end
      -- The thrower's wall_pass_bonus (a buff number) goes with the grenade.
      local B = _G.QM and _G.QM.Buffs
      local bonus = B and B.total and type(dude) == "table" and B.total(dude, "wall_pass_bonus") or 0
      if bonus ~= 0 then part.qmWallBonus = bonus end
      if (g.wall_pass or bonus ~= 0) and type(dude) == "table" then part.qmFromX, part.qmFromY = dude.x, dude.y end
    end

    -- The game asks this each frame a flying grenade could meet a wall (inside: it is in a
    -- building's walls): true bounces it off, as the game does. A grenade with wall_pass may
    -- go in, and once in, bounces back in when it meets a wall on the way out. The thrower's
    -- wall_pass_bonus is added to wall_pass (a grenade without wall_pass starts from 0).
    _G.__qm_wall_hit = function(p, inside)
      local g = type(p) == "table" and p.qmOrdnance and G.byId[p.qmOrdnance]
      local bonus = g and tonumber(p.qmWallBonus) or 0
      if not g or (not g.wall_pass and bonus == 0) then return inside end
      if p.qmInside then
        if inside then return false end
        p.qmInside = nil
        return true
      end
      if not inside then return false end
      local chance = (g.wall_pass or 0) + bonus
      if chance > 100 then chance = 100 end
      local r = g.wall_pass_range
      if r and p.qmFromX then
        local d = distanceCheck(p.qmFromX, p.qmFromY, p.x, p.y)
        if d >= r[2] then
          chance = 0
        elseif d > r[1] then
          chance = chance * (r[2] - d) / (r[2] - r[1])
        end
      end
      if chance > 0 and randNbr(100) <= chance then
        p.qmInside = true
        return false
      end
      return true
    end

    -- The grenade in the air, from the soldier towards x, y, no farther than its range.
    function G.launch(dude, g, x, y, lock)
      local ax, ay = x, y
      local share = G.scatterOf(g, dude)
      if share then x, y = G.scattered(dude, share, x, y) end
      local range = G.reach(g, dude)
      if range and range > 0 then
        local dx, dy = x - dude.x, y - dude.y
        local d = math.sqrt(dx * dx + dy * dy)
        if d > range then x, y = dude.x + dx * range / d, dude.y + dy * range / d end
      end
      local part = {}
      addParticle(part, "fragGrenade", dude.x, dude.y, dude.rotation)
      local img = _G[g.sprite]
      if img and img.getWidth then
        part.sprite = g.sprite
        part.xoffset, part.yoffset = img:getWidth() / 2, img:getHeight() / 2
      else
        if not g.warned then
          warn("ordnance " .. g.id .. ": there is no image " .. g.sprite .. "; it flies as a frag")
          g.warned = true
        end
        part.sprite = "frag"
      end
      if g.spin then
        part.spin = g.spin
        -- No spin: it keeps the soldier's facing; the bottom of its image (+Y) leads, as soldier images face.
        if g.spin == 0 then part.innerRotation = part.rotationz end
      end
      if g.impact then part.qmImpact = true end
      if g.speed then part.velocity = g.speed end
      part.qmOrdnance = g.id
      part.qmBy = dude
      table.insert(player.particles, part)
      part.targetx, part.targety = x, y
      part.lob = distanceCheck(part.x, part.y, x, y)
      if (type(insideBunker) == "function" and insideBunker(dude))
        or (type(coveredBuilding) == "function" and coveredBuilding(dude)) then
        part.wallImmune = 0.3
      end
      G.walls(part, g, dude)
      G.guide(part, g, dude, ax, ay, lock)
      return part
    end

    -- A rifle grenade in the air, flat, as the game's (its rifleGrenade particle, which the
    -- rifle-grenade hooks set off as the ordnance), from the soldier towards x, y.
    function G.launchFlat(dude, g, x, y, lock)
      local ax, ay = x, y
      local share = G.scatterOf(g, dude)
      if share then x, y = G.scattered(dude, share, x, y) end
      local range = tonumber(g.range)
      if range and range > 0 then
        local dx, dy = x - dude.x, y - dude.y
        local d = math.sqrt(dx * dx + dy * dy)
        if d > range then x, y = dude.x + dx * range / d, dude.y + dy * range / d end
      end
      local part = {}
      addParticle(part, "rifleGrenade", dude.x, dude.y, dude.rotation)
      table.insert(player.particles, part)
      part.targetx, part.targety = x, y
      part.lob = distanceCheck(dude.x, dude.y, x, y)
      local img = g.sprite and _G[g.sprite]
      if img and img.getWidth then
        part.sprite = g.sprite
        part.xoffset, part.yoffset = img:getWidth() / 2, img:getHeight() / 2
      end
      if (type(insideBunker) == "function" and insideBunker(dude))
        or (type(coveredBuilding) == "function" and coveredBuilding(dude)) then
        part.wallImmune = 0.4
      end
      if g.speed then part.velocity = g.speed end
      part.qmOrdnance = g.id
      part.qmBy = dude
      G.walls(part, g, dude)
      G.guide(part, g, dude, ax, ay, lock)
      return part
    end

    -- A guided round as it leaves: where it was aimed (before any scatter), its target when
    -- it was fired at one it goes for, its heading, and a fuse long enough to turn. A thrown
    -- one goes off where it meets its target, as an impact grenade (a rifle one does anyway).
    function G.guide(part, g, dude, x, y, lock)
      local gd = g.guided
      if not gd then return end
      part.qmGuided = true
      part.qmMarkX, part.qmMarkY = x, y
      local side = type(dude) == "table" and dude.faction or nil
      if lock and G.isTarget(lock, gd.targets, side) then part.qmLock = lock end
      part.qmHeading = atan2((part.targety or y) - part.y, (part.targetx or x) - part.x)
      if g.kind == "thrown" then part.qmImpact = true end
      local v = math.max(1, tonumber(part.velocity) or 500)
      local flight = (tonumber(part.lob) or 0) / v
      part.lifeSpan = math.max(tonumber(part.lifeSpan) or 4, 2 * flight + 1)
    end

    -- The grenade went off: its explosion, or the mod's own code. The explosion knows who
    -- fired it (the game's glancing blows ask whether he was behind the vehicle).
    function G.blast(particle, x, y)
      local g = particle and particle.qmOrdnance and G.byId[particle.qmOrdnance]
      if not g then return false end
      -- A drone flown home, or a dropper shot down (it has no warhead): no explosion.
      local L = particle.qmLoiter
      if L and (L.state == "gone" or (L.state == "down" and g.drops)) then
        if L.state == "down" then addPart("dustCloud", x, y, randNbr(360)) end
        return true
      end
      if type(g.on_blast) == "function" then
        local ok, err = pcall(g.on_blast, x, y, particle)
        if not ok then warn("ordnance " .. g.id .. ": on_blast failed: " .. tostring(err)) end
      elseif X.effects[g.explosion] and type(rawget(_G, X.effects[g.explosion])) == "function" then
        _G[X.effects[g.explosion]](x, y)
      else
        G.explode(g, nil, g.explosion, x, y, particle.qmBy)
      end
      if g.tension then player.tension = g.tension end
      local events = _G.QM.Events
      if events and events.emit then events.emit("ordnance_blast", g.id, x, y) end
      return true
    end
  end
end
