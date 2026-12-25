-- QuarterMaster: the game's drawing layers (QM.Particles, QM.Decals, QM.Draw)
-- A mod's own particle and decal types live on QuarterMaster's lists, updated and drawn by
-- QuarterMaster right after the game's loop of the same layer; every other particle and decal
-- stays on the game's lists, run by the game's code. The game's three draw loops (decals,
-- particles, top particles) are wrapped as they stand, other mods' patches inside them kept,
-- so a performance mod can run the same loop over the part it wants drawn (on screen, or onto
-- its own canvas) instead of replacing it.
--   QM.Particles.register(typez, def)   def.setup(p, x, y, rotation) fills a new one (every
--     field has a neutral value first), def.update(p, dt), def.draw(p, image), def.on_death(p),
--     def.top (spawned on the top layer), def.live (never baked), def.broom = false (the broom
--     leaves it). The image is _G[p.sprite] (p.sprite = typez unless setup changes it).
--   QM.Particles.spawn(typez, x, y, rotation[, top])  a registered type on QuarterMaster's
--     list, any other through the game's addParticle onto the game's; returns it
--   QM.Particles.list([top])  QuarterMaster's list;  QM.Particles.isRegistered(typez)
--   QM.Particles.live(typez)  never bake this type (a game type too);  isLive(p)
--   QM.Decals.register(name, def)  def.image (an image or a global image's name; else _G[name]),
--     def.draw(d), def.live, def.broom = false
--   QM.Decals.add(name, x, y, rotation, size[, fields])  on QuarterMaster's list; returns it
--   QM.Decals.remove(d), QM.Decals.list(), QM.Decals.live(name), isLive(d)
--   QM.Decals.changed()  a decal looks different now: QM.Draw.version.decals goes up
--   QM.Draw.take(layer, fn[, owner[, opts]])  fn(list, draw, layer, pass) draws the layer in its
--     place: draw(sub_list) runs the game's loop over it, pass(sub_list) hands it to the next
--     mod that took the layer (the game's loop after the last). Layers: "decals",
--     "particles", "top_particles" (the game's loops) and "mod_decals", "mod_particles",
--     "mod_top_particles" (QuarterMaster's). The last to take it is first; with
--     opts.whole = true it goes before those without, for one that needs the whole list (a
--     baker). One that errors is dropped. "soldiers", "animals", "vehicles" and "planes" are the
--     game's loops too (feature draw_layers); QuarterMaster has no list of its own beside them.
--   QM.Draw.run(layer, list)  the game's loop of one of those four over list once more, later in
--     the same frame; false when the loop has not come yet, or outside the battle's drawing
--   QM.Draw.at(place, fn[, owner])  fn() each frame of a battle, in map positions: "sky" is over
--     the roofs and trees and under the top particles, weather and night, "lights" over those
--     and under the game's texts. An owner has one a place. One that errors is dropped
--   QM.Draw.off(owner)  takes an owner's places away
--   QM.Draw.release(layer[, owner]), QM.Draw.taken(layer[, owner]), QM.Draw.hooked(layer)
--   QM.Draw.reach(layer, px)  something in the layer draws up to px beyond its image: a
--     taker culling or baking leaves that much room (QM.Draw.pad[layer])
-- A registered type whose own code errors is dropped with a line in the log: what it had on
-- the lists goes, and spawning or adding more does nothing.
-- QuarterMaster's lists are the battle's (player.qmDeco, player.qmParticles,
-- player.qmTopParticles): saved with it, emptied with the map, swept by the broom, moved with
-- Mazocore's world.
do
  _G.QM = _G.QM or {}
  if not _G.QM.Draw then
    local D = { takers = {}, pad = {}, version = { decals = 0 }, hooks = {}, all = {}, drawn = {},
      places = { sky = {}, lights = {} } }
    local P = { defs = {}, live_types = {}, broken = {} }
    local C = { defs = {}, live_names = {}, broken = {} }
    _G.QM.Draw, _G.QM.Particles, _G.QM.Decals = D, P, C
    local abs, sin, cos, min = math.abs, math.sin, math.cos, math.min

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Draw", tostring(msg)) else print("[QM][Draw] " .. tostring(msg)) end end
    local function player_() local p = rawget(_G, "player") return type(p) == "table" and p or nil end
    local function own(field, make)
      local p = player_()
      if not p then return nil end
      if make and type(p[field]) ~= "table" then p[field] = {} end
      return type(p[field]) == "table" and p[field] or nil
    end

    D.LAYERS = { decals = "deco", particles = "particles", top_particles = "topParticles",
      mod_decals = "qmDeco", mod_particles = "qmParticles", mod_top_particles = "qmTopParticles",
      soldiers = "deployedTroops", animals = "neutrals", vehicles = "deployedVehicles", planes = "planes" }
    -- The layers QM.Draw.run can draw again.
    local AGAIN = { soldiers = true, animals = true, vehicles = true, planes = true }
    for k in pairs(D.LAYERS) do D.pad[k] = 0 end

    function D.take(layer, fn, owner, opts)
      if not D.LAYERS[layer] then warn("take: no layer " .. tostring(layer)) return false end
      if type(fn) ~= "function" then warn("take: a function is needed") return false end
      D.release(layer, owner or false)
      local chain = D.takers[layer] or {}
      D.takers[layer] = chain
      local t = { fn = fn, owner = owner, whole = type(opts) == "table" and opts.whole == true }
      local at = 1
      if not t.whole then while chain[at] and chain[at].whole do at = at + 1 end end
      table.insert(chain, at, t)
      if AGAIN[layer] then D.watch() end
      return true
    end
    -- Without an owner, every taker; owner false: those that gave none.
    function D.release(layer, owner)
      local chain = D.takers[layer]
      for i = chain and #chain or 0, 1, -1 do
        if owner == nil or chain[i].owner == (owner or nil) then table.remove(chain, i) end
      end
      if chain and #chain == 0 then D.takers[layer] = nil end
    end
    function D.taken(layer, owner)
      for _, t in ipairs(D.takers[layer] or {}) do
        if owner == nil or t.owner == owner then return t.owner or true end
      end
    end
    function D.hooked(layer) return D.hooks[layer] == true end
    function D.reach(layer, px)
      px = tonumber(px)
      if D.pad[layer] and px and px > D.pad[layer] then D.pad[layer] = px end
    end

    -- Drawing QuarterMaster's own lists.
    local function image_of(v)
      if type(v) == "string" then v = rawget(_G, v) end
      return (type(v) == "userdata" or type(v) == "table") and v or nil
    end
    -- A registered type's own code failed: the type is dropped, and said once.
    local function break_type(set, kind, name, what, err)
      if set.broken[name] then return end
      set.broken[name], set.defs[name] = true, nil
      warn(kind .. " " .. tostring(name) .. ": its " .. what .. " failed and the type is dropped: " .. tostring(err))
    end
    -- f over the list; what breaks at one item is reported and the rest go on. The graphics
    -- state is put back as it was, whatever the failed code left.
    local function each(list, f, broke)
      local g = love.graphics
      local depth = g.getStackDepth and g.getStackDepth()
      if depth then g.push("all") end
      local i, n = 1, #list
      local function go() while i <= n do f(list[i], g) i = i + 1 end end
      while i <= n do
        local ok, err = pcall(go)
        if not ok then
          broke(list[i], err)
          i = i + 1
          if depth then
            while g.getStackDepth() > depth do g.pop() end
            g.push("all")
          end
        end
      end
      if depth then g.pop() end
    end
    local function draw_decal(d, g)
      if C.broken[d.name] then return end
      local def = C.defs[d.name]
      if def and def.draw then return def.draw(d) end
      local img = image_of(def and def.image or d.name)
      if img then
        local s = (tonumber(d.size) or 10) / 10
        g.draw(img, d.x, d.y, d.rotation or 0, s, s, img:getWidth() / 2, img:getHeight() / 2)
      end
    end
    local function draw_decals(list)
      each(list, draw_decal, function(d, err) break_type(C, "decal", type(d) == "table" and d.name, "drawing", err) end)
    end
    local function draw_particle(p, g)
      if P.broken[p.typez] then return end
      local img = image_of(p.sprite)
      local a = tonumber(p.alpha) or 255
      if love.math and love.math.colorFromBytes then g.setColor(love.math.colorFromBytes(255, 255, 255, a)) else g.setColor(1, 1, 1, a / 255) end
      local def = P.defs[p.typez]
      if def and def.draw then def.draw(p, img)
      elseif img then
        g.draw(img, p.x, p.y, p.innerRotation or 0, p.scale or 1, p.scale or 1, p.xoffset or 0, p.yoffset or 0)
      end
    end
    local function draw_particles(list)
      each(list, draw_particle, function(p, err) break_type(P, "particle", type(p) == "table" and p.typez, "drawing", err) end)
      love.graphics.setColor(1, 1, 1, 1)
    end
    local OWN_DRAW = { mod_decals = draw_decals, mod_particles = draw_particles, mod_top_particles = draw_particles }

    -- The layer's takers in turn, from the i-th; after the last, the loop itself. An error in the
    -- loop is the game's (or a patch's in it), not the taker's that ran it.
    local function run(layer, list, draw, i)
      local chain = D.takers[layer]
      local t = chain and chain[i or 1]
      if not t then return draw(list) end
      local inner, passed
      local g = love.graphics
      local depth, canvas = g.getStackDepth and g.getStackDepth(), g.getCanvas and g.getCanvas()
      local function guarded(f, ...)
        local ok, err = pcall(f, ...)
        if not ok then inner = { err } error(err, 0) end
      end
      local function pass(sub)
        passed = true
        for k, x in ipairs(D.takers[layer] or {}) do
          if x == t then return guarded(run, layer, sub or list, draw, k + 1) end
        end
      end
      local ok, err = pcall(t.fn, list, function(sub) return guarded(draw, sub or list) end, layer, pass)
      if ok then return end
      -- What stopped halfway may have left its canvas on, and the game can't show a frame then.
      if depth then while g.getStackDepth() > depth do g.pop() end end
      if g.setCanvas then g.setCanvas(canvas) g.setShader() g.setScissor() g.setBlendMode("alpha") end
      if inner then error(inner[1], 0) end
      warn(layer .. ": " .. tostring(t.owner) .. "'s drawing failed and is dropped: " .. tostring(err))
      if not passed then pass(list) end
      for k, x in ipairs(D.takers[layer] or {}) do
        if x == t then table.remove(D.takers[layer], k) break end
      end
      if D.takers[layer] and #D.takers[layer] == 0 then D.takers[layer] = nil end
    end

    -- The game's loop over any list: the list stands in for the game's own while it runs, and
    -- D.all[layer] is the game's then. D.drawn.vehicles is every vehicle drawn this frame, once.
    local loops = {}
    local in_frame = false
    local game_draw = {}
    local function note(layer, list)
      local drawn = D.drawn[layer]
      for _, x in ipairs(drawn and list or {}) do
        if not drawn[x] then drawn[x] = true drawn[#drawn + 1] = x end
      end
    end
    for _, layer in ipairs({ "decals", "particles", "top_particles", "soldiers", "animals", "vehicles", "planes" }) do
      local field = D.LAYERS[layer]
      game_draw[layer] = function(list)
        local loop, p = loops[layer], player_()
        if not loop or not p then return end
        local mine = p[field]
        note(layer, list or mine)
        if list == nil or list == mine then return loop() end
        local all = D.all[layer]
        D.all[layer], p[field] = all or mine, list
        local ok, err = pcall(loop)
        D.all[layer], p[field] = all, mine
        if not ok then error(err, 0) end
      end
    end

    -- Called by the hooks in drawState0 in place of each loop, with the loop as it stands.
    function __qm_layer(layer, loop)
      D.hooks[layer] = true
      loops[layer] = loop
      local p = player_()
      if in_frame and layer == "vehicles" then D.drawn.vehicles = {} end
      run(layer, p and p[D.LAYERS[layer]] or {}, game_draw[layer])
      if in_frame and AGAIN[layer] then return end
      loops[layer] = nil
      local mod = "mod_" .. layer
      local l = p and p[D.LAYERS[mod]]
      -- With nothing on it, the layer is still its takers'.
      if type(l) == "table" and #l > 0 or OWN_DRAW[mod] and D.takers[mod] then
        love.graphics.setColor(1, 1, 1, 1)
        run(mod, l or {}, OWN_DRAW[mod])
      end
    end

    -- Whether a soldier in the loop is the one the pointer would recruit: index counts in the
    -- game's own list, whatever list the loop runs over.
    function __qm_recruit(soldier, index)
      local p = player_()
      return index ~= nil and p ~= nil and (D.all.soldiers or p.deployedTroops)[index] == soldier
    end

    -- A soldier's place in the game's own list, whatever list the loop runs over.
    function __qm_troop_index(soldier, index)
      for i, d in ipairs(D.all.soldiers or {}) do
        if d == soldier then return i end
      end
      return index
    end

    local function plain()
      local g = love.graphics
      g.setColor(1, 1, 1, 1)
      g.setBlendMode("alpha")
      g.setShader()
    end
    function D.run(layer, list)
      if not AGAIN[layer] then warn("run: no layer " .. tostring(layer) .. " to draw again") return false end
      D.watch()
      if not in_frame or not loops[layer] then return false end
      if type(list) ~= "table" then list = player_()[D.LAYERS[layer]] end
      plain()
      game_draw[layer](list)
      plain()
      -- The vehicles' top parts were drawn already: these get theirs now.
      if layer == "vehicles" and D.drawn.tops then
        __qm_veh_parts_top(list)
        plain()
      end
      return true
    end

    function D.at(place, fn, owner)
      local list = D.places[place]
      if not list then warn("at: no place " .. tostring(place)) return false end
      if type(fn) ~= "function" then warn("at: a function is needed") return false end
      for i = #list, 1, -1 do if owner ~= nil and list[i].owner == owner then table.remove(list, i) end end
      list[#list + 1] = { fn = fn, owner = owner }
      return true
    end
    function D.off(owner)
      local n = 0
      for _, list in pairs(D.places) do
        for i = #list, 1, -1 do if list[i].owner == owner then table.remove(list, i) n = n + 1 end end
      end
      return n
    end
    -- Called by the hooks in drawState0 at each place.
    function __qm_place(place)
      local list, g = D.places[place], love.graphics
      local i = 1
      while list[i] do
        local t = list[i]
        local depth = g.getStackDepth()
        g.push("all")
        g.setColor(1, 1, 1, 1)
        local ok, err = pcall(t.fn)
        while g.getStackDepth() > depth do g.pop() end
        if not ok then
          warn(place .. ": " .. tostring(t.owner) .. "'s drawing failed and is dropped: " .. tostring(err))
          for k = #list, 1, -1 do if list[k] == t then table.remove(list, k) end end
        end
        if list[i] == t then i = i + 1 end
      end
    end

    -- Particles ------------------------------------------------------------------------------
    local function baseline(p, typez, x, y, rotation)
      p.scale, p.lob, p.targetRotation, p.trail, p.faction = 1, 0, rotation, "", ""
      p.qmAim = rotation   -- targetRotation while nobody has set another: it goes with rotationz
      p.once, p.bounce, p.bounced, p.walled, p.wallImmune, p.shrink = 0, 0, 0, 0, 0, 0
      p.replaceable, p.bounceAngle, p.waterSplash, p.drift, p.immunity, p.sounded = 0, 0, false, 0, 0, 0
      p.typez, p.sprite, p.velocity, p.rotationz, p.innerRotation, p.spin = typez, typez, 0, rotation, rotation, 0
      p.lifeSpan, p.nextFrame, p.x, p.y, p.drag, p.alpha, p.fade, p.expand = 1, "", x, y, 0, 255, 0, 0
      local img = rawget(_G, typez)
      if type(img) == "userdata" or (type(img) == "table" and img.getWidth) then
        p.xoffset, p.yoffset = img:getWidth() / 2, img:getHeight() / 2
      else
        p.xoffset, p.yoffset = 0, 0
      end
    end
    P.baseline = baseline

    local function fill(p, typez, x, y, rotation)
      local def = P.defs[typez]
      rotation = rotation or 0
      baseline(p, typez, x, y, rotation)
      if def then
        -- The image turns about its middle, whichever sprite setup gives, unless setup sets
        -- the offsets: what it writes is told from what it finds there.
        local found = { xoffset = p.xoffset, yoffset = p.yoffset }
        p.xoffset, p.yoffset = nil, nil
        setmetatable(p, { __index = found })
        local ok, err = pcall(def.setup, p, x, y, rotation)
        setmetatable(p, nil)
        if ok then
          local img = image_of(p.sprite)
          if img and img.getWidth then found.xoffset, found.yoffset = img:getWidth() / 2, img:getHeight() / 2 end
          p.xoffset, p.yoffset = p.xoffset or found.xoffset, p.yoffset or found.yoffset
          return true
        end
        break_type(P, "particle", typez, "setup", err)
        baseline(p, typez, x, y, rotation)
      end
      -- Dropped: over at once, and with a picture the game has, for one on the game's own list.
      p.lifeSpan, p.alpha = 0, 0
      if type(rawget(_G, typez)) ~= "userdata" then p.sprite = "pix1" end
      return false
    end

    -- A registered type made with the game's addParticle gets its setup (it then lives on the
    -- game's list, moved and drawn as the game's).
    local function install_add()
      if P.add_wrapped or type(rawget(_G, "addParticle")) ~= "function" then return end
      P.add_wrapped = true
      local w = rawget(_G, "__qm_wrap")
      local make = function(game) return function(particle, typez, x, y, rotation, ...)
        if (P.defs[typez] or P.broken[typez]) and particle ~= nil then fill(particle, typez, x, y, rotation) return end
        return game(particle, typez, x, y, rotation, ...)
      end end
      if type(w) == "function" then w("addParticle", make) else rawset(_G, "addParticle", make(addParticle)) end
    end

    function P.register(typez, def)
      if type(typez) ~= "string" or typez == "" then warn("Particles.register: a type name is needed") return false end
      if type(def) ~= "table" or type(def.setup) ~= "function" then warn("Particles.register(" .. typez .. "): def.setup must be a function") return false end
      P.defs[typez], P.broken[typez] = def, nil
      if def.live then P.live_types[typez] = true end
      install_add()
      D.use()
      return true
    end
    function P.isRegistered(typez) return P.defs[typez] ~= nil end
    function P.live(typez) P.live_types[typez] = true end
    function P.isLive(p)
      if type(p) ~= "table" then return false end
      local def = P.defs[p.typez]
      return P.live_types[p.typez] == true or (def ~= nil and (def.live or def.update or def.draw or def.on_death) and true or false)
    end
    function P.list(top) return own(top and "qmTopParticles" or "qmParticles", true) or {} end

    function P.spawn(typez, x, y, rotation, top)
      local p = {}
      local def = P.defs[typez]
      if def or P.broken[typez] then
        if not fill(p, typez, x, y, rotation) then return p end
        if top == nil then top = def.top and true or false end
        local l = own(top and "qmTopParticles" or "qmParticles", true)
        if l then l[#l + 1] = p end
        return p
      end
      local add = rawget(_G, "addParticle")
      local pl = player_()
      if type(add) ~= "function" or not pl then return nil end
      add(p, typez, x, y, rotation or 0)
      local l = top and pl.topParticles or pl.particles
      if type(l) == "table" then l[#l + 1] = p end
      return p
    end

    -- The game's top-layer motion (includes/particlesSystem.lua), then the type's own update.
    local function step(p, dt)
      p.lifeSpan = (p.lifeSpan or 0) - dt
      p.innerRotation = (p.innerRotation or 0) + (p.spin or 0) * dt * 60
      p.x = p.x + (p.drift or 0)
      if (p.drag or 0) > 0 and (p.velocity or 0) > 0 then
        p.velocity = p.velocity - p.drag * dt * 60
        if p.velocity <= 0 then p.velocity, p.spin = 0, 0 end
      end
      if (p.fade or 0) > 0 then p.alpha = p.alpha - p.fade * 60 * dt end
      if p.targetRotation == p.qmAim then
        p.targetRotation, p.qmAim = p.rotationz, p.rotationz
      elseif p.targetRotation and p.rotationz and abs(p.targetRotation - p.rotationz) > 0.1 then
        p.rotationz = p.rotationz + (p.targetRotation > p.rotationz and 0.1 or -0.1)
      end
      p.scale = (p.scale or 1) + (p.expand or 0) * dt - (p.shrink or 0) * dt
      if p.scale < 0 then p.scale = 0 end
      local v = p.velocity or 0
      if v ~= 0 then
        p.x = p.x + sin((p.rotationz or 0) + 3.1416) * (v * dt)
        p.y = p.y - cos((p.rotationz or 0) + 3.1416) * (v * dt)
      end
      local def = P.defs[p.typez]
      if def and def.update then def.update(p, dt) end
      if p.lifeSpan < 0 or (p.alpha or 1) <= 0 then
        if def and def.on_death then def.on_death(p) end
        return true
      end
      return false
    end
    P.step = step
    -- Every live one updated, the ended ones taken out in one pass, order kept.
    local function update(list, dt)
      if type(list) ~= "table" then return end
      local i, n, k = 1, #list, 0
      local function go()
        while i <= n do
          local p = list[i]
          if type(p) == "table" and not P.broken[p.typez] and not step(p, dt) then
            k = k + 1
            list[k] = p
          end
          i = i + 1
        end
      end
      while i <= n do
        local ok, err = pcall(go)
        if not ok then
          break_type(P, "particle", list[i].typez, "update", err)
          i = i + 1
        end
      end
      -- What on_death or update spawned on this list came after n: moved up behind the rest.
      local last = #list
      for j = n + 1, last do
        k = k + 1
        list[k] = list[j]
      end
      for j = last, k + 1, -1 do list[j] = nil end
    end
    P.update = update

    -- Decals -------------------------------------------------------------------------------
    function C.register(name, def)
      if type(name) ~= "string" or name == "" then warn("Decals.register: a name is needed") return false end
      if type(def) ~= "table" then def = {} end
      C.defs[name], C.broken[name] = def, nil
      if def.live then C.live_names[name] = true end
      D.use()
      return true
    end
    function C.add(name, x, y, rotation, size, fields)
      if type(name) ~= "string" or tonumber(x) == nil or tonumber(y) == nil then warn("Decals.add: a name, x and y are needed") return nil end
      local d = {}
      if type(fields) == "table" then
        for k, v in pairs(fields) do
          local t = type(v)
          if t == "number" or t == "string" or t == "boolean" then d[k] = v end
        end
      end
      d.name, d.x, d.y, d.rotation, d.size = name, x, y, rotation or 0, size or 10
      local l = own("qmDeco", true)
      if not l then return nil end
      if not C.broken[name] then l[#l + 1] = d end
      D.use()
      return d
    end
    --- The picture a decal is drawn with, for a mod that bakes the layer; nil with its own draw.
    function C.image(d)
      local def = C.defs[d.name]
      if C.broken[d.name] or def and def.draw then return nil end
      return image_of(def and def.image or d.name)
    end
    function C.remove(d)
      local l = own("qmDeco", false)
      if not l then return false end
      for i = #l, 1, -1 do if l[i] == d then table.remove(l, i) C.changed() return true end end
      return false
    end
    function C.list() return own("qmDeco", true) or {} end
    function C.live(name) C.live_names[name] = true end
    function C.isLive(d)
      if type(d) ~= "table" then return false end
      local def = C.defs[d.name]
      return C.live_names[d.name] == true or (def ~= nil and def.live and true or false)
    end
    function C.changed() D.version.decals = D.version.decals + 1 end

    -- The game's update, the broom, a new map and Mazocore's shift ------------------------------
    local function wrap(name, make)
      local w = rawget(_G, "__qm_wrap")
      if type(w) == "function" then return w(name, make) end
      local f = rawget(_G, name)
      if type(f) == "function" then rawset(_G, name, make(f)) end
    end
    -- The loops are kept for QM.Draw.run while the battle is drawn, and never past it: a frame
    -- that failed halfway is let go at the next tick.
    local function forget() in_frame, loops, D.drawn = false, {}, {} end
    function D.watch()
      D.watching = true
      if D.frame_wrapped or type(rawget(_G, "drawState0")) ~= "function" then return end
      D.frame_wrapped = true
      wrap("drawState0", function(game) return function(...)
        forget()
        in_frame = true
        game(...)
        forget()
      end end)
      local E = _G.QM.Events
      if E and type(E.tick) == "function" then
        local tick = E.tick
        E.tick = function(...)
          if in_frame then forget() end
          return tick(...)
        end
      end
    end
    local OWN_LISTS = { "qmDeco", "qmParticles", "qmTopParticles" }
    function D.install()
      if not D.update_wrapped and type(rawget(_G, "particleUpdate")) == "function" then
        D.update_wrapped = true
        local function after(dt, ...)
          local p = player_()
          if p and type(p.qmParticles) == "table" and #p.qmParticles > 0 then update(p.qmParticles, dt) end
          return ...
        end
        wrap("particleUpdate", function(game) return function(dt, ...) return after(dt, game(dt, ...)) end end)
      end
      if not D.top_wrapped and type(rawget(_G, "topParticleUpdate")) == "function" then
        D.top_wrapped = true
        local function after(dt, ...)
          local p = player_()
          if p and type(p.qmTopParticles) == "table" and #p.qmTopParticles > 0 then update(p.qmTopParticles, dt) end
          return ...
        end
        wrap("topParticleUpdate", function(game) return function(dt, ...) return after(dt, game(dt, ...)) end end)
      end
      -- The game's broom sweeps only in Classic, and leaves what is immune.
      if not D.broom_wrapped and type(rawget(_G, "broomerButton")) == "function" then
        D.broom_wrapped = true
        wrap("broomerButton", function(game) return function(...)
          local r = { game(...) }
          local p = player_()
          if p and p.gameType == 1 then
            for _, field in ipairs({ "qmParticles", "qmTopParticles" }) do
              local l = p[field]
              if type(l) == "table" then
                for i = #l, 1, -1 do
                  local def = P.defs[l[i].typez]
                  if l[i].immunity ~= 1 and not (def and def.broom == false) then table.remove(l, i) end
                end
              end
            end
            local l = p.qmDeco
            if type(l) == "table" then
              for i = #l, 1, -1 do
                local def = C.defs[l[i].name]
                if l[i].imunity ~= 1 and not (def and def.broom == false) then table.remove(l, i) end
              end
              C.changed()
            end
          end
          return (rawget(_G, "unpack") or table.unpack)(r)
        end end)
      end
      if not D.reset_wrapped and type(rawget(_G, "mapReset")) == "function" then
        D.reset_wrapped = true
        wrap("mapReset", function(game) return function(...)
          local p = player_()
          if p then for _, f in ipairs(OWN_LISTS) do p[f] = nil end end
          C.changed()
          return game(...)
        end end)
      end
      local origin = package.loaded["includes/worldOrigin"]
      if not D.shift_wrapped and type(origin) == "table" and type(origin.shift) == "function" then
        D.shift_wrapped = true
        local shift = origin.shift
        origin.shift = function(p, delta, ...)
          local moved, amount = shift(p, delta, ...)
          if moved and type(p) == "table" then
            amount = tonumber(amount) or tonumber(delta) or 0
            for _, f in ipairs(OWN_LISTS) do
              for _, e in ipairs(type(p[f]) == "table" and p[f] or {}) do
                if type(e.x) == "number" then e.x = e.x - amount end
              end
            end
            C.changed()
          end
          return moved, amount
        end
      end
    end
    -- Only once a mod uses the layers, or a save holds QuarterMaster's lists: nothing of the
    -- game is wrapped for nothing.
    local function used()
      if next(P.defs) or next(C.defs) then return true end
      local p = player_()
      if not p then return false end
      for _, f in ipairs(OWN_LISTS) do if type(p[f]) == "table" and #p[f] > 0 then return true end end
      return false
    end
    D.wanted = false
    function D.use()
      D.wanted = true
      D.install()
    end
    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function() if D.watching then D.watch() end if D.wanted or used() then D.use() end end, "qm:draw")
      E.on("game_loaded", function() if D.watching then D.watch() end if D.wanted or used() then D.use() end C.changed() end, "qm:draw")
    end
  end
end
