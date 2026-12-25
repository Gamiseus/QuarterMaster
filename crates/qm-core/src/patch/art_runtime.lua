-- QuarterMaster: art for each instance (QM.Art)
-- The game draws a soldier's frame by its unit tag (_G[tag.."_"..state]) and a vehicle's
-- parts the same way (_G[tag.."Body"] ...). QuarterMaster's patches ask __qm_art instead, so
-- one soldier or vehicle can be drawn with images of its own: instance.qmArt names them
-- (<art>_<frame>, <art>Body ...), and each one it lacks is the tag's. The pick is made once
-- and kept on the instance (so in the save); with the mod gone it is drawn as the game's.
--   QM.Art.variant(tag, id, { weight = 1, images = { idle = <image or image name>, ... },
--     where = { steps, sectors, not_in } })   another look for a unit (tag: allied, sarge,
--     para, french, grunt, axis, officer ...); images are its frames
--   QM.Art.base(tag, weight)    how often the unit comes as itself among its variants (0)
--   QM.Art.class_look(class, { images = { ... }, side = "allied", tags = { ... } })   a class's
--     look: every soldier of that class (rifle, medic, gunner ...) on that side, ahead of his
--     unit's look, and it follows him when his class changes; with tags, only on soldiers of
--     those unit tags (allied, sarge, para ...). A class can have a look for some tags and
--     another for the rest: the last one set that fits him is drawn. own_size = true shows
--     each image at its file's pixel size, centred where the unit's own frame is drawn
--   Each frame of a variant or class look is shown at the size of the unit's own frame it
--   stands in for, so art drawn at twice the size works (a frame given by name is left as is).
--   A frame named <pose>_bazooka or <pose>_bazookaFired is a launcher's pose: drawn while the
--   soldier aims and fires a launcher with that pose (soldier.qmPose, set by QM.Ordnance),
--   from his look, his variant or his unit, whichever has it first; the unit's own
--   (<tag>_<pose>_bazooka) is an image global.
--   QM.Art.launcher(id, { image = <image or name>, fired = ..., grip = { x, y } })   a
--     launcher as held, drawn over the soldier while he aims (image) and after the shot
--     (fired) in each frame that has a hold point; id: the game's faust, improved_faust,
--     fliegerfaust, shrek, bazooka, or a launcher round's ordnance id. grip: the pixel of the
--     image held at the hold point (its centre unless set). A faction's [launchers] are
--     drawn in its own soldiers' frames only (keys.owner, its id), ahead of these
--   QM.Art.hold(tag, { bazooka1 = { x, y[, turn] } or false, ... })   a unit's hold points:
--     the pixel of its frame file where the launcher's grip goes, turned by turn degrees.
--     variant and class_look take a hold table too; a variant shares its unit's unless set.
--     A frame with no hold point is drawn as it is (its launcher drawn in), so a mod only opts
--     in frame by frame. <frame>_over, from the same look, is drawn over the launcher
--   A weapon's pose (QM.Weapons: pose = { name = "thrust", attack1 = { ... } }): while a soldier
--     holds it, the frames named <pose>_<state> are drawn where his look, his variant or his unit
--     has them, and the weapon is held as the pose says for that state
--   QM.Art.image(instance, suffix[, soldier]), QM.Art.name(instance, suffix[, soldier])
--   QM.Art.pick(soldier)        his variant now (once; kept as soldier.qmArt)
--   QM.Art.deco(deco, instance, suffix)   a deco (a corpse, a wreck) drawn with the
--     instance's image; deco.qmBase keeps the game's name for a save without the mod, and for
--     the game's rules (which corpses a blast clears and fire chars)
--   A look's deadBBQ frame is its burnt body, whether he burnt to death or his corpse did
do
  _G.QM = _G.QM or {}
  if not _G.QM.Art then
    local A = { units = {}, bases = {}, looks = {}, byArt = {}, launchers = {}, holds = {},
      owned = {}, holdOwner = {} }
    _G.QM.Art = A

    local function warn(msg) if _G.QM.Log then _G.QM.Log.warn("Art", tostring(msg)) else print("[QM][Art] " .. tostring(msg)) end end

    local function random(n)
      local lm = rawget(_G, "love") and love.math
      if lm and lm.random then return lm.random() * n end
      return math.random() * n
    end

    -- An image, or the name of a global image.
    local function image(v)
      if type(v) == "string" then return rawget(_G, v) end
      return v
    end

    -- The unit's own frame an art's frame stands in for: <tag>_<state>, or for a launcher's
    -- pose frame (_<pose>_bazooka) the unit's _bazooka.
    local function unit_frame(tags, frame)
      local alt = frame:match("^_[^_]+(_.+)$")
      for _, t in ipairs(tags or {}) do
        local g = rawget(_G, t .. frame) or (alt and rawget(_G, t .. alt))
        if g ~= nil then return g end
      end
      -- The sergeant and First Div have no burnt body of their own: the game lays down this one.
      return frame == "_deadBBQ" and rawget(_G, "allied_deadBBQ") or nil
    end

    -- An image at its file's pixel size, centred in the box of the unit's own frame.
    local function at_own_size(own, img)
      local S = _G.QM and _G.QM.Sprites
      if not (S and S.setTransform) then return end
      local w, h = S.rawSize(img)
      local gw, gh = own:getWidth(), own:getHeight()
      if w == gw and h == gh then return end
      S.setSize(img, gw, gh)
      S.setTransform(img, { draw_size = { w, h }, offset = { (gw - w) / 2, (gh - h) / 2 } })
    end

    -- Each frame is stored as <art><frame> and shown at the size of the unit's own frame it
    -- stands in for (tags: the units, in order), so art drawn at twice the size works; with
    -- own_size, at its file's.
    local function put(art, images, tags, own_size)
      local n = 0
      local inherit = rawget(_G, "__qm_sprite_inherit")
      for frame, v in pairs(images or {}) do
        local img = image(v)
        if img ~= nil then
          rawset(_G, art .. frame, img)
          n = n + 1
          if type(inherit) == "function" and type(v) ~= "string" then
            local own = unit_frame(tags, frame)
            if own ~= nil and own_size then
              at_own_size(own, img)
            elseif own ~= nil then
              inherit(own, img, art .. frame)
            end
          end
        else
          warn(art .. ": " .. tostring(frame) .. " is not an image; the unit's own is drawn")
        end
      end
      return n
    end
    A.unit_frame = unit_frame

    -- A soldier's frames are <tag>_<state>: a frame given as "idle" is stored as <art>_idle.
    local function frames(images)
      local out = {}
      for k, v in pairs(images or {}) do
        local key = tostring(k)
        if key:sub(1, 1) ~= "_" then key = "_" .. key end
        out[key] = v
      end
      return out
    end

    local function art_name(...)
      return table.concat({ ... }, ":")
    end

    function A.variant(tag, id, keys)
      if type(tag) ~= "string" or type(id) ~= "string" then
        warn("variant: a unit tag and an id") return false
      end
      keys = type(keys) == "table" and keys or {}
      local art = keys.art or art_name("qmart", tag, id)
      local list = A.units[tag] or {}
      A.units[tag] = list
      local v
      for _, o in ipairs(list) do if o.id == id then v = o end end
      if not v then v = { id = id } list[#list + 1] = v end
      v.art = art
      v.weight = tonumber(keys.weight) or 1
      v.where = keys.where
      put(art, frames(keys.images), { tag })
      if keys.hold ~= nil then A.hold(art, keys.hold, keys.owner) end
      A.byArt[art] = v
      return art
    end

    function A.base(tag, weight)
      A.bases[tag] = tonumber(weight)
    end

    -- A.looks[side][class]: the class's looks, { art, tags (a set, or nil: every unit) }, in
    -- the order set; the last that fits a soldier is drawn.
    local function tag_key(set)
      if not set then return "" end
      local list = {}
      for t in pairs(set) do list[#list + 1] = t end
      table.sort(list)
      return table.concat(list, ",")
    end

    function A.class_look(class, keys)
      if type(class) ~= "string" then warn("class_look: a class") return false end
      keys = type(keys) == "table" and keys or {}
      local side = keys.side or "allied"
      local tags
      if type(keys.tags) == "table" and #keys.tags > 0 then
        tags = {}
        for _, t in ipairs(keys.tags) do tags[t] = true end
      end
      local art = keys.art or art_name("qmlook", side, class .. (tags and ("_" .. tag_key(tags):gsub(",", "_")) or ""))
      A.looks[side] = A.looks[side] or {}
      local list = A.looks[side][class] or {}
      A.looks[side][class] = list
      local key = tag_key(tags)
      for i = #list, 1, -1 do
        if tag_key(list[i].tags) == key then
          if list[i].art ~= art then
            warn("class_look " .. class .. (key ~= "" and (" (" .. key .. ")") or "") .. ": set again; the last one is drawn")
          end
          table.remove(list, i)
        end
      end
      list[#list + 1] = { art = art, tags = tags }
      local like = {}
      if type(keys.tags) == "table" then for _, t in ipairs(keys.tags) do like[#like + 1] = t == "tank_crew" and "grunt" or t end end
      like[#like + 1] = side == "axis" and "axis" or "allied"
      put(art, frames(keys.images), like, keys.own_size == true)
      if keys.hold ~= nil then A.hold(art, keys.hold, keys.owner) end
      return art
    end

    -- Where a variant may come, as its where block says (nil: not here, true, "always", or a
    -- weight here). Outside a Campaign only its modes count.
    local function here(v)
      if v.where == nil then return true end
      local W = _G.QM and _G.QM.Where
      if not (W and W.check) then return true end
      return W.check(v.where, nil, true)
    end

    -- The soldier's variant, once: an "always" one first, else by weight (the unit itself by
    -- its base weight). false is the unit's own look.
    -- The unit whose variants a soldier is drawn among: his mark's (soldier.qmUnit, tank_crew)
    -- where it has variants, else his tag's.
    local function unit_of(s)
      local u = s.qmUnit
      if u ~= nil and A.units[u] then return u end
      return s.tag
    end

    function A.pick(s)
      if type(s) ~= "table" then return nil end
      if s.qmArt ~= nil then return s.qmArt end
      local key = unit_of(s)
      local list = A.units[key]
      if not list then return nil end
      local pool, total = {}, 0
      for _, v in ipairs(list) do
        local h = here(v)
        if h == "always" then s.qmArt = v.art return v.art end
        local w = v.weight
        if h == nil then w = 0 elseif type(h) == "number" then w = h end
        if w > 0 then pool[#pool + 1] = { v.art, w } total = total + w end
      end
      local own = A.bases[key] or 0
      if own > 0 then pool[#pool + 1] = { false, own } total = total + own end
      local art = false
      if total > 0 then
        local r = random(total)
        for _, e in ipairs(pool) do
          r = r - e[2]
          if r <= 0 then art = e[1] break end
        end
        if r > 0 then art = pool[#pool][1] end
      end
      s.qmArt = art
      return art
    end

    local function look(s)
      local side = A.looks[s.faction]
      local list = side and type(s.spec) == "string" and side[s.spec]
      if not list then return nil end
      for i = #list, 1, -1 do
        local l = list[i]
        if not l.tags or l.tags[s.tag] or l.tags[s.qmUnit or s.tag] then return l.art end
      end
      return nil
    end

    -- A launcher's pose: while a soldier aims and fires a launcher that has one (QM.Ordnance
    -- sets soldier.qmPose), his bazooka and bazookaFired frames are the pose's
    -- (_<pose>_bazooka, _<pose>_bazookaFired). Drawn in any other state, the pose is over.
    A.POSED = { _bazooka = true, _bazookaFired = true }
    local function posed(s, suffix)
      local p = s.qmPose
      if p == nil then return nil end
      if not A.POSED[suffix] then s.qmPose = nil return nil end
      return "_" .. tostring(p) .. suffix
    end

    -- The image's name as its source (the class look, the instance's art, or the tag, the
    -- game's) and its frame: the name is source .. frame. A pose's frame comes first, from
    -- whichever of the three has it.
    -- A soldier's mark (soldier.qmUnit, a tank's crew): its frames (<mark>_<frame>, a
    -- faction's [units.tank_crew]) come before his tag's.
    local function marked(s, frame)
      local u = s.qmUnit
      if u ~= nil and rawget(_G, u .. frame) ~= nil then return u end
      return nil
    end

    local function source(s, suffix, soldier)
      if soldier then
        local l = look(s)
        local ps = posed(s, suffix)
        local picks = A.units[s.tag] or (s.qmUnit ~= nil and A.units[s.qmUnit])
        if ps then
          if l and rawget(_G, l .. ps) ~= nil then return l, ps end
          local a = s.qmArt
          if a == nil and picks then a = A.pick(s) end
          if a and rawget(_G, a .. ps) ~= nil then return a, ps end
          local u = marked(s, ps)
          if u then return u, ps end
          if rawget(_G, s.tag .. ps) ~= nil then return s.tag, ps end
        end
        if l and rawget(_G, l .. suffix) ~= nil then return l, suffix end
        local a = s.qmArt
        if a == nil and picks then a = A.pick(s) end
        if a and rawget(_G, a .. suffix) ~= nil then return a, suffix end
      else
        local a = s.qmArt
        if a and rawget(_G, a .. suffix) ~= nil then return a, suffix end
      end
      local u = marked(s, suffix)
      if u then return u, suffix end
      return s.tag, suffix
    end

    function A.name(s, suffix, soldier)
      local src, frame = source(s, suffix, soldier)
      return src .. frame
    end

    -- A crewman climbing out of his vehicle (QM.Crews): his bailout frame, from his look, his
    -- variant, his mark or his unit, whichever has it first; nil when none has one.
    local function bailout(s)
      local C = _G.QM.Crews
      if not (C and C.bailing and C.bailing(s)) then return nil end
      return _G[A.name(s, "_bailout", true)]
    end

    -- A weapon's pose (QM.Weapons.of): the frame a soldier holding it is drawn with, or nil. The
    -- game draws attack3 as attack2 and attack4 as attack1, so a pose with those two is whole.
    A.SAME = { _attack3 = "_attack2", _attack4 = "_attack1" }
    local function weapon_pose(s)
      local W = _G.QM.Weapons
      local b = W and W.of and W.of(s.weapon)
      return b and b.pose or nil
    end
    local function weapon_frame(s, suffix)
      local pose = weapon_pose(s)
      if not (pose and pose.name) then return nil end
      if s.qmArt == nil and (A.units[s.tag] or (s.qmUnit ~= nil and A.units[s.qmUnit])) then A.pick(s) end
      for _, fr in ipairs({ suffix, A.SAME[suffix] }) do
        local ps = "_" .. pose.name .. fr
        for _, src in ipairs({ look(s) or "", s.qmArt or "", s.qmUnit or "", s.tag }) do
          local img = rawget(_G, src .. ps)
          if img ~= nil then return img end
        end
      end
      return nil
    end

    -- The weapon in his hands: the game's draw call goes through here, with his weapon's pose for
    -- his state where it has one. The game's side image points left of him unturned; both views
    -- point straight ahead at angle 0 here.
    function _G.__qm_pose_draw(s, img, x, y, r, sx, sy, ox, oy)
      local pose = A.weapon_poses and weapon_pose(s)
      local p = pose and pose[s.state]
      if not p then return love.graphics.draw(img, x, y, r, sx, sy, ox, oy) end
      if p.view == "none" then return end
      local top, side = rawget(_G, "top_" .. s.weapon.tag), rawget(_G, "side_" .. s.weapon.tag)
      local view = p.view or (img == top and "top" or "side")
      if view == "top" and top == nil then view = "side" elseif view == "side" and side == nil then view = "top" end
      local pic = view == "top" and top or side
      if pic == nil then return end
      local f = tonumber(s.rotation) or 0
      local c, sn = math.cos(f), math.sin(f)
      local kx, ky, turn = 1, 1, 0
      if view == "side" then kx, ky, turn = 0.7, 0.8, -90 end
      love.graphics.draw(pic, x - sn * p.forward - c * p.side, y + c * p.forward - sn * p.side,
        f + math.rad(turn + p.angle), kx * p.scale, ky * p.scale, pic:getWidth() / 2, pic:getHeight() / 2)
    end

    function A.image(s, suffix, soldier)
      if soldier then
        if A.weapon_poses then
          local w = weapon_frame(s, suffix)
          if w ~= nil then return w end
        end
        local C = _G.QM.Crews
        if s.qmArt == nil and s.qmPose == nil and s.qmUnit == nil and not A.units[s.tag]
          and not A.looks[s.faction] and not (C and C.until_ and C.until_[s]) then
          return _G[s.tag .. suffix]
        end
        local b = bailout(s)
        if b ~= nil then return b end
      elseif not s.qmArt and s.qmUnit == nil then
        return _G[s.tag .. suffix]
      end
      return _G[A.name(s, suffix, soldier)]
    end
    _G.__qm_art = A.image

    -- Launchers drawn over the soldier. A frame with a hold point (its source's, else its unit
    -- tag's: a variant shares its unit's canvas) has the launcher he holds drawn over it there,
    -- then its <frame>_over image; a frame without one is drawn as it is, its launcher drawn
    -- in, so art that has its launcher changes in nothing.
    A.SHOT = { bazookaFired = true, bazooka2 = true, faustFired = true }
    local ZOOK = { bazooka = true, bazookaFired = true }
    local FAUST = { bazooka1 = true, bazooka2 = true, faustFired = true }

    local function num(v) return tonumber(v) or 0 end

    -- { x, y[, turn] } (or x =, y =, turn =) as a point; false stays false; nil when it is neither.
    local function point(v)
      if v == false then return false end
      if type(v) ~= "table" then return nil end
      local x, y = tonumber(v[1] or v.x), tonumber(v[2] or v.y)
      if not x or not y then return nil end
      return { x = x, y = y, turn = math.rad(tonumber(v[3] or v.turn) or 0) }
    end

    function A.launcher(id, keys)
      if type(id) ~= "string" or id == "" then warn("launcher: an id") return false end
      keys = type(keys) == "table" and keys or {}
      local aim = image(keys.image)
      if aim == nil then warn("launcher " .. id .. ": image is not an image; it is not drawn") return false end
      local fired
      if keys.fired ~= nil then
        fired = image(keys.fired)
        if fired == nil then warn("launcher " .. id .. ": fired is not an image; image is drawn after the shot too") end
      end
      local grip
      if keys.grip ~= nil then
        grip = point(keys.grip)
        if not grip then warn("launcher " .. id .. ": grip is { x, y }; the image's centre is held") grip = nil end
      end
      local L = { aim = aim, fired = fired or aim, grip = grip }
      if type(keys.owner) == "string" then
        A.owned[keys.owner] = A.owned[keys.owner] or {}
        A.owned[keys.owner][id] = L
      else
        A.launchers[id] = L
      end
      return true
    end

    -- owner: the faction whose [launchers] the frames hold (its own ahead of any other's).
    function A.hold(key, list, owner)
      if type(key) ~= "string" or type(list) ~= "table" then
        warn("hold: a unit tag (or a look's name) and a table of frames") return false
      end
      local t = A.holds[key] or {}
      A.holds[key] = t
      if type(owner) == "string" then A.holdOwner[key] = owner end
      for frame, v in pairs(list) do
        local f = tostring(frame)
        if f:sub(1, 1) ~= "_" then f = "_" .. f end
        local p = point(v)
        if p == nil then
          warn("hold " .. key .. " " .. f:sub(2) .. ": { x, y } or { x, y, turn }, or false; left out")
        else
          t[f] = p
        end
      end
      return true
    end

    -- The launcher the soldier holds now, by the state he is drawn in: in bazooka and
    -- bazookaFired the launcher round armed (soldier.qmHeld, set by QM.Ordnance) or the
    -- bazooka; in the faust frames the one his counters show as he aims, kept after the shot
    -- (soldier.qmFaust), or the one he fired himself. In any other state, none.
    function A.held(s)
      local st = s.state
      if ZOOK[st] then
        s.qmFaust = nil
        return s.qmHeld or "bazooka"
      end
      s.qmHeld = nil
      if st == "bazooka1" then
        local id = "faust"
        if num(s.fliegerfaust) > 0 then id = "fliegerfaust"
        elseif num(s.shrek) > 0 and num(s.shrekShot) > 0 then id = "shrek"
        elseif num(s.improvedFaust) > 0 then id = "improved_faust" end
        s.qmFaust = id
        return id
      elseif FAUST[st] then
        if s.qmFaust == nil then
          if s.fliegerfaust == -1 then s.qmFaust = "fliegerfaust"
          elseif num(s.shrek) > 0 then s.qmFaust = "shrek"
          else s.qmFaust = "faust" end
        end
        return s.qmFaust
      end
      s.qmFaust = nil
      return nil
    end

    -- The player's own shots go straight to faustFired: each says which faust it was.
    local wrapped = false
    local function wrap_shots()
      wrapped = true
      local W = rawget(_G, "__qm_wrap")
      if type(W) ~= "function" then return end
      for name, id in pairs({ zooking2 = "faust", zooking4 = "fliegerfaust", zooking5 = "improved_faust" }) do
        if type(rawget(_G, name)) == "function" then
          W(name, function(orig)
            return function(dude, ...)
              if type(dude) == "table" then dude.qmFaust = id end
              return orig(dude, ...)
            end
          end)
        end
      end
    end

    local function sizes(img)
      local S = _G.QM and _G.QM.Sprites
      local w, h
      if S and S.rawSize then w, h = S.rawSize(img) else w, h = img:getWidth(), img:getHeight() end
      local kx, ky = 1, 1
      if S and S.scaleOf then kx, ky = S.scaleOf(img) end
      return w, h, kx, ky
    end

    -- How an image is drawn inside its box (a [sprites] rule's place, own_size): its pixels' size
    -- on the map, its centre's distance from the box's, its turn and its mirroring.
    local function placed(img, w, h, kx, ky)
      local S = _G.QM and _G.QM.Sprites
      local t = S and S.transformOf and S.transformOf(img)
      if not t then return kx, ky, 0, 0, 0, 1, 1 end
      local bw, bh = w * kx, h * ky
      local d, f = t.draw_size or { bw, bh }, t.flip or ""
      return d[1] / w, d[2] / h, t.offset[1] + (d[1] - bw) / 2, t.offset[2] + (d[2] - bh) / 2,
        math.rad(t.rotate), f:find("x", 1, true) and -1 or 1, f:find("y", 1, true) and -1 or 1
    end

    -- Draws the launcher the soldier holds over his frame, where drawSoldiers drew it (x, y
    -- plus off, turned with him, at half its shown size about its centre), at the frame file's
    -- pixel density; then, off 0 (not his shadow), the frame's _over image from the same source.
    function A.draw_held(s, off)
      if (next(A.launchers) == nil and next(A.owned) == nil) or type(s) ~= "table" then return end
      if not wrapped then wrap_shots() end
      local id = A.held(s)
      if id == nil then return end
      local suffix = "_" .. tostring(s.state)
      local src, frame = source(s, suffix, true)
      local key = src
      local h = A.holds[src]
      local p = h and h[frame]
      if p == nil and src ~= s.tag then
        key = s.tag
        h = A.holds[key]
        p = h and h[frame]
      end
      if not p then return end
      local O = A.owned[A.holdOwner[key] or ""]
      local fb = FAUST[s.state] and "faust" or "bazooka"
      local L = (O and O[id]) or A.launchers[id] or (O and O[fb]) or A.launchers[fb]
      local body = rawget(_G, src .. frame)
      if not L or body == nil then return end
      off = tonumber(off) or 0
      local limg = A.SHOT[s.state] and L.fired or L.aim
      local bw, bh, kx, ky = sizes(body)
      local r = tonumber(s.rotation) or 0
      local dx, dy, rot, fx, fy
      kx, ky, dx, dy, rot, fx, fy = placed(body, bw, bh, kx, ky)
      -- The hold point from the frame's centre, mirrored and turned as the frame is.
      local px, py = (p.x - bw / 2) * kx * fx, (p.y - bh / 2) * ky * fy
      local rc, rs = math.cos(rot), math.sin(rot)
      local hx, hy = (dx + px * rc - py * rs) * 0.5, (dy + px * rs + py * rc) * 0.5
      local c, sn = math.cos(r), math.sin(r)
      local sx, sy = (tonumber(s.x) or 0) + off, (tonumber(s.y) or 0) + off
      local lw, lh, lkx, lky = sizes(limg)
      local gx, gy = lw / 2, lh / 2
      if L.grip then gx, gy = L.grip.x, L.grip.y end
      love.graphics.draw(limg, sx + hx * c - hy * sn, sy + hx * sn + hy * c, r + rot + p.turn * fx * fy,
        0.5 * fx * kx / lkx, 0.5 * fy * ky / lky, gx * lkx, gy * lky)
      if off == 0 then
        local over = rawget(_G, src .. frame .. "_over")
        if over ~= nil then
          local ow, oh, okx, oky = sizes(over)
          local ox, oy = dx * 0.5, dy * 0.5
          love.graphics.draw(over, sx + ox * c - oy * sn, sy + ox * sn + oy * c, r + rot,
            0.5 * fx * kx / okx, 0.5 * fy * ky / oky, ow / 2 * okx, oh / 2 * oky)
        end
      end
    end
    _G.__qm_held = A.draw_held

    function A.deco(d, s, suffix)
      if type(d) ~= "table" or type(s) ~= "table" then return end
      local name = A.name(s, suffix, true)
      if name ~= d.name and rawget(_G, name) ~= nil then d.qmBase, d.name = d.qmBase or d.name, name end
    end
    _G.__qm_art_deco = A.deco

    -- The game's names for the corpses a blast clears.
    _G.__qm_corpse = { allied_dead = true, axis_dead = true, sarge_dead = true, para_dead = true,
      french_dead = true, allied_deadBBQ = true }
    -- A corpse charred by fire: the burnt body of the look it had, where the look has one.
    function _G.__qm_art_burnt(new, old)
      local look = type(old.name) == "string" and old.name:match("^(.+)_dead$")
      if look and old.qmBase and rawget(_G, look .. "_deadBBQ") ~= nil then
        new.qmBase, new.name = new.name, look .. "_deadBBQ"
      end
    end

    -- A save from when an art's mod was loaded: its decos drawn as the game's while that mod
    -- is not (a soldier's or vehicle's art falls back to the game's as it is drawn).
    function A.tidy()
      local p = rawget(_G, "player")
      if type(p) ~= "table" then return end
      for _, d in ipairs(type(p.deco) == "table" and p.deco or {}) do
        -- A vehicle's wreck is QM.Vehicles' to put right, once it has built its images.
        if type(d) == "table" and d.qmBase and d.qmBase:sub(-5) ~= "_husk" and rawget(_G, d.name) == nil then d.name = d.qmBase end
      end
    end

    local E = _G.QM.Events
    if E and type(E.on) == "function" then
      E.on("battle_start", function() A.tidy() end, "qm:art")
      E.on("game_loaded", function() A.tidy() end, "qm:art")
    end
  end
end
